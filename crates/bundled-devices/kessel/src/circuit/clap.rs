//! The analog clap.

use crate::filter::{Biquad, Rng, semis, t60_coef};
use crate::grid::Span;

/// The classic clap circuit: band-passed noise with a sawtooth envelope retriggered several
/// times, then a longer noise tail (concept §4.11).
pub struct AnalogClap {
    fs: f32,
    /// Retrigger spacing (s).
    pub spread: f32,
    /// Band-pass centre (Hz).
    pub bright: f32,
    /// Tail decay (s).
    pub decay: f32,
    pub bursts: usize,
    bp: Biquad,
    tail_bp: Biquad,
    t: usize,
    sp: usize,
    vel: f32,
    active: bool,
    rng: Rng,
    /// The generator's state at construction: a reset restarts it there.
    rng_start: Rng,
    tail: f32,
    tail_c: f32,
    /// Sounding since its last strike; it falls asleep only at a cell's end ([`crate::grid`]).
    awake: bool,
}

impl AnalogClap {
    pub fn new(fs: f32, seed: u32) -> Self {
        AnalogClap {
            fs,
            spread: 0.010,
            bright: 1150.0,
            decay: 0.18,
            bursts: 4,
            bp: Biquad::default(),
            tail_bp: Biquad::default(),
            t: 0,
            sp: 1,
            vel: 0.0,
            active: false,
            rng: Rng::new(seed),
            rng_start: Rng::new(seed),
            tail: 0.0,
            tail_c: 0.0,
            awake: false,
        }
    }

    pub fn strike(&mut self, vel: f32, tune: f32) {
        let fs = self.fs;
        self.vel = vel.clamp(0.01, 1.0);
        self.t = 0;
        self.sp = ((self.spread * fs) as usize).max(1);
        let f = (self.bright * semis(tune)).min(0.45 * fs);
        self.bp.retune(Biquad::bandpass(f, 1.8, fs));
        self.tail_bp.retune(Biquad::bandpass(f * 0.9, 1.2, fs));
        self.tail_c = t60_coef(self.decay, fs);
        self.active = true;
        self.awake = true;
    }

    fn burst_env(&self, t: usize) -> f32 {
        let k = t / self.sp;
        if k < self.bursts - 1 {
            let ph = (t % self.sp) as f32 / self.sp as f32;
            (1.0 - ph).powi(3)
        } else {
            0.0
        }
    }

    /// Adds the frames of `span`.
    pub fn render(&mut self, out: &mut [f32], span: Span) {
        if !self.awake {
            return;
        }
        for o in out.iter_mut() {
            let mut e = 0.0;
            if self.active {
                e = self.burst_env(self.t);
                if self.t >= self.sp * (self.bursts - 1) {
                    self.tail = self.vel;
                    self.active = false;
                }
                self.t += 1;
            }
            let n = self.rng.bi();
            let y = self.bp.run(n) * e * self.vel * 1.4 + self.tail_bp.run(n) * self.tail * 0.9;
            self.tail *= self.tail_c;
            *o += y * 3.0;
        }
        if span.last && !self.active && self.tail < 1e-6 {
            self.tail = 0.0;
            self.bp.reset();
            self.tail_bp.reset();
            self.awake = false;
        }
    }

    pub fn idle(&self) -> bool {
        !self.awake
    }

    pub fn reset(&mut self) {
        self.rng = self.rng_start;
        self.active = false;
        self.awake = false;
        self.tail = 0.0;
        self.bp.reset();
        self.tail_bp.reset();
    }
}
