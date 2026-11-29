//! The engine: voices, voice modes, sequences, vibrato, glide, attack/release, Duo and the chip
//! stage (Pixel proposal §3). Everything runs per sample and its state lives in fixed arrays, so
//! the output does not depend on how the host splits blocks, and `process` neither allocates nor
//! locks.

use komponist_device_core::Dsp;
use komponist_device_core::dsp::{db_to_gain, fast_exp2};

use crate::chip::{GAIN, Osc, PULSES, Source, TRIANGLE, noise_index, noise_rate};
use crate::data::{Data, DataHandle, IDLE, LANES, Lane, VOICES, WAVE_LEN};
use crate::params::{
    ARP_DIVS, COUNT, OFF_S, SEQ_DIVS, VIB_DIVS, id, lane, lane_base, order, shape, vib_shape,
    voice_mode,
};
use crate::sequence::{LaneSettings, Runner};
use crate::stage::Stage;

/// The level of one channel before the chip stage and the volume.
const CHANNEL_GAIN: f32 = 0.4;
/// Attack and release ramp between this level and 0 dB (linear in dB).
const FLOOR_DB: f32 = -60.0;
/// The vibrato steps at this rate, like a tracker's.
const VIBRATO_TICK_HZ: f64 = 60.0;
/// Keys the mono and chip-arpeggio modes remember.
const HELD: usize = 16;
/// `log2(10) / 20`: decibels to the exponent of 2.
const DB_TO_EXP2: f32 = 0.166_096_4;

/// The settings the voices read, derived from the parameters.
#[derive(Clone, Copy, Debug)]
struct Settings {
    shape: usize,
    pulse_width: usize,
    noise_short: bool,
    smooth: bool,
    /// Octave, semitone and fine as semitones.
    transpose: f32,
    bend_range: f32,
    velocity: f32,
    glide: f64,
    attack: f64,
    release: f64,
    volume: f32,
    lanes: [LaneSettings; LANES],
    vol_amount: f32,
    pitch_amount: f32,
    fine_amount: f32,
    arp_fixed: bool,
    pitch_cumulative: bool,
    fine_cumulative: bool,
    mode: usize,
    voices: usize,
    legato: bool,
    retrigger: bool,
    order: usize,
    arp_rate: f64,
    arp_sync: bool,
    arp_beats: f64,
    duo: f32,
    duo_width: f32,
    wheel_vib: f32,
    press_vib: f32,
    press_vol: f32,
    wheel_arp: f32,
    vib_shape: usize,
    vib_depth: f32,
    vib_rate: f64,
    vib_sync: bool,
    vib_beats: f64,
    vib_key: bool,
    vib_delay: f64,
    vib_fade: f64,
}

impl Settings {
    fn from_values(v: &[f64; COUNT]) -> Settings {
        let index = |wire: usize| v[wire].round().max(0.0) as usize;
        let on = |wire: usize| v[wire] >= 0.5;
        let lanes = std::array::from_fn(|l| {
            let base = lane_base(l);
            LaneSettings {
                on: on(base + lane::ON),
                len: index(base + lane::LEN).clamp(1, 64),
                loop_start: index(base + lane::LOOP_START),
                loop_end: index(base + lane::LOOP_END),
                release: index(base + lane::RELEASE),
                rate: v[base + lane::RATE],
                sync: on(base + lane::SYNC),
                beats: SEQ_DIVS[index(base + lane::DIV).min(SEQ_DIVS.len() - 1)].1,
            }
        });
        Settings {
            shape: index(id::SHAPE).min(shape::NOISE),
            pulse_width: index(id::PULSE_WIDTH).min(3),
            noise_short: on(id::NOISE_MODE),
            smooth: on(id::SMOOTH),
            transpose: (v[id::OCTAVE] * 12.0 + v[id::SEMITONE] + v[id::FINE] / 100.0) as f32,
            bend_range: v[id::BEND] as f32,
            velocity: v[id::VELOCITY] as f32,
            glide: v[id::GLIDE],
            attack: v[id::ATTACK],
            release: v[id::RELEASE],
            volume: if v[id::VOLUME] <= -59.9 {
                0.0
            } else {
                db_to_gain(v[id::VOLUME] as f32)
            },
            lanes,
            vol_amount: v[id::VOL_AMOUNT] as f32,
            pitch_amount: v[id::PITCH_AMOUNT] as f32,
            fine_amount: v[id::FINE_AMOUNT] as f32,
            arp_fixed: on(id::ARP_MODE),
            pitch_cumulative: on(id::PITCH_MODE),
            fine_cumulative: on(id::FINE_MODE),
            mode: index(id::VOICE_MODE).min(voice_mode::CHIP_ARP),
            voices: index(id::VOICES).clamp(1, VOICES),
            legato: on(id::LEGATO),
            retrigger: on(id::RETRIGGER),
            order: index(id::CHIP_ARP_ORDER).min(order::PLAYED),
            arp_rate: v[id::CHIP_ARP_RATE],
            arp_sync: on(id::CHIP_ARP_SYNC),
            arp_beats: ARP_DIVS[index(id::CHIP_ARP_DIV).min(ARP_DIVS.len() - 1)].1,
            duo: v[id::DUO] as f32,
            duo_width: v[id::DUO_WIDTH] as f32,
            wheel_vib: v[id::WHEEL_VIB] as f32,
            press_vib: v[id::PRESS_VIB] as f32,
            press_vol: v[id::PRESS_VOL] as f32,
            wheel_arp: v[id::WHEEL_ARP] as f32,
            vib_shape: index(id::VIB_SHAPE).min(vib_shape::STEPS),
            vib_depth: v[id::VIB_DEPTH] as f32,
            vib_rate: v[id::VIB_RATE],
            vib_sync: on(id::VIB_SYNC),
            vib_beats: VIB_DIVS[index(id::VIB_DIV).min(VIB_DIVS.len() - 1)].1,
            vib_key: on(id::VIB_KEY),
            vib_delay: v[id::VIB_DELAY],
            vib_fade: v[id::VIB_FADE],
        }
    }
}

