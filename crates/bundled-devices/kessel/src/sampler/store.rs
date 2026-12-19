//! The process-wide store: the hi-hat and ride recordings, trimmed and analysed, the
//! interpolation tables and the resynthesis models (loaded once, non-RT).

use std::sync::OnceLock;
#[cfg(test)]
use std::sync::atomic::{AtomicUsize, Ordering};

use super::decoding::{decode_file, decode_wav, embedded};
use super::{SOURCE_RATE, Set};
use crate::filter::undb;
use crate::resynth::{self, Model};

#[cfg(test)]
pub use super::decoding::embedded_bytes;

const ENVELOPE_WINDOW: usize = (0.01 * SOURCE_RATE) as usize;

/// One recording and its measured 10 ms RMS levels, computed off the audio thread.
pub struct Take {
    pub(super) samples: Box<[i16]>,
    envelope: Box<[f32]>,
}

impl Take {
    pub(super) fn level_at(&self, frame: usize) -> f32 {
        self.envelope
            .get(frame / ENVELOPE_WINDOW)
            .copied()
            .unwrap_or(0.0)
    }
}

/// One velocity layer: its round robins and the analysis of the first.
pub struct Layer {
    pub vel: f32,
    /// RMS level of the first 300 ms (dB).
    pub loud: f32,
    /// Late decay rate (dB/s, positive), from the −20 and −40 dB times.
    pub rate: f32,
    pub takes: Vec<Take>,
}

pub struct SampleSet {
    pub layers: Vec<Layer>,
}

impl SampleSet {
    /// Nearest layer and its gain for a velocity.
    pub(super) fn pick(&self, v: f32) -> (usize, f32) {
        let l = &self.layers;
        let n = l.len();
        let mut near = 0;
        for i in 1..n {
            if (l[i].vel - v).abs() < (l[near].vel - v).abs() {
                near = i;
            }
        }
        let loud = if n == 1 {
            l[0].loud + 20.0 * (v / l[0].vel).max(1e-3).log10()
        } else if v <= l[0].vel {
            l[0].loud + (v - l[0].vel) * (l[1].loud - l[0].loud) / (l[1].vel - l[0].vel)
        } else if v >= l[n - 1].vel {
            l[n - 1].loud
        } else {
            let i = (0..n - 1).find(|&i| v <= l[i + 1].vel).unwrap_or(n - 2);
            let w = (v - l[i].vel) / (l[i + 1].vel - l[i].vel);
            l[i].loud * (1.0 - w) + l[i + 1].loud * w
        };
        (near, undb(loud - l[near].loud))
    }
}

/// The crash recordings (edge hits, soft, middle and loud) and the velocities the analysis
/// gives them (spike round 4).
pub const CRASH_FILES: [&str; 3] = ["cr_edge_vl1_rr1", "cr_edge_vl3_rr1", "cr_edge_vl5_rr1"];
pub const CRASH_VELS: [f32; 3] = [0.3, 0.65, 1.0];
/// Partials of the crash model (round 4: N600 buys little over N300 for twice the CPU).
pub const CRASH_PARTIALS: usize = 300;
/// The tom recordings (Big Rusty Drums, centre hits, close mic): 14″, 18″ and 22″, soft, middle
/// and loud, and the velocities the analysis gives them (spike round 5).
pub const TOM_FILES: [[&str; 3]; 3] = [
    ["t14_vl1_rr1", "t14_vl4_rr1", "t14_vl6_rr1"],
    ["t18_vl1_rr1", "t18_vl5_rr1", "t18_vl8_rr1"],
    ["t22_vl1_rr1", "t22_vl4_rr1", "t22_vl7_rr1"],
];
pub const TOM_VELS: [f32; 3] = [0.3, 0.65, 1.0];
/// Partials per tom model (round 5).
pub const TOM_PARTIALS: usize = 60;
/// The solo clap recordings (VCSL, 44.1 kHz WAV), soft to loud, and their velocities.
pub const CLAP_FILES: [&str; 4] = [
    "SoloClap_vl1",
    "SoloClap_vl2",
    "SoloClap_vl3",
    "SoloClap_vl4",
];
pub const CLAP_VELS: [f32; 4] = [0.25, 0.5, 0.75, 1.0];
/// Partials of the clap model (round 5: the palm resonance needs few, the noise does the rest).
pub const CLAP_PARTIALS: usize = 8;

