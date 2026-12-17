//! Pixel's device data: the drawn wave and the step values of the six sequences (Pixel proposal
//! §7). They are state, not parameters; the lane settings (length, loop, tempo …) are parameters.
//!
//! # Editing from the control thread ([`DataHandle`])
//!
//! A [`DataHandle`] belongs to one [`crate::Pixel`] ([`crate::Pixel::handle`]). Its edits
//! ([`DataHandle::set_data`], [`DataHandle::set_sequence`], [`DataHandle::set_step`],
//! [`DataHandle::set_wave`]) update the handle's copy and hand the whole [`Data`] (a fixed-size
//! `Copy` value, 416 bytes) to the processor through a one-slot lock-free queue; the processor
//! takes it at the start of its next block. The audio thread neither locks nor allocates nor
//! frees: an edit that arrives before the processor took the previous one replaces it on the
//! control thread. Edits come from the control thread only (the handle's own copy sits behind a
//! mutex that the audio thread never touches).
//!
//! # Playheads ([`DataHandle::step`])
//!
//! At the end of every block the processor writes, per voice and lane, the step that is playing
//! (0-based) into relaxed atomics, or [`IDLE`] for a silent voice or a lane that is off. Any thread
//! may read them; they are a display value, at most one block old.

use std::sync::atomic::{AtomicU8, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use crossbeam_queue::ArrayQueue;
use serde_json::{Map, Value};

/// Samples of the drawn wave.
pub const WAVE_LEN: usize = 32;
/// Steps of a sequence.
pub const STEPS: usize = 64;
/// Sequences.
pub const LANES: usize = 6;
/// Voices whose playheads are published (the most the engine has).
pub const VOICES: usize = 8;
/// A playhead of a silent voice or of a lane that is off.
pub const IDLE: u8 = u8::MAX;

/// The device state key of the drawn wave (32 values 0 … 15).
pub const WAVE_KEY: &str = "wave";
/// The device state key of the step values (an object with one array per lane).
pub const SEQ_KEY: &str = "seq";

/// One of the six sequences.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Lane {
    /// Volume 0 … 15.
    Vol,
    /// Arpeggio: semitones −12 … +24 (offset) or a note 0 … 127 (fixed).
    Arp,
    /// Coarse pitch: −64 … +63 semitones (owner, 2026-11-29).
    Pitch,
    /// Fine pitch: −64 … +63 cents.
    Fine,
    /// Shape 0 … 4: pulse, triangle, custom, long noise, short noise.
    Shape,
    /// Pulse width 0 … 3: 12.5, 25, 50, 75 %.
    Pw,
}

impl Lane {
    /// The lanes in the order of the parameters, the state and the sequence switch.
    pub const ALL: [Lane; LANES] = [
        Lane::Vol,
        Lane::Arp,
        Lane::Pitch,
        Lane::Fine,
        Lane::Shape,
        Lane::Pw,
    ];

    /// The index in [`Lane::ALL`].
    pub const fn index(self) -> usize {
        self as usize
    }

    /// The key in the state and the prefix of the lane's parameters (`vol`, `arp` …).
    pub const fn key(self) -> &'static str {
        match self {
            Lane::Vol => "vol",
            Lane::Arp => "arp",
            Lane::Pitch => "pitch",
            Lane::Fine => "fine",
            Lane::Shape => "shape",
            Lane::Pw => "pw",
        }
    }

    /// The lane with state key `key`.
    pub fn from_key(key: &str) -> Option<Lane> {
        Lane::ALL.into_iter().find(|lane| lane.key() == key)
    }

    /// The lowest and highest step value. The arpeggio keeps −12 … 127, so a step keeps its
    /// value when the mode switches between offset (−12 … +24) and fixed (0 … 127).
    pub const fn range(self) -> (i8, i8) {
        match self {
            Lane::Vol => (0, 15),
            Lane::Arp => (-12, 127),
            Lane::Pitch | Lane::Fine => (-64, 63),
            Lane::Shape => (0, 4),
            Lane::Pw => (0, 3),
        }
    }

    /// `value` clamped to the lane's range.
    pub fn clamp(self, value: i64) -> i8 {
        let (lo, hi) = self.range();
        value.clamp(i64::from(lo), i64::from(hi)) as i8
    }
}

