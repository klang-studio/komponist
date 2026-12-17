//! Renders the listening clips of the Forte Upright engine study with the
//! realtime engine: `cargo run --release -p komponist-forte --example
//! upright_clips -- <out_dir>`. Writes 32-bit float stereo WAVs at 48 kHz
//! and `phrase.txt`, the phrase's notes for the reference sampler.
use std::{fs, io::Write, path::Path};

use komponist_forte::upright::{NO_ID, Note, Upright, UprightOptions};

fn note(key: u8, velocity: u8) -> Note {
    Note {
        channel: 0,
        key,
        id: NO_ID,
        velocity,
    }
}

const RATE: f32 = 48_000.;
const BLOCK: usize = 128;

/// (start beat, key, velocity, length in beats). 80 bpm. Only C and G, the
/// notes the reference recordings cover.
const PHRASE: &[(f32, u8, u8, f32)] = &[
    (0., 36, 72, 3.),
    (0., 43, 66, 3.),
    (0., 72, 88, 1.),
    (1., 67, 70, 1.),
    (2., 72, 80, 1.),
    (3., 31, 76, 3.),
    (3., 43, 64, 3.),
    (3., 79, 96, 2.),
    (5., 84, 76, 1.),
    (6., 36, 70, 2.),
    (6., 48, 62, 2.),
    (6., 79, 86, 1.),
    (7., 72, 74, 1.),
    (8., 48, 58, 4.),
    (8., 60, 60, 4.),
    (8., 67, 62, 4.),
    (8., 72, 70, 4.),
];
const BEAT: f32 = 0.75;

fn write_wav(path: &Path, left: &[f32], right: &[f32]) {
    let mut data = Vec::with_capacity(left.len() * 8 + 44);
    let bytes = (left.len() * 8) as u32;
    data.extend_from_slice(b"RIFF");
    data.extend_from_slice(&(36 + bytes).to_le_bytes());
    data.extend_from_slice(b"WAVEfmt ");
    data.extend_from_slice(&16u32.to_le_bytes());
    data.extend_from_slice(&3u16.to_le_bytes());
    data.extend_from_slice(&2u16.to_le_bytes());
    data.extend_from_slice(&(RATE as u32).to_le_bytes());
    data.extend_from_slice(&(RATE as u32 * 8).to_le_bytes());
    data.extend_from_slice(&8u16.to_le_bytes());
    data.extend_from_slice(&32u16.to_le_bytes());
    data.extend_from_slice(b"data");
    data.extend_from_slice(&bytes.to_le_bytes());
    for (l, r) in left.iter().zip(right) {
        data.extend_from_slice(&l.to_le_bytes());
        data.extend_from_slice(&r.to_le_bytes());
    }
    fs::File::create(path).unwrap().write_all(&data).unwrap();
}

/// Pseudo key for the sustain pedal in event lists: velocity 1 is down.
const PEDAL: u8 = 255;

