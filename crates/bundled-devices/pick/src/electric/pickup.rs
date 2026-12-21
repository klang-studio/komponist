//! Positions in mm from the bridge. Each humbucker coil reads a distinct
//! point on the travelling waves. The guitar's middle pickup is single.
use super::filter::{Biquad, Kind};
use crate::{
    device::{Params, Wire::*},
    string::StringVoice,
};

pub struct Pickup {
    positions: &'static [f32],
    gain: f32,
    horizontal: f32,
    coil: Biquad,
    aperture: Biquad,
    dc: Biquad,
}
impl Pickup {
    pub fn new(p: &Params, bass: bool) -> Self {
        let mut s = Self {
            positions: &[],
            gain: 0.,
            horizontal: if bass { 0.2 } else { 0.25 },
            coil: Biquad::default(),
            aperture: Biquad::default(),
            dc: Biquad::new(Kind::Hp, if bass { 25. } else { 30. }, 0.7),
        };
        s.configure(p, bass);
        s
    }
    pub fn configure(&mut self, p: &Params, bass: bool) {
        let tone = p[Tone];
        let hum = p[PickupType] > 0. && p[PickupSelect] != 2.;
        self.positions = if bass {
            match p[BassPickup] as usize {
                0 => &[155.],
                2 => &[64.],
                _ => &[64., 155.],
            }
        } else {
            match (p[PickupSelect] as usize, hum) {
                (0, false) => &[160.],
                (0, true) => &[150., 168.],
                (1, false) => &[160., 98.],
                (1, true) => &[150., 168., 98.],
                (2, _) => &[98.],
                (3, false) => &[98., 42.],
                (3, true) => &[98., 40., 58.],
                (_, false) => &[42.],
                (_, true) => &[40., 58.],
            }
        };
        self.gain = if bass { 5. } else { 6. } / (self.positions.len() as f32).sqrt();
        let (f, q) = if bass {
            (3000. * (0.4 + 0.6 * tone), 1.6 * (0.6 + 0.4 * tone))
        } else {
            let (freq, quality) = if hum { (3000., 1.8) } else { (4000., 1.3) };
            (freq * (0.35 + 0.65 * tone), quality * (0.55 + 0.45 * tone))
        };
        self.coil.set(Kind::Lp, f, q);
        // Model the wider effective sensing area of neck pickups as a gentle
        // upper shelf. Keep the 611h direct bridge and combined positions flat.
        let tilt = if !bass && p[PickupSelect] == 0. {
            -3.
        } else {
            0.
        };
        self.aperture.set(Kind::HighShelf(tilt), 1600., 0.7);
    }
    #[inline]
    pub fn read(&mut self, strings: &[StringVoice]) -> f32 {
        let mut x = 0.;
        for s in strings {
            if !s.sleeping() {
                for &mm in self.positions {
                    x += s.pickup(mm, self.horizontal);
                }
            }
        }
        self.dc
            .tick(self.aperture.tick(self.coil.tick(x * self.gain)))
    }
}