/// Where the attack/release ramp is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Ramp {
    #[default]
    Done,
    Attack,
    Hold,
    Release,
}

/// The attack/release ramp after the 4-bit stage: linear in dB between [`FLOOR_DB`] and 0 dB.
#[derive(Clone, Copy, Debug, Default)]
struct Ar {
    ramp: Ramp,
    db: f32,
}

impl Ar {
    fn start(&mut self, attack: f64) {
        if attack <= OFF_S * 1.05 {
            *self = Ar {
                ramp: Ramp::Hold,
                db: 0.0,
            };
        } else {
            *self = Ar {
                ramp: Ramp::Attack,
                db: FLOOR_DB,
            };
        }
    }

    fn release(&mut self) {
        if self.ramp != Ramp::Done {
            self.ramp = Ramp::Release;
        }
    }

    /// The gain now, then one sample on.
    fn tick(&mut self, attack_db: f32, release_db: f32) -> f32 {
        let gain = match self.ramp {
            Ramp::Hold => 1.0,
            Ramp::Done => 0.0,
            Ramp::Attack | Ramp::Release => fast_exp2(self.db * DB_TO_EXP2),
        };
        match self.ramp {
            Ramp::Attack => {
                self.db += attack_db;
                if self.db >= 0.0 {
                    self.db = 0.0;
                    self.ramp = Ramp::Hold;
                }
            }
            Ramp::Release => {
                self.db -= release_db;
                if self.db <= FLOOR_DB {
                    self.ramp = Ramp::Done;
                }
            }
            Ramp::Hold | Ramp::Done => {}
        }
        gain
    }
}

/// One voice: its sequences, glide, vibrato, ramp and its two chip channels (Duo).
#[derive(Clone, Copy, Debug, Default)]
struct Voice {
    active: bool,
    /// The key is down.
    held: bool,
    key: u8,
    velocity: u8,
    /// When it started, for stealing the oldest.
    age: u64,
    /// The note it glides to and the one it plays now (semitones).
    target: f32,
    note: f32,
    glide_from: f32,
    glide_left: f64,
    glide_total: f64,
    runners: [Runner; LANES],
    ar: Ar,
    osc: [Osc; 2],
    /// Samples since the note started (vibrato delay and fade).
    age_samples: f64,
    vib_phase: f64,
    vib_left: f64,
    vib_cents: f32,
    /// The host's id of the note it plays (Poly), for chokes that address a note by its id.
    note_id: Option<u32>,
}

impl Voice {
    fn glide_to(&mut self, target: f32, samples: f64) {
        self.target = target;
        if samples <= 1.0 || self.note == target {
            self.note = target;
            self.glide_left = 0.0;
        } else {
            self.glide_from = self.note;
            self.glide_left = samples;
            self.glide_total = samples;
        }
    }

    fn glide_tick(&mut self) {
        if self.glide_left > 0.0 {
            self.glide_left -= 1.0;
            let done = 1.0 - (self.glide_left / self.glide_total).max(0.0);
            self.note = self.glide_from + (self.target - self.glide_from) * done as f32;
            if self.glide_left <= 0.0 {
                self.note = self.target;
            }
        }
    }
}

