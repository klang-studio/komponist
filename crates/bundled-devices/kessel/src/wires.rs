//! Snare wires and ride rivets (concept §4.4): PhISEM after Cook (2002). Collisions happen with a
//! probability that follows the driving displacement above a threshold; each adds energy to a
//! fast-decaying sound level that scales noise into a few resonant band-passes.

use crate::filter::{Biquad, Rng, t60_coef};

/// The most band-passes of one rattle.
const MAX_BANDS: usize = 6;

/// The snare wires' bands: centre (Hz), Q, gain. Reference snares keep 22–39 % of their energy
/// above 2 kHz at 150 ms with a centroid near 1.5 kHz: a broad buzz from the bottom head up to
/// 9 kHz, weighted towards the low mids (spike round 3).
pub const SNARE_BANDS: [(f32, f32, f32); 6] = [
    (300.0, 0.8, 1.0),
    (800.0, 1.0, 1.0),
    (1600.0, 1.1, 0.7),
    (3000.0, 1.3, 0.4),
    (5500.0, 1.6, 0.2),
    (9000.0, 2.0, 0.08),
];

/// The rivets of a ride: a bright sizzle.
pub const RIVET_BANDS: [(f32, f32, f32); 3] =
    [(4200.0, 2.0, 0.6), (7000.0, 2.5, 1.0), (10500.0, 3.0, 0.6)];

/// RMS of uniform noise in −1 … 1 through a 0 dB-peak two-pole band-pass (ENBW π/2 · f/Q).
fn bp_noise_rms(f: f32, q: f32, fs: f32) -> f32 {
    (std::f32::consts::PI * f / (3.0 * q * fs)).sqrt()
}

pub struct Rattle {
    bp: [(Biquad, f32); MAX_BANDS],
    bands: usize,
    rng: Rng,
    /// The generator's state at construction: a reset restarts it there.
    rng_start: Rng,
    snd: f32,
    snd_dec: f32,
    thresh: f32,
    rate: f32,
    /// Output amount.
    pub amount: f32,
}

impl Rattle {
    pub fn new(seed: u32) -> Self {
        Rattle {
            bp: [(Biquad::default(), 0.0); MAX_BANDS],
            bands: 0,
            rng: Rng::new(seed),
            rng_start: Rng::new(seed),
            snd: 0.0,
            snd_dec: 0.0,
            thresh: 1.0,
            rate: 0.0,
            amount: 0.0,
        }
    }

    /// Bands, collision threshold, rate, the sound level's T60 (ms) at rate `fs`. Keeps the state.
    pub fn configure(
        &mut self,
        bands: &[(f32, f32, f32)],
        thresh: f32,
        rate: f32,
        snd_ms: f32,
        fs: f32,
    ) {
        self.bands = bands.len().min(MAX_BANDS);
        let norm = (self.bands as f32).sqrt();
        for (slot, &(f, q, g)) in self.bp.iter_mut().zip(bands) {
            slot.0.retune(Biquad::bandpass(f, q, fs));
            slot.1 = g / bp_noise_rms(f.min(0.45 * fs), q, fs) / norm;
        }
        self.thresh = thresh;
        self.rate = rate;
        self.snd_dec = t60_coef(snd_ms * 1e-3, fs);
    }

    /// One sample; `y` is the normalized displacement of the driving surface (about 1 after a
    /// full-force strike).
    #[inline]
    pub fn run(&mut self, y: f32) -> f32 {
        let a = y.abs();
        let p = ((a - self.thresh) * self.rate).clamp(0.0, 0.8);
        if p > 0.0 && self.rng.uni() < p {
            self.snd += a.min(1.5) * (0.4 + 0.6 * self.rng.uni()) * 0.12;
        }
        self.snd *= self.snd_dec;
        if self.snd < 1e-7 {
            self.snd = 0.0;
            return 0.0;
        }
        let x = self.rng.bi() * self.snd;
        let mut s = 0.0;
        for (b, g) in self.bp.iter_mut().take(self.bands) {
            s += b.run(x) * *g;
        }
        s * self.amount
    }

    pub fn busy(&self) -> bool {
        self.snd > 1e-7
    }

    /// Silences the rattle and its resonators (the generator runs on).
    pub fn clear(&mut self) {
        self.snd = 0.0;
        for (b, _) in &mut self.bp {
            b.reset();
        }
    }

    pub fn reset(&mut self) {
        self.rng = self.rng_start;
        self.snd = 0.0;
        for (b, _) in &mut self.bp {
            b.reset();
        }
    }
}
