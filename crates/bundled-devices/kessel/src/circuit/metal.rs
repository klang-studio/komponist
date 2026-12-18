//! The metallic cluster of the analog cymbals, with its band-limited square tables.

use std::sync::OnceLock;

use super::Hit;
use crate::filter::{Biquad, Rng, semis, t60_coef};
use crate::grid::Span;

/// The six oscillator frequencies of the classic cymbal and hi-hat circuit (Hz).
pub const CLUSTER: [f32; 6] = [205.3, 304.4, 369.6, 522.7, 540.0, 800.0];

const TABLE_LEN: usize = 8192;
/// Tables for 1 … `MAX_HARMONIC` (odd) harmonics.
const MAX_HARMONIC: usize = 255;

/// Square tables: entry `i` holds the odd harmonics `1 ..= 2 i + 1`, one cycle plus a guard.
fn square_tables() -> &'static [Vec<f32>] {
    static TABLES: OnceLock<Vec<Vec<f32>>> = OnceLock::new();
    TABLES.get_or_init(|| {
        let mut out: Vec<Vec<f32>> = Vec::with_capacity(MAX_HARMONIC / 2 + 1);
        let mut acc = vec![0.0f64; TABLE_LEN + 1];
        let mut h = 1;
        while h <= MAX_HARMONIC {
            let a = 4.0 / (std::f64::consts::PI * h as f64);
            for (i, v) in acc.iter_mut().enumerate() {
                *v +=
                    a * (2.0 * std::f64::consts::PI * h as f64 * i as f64 / TABLE_LEN as f64).sin();
            }
            out.push(acc.iter().map(|&v| v as f32).collect());
            h += 2;
        }
        out
    })
}

/// Builds the square tables (non-RT, once per process).
fn prepare() {
    let _ = square_tables();
}

/// The table index for a square at `f` Hz and rate `fs`: every harmonic below
/// min(19.5 kHz, 0.45 fs).
fn table_for(f: f32, fs: f32) -> usize {
    let top = (19_500.0f32).min(0.45 * fs);
    let h = (top / f.max(1.0)).floor().max(1.0) as usize;
    let h = if h.is_multiple_of(2) { h - 1 } else { h };
    (h.min(MAX_HARMONIC) - 1) / 2
}

/// Which cymbal the cluster plays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MetalKind {
    Hats,
    Ride,
    Crash,
}

/// The six oscillators' phases at construction and after a reset (spread, so that they do not
/// start in step).
const PHASES: [f32; 6] = [0.0, 0.17, 0.41, 0.63, 0.29, 0.83];

/// The metallic cluster with its filters and envelopes.
pub struct Metal {
    fs: f32,
    kind: MetalKind,
    /// Spread exponent (1 = the circuit's ratios).
    pub spread: f32,
    /// Tuning in semitones.
    pub tune: f32,
    /// Brightness in octaves (shifts the band-pass and high-pass).
    pub bright: f32,
    /// Band-pass resonance 0 … 1 (hats).
    pub reso: f32,
    /// Decay of the closed envelope (s): hats closed, crash body.
    pub closed: f32,
    /// Decay of the open envelope (s).
    pub open: f32,
    /// Bell level 0 … 1 (ride).
    pub bell: f32,
    /// Noise level 0 … 1 (crash).
    pub noise: f32,
    freqs: [f32; 6],
    table: [usize; 6],
    phase: [f32; 6],
    bp: Biquad,
    bp2: Biquad,
    hp: Biquad,
    env_c: f32,
    env_o: f32,
    c_dec: f32,
    o_dec: f32,
    env_b: f32,
    b_dec: f32,
    bell_ph: [f32; 2],
    /// The bell's partials (Hz), tuned at the last strike.
    bell_f: [f32; 2],
    env_n: f32,
    n_dec: f32,
    nhp: Biquad,
    rng: Rng,
    /// The generator's state at construction: a reset restarts it there.
    rng_start: Rng,
    vel: f32,
    /// Sounding since a strike; it falls asleep only at a cell's end ([`crate::grid`]).
    awake: bool,
}

