//! Membranes (concept §4.3): kick and snare heads.
//!
//! - **Modes:** the Bessel modes of a circular membrane (ratios `j_mn / j_01`), the lowest pulled
//!   down by air loading and the second head ((1,1) × 0.94, (2,1) × 0.95, (0,2) × 0.97,
//!   (3,1) × 0.97). Input weights are the mode shapes at the strike radius, output weights at the
//!   microphone's radius and angle. The table of zeros and shapes is computed once per process
//!   ([`prepare`]). Head, rimshot and cross-stick pulses have separate modal inputs, so they
//!   keep their spatial weights when their contacts overlap.
//! - **Two heads:** the four lowest modes couple with the resonant head (a 2 × 2 eigenproblem per
//!   pair: an in-phase and an out-of-phase mode).
//! - **Pitch drop:** tension modulation, `f = f0 (1 + γ E)` with `E` the smoothed energy of the six
//!   lowest modes relative to a full strike.
//! - **Shell, click, stick noise:** three shell band-passes on the head signal, the contact pulse
//!   high-passed as the beater click, and a short noise band for the dense upper modes.
//! - **Snare:** wires ([`Rattle`]) driven by the bottom head's lowest mode, whose T60 is 1.5 × the
//!   batter's; the rim as a metal (8 modes) and a wood (4 modes) bank for rimshot and cross-stick.
//!
//! Parameter changes are latched at the next strike ([`Membrane::configure`]).

use std::sync::OnceLock;

use crate::exciter::{Contact, PulseBuf};
use crate::filter::{Biquad, Rng, t60_coef};
use crate::grid::Span;
use crate::modal::{LANES, Lane, MAX_BLOCK, ModalBank, WeightedInput, mode_in_band};
use crate::wires::{Rattle, SNARE_BANDS};

/// Modes kept in the table.
const TABLE_MODES: usize = 96;
/// Radius steps of the shape table.
const SHAPE_STEPS: usize = 32;

struct TableMode {
    m: u32,
    /// `j_mn / j_01` with the air-loading correction.
    ratio: f32,
    /// Higher axisymmetric mode ((0,2), (0,3) …).
    high_mono: bool,
    shape: [f32; SHAPE_STEPS + 1],
}

fn bessel_j(m: u32, x: f64) -> f64 {
    let n = 256;
    let h = std::f64::consts::PI / n as f64;
    let mut s = 0.0;
    for k in 0..n {
        let t = (k as f64 + 0.5) * h;
        s += (f64::from(m) * t - x * t.sin()).cos();
    }
    s * h / std::f64::consts::PI
}

/// The zeros of `J_m` below `limit`.
fn bessel_zeros(m: u32, limit: f64, out: &mut Vec<f64>) {
    let mut x = 0.5 + f64::from(m) * 0.8;
    let mut prev = bessel_j(m, x);
    while x < limit {
        let nx = x + 0.05;
        let cur = bessel_j(m, nx);
        if prev.signum() != cur.signum() {
            let (mut a, mut b) = (x, nx);
            for _ in 0..40 {
                let c = 0.5 * (a + b);
                if bessel_j(m, a).signum() == bessel_j(m, c).signum() {
                    a = c;
                } else {
                    b = c;
                }
            }
            out.push(0.5 * (a + b));
        }
        x = nx;
        prev = cur;
    }
}

fn table() -> &'static [TableMode] {
    static TABLE: OnceLock<Vec<TableMode>> = OnceLock::new();
    TABLE.get_or_init(|| {
        let j01 = 2.404_825_557_695_773;
        let mut list = Vec::new();
        let mut zeros = Vec::new();
        for m in 0..=16u32 {
            zeros.clear();
            bessel_zeros(m, 40.0, &mut zeros);
            for (n, &j) in zeros.iter().enumerate() {
                let corr = match (m, n + 1) {
                    (1, 1) => 0.94,
                    (2, 1) => 0.95,
                    (0, 2) | (3, 1) => 0.97,
                    _ => 1.0,
                };
                let norm = 2f64.sqrt() / bessel_j(m + 1, j).abs();
                let ang = if m > 0 { 2f64.sqrt() } else { 1.0 };
                let mut shape = [0.0f32; SHAPE_STEPS + 1];
                for (i, s) in shape.iter_mut().enumerate() {
                    let r = i as f64 / SHAPE_STEPS as f64;
                    *s = (bessel_j(m, j * r) * norm * ang) as f32;
                }
                list.push(TableMode {
                    m,
                    ratio: (j / j01 * corr) as f32,
                    high_mono: m == 0 && j > j01 * 1.5,
                    shape,
                });
            }
        }
        list.sort_by(|a, b| a.ratio.total_cmp(&b.ratio));
        list.truncate(TABLE_MODES);
        list
    })
}

