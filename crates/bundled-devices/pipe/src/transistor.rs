//! Transistor organ ported from the Pipe spike. Each pitch class shares a
//! top-octave clock, so the divider outputs stay locked across octaves.

use core::f32::consts::TAU;

use klang_dsp::biquad::{Biquad, BiquadCoefs};

use crate::{
    dsp::{smoothing, tuning},
    keys::Key,
};

const TOP_C: u8 = 120;
const CLOCK_WRAP: f64 = 2048.0;
const FEET: [i16; 4] = [-12, 0, 12, 24];
const PITCHES: usize = TOP_C as usize + 1;

#[derive(Clone, Copy, Default)]
pub(crate) struct TransistorSettings {
    pub(crate) tabs: [bool; 4],
    pub(crate) reed: bool,
    pub(crate) brightness: f32,
    pub(crate) vibrato: f32,
    pub(crate) rate: f32,
    pub(crate) bass: [bool; 2],
    pub(crate) bass_level: f32,
}

#[derive(Clone, Copy, Default)]
struct Gate {
    gain: f32,
    held: bool,
}

impl Gate {
    fn tick(&mut self, step: f32) -> f64 {
        self.gain += step * (if self.held { 1.0 } else { 0.0 } - self.gain);
        if self.gain < 0.000_1 && !self.held {
            self.gain = 0.0;
        }
        f64::from(self.gain)
    }
}

/// Only sounding or releasing keys enter the per-frame divider mix.
struct Gates {
    keys: [Gate; 128],
    active: u128,
}

impl Gates {
    fn new() -> Self {
        Self {
            keys: [Gate::default(); 128],
            active: 0,
        }
    }

    fn set(&mut self, pitch: u8, held: bool) {
        self.keys[usize::from(pitch)].held = held;
        if held {
            self.active |= 1 << pitch;
        }
    }

    fn mix<const N: usize>(
        &mut self,
        step: f32,
        offsets: [i16; N],
        gains: [f32; N],
        mut wave: impl FnMut(i16) -> f64,
    ) -> f64 {
        let mut pending = self.active;
        let mut sum = 0.0;
        while pending != 0 {
            let pitch = pending.trailing_zeros() as usize;
            pending &= pending - 1;
            let gate = self.keys[pitch].tick(step);
            if gate == 0.0 {
                self.active &= !(1 << pitch);
            } else {
                for (offset, gain) in offsets.into_iter().zip(gains) {
                    if gain > 0.000_1 {
                        sum += wave(pitch as i16 + offset) * gate * f64::from(gain);
                    }
                }
            }
        }
        sum
    }
}

fn blep(phase: f64, step: f64) -> f64 {
    if phase < step {
        let t = phase / step;
        t + t - t * t - 1.0
    } else if phase > 1.0 - step {
        let t = (phase - 1.0) / step;
        t * t + t + t + 1.0
    } else {
        0.0
    }
}

#[derive(Clone, Copy)]
struct Divider {
    class: usize,
    ratio: f64,
}

const DIVIDERS: [Divider; PITCHES] = {
    let mut table = [Divider {
        class: 0,
        ratio: 0.0,
    }; PITCHES];
    let mut note = 0;
    while note < table.len() {
        let class = note % 12;
        let division = (TOP_C as usize + class - note) / 12;
        table[note] = Divider {
            class,
            ratio: 1.0 / ((1u32 << division) as f64),
        };
        note += 1;
    }
    table
};

fn square(note: usize, phase: &[f64; 12], steps: &[f64; 12], mod_ratio: f64) -> f64 {
    let Divider { class, ratio } = DIVIDERS[note];
    let step = steps[class] * ratio * mod_ratio;
    if step >= 0.45 {
        return 0.0;
    }
    let phase = (phase[class] * ratio).fract();
    let base = if phase < 0.5 { 1.0 } else { -1.0 };
    base + blep(phase, step) - blep((phase + 0.5).fract(), step)
}

pub(crate) struct Transistor {
    rate: f32,
    a4: f32,
    settings: TransistorSettings,
    master_phase: [f64; 12],
    master_steps: [f64; 12],
    manual: Gates,
    bass: Gates,
    waves: [f64; PITCHES],
    tabs: [f32; 4],
    bass_tabs: [f32; 2],
    reed_level: f32,
    lfo: f32,
    filters: [Biquad; 6],
    coefs: [BiquadCoefs; 6],
    gate_step: f32,
    mix_step: f32,
}

impl Transistor {
    pub(crate) fn new(rate: f32) -> Self {
        let mut organ = Self {
            rate,
            a4: 0.0,
            settings: TransistorSettings::default(),
            master_phase: [0.0; 12],
            master_steps: [0.0; 12],
            manual: Gates::new(),
            bass: Gates::new(),
            waves: [0.0; PITCHES],
            tabs: [0.0; 4],
            bass_tabs: [0.0; 2],
            reed_level: 0.0,
            lfo: 0.0,
            filters: [Biquad::default(); 6],
            coefs: [BiquadCoefs::IDENTITY; 6],
            gate_step: smoothing(0.0015, rate),
            mix_step: smoothing(0.005, rate),
        };
        organ.configure(TransistorSettings::default(), 440.0);
        organ
    }

