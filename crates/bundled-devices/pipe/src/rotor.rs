//! Rotating speaker ported from the Pipe spike. The measured 122XB supplies the
//! speed ramps. One of the two horn bells is treated as a balancing dummy,
//! as assumed in the spike.

use core::f32::consts::{FRAC_1_SQRT_2, TAU};

use klang_dsp::biquad::{Biquad, BiquadCoefs};
use komponist_device_core::dsp::{OnePole, pole};

use crate::dsp::Delay;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Speed {
    Stop,
    #[default]
    Slow,
    Fast,
}

#[derive(Clone, Copy)]
pub(crate) struct RotorSettings {
    pub(crate) speed: Speed,
    pub(crate) ramp_scale: f32,
    pub(crate) balance: f32,
    pub(crate) mics: f32,
}

#[derive(Default)]
struct Motor {
    rpm: f32,
    target: f32,
    step: f32,
    angle: f32,
}

impl Motor {
    fn target(&mut self, speed: Speed, rpms: [f32; 2], ramps: [f32; 2], scale: f32, rate: f32) {
        self.target = match speed {
            Speed::Stop => 0.0,
            Speed::Slow => rpms[0],
            Speed::Fast => rpms[1],
        };
        let t95 = if self.target > self.rpm {
            ramps[0]
        } else {
            ramps[1]
        } * scale;
        self.step = 1.0 - (-3.0 / (rate * t95)).exp();
    }

    fn tick(&mut self, rate: f32) {
        self.rpm += self.step * (self.target - self.rpm);
        self.angle += self.rpm * (TAU / (60.0 * rate));
        if self.angle >= TAU {
            self.angle -= TAU;
        }
    }
}

pub(crate) struct Rotor {
    rate: f32,
    settings: RotorSettings,
    horn: Motor,
    drum: Motor,
    crossover: [Biquad; 4],
    crossover_coefs: [BiquadCoefs; 2],
    horn_delay: Delay,
    drum_delay: Delay,
    direct: [OnePole; 2],
    reflection: [OnePole; 2],
    drum_tone: [OnePole; 2],
}

impl Rotor {
    pub(crate) fn motion(&self) -> [f32; 2] {
        [self.horn.angle.to_degrees(), self.drum.angle.to_degrees()]
    }

    pub(crate) fn new(rate: f32, settings: RotorSettings) -> Self {
        let mut rotor = Self {
            rate,
            settings,
            horn: Motor {
                angle: 0.3,
                ..Motor::default()
            },
            drum: Motor {
                angle: 1.7,
                ..Motor::default()
            },
            crossover: [Biquad::default(); 4],
            crossover_coefs: [
                BiquadCoefs::low_pass(800.0, FRAC_1_SQRT_2, rate),
                BiquadCoefs::high_pass(800.0, FRAC_1_SQRT_2, rate),
            ],
            horn_delay: Delay::new(0.007 * rate + 8.0),
            drum_delay: Delay::new(0.006 * rate + 8.0),
            direct: [OnePole::default(); 2],
            reflection: [OnePole::default(); 2],
            drum_tone: [OnePole::default(); 2],
        };
        rotor.set(settings);
        rotor.horn.rpm = rotor.horn.target;
        rotor.drum.rpm = rotor.drum.target;
        rotor
    }

    pub(crate) fn set(&mut self, settings: RotorSettings) {
        self.settings = settings;
        self.horn.target(
            settings.speed,
            [48.0, 400.0],
            [0.9, 1.0],
            settings.ramp_scale,
            self.rate,
        );
        self.drum.target(
            settings.speed,
            [40.0, 340.0],
            [5.48, 4.8],
            settings.ramp_scale,
            self.rate,
        );
    }

    pub(crate) fn reset(&mut self) {
        self.crossover.iter_mut().for_each(Biquad::reset);
        self.horn_delay.reset();
        self.drum_delay.reset();
        self.direct.iter_mut().for_each(OnePole::reset);
        self.reflection.iter_mut().for_each(OnePole::reset);
        self.drum_tone.iter_mut().for_each(OnePole::reset);
    }

    pub(crate) fn tick(&mut self, x: f32) -> [f32; 2] {
        self.horn.tick(self.rate);
        self.drum.tick(self.rate);
        // Linkwitz–Riley fourth-order crossover, as in the spike.
        let lo = self.crossover[0].tick(x, &self.crossover_coefs[0]);
        let lo = self.crossover[1].tick(lo, &self.crossover_coefs[0]);
        let hi = self.crossover[2].tick(x, &self.crossover_coefs[1]);
        let hi = self.crossover[3].tick(hi, &self.crossover_coefs[1]);
        self.horn_delay.push(hi);
        self.drum_delay.push(lo);

        // Distance couples to microphone angle: farther microphones see a narrower stereo field.
        let half_angle = self.settings.mics.mul_add(-45.0, 82.5).to_radians();
        let distance_delay = self.settings.mics * 0.002;
        let balance = self.settings.balance;
        let rate = self.rate;
        std::array::from_fn(|m| {
            let mic = [-half_angle, half_angle][m];
            let face = (self.horn.angle - mic).cos().mul_add(0.5, 0.5);
            let d_direct = (0.0005 + distance_delay + 0.34 / 343.0 * (1.0 - face)) * rate + 8.0;
            let direct = self.horn_delay.read(d_direct) * (0.35 + 0.65 * face * face.sqrt());
            let direct = self.direct[m].lp(direct, pole(2500.0 + 10_000.0 * face, rate));
            let d_reflection = (0.0022 + distance_delay + 0.34 / 343.0 * face) * rate + 8.0;
            let reflection = self.horn_delay.read(d_reflection) * (0.50 - 0.25 * face);
            let reflection = self.reflection[m].lp(reflection, pole(8000.0, rate));

            let scoop = (self.drum.angle - mic).cos().mul_add(0.5, 0.5);
            let d_drum =
                (0.0003 + distance_delay + 0.44 / 343.0 * (1.0 - scoop) * 0.4) * rate + 8.0;
            let drum = self.drum_tone[m].lp(
                self.drum_delay.read(d_drum),
                pole(500.0 + 900.0 * scoop, rate),
            );
            let drum = drum * (0.55 + 0.45 * scoop);
            (direct + reflection) * (0.5 + balance) + drum * (1.5 - balance)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{Rotor, RotorSettings, Speed};

    #[test]
    fn horn_reaches_the_slow_speed_first() {
        let fast = RotorSettings {
            speed: Speed::Fast,
            ramp_scale: 1.0,
            balance: 0.5,
            mics: 0.5,
        };
        let mut rotor = Rotor::new(48_000.0, fast);
        rotor.set(RotorSettings {
            speed: Speed::Slow,
            ..fast
        });
        for _ in 0..48_000 {
            rotor.horn.tick(rotor.rate);
            rotor.drum.tick(rotor.rate);
        }
        assert!((rotor.horn.rpm - 48.0) / (400.0 - 48.0) < 0.051);
        assert!((rotor.drum.rpm - 40.0) / (340.0 - 40.0) > 0.5);
    }
}