/// The drawn wave and all step values. Steps past a lane's length are kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Data {
    /// The drawn wave, 0 … 15 per sample.
    pub wave: [u8; WAVE_LEN],
    /// The step values per lane ([`Lane::index`]).
    pub seq: [[i8; STEPS]; LANES],
}

impl Default for Data {
    /// „Init“: the saw template as the drawn wave, a single 15 in the volume sequence.
    fn default() -> Self {
        let mut data = Data {
            wave: templates::SAW,
            seq: [[0; STEPS]; LANES],
        };
        data.seq[Lane::Vol.index()][0] = 15;
        data
    }
}

impl Data {
    /// Data with `wave` and the step values `seq` (per lane, the first values; the rest are 0).
    pub fn new(wave: &[u8; WAVE_LEN], seq: [&[i8]; LANES]) -> Data {
        let mut data = Data {
            wave: *wave,
            seq: [[0; STEPS]; LANES],
        };
        for lane in Lane::ALL {
            data.set_sequence(lane, seq[lane.index()]);
        }
        data
    }

    /// The step values of `lane`.
    pub fn sequence(&self, lane: Lane) -> &[i8; STEPS] {
        &self.seq[lane.index()]
    }

    /// Sets the first `values.len()` steps of `lane` (at most 64, clamped to the lane's range) and
    /// keeps the others.
    pub fn set_sequence(&mut self, lane: Lane, values: &[i8]) {
        for (step, value) in self.seq[lane.index()].iter_mut().zip(values) {
            *step = lane.clamp(i64::from(*value));
        }
    }

    /// Sets the first `values.len()` samples of the wave (at most 32, clamped to 0 … 15).
    pub fn set_wave(&mut self, values: &[u8]) {
        for (sample, value) in self.wave.iter_mut().zip(values) {
            *sample = (*value).min(15);
        }
    }

    /// The wave as the state stores it: 32 numbers.
    pub fn wave_json(&self) -> Value {
        Value::from(self.wave.to_vec())
    }

    /// The step values as the state stores them: per lane an array without its trailing zeros,
    /// so one set of values has one encoding.
    pub fn seq_json(&self) -> Value {
        let mut seq = Map::new();
        for lane in Lane::ALL {
            let values = self.sequence(lane);
            let used = values.iter().rposition(|v| *v != 0).map_or(0, |i| i + 1);
            seq.insert(lane.key().into(), Value::from(values[..used].to_vec()));
        }
        Value::Object(seq)
    }

    /// The data in `wave` and `seq` as the state stores them. A missing or unreadable part gives
    /// the default ([`Data::default`]); missing steps are 0, values are clamped.
    pub fn from_json(wave: Option<&Value>, seq: Option<&Value>) -> Data {
        let mut data = Data::default();
        if let Some(Value::Array(samples)) = wave {
            data.wave = [0; WAVE_LEN];
            for (sample, value) in data.wave.iter_mut().zip(samples) {
                *sample = value.as_i64().unwrap_or(0).clamp(0, 15) as u8;
            }
        }
        if let Some(Value::Object(lanes)) = seq {
            data.seq = [[0; STEPS]; LANES];
            for lane in Lane::ALL {
                let Some(Value::Array(values)) = lanes.get(lane.key()) else {
                    continue;
                };
                for (step, value) in data.seq[lane.index()].iter_mut().zip(values) {
                    *step = lane.clamp(value.as_i64().unwrap_or(0));
                }
            }
        }
        data
    }

    /// The data of a device state (its `wave` and `seq` keys); no state gives the default.
    pub fn from_state(state: Option<&[u8]>) -> Data {
        let value: Option<Value> = state.and_then(|bytes| serde_json::from_slice(bytes).ok());
        match &value {
            Some(value) => Data::from_json(value.get(WAVE_KEY), value.get(SEQ_KEY)),
            None => Data::default(),
        }
    }
}

/// A sequence template: its values and the lane settings that make it play as meant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Template {
    /// Language-free id (the editor names it from the catalogs).
    pub id: &'static str,
    /// The steps; the lane's length is their count.
    pub values: &'static [i8],
    /// Loop start and end (1-based), if the template loops while the key is held.
    pub looped: Option<(u8, u8)>,
    /// The release step (1-based), if the template has a release part.
    pub release: Option<u8>,
    /// The shortest release ramp (`release`, milliseconds) the template needs to be heard: the
    /// echo template's echoes come after note off.
    pub release_ms: Option<u16>,
}

