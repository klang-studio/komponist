//! Rendered-audio regression of factory presets, tolerance-based.
//!
//! Each preset plays a short deterministic input (an effect: [`effect_input`]; an instrument: a
//! phrase of notes chosen by its tests), and [`measure`] reduces the output to a few levels per
//! window, in dB: the RMS of the left and of the right channel, the sample peak, and the RMS of
//! the mid signal in three bands (below about 250 Hz, 250 Hz – 4 kHz, above about 4 kHz; cascaded
//! one-pole filters). [`check`] compares them with the reference committed next to the device
//! (`testdata/preset-features.json`). Bit-exact digests would fail on every intended change of a
//! core and between platforms; these features move by far less than [`LEVEL_TOLERANCE_DB`] from
//! rounding or a platform's math library, and by more when a gain stage, a filter, a routing or a
//! parameter mapping changes.
//!
//! To accept an intended change, regenerate the references and commit them with it:
//! `KOMPONIST_UPDATE_PRESET_FEATURES=1 cargo test -p <device crate> preset_features`.

use std::collections::BTreeMap;
use std::path::Path;

use komponist_processor::{EventKind, NOTE_ID_NONE, Processor};

use super::{Stereo, noise, render_processor, window};

/// Set to `1` to write the measured features as the new reference instead of comparing.
pub const UPDATE_ENV: &str = "KOMPONIST_UPDATE_PRESET_FEATURES";

/// Allowed difference of an RMS or band level, dB.
pub const LEVEL_TOLERANCE_DB: f64 = 0.5;

/// Allowed difference of a sample peak, dB (a peak is a single sample and moves more).
pub const PEAK_TOLERANCE_DB: f64 = 1.5;

/// Levels below this count as silence (a decaying tail's last bits differ between platforms).
pub const FLOOR_DB: f64 = -80.0;

/// Feature name (`"<window>.<measure>"`) to level in dB.
pub type Features = BTreeMap<String, f64>;

/// The standard input of the effects, one second at `rate`: 0.1 s loud (noise at −6 dBFS, a
/// different noise on each channel, plus a 110 Hz sine at −10 dBFS), 0.15 s the same 24 dB
/// quieter, then silence for the tails.
pub fn effect_input(rate: f32) -> Stereo {
    let total = super::frames(1.0, rate);
    let mut x = noise(total, 233);
    let loud = window(0.0, 0.1, rate);
    let quiet = window(0.1, 0.25, rate);
    for channel in &mut x {
        for (i, s) in channel.iter_mut().enumerate() {
            let tone = 0.3 * (std::f32::consts::TAU * 110.0 * i as f32 / rate).sin();
            let signal = 0.5 * *s + tone;
            *s = if loud.contains(&i) {
                signal
            } else if quiet.contains(&i) {
                signal * 0.063
            } else {
                0.0
            };
        }
    }
    x
}

