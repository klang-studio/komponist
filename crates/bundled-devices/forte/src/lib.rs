//! Forte's polyphonic piano processor. The electric models use one physical
//! resonator per (channel, key); the Upright model is its own acoustic engine
//! ([`upright`]). Each MIDI channel has an independent sustain pedal.
#![forbid(unsafe_code)]

use komponist_device_core::{INITIAL_RATE, SAMPLE_RATES};
use komponist_processor::{
    Event, EventKind, NOTE_ID_NONE, ProcessContext, ProcessStatus, Processor, ProcessorError,
    StereoIo,
};
use upright::{NO_ID, Note, Upright, UprightOptions, UprightState};
use voice::{Bus, CHUNK, Voice};

mod device;
pub mod motion;
#[cfg(test)]
mod tests;
pub mod upright;
mod upright_table;
mod voice;
pub use device::{NAME, SPEC, dsp};

/// Maximum number of simultaneously vibrating keys.
pub const POLYPHONY: usize = 64;

/// Plain parameter IDs. Changes are latched at the next strike.
pub mod param {
    pub const MODEL: u32 = 0;
    pub const HARDNESS: u32 = 1;
    pub const WOOD: u32 = 2;
    pub const DISTANCE: u32 = 3;
    pub const POSITION: u32 = 4;
    pub const CHARACTER: u32 = 5;
    pub const AGE: u32 = 6;
    pub const DYNAMICS: u32 = 7;
    pub const CURVE: u32 = 8;
    pub const DECAY: u32 = 9;
    pub const BRIGHTNESS: u32 = 10;
    pub const RESONANCE: u32 = 11;
    pub const DAMPER: u32 = 12;
    pub const NOISE: u32 = 13;
    pub const RELEASE: u32 = 14;
    // The amplifier's, which the instrument applies after the engine.
    pub const DRIVE: u32 = 15;
    pub const TONE: u32 = 16;
    pub const DEPTH: u32 = 17;
    pub const STEREO: u32 = 18;
    pub const RATE: u32 = 19;
    pub const VOLUME: u32 = 20;
    pub const FELT: u32 = 21;
    pub const SPREAD: u32 = 22;
    pub const STIFFNESS: u32 = 23;
    pub const COUPLING: u32 = 24;
    pub const BODY: u32 = 25;
    pub const WARMTH: u32 = 26;
    pub const WIDTH: u32 = 27;
    pub const TAIL: u32 = 28;
}

/// About 4 dB above the calibrated Upright, which matches the electric models
/// over the keyboard (mean level of a 1 s note at velocity 100).
pub const UPRIGHT_GAIN: f32 = 1.6;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    Tine,
    Reed,
    Upright,
}

/// Normalized mechanical settings. The model selector is 0 for Tine, 1 for
/// Reed and 2 for Upright; every other value is 0 … 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Patch {
    pub model: Model,
    pub hardness: f64,
    pub wood: f64,
    pub distance: f64,
    pub character: f64,
    pub age: f64,
    pub dynamics: f64,
    pub curve: f64,
    pub decay: f64,
    pub brightness: f64,
    pub resonance: f64,
    pub damper: f64,
    pub noise: f64,
    pub release: f64,
    pub position: f64,
    pub felt: f64,
    pub spread: f64,
    pub stiffness: f64,
    pub coupling: f64,
    pub body: f64,
    pub warmth: f64,
    pub width: f64,
    pub tail: f64,
}

impl Default for Patch {
    fn default() -> Self {
        Self {
            model: Model::Tine,
            hardness: 0.46,
            wood: 0.,
            distance: 0.58,
            character: 0.5,
            age: 0.0,
            dynamics: 0.5,
            curve: 0.5,
            decay: 0.5,
            brightness: 0.5,
            resonance: 0.5,
            damper: 0.5,
            noise: 0.0,
            release: 0.5,
            position: 0.40,
            felt: 0.,
            spread: 0.3,
            stiffness: 0.5,
            coupling: 0.5,
            body: 0.5,
            warmth: 0.5,
            width: 0.5,
            tail: 0.5,
        }
    }
}

impl Patch {
    fn set(&mut self, id: u32, value: f64) {
        if !value.is_finite() {
            return;
        }
        if id == param::MODEL {
            self.model = match value.round() {
                ..1. => Model::Tine,
                1. => Model::Reed,
                _ => Model::Upright,
            };
            return;
        }
        let value = value.clamp(0., 1.);
        match id {
            param::HARDNESS => self.hardness = value,
            param::WOOD => self.wood = value,
            param::DISTANCE => self.distance = value,
            param::CHARACTER => self.character = value,
            param::AGE => self.age = value,
            param::DYNAMICS => self.dynamics = value,
            param::CURVE => self.curve = value,
            param::DECAY => self.decay = value,
            param::BRIGHTNESS => self.brightness = value,
            param::RESONANCE => self.resonance = value,
            param::DAMPER => self.damper = value,
            param::NOISE => self.noise = value,
            param::RELEASE => self.release = value,
            param::POSITION => self.position = value,
            param::FELT => self.felt = value,
            param::SPREAD => self.spread = value,
            param::STIFFNESS => self.stiffness = value,
            param::COUPLING => self.coupling = value,
            param::BODY => self.body = value,
            param::WARMTH => self.warmth = value,
            param::WIDTH => self.width = value,
            param::TAIL => self.tail = value,
            _ => {}
        }
    }

