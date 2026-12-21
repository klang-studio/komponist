//! Kessel's tests (concept §7), by what they check: `contract`, `acoustics`, `transitions`
//! (model switches and retriggers), `stop` (panic and chokes), `lifecycle` (activation, reset,
//! sample rate, sleep), `resonance`, `room` and `performance`; the helpers they share are here.

use std::collections::BTreeMap;

use komponist_device_core::InternalProcessor;
use komponist_device_core::testing::{RATE, assert_processor_does_not_allocate};
use komponist_i18n::Lang;
use komponist_model::params::layout::CellParam;
use komponist_model::params::{ParamContext, ParamId};

use crate::engine::{Art, Engine};
use crate::layout::TOM_VIEW;
use crate::params::{BLOCK, Obj, engine_parameters};
use crate::{SPEC, dsp};

#[cfg(debug_assertions)]
#[global_allocator]
static ALLOCATOR: assert_no_alloc::AllocDisabler = assert_no_alloc::AllocDisabler;

mod acoustics;
mod contract;
mod fm;
mod lifecycle;
mod partition;
mod performance;
mod random;
mod resonance;
mod room;
mod state;
mod stop;
mod transitions;

/// An engine at `rate` with `set` applied (model id, plain value).
pub(crate) fn engine_with(rate: f32, set: &[(&str, f64)]) -> Engine {
    let mut e = Engine::new(rate);
    for (key, value) in set {
        let index = SPEC
            .wire(&ParamId::new(*key))
            .unwrap_or_else(|| panic!("no {key}")) as usize;
        e.set_param(index, SPEC.params()[index].snap(*value));
    }
    e
}

/// Renders `frames` of stereo output, inside `assert_no_alloc`.
pub(crate) fn render(e: &mut Engine, frames: usize) -> [Vec<f32>; 2] {
    let mut l = vec![0.0; frames];
    let mut r = vec![0.0; frames];
    assert_no_alloc::assert_no_alloc(|| {
        let mut at = 0;
        while at < frames {
            let n = (frames - at).min(256);
            e.process([&mut l[at..at + n], &mut r[at..at + n]]);
            at += n;
        }
    });
    [l, r]
}

/// The mono sum.
pub(crate) fn mono(x: &[Vec<f32>; 2]) -> Vec<f32> {
    x[0].iter().zip(&x[1]).map(|(a, b)| 0.5 * (a + b)).collect()
}

pub(crate) fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
}

/// A strike of `art` at MIDI velocity `vel`, then `frames` of output (mono).
pub(crate) fn strike(e: &mut Engine, art: Art, vel: u8, frames: usize) -> Vec<f32> {
    assert_no_alloc::assert_no_alloc(|| e.strike(art, vel));
    mono(&render(e, frames))
}

/// Magnitude spectrum (Blackman–Harris window) of `x`, padded to a power of two.
fn spectrum(x: &[f32]) -> Vec<f32> {
    let n = x.len().next_power_of_two();
    let mut buf = vec![0.0f32; n];
    let m = x.len() as f32;
    for (i, (b, v)) in buf.iter_mut().zip(x).enumerate() {
        let t = 2.0 * std::f32::consts::PI * i as f32 / m;
        let w = 0.35875 - 0.48829 * t.cos() + 0.14128 * (2.0 * t).cos() - 0.01168 * (3.0 * t).cos();
        *b = v * w;
    }
    let fft = realfft::RealFftPlanner::<f32>::new().plan_fft_forward(n);
    let mut out = fft.make_output_vec();
    fft.process(&mut buf, &mut out).unwrap();
    out.iter().map(|c| c.norm()).collect()
}

/// Spectral centroid (Hz) of `x` at `RATE`.
fn centroid(x: &[f32]) -> f32 {
    let s = spectrum(x);
    let bin = RATE / (2 * (s.len() - 1)) as f32;
    let (mut a, mut b) = (0.0, 0.0);
    for (k, m) in s.iter().enumerate() {
        a += k as f32 * bin * m * m;
        b += m * m;
    }
    a / b.max(1e-30)
}

/// RMS of 10 ms windows, in dB.
fn envelope_db(x: &[f32]) -> Vec<f32> {
    x.chunks((RATE / 100.0) as usize)
        .map(|c| 20.0 * rms(c).max(1e-12).log10())
        .collect()
}

/// The frequency of the strongest component between `lo` and `hi` (Hz), by a fine Goertzel scan.
fn peak_freq(x: &[f32], lo: f32, hi: f32) -> f32 {
    let mut best = (0.0, lo);
    let mut f = lo;
    while f <= hi {
        let w = 2.0 * std::f64::consts::PI * f64::from(f) / f64::from(RATE);
        let (mut re, mut im) = (0.0f64, 0.0f64);
        for (i, v) in x.iter().enumerate() {
            let a = w * i as f64;
            re += f64::from(*v) * a.cos();
            im += f64::from(*v) * a.sin();
        }
        let p = re * re + im * im;
        if p > best.0 {
            best = (p, f);
        }
        f *= 2f32.powf(0.5 / 1200.0);
    }
    best.1
}

