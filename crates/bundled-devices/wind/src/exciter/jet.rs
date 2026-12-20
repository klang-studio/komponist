//! An open pipe. Jet travel shapes the attack and spectral tilt, never the oscillator pitch.
use crate::{Controls, device::Wire::*};

pub fn active(p: &Controls) -> bool {
    p[Model] == 0. && p[WwExciter] == 2.
}
pub fn threshold(p: &Controls) -> f32 {
    0.025 + 0.035 * p[JetLength] + 0.03 * (p[JetOffset] - 0.5).abs() + 0.025 * p[Coverage]
}
pub fn colour(p: &Controls, harmonic: usize, frequency: f32) -> f32 {
    let edge = frequency / (1400. + frequency);
    let tilt = (p[WwTaper] - 0.5) + 1.4 * (0.5 - p[JetLength]) + 0.9 * (0.5 - p[Coverage]);
    // An asymmetric jet excites more even partials.
    let even = if harmonic.is_multiple_of(2) {
        1.4 * (p[JetOffset] - 0.5)
    } else {
        0.
    };
    (tilt * edge + even).exp2()
}
