//! Contact force and position, in travelling-wave samples from the bridge.
use crate::{
    device::{Params, Wire::*},
    fretboard::{Articulation, Attack},
};
pub struct Strike {
    pub key: u8,
    pub fret: u8,
    pub velocity: u8,
    pub offset: f32,
    pub attack: Attack,
    pub second: bool,
}
impl Strike {
    pub fn pulse(&self, p: &Params, half: f32) -> (f32, f32, f32, f32) {
        let v = self.velocity as f32 / 127.;
        let amp = if self.second { 0.85 * v } else { v };
        let tip = (half - 3.).max(1.);
        match self.attack {
            Attack::Hammer => (tip, 0.28 * amp, 400., 2500.),
            Attack::PullOff => (tip, 0.32 * amp, 300., 1800.),
            Attack::Slide { .. } => (tip, 0., 0., 0.),
            Attack::Pluck(_) => {
                // The profile belongs to the pick, independently of pickup or amp.
                let t = ((f32::from(self.key) - f32::from(self.fret) - 40.) / 24.).clamp(0., 1.);
                let (lo, hi) = match (p[Pluck] as usize, p[Profile] as usize) {
                    (0, _) => (260., 1600.),
                    (1, _) => (420., 3400.),
                    (_, 1) => (210. + 230. * t, 1450. + 2950. * t),
                    (_, 2) => (105. + 180. * t, 720. + 2280. * t),
                    _ => (650., 6000.),
                };
                let brightness = (0.55 + 0.9 * v) * (0.5 + p[Hardness]);
                let mm = (p[Point] + self.offset).clamp(10., 220.);
                (
                    half * (self.fret as f32 / 12.).exp2() * mm / p.scale(),
                    amp,
                    lo * brightness,
                    hi * brightness,
                )
            }
        }
    }
    pub fn partial(&self) -> Option<f32> {
        (self.attack == Attack::Pluck(Articulation::Harmonic)).then_some(match self.velocity {
            0..=84 => 2.,
            85..=110 => 3.,
            _ => 4.,
        })
    }
}
