//! Analog models (concept §4.9): behavioural models of the classic drum-machine circuit blocks,
//! not component-level simulations (spike `circuit.rs`).
//!
//! - **Kick and toms** ([`BridgedT`]): a trigger pulse into a resonator whose pitch the trigger
//!   pushes up briefly (the bridged-T glide), soft clipping, a tone low-pass. Resonator and clipping
//!   run at 2× oversampling.
//! - **Snare** ([`AnalogSnare`]): two tuned resonators plus band-passed noise with its own
//!   envelope; rimshot and cross-stick play the circuit's rim and click variants.
//! - **Cymbals** ([`Metal`]): six detuned square oscillators (the metallic cluster) into band-pass
//!   and high-pass, a closed and an open envelope (hats), bell partials (ride) or noise (crash).
//!   The squares read band-limited single-cycle tables with every odd harmonic below
//!   min(19.5 kHz, 0.45 fs), one table per harmonic count, built once per process; polyBLEP
//!   left aliasing above −90 dB in the spike.
//!
//! Velocity scales the trigger; hard hits sit slightly higher and brighter. Parameters are
//! latched at the next strike.

use std::sync::OnceLock;

use crate::filter::{Biquad, Decim2, Rng, Svf, semis, svf_g, t60_coef};

/// Strike articulations the circuits know.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    Hit,
    Rimshot,
    CrossStick,
    Closed,
    Open,
    Pedal,
    Bow,
    Bell,
}

/// Trigger pulse, resonator with pitch envelope, clipping, tone. Kick and toms.
pub struct BridgedT {
    fs: f32,
    pub f0: f32,
    pub decay: f32,
    /// Pitch envelope depth as a frequency factor minus 1.
    pub depth: f32,
    pub time: f32,
    pub click: f32,
    pub drive: f32,
    pub noise: f32,
    pub tone: f32,
    svf: Svf,
    vel: f32,
    trig_left: f32,
    pe: f32,
    pe_c: f32,
    noise_env: f32,
    noise_c: f32,
    noise_bp: Biquad,
    tone_lp: Biquad,
    dec: Decim2,
    rng: Rng,
    awake: bool,
}

impl BridgedT {
    pub fn new(fs: f32, seed: u32) -> Self {
        Decim2::prepare();
        BridgedT {
            fs,
            f0: 49.0,
            decay: 0.65,
            depth: 1.6,
            time: 0.012,
            click: 0.35,
            drive: 1.6,
            noise: 0.0,
            tone: 5500.0,
            svf: Svf::default(),
            vel: 0.0,
            trig_left: 0.0,
            pe: 0.0,
            pe_c: 0.0,
            noise_env: 0.0,
            noise_c: 0.0,
            noise_bp: Biquad::default(),
            tone_lp: Biquad::default(),
            dec: Decim2::default(),
            rng: Rng::new(seed),
            awake: false,
        }
    }

    pub fn strike(&mut self, vel: f32) {
        let fs2 = 2.0 * self.fs;
        self.vel = vel.clamp(0.01, 1.0);
        self.trig_left = 0.001 * fs2;
        self.pe = 1.0;
        self.pe_c = (-1.0 / (self.time.max(1e-4) * fs2)).exp();
        self.noise_c = t60_coef(0.06, fs2);
        self.noise_bp
            .retune(Biquad::bandpass(self.f0 * 3.0, 0.8, fs2));
        self.tone_lp
            .retune(Biquad::lowpass(self.tone, 0.707, self.fs));
        self.noise_env += self.noise * self.vel;
        self.awake = true;
    }

    pub fn render(&mut self, out: &mut [f32]) {
        if !self.awake {
            return;
        }
        let fs2 = 2.0 * self.fs;
        let mut peak = 0.0f32;
        let d = self.drive * (0.6 + 0.6 * self.vel);
        let dn = d.tanh().max(1e-6);
        for o in out.iter_mut() {
            let mut xs = [0.0f32; 2];
            for x in &mut xs {
                // Hard hits sit slightly higher (concept §4.9).
                let f = self.f0 * (1.0 + 0.03 * self.vel) * (1.0 + self.depth * self.vel * self.pe);
                self.pe *= self.pe_c;
                let q = (self.decay * std::f32::consts::PI * f / 6.907_755).max(0.6);
                let trig = if self.trig_left > 0.0 {
                    self.trig_left -= 1.0;
                    self.vel
                } else {
                    0.0
                };
                let (_, bp, _) = self.svf.run(trig, svf_g(f, fs2), 1.0 / q);
                let nz = if self.noise_env > 1e-6 {
                    self.noise_env *= self.noise_c;
                    self.noise_bp.run(self.rng.bi()) * self.noise_env
                } else {
                    0.0
                };
                let y = bp * 6.0 + trig * self.click + nz;
                *x = (d * y).tanh() / dn;
            }
            let y = self.tone_lp.run(self.dec.push(xs[0], xs[1]));
            peak = peak.max(y.abs());
            *o += y;
        }
        if peak < 1e-6
            && self.trig_left <= 0.0
            && self.svf.energy() < 1e-12
            && self.noise_env < 1e-6
        {
            self.awake = false;
            self.svf.reset();
            self.noise_env = 0.0;
            self.tone_lp.reset();
            self.noise_bp.reset();
            self.dec.reset();
        }
    }

