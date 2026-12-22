//! Morph between measured spectra. Geometry moves the anchor pitch before interpolation.
use crate::{
    Controls,
    device::Wire::*,
    exciter::{jet, reed},
};
pub fn sources(p: &Controls) -> (usize, usize, f32) {
    if p[Model] > 0. {
        let s = p[BrSize];
        return if s < 29. {
            (7, 6, ((s - 22.) / 7.).max(0.))
        } else if s < 34. {
            (6, 5, (s - 29.) / 5.)
        } else {
            (5, 4, ((s - 34.) / 12.).min(1.))
        };
    }
    if jet::active(p) {
        // A covered, cylindrical bore approaches the clarinet colour.
        (8, 0, (1. - p[WwTaper]) * (p[Coverage] - 0.5).max(0.))
    } else if p[WwExciter] > 0. {
        (2, 3, ((p[WwSize] - 34.) / 24.).clamp(0., 1.))
    } else {
        (0, 1, p[WwTaper])
    }
}
pub fn colour(p: &Controls, n: f32, h: usize, f: f32) -> f32 {
    if p[Model] > 0. {
        return crate::exciter::lip::colour(p, crate::tuning::hz(n), f);
    }
    let size = p[WwSize];
    let taper = p[WwTaper];
    let bore =
        2_f32.powf((size - 48.) / 36. + (0.5 - p[WwWidth]) * 1.6 + (p[WwColour] - 0.5) * 1.5);
    let tilt = (1. + (f / 4300.).powi(2)) / (1. + (f / (4300. * bore)).powi(2));
    if jet::active(p) {
        return tilt.sqrt() * jet::colour(p, h, f);
    }
    // The single reed blends the measured clarinet spectra with the weight
    // (1 − taper), and those already carry the cylinder's weak even partials.
    // Only the double reed, measured on conical bores, needs them added.
    let parity = if p[WwExciter] > 0. && h.is_multiple_of(2) {
        let span = 1. + 3. * (1. - taper);
        let edge = 12. * (3. - taper).log2();
        let low = (0.5 + (edge - (n - size)) / span).clamp(0., 1.);
        1. - (0.12 + 0.73 * low) * (1. - taper)
    } else {
        1.
    };
    tilt.sqrt() * parity * reed::colour(p, f)
}
