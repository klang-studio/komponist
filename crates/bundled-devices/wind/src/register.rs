//! The lowest reachable resonance wins. Compute the playable range independently of preset names.
use crate::{Controls, device::Wire::*};

#[derive(Clone, Copy, Debug)]
pub struct Fingering {
    pub note: u8,
    pub register: u8,
    pub valves: u8,
    pub slide: f32,
}
#[derive(Clone, Copy)]
pub struct Range {
    pub low: u8,
    pub high: u8,
}
impl Range {
    pub fn from(p: &Controls) -> Self {
        if p[Model] > 0. {
            let pedal = p[BrSize];
            let lowest = match p[Valves] as u8 {
                1 => 0.,
                2 => -6.,
                _ => 6.,
            };
            let last = (8. + 4. * (1. - p[Profile]) + 4. * p[Cup]).round();
            return Self {
                low: (pedal + lowest).round() as u8,
                high: (pedal + 12. * last.log2()).round() as u8,
            };
        }
        let size = p[WwSize];
        let taper = p[WwTaper];
        let low = size.round() as u8;
        // Cylindrical reeds cover the twelfth plus the upper registers. Conical
        // single reeds narrow by a semitone around the alto bore.
        let span = if crate::exciter::jet::active(p) {
            36. + 4. * (0.5 - p[JetLength]) + 4. * (0.5 - p[Coverage])
        } else if p[WwExciter] > 0. {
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
    fn fold(self, key: u8) -> u8 {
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
        note
    }
    pub fn position(self, key: u8, p: &Controls) -> Fingering {
        if p[Model] == 0. {
            // Both ends are open even with a cylindrical flute bore.
            return self.finger(
                key,
                if crate::exciter::jet::active(p) {
                    1.
                } else {
                    p[WwTaper]
                },
            );
        }
        let note = self.fold(key);
        let interval = note as f32 - p[BrSize];
        // Pick the first reachable harmonic. Pedal gaps and the three
        // overrange semitones use the nearest stop plus lip correction.
        let slide = p[Valves] == 2.;
        let four = p[Valves] == 1.;
        let reach = if four { 11. } else { 6. };
        let mut best = f32::INFINITY;
        let mut out = Fingering {
            note,
            register: 1,
            valves: 0,
            slide: 0.,
        };
        for n in 1..=24 {
            let natural = 12. * (n as f32).log2();
            let delta = natural - interval;
            let travel = if slide {
                delta.clamp(0., reach)
            } else {
                delta.round().clamp(0., reach)
            };
            let error = (delta - travel).abs();
            if error < best {
                best = error;
                out.register = n;
                if slide {
                    out.slide = travel;
                } else {
                    // Valve 4 substitutes for 1+3. Compensating tubing
                    // keeps the added lengths in tune when 4 is down.
                    out.valves = if four && travel >= 5. {
                        8 | VALVES[travel as usize - 5]
                    } else {
                        VALVES[travel as usize]
                    };
                }
            }
            if error <= 0.5 {
                break;
            }
        }
        out
    }
    pub fn finger(self, key: u8, taper: f32) -> Fingering {
        let note = self.fold(key);
        let span = note as f32 - self.low as f32;
        let spacing = 2. - taper;
        let reach = 12. * (1. + spacing).log2();
        let mut register = 1;
        while register < 32
            && span - 12. * (1. + (register - 1) as f32 * spacing).log2() >= reach - 1e-5
        {
            register += 1;
        }
        Fingering {
            note,
            register,
            valves: 0,
            slide: 0.,
        }
    }
}

const VALVES: [u8; 7] = [0, 2, 1, 3, 6, 5, 7];