/// The value of vibrato shape `shape` at phase `phase` (0 … 1), −1 … 1.
fn vibrato_shape(shape: usize, phase: f64) -> f32 {
    let triangle = |p: f64| {
        if p < 0.25 {
            4.0 * p
        } else if p < 0.75 {
            2.0 - 4.0 * p
        } else {
            4.0 * p - 4.0
        }
    };
    (match shape {
        vib_shape::SINE => (std::f64::consts::TAU * phase).sin(),
        vib_shape::SQUARE => {
            if phase < 0.5 {
                1.0
            } else {
                -1.0
            }
        }
        vib_shape::STEPS => triangle((phase * 8.0).floor() / 8.0),
        _ => triangle(phase),
    }) as f32
}

/// The frequency of a (fractional) MIDI note.
#[inline]
fn hz(note: f32) -> f64 {
    440.0 * f64::from((note - 69.0) / 12.0).exp2()
}

/// What every voice reads in one sample.
struct Shared<'a> {
    s: &'a Settings,
    data: &'a Data,
    sample_rate: f64,
    bend: f32,
    wheel: f32,
    pressure: f32,
    attack_db: f32,
    release_db: f32,
    vib_hz: f64,
    vib_global_phase: f64,
    step_samples: &'a [f64; LANES],
}

/// One sample of `voice`, then one sample on. Ends the voice when its ramp is done or its volume
/// sequence finished at 0.
fn render_voice(voice: &mut Voice, c: &Shared<'_>) -> [f32; 2] {
    let s = c.s;
    let d = c.data;
    let value = |voice: &Voice, l: usize| voice.runners[l].value(&d.seq[l], &s.lanes[l]);
    let lane_on = |l: Lane| s.lanes[l.index()].on;

    let step_volume = if lane_on(Lane::Vol) {
        value(voice, Lane::Vol.index()).clamp(0, 15)
    } else {
        15
    };
    let velocity = 1.0 - s.velocity * (1.0 - f32::from(voice.velocity) / 127.0);
    let level = (f32::from(step_volume) * s.vol_amount * velocity + s.press_vol * c.pressure * 15.0)
        .round()
        .clamp(0.0, 15.0) as usize;

    let key = if lane_on(Lane::Arp) {
        let arp = value(voice, Lane::Arp.index());
        if s.arp_fixed {
            f32::from(arp.clamp(0, 127))
        } else {
            voice.note + f32::from(arp.clamp(-12, 24))
        }
    } else {
        voice.note
    };
    let coarse = if lane_on(Lane::Pitch) {
        let l = Lane::Pitch.index();
        let steps = if s.pitch_cumulative {
            voice.runners[l].sum() as f32
        } else {
            f32::from(value(voice, l))
        };
        steps * s.pitch_amount
    } else {
        0.0
    };
    let fine = if lane_on(Lane::Fine) {
        let l = Lane::Fine.index();
        let cents = if s.fine_cumulative {
            voice.runners[l].sum() as f32
        } else {
            f32::from(value(voice, l))
        };
        cents * s.fine_amount / 100.0
    } else {
        0.0
    };
    let pitch = key + s.transpose + c.bend * s.bend_range + coarse + fine + voice.vib_cents / 100.0;
    let (shape, short) = if lane_on(Lane::Shape) {
        match value(voice, Lane::Shape.index()) {
            3 => (shape::NOISE, false),
            4 => (shape::NOISE, true),
            v => (v.clamp(0, 2) as usize, s.noise_short),
        }
    } else {
        (s.shape, s.noise_short)
    };
    let width = if lane_on(Lane::Pw) {
        value(voice, Lane::Pw.index()).clamp(0, 3) as usize
    } else {
        s.pulse_width
    };

    let ar = voice.ar.tick(c.attack_db, c.release_db);
    let gain = GAIN[level] * ar * CHANNEL_GAIN;
    let duo = s.duo > 0.0;
    let mut out = [0.0f32; 2];
    let channels = if duo { 2 } else { 1 };
    for (channel, osc) in voice.osc.iter_mut().take(channels).enumerate() {
        let detune = if duo {
            (if channel == 0 { -0.5 } else { 0.5 }) * s.duo / 100.0
        } else {
            0.0
        };
        let note = pitch + detune;
        let freq = hz(note).min(0.45 * c.sample_rate);
        let inc = WAVE_LEN as f64 * freq / c.sample_rate;
        let source = match shape {
            shape::PULSE => Source::Table(&PULSES[width], inc),
            shape::TRIANGLE => Source::Table(&TRIANGLE, inc),
            shape::CUSTOM => Source::Table(&d.wave, inc),
            _ => Source::Noise(noise_rate(noise_index(note)) / c.sample_rate, short),
        };
        let x = osc.next(source, s.smooth) * gain;
        if duo {
            let pan = if channel == 0 {
                -s.duo_width
            } else {
                s.duo_width
            };
            out[0] += x * 0.5 * (1.0 - pan);
            out[1] += x * 0.5 * (1.0 + pan);
        } else {
            out = [x, x];
        }
    }

    // One sample on.
    for (l, runner) in voice.runners.iter_mut().enumerate() {
        runner.tick(&d.seq[l], &s.lanes[l], c.step_samples[l]);
    }
    voice.glide_tick();
    let depth = s.vib_depth + c.wheel * s.wheel_vib + c.pressure * s.press_vib;
    let phase = if s.vib_key {
        voice.vib_phase
    } else {
        c.vib_global_phase
    };
    voice.vib_left -= 1.0;
    if voice.vib_left <= 0.0 {
        voice.vib_left += c.sample_rate / VIBRATO_TICK_HZ;
        let seconds = voice.age_samples / c.sample_rate;
        let delay = if s.vib_delay <= OFF_S * 1.05 {
            0.0
        } else {
            s.vib_delay
        };
        let fade = if seconds < delay {
            0.0
        } else if s.vib_fade <= OFF_S * 1.05 {
            1.0
        } else {
            ((seconds - delay) / s.vib_fade).min(1.0)
        };
        voice.vib_cents = vibrato_shape(s.vib_shape, phase) * depth * fade as f32;
    }
    voice.vib_phase = (voice.vib_phase + c.vib_hz / c.sample_rate).fract();
    voice.age_samples += 1.0;

    let vol = Lane::Vol.index();
    let silent_end = lane_on(Lane::Vol) && voice.runners[vol].done() && value(voice, vol) == 0;
    if voice.ar.ramp == Ramp::Done || silent_end {
        voice.active = false;
    }
    out
}

