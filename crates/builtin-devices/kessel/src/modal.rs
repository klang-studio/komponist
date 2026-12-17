//! The modal bank (concept §4.1): complex one-pole resonators in groups of eight lanes. A group's
//! state stays in registers for a whole block (group-major loop), which the compiler vectorizes.
//!
//! - **Culling:** modes at or above 0.45 × the sample rate get no input and no output weight (the
//!   bank is sorted by frequency, so they are the last ones).
//! - **Sleep:** a group whose state and input stay below the floor (−120 dB) is cleared and
//!   skipped until input reaches it again; [`ModalBank::idle`] is true when every group sleeps.
//! - **Parameters** change at a strike (the objects latch them), so the coefficient update in
//!   [`ModalBank::commit`] costs nothing while the bank rings, except the pitch drop
//!   ([`ModalBank::set_fscale`]).

/// Lanes per group.
pub const LANES: usize = 8;
/// One value per lane.
pub type Lane = [f32; LANES];
/// The most frames one call of [`ModalBank::process`] takes.
pub const MAX_BLOCK: usize = 64;

const ZERO: Lane = [0.0; LANES];
/// −120 dB.
const FLOOR: f32 = 1e-6;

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

    /// Sets the input weight of mode `k` (strike position) without touching the rest.
    pub fn set_inw(&mut self, k: usize, w: f32) {
        self.inw[k / LANES][k % LANES] = w;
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
        let limit = 0.45 * self.fs;
        for g in 0..self.groups {
            for l in 0..LANES {
                if self.freq[g][l] >= limit || self.freq[g][l] <= 10.0 {
                    self.inw[g][l] = 0.0;
                    self.outw[g][l] = 0.0;
                }
            }
            self.inmax[g] = self.inw[g].iter().fold(0.0f32, |a, &x| a.max(x.abs()));
        }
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
                let r = (-6.907_755 / (self.t60[g][l].max(1e-3) * self.fs)).exp();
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
    }

    /// Adds the bank's output for `input.len() ≤ MAX_BLOCK` frames to `out`.
    pub fn process(&mut self, input: &[f32], out: &mut [f32]) {
        let len = input.len().min(MAX_BLOCK);
        let inpk = input[..len].iter().fold(0.0f32, |a, &x| a.max(x.abs()));
        let acc = &mut self.acc[..len];
        acc.fill(ZERO);
        let mut any = false;
        for g in 0..self.groups {
            if !self.active[g] {
                if inpk * self.inmax[g] < FLOOR {
                    continue;
                }
                self.active[g] = true;
            }
            any = true;
            let (cr, ci, w, o) = (self.cr[g], self.ci[g], self.inw[g], self.outw[g]);
            let mut re = self.re[g];
            let mut im = self.im[g];
            for (a, &x) in acc.iter_mut().zip(&input[..len]) {
                for l in 0..LANES {
                    let r = cr[l] * re[l] - ci[l] * im[l] + w[l] * x;
                    let m = ci[l] * re[l] + cr[l] * im[l];
                    re[l] = r;
                    im[l] = m;
                    a[l] += o[l] * m;
                }
            }
            let mut e = 0.0f32;
            for l in 0..LANES {
                let m2 = (re[l] * re[l] + im[l] * im[l]) * o[l].abs().max(1e-3).powi(2);
                e = e.max(m2);
            }
            if e < FLOOR * FLOOR && inpk * self.inmax[g] < FLOOR {
                re = ZERO;
                im = ZERO;
                self.active[g] = false;
            }
            self.re[g] = re;
            self.im[g] = im;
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
