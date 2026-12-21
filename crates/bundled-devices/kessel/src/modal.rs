//! The modal bank (concept §4.1): complex one-pole resonators in groups of eight lanes. A group's
//! state stays in registers for a whole block (group-major loop), which the compiler vectorizes.
//!
//! - **Culling:** modes at or above 0.45 × the sample rate get no input and no output weight (the
//!   bank is sorted by frequency, so they are the last ones).
//! - **Sleep:** a group whose state and input stay below the floor (−120 dB) over a cell of the
//!   control grid ([`crate::grid`]) is cleared at the cell's end and skipped from the first input
//!   frame that reaches it again; [`ModalBank::idle`] is true when every group sleeps.
//! - **Parameters** change at a strike (the objects latch them), so the coefficient update in
//!   [`ModalBank::commit`] costs nothing while the bank rings, except the pitch drop
//!   ([`ModalBank::set_fscale`]).

use crate::grid::Span;

/// Lanes per group.
pub const LANES: usize = 8;
/// One value per lane.
pub type Lane = [f32; LANES];
/// The most frames one call of [`ModalBank::process`] takes.
pub const MAX_BLOCK: usize = 64;

const ZERO: Lane = [0.0; LANES];

/// −120 dB.
const FLOOR: f32 = 1e-6;

pub fn mode_in_band(freq: f32, fs: f32) -> bool {
    freq > 10.0 && freq < 0.45 * fs
}

fn peak_lane(frame: &Lane) -> f32 {
    frame.iter().map(|sample| sample.abs()).fold(0.0, f32::max)
}

/// An additional input whose strike position supplies a weight for each mode.
#[derive(Clone, Copy)]
pub struct WeightedInput<'a> {
    pub samples: &'a [f32],
    pub weights: &'a [Lane],
}

/// A bank of up to `capacity` modes.
pub struct ModalBank {
    groups: usize,
    re: Vec<Lane>,
    im: Vec<Lane>,
    cr: Vec<Lane>,
    ci: Vec<Lane>,
    freq: Vec<Lane>,
    t60: Vec<Lane>,
    inw: Vec<Lane>,
    outw: Vec<Lane>,
    active: Vec<bool>,
    inmax: Vec<f32>,
    fs: f32,
    fscale: f32,
    acc: Vec<Lane>,
    /// The weighted input peak in the current cell so far, per group.
    cell_in: Vec<f32>,
}

impl ModalBank {
    /// A silent bank for `capacity` modes at rate `fs` (non-RT: allocates).
    pub fn new(capacity: usize, fs: f32) -> Self {
        let groups = capacity.div_ceil(LANES).max(1);
        ModalBank {
            groups,
            re: vec![ZERO; groups],
            im: vec![ZERO; groups],
            cr: vec![ZERO; groups],
            ci: vec![ZERO; groups],
            freq: vec![[100.0; LANES]; groups],
            t60: vec![[0.1; LANES]; groups],
            inw: vec![ZERO; groups],
            outw: vec![ZERO; groups],
            active: vec![false; groups],
            inmax: vec![0.0; groups],
            fs,
            fscale: 1.0,
            acc: vec![ZERO; MAX_BLOCK],
            cell_in: vec![0.0; groups],
        }
    }

    /// The number of modes the bank holds.
    pub fn capacity(&self) -> usize {
        self.groups * LANES
    }

    /// Mode `k`: frequency (Hz), T60 (s), input and output weight. Takes effect at
    /// [`ModalBank::commit`]. A mode with both weights 0 is unused.
    pub fn set_mode(&mut self, k: usize, f: f32, t60: f32, inw: f32, outw: f32) {
        let (g, l) = (k / LANES, k % LANES);
        self.freq[g][l] = f;
        self.t60[g][l] = t60;
        self.inw[g][l] = inw;
        self.outw[g][l] = outw;
    }

    /// Sets the culled input weights for a different strike position, keeping coefficients and state.
    pub fn set_input_weights(&mut self, weights: &[Lane]) {
        self.inw.copy_from_slice(weights);
        self.update_input_peaks();
    }

    fn update_input_peaks(&mut self) {
        for (peak, weights) in self.inmax.iter_mut().zip(&self.inw) {
            *peak = weights.iter().fold(0.0f32, |a, &x| a.max(x.abs()));
        }
    }

    pub fn inw(&self, k: usize) -> f32 {
        self.inw[k / LANES][k % LANES]
    }

    pub fn freq(&self, k: usize) -> f32 {
        self.freq[k / LANES][k % LANES]
    }

    /// Sets the T60 of mode `k` (s); takes effect at [`ModalBank::commit`].
    pub fn set_t60(&mut self, k: usize, t60: f32) {
        self.t60[k / LANES][k % LANES] = t60;
    }

    /// [`ModalBank::commit`] with a new common frequency factor (one coefficient pass).
    pub fn commit_scaled(&mut self, s: f32) {
        self.fscale = s;
        self.commit();
    }

    /// Recomputes the coefficients from the modes, culls those at or above 0.45 fs.
    pub fn commit(&mut self) {
        for g in 0..self.groups {
            for l in 0..LANES {
                if !mode_in_band(self.freq[g][l], self.fs) {
                    self.inw[g][l] = 0.0;
                    self.outw[g][l] = 0.0;
                }
            }
        }
        self.update_input_peaks();
        let s = self.fscale;
        self.set_fscale(s);
    }

