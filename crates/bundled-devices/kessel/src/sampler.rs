//! The recordings (Karoryfer Samples: Unruly Drums, Unruly Cymbals and Big Rusty Drums, close
//! mics; VCSL solo claps; all CC0): a process-wide store, and the player of the acoustic hi-hat
//! and ride.
//!
//! - Store: the files in `samples/` (FLAC, the claps WAV) are compiled into the binary and
//!   decoded once per process on the first activation (never on the audio thread), shared by
//!   every instance. The hi-hat and ride recordings are trimmed (onset, tail below −70 dB) and
//!   kept as 16-bit mono at their recorded 44.1 kHz. The crash, tom and clap recordings are only
//!   analysed for their resynthesis ([`crate::resynth`]); the store keeps the models, not the
//!   audio.
//! - Velocity: the nearest recorded layer, with a gain that follows the layers' loudness
//!   (interpolated in dB between neighbouring layers, extrapolated below the softest); the round
//!   robins of a layer take turns.
//! - Tuning and rate: resampling with a 16-tap windowed-sinc interpolator (Blackman); its
//!   cut-off drops when playing faster than recorded, so tuning up does not alias.
//! - Decay: an extra exponential fade after 50 ms (only shortening; lengthening a recording
//!   raises its noise floor). Brightness: a gentle shelf around 2 kHz. Choke: a short
//!   exponential ramp.
//! - Hi-hat: the opening crossfades between loose, quarter, half and open recordings; the
//!   pressure of a closed hit between loose, closed and tight, tip and shoulder blend; a closed
//!   or pedal hit chokes the ringing open recordings.
//!
//! Spike round 4, approach A (internal notes).

use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::filter::undb;
use crate::resynth::{self, Model};

mod files {
    include!(concat!(env!("OUT_DIR"), "/files.rs"));
}

/// The rate of the recordings.
pub const SOURCE_RATE: f32 = 44_100.0;

/// A recorded articulation.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Set {
    ClosedTip,
    ClosedShank,
    Tight,
    Loose,
    Quarter,
    Half,
    Open,
    Pedal,
    Bow,
    Bell,
}

impl Set {
    pub const ALL: [Set; 10] = [
        Set::ClosedTip,
        Set::ClosedShank,
        Set::Tight,
        Set::Loose,
        Set::Quarter,
        Set::Half,
        Set::Open,
        Set::Pedal,
        Set::Bow,
        Set::Bell,
    ];

    /// File prefix, recorded layers, the highest layer number of the original library, round
    /// robins.
    fn files(self) -> (&'static str, &'static [u8], f32, &'static [u8]) {
        const HAT: &[u8] = &[2, 3];
        match self {
            Set::ClosedTip => ("hh_closed_tip", &[1, 3, 5, 7], 7.0, HAT),
            Set::ClosedShank => ("hh_closed_shank", &[1, 3, 4, 6], 6.0, HAT),
            Set::Tight => ("hh_tight_tip", &[1, 3, 4, 6], 6.0, HAT),
            Set::Loose => ("hh_loose_tip", &[1, 3, 4, 6], 6.0, HAT),
            Set::Quarter => ("hh_quarter_tip", &[1, 3, 4, 6], 6.0, HAT),
            Set::Half => ("hh_half_tip", &[1, 3, 4, 6], 6.0, HAT),
            Set::Open => ("hh_open_tip", &[1, 3, 5, 7], 7.0, HAT),
            Set::Pedal => ("hh_footchik", &[1, 3, 4, 6], 6.0, HAT),
            Set::Bow => ("ride_bow", &[1, 3, 6, 8], 8.0, HAT),
            Set::Bell => ("ride_bell", &[1, 3, 4, 6], 6.0, HAT),
        }
    }

    /// The hi-hat recordings a closed or pedal hit chokes.
    pub fn opened(self) -> bool {
        matches!(self, Set::Loose | Set::Quarter | Set::Half | Set::Open)
    }
}

/// One velocity layer: its round robins and the analysis of the first.
pub struct Layer {
    pub vel: f32,
    /// RMS level of the first 300 ms (dB).
    pub loud: f32,
    /// Late decay rate (dB/s, positive), from the −20 and −40 dB times.
    pub rate: f32,
    pub takes: Vec<Box<[i16]>>,
}

pub struct SampleSet {
    pub layers: Vec<Layer>,
}

