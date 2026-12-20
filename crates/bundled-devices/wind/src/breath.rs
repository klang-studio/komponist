use crate::{Controls, device::Wire::*};

pub struct Input {
    pub cc: [f32; 3],
    pub pressure: f32,
    pub coarse: [u8; 2],
    pub keys: [Option<f32>; 128],
    pub timeout: usize,
    pub bend: f32,
}
impl Default for Input {
    fn default() -> Self {
        Self {
            cc: [0.; 3],
            pressure: 0.,
            coarse: [0; 2],
            keys: [None; 128],
            timeout: 0,
            bend: 0.,
        }
    }
}
impl Input {
    pub fn read(&self, p: &Controls, key: u8, auto: impl FnOnce() -> f32) -> f32 {
        let air = match p[Source] as usize {
            0 if p[Controller] == 4. => self.keys[key as usize].unwrap_or_else(auto),
            0 if self.timeout == 0 => auto(),
            0 | 1 => match p[Controller] as usize {
                3 => self.pressure,
                4 => self.keys[key as usize].unwrap_or(0.),
                i => self.cc[i],
            },
            _ => p[Breath],
        };
        let air = air.clamp(0., 1.);
        if p[Curve] == 0.5 {
            air
        } else {
            air.powf(2_f32.powf(2. * p[Curve] - 1.))
        }
    }
}
pub fn automatic(p: &Controls, v: f32, t: f32, phase: f32) -> f32 {
    let base = 0.58 + p[Dynamics] * (v - 0.55) * 0.88;
    let accent = (v - 0.6).max(0.) * 0.3 * (-t / 0.09).exp();
    let drift = p[Breathing] * (0.045 * (7. * t + phase).sin() + 0.03 * (3.1 * t).sin());
    let u = ((t - 0.6) / 1.8).clamp(0., 1.);
    base * (1. + accent + drift - 0.15 * (t / 2.).min(1.) + 0.48 * p[Swell] * u * u * (3. - 2. * u))
}