impl Metal {
    pub fn new(kind: MetalKind, fs: f32, seed: u32) -> Self {
        prepare();
        let (closed, open) = match kind {
            MetalKind::Hats => (0.11, 1.1),
            MetalKind::Ride => (0.11, 2.8),
            MetalKind::Crash => (0.3, 2.4),
        };
        let mut m = Metal {
            fs,
            kind,
            spread: 1.0,
            tune: 0.0,
            bright: 0.0,
            reso: 0.35,
            closed,
            open,
            bell: 0.5,
            noise: 0.5,
            freqs: CLUSTER,
            table: [0; 6],
            phase: PHASES,
            bp: Biquad::default(),
            bp2: Biquad::default(),
            hp: Biquad::default(),
            env_c: 0.0,
            env_o: 0.0,
            c_dec: 0.0,
            o_dec: 0.0,
            env_b: 0.0,
            b_dec: t60_coef(3.5, fs),
            bell_ph: [0.0; 2],
            bell_f: [0.0; 2],
            env_n: 0.0,
            n_dec: t60_coef(1.6, fs),
            nhp: Biquad::highpass(4000.0, 0.7, fs),
            rng: Rng::new(seed),
            rng_start: Rng::new(seed),
            vel: 0.0,
            awake: false,
        };
        m.latch();
        m
    }

    /// Takes the parameters (at a strike).
    fn latch(&mut self) {
        let fs = self.fs;
        let k = semis(self.tune);
        let fc = (CLUSTER.iter().map(|f| f.ln()).sum::<f32>() / 6.0).exp() * k;
        for i in 0..6 {
            self.freqs[i] = fc * (CLUSTER[i] * k / fc).powf(self.spread);
            self.table[i] = table_for(self.freqs[i], fs);
        }
        self.bell_f = [2180.0 * k, 3270.0 * k];
        let b = semis(12.0 * self.bright);
        let (bpf, bpq, bp2f, hpf) = match self.kind {
            MetalKind::Hats => (
                7600.0,
                0.7 * (4.0f32 / 0.7).powf(self.reso),
                10_500.0,
                6200.0,
            ),
            MetalKind::Ride => (4300.0, 1.6, 8200.0, 2500.0),
            MetalKind::Crash => (5600.0, 0.8, 9800.0, 3000.0),
        };
        let lim = 0.45 * fs;
        self.bp
            .retune(Biquad::bandpass((bpf * b).min(lim), bpq, fs));
        self.bp2
            .retune(Biquad::bandpass((bp2f * b).min(lim), 2.0, fs));
        self.hp
            .retune(Biquad::highpass((hpf * b).min(lim), 0.7, fs));
    }

    /// The cluster's oscillator frequencies (Hz) after the last strike.
    #[cfg(test)]
    pub fn freqs(&self) -> [f32; 6] {
        self.freqs
    }

    /// A hit at force `vel`; force 0 only closes the hi-hat's plates on an open tail (an acoustic
    /// closed or pedal hit), it strikes nothing.
    pub fn strike(&mut self, hit: Hit, vel: f32) {
        let fs = self.fs;
        if vel <= 0.0 {
            if self.kind == MetalKind::Hats && hit != Hit::Open {
                self.o_dec = t60_coef(0.03, fs);
            }
            return;
        }
        let v = vel.clamp(0.01, 1.0);
        self.awake = true;
        self.latch();
        self.vel = v;
        self.c_dec = t60_coef(self.closed, fs);
        match (self.kind, hit) {
            (MetalKind::Hats, Hit::Open) => {
                self.env_o = v;
                self.o_dec = t60_coef(self.open, fs);
            }
            (MetalKind::Hats, Hit::Pedal) => {
                self.env_c += 0.45 * v;
                self.o_dec = t60_coef(0.03, fs);
            }
            (MetalKind::Hats, _) => {
                self.env_c += v;
                self.o_dec = t60_coef(0.03, fs);
            }
            (MetalKind::Ride, Hit::Bell) => {
                self.env_o += 0.35 * v;
                self.env_b += v * 2.0 * self.bell;
                self.o_dec = t60_coef(self.open, fs);
            }
            (MetalKind::Ride, _) => {
                self.env_o += v;
                self.env_b += 0.4 * v * self.bell;
                self.o_dec = t60_coef(self.open, fs);
            }
            (MetalKind::Crash, _) => {
                self.env_o += v;
                self.env_c += v;
                self.env_n += v;
                self.o_dec = t60_coef(self.open, fs);
                self.n_dec = t60_coef(self.open * 0.67, fs);
            }
        }
    }