impl SampleSet {
    /// Nearest layer and its gain for a velocity.
    fn pick(&self, v: f32) -> (usize, f32) {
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

const TAPS: usize = 16;
const PHASES: usize = 256;
/// Sinc tables, a quarter octave of cut-off apart: table k cuts at 0.97 · 2^(−k/4) of Nyquist.
const TABLES: usize = 12;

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
    tables: Vec<Box<[f32]>>,
    /// The crash's resynthesis model.
    pub crash: Model,
    /// The 14″, 18″ and 22″ toms' resynthesis models.
    pub toms: [Model; 3],
    /// The solo clap's resynthesis model, which every clapper plays.
    pub clap: Model,
    /// Bytes of decoded audio and models in memory.
    pub bytes: usize,
}

impl Store {
    pub fn set(&self, s: Set) -> &SampleSet {
        &self.sets[s as usize]
    }
}

static STORE: OnceLock<Result<Store, String>> = OnceLock::new();
static LOADS: AtomicUsize = AtomicUsize::new(0);

/// The process-wide store, loaded at the first call (non-RT). An error means a recording did not
/// decode (`build.rs` already refuses missing recordings and Git LFS pointers); it is written to
/// stderr once, and the parts that need the store stay silent.
pub fn store() -> Result<&'static Store, &'static str> {
    STORE
        .get_or_init(|| {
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
pub fn loads() -> usize {
    LOADS.load(Ordering::Relaxed)
}

/// The compressed size of the embedded recordings.
pub fn embedded_bytes() -> usize {
    files::FILES.iter().map(|(_, b)| b.len()).sum()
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
        let (sets, tables, bytes) = load_sets()?;
        let join = |h: std::thread::ScopedJoinHandle<'_, Result<Model, String>>| {
            h.join().map_err(|_| "the analysis panicked".to_string())?
        };
        let crash = join(crash)?;
        let [t0, t1, t2] = toms.map(join);
        let toms = [t0?, t1?, t2?];
        let clap = join(clap)?;
        let bytes =
            bytes + crash.bytes() + toms.iter().map(Model::bytes).sum::<usize>() + clap.bytes();
        Ok(Store {
            sets,
            tables,
            crash,
            toms,
            clap,
            bytes,
        })
    })
}

/// The hi-hat and ride recordings, the interpolation tables and the bytes they take.
#[allow(clippy::type_complexity)]
fn load_sets() -> Result<(Vec<SampleSet>, Vec<Box<[f32]>>, usize), String> {
    let mut sets = Vec::new();
    let mut bytes = 0;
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
                let x = trim(decode_file(&name)?);
                bytes += x.len() * 2;
                xs.push(x);
            }
            let (loud, rate) = analyse(&xs[0]);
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
        .map(|k| sinc_table(0.97 * 2f32.powf(-(k as f32) / 4.0)))
        .collect();
    Ok((sets, tables, bytes))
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

fn embedded(name: &str) -> Result<&'static [u8], String> {
    files::FILES
        .iter()
        .find(|(n, _)| *n == name)
        .map(|f| f.1)
        .ok_or_else(|| format!("recording {name} is missing"))
}

/// Decodes a 16- or 24-bit integer WAV file at [`SOURCE_RATE`] to mono (the channels' mean).
fn decode_wav(data: &'static [u8]) -> Result<Vec<f32>, String> {
    let mut r = hound::WavReader::new(std::io::Cursor::new(data)).map_err(|e| e.to_string())?;
    let spec = r.spec();
    let bits = spec.bits_per_sample;
    if spec.sample_rate != SOURCE_RATE as u32
        || spec.sample_format != hound::SampleFormat::Int
        || !(bits == 16 || bits == 24)
    {
        return Err(format!(
            "{} Hz, {bits} bit; expected 44100 Hz, 16 or 24 bit integer",
            spec.sample_rate
        ));
    }
    let ch = usize::from(spec.channels.max(1));
    let scale = 1.0 / (ch as f32 * (1u32 << (bits - 1)) as f32);
    let s: Vec<i32> = r
        .samples::<i32>()
        .collect::<Result<_, _>>()
        .map_err(|e| e.to_string())?;
    Ok(s.chunks(ch)
        .map(|c| c.iter().map(|&v| v as f32).sum::<f32>() * scale)
        .collect())
}