impl Template {
    /// The lane length the template needs.
    pub fn len(&self) -> usize {
        self.values.len()
    }

    /// Whether the template has no steps (never true for the built-in ones).
    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
    }

    /// The lane parameters the template sets together with its values in `lane` (model id, plain
    /// value): length, loop start and end, release step (0 = none).
    pub fn settings(&self, lane: Lane) -> [(String, f64); 4] {
        use crate::params::{lane as setting, lane_key};
        let (start, end) = self.looped.unwrap_or((0, 0));
        [
            (lane_key(lane, setting::LEN), self.len() as f64),
            (lane_key(lane, setting::LOOP_START), f64::from(start)),
            (lane_key(lane, setting::LOOP_END), f64::from(end)),
            (
                lane_key(lane, setting::RELEASE),
                f64::from(self.release.unwrap_or(0)),
            ),
        ]
    }

    /// The release ramp (`release`, seconds) to set with the template when the `current` one is
    /// too short for it, else `None` (Pixel proposal: the echo template raises Release).
    pub fn raised_release(&self, current: f64) -> Option<f64> {
        self.release_ms
            .map(|ms| f64::from(ms) / 1000.0)
            .filter(|needed| current < *needed)
    }
}

/// The built-in templates of the sequences and the drawn wave (Pixel proposal, sheets 03 and 05).
pub mod templates {
    use super::{Template, WAVE_LEN};

    /// The release ramp the echo template raises `release` to: long enough for its last echo at
    /// the default 60 Hz (16 steps after the release step), the time „Echo Bell“ uses.
    pub const ECHO_RELEASE_MS: u16 = 1500;

