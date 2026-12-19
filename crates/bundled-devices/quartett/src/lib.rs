//! Quartett's 48 kHz stereo instrument core. The host supplies events at slice boundaries.
#![forbid(unsafe_code)]
mod arco;
mod body;
mod device;
mod dsp;
pub use device::{NAME, SPEC, group_params};
mod instrument;
mod instruments;
pub mod motion;
pub use instruments::{Model as InstrumentModel, model};
mod output;
mod player;
mod processor;
mod string;
use instrument::Instrument;
pub use instruments::{Inst as Model, StringType};
pub use player::{Art as Articulation, Release};
pub use processor::dsp;
/// The 31-tap halfband samples the odd phase, so its centre arrives at
/// output frame (15 - 1) / 2 before the aligned convolution and modal delay.
pub const LATENCY_FRAMES: usize = body::CONV_BLOCK + 7;
pub const SAMPLE_RATE: u32 = 48_000;
pub struct Quartett {
    voice: Instrument,
    pending: [(u8, u8); 4],
    count: usize,
}
impl Quartett {
    /// Construct off the audio thread, including all delay lines and convolution spectra.
    pub fn new(model: Model, art: Articulation, strings: StringType, mute: bool) -> Self {
        Self {
            voice: Instrument::new(model, art, strings, mute),
            pending: [(0, 0); 4],
            count: 0,
        }
    }
    pub fn reset(&mut self) {
        self.count = 0;
        self.voice.reset();
    }
    fn time(&self) -> f64 {
        self.voice.n as f64 / SAMPLE_RATE as f64
    }
    fn flush(&mut self) {
        if self.count != 0 {
            let t = self.time();
            self.voice.player.chord(t, &self.pending[..self.count]);
            self.count = 0;
        }
    }
    /// Accumulate simultaneous note-ons up to the number of strings.
    pub fn note_on(&mut self, key: u8, velocity: u8) {
        if velocity == 0 {
            return self.note_off(key);
        }
        let model = &self.voice.player.m;
        if !(model.lo..=model.hi).contains(&key) {
            return;
        }
        if let Some(pair) = self.pending[..self.count]
            .iter_mut()
            .find(|pair| pair.0 == key)
        {
            pair.1 = velocity.min(127);
        } else if self.count < 4 {
            self.pending[self.count] = (key, velocity.min(127));
            self.count += 1;
        }
    }
    pub fn note_off(&mut self, key: u8) {
        if !(self.voice.player.m.lo..=self.voice.player.m.hi).contains(&key) {
            return;
        }
        self.flush();
        let t = self.time();
        self.voice.player.release(t, key);
    }
    pub fn controller(&mut self, number: u8, value: u8) {
        if number == 120 {
            return self.reset();
        }
        if number == 123 {
            self.flush();
        }
        let t = self.time();
        self.voice.player.controller(t, number, value.min(127));
    }
    pub fn expression(&mut self, pressure: u8, bend_semitones: f32) {
        self.voice.player.expression(pressure, bend_semitones);
    }
    pub fn set_release(&mut self, release: Release) {
        self.voice.player.p.release = release;
    }
    /// Render exactly the requested span. Empty calls do not end a chord.
    pub fn process(&mut self, out: &mut [[f32; 2]]) {
        if !out.is_empty() {
            self.flush();
        }
        for frame in out {
            *frame = self.voice.tick();
        }
    }
}

#[cfg(test)]
mod tests;