/// The windows of [`effect_input`]: `body` while the input plays, `tail` after it.
pub fn effect_windows(rate: f32) -> [(&'static str, std::ops::Range<usize>); 2] {
    [
        ("body", window(0.0, 0.25, rate)),
        ("tail", window(0.25, 1.0, rate)),
    ]
}

/// The standard phrase of the instruments, one second: a C major triad (C3, E3, G3, velocity
/// 100) from the start, C5 (velocity 80) from 0.25 s, all released at 0.5 s.
pub fn instrument_phrase(rate: f32) -> Vec<(u32, EventKind)> {
    let at = |seconds: f64| super::frames(seconds, rate) as u32;
    let on = |key, velocity| EventKind::NoteOn {
        key,
        velocity,
        channel: 0,
        note_id: NOTE_ID_NONE,
    };
    let off = |key| EventKind::NoteOff {
        key,
        channel: 0,
        note_id: NOTE_ID_NONE,
    };
    let mut phrase = vec![
        (0, on(48, 100)),
        (0, on(52, 100)),
        (0, on(55, 100)),
        (at(0.25), on(72, 80)),
    ];
    phrase.extend([48, 52, 55, 72].map(|key| (at(0.5), off(key))));
    phrase
}

/// The features of an activated instrument playing [`instrument_phrase`] in blocks of 512 frames:
/// `body` while the notes are held, `tail` after the release.
pub fn instrument_features(p: &mut dyn Processor, rate: f32) -> Features {
    let out = render_processor(
        p,
        rate,
        super::frames(1.0, rate),
        512,
        &instrument_phrase(rate),
    );
    measure(
        &out,
        rate,
        &[
            ("body", window(0.0, 0.5, rate)),
            ("tail", window(0.5, 1.0, rate)),
        ],
    )
}

fn db(x: f64) -> f64 {
    let level = 20.0 * x.max(1e-12).log10();
    // Two decimals keep the committed file readable and stable.
    (level.max(FLOOR_DB) * 100.0).round() / 100.0
}

/// One-pole low-pass coefficient for `hz` at `rate`.
fn pole(hz: f64, rate: f32) -> f64 {
    (-std::f64::consts::TAU * hz / f64::from(rate)).exp()
}

/// `x` through two one-pole low-passes (`low: true`) or high-passes at `hz`.
fn two_poles(x: &[f64], hz: f64, rate: f32, low: bool) -> Vec<f64> {
    let a = pole(hz, rate);
    let mut out = x.to_vec();
    for _ in 0..2 {
        let mut y = 0.0;
        for s in &mut out {
            y = (1.0 - a) * *s + a * y;
            *s = if low { y } else { *s - y };
        }
    }
    out
}

fn rms(x: &[f64]) -> f64 {
    (x.iter().map(|s| s * s).sum::<f64>() / x.len().max(1) as f64).sqrt()
}

/// The features of `out` in each named window (frame ranges of `out`).
pub fn measure(out: &Stereo, rate: f32, windows: &[(&str, std::ops::Range<usize>)]) -> Features {
    let [l, r] = out;
    // A NaN would turn a window's levels into the silence floor and pass as a quiet reference.
    assert!(
        l.iter().chain(r).all(|s| s.is_finite()),
        "the rendered audio is not finite"
    );
    let mid: Vec<f64> = l
        .iter()
        .zip(r)
        .map(|(a, b)| 0.5 * (f64::from(*a) + f64::from(*b)))
        .collect();
    // The filters run over the whole render, so a window starts with settled filter states.
    let low = two_poles(&mid, 250.0, rate, true);
    let high = two_poles(&mid, 4000.0, rate, false);
    let band = two_poles(&two_poles(&mid, 250.0, rate, false), 4000.0, rate, true);
    let wide = |x: &[f32]| -> Vec<f64> { x.iter().map(|s| f64::from(*s)).collect() };
    let (l, r) = (wide(l), wide(r));
    let mut features = Features::new();
    for (name, range) in windows {
        let range = range.clone();
        let peak = l[range.clone()]
            .iter()
            .chain(&r[range.clone()])
            .fold(0.0f64, |m, s| m.max(s.abs()));
        for (measure, value) in [
            ("rms_l", rms(&l[range.clone()])),
            ("rms_r", rms(&r[range.clone()])),
            ("peak", peak),
            ("low", rms(&low[range.clone()])),
            ("mid", rms(&band[range.clone()])),
            ("high", rms(&high[range.clone()])),
        ] {
            features.insert(format!("{name}.{measure}"), db(value));
        }
    }
    features
}

/// The reference file of the crate at `manifest_dir` (`env!("CARGO_MANIFEST_DIR")`).
pub fn reference(manifest_dir: &str) -> std::path::PathBuf {
    Path::new(manifest_dir).join("testdata/preset-features.json")
}

/// Whether [`UPDATE_ENV`] asks for new references.
fn updating() -> bool {
    std::env::var(UPDATE_ENV).is_ok_and(|v| !v.is_empty() && v != "0")
}

/// Compares the features of every preset with the committed reference at `path`, or, with
/// [`UPDATE_ENV`] set, writes them there. `crate_name` goes into the instructions on a mismatch.
pub fn check(crate_name: &str, path: &Path, actual: Vec<(String, Features)>) {
    let count = actual.len();
    let actual: BTreeMap<String, Features> = actual.into_iter().collect();
    assert_eq!(actual.len(), count, "preset names must be unique");
    let regenerate = format!("{UPDATE_ENV}=1 cargo test -p {crate_name} preset_features");
    if updating() {
        std::fs::create_dir_all(path.parent().expect("a file in a folder")).unwrap();
        let mut text = serde_json::to_string_pretty(&actual).expect("features encode as JSON");
        text.push('\n');
        std::fs::write(path, text).unwrap();
        eprintln!("wrote {}", path.display());
        return;
    }
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| {
        panic!(
            "no preset reference at {} ({e}); generate it with `{regenerate}`",
            path.display()
        )
    });
    let expected: BTreeMap<String, Features> =
        serde_json::from_str(&text).expect("the preset reference is JSON");
    let mut problems = Vec::new();
    for name in expected.keys().filter(|n| !actual.contains_key(*n)) {
        problems.push(format!("{name}: in the reference, but no such preset"));
    }
    for (name, features) in &actual {
        let Some(reference) = expected.get(name) else {
            problems.push(format!("{name}: a preset without a reference"));
            continue;
        };
        for (feature, value) in features {
            let Some(want) = reference.get(feature) else {
                problems.push(format!("{name} {feature}: not in the reference"));
                continue;
            };
            let tolerance = if feature.ends_with(".peak") {
                PEAK_TOLERANCE_DB
            } else {
                LEVEL_TOLERANCE_DB
            };
            if (value - want).abs() > tolerance {
                problems.push(format!(
                    "{name} {feature}: {value:.2} dB, reference {want:.2} dB (± {tolerance} dB)"
                ));
            }
        }
    }
    assert!(
        problems.is_empty(),
        "the rendered presets differ from {}:\n{}\nIf the change is intended, regenerate the \
         reference with `{regenerate}` and commit it.",
        path.display(),
        problems.join("\n")
    );
}