    /// A hand on the cymbal: everything dies within about 0.1 s.
    pub fn choke(&mut self) {
        let fs = self.fs;
        self.o_dec = t60_coef(0.1, fs);
        self.c_dec = t60_coef(0.1, fs);
        self.n_dec = t60_coef(0.1, fs);
        self.b_dec = t60_coef(0.1, fs);
    }

    #[inline]
    fn cluster(&mut self) -> f32 {
        let tables = square_tables();
        let mut s = 0.0;
        for k in 0..6 {
            let x = self.phase[k] * TABLE_LEN as f32;
            let i = (x as usize).min(TABLE_LEN - 1);
            let fr = x - i as f32;
            let t = &tables[self.table[k]];
            s += t[i] + (t[i + 1] - t[i]) * fr;
            self.phase[k] += self.freqs[k] / self.fs;
            if self.phase[k] >= 1.0 {
                self.phase[k] -= 1.0;
            }
        }
        s / 6.0
    }

    /// The raw cluster (no filters, no envelope), for the aliasing test.
    #[cfg(test)]
    pub fn raw(&mut self, out: &mut [f32]) {
        for o in out {
            *o = self.cluster();
        }
    }

    /// Adds the frames of `span`.
    pub fn render(&mut self, out: &mut [f32], span: Span) {
        if !self.awake {
            return;
        }
        let bell_f = self.bell_f;
        for o in out.iter_mut() {
            let c = self.cluster();
            let y = self.hp.run(self.bp.run(c) + 0.5 * self.bp2.run(c));
            let env = self.env_c + self.env_o;
            let mut s = y * env * (1.0 + 0.5 * self.vel);
            self.env_c *= self.c_dec;
            self.env_o *= self.o_dec;
            if self.kind == MetalKind::Ride && self.env_b > 1e-7 {
                let mut b = 0.0;
                for k in 0..2 {
                    self.bell_ph[k] += bell_f[k] / self.fs;
                    if self.bell_ph[k] >= 1.0 {
                        self.bell_ph[k] -= 1.0;
                    }
                    b += (2.0 * std::f32::consts::PI * self.bell_ph[k]).sin() * [1.0, 0.6][k];
                }
                s += b * self.env_b * 0.22;
                self.env_b *= self.b_dec;
            }
            if self.kind == MetalKind::Crash && self.env_n > 1e-7 {
                s += self.nhp.run(self.rng.bi()) * self.env_n * 0.7 * self.noise;
                self.env_n *= self.n_dec;
            }
            *o += s * 2.5;
        }
        if span.last && self.quiet() {
            self.awake = false;
            self.env_c = 0.0;
            self.env_o = 0.0;
            self.env_b = 0.0;
            self.env_n = 0.0;
            self.b_dec = t60_coef(3.5, self.fs);
            self.bp.reset();
            self.bp2.reset();
            self.hp.reset();
            self.nhp.reset();
        }
    }

    pub fn idle(&self) -> bool {
        !self.awake
    }

    /// Every envelope is below −120 dB.
    fn quiet(&self) -> bool {
        self.env_c < 1e-6 && self.env_o < 1e-6 && self.env_b < 1e-6 && self.env_n < 1e-6
    }

    pub fn reset(&mut self) {
        self.rng = self.rng_start;
        self.awake = false;
        // The oscillators run only while it sounds: their phases are history too.
        self.phase = PHASES;
        self.bell_ph = [0.0; 2];
        self.env_c = 0.0;
        self.env_o = 0.0;
        self.env_b = 0.0;
        self.env_n = 0.0;
        self.bp.reset();
        self.bp2.reset();
        self.hp.reset();
        self.nhp.reset();
    }
}
