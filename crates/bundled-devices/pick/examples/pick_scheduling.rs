//! Compare timer pacing and per-thread scheduling without opening any devices.
//! Run in release. CSV goes to stdout, progress to stderr.
use komponist_device_core::Dsp;
use komponist_pick::SPEC;
use komponist_rt::WorkInterval;
use std::time::{Duration, Instant};

const PERIOD: Duration = Duration::from_nanos(5_333_333);
const BAR: usize = 300; // 150 BPM, 48 kHz, 256 frames
const FRAMES: usize = 256;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Mode {
    Continuous,
    Timer,
    Realtime,
    Workgroup,
    Mach,
}

fn setup() -> Box<dyn Dsp> {
    let mut synth = komponist_pick::dsp();
    let preset = SPEC
        .presets()
        .iter()
        .position(|p| p.name == "Twelve-String Jangle")
        .unwrap();
    for (i, v) in SPEC.preset_values(preset).unwrap().into_iter().enumerate() {
        synth.set_param(i, v);
    }
    let window = SPEC
        .params()
        .iter()
        .position(|p| p.id.as_str() == "window")
        .unwrap();
    synth.set_param(window, 0.);
    synth.activate(48000.);
    synth.set_tempo(150.);
    synth
}

// Same Em/G eighths and 10 ms gaps as engine_perf::pick.
fn render(s: &mut dyn Dsp, block: usize, left: &mut [f32], right: &mut [f32]) {
    const CHORDS: [[u8; 6]; 2] = [[40, 47, 52, 55, 59, 64], [43, 47, 50, 55, 59, 67]];
    s.set_transport(Some(block as f64 / 75.));
    let begin = block * FRAMES;
    let mut from = 0;
    for beat in begin / 9600..=(begin + FRAMES - 1) / 9600 {
        for (frame, on) in [(beat * 9600, true), (beat * 9600 + 9120, false)] {
            if !(begin..begin + FRAMES).contains(&frame) {
                continue;
            }
            let end = frame - begin;
            if end > from {
                s.process([&[]; 2], [&mut left[from..end], &mut right[from..end]]);
                from = end;
            }
            for key in CHORDS[beat % 2] {
                if on {
                    s.note_on(key, 102);
                } else {
                    s.note_off(key);
                }
            }
        }
    }
    s.process([&[]; 2], [&mut left[from..], &mut right[from..]]);
}

#[derive(Default, Clone, Copy)]
struct Sample {
    wake: u64,
    work: u64,
    finish: u64,
}

fn run(mode: Mode) -> Result<(Vec<Sample>, u64), String> {
    let mut synth = setup();
    let mut samples = vec![Sample::default(); BAR * 3];
    let mut left = [0.; FRAMES];
    let mut right = left;
    let mut hash = 0u64;
    let mut active = [false; 8];
    if matches!(mode, Mode::Realtime | Mode::Workgroup | Mode::Mach) {
        komponist_rt::set_current_thread_realtime(PERIOD, 80).map_err(|e| e.to_string())?;
    }
    let group = if mode == Mode::Workgroup || mode == Mode::Mach {
        let g = WorkInterval::new(c"komponist-pick-test").ok_or("work interval unavailable")?;
        let token = g.join().map_err(|n| format!("join {n}"))?;
        Some((g, token))
    } else {
        None
    };
    let mut due = Instant::now() + PERIOD;
    let mut errors = 0;
    for (i, sample) in samples.iter_mut().enumerate() {
        if mode != Mode::Continuous {
            while let Some(wait) = due.checked_duration_since(Instant::now()) {
                #[cfg(target_os = "macos")]
                if mode == Mode::Mach {
                    komponist_rt::mach_time::wait_until(komponist_rt::mach_time::deadline(due));
                    continue;
                }
                std::thread::park_timeout(wait);
            }
        }
        let start = Instant::now();
        if mode == Mode::Continuous {
            due = start;
        }
        #[cfg(target_os = "macos")]
        let started = group.as_ref().is_some_and(|(g, _)| {
            g.start_now(komponist_rt::mach_time::deadline(due + PERIOD))
                .is_ok()
        });
        let work = Instant::now();
        render(&mut *synth, i % BAR, &mut left, &mut right);
        let done = Instant::now();
        #[cfg(target_os = "macos")]
        if let Some((g, _)) = &group {
            errors += usize::from(!started || g.finish().is_err());
        }
        let finish = Instant::now();
        sample.wake = start.duration_since(due).as_nanos() as u64;
        sample.work = done.duration_since(work).as_nanos() as u64;
        sample.finish = finish.duration_since(due).as_nanos() as u64;
        for &v in left.iter().chain(&right) {
            hash = (hash ^ u64::from(v.to_bits())).wrapping_mul(1099511628211);
            if !v.is_finite() {
                errors += 1;
            }
            if i >= BAR && v.abs() > 1e-5 {
                active[(i % BAR) * 8 / BAR] = true;
            }
        }
        // Never allow an unbounded catch-up burst under FIFO.
        due += PERIOD;
        if finish >= due {
            due = finish + PERIOD;
        }
    }
    if let Some((g, token)) = group {
        g.leave(token);
    }
    if errors > 0 || active.contains(&false) {
        return Err("invalid samples or work interval".into());
    }
    Ok((samples, hash))
}

fn main() {
    if cfg!(debug_assertions) {
        eprintln!("Use --release for scheduling measurements");
        std::process::exit(2);
    }
    let modes = &[
        Mode::Continuous,
        Mode::Timer,
        Mode::Realtime,
        #[cfg(target_os = "macos")]
        Mode::Workgroup,
        #[cfg(target_os = "macos")]
        Mode::Mach,
    ];
    let mut reference = None;
    println!("os,arch,run,mode,block,wake_ns,dsp_ns,finish_ns,hash,status");
    for round in 0..3 {
        for i in 0..modes.len() {
            let mode = modes[(i + round) % modes.len()];
            eprintln!("Run {} of 3: {mode:?}", round + 1);
            let result = std::thread::spawn(move || run(mode)).join().unwrap();
            let prefix = format!(
                "{},{},{},{mode:?}",
                std::env::consts::OS,
                std::env::consts::ARCH,
                round + 1
            );
            match result {
                Ok((samples, hash)) => {
                    assert_eq!(*reference.get_or_insert(hash), hash, "audio changed");
                    for (n, s) in samples.iter().enumerate().skip(BAR) {
                        println!(
                            "{prefix},{n},{},{},{},{hash:016x},ok",
                            s.wake, s.work, s.finish
                        );
                    }
                }
                Err(e) => {
                    eprintln!("Skipped {mode:?}: {e}");
                    println!("{prefix},,,,,,{}", e.replace(',', " "));
                }
            }
        }
    }
}
