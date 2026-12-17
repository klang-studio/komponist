//! The hand clap (concept §4.11): its own object behind the snare's fourth articulation; it never
//! excites the snare head or its wires.
//!
//! **Acoustic:** an ensemble of up to eight clappers after the structure of Peltola et al.
//! (2007): per clapper a noise burst (0.3 ms attack, T60 4 ms) through the resonance of the
//! cavity between the palms (a narrow and a broad band-pass) plus the low thud of the palms;
//! onsets spread over the ensemble window; a short room (four early reflections and a diffuse
//! tail that follows the dry energy). The values are the spike's round-5 fit to the VCSL solo and
//! group claps (CC0): one clapper matches the solo recordings (centroid 1.7–2.5 kHz, −40 dB after
//! 50–100 ms), eight clappers over 65 ms the group recordings (6–9 bursts within 50–80 ms, −40 dB
//! after about 0.2 s).
//!
//! **Analog:** the classic circuit ([`AnalogClap`]).

use crate::circuit::AnalogClap;
use crate::filter::{Biquad, Rng, semis, t60_coef};

/// The most clappers.
pub const MAX_HANDS: usize = 8;

#[derive(Clone, Copy, Default)]
struct Hand {
    /// Habitual cavity of this clapper as a factor on the ensemble's centre.
    base: f32,
    q: f32,
    delay: i64,
    env: f32,
    rise: f32,
    gain: f32,
    bp: Biquad,
    bp2: Biquad,
    lo: Biquad,
}

/// Early reflections and a stochastic diffuse tail.
struct ClapRoom {
    buf: Vec<f32>,
    pos: usize,
    taps: [(usize, f32); 4],
    e: f32,
    a: f32,
    gain: f32,
    tone: Biquad,
    tone2: Biquad,
}

impl ClapRoom {
    fn new(fs: f32) -> Self {
        let k = fs / 48_000.0;
        let taps = [(197, 0.10), (350, 0.08), (571, 0.06), (830, 0.045)]
            .map(|(d, g)| (((d as f32) * k) as usize, g));
        ClapRoom {
            buf: vec![0.0; (900.0 * k) as usize + 2],
            pos: 0,
            taps,
            e: 0.0,
            a: 0.0,
            gain: 0.0,
            tone: Biquad::bandpass(1500.0, 0.5, fs),
            tone2: Biquad::lowpass(3500.0, 0.7, fs),
        }
    }

    fn set(&mut self, t60: f32, gain: f32, fs: f32) {
        self.a = t60_coef(t60, fs).powi(2);
        self.gain = gain;
    }

    #[inline]
    fn run(&mut self, x: f32, rng: &mut Rng) -> f32 {
        let n = self.buf.len();
        self.buf[self.pos] = x;
        let mut y = 0.0;
        for &(d, g) in &self.taps {
            y += self.buf[(self.pos + n - d) % n] * g;
        }
        self.pos = (self.pos + 1) % n;
        self.e = self.e * self.a + x * x * (1.0 - self.a);
        if self.e < 1e-14 {
            self.e = 0.0;
            return y;
        }
        y + self.tone2.run(self.tone.run(rng.bi())) * (self.e * self.gain).sqrt()
    }

    fn reset(&mut self) {
        self.buf.fill(0.0);
        self.e = 0.0;
        self.tone.reset();
        self.tone2.reset();
    }
}

/// The acoustic clap ensemble.
pub struct ClapEnsemble {
    fs: f32,
    /// Clappers, 1 … 8.
    pub hands: usize,
    /// Onset window (s).
    pub spread: f32,
    /// Cavity 0 … 1, darker to brighter.
    pub cavity: f32,
    active: usize,
    hs: [Hand; MAX_HANDS],
    rng: Rng,
    room: ClapRoom,
    att: f32,
    dec: f32,
    low: f32,
    air: f32,
    quiet: usize,
    /// Onset of every clapper of the last strike (s), for the tests.
    pub onsets: [f32; MAX_HANDS],
}

impl ClapEnsemble {
    pub fn new(fs: f32, seed: u32) -> Self {
        let mut rng = Rng::new(seed);
        let mut hs = [Hand::default(); MAX_HANDS];
        for (k, h) in hs.iter_mut().enumerate() {
            // The first clapper is the solo one; the others spread ±0.3 octave around the
            // ensemble's centre.
            h.base = if k == 0 {
                1.0
            } else {
                2f32.powf(0.3 * rng.bi())
            };
            h.q = if k == 0 { 10.0 } else { 6.0 + 6.0 * rng.uni() };
            h.delay = -1;
            h.lo = Biquad::lowpass(900.0, 0.7, fs);
        }
        ClapEnsemble {
            fs,
            hands: 8,
            spread: 0.065,
            cavity: 0.5,
            active: 0,
            hs,
            rng,
            room: ClapRoom::new(fs),
            att: 1.0 - (-1.0 / (0.0003 * fs)).exp(),
            dec: t60_coef(0.004, fs),
            low: 2.0,
            air: 0.25,
            quiet: 0,
            onsets: [0.0; MAX_HANDS],
        }
    }

