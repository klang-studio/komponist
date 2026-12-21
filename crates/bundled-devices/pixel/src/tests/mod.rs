//! Pixel's tests (Pixel proposal §11): the chip tables and the noise, smooth against raw steps, the
//! sequences' timing and their loop, release and modes, the voice modes and Duo, data hand-over,
//! state and presets, parameters and layout. Every render runs inside `assert_no_alloc`.

use assert_no_alloc::assert_no_alloc;
use komponist_device_core::Dsp;
use komponist_model::params::ParamId;

use crate::data::{Data, DataHandle, Lane};
use crate::{Pixel, SPEC};

mod chip;
mod params;
mod sequences;
mod state;
mod voices;

// Keep these device tests sensitive to realtime allocation.
#[cfg(debug_assertions)]
#[global_allocator]
static ALLOC: assert_no_alloc::AllocDisabler = assert_no_alloc::AllocDisabler;

pub(super) const RATE: f32 = 48_000.0;

/// The wire id of parameter `key`.
pub(super) fn wire(key: &str) -> usize {
    SPEC.wire(&ParamId::new(key)).expect(key) as usize
}

/// A clean starting point for measurements: 0 dB, full velocity.
pub(super) const CLEAN: &[(&str, f64)] = &[("volume", 0.0), ("velocity", 0.0)];

/// An activated processor with `data`, the defaults, [`CLEAN`] and `changes`.
pub(super) fn pixel_with(data: Data, changes: &[(&str, f64)]) -> (Pixel, DataHandle) {
    let mut pixel = Pixel::with_data(data);
    for (wire, info) in SPEC.params().iter().enumerate() {
        pixel.set_param(wire, info.default);
    }
    for (key, value) in CLEAN.iter().chain(changes) {
        let info = &SPEC.params()[wire(key)];
        pixel.set_param(wire(key), info.snap(*value));
    }
    pixel.activate(RATE);
    let handle = pixel.handle();
    (pixel, handle)
}

/// [`pixel_with`] with „Init“'s data.
pub(super) fn pixel(changes: &[(&str, f64)]) -> (Pixel, DataHandle) {
    pixel_with(Data::default(), changes)
}

/// Data whose `lane` has `values` (the rest „Init“).
pub(super) fn data_with(lane: Lane, values: &[i8]) -> Data {
    let mut data = Data::default();
    data.seq[lane.index()] = [0; crate::data::STEPS];
    data.set_sequence(lane, values);
    data
}

/// `frames` of `pixel` in calls of at most `chunk` frames, inside `assert_no_alloc`.
pub(super) fn run(pixel: &mut Pixel, frames: usize, chunk: usize) -> [Vec<f32>; 2] {
    let mut out = [vec![0.0f32; frames], vec![0.0f32; frames]];
    let silence = vec![0.0f32; chunk.max(1)];
    let mut done = 0;
    while done < frames {
        let n = chunk.max(1).min(frames - done);
        let [l, r] = &mut out;
        assert_no_alloc(|| {
            pixel.process(
                [&silence[..n], &silence[..n]],
                [&mut l[done..done + n], &mut r[done..done + n]],
            );
        });
        done += n;
    }
    out
}

/// The playhead of `lane` in voice 0 after each of `frames` single-sample calls.
pub(super) fn trace(
    pixel: &mut Pixel,
    handle: &DataHandle,
    lane: Lane,
    frames: usize,
) -> Vec<Option<u8>> {
    let silence = [0.0f32; 1];
    let mut out = [[0.0f32; 1]; 2];
    (0..frames)
        .map(|_| {
            let [l, r] = &mut out;
            assert_no_alloc(|| pixel.process([&silence, &silence], [l, r]));
            handle.step(0, lane)
        })
        .collect()
}

