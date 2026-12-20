//! The process-wide store: the hi-hat and ride recordings, trimmed and analysed, the
//! interpolation tables and the resynthesis models (loaded once, non-RT).

use std::panic::{AssertUnwindSafe, catch_unwind};
#[cfg(test)]
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};
use std::thread;

use super::decoding::{decode_flac, decode_wav, embedded};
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
    sets: Vec<Option<SampleSet>>,
    pub(super) tables: Tables,
    /// The crash's resynthesis model.
    pub crash: Option<Model>,
    /// The 14″, 18″ and 22″ toms' resynthesis models.
    pub toms: [Option<Model>; 3],
    /// The solo clap's resynthesis model, which every clapper plays.
    pub clap: Option<Model>,
    pub warnings: Vec<String>,
}

impl Store {
    pub(super) fn set(&self, s: Set) -> Option<&SampleSet> {
        self.sets[s as usize].as_ref()
    }

    /// Bytes of decoded audio and models in memory.
    #[cfg(test)]
    pub fn bytes(&self) -> usize {
        let audio: usize = self
            .sets
            .iter()
            .flatten()
            .flat_map(|s| &s.layers)
            .flat_map(|l| &l.takes)
            .map(|take| size_of_val(&*take.samples) + size_of_val(&*take.envelope))
            .sum();
        audio
            + self
                .toms
                .iter()
                .chain([&self.crash, &self.clap])
                .flatten()
                .map(Model::bytes)
                .sum::<usize>()
    }
}

static STORE: OnceLock<Result<Store, String>> = OnceLock::new();
#[cfg(test)]
static LOADS: AtomicUsize = AtomicUsize::new(0);

/// The process-wide store, loaded at the first call (non-RT). A worker panic fails the load.
/// Recording errors disable only the affected acoustic part and remain available to the host.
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
    load_from(embedded)
}

fn load_from(read: impl Fn(&str) -> Result<&'static [u8], String> + Sync) -> Result<Store, String> {
    let [t0, t1, t2] = TOM_FILES
        .each_ref()
        .map(|files| (&files[..], &TOM_VELS[..], &resynth::DRUM, TOM_PARTIALS));
    let groups = [
        (
            "crash",
            (
                &CRASH_FILES[..],
                &CRASH_VELS[..],
                &resynth::CYMBAL,
                CRASH_PARTIALS,
            ),
        ),
        ("tom 1", t0),
        ("tom 2", t1),
        ("tom 3", t2),
        (
            "clap",
            (
                &CLAP_FILES[..],
                &CLAP_VELS[..],
                &resynth::CLAP,
                CLAP_PARTIALS,
            ),
        ),
    ];
    let jobs: Vec<_> = groups
        .iter()
        .flat_map(|&(_, (files, velocities, cfg, _))| {
            files
                .iter()
                .zip(velocities)
                .map(move |(&name, &vel)| (name, vel, cfg))
        })
        .collect();
    let available = thread::available_parallelism().map_or(1, |n| n.get());
    let ((sets, tables, mut warnings), layers) = load_in_parallel(
        &jobs,
        available,
        |&(name, vel, cfg)| {
            recording_from(name, &read)
                .map(|x| resynth::analyse(&x, resynth::ANALYSIS_RATE, vel, cfg))
        },
        || load_sets(&read),
    )?;

    let mut layers = layers.iter();
    let [crash, t0, t1, t2, clap] = groups.map(|(part, (files, _, _, partials))| {
        let group: Vec<_> = layers.by_ref().take(files.len()).collect();
        match group
            .into_iter()
            .map(Result::as_ref)
            .collect::<Result<Vec<_>, _>>()
        {
            Ok(layers) => Some(Model::new(&layers, partials)),
            Err(error) => {
                warnings.push(warning(part, error));
                None
            }
        }
    });
    Ok(Store {
        sets,
        tables,
        crash,
        toms: [t0, t1, t2],
        clap,
        warnings,
    })
}

/// Limit concurrent analysis scratch space even on machines with many logical CPUs.
const MAX_LOAD_THREADS: usize = 6;