fn decode_file(name: &str) -> Result<Vec<i16>, String> {
    let data = embedded(name)?;
    decode(data).map_err(|e| format!("{name}.flac: {e}"))
}

/// Decodes a mono 44.1 kHz FLAC file to 16-bit samples.
fn decode(data: &'static [u8]) -> Result<Vec<i16>, String> {
    use symphonia::core::codecs::audio::AudioDecoderOptions;
    use symphonia::core::formats::probe::Hint;
    use symphonia::core::formats::{FormatOptions, TrackType};
    use symphonia::core::io::MediaSourceStream;
    use symphonia::core::meta::MetadataOptions;

    if !data.starts_with(b"fLaC") {
        return Err("not a FLAC file (fetch the recordings with `git lfs pull`)".into());
    }
    let mss = MediaSourceStream::new(Box::new(std::io::Cursor::new(data)), Default::default());
    let mut hint = Hint::new();
    hint.with_extension("flac");
    let mut format = symphonia::default::get_probe()
        .probe(
            &hint,
            mss,
            FormatOptions::default(),
            MetadataOptions::default(),
        )
        .map_err(|e| e.to_string())?;
    let (id, mut decoder) = {
        let track = format
            .default_track(TrackType::Audio)
            .ok_or("no audio track")?;
        let params = track
            .codec_params
            .as_ref()
            .and_then(|p| p.audio())
            .ok_or("no audio parameters")?;
        if params.sample_rate != Some(SOURCE_RATE as u32) {
            return Err(format!("rate {:?}, expected 44100", params.sample_rate));
        }
        let decoder = symphonia::default::get_codecs()
            .make_audio_decoder(params, &AudioDecoderOptions::default())
            .map_err(|e| e.to_string())?;
        (track.id, decoder)
    };
    let mut planar: Vec<Vec<f32>> = Vec::new();
    let mut out = Vec::new();
    while let Some(packet) = format.next_packet().map_err(|e| e.to_string())? {
        if packet.track_id != id {
            continue;
        }
        let buf = decoder.decode(&packet).map_err(|e| e.to_string())?;
        buf.copy_to_vecs_planar::<f32>(&mut planar);
        let Some(first) = planar.first() else {
            continue;
        };
        out.extend(
            first
                .iter()
                .map(|x| (x * 32768.0).round().clamp(-32768.0, 32767.0) as i16),
        );
    }
    if out.is_empty() {
        return Err("no audio".into());
    }
    Ok(out)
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
    let w = (0.01 * SOURCE_RATE) as usize;
    let floor = peak * undb(-70.0);
    let end = env
        .iter()
        .rposition(|e| *e > floor)
        .map_or(x.len(), |i| (on + (i + 1) * w).min(x.len()));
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
    let w = (0.01 * SOURCE_RATE) as usize;
    x.chunks(w)
        .map(|c| (c.iter().map(|v| f32::from(*v).powi(2)).sum::<f32>() / c.len() as f32).sqrt())
        .collect()
}

/// Level of the first 300 ms (dB re full scale) and the late decay rate (dB/s).
fn analyse(x: &[i16]) -> (f32, f32) {
    let n = x.len().min((0.3 * SOURCE_RATE) as usize);
    let rms = (x[..n]
        .iter()
        .map(|v| (f32::from(*v) / 32768.0).powi(2))
        .sum::<f32>()
        / n as f32)
        .sqrt();
    let env = envelope(x);
    let top = env.iter().copied().fold(0.0, f32::max).max(1e-9);
    let after = |d: f32| {
        let at = env.iter().rposition(|e| *e > top * undb(-d)).unwrap_or(0);
        (at + 1) as f32 * 0.01
    };
    let (t20, t40) = (after(20.0), after(40.0));
    (20.0 * rms.max(1e-9).log10(), 20.0 / (t40 - t20).max(0.05))
}

/// Windowed-sinc table for a cut-off (fraction of Nyquist), rows normalized to unity gain.
fn sinc_table(cut: f32) -> Box<[f32]> {
    use std::f64::consts::PI;
    let mut t = vec![0.0f32; (PHASES + 1) * TAPS];
    for p in 0..=PHASES {
        let fr = p as f64 / PHASES as f64;
        let mut s = 0.0;
        for k in 0..TAPS {
            let x = k as f64 - (TAPS / 2 - 1) as f64 - fr;
            let a = PI * x * f64::from(cut);
            let sinc = if a.abs() < 1e-9 { 1.0 } else { a.sin() / a };
            let wn = (x + TAPS as f64 / 2.0) / TAPS as f64;
            let win = 0.42 - 0.5 * (2.0 * PI * wn).cos() + 0.08 * (4.0 * PI * wn).cos();
            let v = sinc * win.max(0.0);
            t[p * TAPS + k] = v as f32;
            s += v;
        }
        for k in 0..TAPS {
            t[p * TAPS + k] /= s as f32;
        }
    }
    t.into_boxed_slice()
}

