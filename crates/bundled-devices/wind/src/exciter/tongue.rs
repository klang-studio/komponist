use crate::{Controls, device::Wire::*, phase::Phase};
use std::f32::consts::TAU;
pub fn attack(p: &Controls, t: f32, v: f32) -> f32 {
    (t / (0.060 - 0.045 * p[Tongue] * (0.5 + 0.5 * v))).min(1.)
}
pub fn flutter(p: &Controls, t: f32) -> f32 {
    let depth = p[Flutter];
    if depth == 0. {
        return 1.;
    }
    1. - 0.45 * depth * (1. + (17. * TAU * t).sin())
}
/// The two growl oscillations resume at the voice's age when the control is enabled.
pub struct Growl {
    carrier: Phase,
    wobble: Phase,
    carrier_step: Phase,
    wobble_step: Phase,
}

impl Growl {
    pub fn new(age: usize, sr: f32) -> Self {
        let carrier_rate = std::f64::consts::TAU * 88. / f64::from(sr);
        let wobble_rate = 23. / f64::from(sr);
        Self {
            carrier: Phase::from_angle(carrier_rate * age as f64),
            wobble: Phase::from_angle(wobble_rate * age as f64),
            carrier_step: Phase::from_angle(carrier_rate),
            wobble_step: Phase::from_angle(wobble_rate),
        }
    }

    pub fn next(&mut self, depth: f32) -> f64 {
        let signal = self.carrier.modulated(0.12 * self.wobble.sine).sine;
        self.carrier.advance(self.carrier_step);
        self.wobble.advance(self.wobble_step);
        f64::from(depth) * signal
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn growl_resumes_the_direct_wave_at_the_voice_age() {
        let start = 132_271;
        for rate in [8000., 48_000., 96_000.] {
            let mut growl = Growl::new(start, rate);
            for age in start..start + 4096 {
                let time = age as f64 / f64::from(rate);
                let reference =
                    (std::f64::consts::TAU * 88. * time + 0.12 * (23. * time).sin()).sin();
                assert!((growl.next(1.) - reference).abs() < 1e-8);
            }
        }
    }
}
