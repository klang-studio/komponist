use std::f32::consts::PI;

use komponist_device_core::dsp::{OnePole, pole};

use crate::dsp::{Noise, smoothing};

use super::{Build, noise};

const TRAVEL_AT_NOMINAL_FLOW: f32 = 4.0;
const REVERSAL_SECONDS: f32 = 0.12;
const NOMINAL_PRESSURE: f32 = 1.6;

pub(super) struct Bellows {
    inverse_rate: f32,
    bellows_smoothing: f32,
    reservoir_smoothing: f32,
    breathing_poles: [f32; 2],
    breathing_state: [OnePole; 2],
    rng: Noise,
    travel: f32,
    dip: f32,
    sign: f32,
    pressure: f32,
}

impl Bellows {
    pub(super) fn motion(&self) -> [f32; 2] {
        [self.pressure.clamp(-1.0, 1.0), self.sign]
    }

    pub(super) fn new(rate: f32) -> Self {
        Self {
            inverse_rate: rate.recip(),
            bellows_smoothing: smoothing(0.012, rate),
            reservoir_smoothing: smoothing(0.035, rate),
            breathing_poles: [pole(1.5, rate), pole(0.6, rate)],
            breathing_state: [OnePole::default(); 2],
            rng: Noise::new(99),
            travel: 0.0,
            dip: 0.0,
            sign: 1.0,
            pressure: 0.0,
        }
    }

    pub(super) fn tick(
        &mut self,
        build: Build,
        expression: f32,
        breathing: f32,
        automatic: bool,
        drawing: f32,
    ) -> f32 {
        let nominal = NOMINAL_PRESSURE * expression;
        if build == Build::Harmonium {
            // The harmonium's reservoir supplies only positive pressure and
            // steadies the wind, with a small drop under sustained load.
            let target = nominal * (1.0 - 0.055 * drawing.min(2.0));
            self.pressure += self.reservoir_smoothing * (target - self.pressure);
            return self.pressure;
        }

        let breath = if breathing > 0.0 {
            let gust = self.breathing_state[0].lp(noise(&mut self.rng), self.breathing_poles[0]);
            self.breathing_state[1].lp(gust, self.breathing_poles[1]) * breathing * 6.0
        } else {
            0.0
        };
        if !automatic && self.dip > 0.5 {
            // Cancel a reversal that has not changed direction yet. The
            // signed-pressure smoother recovers in the current direction.
            self.dip = 0.0;
            self.travel = 0.0;
        }
        if automatic && drawing > 0.0 && nominal > 0.0 && self.dip == 0.0 {
            self.travel += (0.4 + 0.6 * nominal) * (0.5 + drawing.min(2.0)) * self.inverse_rate;
            if self.travel >= TRAVEL_AT_NOMINAL_FLOW {
                self.dip = 1.0;
            }
        }
        let mut target = nominal * (1.0 + breath);
        if self.dip > 0.0 {
            let previous = self.dip;
            self.dip = (self.dip - self.inverse_rate / REVERSAL_SECONDS).max(0.0);
            if previous > 0.5 && self.dip <= 0.5 {
                self.sign = -self.sign;
                self.travel = 0.0;
            }
            target *= 1.0 - (PI * self.dip).sin().max(0.0);
        }
        // Smooth signed rather than absolute pressure so the two reeds swap
        // drive at zero even when the target changes direction mid-sample.
        self.pressure += self.bellows_smoothing * (target * self.sign - self.pressure);
        self.pressure
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn automatic_reversal_crosses_zero_without_a_pressure_step() {
        const RATE: f32 = 48_000.0;
        let mut bellows = Bellows::new(RATE);
        let mut previous = 0.0_f32;
        let mut crossing = None;
        for i in 0..(RATE as usize * 7) {
            let pressure = bellows.tick(Build::Accordion, 0.625, 0.0, true, 0.75);
            if previous >= 0.0 && pressure < 0.0 {
                assert!(previous.abs().max(pressure.abs()) < 0.002);
                crossing = Some(i as f32 / RATE);
                break;
            }
            previous = pressure;
        }
        assert!((3.0..6.0).contains(&crossing.unwrap()));
    }

    #[test]
    fn switching_reversal_off_cancels_only_a_pending_flip() {
        let mut bellows = Bellows::new(8_000.0);
        let advance = |bellows: &mut Bellows, automatic| {
            bellows.tick(Build::Accordion, 0.625, 0.0, automatic, 0.75)
        };
        for _ in 0..800 {
            advance(&mut bellows, false);
        }
        bellows.travel = TRAVEL_AT_NOMINAL_FLOW;
        for _ in 0..350 {
            advance(&mut bellows, true);
        }
        assert!(bellows.dip > 0.5 && bellows.sign > 0.0);
        let before = bellows.pressure;
        let after = advance(&mut bellows, false);
        assert!(after > before && after - before < 0.02);
        for _ in 0..800 {
            assert!(advance(&mut bellows, false) > 0.0);
        }
        assert!(bellows.pressure > 0.99);

        bellows.travel = TRAVEL_AT_NOMINAL_FLOW;
        for _ in 0..550 {
            advance(&mut bellows, true);
        }
        assert!(bellows.dip <= 0.5 && bellows.sign < 0.0);
        for _ in 0..800 {
            advance(&mut bellows, false);
        }
        assert!(bellows.pressure < -0.99);
    }

    #[test]
    fn harmonium_reservoir_has_no_reversal() {
        let mut bellows = Bellows::new(8_000.0);
        for _ in 0..80_000 {
            assert!(bellows.tick(Build::Harmonium, 0.625, 1.0, true, 2.0) >= 0.0);
        }
    }
}