/// Pixel's DSP (see the crate docs). Build it with [`Pixel::new`] or [`Pixel::with_data`]; its
/// [`DataHandle`] edits the wave and the step values and reads the playheads.
pub struct Pixel {
    values: [f64; COUNT],
    settings: Settings,
    sample_rate: f64,
    bpm: f64,
    /// The transport position in quarter notes at the next sample, while it plays.
    beat: Option<f64>,
    data: Data,
    handle: DataHandle,
    voices: [Voice; VOICES],
    stage: Stage,
    gain: f32,
    gain_coeff: f32,
    bend: f32,
    wheel: f32,
    pressure: f32,
    age: u64,
    last_note: Option<f32>,
    /// Keys down in the order they went down, with their velocities (mono, chip arpeggio).
    held: [(u8, u8); HELD],
    held_len: usize,
    arp_index: usize,
    arp_left: f64,
    /// Chip arpeggio steps since the voice started (keys that join before the first step make
    /// the chord start on its first note).
    arp_steps: u32,
    /// The note id of the latest note on each key, for chokes that address a note by its id.
    note_ids: [Option<u32>; 128],
    vib_phase: f64,
    step_samples: [f64; LANES],
}

impl Default for Pixel {
    fn default() -> Self {
        Self::new()
    }
}

impl Pixel {
    /// A processor with the default parameters and data („Init“).
    pub fn new() -> Pixel {
        Pixel::with_data(Data::default())
    }

    /// A processor with the default parameters and `data`.
    pub fn with_data(data: Data) -> Pixel {
        let values: [f64; COUNT] = std::array::from_fn(|wire| crate::SPEC.params()[wire].default);
        let settings = Settings::from_values(&values);
        let mut pixel = Pixel {
            values,
            settings,
            sample_rate: f64::from(komponist_device_core::INITIAL_RATE),
            bpm: 120.0,
            beat: None,
            data,
            handle: DataHandle::new(data),
            voices: [Voice::default(); VOICES],
            stage: Stage::new(komponist_device_core::INITIAL_RATE),
            gain: settings.volume,
            gain_coeff: 0.0,
            bend: 0.0,
            wheel: 0.0,
            pressure: 0.0,
            age: 0,
            last_note: None,
            held: [(0, 0); HELD],
            held_len: 0,
            arp_index: 0,
            arp_left: 0.0,
            arp_steps: 0,
            note_ids: [None; 128],
            vib_phase: 0.0,
            step_samples: [1.0; LANES],
        };
        pixel.derive();
        pixel
    }

    /// The handle that edits this processor's data and reads its playheads.
    pub fn handle(&self) -> DataHandle {
        self.handle.clone()
    }

    /// The data the processor plays now.
    pub fn data(&self) -> &Data {
        &self.data
    }