    /// A clap at velocity `v`, the cavity shifted by `tune` semitones.
    pub fn strike(&mut self, v: f32, tune: f32) {
        let v = v.clamp(0.01, 1.0);
        let fs = self.fs;
        let n = self.hands.clamp(1, MAX_HANDS);
        self.active = n;
        // A solo clapper's palm resonance sits at 2.05 kHz, a group's centroid 0.5–1 kHz higher.
        let group = (n - 1) as f32 / (MAX_HANDS - 1) as f32;
        let centre = (2050.0 + 550.0 * group) * 2f32.powf((self.cavity - 0.5) * 1.6) * semis(tune);
        self.low = 0.9 + 1.1 * group;
        self.air = 0.25 * group;
        self.room.set(0.2 + 0.12 * group, 1.6 + 2.4 * group, fs);
        for i in 0..n {
            let r1 = self.rng.uni();
            let r2 = self.rng.gauss();
            let r3 = self.rng.uni();
            let h = &mut self.hs[i];
            // Each clap varies its cavity a little (±4 %); a harder clap closes the cavity
            // faster and sounds a little brighter.
            let f =
                (centre * h.base * (1.0 + 0.04 * r2) * (0.92 + 0.16 * v)).clamp(400.0, 0.45 * fs);
            h.bp.retune(Biquad::bandpass(f, h.q, fs));
            h.bp2.retune(Biquad::bandpass(f, h.q * 0.5, fs));
            let onset = if i == 0 { 0.0 } else { self.spread * r1 };
            self.onsets[i] = onset;
            h.delay = (onset * fs) as i64;
            h.env = 0.0;
            h.rise = 0.0;
            h.gain = v * (0.55 + 0.45 * r3) / (n as f32).sqrt();
        }
        self.quiet = 0;
    }

    pub fn render(&mut self, out: &mut [f32]) {
        if self.idle() {
            return;
        }
        let mut loud = false;
        for o in out.iter_mut() {
            let mut s = 0.0;
            for h in self.hs.iter_mut().take(self.active) {
                if h.delay > 0 {
                    h.delay -= 1;
                    continue;
                }
                if h.delay == 0 {
                    h.delay = -1;
                    h.rise = 1.0;
                }
                h.env += (h.rise - h.env) * self.att;
                h.rise *= self.dec;
                if h.env < 1e-7 && h.rise < 1e-7 {
                    h.env = 0.0;
                    h.rise = 0.0;
                    continue;
                }
                let n = self.rng.bi() * h.env * h.gain;
                s += h.bp.run(n) * 7.0 + h.bp2.run(n) + h.lo.run(n) * self.low + n * self.air;
            }
            let y = s + self.room.run(s, &mut self.rng);
            loud |= y.abs() > 1e-6;
            *o += y;
        }
        self.quiet = if loud { 0 } else { self.quiet + out.len() };
        if self.idle() {
            self.active = 0;
            self.room.reset();
            for h in &mut self.hs {
                h.bp.reset();
                h.bp2.reset();
                h.lo.reset();
            }
        }
    }

    pub fn idle(&self) -> bool {
        self.active == 0
            || (self
                .hs
                .iter()
                .take(self.active)
                .all(|h| h.delay < 0 && h.env < 1e-7 && h.rise < 1e-7)
                && (self.room.e < 1e-12 || self.quiet as f32 > 0.1 * self.fs))
    }

    pub fn reset(&mut self) {
        self.active = 0;
        self.room.reset();
        for h in &mut self.hs {
            h.delay = -1;
            h.env = 0.0;
            h.rise = 0.0;
            h.bp.reset();
            h.bp2.reset();
            h.lo.reset();
        }
    }
}

/// The clap object: both models.
pub struct Clap {
    pub acoustic: ClapEnsemble,
    pub analog: AnalogClap,
}

impl Clap {
    pub fn new(fs: f32) -> Self {
        Clap {
            acoustic: ClapEnsemble::new(fs, 577),
            analog: AnalogClap::new(fs, 71),
        }
    }
}