    /// Volume: a short pluck that ends the voice.
    pub const PLUCK: Template = Template {
        id: "pluck",
        values: &[15, 13, 11, 9, 7, 5, 4, 3, 2, 1, 0],
        looped: None,
        release: None,
        release_ms: None,
    };
    /// Volume: a long decay to silence.
    pub const DECAY: Template = Template {
        id: "decay",
        values: &[
            15, 15, 14, 14, 13, 13, 12, 12, 11, 11, 10, 10, 9, 9, 8, 8, 7, 7, 6, 6, 5, 5, 4, 4, 3,
            3, 2, 2, 1, 1, 0,
        ],
        looped: None,
        release: None,
        release_ms: None,
    };
    /// Volume: a short accent that holds its last value until the key is released.
    pub const HOLD: Template = Template {
        id: "hold",
        values: &[15, 13, 12, 11, 11],
        looped: None,
        release: None,
        release_ms: None,
    };
    /// Volume: a looped tremolo.
    pub const TREMOLO: Template = Template {
        id: "tremolo",
        values: &[15, 12, 9, 12],
        looped: Some((1, 4)),
        release: None,
        release_ms: None,
    };
    /// Volume: held, then echoes after the key is released.
    pub const ECHO: Template = Template {
        id: "echo",
        values: &[
            15, 14, 13, 12, 0, 0, 0, 8, 0, 0, 0, 5, 0, 0, 0, 3, 0, 0, 0, 1, 0,
        ],
        looped: None,
        release: Some(5),
        release_ms: Some(ECHO_RELEASE_MS),
    };
    /// Volume: a slow swell to full volume.
    pub const SWELL: Template = Template {
        id: "swell",
        values: &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15],
        looped: None,
        release: None,
        release_ms: None,
    };
    /// The volume templates, in menu order.
    pub const VOLUME: [Template; 6] = [PLUCK, DECAY, HOLD, TREMOLO, ECHO, SWELL];

    const fn arp(id: &'static str, values: &'static [i8]) -> Template {
        Template {
            id,
            values,
            looped: Some((1, values.len() as u8)),
            release: None,
            release_ms: None,
        }
    }
    /// Arpeggio: a major triad.
    pub const MAJOR: Template = arp("major", &[0, 4, 7]);
    /// Arpeggio: a minor triad.
    pub const MINOR: Template = arp("minor", &[0, 3, 7]);
    /// Arpeggio: a major seventh chord.
    pub const MAJOR_7: Template = arp("major_7", &[0, 4, 7, 11]);
    /// Arpeggio: the note and its octave.
    pub const OCTAVE: Template = arp("octave", &[0, 12]);
    /// Arpeggio: the note and its fifth.
    pub const FIFTH: Template = arp("fifth", &[0, 7]);
    /// The arpeggio templates, in menu order.
    pub const ARP: [Template; 5] = [MAJOR, MINOR, MAJOR_7, OCTAVE, FIFTH];

    /// Pitch (cumulative): a fall of two semitones per step, for kicks and lasers.
    pub const DROP: Template = Template {
        id: "drop",
        values: &[0, -2, -2, -2, -2, -2, -2, -2, -2, -2, -2, -2],
        looped: None,
        release: None,
        release_ms: None,
    };
    /// Pitch (cumulative): a rise of one semitone per step.
    pub const RISE: Template = Template {
        id: "rise",
        values: &[0, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1],
        looped: None,
        release: None,
        release_ms: None,
    };
    /// The pitch templates, in menu order.
    pub const PITCH: [Template; 2] = [DROP, RISE];

    /// Fine (offset): a looped wobble of ±20 cents.
    pub const WOBBLE: Template = Template {
        id: "wobble",
        values: &[0, 10, 20, 10, 0, -10, -20, -10],
        looped: Some((1, 8)),
        release: None,
        release_ms: None,
    };
    /// The fine templates, in menu order.
    pub const FINE: [Template; 1] = [WOBBLE];

    /// Shape: one frame of long noise, then the triangle (a kick's click and body).
    pub const KICK: Template = Template {
        id: "kick",
        values: &[3, 1],
        looped: None,
        release: None,
        release_ms: None,
    };
    /// Shape: one frame of triangle, then long noise (a snare).
    pub const SNARE: Template = Template {
        id: "snare",
        values: &[1, 3],
        looped: None,
        release: None,
        release_ms: None,
    };
    /// The shape templates, in menu order.
    pub const SHAPE: [Template; 2] = [KICK, SNARE];

    /// Pulse width: a looped sweep through the widths.
    pub const SWEEP: Template = Template {
        id: "sweep",
        values: &[0, 1, 2, 3, 2, 1],
        looped: Some((1, 6)),
        release: None,
        release_ms: None,
    };
    /// The pulse-width templates, in menu order.
    pub const PW: [Template; 1] = [SWEEP];

    /// Wave: a rising saw.
    pub const SAW: [u8; WAVE_LEN] = [
        0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13,
        14, 14, 15, 15,
    ];
    /// Wave: a sine.
    pub const SINE: [u8; WAVE_LEN] = [
        8, 9, 10, 12, 13, 14, 14, 15, 15, 15, 14, 14, 13, 12, 10, 9, 8, 6, 5, 3, 2, 1, 1, 0, 0, 0,
        1, 1, 2, 3, 5, 6,
    ];
    /// Wave: harmonics 1, 2 and 4, like drawbars.
    pub const ORGAN: [u8; WAVE_LEN] = [
        8, 11, 14, 15, 15, 14, 13, 13, 13, 14, 13, 11, 9, 7, 6, 6, 7, 9, 9, 8, 6, 4, 2, 1, 2, 2, 2,
        1, 0, 0, 1, 4,
    ];
    /// Wave: a strong fundamental with the second and third harmonic.
    pub const BASS: [u8; WAVE_LEN] = [
        9, 12, 14, 15, 15, 14, 13, 11, 10, 9, 9, 9, 10, 10, 10, 10, 9, 8, 7, 6, 6, 5, 4, 4, 3, 1,
        1, 0, 0, 1, 3, 6,
    ];
    /// Wave: odd harmonics for a hollow, bell-like tone.
    pub const BELL: [u8; WAVE_LEN] = [
        8, 13, 15, 13, 11, 12, 12, 12, 11, 12, 12, 12, 11, 13, 15, 13, 8, 2, 0, 2, 4, 3, 3, 3, 4,
        3, 3, 3, 4, 2, 0, 2,
    ];
    /// Wave: a triangle in four steps.
    pub const STEPS: [u8; WAVE_LEN] = [
        0, 0, 0, 0, 5, 5, 5, 5, 10, 10, 10, 10, 15, 15, 15, 15, 15, 15, 15, 15, 10, 10, 10, 10, 5,
        5, 5, 5, 0, 0, 0, 0,
    ];
    /// The wave templates with their ids, in menu order.
    pub const WAVES: [(&str, [u8; WAVE_LEN]); 6] = [
        ("saw", SAW),
        ("sine", SINE),
        ("organ", ORGAN),
        ("bass", BASS),
        ("bell", BELL),
        ("steps", STEPS),
    ];
}

