//! The chip stage on the sum of the voices (Pixel proposal §3.5): bits (quantiser) → rate
//! (sample and hold) → the chip character's fixed stages → low pass. The volume follows in the
//! engine.

use komponist_device_core::dsp::flush;

use crate::params::chip;

/// A one-pole low pass; `x − lp(x)` is the high pass.
#[derive(Clone, Copy, Debug, Default)]
struct OnePole {
    z: f32,
}

impl OnePole {
    #[inline]
    fn lp(&mut self, x: f32, a: f32) -> f32 {
        self.z = flush(self.z + a * (x - self.z));
        self.z
    }

    #[inline]
    fn hp(&mut self, x: f32, a: f32) -> f32 {
        x - self.lp(x, a)
    }
}

/// The coefficient of a one-pole at `hz`.
fn one_pole(hz: f32, sample_rate: f32) -> f32 {
    1.0 - (-std::f32::consts::TAU * hz / sample_rate).exp()
}

/// A zero-delay one-pole low pass (bilinear, prewarped): stable up to Nyquist.
#[derive(Clone, Copy, Debug, Default)]
struct Tpt {
    s: f32,
}

impl Tpt {
    #[inline]
    fn lp(&mut self, x: f32, g: f32) -> f32 {
        let v = (x - self.s) * g;
        let y = v + self.s;
        self.s = flush(y + v);
        y
    }
}

/// The highest low pass: at it the low pass is off.
pub const LOWPASS_OFF_HZ: f32 = 20_000.0;
/// The highest rate: at it the sample and hold is off.
pub const RATE_OFF_HZ: f32 = 48_000.0;
/// The level of the handheld character's hiss floor while a voice plays (−66 dB).
const HISS: f32 = 5.0e-4;

/// The chip stage of both channels.
#[derive(Clone, Debug)]
pub struct Stage {
    sample_rate: f32,
    bits: u32,
    rate: f32,
    lowpass: f32,
    character: usize,
    /// Quantiser steps per unit, `None` when transparent (16 bits).
    levels: Option<f32>,
    /// Samples a held value lasts, `None` when the rate is off.
    hold: Option<f64>,
    held: [f32; 2],
    hold_left: f64,
    /// Fixed stages: two high passes, a low pass (coefficients 0 = off).
    hp_a: f32,
    hp_b: f32,
    lp_fixed: f32,
    /// The user low pass (`None` = off).
    lp_g: Option<f32>,
    hp1: [OnePole; 2],
    hp2: [OnePole; 2],
    lpf: [OnePole; 2],
    lp1: [Tpt; 2],
    lp2: [Tpt; 2],
    hiss: u32,
    activity: f32,
}

impl Stage {
    /// A clean stage at `sample_rate`.
    pub fn new(sample_rate: f32) -> Stage {
        let mut stage = Stage {
            sample_rate,
            bits: 16,
            rate: RATE_OFF_HZ,
            lowpass: LOWPASS_OFF_HZ,
            character: chip::CLEAN,
            levels: None,
            hold: None,
            held: [0.0; 2],
            hold_left: 0.0,
            hp_a: 0.0,
            hp_b: 0.0,
            lp_fixed: 0.0,
            lp_g: None,
            hp1: Default::default(),
            hp2: Default::default(),
            lpf: Default::default(),
            lp1: Default::default(),
            lp2: Default::default(),
            hiss: 0x1234_5678,
            activity: 0.0,
        };
        stage.update();
        stage
    }

    /// Clears the filters and the held sample.
    pub fn reset(&mut self) {
        self.held = [0.0; 2];
        self.hold_left = 0.0;
        self.hp1 = Default::default();
        self.hp2 = Default::default();
        self.lpf = Default::default();
        self.lp1 = Default::default();
        self.lp2 = Default::default();
        self.hiss = 0x1234_5678;
        self.activity = 0.0;
    }

    /// Prepares for `sample_rate`.
    pub fn set_sample_rate(&mut self, sample_rate: f32) {
        self.sample_rate = sample_rate;
        self.update();
    }

    /// Sets bits (2 … 16), rate (Hz), low pass (Hz) and the character ([`chip`]).
    pub fn set(&mut self, bits: u32, rate: f32, lowpass: f32, character: usize) {
        (self.bits, self.rate, self.lowpass, self.character) = (bits, rate, lowpass, character);
        self.update();
    }

    fn update(&mut self) {
        let sr = self.sample_rate;
        self.levels = (self.bits < 16).then(|| (1u32 << (self.bits.clamp(2, 16) - 1)) as f32);
        self.hold = (self.rate < RATE_OFF_HZ - 1.0 && self.rate < sr)
            .then(|| f64::from(sr) / f64::from(self.rate.max(1.0)));
        let (hp_a, hp_b, lp) = match self.character {
            chip::CONSOLE => (90.0, 440.0, 14_000.0),
            chip::HANDHELD => (30.0, 0.0, 10_000.0),
            chip::HOME => (5.0, 0.0, 12_000.0),
            _ => (5.0, 0.0, 0.0),
        };
        let coefficient = |hz: f32| {
            if hz > 0.0 && hz < 0.45 * sr {
                one_pole(hz, sr)
            } else {
                0.0
            }
        };
        self.hp_a = coefficient(hp_a);
        self.hp_b = coefficient(hp_b);
        self.lp_fixed = coefficient(lp);
        self.lp_g = (self.lowpass < LOWPASS_OFF_HZ - 1.0).then(|| {
            let w = (std::f32::consts::PI * self.lowpass.min(0.45 * sr) / sr).tan();
            w / (1.0 + w)
        });
    }

    /// One stereo sample; `playing` says whether a voice sounds (it gates the hiss floor).
    pub fn process(&mut self, input: [f32; 2], playing: bool) -> [f32; 2] {
        let mut x = input;
        if let Some(levels) = self.levels {
            for s in &mut x {
                *s = (*s * levels).round() / levels;
            }
        }
        if let Some(hold) = self.hold {
            self.hold_left -= 1.0;
            if self.hold_left <= 0.0 {
                self.hold_left += hold;
                self.held = x;
            }
            x = self.held;
        } else {
            self.held = x;
        }
        let target = if playing { 1.0 } else { 0.0 };
        self.activity = flush(self.activity + 0.001 * (target - self.activity));
        for (c, s) in x.iter_mut().enumerate() {
            let mut y = *s;
            if self.hp_a > 0.0 {
                y = self.hp1[c].hp(y, self.hp_a);
            }
            if self.hp_b > 0.0 {
                y = self.hp2[c].hp(y, self.hp_b);
            }
            match self.character {
                // The console's mixer compresses loud sums a little.
                chip::CONSOLE => y /= 1.0 + 0.35 * y.abs(),
                // The home computer's output stage saturates mildly.
                chip::HOME => y = (1.4 * y).tanh() / 1.4,
                chip::HANDHELD => {
                    self.hiss ^= self.hiss << 13;
                    self.hiss ^= self.hiss >> 17;
                    self.hiss ^= self.hiss << 5;
                    let noise = (self.hiss as f32 / u32::MAX as f32) * 2.0 - 1.0;
                    y += noise * HISS * self.activity;
                }
                _ => {}
            }
            if self.lp_fixed > 0.0 {
                y = self.lpf[c].lp(y, self.lp_fixed);
            }
            if let Some(g) = self.lp_g {
                y = self.lp2[c].lp(self.lp1[c].lp(y, g), g);
            }
            *s = y;
        }
        x
    }
}
