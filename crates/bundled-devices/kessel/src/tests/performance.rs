//! Real-time safety and CPU load.

use super::*;

#[test]
fn processing_and_reset_do_not_allocate() {
    assert_processor_does_not_allocate(&SPEC, |values| {
        InternalProcessor::from_dsp(&SPEC, values, dsp())
    });
}

/// CPU of a dense pattern (concept §7; spike 3.5 % of a core, scalar): two bars at 120 BPM
/// repeated for 20 s, 16th hats with open hats and pedal, kick and snare with ghost notes,
/// a tom fill, 8th ride with bells, a crash per bar and claps, in 256-frame blocks at 48 kHz.
/// `cargo test --release -p komponist-kessel dense_pattern -- --ignored --nocapture`.
#[test]
#[ignore = "timing: run in release with --ignored --nocapture"]
fn dense_pattern_stays_under_5_percent_of_a_core() {
    use std::time::Instant;
    let step = (RATE * 0.125) as usize; // a 16th at 120 BPM
    let mut events: Vec<(usize, u8, u8)> = Vec::new();
    for s in 0..32usize {
        let at = s * step;
        events.push((
            at,
            if s % 8 == 6 { 46 } else { 42 },
            70 + (s % 4 == 0) as u8 * 30,
        ));
        if s % 8 == 4 {
            events.push((at, 44, 60));
        }
        if [0, 6, 10, 16, 22, 26].contains(&s) {
            events.push((at, 36, 115));
        }
        if s % 8 == 4 {
            events.push((at, 38, 110));
            events.push((at, 39, 90));
        } else if s % 4 == 3 {
            events.push((at, 38, 35));
        }
        if s % 2 == 0 {
            events.push((at, if s % 8 == 2 { 53 } else { 51 }, 80));
        }
        if s % 16 == 0 {
            events.push((at, 49, 105));
        }
        if s >= 28 {
            events.push((at, [48, 45, 43, 43][s - 28], 100));
        }
    }
    let pattern = 32 * step;
    let started = Instant::now();
    let store = crate::sampler::store().expect("the recordings");
    eprintln!(
        "Kessel recordings: {:.1} MiB FLAC embedded, {:.1} MiB decoded, loaded in {:?} (or earlier)",
        crate::sampler::embedded_bytes() as f64 / 1048576.0,
        store.bytes() as f64 / 1048576.0,
        started.elapsed()
    );
    for name in ["Studio", "Circuit", "Digital"] {
        let preset = SPEC
            .presets()
            .iter()
            .position(|preset| preset.name == name)
            .unwrap();
        let values = SPEC.preset_values(preset).unwrap();
        let mut d = dsp();
        for (wire, v) in values.iter().enumerate() {
            d.set_param(wire, *v);
        }
        d.activate(RATE);
        let mut l = vec![0.0; 256];
        let mut r = vec![0.0; 256];
        let total = 20 * RATE as usize;
        let started = Instant::now();
        let mut at = 0;
        while at < total {
            let pos = at % pattern;
            for &(t, key, vel) in &events {
                if t >= pos && t < pos + 256 {
                    d.note_on(key, vel);
                }
            }
            d.process([&[], &[]], [&mut l, &mut r]);
            at += 256;
        }
        let load = started.elapsed().as_secs_f64() / 20.0 * 100.0;
        eprintln!("Kessel dense pattern, {name}: {load:.2} % of a core");
        if !cfg!(debug_assertions) {
            assert!(load < 5.0, "{name}: {load:.2} % of a core");
        }
    }
}

/// Compare steady repeated kicks in isolation using identical engine and output work.
#[test]
#[ignore = "timing: run in release with --ignored --nocapture"]
fn fm_kick_costs_less_than_the_analog_kick() {
    use std::{hint::black_box, time::Instant};

    if cfg!(debug_assertions) {
        eprintln!("run this timing test in release");
        return;
    }
    let time = |model| {
        (0..3)
            .map(|_| {
                let mut engine = engine_with(RATE, &[("kick_model", model), ("kit_room", 0.0)]);
                let mut l = [0.0; 64];
                let mut r = [0.0; 64];
                let started = Instant::now();
                for _ in 0..96 {
                    engine.strike(Art::Kick, 110);
                    for _ in 0..75 {
                        engine.process([&mut l, &mut r]);
                        black_box((&l, &r));
                    }
                }
                started.elapsed()
            })
            .min()
            .unwrap()
    };
    let analog = time(1.0);
    let fm = time(2.0);
    eprintln!("9.6 s of kick audio: analog {analog:?}, FM {fm:?}");
    assert!(fm < analog);
}
