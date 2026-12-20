use crate::{Controls, device::Wire::*};
pub fn threshold(p: &Controls) -> f32 {
    0.012 + 0.026 * p[WwReed] + 0.024 * p[WwLip] + 0.012 * (1. - p[WwOpening])
}
pub fn colour(p: &Controls, frequency: f32) -> f32 {
    let x = frequency / (frequency + 1800.);
    let tilt = 0.85 * (p[WwReed] - 0.5) + 0.6 * (p[WwOpening] - 0.5)
        - 0.55 * (p[WwLip] - 0.5)
        - 1.2 * (p[WwDamping] - 0.5);
    2_f32.powf(tilt * x)
}