    /// The Upright engine's settings. Each control is neutral at its default,
    /// where the engine plays the calibrated piano; the shared controls keep
    /// the meaning they have for the electric models.
    pub fn upright(&self) -> UprightOptions {
        let calibrated = UprightOptions::default();
        let f = |x: f64| x as f32;
        let octaves = |x: f64, span: f32| 2f32.powf(span * (f(x) - 0.5));
        UprightOptions {
            knock: calibrated.knock * (1. + 2. * f(self.noise)),
            board: calibrated.board * 2. * f(self.body),
            unison_cents: 3. * f(self.spread),
            pedal_resonance: f(self.resonance),
            velocity_exponent: octaves(self.curve, 2.),
            velocity_range: 2. * f(self.dynamics),
            hardness_db: 12. * (f(self.hardness) - 0.46),
            felt: f(self.felt),
            character_db: 6. * (f(self.character) - 0.5),
            decay: octaves(self.decay, 2.),
            stiffness: octaves(self.stiffness, 4.),
            coupling_db: 12. * (f(self.coupling) - 0.5),
            damper_time: 2f32.powf(2. * f(self.release - self.damper)),
            damper_slope: 2. * calibrated.damper_slope * f(self.damper),
            age: f(self.age),
            warmth_hz: calibrated.warmth_hz * octaves(self.warmth, 3.),
            tail: calibrated.tail * octaves(self.tail, 2.),
            width: 2. * f(self.width),
            gain: UPRIGHT_GAIN,
            ..calibrated
        }
    }
}