    pub fn idle(&self) -> bool {
        !self.awake
    }

    pub fn reset(&mut self) {
        self.awake = false;
        self.svf.reset();
        self.noise_env = 0.0;
        self.trig_left = 0.0;
        self.tone_lp.reset();
        self.noise_bp.reset();
        self.dec.reset();
    }
}

/// Two tuned resonators plus band-limited noise with its own envelope.
pub struct AnalogSnare {
    fs: f32,
    pub f1: f32,
    pub interval: f32,
    pub decay: f32,
    pub noise: f32,
    pub noise_decay: f32,
    /// Brightness in octaves (shifts the noise band).
    pub bright: f32,
    svf: [Svf; 2],
    rim: [Svf; 2],
    k: [f32; 2],
    g: [f32; 2],
    rg: [f32; 2],
    rk: [f32; 2],
    trig_left: f32,
    trig_amp: [f32; 2],
    rim_left: f32,
    rim_amp: f32,
    noise_env: f32,
    noise_c: f32,
    hp: Biquad,
    lp: Biquad,
    dec: Decim2,
    rng: Rng,
    awake: bool,
}

impl AnalogSnare {
    pub fn new(fs: f32, seed: u32) -> Self {
        Decim2::prepare();
        AnalogSnare {
            fs,
            f1: 185.0,
            interval: 1.62,
            decay: 0.14,
            noise: 0.8,
            noise_decay: 0.17,
            bright: 0.0,
            svf: [Svf::default(); 2],
            rim: [Svf::default(); 2],
            k: [1.0; 2],
            g: [0.0; 2],
            rg: [0.0; 2],
            rk: [1.0; 2],
            trig_left: 0.0,
            trig_amp: [0.0; 2],
            rim_left: 0.0,
            rim_amp: 0.0,
            noise_env: 0.0,
            noise_c: 0.0,
            hp: Biquad::default(),
            lp: Biquad::default(),
            dec: Decim2::default(),
            rng: Rng::new(seed),
            awake: false,
        }
    }

    pub fn strike(&mut self, hit: Hit, vel: f32) {
        let v = vel.clamp(0.01, 1.0);
        let fs2 = 2.0 * self.fs;
        self.awake = true;
        let mut noise_t = self.noise_decay;
        match hit {
            Hit::CrossStick => {
                self.rim_left = 0.0006 * fs2;
                self.rim_amp = v;
            }
            Hit::Rimshot => {
                self.trig_left = 0.0008 * fs2;
                self.trig_amp = [v * 1.2, v];
                self.rim_left = 0.0006 * fs2;
                self.rim_amp = v * 0.6;
                self.noise_env += v * 1.1 * self.noise / 0.8;
                noise_t *= 0.65;
            }
            _ => {
                self.trig_left = 0.0008 * fs2;
                self.trig_amp = [v, v * 0.7];
                self.noise_env += v * self.noise;
            }
        }
        self.noise_c = t60_coef(noise_t, self.fs);
        let f = [
            self.f1 * (1.0 + 0.02 * v),
            self.f1 * self.interval * (1.0 + 0.02 * v),
        ];
        let t = [self.decay, self.decay * 0.64];
        for i in 0..2 {
            self.g[i] = svf_g(f[i], fs2);
            self.k[i] = 1.0 / (t[i] * std::f32::consts::PI * f[i] / 6.9).max(0.6);
        }
        let rf = [1720.0, 480.0];
        let rt = [0.03, 0.04];
        for i in 0..2 {
            self.rg[i] = svf_g(rf[i], fs2);
            self.rk[i] = 1.0 / (rt[i] * std::f32::consts::PI * rf[i] / 6.9);
        }
        let b = semis(12.0 * self.bright);
        self.hp.retune(Biquad::highpass(1500.0 * b, 0.7, self.fs));
        self.lp.retune(Biquad::lowpass(
            (8500.0 * b).min(0.45 * self.fs),
            0.6,
            self.fs,
        ));
    }