/// Computes the mode table (non-RT, about 50 ms once per process).
pub fn prepare() {
    let _ = table();
}

fn shape_at(t: &TableMode, r: f32) -> f32 {
    let x = r.clamp(0.0, 1.0) * SHAPE_STEPS as f32;
    let i = (x as usize).min(SHAPE_STEPS - 1);
    let f = x - i as f32;
    t.shape[i] + (t.shape[i + 1] - t.shape[i]) * f
}

/// The articulations a membrane plays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stroke {
    Hit,
    Rimshot,
    CrossStick,
}

const STROKES: [Stroke; 3] = [Stroke::Hit, Stroke::Rimshot, Stroke::CrossStick];

impl Stroke {
    fn radius(self, hit_radius: f32) -> f32 {
        match self {
            Stroke::Hit => hit_radius,
            Stroke::Rimshot => 0.5,
            Stroke::CrossStick => 0.88,
        }
    }
}

/// The physical description of one head, computed from the parameters.
#[derive(Clone, Copy, Debug)]
pub struct MembraneSpec {
    pub f0: f32,
    pub modes: usize,
    pub t60: f32,
    pub slope: f32,
    pub damping: f32,
    pub pitch_drop: f32,
    /// Resonant head: frequency ratio, output gain, coupling; `pairs` 0 for none.
    pub reso: f32,
    pub reso_gain: f32,
    pub coupling: f32,
    pub pairs: usize,
    pub strike_r: f32,
    pub mic_r: f32,
    pub mic_theta: f32,
    pub contact: Contact,
    pub click: f32,
    pub shell: [(f32, f32, f32); 3],
    pub wires: f32,
    pub wire_tension: f32,
    pub rim: bool,
    pub rim_tone: f32,
    pub mono_damp: f32,
    pub mono_damp2: f32,
    pub tilt: f32,
    /// Dense upper modes as a noise band (peak level at full velocity).
    pub stick: f32,
}

impl Default for MembraneSpec {
    fn default() -> Self {
        MembraneSpec {
            f0: 100.0,
            modes: 24,
            t60: 0.5,
            slope: 1.0,
            damping: 0.2,
            pitch_drop: 0.05,
            reso: 1.05,
            reso_gain: 0.5,
            coupling: 0.3,
            pairs: 4,
            strike_r: 0.3,
            mic_r: 0.5,
            mic_theta: 0.6,
            contact: Contact::new(1.5, 0.001),
            click: 0.1,
            shell: [(400.0, 4.0, 0.0); 3],
            wires: 0.0,
            wire_tension: 0.5,
            rim: false,
            rim_tone: 0.5,
            mono_damp: 0.0,
            mono_damp2: 0.0,
            tilt: 0.0,
            stick: 0.0,
        }
    }
}

/// Which table mode (and head factor) each bank mode came from, for the strike-position weights.
#[derive(Clone, Copy, Default)]
struct Origin {
    table: usize,
    factor: f32,
}

/// One drum head with its shell, click, wires and rim.
pub struct Membrane {
    spec: MembraneSpec,
    fs: f32,
    bank: ModalBank,
    weights: [Vec<Lane>; STROKES.len()],
    used: usize,
    /// The most recent stroke's weights also apply to sympathetic force.
    stroke: Stroke,
    pulses: [PulseBuf; STROKES.len()],
    rim_pulses: PulseBuf,
    wood_pulses: PulseBuf,
    e_ref: f32,
    e_sm: f32,
    norm: f32,
    drv: [f32; 2],
    drv_c: [f32; 2],
    drv_f: f32,
    drv_t60: f32,
    wires: Rattle,
    rim_metal: ModalBank,
    rim_wood: ModalBank,
    shell: [(Biquad, f32); 3],
    click_hp: Biquad,
    stick_env: f32,
    stick_dec: f32,
    stick_bp: Biquad,
    rng: Rng,
    /// The generator's state at construction: a reset restarts it there.
    rng_start: Rng,
    force: [f32; MAX_BLOCK],
    other_forces: [[f32; MAX_BLOCK]; STROKES.len()],
    head: [f32; MAX_BLOCK],
    /// Silent since the end of a cell ([`crate::grid`]): its filters are clear and a render
    /// without input skips it.
    asleep: bool,
}

