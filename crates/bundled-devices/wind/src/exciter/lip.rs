//! Lip response and bell radiation. Only the pressure-dependent edge is
//! evaluated per control step. The rest is baked into the voice's plan.
use crate::{Controls, device::Wire::*};

pub fn threshold(p: &Controls) -> f32 {
    0.02 + 0.035 * p[Tension] + 0.022 * (1. - p[Lips])
}
pub fn edge(p: &Controls, pressure: f32) -> f32 {
    let strong = ((pressure - 0.60) / 0.40).clamp(0., 1.);
    0.64 * p[Brassiness] * strong * strong
}
pub fn colour(p: &Controls, pitch: f32, f: f32) -> f32 {
    let high = f / (f + 1800.);
    let bell = 2_f32.powf((p[Bell] - 0.5) * 1.5);
    let cutoff = 1150. * (pitch / 300.).powf(0.32) * bell;
    let dark = (1. + (f / cutoff).powi(2)).powf(-0.88);
    let bore = 1. + p[Profile] * (dark - 1.);
    let cup = 1. + (0.5 - p[Cup]) * 1.2 * f / (1200. + f);
    let lips = 2_f32.powf((p[Tension] - p[Lips] + p[Bell] - 0.5) * high);
    let opening = p[Opening];
    let peak = |center: f32, width: f32| 1. / (1. + ((f - center) / width).powi(2));
    let mute = match p[Mute] as u8 {
        1 => 0.45 + 0.7 * high + 0.38 * peak(1900., 520.),
        2 => 0.24 + 0.75 * peak(1050., 620.),
        3 => {
            let x = (f / 1000.).powi(4);
            (0.12 + 0.88 * x / (1. + x)) * (0.62 + 0.74 * peak(1350. + opening * 1450., 390.))
        }
        4 => opening + (1. - opening) * (0.12 + 0.86 * peak(480. + opening * 1100., 280.)),
        _ => 1.,
    };
    bore * cup * lips * mute / (1. + p[Stop] * (f / 1350.).powi(2))
}
pub fn release_ms(p: &Controls) -> f32 {
    let s = p[BrSize];
    if s < 29. {
        270. + 156. * ((s - 22.) / 7.).max(0.)
    } else if s < 34. {
        426. - 206. * (s - 29.) / 5.
    } else {
        let u = ((s - 34.) / 12.).min(1.);
        220. + u * (-60. + 190. * ((p[Profile] - 0.12) / 0.72).clamp(0., 1.))
    }
}
