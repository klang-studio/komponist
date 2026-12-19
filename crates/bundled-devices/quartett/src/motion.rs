//! Monitor the first desk player without feeding anything back into the waveguides.
use crate::{Instrument, SAMPLE_RATE};
use komponist_processor::SampleTap;
use std::sync::Arc;

/// Intervals above the nut in semitones, signed bridge levels (negative for
/// sympathetic strings), hand, frog-to-tip fraction, beta, force, signed speed,
/// one-based articulation, slow motion phase and direction change counter.
pub const CHANNELS: [&str; 16] = [
    "pitch0",
    "pitch1",
    "pitch2",
    "pitch3",
    "level0",
    "level1",
    "level2",
    "level3",
    "hand",
    "bow",
    "contact",
    "force",
    "speed",
    "art",
    "wave",
    "direction",
];

pub(crate) struct Motion {
    pub tap: Arc<SampleTap>,
    levels: [f32; 4],
}
impl Default for Motion {
    fn default() -> Self {
        Self {
            tap: Arc::new(SampleTap::new(32)),
            levels: [0.; 4],
        }
    }
}
impl Motion {
    pub fn reset(&mut self) {
        self.levels.fill(0.);
    }
    pub fn publish(&mut self, voice: &Instrument, frames: usize, rate: f32) {
        if !self.tap.begin(frames) {
            self.reset();
            return;
        }
        let mut pose = [0.; 16];
        voice
            .player
            .pose(voice.n as f64 / f64::from(SAMPLE_RATE), &mut pose);
        // Peak hold across individual zero crossings of the bridge velocity.
        let decay = (-(frames as f32) / (rate * 0.09)).exp();
        let mut active = false;
        for (i, s) in voice.strings.iter().enumerate() {
            let level = (s.bridge_wave().abs() * 8.)
                .sqrt()
                .min(1.)
                .max(self.levels[i] * decay);
            self.levels[i] = level;
            pose[4 + i] = if pose[4 + i] > 0. {
                level.max(0.35)
            } else if level > 0.005 {
                -level
            } else {
                0.
            };
            active |= pose[4 + i] != 0.;
        }
        if !active {
            pose.fill(0.);
        }
        for value in &mut pose {
            if !value.is_finite() {
                *value = 0.;
            }
        }
        self.tap.push(&pose);
    }
}