    pub fn render(&mut self, out: &mut [f32]) {
        if !self.awake {
            return;
        }
        let mut peak = 0.0f32;
        let sat = 1.4f32.tanh();
        for o in out.iter_mut() {
            let mut xs = [0.0f32; 2];
            for x in &mut xs {
                let (ta, tb) = if self.trig_left > 0.0 {
                    self.trig_left -= 1.0;
                    (self.trig_amp[0], self.trig_amp[1])
                } else {
                    (0.0, 0.0)
                };
                let r = if self.rim_left > 0.0 {
                    self.rim_left -= 1.0;
                    self.rim_amp
                } else {
                    0.0
                };
                let a = self.svf[0].run(ta, self.g[0], self.k[0]).1;
                let b = self.svf[1].run(tb, self.g[1], self.k[1]).1;
                let c = self.rim[0].run(r, self.rg[0], self.rk[0]).1
                    + 0.7 * self.rim[1].run(r, self.rg[1], self.rk[1]).1;
                let y = 5.0 * (a + 0.8 * b) + 4.0 * c;
                *x = (1.4 * y).tanh() / sat;
            }
            let tone = self.dec.push(xs[0], xs[1]);
            let nz = if self.noise_env > 1e-6 {
                self.noise_env *= self.noise_c;
                self.lp.run(self.hp.run(self.rng.bi())) * self.noise_env * 1.6
            } else {
                0.0
            };
            let y = tone + nz;
            peak = peak.max(y.abs());
            *o += y;
        }
        let e = self.svf[0].energy()
            + self.svf[1].energy()
            + self.rim[0].energy()
            + self.rim[1].energy();
        if peak < 1e-6
            && self.trig_left <= 0.0
            && self.rim_left <= 0.0
            && self.noise_env < 1e-6
            && e < 1e-12
        {
            self.reset();
        }
    }

    pub fn idle(&self) -> bool {
        !self.awake
    }

    pub fn reset(&mut self) {
        self.awake = false;
        self.svf = [Svf::default(); 2];
        self.rim = [Svf::default(); 2];
        self.trig_left = 0.0;
        self.rim_left = 0.0;
        self.noise_env = 0.0;
        self.hp.reset();
        self.lp.reset();
        self.dec.reset();
    }
}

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
pub fn prepare() {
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
    env_n: f32,
    n_dec: f32,
    nhp: Biquad,
    rng: Rng,
    vel: f32,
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
            phase: [0.0, 0.17, 0.41, 0.63, 0.29, 0.83],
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
            env_n: 0.0,
            n_dec: t60_coef(1.6, fs),
            nhp: Biquad::highpass(4000.0, 0.7, fs),
            rng: Rng::new(seed),
            vel: 0.0,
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
    pub fn freqs(&self) -> [f32; 6] {
        self.freqs
    }

    pub fn strike(&mut self, hit: Hit, vel: f32) {
        let v = vel.clamp(0.01, 1.0);
        let fs = self.fs;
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
    pub fn raw(&mut self, out: &mut [f32]) {
        for o in out {
            *o = self.cluster();
        }
    }

    pub fn render(&mut self, out: &mut [f32]) {
        if self.idle() {
            return;
        }
        let bell_f = [2180.0 * semis(self.tune), 3270.0 * semis(self.tune)];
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
        if self.idle() {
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
        self.env_c < 1e-6 && self.env_o < 1e-6 && self.env_b < 1e-6 && self.env_n < 1e-6
    }

    pub fn reset(&mut self) {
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
    tail: f32,
    tail_c: f32,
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
            tail: 0.0,
            tail_c: 0.0,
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

    pub fn render(&mut self, out: &mut [f32]) {
        if self.idle() {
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
        if self.idle() {
            self.tail = 0.0;
            self.bp.reset();
            self.tail_bp.reset();
        }
    }

    pub fn idle(&self) -> bool {
        !self.active && self.tail < 1e-6
    }

    pub fn reset(&mut self) {
        self.active = false;
        self.tail = 0.0;
        self.bp.reset();
        self.tail_bp.reset();
    }
}