impl Membrane {
    /// A silent head with room for `capacity` modes (non-RT).
    pub fn new(capacity: usize, fs: f32, seed: u32) -> Self {
        prepare();
        let mut m = Membrane {
            spec: MembraneSpec::default(),
            fs,
            bank: ModalBank::new(capacity, fs),
            weights: std::array::from_fn(|_| vec![[0.0; LANES]; capacity.div_ceil(LANES).max(1)]),
            used: 0,
            stroke: Stroke::Hit,
            pulses: std::array::from_fn(|_| PulseBuf::new(fs)),
            rim_pulses: PulseBuf::new(fs),
            wood_pulses: PulseBuf::new(fs),
            e_ref: 1.0,
            e_sm: 0.0,
            norm: 1.0,
            drv: [0.0; 2],
            drv_c: [0.0; 2],
            drv_f: 100.0,
            drv_t60: 0.5,
            wires: Rattle::new(seed.wrapping_add(100)),
            rim_metal: ModalBank::new(8, fs),
            rim_wood: ModalBank::new(4, fs),
            shell: [(Biquad::default(), 0.0); 3],
            click_hp: Biquad::highpass(1800.0, 0.7, fs),
            stick_env: 0.0,
            stick_dec: t60_coef(0.3, fs),
            stick_bp: Biquad::bandpass(1500.0, 0.8, fs),
            rng: Rng::new(seed),
            rng_start: Rng::new(seed),
            force: [0.0; MAX_BLOCK],
            other_forces: [[0.0; MAX_BLOCK]; STROKES.len()],
            head: [0.0; MAX_BLOCK],
            asleep: true,
        };
        m.configure(MembraneSpec::default());
        m
    }

