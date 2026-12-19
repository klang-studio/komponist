//! Renders the Tine and Reed listening clips through the whole Forte device
//! (voices, amplifier, output stage): `cargo run --release -p komponist-forte
//! --example electric_clips -- <out_dir>`. Writes 32-bit float stereo WAVs at
//! 48 kHz with the device defaults except where a clip names a change.
use std::{fs, io::Write, path::Path};

use komponist_forte::{SPEC, dsp};

const RATE: f32 = 48_000.;

// Wire indices, in the order of the parameter list.
const MODEL: usize = 0;
const HARDNESS: usize = 1;
const POSITION: usize = 4;
const BRIGHTNESS: usize = 10;

enum Step {
    On(u8, u8),
    Off(u8),
    Set(usize, f64),
}

/// (seconds, step).
type Score = Vec<(f32, Step)>;

fn notes(score: &mut Score, start: f32, length: f32, keys: &[u8], velocity: u8) {
    for &key in keys {
        score.push((start, Step::On(key, velocity)));
        score.push((start + length, Step::Off(key)));
    }
}

/// A short original chord-and-melody phrase at 80 bpm.
fn phrase(score: &mut Score) {
    let beat = 0.75;
    for (at, keys, velocity, length) in [
        (0., &[48u8, 55, 64][..], 70u8, 3.),
        (0., &[72][..], 88, 1.),
        (1., &[71][..], 74, 1.),
        (2., &[67][..], 80, 1.),
        (3., &[45, 52, 60][..], 72, 3.),
        (3., &[76][..], 96, 2.),
        (5., &[74][..], 78, 1.),
        (6., &[41, 48, 57, 64][..], 66, 2.),
        (6., &[72][..], 86, 1.),
        (7., &[69][..], 74, 1.),
        (8., &[43, 50, 59, 65][..], 62, 4.),
        (8., &[71][..], 70, 4.),
    ] {
        notes(score, at * beat, length * beat - 0.05, keys, velocity);
    }
}

fn clips() -> Vec<(String, f64, Score, f32)> {
    let mut out = Vec::new();
    for (name, model) in [("tine", 0.), ("reed", 1.)] {
        let mut score = Score::new();
        phrase(&mut score);
        out.push((format!("{name}-phrase"), model, score, 8.));

        // A3 from soft to hard.
        let mut score = Score::new();
        for (i, velocity) in [24, 43, 64, 85, 106, 127].into_iter().enumerate() {
            notes(&mut score, i as f32 * 0.9, 0.7, &[57], velocity);
        }
        out.push((format!("{name}-touch"), model, score, 6.));

        // C1 … C7 at a firm touch.
        let mut score = Score::new();
        for (i, key) in [24u8, 36, 48, 60, 72, 84, 96].into_iter().enumerate() {
            notes(&mut score, i as f32 * 1.1, 0.9, &[key], 110);
        }
        out.push((format!("{name}-register"), model, score, 8.));

        // Dense chords, mezzo-forte then fortissimo.
        let mut score = Score::new();
        for (i, (keys, velocity)) in [
            (&[48u8, 52, 55, 59, 62][..], 90u8),
            (&[45, 52, 55, 60, 64][..], 90),
            (&[36, 48, 52, 55, 59, 62, 67, 71][..], 124),
            (&[33, 45, 52, 55, 60, 64, 67, 72][..], 127),
        ]
        .into_iter()
        .enumerate()
        {
            notes(&mut score, i as f32 * 1.6, 1.4, keys, velocity);
        }
        out.push((format!("{name}-chords"), model, score, 7.));
    }

    // Tine pickup position 0, 20 … 100 %: A3 at velocity 90.
    let mut score = Score::new();
    for i in 0..6 {
        score.push((i as f32 * 1.2, Step::Set(POSITION, i as f64 * 0.2)));
        notes(&mut score, i as f32 * 1.2, 1.0, &[57], 90);
    }
    out.push(("tine-position".into(), 0., score, 7.5));

    // Tine brightness 0, 50 and 100 %: E3 held, listen to the beating.
    let mut score = Score::new();
    for (i, value) in [0., 0.5, 1.].into_iter().enumerate() {
        score.push((i as f32 * 3., Step::Set(BRIGHTNESS, value)));
        notes(&mut score, i as f32 * 3., 2.8, &[52], 80);
    }
    out.push(("tine-brightness".into(), 0., score, 9.5));

    // Hard hammer over the keyboard.
    let mut score = Score::new();
    score.push((0., Step::Set(HARDNESS, 0.94)));
    phrase(&mut score);
    out.push(("tine-hard".into(), 0., score, 8.));
    out
}

fn render(model: f64, mut score: Score, seconds: f32) -> (Vec<f32>, Vec<f32>) {
    let mut device = dsp();
    device.activate(RATE);
    for (index, value) in SPEC.defaults().into_iter().enumerate() {
        device.set_param(index, value);
    }
    device.set_param(MODEL, model);
    score.sort_by(|a, b| a.0.total_cmp(&b.0));
    let frames = (seconds * RATE) as usize;
    let (mut left, mut right) = (vec![0.; frames], vec![0.; frames]);
    let input = vec![0.; frames];
    let mut cursor = 0;
    let mut steps = score.into_iter().peekable();
    while cursor < frames {
        while let Some((at, _)) = steps.peek()
            && (at * RATE) as usize <= cursor
        {
            match steps.next().unwrap().1 {
                Step::On(key, velocity) => device.note_on(key, velocity),
                Step::Off(key) => device.note_off(key),
                Step::Set(index, value) => device.set_param(index, value),
            }
        }
        let next = steps.peek().map_or(frames, |(at, _)| {
            ((at * RATE) as usize).clamp(cursor + 1, frames)
        });
        let end = next.min(cursor + 256);
        device.process(
            [&input[cursor..end], &input[cursor..end]],
            [&mut left[cursor..end], &mut right[cursor..end]],
        );
        cursor = end;
    }
    (left, right)
}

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

fn main() {
    let dir = std::env::args().nth(1).expect("output directory");
    let dir = Path::new(&dir);
    fs::create_dir_all(dir).unwrap();
    for (name, model, score, seconds) in clips() {
        let (left, right) = render(model, score, seconds);
        let peak = left.iter().chain(&right).fold(0f32, |p, x| p.max(x.abs()));
        let clipped = left.iter().filter(|x| x.abs() >= 0.999).count();
        println!(
            "{name}: peak {:.1} dBFS, {clipped} samples at full scale",
            20. * peak.log10()
        );
        write_wav(&dir.join(format!("{name}.wav")), &left, &right);
    }
}