/// The decoded recordings and the resynthesis models.
pub struct Store {
    sets: Vec<SampleSet>,
    pub(super) tables: Tables,
    /// The crash's resynthesis model.
    pub crash: Model,
    /// The 14″, 18″ and 22″ toms' resynthesis models.
    pub toms: [Model; 3],
    /// The solo clap's resynthesis model, which every clapper plays.
    pub clap: Model,
}

impl Store {
    pub fn set(&self, s: Set) -> &SampleSet {
        &self.sets[s as usize]
    }

    /// Bytes of decoded audio and models in memory.
    #[cfg(test)]
    pub fn bytes(&self) -> usize {
        let audio: usize = self
            .sets
            .iter()
            .flat_map(|s| &s.layers)
            .flat_map(|l| &l.takes)
            .map(|take| size_of_val(&*take.samples) + size_of_val(&*take.envelope))
            .sum();
        audio
            + self.crash.bytes()
            + self.toms.iter().map(Model::bytes).sum::<usize>()
            + self.clap.bytes()
    }
}

static STORE: OnceLock<Result<Store, String>> = OnceLock::new();
#[cfg(test)]
static LOADS: AtomicUsize = AtomicUsize::new(0);

/// The process-wide store, loaded at the first call (non-RT). An error means a recording did not
/// decode (`build.rs` already refuses missing recordings and Git LFS pointers); it is written to
/// stderr once, and the parts that need the store stay silent.
pub fn store() -> Result<&'static Store, &'static str> {
    STORE
        .get_or_init(|| {
            #[cfg(test)]
            LOADS.fetch_add(1, Ordering::Relaxed);
            let store = load();
            if let Err(e) = &store {
                // Once per process, on the thread that creates the first instance (never the
                // audio thread); the bundle has no logger of its own, so stderr is what the host
                // and the bridge keep.
                eprintln!(
                    "komponist-kessel: the recordings did not load ({e}); the acoustic hi-hat, \
                     ride, crash, toms and clap stay silent"
                );
            }
            store
        })
        .as_ref()
        .map_err(String::as_str)
}

/// How often the store has been loaded in this process.
#[cfg(test)]
pub fn loads() -> usize {
    LOADS.load(Ordering::Relaxed)
}

fn load() -> Result<Store, String> {
    // The resynthesis analyses (one thread per recording) run while this thread decodes the
    // hi-hat and ride recordings.
    std::thread::scope(|scope| {
        let crash =
            scope.spawn(|| model(&CRASH_FILES, &CRASH_VELS, &resynth::CYMBAL, CRASH_PARTIALS));
        let toms = TOM_FILES
            .map(|f| scope.spawn(move || model(&f, &TOM_VELS, &resynth::DRUM, TOM_PARTIALS)));
        let clap = scope.spawn(|| model(&CLAP_FILES, &CLAP_VELS, &resynth::CLAP, CLAP_PARTIALS));
        let (sets, tables) = load_sets()?;
        let join = |h: std::thread::ScopedJoinHandle<'_, Result<Model, String>>| {
            h.join().map_err(|_| "the analysis panicked".to_string())?
        };
        let crash = join(crash)?;
        let [t0, t1, t2] = toms.map(join);
        let toms = [t0?, t1?, t2?];
        let clap = join(clap)?;
        Ok(Store {
            sets,
            tables,
            crash,
            toms,
            clap,
        })
    })
}

/// The interpolation tables, one per cut-off.
type Tables = Vec<SincTable>;

