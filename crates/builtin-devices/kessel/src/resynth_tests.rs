//! The resynthesized parts against their CC0 recordings (spike rounds 4 and 5, internal notes).
//!
//! Hold-out: a model built from the soft and the loud recording only, played at the middle
//! recording's velocity, compared with the soft and loud recordings (it must lie between them)
//! and with the middle one, with the spike's tolerances.

use realfft::RealFftPlanner;

use crate::filter::Biquad;
use crate::resynth::{self, Controls, Model, Voice};
use crate::sampler::{self, SOURCE_RATE};

const FS: f32 = SOURCE_RATE;

/// Renders `model` struck once at `vel` for `secs` at the recordings' rate.
fn render(model: &'static Model, vel: f32, secs: f32) -> Vec<f32> {
    let mut v = Voice::new(model, FS);
    v.strike(vel, 1.0, Controls::default());
    let mut x = vec![0.0f32; (secs * FS) as usize];
    for c in x.chunks_mut(64) {
        v.render(c);
    }
    x
}

/// A model of the recordings `names` at `vels`, kept for the test's lifetime.
fn model(names: &[&str], vels: &[f32], cfg: &resynth::Cfg, n: usize) -> &'static Model {
    let layers: Vec<_> = names
        .iter()
        .zip(vels)
        .map(|(name, &vel)| {
            resynth::analyse(&sampler::recording(name).expect("recording"), FS, vel, cfg)
        })
        .collect();
    Box::leak(Box::new(Model::new(&layers.iter().collect::<Vec<_>>(), n)))
}

/// One octave band: time (s) from its peak to the last 10 ms frame above peak − 30 dB, its peak
/// relative to the loudest band (dB), and whether it never falls 33 dB (floor or still ringing).
#[derive(Clone, Copy, Debug)]
struct Band {
    t: f64,
    lvl: f64,
    floor: bool,
}

const OCTAVES: [(f64, f64); 6] = [
    (250.0, 500.0),
    (500.0, 1000.0),
    (1000.0, 2000.0),
    (2000.0, 4000.0),
    (4000.0, 8000.0),
    (8000.0, 16000.0),
];

/// Per-octave decay: Hann STFT of `n` every 10 ms, band power smoothed over 50 ms.
fn band_decay(x: &[f32], bands: &[(f64, f64); 6], n: usize) -> [Band; 6] {
    let hop = (0.01 * FS) as usize;
    let fft = RealFftPlanner::<f64>::new().plan_fft_forward(n);
    let (mut input, mut spec) = (fft.make_input_vec(), fft.make_output_vec());
    let bin = f64::from(FS) / n as f64;
    let mut tr: Vec<[f64; 6]> = Vec::new();
    let mut s = 0;
    while s + n <= x.len() {
        for (i, v) in input.iter_mut().enumerate() {
            let w = 0.5 - 0.5 * (2.0 * std::f64::consts::PI * i as f64 / n as f64).cos();
            *v = f64::from(x[s + i]) * w;
        }
        let _ = fft.process(&mut input, &mut spec);
        tr.push(std::array::from_fn(|b| {
            let (lo, hi) = bands[b];
            ((lo / bin) as usize..((hi / bin) as usize).min(n / 2))
                .map(|k| spec[k].norm_sqr())
                .sum()
        }));
        s += hop;
    }
    let sm: Vec<[f64; 6]> = (0..tr.len())
        .map(|i| {
            let (a, z) = (i.saturating_sub(2), (i + 3).min(tr.len()));
            std::array::from_fn(|b| tr[a..z].iter().map(|v| v[b]).sum::<f64>() / (z - a) as f64)
        })
        .collect();
    let peaks: [(usize, f64); 6] = std::array::from_fn(|b| {
        sm.iter()
            .enumerate()
            .fold((0, 0.0), |m, (i, v)| if v[b] > m.1 { (i, v[b]) } else { m })
    });
    let top = peaks.iter().map(|p| p.1).fold(1e-300, f64::max);
    std::array::from_fn(|b| {
        let (ip, pk) = peaks[b];
        let last = sm.iter().rposition(|v| v[b] > pk * 1e-3).unwrap_or(ip);
        let floor = !sm[ip..].iter().any(|v| v[b] < pk * 10f64.powf(-3.3));
        Band {
            t: (last - ip) as f64 * 0.01,
            lvl: 10.0 * (pk / top).max(1e-30).log10(),
            floor,
        }
    })
}

/// Time (s) from the loudest 10 ms frame to the last one above it − `drop` dB.
fn time_to_minus(x: &[f32], drop: f64) -> f64 {
    let fr = (0.01 * FS) as usize;
    let lv: Vec<f64> = x
        .chunks(fr)
        .map(|c| c.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>() / c.len() as f64)
        .collect();
    let (ip, mx) = lv
        .iter()
        .enumerate()
        .fold((0, 0.0), |a, (i, &v)| if v > a.1 { (i, v) } else { a });
    let last = lv
        .iter()
        .rposition(|&v| v > mx * 10f64.powf(-drop / 10.0))
        .unwrap_or(ip);
    (last - ip) as f64 * 0.01
}

/// Energy of the first `secs` (dB).
fn level(x: &[f32], secs: f32) -> f64 {
    let n = x.len().min((secs * FS) as usize);
    10.0 * (x[..n].iter().map(|v| f64::from(*v).powi(2)).sum::<f64>() + 1e-30).log10()
}

