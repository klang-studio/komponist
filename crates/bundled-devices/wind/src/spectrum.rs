//! Q2.14 harmonic magnitudes. Decode once, before the audio thread starts.
use crate::{Controls, bore, device::Wire::*, tuning::hz};
pub const H: usize = 80;
fn unit(x: f32) -> f32 {
    x.clamp(0., 1.)
}
pub type Spectrum = [f32; H];
struct Entry {
    note: f32,
    index: usize,
}
pub struct Bank(Vec<Vec<Entry>>, Vec<Spectrum>);
impl Bank {
    pub fn load() -> Self {
        let mut bank = Self(Vec::new(), Vec::new());
        for (bytes, layers) in [
            (include_bytes!("../profiles/reeds.bin").as_slice(), 8),
            (include_bytes!("../profiles/brass.bin").as_slice(), 8),
            (include_bytes!("../profiles/flute.bin").as_slice(), 2),
        ] {
            let mut pos = 0;
            for _ in 0..layers {
                let count = bytes[pos];
                pos += 1;
                let mut layer = Vec::new();
                for _ in 0..count {
                    let note = bytes[pos] as f32;
                    pos += 1;
                    layer.push(Entry {
                        note,
                        index: bank.1.len(),
                    });
                    for _ in 0..41 {
                        let mut row = [0.; H];
                        for v in &mut row {
                            *v = u16::from_le_bytes([bytes[pos], bytes[pos + 1]]) as f32 / 16384.;
                            pos += 2
                        }
                        bank.1.push(row);
                    }
                }
                assert!(layer.len() >= 2 && layer.windows(2).all(|p| p[0].note < p[1].note));
                bank.0.push(layer);
            }
            assert_eq!(pos, bytes.len());
        }
        bank
    }
}
#[derive(Clone, Copy)]
pub struct Plan {
    points: [[(usize, f32); 4]; 2],
    count: [usize; 2],
    filter: Spectrum,
}
impl Default for Plan {
    fn default() -> Self {
        Self {
            points: [[(0, 0.); 4]; 2],
            count: [0; 2],
            filter: [0.; H],
        }
    }
}
impl Plan {
    pub fn get(&self, bank: &Bank, age: f32, air: f32) -> Spectrum {
        let time = if age <= 1.6 {
            age
        } else {
            1.2 + 0.4 * ((age - 1.6) * 3.).cos()
        };
        let pos = if time < 0.1 {
            time * 100.
        } else {
            10. + (time - 0.1) * 20.
        };
        let frame = (pos as usize).min(39);
        let frac = pos - frame as f32;
        let mut out = [0.; H];
        for v in 0..2 {
            let pressure = if v == 0 { 1. - air } else { air };
            for &(idx, w) in &self.points[v][..self.count[v]] {
                let a = &bank.1[idx + frame];
                let b = &bank.1[idx + frame + 1];
                let k = w * pressure;
                for h in 0..H {
                    out[h] += k * (a[h] + frac * (b[h] - a[h]))
                }
            }
        }
        for (a, b) in out.iter_mut().zip(self.filter) {
            *a *= b
        }
        out
    }
}

pub fn plan(preset: &Controls, bank: &Bank, n: f32) -> Plan {
    let mut p = Plan::default();
    let (a, b, u) = bore::sources(preset);
    for (src, w) in [(a, 1. - u), (b, u)] {
        if w == 0. {
            continue;
        }
        let nominal = [50., 44., 34., 58., 46., 34., 29., 22., 60.][src];
        let key = n + nominal
            - if preset[Model] > 0. {
                preset[BrSize]
            } else {
                preset[WwSize]
            };
        for v in 0..2 {
            let layer = &bank.0[2 * src + v];
            let j = layer.partition_point(|x| x.note < key);
            let low = &layer[j.saturating_sub(1)];
            let high = &layer[j.min(layer.len() - 1)];
            let f = unit((key - low.note) / (high.note - low.note).max(1.));
            for (record, m) in [(low, 1. - f), (high, f)] {
                if m > 0. {
                    p.points[v][p.count[v]] = (record.index, w * m);
                    p.count[v] += 1;
                }
            }
        }
    }

    let pitch = hz(n);
    for (j, val) in p.filter.iter_mut().enumerate() {
        *val = bore::colour(preset, n, j + 1, pitch * (j + 1) as f32);
    }
    p
}