    /// Takes a new description; allocation-free, keeps the ringing state where it can.
    pub fn configure(&mut self, s: MembraneSpec) {
        let table = table();
        let fs = self.fs;
        let cap = self.bank.capacity();
        let pairs = s.pairs.min(s.modes / 2);
        let single = s.modes.min(cap - pairs).saturating_sub(pairs);
        let rad = |m: u32| match m {
            0 => 1.0,
            1 => 0.55,
            _ => 0.4,
        };
        let mut rng = Rng::new(0x5eed);
        let mut k = 0usize;
        // Collect modes unsorted, then sort the bank's slots by frequency (insertion sort on
        // fixed arrays: at most 96 entries, once per changed strike).
        let mut freqs = [0.0f32; TABLE_MODES + 8];
        let mut data = [(0.0f32, 0.0f32, 0.0f32, Origin::default()); TABLE_MODES + 8];
        for (idx, mm) in table.iter().enumerate().take(single + pairs) {
            let ratio = mm.ratio;
            let f = s.f0 * ratio * (1.0 + 0.003 * rng.bi());
            let mut t60 =
                s.t60 / (1.0 + s.slope * (ratio - 1.0)) / (1.0 + s.damping * (ratio - 1.0) * 0.8);
            if mm.m == 0 {
                t60 /= 1.0 + s.mono_damp;
            }
            if mm.high_mono {
                t60 /= 1.0 + s.mono_damp2;
            }
            let inw = shape_at(mm, s.strike_r);
            let outw = shape_at(mm, s.mic_r)
                * (mm.m as f32 * s.mic_theta).cos()
                * rad(mm.m)
                * ratio.powf(-s.tilt);
            if idx < pairs && k + 2 <= cap {
                let fb2 = f64::from(f * f);
                let fr = f * s.reso;
                let fr2 = f64::from(fr * fr);
                let c = f64::from(s.coupling) * 0.35 * fb2;
                let mean = 0.5 * (fb2 + fr2);
                let dif = (0.25 * (fb2 - fr2).powi(2) + c * c).sqrt();
                for lam in [mean - dif, mean + dif] {
                    let (mut vb, mut vr) = (c, lam - fb2);
                    let nrm = (vb * vb + vr * vr).sqrt().max(1e-12);
                    vb /= nrm;
                    vr /= nrm;
                    if c.abs() < 1e-9 {
                        vb = if lam <= mean { 1.0 } else { 0.0 };
                        vr = 1.0 - vb;
                    }
                    freqs[k] = lam.max(1.0).sqrt() as f32;
                    data[k] = (
                        t60 * if vr.abs() > 0.7 { 1.25 } else { 1.0 },
                        inw * vb as f32,
                        outw * (vb + f64::from(s.reso_gain) * vr) as f32,
                        Origin {
                            table: idx,
                            factor: vb as f32,
                        },
                    );
                    k += 1;
                }
            } else if k < cap {
                freqs[k] = f;
                data[k] = (
                    t60,
                    inw,
                    outw,
                    Origin {
                        table: idx,
                        factor: 1.0,
                    },
                );
                k += 1;
            }
        }
        // Sort by frequency so "the first n modes" are the lowest.
        let mut order = [0usize; TABLE_MODES + 8];
        for (i, o) in order.iter_mut().enumerate().take(k) {
            *o = i;
        }
        for i in 1..k {
            let mut j = i;
            while j > 0 && freqs[order[j - 1]] > freqs[order[j]] {
                order.swap(j - 1, j);
                j -= 1;
            }
        }
        for (slot, &i) in order[..k].iter().enumerate() {
            let (t60, inw, outw, origin) = data[i];
            let f = freqs[i];
            self.bank.set_mode(slot, f, t60, inw, outw);
            let audible = mode_in_band(f, fs);
            for stroke in STROKES {
                self.weights[stroke as usize][slot / LANES][slot % LANES] = if audible {
                    shape_at(&table[origin.table], stroke.radius(s.strike_r)) * origin.factor
                } else {
                    0.0
                };
            }
        }
        for slot in k..cap {
            self.bank.set_mode(slot, 100.0, 0.1, 0.0, 0.0);
            for weights in &mut self.weights {
                weights[slot / LANES][slot % LANES] = 0.0;
            }
        }
        self.stroke = Stroke::Hit;
        self.used = k;
        self.bank.commit();
        self.e_ref = (0..6.min(k))
            .map(|i| self.bank.inw(i).powi(2))
            .sum::<f32>()
            .max(1e-9);
        self.norm = 1.0 / self.bank.strike_rms().max(1e-9);
        // Retuned in place: an unchanged shell keeps ringing.
        for ((b, g), (f, q, gain)) in self.shell.iter_mut().zip(s.shell) {
            b.retune(Biquad::bandpass(f, q, fs));
            *g = gain;
        }
        if k > 0 {
            self.drv_f = self.bank.freq(0);
            self.drv_t60 = data[order[0]].0 * 1.5;
        }
        let t = s.wire_tension;
        self.wires
            .configure(&SNARE_BANDS, 0.002 + 0.01 * t, 40.0, 30.0 - 15.0 * t, fs);
        self.wires.amount = s.wires;
        // Off, the wires do not run: a rattle left would never decay.
        if s.wires <= 0.0 {
            self.wires.clear();
            self.drv = [0.0; 2];
        }
        if s.rim {
            let rt = 0.5 + s.rim_tone;
            let mut r2 = Rng::new(7);
            for (i, f) in [
                640.0, 1330.0, 1960.0, 2790.0, 3610.0, 4520.0, 5330.0, 7240.0,
            ]
            .into_iter()
            .enumerate()
            {
                // Short: the rim is a thick hoop clamped by lugs; a long ring reads as a pure
                // tone (spike round 3: tonality 51 dB against 9–25 dB in the reference rimshots).
                self.rim_metal.set_mode(
                    i,
                    f * (1.0 + 0.01 * r2.bi()),
                    0.12 * rt / (1.0 + i as f32 * 0.4),
                    if i % 2 == 0 { 1.0 } else { -0.8 },
                    (0.7 + 0.3 * r2.uni()) * (0.6 + 0.8 * s.rim_tone),
                );
            }
            for (i, f) in [430.0, 870.0, 1480.0, 2350.0].into_iter().enumerate() {
                self.rim_wood.set_mode(
                    i,
                    f,
                    0.06 / (1.0 + i as f32 * 0.3),
                    1.0,
                    if i % 2 == 0 { 1.0 } else { -0.9 },
                );
            }
            self.rim_metal.commit();
            self.rim_wood.commit();
        }
        self.spec = s;
        self.set_drv(self.bank.fscale());
    }