    /// The transport position at the start of the next block in quarter notes, `None` while it
    /// stands. Synced sequences that start while it plays stay on its grid; without it they count
    /// from the note on.
    pub fn set_transport(&mut self, beat: Option<f64>) {
        self.beat = beat;
    }

    /// Recomputes everything derived from the parameters, the rate and the tempo.
    fn derive(&mut self) {
        self.settings = Settings::from_values(&self.values);
        let (sr, bpm) = (self.sample_rate, self.bpm);
        for (samples, lane) in self.step_samples.iter_mut().zip(&self.settings.lanes) {
            *samples = lane.step_samples(sr, bpm);
        }
        self.gain_coeff = 1.0 - (-1.0 / (0.01 * sr as f32)).exp();
    }

    fn update_stage(&mut self) {
        let v = &self.values;
        self.stage.set(
            v[id::BITS].round().clamp(2.0, 16.0) as u32,
            v[id::RATE] as f32,
            v[id::LOWPASS] as f32,
            v[id::CHIP].round().max(0.0) as usize,
        );
    }

    fn glide_samples(&self) -> f64 {
        if self.settings.glide <= OFF_S * 1.05 {
            0.0
        } else {
            self.settings.glide * self.sample_rate
        }
    }

    fn arp_samples(&self) -> f64 {
        let s = &self.settings;
        let samples = if s.arp_sync {
            s.arp_beats * 60.0 / self.bpm.max(1.0) * self.sample_rate
        } else {
            self.sample_rate / (s.arp_rate * (1.0 + f64::from(s.wheel_arp * self.wheel)))
        };
        samples.max(1.0)
    }

    /// The grid phase of a synced lane that starts now (−0.5 … 0.5 of a step).
    fn grid_phase(&self, lane: &LaneSettings) -> f64 {
        match self.beat {
            Some(beat) if lane.sync => {
                let phase = (beat / lane.beats).rem_euclid(1.0);
                if phase > 0.5 { phase - 1.0 } else { phase }
            }
            _ => 0.0,
        }
    }

    /// Takes the newest edit of the data, if one is waiting. The sounding voices go on with the
    /// new values from where they are. Note on and note off take it too, before the voice reads
    /// the values: a note at the first sample of a block comes before its `render`.
    fn adopt_data(&mut self) {
        if let Some(data) = self.handle.take() {
            self.data = data;
        }
    }

    /// Starts voice `index` on `key`; `keep` lets its sequences and oscillators run on (retrigger
    /// off on a voice whose key is still down). A voice in its release starts them again: its
    /// sequences have left their loop.
    fn start_voice(&mut self, index: usize, key: u8, velocity: u8, keep: bool) {
        self.adopt_data();
        let glide = self.glide_samples();
        let from = self.last_note;
        let phases: [f64; LANES] =
            std::array::from_fn(|l| self.grid_phase(&self.settings.lanes[l]));
        self.age += 1;
        let (data, steps, attack) = (&self.data, &self.step_samples, self.settings.attack);
        let voice = &mut self.voices[index];
        let was_active = voice.active;
        let was_held = voice.held;
        voice.active = true;
        voice.held = true;
        voice.key = key;
        voice.velocity = velocity;
        voice.age = self.age;
        voice.note_id = None;
        let target = f32::from(key);
        if !was_active {
            voice.note = from.unwrap_or(target);
            voice.glide_left = 0.0;
        }
        voice.glide_to(target, glide);
        if !(keep && was_active && was_held) {
            for (l, runner) in voice.runners.iter_mut().enumerate() {
                runner.start(&data.seq[l], steps[l], phases[l]);
            }
            for osc in &mut voice.osc {
                osc.restart();
            }
            voice.age_samples = 0.0;
            voice.vib_left = 0.0;
            voice.vib_cents = 0.0;
            voice.vib_phase = 0.0;
        }
        voice.ar.start(attack);
    }

    fn release_voice(&mut self, index: usize) {
        self.adopt_data();
        let (data, s, steps) = (&self.data, &self.settings, &self.step_samples);
        let voice = &mut self.voices[index];
        voice.held = false;
        voice.ar.release();
        for (l, runner) in voice.runners.iter_mut().enumerate() {
            runner.release(&data.seq[l], &s.lanes[l], steps[l]);
        }
    }

    fn hold_key(&mut self, key: u8, velocity: u8) {
        self.unhold_key(key);
        if self.held_len == HELD {
            self.held.copy_within(1.., 0);
            self.held_len -= 1;
        }
        self.held[self.held_len] = (key, velocity);
        self.held_len += 1;
    }