/// At most this many recordings sound at once per cymbal; a further one replaces the quietest.
const PLAYS: usize = 12;
/// The extra decay fade starts after this time (s).
const FADE_START: f32 = 0.05;
/// T60 of the closing hi-hat (s): 40 dB within 50 ms.
pub const HAT_CHOKE_T60: f32 = 0.075;

#[derive(Clone, Copy)]
struct Play {
    on: bool,
    set: Set,
    layer: u8,
    take: u8,
    table: u8,
    pos: f64,
    step: f64,
    gain: f32,
    fade: f32,
    fade_mul: f32,
    choke_mul: f32,
    age: u32,
    lp: f32,
    bright: f32,
}

impl Play {
    const OFF: Play = Play {
        on: false,
        set: Set::Bow,
        layer: 0,
        take: 0,
        table: 0,
        pos: 0.0,
        step: 1.0,
        gain: 0.0,
        fade: 0.0,
        fade_mul: 1.0,
        choke_mul: 1.0,
        age: 0,
        lp: 0.0,
        bright: 0.0,
    };
}

/// The settings a strike latches.
#[derive(Clone, Copy, Debug)]
pub struct Controls {
    /// Semitones.
    pub tune: f32,
    /// Decay factor (≤ 1 shortens).
    pub decay: f32,
    /// Shelf amount −1 … 1.
    pub bright: f32,
}

impl Default for Controls {
    fn default() -> Self {
        Controls {
            tune: 0.0,
            decay: 1.0,
            bright: 0.0,
        }
    }
}

/// One recorded cymbal: plays the store's recordings, never allocating.
pub struct Cymbal {
    store: Option<&'static Store>,
    fs: f32,
    plays: [Play; PLAYS],
    turn: [u8; 10],
    lp_a: f32,
}

impl Cymbal {
    /// A cymbal at rate `fs`; loads the store on first use (non-RT). Silent if it is missing.
    pub fn new(fs: f32) -> Self {
        Cymbal {
            store: store().ok(),
            fs,
            plays: [Play::OFF; PLAYS],
            turn: [0; 10],
            lp_a: (-2.0 * std::f32::consts::PI * 2000.0 / fs).exp(),
        }
    }

    /// Starts recording `set` at velocity `v` (0 … 1) with an extra `gain`.
    pub fn play(&mut self, set: Set, v: f32, gain: f32, c: Controls) {
        let Some(store) = self.store else {
            return;
        };
        if v <= 0.0 || gain <= 0.0 {
            return;
        }
        let s = store.set(set);
        let (layer, g) = s.pick(v);
        let takes = s.layers[layer].takes.len() as u8;
        let turn = &mut self.turn[set as usize];
        let take = *turn % takes;
        *turn = turn.wrapping_add(1);
        let step = SOURCE_RATE / self.fs * 2f32.powf(c.tune / 12.0);
        let table = ((step.max(1.0).log2() * 4.0).ceil() as usize).min(TABLES - 1) as u8;
        let rate = s.layers[layer].rate;
        let extra = if c.decay < 1.0 {
            rate * (1.0 / c.decay.max(0.05) - 1.0)
        } else {
            0.0
        };
        let slot = match self.plays.iter().position(|p| !p.on) {
            Some(i) => i,
            None => {
                let mut q = 0;
                for i in 1..PLAYS {
                    let (a, b) = (&self.plays[i], &self.plays[q]);
                    if a.gain * a.fade < b.gain * b.fade {
                        q = i;
                    }
                }
                q
            }
        };
        self.plays[slot] = Play {
            on: true,
            set,
            layer: layer as u8,
            take,
            table,
            pos: 0.0,
            step: f64::from(step),
            gain: g * gain,
            fade: 1.0,
            fade_mul: undb(-extra / self.fs),
            choke_mul: 1.0,
            age: 0,
            lp: 0.0,
            bright: c.bright,
        };
    }