/// The 150 Hz high-pass the spike measured cymbals through (the recordings carry room rumble).
fn hp150(x: &[f32]) -> Vec<f32> {
    let mut q = [
        Biquad::highpass(150.0, 0.707, FS),
        Biquad::highpass(150.0, 0.707, FS),
    ];
    x.iter()
        .map(|&v| {
            let y = q[0].run(v);
            q[1].run(y)
        })
        .collect()
}

struct Measures {
    bands: [Band; 6],
    t20: f64,
    t40: f64,
}

fn cymbal_measures(x: &[f32]) -> Measures {
    let x = hp150(x);
    Measures {
        bands: band_decay(&x, &OCTAVES, 2048),
        t20: time_to_minus(&x, 20.0),
        t40: time_to_minus(&x, 40.0),
    }
}

/// The spike's check 1: `b` lies between `lo` and `hi`, times ±10 %, levels ±2 dB (bands within
/// 15 dB of the loudest and not floor-limited count).
fn between(b: &Measures, lo: &Measures, hi: &Measures) -> Vec<String> {
    const NAMES: [&str; 6] = ["250–500", "500–1k", "1–2k", "2–4k", "4–8k", "8–16k"];
    let counted = |x: &Band| x.lvl >= -15.0 && !x.floor;
    let tin = |x: f64, a: f64, c: f64| x >= a.min(c) * 0.9 && x <= a.max(c) * 1.1;
    let din = |x: f64, a: f64, c: f64| x >= a.min(c) - 2.0 && x <= a.max(c) + 2.0;
    let mut v = Vec::new();
    for j in 0..6 {
        let (x, a, c) = (b.bands[j], lo.bands[j], hi.bands[j]);
        if counted(&x) && counted(&a) && counted(&c) && !tin(x.t, a.t, c.t) {
            v.push(format!(
                "{} decay {:.2} s ({:.2}, {:.2})",
                NAMES[j], x.t, a.t, c.t
            ));
        }
        if a.lvl.max(c.lvl) >= -30.0 && !din(x.lvl, a.lvl, c.lvl) {
            v.push(format!(
                "{} level {:.1} dB ({:.1}, {:.1})",
                NAMES[j], x.lvl, a.lvl, c.lvl
            ));
        }
    }
    if !tin(b.t20, lo.t20, hi.t20) {
        v.push(format!(
            "−20 dB {:.2} s ({:.2}, {:.2})",
            b.t20, lo.t20, hi.t20
        ));
    }
    if !tin(b.t40, lo.t40, hi.t40) {
        v.push(format!(
            "−40 dB {:.2} s ({:.2}, {:.2})",
            b.t40, lo.t40, hi.t40
        ));
    }
    v
}

#[test]
fn the_crash_hold_out_lies_between_its_recordings() {
    use sampler::{CRASH_FILES as F, CRASH_PARTIALS, CRASH_VELS as V};
    let m = model(
        &[F[0], F[2]],
        &[V[0], V[2]],
        &resynth::CYMBAL,
        CRASH_PARTIALS,
    );
    let secs = 6.0;
    let recs: Vec<Vec<f32>> = F
        .iter()
        .map(|f| {
            let x = sampler::recording(f).expect("recording");
            x[..x.len().min((secs * FS) as usize)].to_vec()
        })
        .collect();
    let b = render(m, V[1], secs);
    let (mb, ms): (Measures, Vec<Measures>) = (
        cymbal_measures(&b),
        recs.iter().map(|x| cymbal_measures(x)).collect(),
    );
    for (name, m) in [
        ("soft", &ms[0]),
        ("middle", &ms[1]),
        ("loud", &ms[2]),
        ("hold-out", &mb),
    ] {
        eprintln!(
            "{name:8} t20 {:.2} t40 {:.2} bands {:?}",
            m.t20,
            m.t40,
            m.bands
                .map(|b| (format!("{:.2}", b.t), format!("{:.1}", b.lvl), b.floor))
        );
    }
    let bad = between(&mb, &ms[0], &ms[2]);
    assert!(bad.is_empty(), "crash hold-out: {}", bad.join("; "));
    // The level lies between the neighbours too (the middle recording itself is 4 dB above
    // their dB mean: velocity does not map to level linearly, and the hold-out cannot know).
    let (lb, lo, hi) = (level(&b, 2.0), level(&recs[0], 2.0), level(&recs[2], 2.0));
    assert!(
        lb > lo && lb < hi,
        "crash hold-out level {lb:.1} dB ({lo:.1}, {hi:.1})"
    );
}

#[test]
fn a_choked_crash_falls_40_db_within_a_second() {
    let store = sampler::store().expect("recordings");
    let mut v = Voice::new(&store.crash, FS);
    v.strike(0.8, 1.0, Controls::default());
    let block = |v: &mut Voice, secs: f32| {
        let mut x = vec![0.0f32; (secs * FS) as usize];
        for c in x.chunks_mut(64) {
            v.render(c);
        }
        x
    };
    let before = block(&mut v, 0.5);
    let rms = |x: &[f32]| (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt();
    let at = rms(&before[before.len() - 441..]);
    v.choke(0.5);
    let after = block(&mut v, 1.5);
    let t = after
        .chunks(441)
        .position(|c| rms(c) < at * 0.01)
        .map_or(f32::INFINITY, |i| i as f32 * 0.01);
    assert!((0.3..=1.0).contains(&t), "−40 dB after {t:.2} s");
}