    /// A common frequency factor for every mode (the pitch drop), keeping the state.
    pub fn set_fscale(&mut self, s: f32) {
        self.fscale = s;
        let w0 = 2.0 * std::f32::consts::PI / self.fs;
        for g in 0..self.groups {
            for l in 0..LANES {
                let w = (w0 * self.freq[g][l] * s).min(3.1);
                let r = crate::filter::t60_coef(self.t60[g][l].max(1e-3), self.fs);
                let (sn, cs) = w.sin_cos();
                self.cr[g][l] = r * cs;
                self.ci[g][l] = r * sn;
            }
        }
    }

    pub fn fscale(&self) -> f32 {
        self.fscale
    }

    /// Sum of the squared state magnitudes of the first `k` modes.
    pub fn energy(&self, k: usize) -> f32 {
        let mut e = 0.0;
        for i in 0..k.min(self.capacity()) {
            let (g, l) = (i / LANES, i % LANES);
            e += self.re[g][l] * self.re[g][l] + self.im[g][l] * self.im[g][l];
        }
        e
    }

    /// Every group sleeps.
    pub fn idle(&self) -> bool {
        !self.active.iter().any(|&a| a)
    }

    /// Clears every mode's state.
    pub fn reset(&mut self) {
        self.re.fill(ZERO);
        self.im.fill(ZERO);
        self.active.fill(false);
        self.cell_in.fill(0.0);
    }

    /// Adds the bank's output for the frames of `span` (`input.len()`, at most [`MAX_BLOCK`]) to
    /// `out`. A sleeping group wakes at the first input frame that reaches it.
    pub fn process(&mut self, input: &[f32], out: &mut [f32], span: Span) {
        self.process_inputs(input, [], out, span);
    }

    /// Sums the drives of the primary and additional inputs into each resonator.
    pub fn process_inputs<const N: usize>(
        &mut self,
        input: &[f32],
        extra: [WeightedInput<'_>; N],
        out: &mut [f32],
        span: Span,
    ) {
        let len = input.len().min(MAX_BLOCK);
        let input = &input[..len];
        let inpk = input.iter().fold(0.0f32, |a, &x| a.max(x.abs()));
        let mut mixed = [ZERO; MAX_BLOCK];
        let acc = &mut self.acc[..len];
        acc.fill(ZERO);
        let mut any = false;
        for g in 0..self.groups {
            let (cr, ci, w, o) = (self.cr[g], self.ci[g], self.inw[g], self.outw[g]);
            let peak = if N == 0 {
                inpk * self.inmax[g]
            } else {
                for (frame, &sample) in mixed.iter_mut().zip(input) {
                    for l in 0..LANES {
                        frame[l] = w[l] * sample;
                    }
                }
                for source in extra {
                    let weights = source.weights[g];
                    for (frame, &sample) in mixed[..len].iter_mut().zip(source.samples) {
                        for l in 0..LANES {
                            frame[l] += weights[l] * sample;
                        }
                    }
                }
                mixed[..len].iter().map(peak_lane).fold(0.0, f32::max)
            };
            self.cell_in[g] = self.cell_in[g].max(peak);
            let from = if self.active[g] {
                0
            } else {
                if peak < FLOOR {
                    continue;
                }
                let first = if N == 0 {
                    input.iter().position(|x| x.abs() * self.inmax[g] >= FLOOR)
                } else {
                    mixed[..len]
                        .iter()
                        .position(|frame| peak_lane(frame) >= FLOOR)
                };
                match first {
                    Some(i) => i,
                    None => continue,
                }
            };
            self.active[g] = true;
            any = true;
            let mut re = self.re[g];
            let mut im = self.im[g];
            for (i, a) in acc.iter_mut().enumerate().skip(from) {
                for l in 0..LANES {
                    let drive = if N == 0 { w[l] * input[i] } else { mixed[i][l] };
                    let r = cr[l] * re[l] - ci[l] * im[l] + drive;
                    let m = ci[l] * re[l] + cr[l] * im[l];
                    re[l] = r;
                    im[l] = m;
                    a[l] += o[l] * m;
                }
            }
            if span.last {
                let mut e = 0.0f32;
                for l in 0..LANES {
                    let m2 = (re[l] * re[l] + im[l] * im[l]) * o[l].abs().max(1e-3).powi(2);
                    e = e.max(m2);
                }
                if e < FLOOR * FLOOR && self.cell_in[g] < FLOOR {
                    re = ZERO;
                    im = ZERO;
                    self.active[g] = false;
                }
            }
            self.re[g] = re;
            self.im[g] = im;
        }
        if span.last {
            self.cell_in.fill(0.0);
        }
        if any {
            for (o, a) in out.iter_mut().zip(acc.iter()) {
                *o += (a[0] + a[4]) + (a[1] + a[5]) + (a[2] + a[6]) + (a[3] + a[7]);
            }
        }
    }

    /// Analytic RMS of the output right after a unit impulse (every mode, no decay).
    pub fn strike_rms(&self) -> f32 {
        let mut s = 0.0;
        for g in 0..self.groups {
            for l in 0..LANES {
                s += (self.inw[g][l] * self.outw[g][l]).powi(2) * 0.5;
            }
        }
        s.sqrt()
    }
}