/// The short interpolator covers steps up to 4, with one table per quarter octave.
const SHORT_TABLES: usize = 9;
pub(super) const SHORT_TAPS: usize = 16;
/// Independent accumulators in the long-kernel inner loop.
pub(super) const TAP_GROUP: usize = 8;
const SHORT_PHASES: usize = 256;
/// Table 18 covers steps up to 2^(18/4) ≈ 22.63. The maximum supported step is 22.05
/// (44.1 kHz recordings, 8 kHz output, +24 semitones).
const TABLES: usize = 19;

/// One polyphase interpolation table, shared across every sampler.
pub(super) struct SincTable {
    weights: Box<[f32]>,
    taps: usize,
    phases: usize,
}

impl SincTable {
    pub(super) fn half_width(&self) -> usize {
        self.taps / 2 - 1
    }

    pub(super) fn row(&self, fraction: f64) -> &[f32] {
        let start = (fraction * self.phases as f64) as usize * self.taps;
        &self.weights[start..start + self.taps]
    }

    #[cfg(test)]
    pub(super) fn bytes(&self) -> usize {
        size_of_val(&*self.weights)
    }
}

/// The hi-hat and ride recordings and the interpolation tables.
fn load_sets() -> Result<(Vec<SampleSet>, Tables), String> {
    let mut sets = Vec::new();
    for s in Set::ALL {
        let (prefix, layers, top, rrs) = s.files();
        let names: Vec<(f32, Vec<String>)> = layers
            .iter()
            .map(|&l| {
                let takes = rrs
                    .iter()
                    .map(|r| format!("{prefix}_vl{l}_rr{r}"))
                    .collect();
                (f32::from(l) / top, takes)
            })
            .collect();
        let mut out = Vec::new();
        for (vel, takes) in names {
            let mut xs = Vec::new();
            for name in takes {
                let samples = trim(decode_file(&name)?);
                let envelope = envelope(&samples).into_boxed_slice();
                xs.push(Take { samples, envelope });
            }
            let (loud, rate) = analyse(&xs[0].samples, &xs[0].envelope);
            out.push(Layer {
                vel,
                loud,
                rate,
                takes: xs,
            });
        }
        sets.push(SampleSet { layers: out });
    }
    let tables = (0..TABLES)
        .map(|k| {
            if k < SHORT_TABLES {
                sinc_table(
                    0.97 * 2f32.powf(-(k as f32) / 4.0),
                    SHORT_TAPS,
                    SHORT_PHASES,
                )
            } else {
                let step = 2f32.powf(k as f32 / 4.0);
                // Keep the Blackman transition below output Nyquist. Quality is set in
                // output-frame units: scale the tap count up and the phase count down.
                let taps = ((26.0 * step).ceil() as usize).next_multiple_of(TAP_GROUP);
                let phases = ((SHORT_PHASES as f32 / step).ceil() as usize).next_power_of_two();
                sinc_table(0.78 / step, taps, phases)
            }
        })
        .collect();
    Ok((sets, tables))
}