fn cents(a: f32, b: f32) -> f32 {
    1200.0 * (a / b).log2()
}

/// Two renders of the same strikes, with one parameter changed in the second.
fn differs(base: &[(&str, f64)], change: (&str, f64), art: Art) -> f32 {
    let mut a = engine_with(RATE, base);
    let mut changed: Vec<(&str, f64)> = base.to_vec();
    changed.push(change);
    let mut b = engine_with(RATE, &changed);
    let ya = strike(&mut a, art, 110, 24_000);
    let yb = strike(&mut b, art, 110, 24_000);
    ya.iter()
        .zip(&yb)
        .map(|(p, q)| (p - q).abs())
        .fold(0.0, f32::max)
}

/// BS.1770 K-weighted loudness (48 kHz) of `x`, ungated (dB).
fn k_loudness(x: &[f32]) -> f32 {
    use crate::filter::Biquad;
    let mut s1 = Biquad::raw(
        [1.535_124_9, -2.691_696_2, 1.198_392_8],
        [-1.690_659_3, 0.732_480_8],
    );
    let mut s2 = Biquad::raw([1.0, -2.0, 1.0], [-1.990_047_5, 0.990_072_25]);
    let acc: f64 = x
        .iter()
        .map(|v| f64::from(s2.run(s1.run(*v))).powi(2))
        .sum();
    (-0.691 + 10.0 * (acc / x.len().max(1) as f64).max(1e-20).log10()) as f32
}

/// Every key of the note map.
const EVERY_KEY: [u8; 14] = [36, 38, 40, 37, 39, 48, 45, 43, 42, 46, 44, 51, 53, 49];

/// The model parameters of every part, all set to `model`.
fn every_model(model: f64) -> Vec<(&'static str, f64)> {
    [
        "kick_model",
        "snare_model",
        "toms_model",
        "hats_model",
        "ride_model",
        "crash_model",
    ]
    .map(|key| (key, model))
    .to_vec()
}

/// A DSP activated at `RATE` with `set` applied (model id, plain value).
fn dsp_with(set: &[(&str, f64)]) -> Box<dyn komponist_device_core::Dsp> {
    let mut d = dsp();
    for (key, value) in set {
        let index = SPEC.wire(&ParamId::new(*key)).unwrap() as usize;
        d.set_param(index, SPEC.params()[index].snap(*value));
    }
    d.activate(RATE);
    d
}

/// `frames` of a DSP's output (mono), inside `assert_no_alloc`.
fn run(d: &mut dyn komponist_device_core::Dsp, frames: usize) -> Vec<f32> {
    let mut l = vec![0.0; frames];
    let mut r = vec![0.0; frames];
    assert_no_alloc::assert_no_alloc(|| {
        for (l, r) in l.chunks_mut(256).zip(r.chunks_mut(256)) {
            d.process([&[], &[]], [l, r]);
        }
    });
    mono(&[l, r])
}

/// The largest step between neighbouring samples.
fn largest_step(y: &[f32]) -> f32 {
    y.windows(2)
        .map(|w| (w[1] - w[0]).abs())
        .fold(0.0, f32::max)
}

/// A DSP with `set` applied before its activation at `rate` and a reset, as the host does.
fn activated_at(rate: f32, set: &[(&str, f64)]) -> Box<dyn komponist_device_core::Dsp> {
    let mut d = dsp();
    for (key, value) in set {
        let index = SPEC.wire(&ParamId::new(*key)).unwrap() as usize;
        d.set_param(index, SPEC.params()[index].snap(*value));
    }
    d.activate(rate);
    d.reset();
    d
}

/// `frames` of a DSP's stereo output.
fn run_stereo(d: &mut dyn komponist_device_core::Dsp, frames: usize) -> [Vec<f32>; 2] {
    let mut l = vec![0.0; frames];
    let mut r = vec![0.0; frames];
    for (l, r) in l.chunks_mut(256).zip(r.chunks_mut(256)) {
        d.process([&[], &[]], [l, r]);
    }
    [l, r]
}

/// The dry kit: no room, overheads or sympathetic resonance.
const DRY: [(&str, f64); 3] = [
    ("kit_room", 0.0),
    ("kit_overheads", -24.0),
    ("kit_resonance", 0.0),
];

#[test]
#[ignore = "same-machine DSP comparison"]
fn dsp_baseline() {
    use komponist_device_core::testing::{Effect, baseline};
    let device = Effect::new(&crate::SPEC, crate::dsp);
    baseline::report(device, "Studio", &[36, 38, 42, 49]);
    baseline::report(device, "Circuit", &[36, 38, 46]);
    baseline::report(device, "Digital", &[36, 38, 45, 51]);
}
