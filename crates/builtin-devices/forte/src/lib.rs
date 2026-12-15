//! Forte's polyphonic electric piano processor. One physical resonator per
//! (channel, key), with an independent sustain pedal on each MIDI channel.
#![forbid(unsafe_code)]

use komponist_device_core::{INITIAL_RATE, SAMPLE_RATES};
use komponist_processor::{
    Event, EventKind, NOTE_ID_NONE, ProcessContext, ProcessStatus, Processor, ProcessorError,
    StereoIo,
};
use voice::Voice;

mod device;
#[cfg(test)]
mod tests;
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
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    Tine,
    Reed,
}

/// Normalized mechanical settings. The model selector is 0 for Tine and 1 for Reed.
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
        }
    }
}

impl Patch {
    fn set(&mut self, id: u32, value: f64) {
        if !value.is_finite() {
            return;
        }
        let value = value.clamp(0., 1.);
        match id {
            param::MODEL => {
                self.model = if value < 0.5 {
                    Model::Tine
                } else {
                    Model::Reed
                }
            }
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
            _ => {}
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Gate {
    Damped,
    Pedal,
    Held,
}

struct Key {
    channel: u8,
    key: u8,
    id: u32,
    gate: Gate,
    order: u64,
    model: Model,
    voice: Voice,
    // Short continuity ramp when the slot has to take over another key.
    residual: f32,
    fade: u32,
}

/// Construct off the audio thread. Processing, patch changes and reset reuse
/// the same bounded storage. Both stereo channels receive the dry pickup mix.
pub struct ForteProcessor {
    patch: Patch,
    rate: f64,
    keys: Vec<Key>,
    pedals: [bool; 16],
    order: u64,
    fade_frames: u32,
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
            pedals: [false; 16],
            order: 0,
            fade_frames: (INITIAL_RATE * 0.002) as u32,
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
    }

    pub fn active_voices(&self) -> usize {
        self.keys.len()
    }

    fn strike(&mut self, channel: u8, key: u8, id: u32, velocity: u8) {
        let mut next = Key {
            channel,
            key,
            id,
            order: self.order,
            gate: Gate::Held,
            model: self.patch.model,
            voice: Voice::new(self.patch, self.rate, key, velocity),
            residual: 0.,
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
        next.residual =
            old.voice.last as f32 + old.residual * old.fade as f32 / self.fade_frames as f32;
        next.fade = self.fade_frames;
        self.keys[index] = next;
    }

    fn release(&mut self, channel: u8, key: u8, id: u32) {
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
                    120 => self.keys.retain(|v| v.channel != channel),
                    121 => self.pedal(channel, false),
                    123 => {
                        self.pedal(channel, false);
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
                for v in &mut self.keys {
                    v.gate = Gate::Damped;
                }
            }
            EventKind::Param { id, value } | EventKind::ParamEdit { id, value, .. } => {
                self.patch.set(id, value)
            }
            _ => {}
        }
    }

    fn render(&mut self, out: &mut [f32]) {
        out.fill(0.);
        self.keys.retain_mut(|v| {
            v.voice.render(out, v.gate == Gate::Damped);
            for sample in out.iter_mut().take(v.fade as usize) {
                *sample += v.residual * v.fade as f32 / self.fade_frames as f32;
                v.fade -= 1;
            }
            !v.voice.finished()
        });
        // Fixed headroom, independent of voice count and block boundaries.
        for sample in out {
            *sample = (*sample * 0.2).clamp(-1., 1.);
        }
    }

    /// Events use frame offsets within this span. At equal offsets, input
    /// order decides which settings a strike sees. Empty spans accept events.
    pub fn render_events(&mut self, events: &[Event], [left, right]: [&mut [f32]; 2]) {
        let mut cursor = 0;
        for event in events {
            let end = (event.offset as usize).clamp(cursor, left.len());
            if end > cursor {
                self.render(&mut left[cursor..end]);
            }
            self.apply(event.kind);
            cursor = end;
        }
        self.render(&mut left[cursor..]);
        right.copy_from_slice(left);
    }
}

impl Processor for ForteProcessor {
    fn activate(&mut self, sample_rate: f32, _max_block: usize) -> Result<(), ProcessorError> {
        if !SAMPLE_RATES.contains(&sample_rate) {
            return Err(ProcessorError::UnsupportedSampleRate(sample_rate));
        }
        self.rate = sample_rate.into();
        self.fade_frames = (self.rate * 0.002).round() as u32;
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
        self.pedals.fill(false);
        self.order = 0;
    }
}