    /// Chokes the sounding recordings that `which` selects with a ramp of `t60` seconds.
    pub fn choke(&mut self, which: fn(Set) -> bool, t60: f32) {
        let mul = undb(-60.0 / (t60 * self.fs));
        for p in self.plays.iter_mut().filter(|p| p.on && which(p.set)) {
            p.choke_mul = p.choke_mul.min(mul);
        }
    }

    /// Adds the cymbal to `out`.
    pub fn render(&mut self, out: &mut [f32]) {
        let Some(store) = self.store else {
            return;
        };
        let half = TAPS / 2 - 1;
        let fade_start = (FADE_START * self.fs) as u32;
        let lp_a = self.lp_a;
        for p in self.plays.iter_mut().filter(|p| p.on) {
            let x = &store.set(p.set).layers[p.layer as usize].takes[p.take as usize];
            let table = &store.tables[p.table as usize];
            for o in out.iter_mut() {
                let i = p.pos as usize;
                if i >= x.len() + half || p.fade < 1e-5 {
                    p.on = false;
                    break;
                }
                let ph = ((p.pos - i as f64) * PHASES as f64) as usize;
                let tb = &table[ph * TAPS..ph * TAPS + TAPS];
                let mut s = 0.0f32;
                if i >= half && i + TAPS - half <= x.len() {
                    let w = &x[i - half..i - half + TAPS];
                    for (a, b) in w.iter().zip(tb) {
                        s += f32::from(*a) * b;
                    }
                } else {
                    for (k, b) in tb.iter().enumerate() {
                        let j = (i + k).wrapping_sub(half);
                        if let Some(a) = x.get(j) {
                            s += f32::from(*a) * b;
                        }
                    }
                }
                s *= 1.0 / 32768.0;
                p.lp = s + lp_a * (p.lp - s);
                let y = s + p.bright * (s - p.lp);
                *o += y * p.gain * p.fade;
                if p.age > fade_start {
                    p.fade *= p.fade_mul;
                }
                p.fade *= p.choke_mul;
                p.age = p.age.saturating_add(1);
                p.pos += p.step;
            }
        }
    }

    /// A closed hi-hat: `pressure` 0 loose … 0.5 closed … 1 tight, `shoulder` 0 tip … 1
    /// shoulder (of the closed part). Chokes the open recordings.
    pub fn hat_closed(&mut self, v: f32, pressure: f32, shoulder: f32, gain: f32, c: Controls) {
        self.choke(Set::opened, HAT_CHOKE_T60);
        let p = pressure.clamp(0.0, 1.0);
        let (other, w) = if p < 0.5 {
            (Set::Loose, 1.0 - 2.0 * p)
        } else {
            (Set::Tight, 2.0 * p - 1.0)
        };
        let closed = (1.0 - w).sqrt();
        let s = shoulder.clamp(0.0, 1.0);
        self.play(Set::ClosedTip, v, gain * closed * (1.0 - s).sqrt(), c);
        self.play(Set::ClosedShank, v, gain * closed * s.sqrt(), c);
        self.play(other, v, gain * w.sqrt(), c);
    }

    /// An open hi-hat: `opening` 0 loose … 1 fully open, an equal-power crossfade between the
    /// two nearest recorded openings.
    pub fn hat_open(&mut self, v: f32, opening: f32, gain: f32, c: Controls) {
        const STEPS: [Set; 4] = [Set::Loose, Set::Quarter, Set::Half, Set::Open];
        let x = opening.clamp(0.0, 1.0) * 3.0;
        let i = (x as usize).min(2);
        let w = x - i as f32;
        self.play(STEPS[i], v, gain * (1.0 - w).sqrt(), c);
        self.play(STEPS[i + 1], v, gain * w.sqrt(), c);
    }

    /// The pedal's chick. Chokes the open recordings.
    pub fn hat_pedal(&mut self, v: f32, gain: f32, c: Controls) {
        self.choke(Set::opened, HAT_CHOKE_T60);
        self.play(Set::Pedal, v, gain, c);
    }

    pub fn idle(&self) -> bool {
        self.plays.iter().all(|p| !p.on)
    }

    pub fn reset(&mut self) {
        self.plays = [Play::OFF; PLAYS];
    }

    /// Whether the recordings are there.
    pub fn loaded(&self) -> bool {
        self.store.is_some()
    }
}