    fn set_drv(&mut self, fscale: f32) {
        let w = 2.0 * std::f32::consts::PI * self.drv_f * fscale / self.fs;
        let r = t60_coef(self.drv_t60, self.fs);
        self.drv_c = [r * w.cos(), r * w.sin()];
    }

    fn select_stroke(&mut self, stroke: Stroke) {
        if self.stroke != stroke {
            self.stroke = stroke;
            self.bank.set_input_weights(&self.weights[stroke as usize]);
        }
    }

    /// A strike at velocity `v` (0 … 1).
    pub fn strike(&mut self, stroke: Stroke, v: f32) {
        self.asleep = false;
        let v = v.clamp(0.01, 1.0);
        let stroke = if self.spec.rim { stroke } else { Stroke::Hit };
        let fs = self.fs;
        let c = self.spec.contact;
        self.select_stroke(stroke);
        let pulse = &mut self.pulses[stroke as usize];
        match stroke {
            Stroke::Rimshot => {
                pulse.strike(Contact::new(c.p, c.tau * 0.7), v, 1.0, fs, 0);
                let metal = Contact::new(1.5, 0.000_25);
                self.rim_pulses.strike(metal, v, 1.0, fs, 0);
                self.wood_pulses.strike(metal, v, 0.3, fs, 0);
            }
            Stroke::CrossStick => {
                // Enough head motion to set the wires buzzing (reference cross-sticks keep
                // 24–33 % of their energy above 2 kHz at 150 ms).
                pulse.strike(Contact::new(1.8, 0.003), v * 0.6, 1.0, fs, 0);
                let metal = Contact::new(1.5, 0.000_25);
                self.rim_pulses.strike(metal, v * 0.8, 0.35, fs, 0);
                self.wood_pulses.strike(metal, v * 0.8, 1.0, fs, 0);
            }
            Stroke::Hit => {
                pulse.strike(c, v, 1.0, fs, 0);
                self.stick_env = self.spec.stick * v * v;
            }
        }
    }

    /// Adds the frames of `span` (`out.len()`, at most [`MAX_BLOCK`]); `extra` is sympathetic
    /// input into the head (as many frames, or none). Input up to 1e-7 does not reach it.
    pub fn render(&mut self, extra: &[f32], out: &mut [f32], span: Span) {
        let n = out.len().min(MAX_BLOCK);
        if span.first() && !self.asleep {
            self.follow_energy();
        }
        let force = &mut self.force[..n];
        let primary = self.stroke as usize;
        self.pulses[primary].read(force);
        let mut sym = false;
        for (f, e) in force.iter_mut().zip(extra) {
            if e.abs() > 1e-7 {
                *f += *e;
                sym = true;
            }
        }
        if self.asleep && !sym {
            return;
        }
        self.asleep = false;
        let head = &mut self.head[..n];
        head.fill(0.0);
        let mut others = self
            .pulses
            .iter_mut()
            .zip(self.other_forces.iter_mut().zip(&self.weights))
            .enumerate()
            .filter_map(|(i, (pulse, (samples, weights)))| {
                if i == primary || !pulse.busy() {
                    return None;
                }
                pulse.read(&mut samples[..n]);
                Some(WeightedInput {
                    samples: &samples[..n],
                    weights,
                })
            });
        let (first, second) = (others.next(), others.next());
        match (first, second) {
            (Some(a), Some(b)) => self.bank.process_inputs(force, [a, b], head, span),
            (Some(a), None) => self.bank.process_inputs(force, [a], head, span),
            _ => self.bank.process(force, head, span),
        }
        // Click and wires still receive the combined, unweighted force.
        for input in [first, second].into_iter().flatten() {
            for (sample, other) in force.iter_mut().zip(input.samples) {
                *sample += *other;
            }
        }
        let wires_on = self.spec.wires > 0.0;
        let click = self.spec.click / self.norm * 4.0;
        for i in 0..n {
            let h = head[i];
            let mut y = h;
            for (b, g) in &mut self.shell {
                y += b.run(h) * *g;
            }
            y += self.click_hp.run(force[i]) * click;
            if wires_on {
                let [re, im] = self.drv;
                let [c, s] = self.drv_c;
                self.drv = [c * re - s * im + force[i], s * re + c * im];
                y += self.wires.run(self.drv[1]) / self.norm;
            }
            out[i] += y * self.norm;
            if self.stick_env > 1e-6 {
                out[i] += self.stick_bp.run(self.rng.bi()) * self.stick_env;
                self.stick_env *= self.stick_dec;
            }
        }
        if self.spec.rim {
            let fr = &mut self.force[..n];
            let y = &mut self.head[..n];
            y.fill(0.0);
            self.rim_pulses.read(fr);
            self.rim_metal.process(fr, y, span);
            self.wood_pulses.read(fr);
            self.rim_wood.process(fr, y, span);
            for (o, v) in out.iter_mut().zip(y.iter()) {
                *o += v * 1.2;
            }
        }
        if span.last {
            self.end_cell();
        }
    }