/// Where a trace changes: the number of samples played when the new value showed, and the value.
pub(super) fn changes(trace: &[Option<u8>]) -> Vec<(usize, Option<u8>)> {
    trace
        .windows(2)
        .enumerate()
        .filter(|(_, w)| w[0] != w[1])
        .map(|(i, w)| (i + 2, w[1]))
        .collect()
}

pub(super) fn rms(x: &[f32]) -> f64 {
    (x.iter().map(|s| f64::from(*s).powi(2)).sum::<f64>() / x.len().max(1) as f64).sqrt()
}

/// The largest step between two neighbouring samples: about 0 for silence (the DC blocker's
/// slowly fading offset included), large for any tone.
pub(super) fn activity(x: &[f32]) -> f32 {
    x.windows(2).fold(0.0, |m, w| m.max((w[1] - w[0]).abs()))
}

pub(super) fn peak(x: &[f32]) -> f32 {
    x.iter().fold(0.0, |m, s| m.max(s.abs()))
}

/// The frequency of a periodic signal from its rising zero crossings (linearly interpolated).
pub(super) fn frequency(x: &[f32]) -> f64 {
    let mean = x.iter().map(|s| f64::from(*s)).sum::<f64>() / x.len() as f64;
    let mut crossings = Vec::new();
    for i in 1..x.len() {
        let (a, b) = (f64::from(x[i - 1]) - mean, f64::from(x[i]) - mean);
        if a < 0.0 && b >= 0.0 {
            crossings.push(i as f64 - 1.0 + a / (a - b));
        }
    }
    assert!(crossings.len() >= 3, "too few periods to measure");
    let periods = (crossings.len() - 1) as f64;
    f64::from(RATE) * periods / (crossings[crossings.len() - 1] - crossings[0])
}

/// The frequency of a (fractional) MIDI note.
pub(super) fn hz(note: f64) -> f64 {
    440.0 * ((note - 69.0) / 12.0).exp2()
}

/// The pitch difference of two frequencies in semitones.
pub(super) fn semitones(f: f64, reference: f64) -> f64 {
    12.0 * (f / reference).log2()
}

/// In-place radix-2 FFT.
fn fft(re: &mut [f64], im: &mut [f64]) {
    let n = re.len();
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j ^= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let angle = -2.0 * std::f64::consts::PI / len as f64;
        for start in (0..n).step_by(len) {
            for k in 0..len / 2 {
                let (wr, wi) = ((angle * k as f64).cos(), (angle * k as f64).sin());
                let (a, b) = (start + k, start + k + len / 2);
                let (tr, ti) = (re[b] * wr - im[b] * wi, re[b] * wi + im[b] * wr);
                re[b] = re[a] - tr;
                im[b] = im[a] - ti;
                re[a] += tr;
                im[a] += ti;
            }
        }
        len <<= 1;
    }
}

/// The power spectrum (one-sided, Hann window) of `x` (a power of two long).
pub(super) fn spectrum(x: &[f32]) -> Vec<f64> {
    let n = x.len();
    let mut re: Vec<f64> = (0..n)
        .map(|i| {
            let w = 0.5 - 0.5 * (2.0 * std::f64::consts::PI * i as f64 / n as f64).cos();
            f64::from(x[i]) * w
        })
        .collect();
    let mut im = vec![0.0; n];
    fft(&mut re, &mut im);
    (0..n / 2).map(|i| re[i] * re[i] + im[i] * im[i]).collect()
}

#[test]
#[ignore = "same-machine DSP comparison"]
fn dsp_baseline() {
    use komponist_device_core::testing::{Effect, baseline};
    const NAME: &str = "Minor Arp";
    let device = Effect::new(&crate::SPEC, || {
        let index = crate::presets::LIST
            .iter()
            .position(|p| p.name == NAME)
            .unwrap();
        Box::new(Pixel::with_data(
            crate::presets::preset_data(index).unwrap(),
        ))
    });
    baseline::report(device, NAME, &[60, 64, 67]);
}
