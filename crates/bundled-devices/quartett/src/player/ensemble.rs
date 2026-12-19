//! Keep the solo lead unmodified and seat a second
//! complete instrument beside it. Both are built before the audio callback.
use super::{Art, Params};
use crate::{Instrument, Model as Kind, SAMPLE_RATE, StringType};

// A fixed causal offset within the spike's ±15 ms window. Delay the partner's
// whole output so even very short notes, pedals and bow changes stay in order.
const OFFSET: usize = SAMPLE_RATE as usize * 9 / 1000;
const MODE_RATIO: f32 = 1.015;
const BOW_RATIO: f32 = 0.975;
const PHASE: f32 = std::f32::consts::FRAC_PI_2;
const FADE_STEP: f32 = 1. / (SAMPLE_RATE as f32 * 0.005);

pub(crate) struct Desk {
    pub(crate) players: [Instrument; 2],
    duo: bool,
    mix: f32,
    pan: [f32; 2],
    target: [f32; 2],
    delay: Box<[[f32; 2]]>,
    cursor: usize,
    trim: f32,
}

impl Desk {
    pub(crate) fn new(model: Kind, art: Art) -> Self {
        let mut partner =
            Instrument::prepared(model, art, StringType::Synthetic, false, 117, MODE_RATIO);
        // Slightly less usable hair makes long strokes reverse independently.
        partner.player.m.hair_m *= BOW_RATIO;
        Self {
            players: [
                Instrument::new(model, art, StringType::Synthetic, false),
                partner,
            ],
            duo: false,
            mix: 0.,
            pan: [0.; 2],
            target: [0.; 2],
            delay: vec![[0.; 2]; OFFSET].into_boxed_slice(),
            cursor: 0,
            // Leave headroom for accents and adjacent strings. The low
            // instruments have substantially greater bridge impedance.
            trim: match model {
                Kind::Violin | Kind::Viola => 0.25,
                Kind::Cello => 0.0625,
                Kind::Bass => 0.03125,
            },
        }
    }

    pub(crate) fn reset(&mut self) {
        for voice in &mut self.players {
            voice.reset();
        }
        self.duo = false;
        self.mix = 0.;
        self.clear_delay();
    }

    fn clear_delay(&mut self) {
        self.cursor = 0;
        self.delay.fill([0.; 2]);
    }

    pub(crate) fn shape_partner(p: &mut Params) {
        p.tune_cents = 3.;
        p.vib_rate += 0.23;
        p.vibrato *= 0.92;
    }

    /// Returns true if the partner needs to pick up a sounding phrase.
    pub(crate) fn seat(&mut self, duo: bool, width: f32) -> bool {
        // Reversing a fade must not discard the partner or its buffered sound.
        let joining = duo && !self.duo && self.mix == 0.;
        if joining {
            self.players[1].reset();
            self.players[1].player.vib_ph = PHASE;
            self.clear_delay();
        }
        self.duo = duo;
        // Equal-power placement at ±half width, including 1/√2 per player.
        let spread = 0.25 * width.clamp(0., 1.);
        self.target = [(0.5 + spread).sqrt(), (0.5 - spread).sqrt()];
        if self.players[0].n == 0 {
            self.mix = if duo { 1. } else { 0. };
            self.pan = self.target;
        }
        joining
    }

    pub(crate) fn active_players(&mut self) -> &mut [Instrument] {
        let count = if self.duo || self.mix > 0. { 2 } else { 1 };
        &mut self.players[..count]
    }

    pub(crate) fn join_held_notes(&mut self) {
        let [lead, partner] = &mut self.players;
        let lead = &lead.player;
        if lead.nheld == 0 {
            return;
        }
        let notes = lead.held.map(|(key, _)| (key, lead.last_velocity));
        partner.player.chord(0., &notes[..lead.nheld]);
        for &(key, _) in &notes[..lead.nheld] {
            if lead.released[key as usize] {
                partner.player.release(0., key);
            }
        }
    }

