//! The lowest reachable resonance wins. Compute the playable range independently of preset names.
use crate::{Controls, device::Wire::*};

#[derive(Clone, Copy, Debug)]
pub struct Fingering {
    pub note: u8,
    pub register: u8,
}
#[derive(Clone, Copy)]
pub struct Range {
    pub low: u8,
    pub high: u8,
}
impl Range {
    pub fn from(p: &Controls) -> Self {
        let size = p[WwSize];
        let taper = p[WwTaper];
        let low = size.round() as u8;
        // Cylindrical reeds cover the twelfth plus the upper registers. Conical
        // single reeds narrow by a semitone around the alto bore.
        let span = if p[WwExciter] > 0. {
            42. - 7. * ((size - 34.) / 24.).clamp(0., 1.) + 2. * (1. - taper)
        } else {
            44. - taper
                * (12. + (1. - (size - 49.).abs() / 5.).max(0.) + ((44. - size) / 7.).clamp(0., 1.))
        };
        Self {
            low,
            high: low + span.round() as u8,
        }
    }
    pub fn finger(self, key: u8, taper: f32) -> Fingering {
        let mut note = key;
        if key + 3 < self.low {
            while note < self.low {
                note += 12;
            }
        }
        if key > self.high + 3 {
            while note > self.high {
                note -= 12;
            }
        }
        let span = note as f32 - self.low as f32;
        let spacing = 2. - taper;
        let reach = 12. * (1. + spacing).log2();
        let mut register = 1;
        while register < 32
            && span - 12. * (1. + (register - 1) as f32 * spacing).log2() >= reach - 1e-5
        {
            register += 1;
        }
        Fingering { note, register }
    }
}