/// A pedal study: (name, events, seconds).
type PedalClip = (&'static str, Vec<(f32, u8, u8)>, f32);

/// Pedal studies, engine only.
fn pedal_clips() -> Vec<PedalClip> {
    // C major spread over four octaves with the pedal held, then lifted.
    let mut arpeggio = vec![(0.0, PEDAL, 1)];
    for (i, (key, velocity)) in [
        (36u8, 70u8),
        (43, 64),
        (48, 66),
        (52, 70),
        (55, 72),
        (60, 76),
        (64, 78),
        (67, 80),
        (72, 86),
    ]
    .into_iter()
    .enumerate()
    {
        let t = 0.1 + 0.35 * i as f32;
        arpeggio.push((t, key, velocity));
        arpeggio.push((t + 0.3, key, 0));
    }
    arpeggio.push((7.0, PEDAL, 0));
    // One short blow on C3 with the pedal down: the free strings ring on.
    let staccato = vec![
        (0.0, PEDAL, 1),
        (0.1, 48, 100),
        (0.35, 48, 0),
        (5.0, PEDAL, 0),
    ];
    vec![("arpeggio", arpeggio, 9.), ("staccato", staccato, 6.5)]
}

/// Events: (time in seconds, key, velocity; 0 = release; key PEDAL = pedal).
fn render(options: UprightOptions, events: &[(f32, u8, u8)], seconds: f32) -> (Vec<f32>, Vec<f32>) {
    let frames = (seconds * RATE) as usize;
    let mut engine = Upright::new(RATE, options);
    let (mut left, mut right) = (vec![0.; frames], vec![0.; frames]);
    let mut next = 0;
    let mut start = 0;
    while start < frames {
        let end = (start + BLOCK).min(frames);
        while next < events.len() && (events[next].0 * RATE) as usize <= start {
            let (_, key, velocity) = events[next];
            if key == PEDAL {
                engine.set_pedal(0, velocity > 0);
            } else {
                engine.note_on(note(key, velocity));
            }
            next += 1;
        }
        engine.render(&mut left[start..end], &mut right[start..end]);
        start = end;
    }
    (left, right)
}

fn main() {
    let out = std::env::args()
        .nth(1)
        .expect("usage: upright_clips <out_dir>");
    let out = Path::new(&out);
    fs::create_dir_all(out).unwrap();
    let variants = [
        (
            "dry",
            UprightOptions {
                knock: 0.,
                board: 0.,
                ..UprightOptions::default()
            },
        ),
        (
            "plain",
            UprightOptions {
                phantom: 0.,
                pedal_resonance: 0.,
                ..UprightOptions::default()
            },
        ),
        (
            "nores",
            UprightOptions {
                pedal_resonance: 0.,
                ..UprightOptions::default()
            },
        ),
        ("full", UprightOptions::default()),
    ];
    let started = std::time::Instant::now();
    let mut rendered = 0.;
    for (name, options) in variants {
        for key in [24u8, 36, 48, 60, 72, 84, 96] {
            for (layer, velocity) in [(1, 40u8), (2, 80), (3, 120)] {
                let (l, r) = render(options, &[(0.05, key, velocity)], 6.);
                write_wav(&out.join(format!("{name}-k{key}-vl{layer}.wav")), &l, &r);
                rendered += 6.;
            }
        }
        let mut events = Vec::new();
        for &(beat, key, velocity, length) in PHRASE {
            events.push((0.1 + beat * BEAT, key, velocity));
            events.push((0.1 + (beat + length) * BEAT - 0.02, key, 0));
        }
        events.sort_by(|a, b| a.0.total_cmp(&b.0));
        let (l, r) = render(options, &events, 12.);
        write_wav(&out.join(format!("{name}-phrase.wav")), &l, &r);
        rendered += 12.;
        for (clip, events, seconds) in pedal_clips() {
            let (l, r) = render(options, &events, seconds);
            write_wav(&out.join(format!("{name}-{clip}.wav")), &l, &r);
            rendered += seconds;
        }
    }
    let mut text = String::new();
    for &(beat, key, velocity, length) in PHRASE {
        text += &format!(
            "{:.3} {} {} {:.3}\n",
            0.1 + beat * BEAT,
            key,
            velocity,
            length * BEAT - 0.02
        );
    }
    fs::write(out.join("phrase.txt"), text).unwrap();
    let elapsed = started.elapsed().as_secs_f32();
    println!(
        "rendered {rendered:.0} s of audio in {elapsed:.2} s ({:.0}x realtime)",
        rendered / elapsed
    );
    budget();
}

/// Worst case: 64 keys struck at once with the pedal down, full engine.
/// Reports the share of each 128-frame block's time budget the engine uses.
fn budget() {
    let mut engine = Upright::new(RATE, UprightOptions::default());
    engine.set_pedal(0, true);
    for key in 24..88 {
        engine.note_on(note(key, 110));
    }
    let (mut left, mut right) = (vec![0.; BLOCK], vec![0.; BLOCK]);
    let blocks = (8. * RATE) as usize / BLOCK;
    let mut worst = 0f32;
    let started = std::time::Instant::now();
    for i in 0..blocks {
        let t = std::time::Instant::now();
        engine.render(&mut left, &mut right);
        if i < blocks / 8 {
            worst = worst.max(t.elapsed().as_secs_f32());
        }
    }
    let total = started.elapsed().as_secs_f32();
    let budget = BLOCK as f32 / RATE;
    println!(
        "64 voices, pedal down: first second worst block {:.0} % of budget, 8 s mean {:.0} %, {} voices left",
        100. * worst / budget,
        100. * total / blocks as f32 / budget,
        engine.active_voices()
    );
}