    /// At the start of a cell it rings in: the pitch drop follows the head's smoothed energy.
    fn follow_energy(&mut self) {
        let e = self.bank.energy(6) / self.e_ref;
        self.e_sm += (e - self.e_sm) * 0.35;
        let fsc = 1.0 + self.spec.pitch_drop * self.e_sm.min(2.0);
        if (fsc - self.bank.fscale()).abs() > 2e-5 {
            self.bank.set_fscale(fsc);
            self.set_drv(fsc);
        }
    }

    /// At a cell's end: flushes the filters; a silent head falls asleep with its filters clear.
    fn end_cell(&mut self) {
        if self.spec.wires > 0.0 && self.drv[0].abs() + self.drv[1].abs() < 1e-9 {
            self.drv = [0.0; 2];
        }
        for (b, _) in &mut self.shell {
            b.flush();
        }
        self.click_hp.flush();
        self.stick_bp.flush();
        if self.idle() {
            self.asleep = true;
            self.drv = [0.0; 2];
            for (b, _) in &mut self.shell {
                b.reset();
            }
            self.click_hp.reset();
        }
    }

    pub fn idle(&self) -> bool {
        self.bank.idle()
            && self.stick_env <= 1e-6
            && !self.pulses.iter().any(PulseBuf::busy)
            && !self.rim_pulses.busy()
            && !self.wood_pulses.busy()
            && !self.wires.busy()
            && self.rim_metal.idle()
            && self.rim_wood.idle()
    }

    pub fn reset(&mut self) {
        self.rng = self.rng_start;
        self.bank.reset();
        self.rim_metal.reset();
        self.rim_wood.reset();
        self.pulses.iter_mut().for_each(PulseBuf::reset);
        self.rim_pulses.reset();
        self.wood_pulses.reset();
        self.wires.reset();
        // The pitch drop of the forgotten history ends too (the next control tick may come
        // after the next strike).
        self.e_sm = 0.0;
        if self.bank.fscale() != 1.0 {
            self.bank.set_fscale(1.0);
            self.set_drv(1.0);
        }
        self.drv = [0.0; 2];
        self.stick_env = 0.0;
        for (b, _) in &mut self.shell {
            b.reset();
        }
        self.click_hp.reset();
        self.stick_bp.reset();
        self.asleep = true;
        // A rimshot or cross-stick moved the head's input to its place; sympathetic input
        // enters at the stick's place again.
        if self.used > 0 {
            self.select_stroke(Stroke::Hit);
        }
    }

    /// The lowest mode's frequency at rest (Hz).
    #[cfg(test)]
    pub fn fundamental(&self) -> f32 {
        if self.used == 0 {
            0.0
        } else {
            self.bank.freq(0)
        }
    }
}