/// One scoped group shared by all recordings. The loading thread decodes the playback sets
/// while the other threads analyse layers, then helps finish the queue. Results stay in input
/// order so every kit receives the same layers regardless of which analysis finishes first.
fn load_in_parallel<J: Sync, T: Send, S>(
    jobs: &[J],
    available: usize,
    analyse: impl Fn(&J) -> T + Sync,
    load_sets: impl FnOnce() -> S,
) -> Result<(S, Vec<T>), String> {
    let lanes = available.min(MAX_LOAD_THREADS).min(jobs.len()).max(1);
    let mut results: Vec<_> = (0..jobs.len()).map(|_| None).collect();
    let sets = {
        let pending = Mutex::new(jobs.iter().zip(&mut results));
        let work = || {
            loop {
                // Claim exactly one slot under the lock and release it before the analysis.
                let next = pending.lock().unwrap().next();
                let Some((job, result)) = next else {
                    break;
                };
                *result = Some(analyse(job));
            }
        };
        thread::scope(|scope| {
            let workers: Vec<_> = (1..lanes).map(|_| scope.spawn(work)).collect();
            let sets = load_sets();
            let mut panicked = catch_unwind(AssertUnwindSafe(work)).is_err();
            for worker in workers {
                panicked |= worker.join().is_err();
            }
            if panicked {
                return Err(String::from("the analysis panicked"));
            }
            Ok(sets)
        })?
    };
    let layers = results
        .into_iter()
        .map(|result| result.expect("each analysis completed"))
        .collect();
    Ok((sets, layers))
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

/// Load the two recorded cymbals independently. An incomplete instrument is disabled.
fn load_sets(
    read: &impl Fn(&str) -> Result<&'static [u8], String>,
) -> (Vec<Option<SampleSet>>, Tables, Vec<String>) {
    let mut warnings = Vec::new();
    let mut sets = Vec::with_capacity(Set::ALL.len());
    let (hats, ride) = Set::ALL.split_at(Set::Bow as usize);
    for (part, group) in [("hi-hat", hats), ("ride", ride)] {
        let decoded = group
            .iter()
            .map(|&set| load_set(set, read))
            .collect::<Result<Vec<_>, _>>();
        match decoded {
            Ok(decoded) => sets.extend(decoded.into_iter().map(Some)),
            Err(error) => {
                warnings.push(warning(part, &error));
                sets.resize_with(sets.len() + group.len(), || None);
            }
        }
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
    (sets, tables, warnings)
}

fn load_set(
    set: Set,
    read: &impl Fn(&str) -> Result<&'static [u8], String>,
) -> Result<SampleSet, String> {
    let (prefix, layers, top, rrs) = set.files();
    let mut out = Vec::new();
    for &layer in layers {
        let mut takes = Vec::new();
        for &rr in rrs {
            let name = format!("{prefix}_vl{layer}_rr{rr}");
            let samples =
                trim(decode_flac(read(&name)?).map_err(|error| format!("{name}.flac: {error}"))?);
            let envelope = envelope(&samples).into_boxed_slice();
            takes.push(Take { samples, envelope });
        }
        let (loud, rate) = analyse(&takes[0].samples, &takes[0].envelope);
        out.push(Layer {
            vel: f32::from(layer) / top,
            loud,
            rate,
            takes,
        });
    }
    Ok(SampleSet { layers: out })
}

fn warning(part: &str, error: &str) -> String {
    format!("Acoustic {part} is unavailable. The recording could not be loaded ({error}).")
}

/// Recording `name` (a file stem in `samples/`) at [`resynth::ANALYSIS_RATE`], mono, cut to its
/// onset (non-RT: decodes and resamples).
#[cfg(test)]
pub fn recording(name: &str) -> Result<Vec<f32>, String> {
    recording_from(name, &embedded)
}

fn recording_from(
    name: &str,
    read: &impl Fn(&str) -> Result<&'static [u8], String>,
) -> Result<Vec<f32>, String> {
    let data = read(name)?;
    let x: Vec<f32> = if data.starts_with(b"RIFF") {
        decode_wav(data).map_err(|e| format!("{name}.wav: {e}"))?
    } else {
        decode_flac(data)
            .map_err(|e| format!("recording {name}: {e}"))?
            .iter()
            .map(|v| f32::from(*v) / 32768.0)
            .collect()
    };
    if x.is_empty() {
        return Err(format!("{name}: no audio"));
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workers_share_the_queue_within_the_limit_and_keep_input_order() {
        use std::sync::Condvar;
        use std::time::Duration;

        let jobs = std::array::from_fn::<_, 16, _>(|i| i);
        for (available, expected) in [(1, 1), (2, 2), (32, MAX_LOAD_THREADS)] {
            let running = AtomicUsize::new(0);
            let peak = AtomicUsize::new(0);
            let arrived = Mutex::new(0);
            let first_batch = Condvar::new();
            let analyse = |&job: &usize| {
                let active = running.fetch_add(1, Ordering::SeqCst) + 1;
                peak.fetch_max(active, Ordering::SeqCst);
                if job < expected {
                    // Hold the first jobs until every lane has picked one up.
                    let mut arrived = arrived.lock().unwrap();
                    *arrived += 1;
                    first_batch.notify_all();
                    let (_arrived, timeout) = first_batch
                        .wait_timeout_while(arrived, Duration::from_secs(5), |count| {
                            *count < expected
                        })
                        .unwrap();
                    assert!(
                        !timeout.timed_out(),
                        "expected {expected} concurrent analyses"
                    );
                }
                running.fetch_sub(1, Ordering::SeqCst);
                job * 2
            };
            let (sets, layers) = load_in_parallel(&jobs, available, analyse, || "sets").unwrap();
            assert_eq!(peak.load(Ordering::SeqCst), expected);
            assert_eq!(layers, jobs.map(|i| i * 2));
            assert_eq!(sets, "sets");
        }
    }

    #[test]
    fn analysis_errors_stay_in_their_recording_slots() {
        let finished = AtomicUsize::new(0);
        let result = load_in_parallel(
            &[0, 1, 2],
            2,
            |&job| {
                finished.fetch_add(1, Ordering::Relaxed);
                match job {
                    1 => Err("first failing recording"),
                    2 => Err("second failing recording"),
                    _ => Ok(job),
                }
            },
            || (),
        )
        .unwrap()
        .1;
        assert_eq!(
            result,
            [
                Ok(0),
                Err("first failing recording"),
                Err("second failing recording")
            ]
        );
        assert_eq!(finished.load(Ordering::Relaxed), 3);
    }

    #[test]
    fn recording_decode_failures_disable_only_their_acoustic_parts() {
        use crate::engine::{Art, Engine};
        use crate::params::ModelKind;
        use komponist_model::params::ParamId;

        static PARTIAL: OnceLock<Store> = OnceLock::new();
        let store = PARTIAL.get_or_init(|| {
            load_from(|name| match name {
                "ride_bow_vl1_rr2" | "t18_vl1_rr1" | "SoloClap_vl1" => Ok(b"fLaC broken recording"),
                _ => embedded(name),
            })
            .unwrap()
        });
        assert_eq!(store.warnings.len(), 3);
        for (part, file) in [
            ("ride", "ride_bow_vl1_rr2"),
            ("tom 2", "t18_vl1_rr1"),
            ("clap", "SoloClap_vl1"),
        ] {
            assert!(
                store
                    .warnings
                    .iter()
                    .any(|message| message.contains(part) && message.contains(file))
            );
        }

        let render = |art, params: &[(&str, f64)]| {
            let mut engine = Engine::with_store(48_000.0, Some(store));
            for (id, value) in [("kit_room", 0.0), ("kit_resonance", 0.0)]
                .into_iter()
                .chain(params.iter().copied())
            {
                let wire = crate::SPEC.wire(&ParamId::new(id)).unwrap();
                engine.set_param(wire as usize, value);
            }
            let mut left = [0.0; 512];
            let mut right = [0.0; 512];
            assert_no_alloc::assert_no_alloc(|| {
                engine.strike(art, 110);
                engine.process([&mut left, &mut right]);
            });
            left.into_iter()
                .chain(right)
                .map(f32::abs)
                .fold(0.0, f32::max)
        };
        let acoustic = ModelKind::Acoustic as u8 as f64;
        for (art, param) in [
            (Art::Bow, "ride_model"),
            (Art::Bell, "ride_model"),
            (Art::Tom(1), "toms_model"),
            (Art::Clap, "snare_model"),
        ] {
            assert_eq!(render(art, &[(param, acoustic)]), 0.0, "{art:?}");
            assert!(
                render(art, &[(param, ModelKind::Analog as u8 as f64)]) > 1e-4,
                "{art:?}"
            );
        }
        for (art, param) in [
            (Art::Closed, "hats_model"),
            (Art::Crash, "crash_model"),
            (Art::Tom(0), "toms_model"),
            (Art::Tom(2), "toms_model"),
            (Art::Snare, "snare_model"),
        ] {
            assert!(render(art, &[(param, acoustic)]) > 1e-4, "{art:?}");
        }
        // Tuning another tom toward the missing size still plays its own available model.
        assert!(
            render(
                Art::Tom(0),
                &[("toms_model", acoustic), ("tom1_tune", -7.0)]
            ) > 1e-4
        );
    }

    /// Run this test by itself in a fresh process for each sample of the cold-load benchmark.
    #[test]
    #[ignore = "cold-load benchmark: run by itself in release mode"]
    fn measure_cold_store_load() {
        assert_eq!(loads(), 0, "use a fresh test process");
        let parallelism = std::thread::available_parallelism().map_or(1, |n| n.get());
        let start = std::time::Instant::now();
        let _ = store().expect("the recordings load");
        let elapsed_ms = start.elapsed().as_secs_f64() * 1000.0;
        assert_eq!(loads(), 1);
        eprintln!("Kessel cold store: {elapsed_ms:.3} ms, available parallelism: {parallelism}");
    }
}