/// What the control thread and the processor share.
struct Shared {
    /// The control thread's copy, the base of every edit. Never touched by the audio thread.
    current: Mutex<Data>,
    /// The next data for the processor (one slot; a newer edit replaces an untaken one).
    pending: ArrayQueue<Data>,
    /// The playing step per voice and lane, [`IDLE`] if none.
    steps: [[AtomicU8; LANES]; VOICES],
    /// Counts every change of `current` (changed under its lock), so an editor can tell whether
    /// the values it showed are still the device's.
    revision: AtomicU64,
}

/// The control thread's access to one processor's data and playheads (see the module docs).
#[derive(Clone)]
pub struct DataHandle {
    shared: Arc<Shared>,
}

impl DataHandle {
    pub(crate) fn new(data: Data) -> DataHandle {
        DataHandle {
            shared: Arc::new(Shared {
                current: Mutex::new(data),
                pending: ArrayQueue::new(1),
                steps: std::array::from_fn(|_| std::array::from_fn(|_| AtomicU8::new(IDLE))),
                revision: AtomicU64::new(0),
            }),
        }
    }

    fn edit(&self, change: impl FnOnce(&mut Data)) {
        let mut current = self
            .shared
            .current
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        change(&mut current);
        self.shared.revision.fetch_add(1, Ordering::Relaxed);
        // A replaced, untaken edit is dropped here, on the control thread (`Data` is `Copy`).
        let _ = self.shared.pending.force_push(*current);
    }

    /// The current data (the last one set, whether or not the processor has taken it yet).
    pub fn data(&self) -> Data {
        *self
            .shared
            .current
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// The current data with its revision, which changes with every edit (any of the setters
    /// here, a loaded state or preset), read together.
    pub fn snapshot(&self) -> (u64, Data) {
        let current = self
            .shared
            .current
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        (self.shared.revision.load(Ordering::Relaxed), *current)
    }

    /// Replaces all data (a loaded state or preset).
    pub fn set_data(&self, data: Data) {
        self.edit(|current| *current = data);
    }

    /// Sets the first `values.len()` steps of `lane` and keeps the others ([`Data::set_sequence`]).
    pub fn set_sequence(&self, lane: Lane, values: &[i8]) {
        self.edit(|current| current.set_sequence(lane, values));
    }

    /// Sets step `step` (0-based, below 64) of `lane`; a step outside the sequence is ignored.
    pub fn set_step(&self, lane: Lane, step: usize, value: i8) {
        if step < STEPS {
            self.edit(|current| current.seq[lane.index()][step] = lane.clamp(i64::from(value)));
        }
    }

    /// Sets the first `values.len()` samples of the wave ([`Data::set_wave`]).
    pub fn set_wave(&self, values: &[u8]) {
        self.edit(|current| current.set_wave(values));
    }

    /// The step (0-based) `lane` of `voice` plays, `None` for a silent voice, a lane that is off
    /// or a voice beyond [`VOICES`].
    pub fn step(&self, voice: usize, lane: Lane) -> Option<u8> {
        let step = self.shared.steps.get(voice)?[lane.index()].load(Ordering::Relaxed);
        (step != IDLE).then_some(step)
    }

    /// RT: the next data, if an edit is waiting (lock-free, no allocation).
    pub(crate) fn take(&self) -> Option<Data> {
        self.shared.pending.pop()
    }

    /// RT: publishes the playing step of `voice` and `lane` ([`IDLE`] for none).
    pub(crate) fn publish(&self, voice: usize, lane: usize, step: u8) {
        self.shared.steps[voice][lane].store(step, Ordering::Relaxed);
    }
}