    pub(crate) fn tick(&mut self) -> [f32; 2] {
        let lead = self.players[0].tick().map(|x| x * self.trim);
        if !self.duo && self.mix == 0. {
            return lead;
        }
        self.mix = if self.duo {
            (self.mix + FADE_STEP).min(1.)
        } else {
            (self.mix - FADE_STEP).max(0.)
        };
        let next = self.players[1].tick().map(|x| x * self.trim);
        let partner = std::mem::replace(&mut self.delay[self.cursor], next);
        self.cursor = (self.cursor + 1) % OFFSET;
        for (gain, target) in self.pan.iter_mut().zip(self.target) {
            *gain += (target - *gain) * 0.004;
        }
        let [l, r] = self.pan;
        let narrow = |[x, y]: [f32; 2]| [0.75 * x + 0.25 * y, 0.25 * x + 0.75 * y];
        let a = narrow(lead);
        let b = narrow(partner);
        let pair = [l * a[0] + r * b[0], r * a[1] + l * b[1]];
        std::array::from_fn(|i| lead[i] + self.mix * (pair[i] - lead[i]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use assert_no_alloc::assert_no_alloc;

    #[test]
    fn the_partner_has_bounded_spread_and_an_independent_bow() {
        let mut desk = Desk::new(Kind::Violin, Art::Arco);
        assert!(desk.seat(true, 1.));
        let [a, b] = &mut desk.players;
        Desk::shape_partner(&mut b.player.p);
        assert_ne!(a.player.p.seed, b.player.p.seed);
        assert_ne!(a.player.vib_ph, b.player.vib_ph);
        assert!((b.player.p.vib_rate - a.player.p.vib_rate).abs() <= 0.35);
        assert!((0. ..=6.).contains(&b.player.p.tune_cents.abs()));
        assert!((0.97..=1.03).contains(&MODE_RATIO));
        assert!((1..=SAMPLE_RATE as usize * 15 / 1000).contains(&OFFSET));
        a.player.chord(0., &[(71, 100)]);
        b.player.chord(0., &[(71, 100)]);
        let mut opposite = false;
        let mut energy = [0.; 2];
        let mut difference = 0.;
        assert_no_alloc(|| {
            for _ in 0..SAMPLE_RATE * 4 {
                let x = a.tick()[0];
                let y = b.tick()[0];
                energy[0] += x * x;
                energy[1] += y * y;
                difference += (x - y).powi(2);
                opposite |= a.player.dir != b.player.dir;
            }
        });
        assert!(energy.into_iter().all(|e| e > 0.));
        assert!(difference > 0.1 * (energy[0] + energy[1]));
        assert!(opposite);
    }

    #[test]
    fn reversing_a_fade_keeps_the_partner_in_time() {
        let mut desk = Desk::new(Kind::Cello, Art::Pizz);
        desk.seat(true, 1.);
        desk.players[1].player.chord(0., &[(55, 96)]);
        for _ in 0..1024 {
            desk.tick();
        }
        desk.seat(false, 1.);
        for _ in 0..64 {
            desk.tick();
        }
        assert_eq!(desk.active_players().len(), 2);
        assert!(!desk.seat(true, 1.));
        assert_eq!(desk.players[1].n, 1088);
        assert_eq!(desk.cursor, 1088 % OFFSET);
    }

    #[test]
    fn stereo_placement_preserves_power_and_reset_clears_delayed_audio() {
        let mut desk = Desk::new(Kind::Cello, Art::Pizz);
        for w in [0., 0.5, 1.] {
            desk.seat(true, w);
            let [l, r] = desk.pan;
            assert!((l * l + r * r - 1.).abs() < 1e-6);
            assert!((l * l - r * r - 0.5 * w).abs() < 1e-6);
        }
        desk.players[1].player.chord(0., &[(55, 100)]);
        assert_no_alloc(|| {
            for _ in 0..OFFSET {
                assert_eq!(desk.tick(), [0.; 2]);
            }
            assert!((0..2048).any(|_| desk.tick() != [0.; 2]));
            desk.reset();
            desk.seat(true, 1.);
            for _ in 0..OFFSET * 2 {
                assert_eq!(desk.tick(), [0.; 2]);
            }
        });
    }
}