    pub(crate) fn configure(&mut self, settings: TransistorSettings, a4: f32) {
        if self.a4 != a4 {
            self.master_steps = std::array::from_fn(|i| {
                f64::from(tuning(f32::from(TOP_C) + i as f32, a4)) / f64::from(self.rate)
            });
            self.a4 = a4;
        }
        let b = settings.brightness;
        let rate = self.rate;
        let hz = |freq: f32| freq.min(rate * 0.45);
        self.coefs = [
            BiquadCoefs::low_pass(hz(900.0 + 1800.0 * b), 0.7, rate),
            BiquadCoefs::low_pass(hz(1200.0 + 2400.0 * b), 0.6, rate),
            BiquadCoefs::high_pass(hz(350.0), 0.7, rate),
            BiquadCoefs::peaking(hz(1400.0 + 800.0 * b), 2.0, 9.0, rate),
            BiquadCoefs::peaking(hz(3200.0 + 1200.0 * b), 2.5, 5.0, rate),
            BiquadCoefs::low_pass(hz(600.0), 0.7, rate),
        ];
        self.settings = settings;
    }

    pub(crate) fn reset(&mut self) {
        self.manual = Gates::new();
        self.bass = Gates::new();
        self.filters.iter_mut().for_each(Biquad::reset);
    }

    pub(crate) fn gate(&mut self, key: Key, held: bool) {
        match key {
            Key::Manual(pitch) => self.manual.set(pitch, held),
            Key::Lower(pitch) => self.bass.set(pitch, held),
        }
    }

    pub(crate) fn tick(&mut self) -> f32 {
        self.lfo = (self.lfo + self.settings.rate / self.rate).fract();
        let ratio = f64::from(1.0 + 0.006 * self.settings.vibrato * (TAU * self.lfo).sin());
        for (phase, step) in self.master_phase.iter_mut().zip(self.master_steps) {
            *phase += step * ratio;
            if *phase >= CLOCK_WRAP {
                *phase -= CLOCK_WRAP;
            }
        }
        for (value, target) in self.tabs.iter_mut().zip(self.settings.tabs) {
            *value += self.mix_step * (if target { 1.0 } else { 0.0 } - *value);
        }
        for (value, target) in self.bass_tabs.iter_mut().zip(self.settings.bass) {
            let level = if target {
                self.settings.bass_level
            } else {
                0.0
            };
            *value += self.mix_step * (level - *value);
        }
        self.reed_level +=
            self.mix_step * (if self.settings.reed { 1.0 } else { 0.0 } - self.reed_level);
        let mut computed = 0u128;
        let mut wave = |pitch: i16| {
            if pitch < 0 {
                return 0.0;
            }
            let pitch = pitch as usize;
            let bit = 1u128 << pitch;
            if computed & bit == 0 {
                self.waves[pitch] = square(pitch, &self.master_phase, &self.master_steps, ratio);
                computed |= bit;
            }
            self.waves[pitch]
        };
        // Several held keys or footages can address the same divider output.
        let manual = self.manual.mix(self.gate_step, FEET, self.tabs, &mut wave);
        let bass = self
            .bass
            .mix(self.gate_step, [-12, 0], self.bass_tabs, wave);
        let [flute_a, flute_b, reed_a, reed_b, reed_c, bass_filter] = &mut self.filters;
        let flute = flute_b.tick(flute_a.tick(manual as f32, &self.coefs[0]), &self.coefs[1]);
        let reed = reed_c.tick(
            reed_b.tick(reed_a.tick(manual as f32, &self.coefs[2]), &self.coefs[3]),
            &self.coefs[4],
        );
        let bass = bass_filter.tick(bass as f32, &self.coefs[5]);
        (0.9 * flute + 0.35 * self.reed_level * reed + 0.8 * bass) * 0.12
    }
}

#[cfg(test)]
mod tests {
    use super::{TOP_C, square};

    #[test]
    fn divider_waveforms_follow_one_clock() {
        let mut clock = [0.0; 12];
        let steps = [0.1; 12];
        clock[0] = 100.75;
        assert!(square(usize::from(TOP_C), &clock, &steps, 1.0) < 0.0);
        assert!(square(usize::from(TOP_C) - 12, &clock, &steps, 1.0) > 0.0);
        clock[0] += 1.0;
        assert!(square(usize::from(TOP_C), &clock, &steps, 1.0) < 0.0);
        assert!(square(usize::from(TOP_C) - 12, &clock, &steps, 1.0) < 0.0);
    }
}