    fn unhold_key(&mut self, key: u8) -> bool {
        let Some(at) = self.held[..self.held_len]
            .iter()
            .position(|(k, _)| *k == key)
        else {
            return false;
        };
        self.held.copy_within(at + 1..self.held_len, at);
        self.held_len -= 1;
        true
    }

    /// The held keys of the chip arpeggio in its order, with their velocities (the first
    /// `held_len` entries).
    fn arp_order(&self) -> [(u8, u8); HELD] {
        let mut keys = self.held;
        let sorted = &mut keys[..self.held_len];
        match self.settings.order {
            order::UP => sorted.sort_unstable_by_key(|(k, _)| *k),
            order::DOWN => sorted.sort_unstable_by_key(|(k, _)| u8::MAX - *k),
            _ => {}
        }
        keys
    }

    /// The `index`-th held key of the chip arpeggio in its order, with its velocity.
    fn arp_note(&self, index: usize) -> (u8, u8) {
        self.arp_order()[index % self.held_len.max(1)]
    }

    /// Plays the `index`-th key of the chip arpeggio on voice 0 (no restart).
    fn arp_play(&mut self, index: usize) {
        self.arp_index = index;
        let (key, velocity) = self.arp_note(index);
        let glide = self.glide_samples();
        let voice = &mut self.voices[0];
        voice.key = key;
        voice.velocity = velocity;
        voice.glide_to(f32::from(key), glide);
        self.last_note = Some(f32::from(key));
    }

    fn arp_step(&mut self) {
        if self.held_len == 0 {
            return;
        }
        self.arp_steps = self.arp_steps.saturating_add(1);
        self.arp_play((self.arp_index + 1) % self.held_len);
    }

    fn render(&mut self, out: [&mut [f32]; 2]) {
        self.adopt_data();
        let [left, right] = out;
        let s = self.settings;
        let sr = self.sample_rate;
        let attack_db = if s.attack <= OFF_S * 1.05 {
            -FLOOR_DB
        } else {
            (-f64::from(FLOOR_DB) / (s.attack * sr)) as f32
        };
        let release_db = (-f64::from(FLOOR_DB) / (s.release.max(OFF_S) * sr)) as f32;
        let vib_hz = if s.vib_sync {
            self.bpm / 60.0 / s.vib_beats
        } else {
            s.vib_rate
        };
        let beats_per_sample = self.bpm / 60.0 / sr;
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            if s.mode == voice_mode::CHIP_ARP && self.voices[0].active && self.voices[0].held {
                self.arp_left -= 1.0;
                if self.arp_left <= 0.0 {
                    self.arp_left += self.arp_samples();
                    self.arp_step();
                }
            }
            let shared = Shared {
                s: &self.settings,
                data: &self.data,
                sample_rate: sr,
                bend: self.bend,
                wheel: self.wheel,
                pressure: self.pressure,
                attack_db,
                release_db,
                vib_hz,
                vib_global_phase: self.vib_phase,
                step_samples: &self.step_samples,
            };
            let mut sum = [0.0f32; 2];
            let mut playing = false;
            for voice in self.voices.iter_mut().filter(|v| v.active) {
                let [a, b] = render_voice(voice, &shared);
                sum[0] += a;
                sum[1] += b;
                playing = true;
            }
            let [a, b] = self.stage.process(sum, playing);
            self.gain += self.gain_coeff * (s.volume - self.gain);
            *l = a * self.gain;
            *r = b * self.gain;
            self.vib_phase = (self.vib_phase + vib_hz / sr).fract();
            if let Some(beat) = &mut self.beat {
                *beat += beats_per_sample;
            }
        }
        for (v, voice) in self.voices.iter().enumerate() {
            for (l, runner) in voice.runners.iter().enumerate() {
                let step = if voice.active && s.lanes[l].on {
                    runner.position(&s.lanes[l]).min(usize::from(IDLE - 1)) as u8
                } else {
                    IDLE
                };
                self.handle.publish(v, l, step);
            }
        }
    }
}

impl Dsp for Pixel {
    fn activate(&mut self, sample_rate: f32) {
        self.sample_rate = f64::from(sample_rate);
        self.stage.set_sample_rate(sample_rate);
        self.derive();
        self.update_stage();
        self.reset();
    }

    fn set_param(&mut self, index: usize, value: f64) {
        let Some(slot) = self.values.get_mut(index) else {
            return;
        };
        *slot = value;
        let mode = self.settings.mode;
        self.derive();
        if self.settings.mode != mode {
            // Each mode keeps its own track of the keys (Poly in the voices, Mono and Chip-Arp in
            // the held keys): the old mode's notes end, so none is left that no note off finds.
            self.all_notes_off();
        }
        if matches!(index, id::BITS | id::RATE | id::LOWPASS | id::CHIP) {
            self.update_stage();
        }
    }