/// Soft ceiling of the electric sum: transparent up to the knee, then a tanh
/// shoulder that approaches full scale without a kink, so dense loud chords
/// saturate instead of clipping before the amplifier.
fn ceiling(x: f32) -> f32 {
    const KNEE: f32 = 0.75;
    let level = x.abs();
    if level <= KNEE {
        x
    } else {
        x.signum() * (KNEE + (1. - KNEE) * ((level - KNEE) / (1. - KNEE)).tanh())
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Gate {
    Damped,
    Pedal,
    Held,
}

struct ElectricVoice {
    channel: u8,
    key: u8,
    id: u32,
    gate: Gate,
    order: u64,
    model: Model,
    voice: Voice,
    // Short continuity ramp when the slot has to take over another key, on
    // the bus of the key it replaced, in oversampled steps.
    residual: f64,
    residual_model: Model,
    fade: u32,
}

/// The bus a model's voices play into.
fn bus(model: Model) -> usize {
    usize::from(model == Model::Reed)
}

/// Construct off the audio thread. Processing, patch changes and reset reuse
/// the same bounded storage. Both stereo channels receive the dry pickup mix.
pub struct ForteProcessor {
    patch: Patch,
    rate: f64,
    keys: Vec<ElectricVoice>,
    upright: Upright,
    /// Tine (and an Upright, which never sounds here) and Reed.
    buses: [Bus; 2],
    pedals: [bool; 16],
    order: u64,
    last_key: u8,
    fade_steps: u32,
}

impl Default for ForteProcessor {
    fn default() -> Self {
        Self::new(Patch::default())
    }
}

impl ForteProcessor {
    pub fn new(patch: Patch) -> Self {
        let mut processor = Self {
            patch: Patch::default(),
            rate: INITIAL_RATE.into(),
            keys: Vec::with_capacity(POLYPHONY),
            upright: Upright::new(INITIAL_RATE, patch.upright()),
            buses: [Model::Tine, Model::Reed].map(|m| Bus::new(INITIAL_RATE.into(), m)),
            pedals: [false; 16],
            order: 0,
            last_key: 60,
            fade_steps: voice::oversampled(INITIAL_RATE * 0.002),
        };
        processor.replace_patch(patch);
        processor
    }

    pub fn patch(&self) -> Patch {
        self.patch
    }

    /// Preserve ringing notes. Each new strike uses the current patch.
    pub fn replace_patch(&mut self, patch: Patch) {
        self.patch.model = patch.model;
        self.patch.set(param::HARDNESS, patch.hardness);
        self.patch.set(param::WOOD, patch.wood);
        self.patch.set(param::DISTANCE, patch.distance);
        self.patch.set(param::CHARACTER, patch.character);
        self.patch.set(param::AGE, patch.age);
        self.patch.set(param::DYNAMICS, patch.dynamics);
        self.patch.set(param::CURVE, patch.curve);
        self.patch.set(param::DECAY, patch.decay);
        self.patch.set(param::BRIGHTNESS, patch.brightness);
        self.patch.set(param::RESONANCE, patch.resonance);
        self.patch.set(param::DAMPER, patch.damper);
        self.patch.set(param::NOISE, patch.noise);
        self.patch.set(param::RELEASE, patch.release);
        self.patch.set(param::POSITION, patch.position);
        for (id, value) in [
            (param::FELT, patch.felt),
            (param::SPREAD, patch.spread),
            (param::STIFFNESS, patch.stiffness),
            (param::COUPLING, patch.coupling),
            (param::BODY, patch.body),
            (param::WARMTH, patch.warmth),
            (param::WIDTH, patch.width),
            (param::TAIL, patch.tail),
        ] {
            self.patch.set(id, value);
        }
        self.upright.set_options(self.patch.upright());
    }

    pub fn active_voices(&self) -> usize {
        self.keys.len() + self.upright.active_voices()
    }

    /// The Upright engine's action, for the drawing.
    /// Cuts the voices matching `key`, `id` and `channel` (`None`: any) at once: the electric
    /// keys stop, the Upright's fade out within 2 ms, and a bus no key feeds any more drops its
    /// filter tails too, so the sound stops at once.
    pub fn choke(&mut self, key: Option<u8>, id: Option<u32>, channel: Option<u8>) {
        self.keys.retain(|v| {
            !(key.is_none_or(|k| k == v.key)
                && id.is_none_or(|i| i == v.id)
                && channel.is_none_or(|c| c == v.channel))
        });
        self.upright.choke(key, id, channel);
        for (index, bus_state) in self.buses.iter_mut().enumerate() {
            if !self.keys.iter().any(|v| bus(v.model) == index) {
                bus_state.reset();
            }
        }
    }

    pub fn upright_state(&self) -> UprightState {
        self.upright.state()
    }

    /// The last struck key of any model.
    pub fn last_key(&self) -> u8 {
        self.last_key
    }

    fn set_param(&mut self, id: u32, value: f64) {
        self.patch.set(id, value);
        self.upright.set_options(self.patch.upright());
    }

    fn strike(&mut self, channel: u8, key: u8, id: u32, velocity: u8) {
        self.last_key = key;
        if self.patch.model == Model::Upright {
            self.order = self.order.wrapping_add(1);
            self.upright.note_on(Note {
                channel,
                key,
                id: if id == NOTE_ID_NONE { NO_ID } else { id },
                velocity,
            });
            return;
        }
        let mut next = ElectricVoice {
            channel,
            key,
            id,
            order: self.order,
            gate: Gate::Held,
            model: self.patch.model,
            voice: Voice::new(self.patch, self.rate, key, velocity),
            residual: 0.,
            residual_model: self.patch.model,
            fade: 0,
        };
        self.order = self.order.wrapping_add(1);
        let same = self
            .keys
            .iter()
            .position(|v| v.channel == channel && v.key == key);
        let index = if let Some(index) = same {
            let old = &self.keys[index];
            if old.model == next.model {
                next.voice.inherit(&old.voice);
                next.residual = old.residual;
                next.residual_model = old.residual_model;
                next.fade = old.fade;
                self.keys[index] = next;
                return;
            }
            index
        } else if self.keys.len() < POLYPHONY {
            self.keys.push(next);
            return;
        } else {
            // Prefer a damper tail, then a pedal-held note, then the oldest
            // physically held key. Full capacity guarantees a victim.
            self.keys
                .iter()
                .enumerate()
                .min_by_key(|(_, v)| (v.gate, v.order))
                .unwrap()
                .0
        };
        let old = &self.keys[index];
        // A pending ramp of the old slot on another bus is dropped; it is at
        // most 2 ms of a key that was itself stolen.
        next.residual = old.voice.last
            + if old.residual_model == old.model {
                old.residual * f64::from(old.fade) / f64::from(self.fade_steps)
            } else {
                0.
            };
        next.residual_model = old.model;
        next.fade = self.fade_steps;
        self.keys[index] = next;
    }

    fn release(&mut self, channel: u8, key: u8, id: u32) {
        self.upright
            .release(Some(key), (id != NOTE_ID_NONE).then_some(id), Some(channel));
        if let Some(v) = self.keys.iter_mut().find(|v| {
            v.channel == channel
                && v.key == key
                && v.gate == Gate::Held
                && (id == NOTE_ID_NONE || id == v.id)
        }) {
            v.gate = if self.pedals[channel as usize] {
                Gate::Pedal
            } else {
                Gate::Damped
            };
        }
    }

    fn pedal(&mut self, channel: u8, down: bool) {
        self.pedals[channel as usize] = down;
        self.upright.set_pedal(channel, down);
        if !down {
            for v in &mut self.keys {
                if v.channel == channel && v.gate == Gate::Pedal {
                    v.gate = Gate::Damped;
                }
            }
        }
    }

    fn apply(&mut self, event: EventKind) {
        match event {
            EventKind::NoteOn {
                channel,
                key,
                note_id,
                velocity,
            } if channel < 16 && key < 128 => {
                if velocity == 0 {
                    self.release(channel, key, note_id);
                } else {
                    self.strike(channel, key, note_id, velocity.min(127));
                }
            }
            EventKind::NoteOff {
                channel,
                key,
                note_id,
            } => self.release(channel, key, note_id),
            EventKind::Midi([status, cc, value]) if status & 0xf0 == 0xb0 => {
                let channel = status & 15;
                match cc {
                    64 => self.pedal(channel, value >= 64),
                    120 => self.choke(None, None, Some(channel)),
                    121 => self.pedal(channel, false),
                    123 => {
                        self.pedal(channel, false);
                        self.upright.release(None, None, Some(channel));
                        for v in &mut self.keys {
                            if v.channel == channel {
                                v.gate = Gate::Damped;
                            }
                        }
                    }
                    _ => {}
                }
            }
            EventKind::AllNotesOff => {
                self.pedals.fill(false);
                self.upright.all_notes_off();
                for v in &mut self.keys {
                    v.gate = Gate::Damped;
                }
            }
            EventKind::Param { id, value } | EventKind::ParamEdit { id, value, .. } => {
                self.set_param(id, value)
            }
            _ => {}
        }
    }

    /// Overwrites both channels: the electric models in mono, the Upright in
    /// stereo on top.
    fn render(&mut self, left: &mut [f32], right: &mut [f32]) {
        left.fill(0.);
        let Self {
            keys,
            buses,
            fade_steps,
            ..
        } = self;
        for out in left.chunks_mut(CHUNK) {
            let frames = out.len();
            for bus in buses.iter_mut() {
                bus.begin(frames);
            }
            keys.retain_mut(|v| {
                v.voice
                    .render(buses[bus(v.model)].input(frames), v.gate == Gate::Damped);
                if v.fade > 0 {
                    let ramp = buses[bus(v.residual_model)].input(frames);
                    for sample in ramp.iter_mut().take(v.fade as usize) {
                        *sample += v.residual * f64::from(v.fade) / f64::from(*fade_steps);
                        v.fade -= 1;
                    }
                }
                !v.voice.finished()
            });
            for bus in buses.iter_mut() {
                bus.finish(out);
            }
        }
        // Fixed headroom, independent of voice count and block boundaries.
        for sample in left.iter_mut() {
            *sample = ceiling(*sample * 0.2);
        }
        right.copy_from_slice(left);
        self.upright.render(left, right);
    }

    /// Events use frame offsets within this span. At equal offsets, input
    /// order decides which settings a strike sees. Empty spans accept events.
    pub fn render_events(&mut self, events: &[Event], [left, right]: [&mut [f32]; 2]) {
        let mut cursor = 0;
        for event in events {
            let end = (event.offset as usize).clamp(cursor, left.len());
            if end > cursor {
                self.render(&mut left[cursor..end], &mut right[cursor..end]);
            }
            self.apply(event.kind);
            cursor = end;
        }
        self.render(&mut left[cursor..], &mut right[cursor..]);
    }
}

impl Processor for ForteProcessor {
    fn activate(&mut self, sample_rate: f32, _max_block: usize) -> Result<(), ProcessorError> {
        if !SAMPLE_RATES.contains(&sample_rate) {
            return Err(ProcessorError::UnsupportedSampleRate(sample_rate));
        }
        self.rate = sample_rate.into();
        self.fade_steps = voice::oversampled(sample_rate * 0.002);
        self.upright = Upright::new(sample_rate, self.patch.upright());
        self.buses = [Model::Tine, Model::Reed].map(|m| Bus::new(self.rate, m));
        self.reset();
        Ok(())
    }
    fn process(
        &mut self,
        _ctx: &ProcessContext,
        events: &[Event],
        io: &mut StereoIo<'_>,
    ) -> ProcessStatus {
        let [left, right] = &mut io.output;
        self.render_events(events, [left, right]);
        ProcessStatus::Continue
    }
    fn latency(&self) -> u32 {
        0
    }
    fn reset(&mut self) {
        self.keys.clear();
        self.upright.reset();
        for bus in &mut self.buses {
            bus.reset();
        }
        self.pedals.fill(false);
        self.order = 0;
    }
}
