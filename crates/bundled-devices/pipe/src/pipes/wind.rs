//! Shared wind reservoir for the speaking pipes.

use core::f32::consts::TAU;

pub(super) const CONTROL_FRAMES: usize = 16;

#[derive(Clone, Copy)]
pub(super) struct WindSettings {
    pub(super) pressure: f32,
    pub(super) stability: f32,
    pub(super) tremulant_depth: f32,
    pub(super) tremulant_rate: f32,
}

/// A weighted bellows plate on a spring of air. The reservoir advances at
/// control rate. Each frame shares the interpolated pressure across its pipes.
pub(super) struct Wind {
    block_seconds: f32,
    pressure: f32,
    velocity: f32,
    phase: f32,
    previous: f32,
    current: f32,
}

impl Wind {
    pub(super) fn motion(&self) -> [f32; 2] {
        [self.pressure, 360.0 * self.phase]
    }

    pub(super) fn new(rate: f32, pressure: f32) -> Self {
        Self {
            block_seconds: CONTROL_FRAMES as f32 / rate,
            pressure,
            velocity: 0.0,
            phase: 0.0,
            previous: pressure,
            current: pressure,
        }
    }

    /// The load is the sum of the relative flow of the speaking pipes.
    pub(super) fn advance(&mut self, load: f32, settings: WindSettings) {
        let flex = 1.0 - settings.stability;
        let omega = TAU * (2.5 + 10.0 * settings.stability);
        let damping = 2.0 * (0.22 + 0.9 * settings.stability) * omega;
        // A plenum chord drawing 40–60 units drops a flexible reservoir by
        // approximately 6%. Keep the target physical under heavy polyphony.
        let target = settings.pressure * (1.0 - flex * 0.0012 * load).max(0.0);
        let step = self.block_seconds * 0.25;
        for _ in 0..4 {
            let acceleration = omega * omega * (target - self.pressure) - damping * self.velocity;
            self.velocity += acceleration * step;
            self.pressure += self.velocity * step;
        }

        self.phase = (self.phase + settings.tremulant_rate * self.block_seconds).fract();
        let tremulant = 1.0 + 0.1 * settings.tremulant_depth * (TAU * self.phase).sin();
        self.previous = self.current;
        self.current = (self.pressure * tremulant).max(0.0);
    }

    pub(super) fn at(&self, frame: usize) -> f32 {
        self.previous + (self.current - self.previous) * (frame + 1) as f32 / CONTROL_FRAMES as f32
    }
}

#[cfg(test)]
mod tests {
    use super::{CONTROL_FRAMES, Wind, WindSettings};

    const RATE: f32 = 48_000.0;
    const BASE: WindSettings = WindSettings {
        pressure: 1.0,
        stability: 0.0,
        tremulant_depth: 0.0,
        tremulant_rate: 5.5,
    };

    #[test]
    fn only_flexible_wind_sags_under_a_plenum_chord() {
        let mut flexible = Wind::new(RATE, BASE.pressure);
        let mut regulated = Wind::new(RATE, BASE.pressure);
        let modern = WindSettings {
            stability: 1.0,
            ..BASE
        };
        for _ in 0..(2 * RATE as usize / CONTROL_FRAMES) {
            flexible.advance(50.0, BASE);
            regulated.advance(50.0, modern);
        }
        let last = CONTROL_FRAMES - 1;
        assert!((flexible.at(last) - 0.94).abs() < 0.001);
        assert_eq!(regulated.at(last), 1.0);
    }

    #[test]
    fn tremulant_is_smoothed_and_keeps_its_depth_across_sample_rates() {
        let settings = WindSettings {
            tremulant_depth: 0.5,
            tremulant_rate: 5.0,
            ..BASE
        };
        for rate in [8_000.0, RATE, 192_000.0] {
            let mut wind = Wind::new(rate, settings.pressure);
            let mut peak = 0.0_f32;
            for _ in 0..rate as usize / CONTROL_FRAMES {
                wind.advance(0.0, settings);
                let first = wind.at(0);
                let last = wind.at(CONTROL_FRAMES - 1);
                assert!((first - last).abs() < 0.004);
                peak = peak.max(last);
            }
            assert!((peak - 1.05).abs() < 0.0001);
        }
    }
}