    fn process(&mut self, _input: [&[f32]; 2], output: [&mut [f32]; 2]) {
        self.render(output);
    }

    fn reset(&mut self) {
        self.voices = [Voice::default(); VOICES];
        self.stage.reset();
        self.gain = self.settings.volume;
        self.held_len = 0;
        self.arp_index = 0;
        self.arp_left = 0.0;
        self.arp_steps = 0;
        self.note_ids = [None; 128];
        self.vib_phase = 0.0;
        self.last_note = None;
        self.bend = 0.0;
        self.wheel = 0.0;
        self.pressure = 0.0;
        for v in 0..VOICES {
            for l in 0..LANES {
                self.handle.publish(v, l, IDLE);
            }
        }
    }

    fn set_tempo(&mut self, bpm: f64) {
        if bpm.is_finite() && bpm > 0.0 && bpm != self.bpm {
            self.bpm = bpm;
            self.derive();
        }
    }

    fn is_instrument(&self) -> bool {
        true
    }

    fn note_on(&mut self, key: u8, velocity: u8) {
        let s = self.settings;
        match s.mode {
            voice_mode::MONO => {
                let others = self.held_len > 0;
                self.hold_key(key, velocity);
                let voice = self.voices[0];
                if voice.active && voice.held && others && s.legato {
                    let glide = self.glide_samples();
                    let voice = &mut self.voices[0];
                    voice.key = key;
                    voice.velocity = velocity;
                    voice.glide_to(f32::from(key), glide);
                } else {
                    self.start_voice(0, key, velocity, !s.retrigger);
                }
            }
            voice_mode::CHIP_ARP => {
                self.hold_key(key, velocity);
                let voice = self.voices[0];
                if !(voice.active && voice.held) {
                    self.arp_index = 0;
                    self.arp_steps = 0;
                    self.arp_left = self.arp_samples();
                    let (first, first_velocity) = self.arp_note(0);
                    self.start_voice(0, first, first_velocity, !s.retrigger);
                } else if self.arp_steps == 0 {
                    // A chord's keys arrive one after the other: it starts on its first note.
                    self.arp_play(0);
                } else {
                    // Further keys join the cycle after the note that plays; the sequences run on
                    // (legato).
                    let order = self.arp_order();
                    self.arp_index = order[..self.held_len]
                        .iter()
                        .position(|(k, _)| *k == voice.key)
                        .unwrap_or(0);
                }
            }
            _ => {
                let pool = &self.voices[..s.voices];
                let index = pool.iter().position(|v| !v.active).unwrap_or_else(|| {
                    pool.iter()
                        .enumerate()
                        .min_by_key(|(_, v)| v.age)
                        .map_or(0, |(i, _)| i)
                });
                self.start_voice(index, key, velocity, !s.retrigger);
            }
        }
        self.last_note = Some(f32::from(key));
    }

    fn note_on_with_id(
        &mut self,
        key: u8,
        velocity: u8,
        note_id: Option<u32>,
        _channel: Option<u8>,
    ) {
        if let Some(id) = note_id {
            // An id names one note: a key that had it before has lost it.
            for slot in &mut self.note_ids {
                if *slot == Some(id) {
                    *slot = None;
                }
            }
        }
        self.note_ids[usize::from(key & 0x7F)] = note_id;
        self.note_on(key, velocity);
        if self.settings.mode == voice_mode::POLY {
            let age = self.age;
            if let Some(voice) = self.voices.iter_mut().find(|v| v.active && v.age == age) {
                voice.note_id = note_id;
            }
        }
    }

    fn note_off(&mut self, key: u8) {
        match self.settings.mode {
            voice_mode::MONO => {
                if !self.unhold_key(key) {
                    return;
                }
                let voice = self.voices[0];
                if !voice.active || !voice.held || voice.key != key {
                    return;
                }
                if self.held_len > 0 {
                    // Back to the last key still down, without a restart.
                    let (back, velocity) = self.held[self.held_len - 1];
                    let glide = self.glide_samples();
                    let voice = &mut self.voices[0];
                    voice.key = back;
                    voice.velocity = velocity;
                    voice.glide_to(f32::from(back), glide);
                } else {
                    self.release_voice(0);
                }
            }
            voice_mode::CHIP_ARP => {
                let Some(removed) = self.arp_order()[..self.held_len]
                    .iter()
                    .position(|(k, _)| *k == key)
                else {
                    return;
                };
                self.unhold_key(key);
                let len = self.held_len;
                if len == 0 {
                    if self.voices[0].active && self.voices[0].held {
                        self.release_voice(0);
                    }
                } else {
                    let playing = self.voices[0].key;
                    let order = self.arp_order();
                    // Without the playing key (it went up), the key that was to play next keeps
                    // its turn: the keys from the removed one on moved one index down.
                    let next = if removed <= self.arp_index {
                        (self.arp_index + len - 1) % len
                    } else {
                        self.arp_index % len
                    };
                    self.arp_index = order[..len]
                        .iter()
                        .position(|(k, _)| *k == playing)
                        .unwrap_or(next);
                }
            }
            _ => {
                for index in 0..VOICES {
                    let voice = &self.voices[index];
                    if voice.active && voice.held && voice.key == key {
                        self.release_voice(index);
                    }
                }
            }
        }
    }

