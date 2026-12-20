//! Read-only performance values for the instrument panel.
#[derive(Clone, Copy, Debug, Default)]
pub struct Motion {
    pub key: u8,
    pub(crate) serial: u64,
    pub note: u8,
    pub register: u8,
    /// Valve depression from open to fully engaged.
    pub valves: [f32; 4],
    /// Slide extension in semitones.
    pub slide: f32,
    pub breath: f32,
    pub voices: u8,
}

/// The mechanism channels carry four valve positions, slide travel or hole closure.
pub const CHANNELS: [&str; 16] = [
    "voices", "note", "register", "wave", "key0", "key1", "key2", "key3", "air0", "air1", "air2",
    "air3", "air4", "air5", "air6", "air7",
];

use super::{Controls, Range, device::Wire::*, exciter};
use komponist_processor::SampleTap;
use std::sync::Arc;

/// Use the same endpoints and onset threshold as the synthesis path.
pub fn geometry(get: impl Fn(&str) -> f32) -> (u8, u8, f32) {
    let mut p = Controls([0.; 141]);
    for (i, param) in crate::SPEC.params().iter().enumerate() {
        p.0[crate::device::wire(i).unwrap() as usize] = get(param.id.as_str());
    }
    let range = Range::from(&p);
    let threshold = if p[Model] > 0. {
        exciter::lip::threshold(&p)
    } else if exciter::jet::active(&p) {
        exciter::jet::threshold(&p)
    } else {
        exciter::reed::threshold(&p)
    };
    (range.low, range.high, threshold)
}

#[derive(Default)]
struct History {
    samples: [f32; 32],
    head: usize,
    elapsed: f32,
    phase: f32,
    last_gate: (u64, u8),
    alternate: bool,
}
pub(super) struct Monitor {
    pub tap: Arc<SampleTap>,
    history: History,
}
impl Default for Monitor {
    fn default() -> Self {
        Self {
            tap: Arc::new(SampleTap::new(32)),
            history: History::default(),
        }
    }
}
impl Monitor {
    pub fn reset(&mut self) {
        self.history = History::default();
    }
    pub fn publish(&mut self, m: Motion, p: &Controls, seconds: f32) {
        let h = &mut self.history;
        h.phase = (h.phase + seconds * 4.).fract();
        // Alternate the note-bar intensity on a new gate, including same-pitch
        // retriggers. Zero means rest, 1..2 and 3..4 encode held notes.
        if (m.serial, m.key) != h.last_gate {
            h.last_gate = (m.serial, m.key);
            h.alternate = !h.alternate;
        }
        let air = if m.voices == 0 {
            0.
        } else {
            1. + if h.alternate { 2. } else { 0. } + m.breath.clamp(0., 1.)
        };
        h.elapsed += seconds * 32.;
        let ticks = h.elapsed as usize;
        h.elapsed = h.elapsed.fract();
        for _ in 0..ticks.min(32) {
            h.head = (h.head + 1) % 32;
            h.samples[h.head] = air;
        }
        let mut frame = [0.; 16];
        frame[0] = f32::from(m.voices);
        frame[1] = f32::from(m.note);
        frame[2] = f32::from(m.register);
        frame[3] = m.breath * (std::f32::consts::TAU * h.phase).sin();
        if p[Model] == 0. && m.voices > 0 {
            // Project the sounding length within the current register onto eight holes.
            let spacing = if exciter::jet::active(p) {
                1.
            } else {
                2. - p[WwTaper]
            };
            let offset = 12. * (1. + f32::from(m.register.saturating_sub(1)) * spacing).log2();
            let span = f32::from(m.note) - p[WwSize].round() - offset;
            frame[4] = 8. * (1. - span / (12. * (1. + spacing).log2())).clamp(0., 1.);
        } else if p[Valves] == 2. {
            frame[4] = m.slide;
        } else {
            frame[4..8].copy_from_slice(&m.valves);
        }
        for i in 0..7 {
            frame[8 + i] = h.samples[(h.head + 4 * (i + 1)) % 32];
        }
        frame[15] = air;
        self.tap.push(&frame);
    }
}