/// The resynthesis model of the recordings `names` played at `vels`.
fn model(
    names: &[&str],
    vels: &[f32],
    cfg: &resynth::Cfg,
    partials: usize,
) -> Result<Model, String> {
    let layers = std::thread::scope(|scope| {
        let handles: Vec<_> = names
            .iter()
            .zip(vels)
            .map(|(name, &vel)| {
                scope.spawn(move || {
                    Ok(resynth::analyse(
                        &recording(name)?,
                        resynth::ANALYSIS_RATE,
                        vel,
                        cfg,
                    ))
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().map_err(|_| "the analysis panicked".to_string())?)
            .collect::<Result<Vec<_>, String>>()
    })?;
    Ok(Model::new(&layers.iter().collect::<Vec<_>>(), partials))
}

/// Recording `name` (a file stem in `samples/`) at [`resynth::ANALYSIS_RATE`], mono, cut to its
/// onset (non-RT: decodes and resamples).
pub fn recording(name: &str) -> Result<Vec<f32>, String> {
    let data = embedded(name)?;
    let x: Vec<f32> = if data.starts_with(b"RIFF") {
        decode_wav(data).map_err(|e| format!("{name}.wav: {e}"))?
    } else {
        decode_file(name)?
            .iter()
            .map(|v| f32::from(*v) / 32768.0)
            .collect()
    };
    Ok(resynth::to_48k(&resynth::trim_onset(&x, SOURCE_RATE)))
}

/// From 1 ms before the onset (−40 dB under the peak) to where the 10 ms RMS stays below −70 dB,
/// with a 5 ms fade at the end.
fn trim(x: Vec<i16>) -> Box<[i16]> {
    let peak = x.iter().map(|v| f32::from(*v).abs()).fold(0.0, f32::max);
    let on = x
        .iter()
        .position(|v| f32::from(*v).abs() > peak * 0.01)
        .unwrap_or(0)
        .saturating_sub((0.001 * SOURCE_RATE) as usize);
    let env = envelope(&x[on..]);
    let floor = peak * undb(-70.0);
    let end = env
        .iter()
        .rposition(|e| *e > floor)
        .map_or(x.len(), |i| (on + (i + 1) * ENVELOPE_WINDOW).min(x.len()));
    let mut y: Vec<i16> = x[on..end].to_vec();
    let fade = ((0.005 * SOURCE_RATE) as usize).min(y.len());
    let n = y.len();
    for (k, v) in y[n - fade..].iter_mut().enumerate() {
        *v = (f32::from(*v) * (1.0 - (k + 1) as f32 / fade as f32)) as i16;
    }
    y.into_boxed_slice()
}

/// 10 ms RMS windows.
fn envelope(x: &[i16]) -> Vec<f32> {
    x.chunks(ENVELOPE_WINDOW)
        .map(|c| (c.iter().map(|v| f32::from(*v).powi(2)).sum::<f32>() / c.len() as f32).sqrt())
        .collect()
}

/// Level of the first 300 ms (dB re full scale) and the late decay rate (dB/s).
fn analyse(x: &[i16], env: &[f32]) -> (f32, f32) {
    let n = x.len().min((0.3 * SOURCE_RATE) as usize);
    let rms = (x[..n]
        .iter()
        .map(|v| (f32::from(*v) / 32768.0).powi(2))
        .sum::<f32>()
        / n as f32)
        .sqrt();
    let top = env.iter().copied().fold(0.0, f32::max).max(1e-9);
    let after = |d: f32| {
        let at = env.iter().rposition(|e| *e > top * undb(-d)).unwrap_or(0);
        (at + 1) as f32 * 0.01
    };
    let (t20, t40) = (after(20.0), after(40.0));
    (20.0 * rms.max(1e-9).log10(), 20.0 / (t40 - t20).max(0.05))
}

/// Windowed-sinc table for a cut-off (fraction of Nyquist), rows normalized to unity gain.
fn sinc_table(cut: f32, taps: usize, phases: usize) -> SincTable {
    use std::f64::consts::PI;
    let mut t = vec![0.0f32; (phases + 1) * taps];
    for p in 0..=phases {
        let fr = p as f64 / phases as f64;
        let mut s = 0.0;
        for k in 0..taps {
            let x = k as f64 - (taps / 2 - 1) as f64 - fr;
            let a = PI * x * f64::from(cut);
            let sinc = if a.abs() < 1e-9 { 1.0 } else { a.sin() / a };
            let wn = (x + taps as f64 / 2.0) / taps as f64;
            let win = 0.42 - 0.5 * (2.0 * PI * wn).cos() + 0.08 * (4.0 * PI * wn).cos();
            let v = sinc * win.max(0.0);
            t[p * taps + k] = v as f32;
            s += v;
        }
        for k in 0..taps {
            t[p * taps + k] /= s as f32;
        }
    }
    SincTable {
        weights: t.into_boxed_slice(),
        taps,
        phases,
    }
}