    fn choke_note(&mut self, key: Option<u8>, note_id: Option<u32>, channel: Option<u8>) {
        if key.is_none() && note_id.is_none() && channel.is_none() {
            self.reset();
            return;
        }
        let mode = self.settings.mode;
        if mode == voice_mode::POLY
            && let Some(id) = note_id
        {
            // Poly knows the id of each voice: the id (and the key, if given) names one note, so
            // overlapping notes on one key stay apart and an id whose note ended stops nothing.
            for voice in self.voices.iter_mut().filter(|v| v.active) {
                if voice.note_id == Some(id) && key.is_none_or(|k| k == voice.key) {
                    voice.active = false;
                }
            }
            return;
        }
        // Mono and Chip-Arp: a note addressed by its id alone is the key whose latest note has
        // that id.
        let key = key.or_else(|| {
            let id = note_id?;
            (0..128u8).find(|k| self.note_ids[usize::from(*k)] == Some(id))
        });
        let Some(key) = key else {
            return;
        };
        let voice = self.voices[0];
        let plays = voice.active && voice.key == key;
        let others = self.held[..self.held_len].iter().any(|(k, _)| *k != key);
        if matches!(mode, voice_mode::MONO | voice_mode::CHIP_ARP) {
            if plays && voice.held && others {
                // The key that plays: the keys still held take the voice over at once.
                self.note_off(key);
                if mode == voice_mode::CHIP_ARP {
                    self.arp_step();
                }
                return;
            }
            if !plays {
                // A held key that does not play goes like a note off (the arpeggio keeps its
                // order); a voice still sounding it (a release tail) stops below.
                self.note_off(key);
            }
        }
        self.unhold_key(key);
        for voice in &mut self.voices {
            if voice.active && voice.key == key {
                voice.active = false;
            }
        }
    }

    fn all_notes_off(&mut self) {
        self.held_len = 0;
        for index in 0..VOICES {
            if self.voices[index].active {
                self.release_voice(index);
            }
        }
    }

    fn pitch_bend(&mut self, value: f32) {
        self.bend = value;
    }

    fn mod_wheel(&mut self, value: f32) {
        self.wheel = value;
    }

    fn pressure(&mut self, value: f32) {
        self.pressure = value;
    }
}

/// The 32 values (0 … 15) the wave graph shows for `shape` ([`shape`]): the pulse at
/// `pulse_width` (index), the triangle, the drawn `wave`, or a snapshot of the noise pattern
/// (long or `short`) — 32 clocks of the register after a fixed run-in, the same every time.
pub fn display_wave(
    shape: usize,
    pulse_width: usize,
    short: bool,
    wave: &[u8; WAVE_LEN],
) -> [u8; WAVE_LEN] {
    match shape {
        shape::PULSE => PULSES[pulse_width.min(3)],
        shape::TRIANGLE => TRIANGLE,
        shape::CUSTOM => *wave,
        _ => {
            let mut lfsr = crate::chip::Lfsr::default();
            for _ in 0..NOISE_RUN_IN {
                lfsr.clock(short);
            }
            std::array::from_fn(|_| {
                lfsr.clock(short);
                lfsr.level()
            })
        }
    }
}

/// Clocks of the noise register before [`display_wave`]'s snapshot (past the start state's long
/// run of one level).
pub const NOISE_RUN_IN: usize = 100;

impl DataHandle {
    /// The 32 values the wave graph shows ([`display_wave`]) for the current data and the shape,
    /// pulse width and noise mode parameters (plain values, as the device's parameters hold them).
    pub fn display_wave(&self, shape: f64, pulse_width: f64, noise_mode: f64) -> [u8; WAVE_LEN] {
        display_wave(
            shape.round().max(0.0) as usize,
            pulse_width.round().max(0.0) as usize,
            noise_mode >= 0.5,
            &self.data().wave,
        )
    }
}
