//! Filters, fractional delays and partitioned body convolution.
pub const FS: f32 = 48_000.0;
pub const PI: f32 = std::f32::consts::PI;
pub const TAU: f32 = std::f32::consts::TAU;

#[derive(Clone)]
pub struct Rng(pub u32);
impl Rng {
    pub fn new(seed: u32) -> Self {
        Rng(seed.wrapping_mul(2_654_435_761).max(1))
    }
    #[inline]
    pub fn next_u32(&mut self) -> u32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        x
    }
    /// Uniform in [-1, 1).
    #[inline]
    pub fn bi(&mut self) -> f32 {
        (self.next_u32() as f32 / 2_147_483_648.0) - 1.0
    }
    /// Uniform in [0, 1).
    #[inline]
    pub fn uni(&mut self) -> f32 {
        self.next_u32() as f32 / 4_294_967_296.0
    }
    /// Approximately normal (sum of four uniforms), unit variance.
    #[inline]
    pub fn gauss(&mut self) -> f32 {
        (self.bi() + self.bi() + self.bi() + self.bi()) * 0.866
    }
}
pub fn midi_hz(n: f32, a4: f32) -> f32 {
    a4 * 2f32.powf((n - 69.0) / 12.0)
}
pub fn smoothing(t: f32, rate: f32) -> f32 {
    1.0 - (-1.0 / (t.max(1e-6) * rate)).exp()
}
/// RBJ biquad, transposed direct form II.
#[derive(Clone, Default)]
pub struct Biquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1: f32,
    z2: f32,
}
pub enum Kind {
    Hp,

    Peak(f32),
    LowShelf(f32),
    HighShelf(f32),
}
impl Biquad {
    pub fn reset(&mut self) {
        self.z1 = 0.;
        self.z2 = 0.;
    }

    pub fn new(kind: Kind, f: f32, q: f32) -> Self {
        let mut b = Biquad::default();
        b.set(kind, f, q);
        b
    }
    pub fn set(&mut self, kind: Kind, f: f32, q: f32) {
        let w = TAU * f.clamp(5.0, 0.49 * FS) / FS;
        let (s, c) = w.sin_cos();
        let al = s / (2.0 * q);
        let (b0, b1, b2, a0, a1, a2) = match kind {
            Kind::Hp => (
                (1.0 + c) / 2.0,
                -(1.0 + c),
                (1.0 + c) / 2.0,
                1.0 + al,
                -2.0 * c,
                1.0 - al,
            ),
            Kind::Peak(g) => {
                let a = 10f32.powf(g / 40.0);
                (
                    1.0 + al * a,
                    -2.0 * c,
                    1.0 - al * a,
                    1.0 + al / a,
                    -2.0 * c,
                    1.0 - al / a,
                )
            }
            Kind::LowShelf(g) | Kind::HighShelf(g) => {
                let a = 10f32.powf(g / 40.0);
                let sq = 2.0 * a.sqrt() * al;
                if matches!(kind, Kind::LowShelf(_)) {
                    (
                        a * ((a + 1.0) - (a - 1.0) * c + sq),
                        2.0 * a * ((a - 1.0) - (a + 1.0) * c),
                        a * ((a + 1.0) - (a - 1.0) * c - sq),
                        (a + 1.0) + (a - 1.0) * c + sq,
                        -2.0 * ((a - 1.0) + (a + 1.0) * c),
                        (a + 1.0) + (a - 1.0) * c - sq,
                    )
                } else {
                    (
                        a * ((a + 1.0) + (a - 1.0) * c + sq),
                        -2.0 * a * ((a - 1.0) + (a + 1.0) * c),
                        a * ((a + 1.0) + (a - 1.0) * c - sq),
                        (a + 1.0) - (a - 1.0) * c + sq,
                        2.0 * ((a - 1.0) - (a + 1.0) * c),
                        (a + 1.0) - (a - 1.0) * c - sq,
                    )
                }
            }
        };
        self.b0 = b0 / a0;
        self.b1 = b1 / a0;
        self.b2 = b2 / a0;
        self.a1 = a1 / a0;
        self.a2 = a2 / a0;
    }
    #[inline]
    pub fn tick(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.z1;
        self.z1 = self.b1 * x - self.a1 * y + self.z2;
        self.z2 = self.b2 * x - self.a2 * y;
        y
    }
}

/// Power-of-two ring buffer with fractional reads (cubic Lagrange).
#[derive(Clone)]
pub struct Delay {
    buf: Vec<f32>,
    mask: usize,
    w: usize,
}
impl Delay {
    pub fn reset(&mut self) {
        self.buf.fill(0.);
        self.w = 0;
    }

    pub fn new(max: usize) -> Self {
        let n = (max + 4).next_power_of_two();
        Delay {
            buf: vec![0.0; n],
            mask: n - 1,
            w: 0,
        }
    }
    #[inline]
    pub fn push(&mut self, x: f32) {
        self.w = (self.w + 1) & self.mask;
        self.buf[self.w] = x;
    }
    /// Value written `d` samples ago (d ≥ 1 after push gives the previous one; d = 0 is the newest).
    #[inline]
    pub fn at(&self, d: usize) -> f32 {
        self.buf[(self.w.wrapping_sub(d)) & self.mask]
    }
}
pub fn fft(re: &mut [f64], im: &mut [f64]) {
    let n = re.len();
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let ang = -2.0 * std::f64::consts::PI / len as f64;
        let (wr, wi) = (ang.cos(), ang.sin());
        for i in (0..n).step_by(len) {
            let (mut cr, mut ci) = (1.0, 0.0);
            for k in 0..len / 2 {
                let (ar, ai) = (re[i + k], im[i + k]);
                let (br, bi) = (re[i + k + len / 2], im[i + k + len / 2]);
                let tr = br * cr - bi * ci;
                let ti = br * ci + bi * cr;
                re[i + k] = ar + tr;
                im[i + k] = ai + ti;
                re[i + k + len / 2] = ar - tr;
                im[i + k + len / 2] = ai - ti;
                let ncr = cr * wr - ci * wi;
                ci = cr * wi + ci * wr;
                cr = ncr;
            }
        }
        len <<= 1;
    }
}
/// Waveguide delay line with read-before-push semantics: `read(d)` returns the value pushed `d` samples ago
/// (d = 1 is the last pushed value), cubic Lagrange for fractional d. Valid for d ≥ 2.
#[derive(Default)]
pub struct DelayLine<const N: usize> {
    buf: Vec<[f32; N]>,
    mask: usize,
    w: usize,
}
impl<const N: usize> DelayLine<N> {
    pub fn cleared(&mut self) -> Self {
        self.buf.fill([0.; N]);
        self.w = 0;
        std::mem::take(self)
    }

    pub fn new(max: usize) -> Self {
        let n = (max + 8).next_power_of_two();
        Self {
            buf: vec![[0.0; N]; n + 3],
            mask: n - 1,
            w: 0,
        }
    }
    #[inline]
    pub fn write(&mut self, x: [f32; N]) {
        self.w = (self.w + 1) & self.mask;
        self.buf[self.w] = x;
        // Mirror the first three values so every cubic read is contiguous.
        if self.w < 3 {
            self.buf[self.mask + 1 + self.w] = x;
        }
    }
    #[inline]
    pub fn interpolate(&self, tap: CubicTap) -> [f32; N] {
        let start = self.w.wrapping_sub(tap.offset + 1) & self.mask;
        let y = &self.buf[start..start + 4];
        let [a, b, c, d] = tap.weights;
        std::array::from_fn(|i| a * y[3][i] + b * y[2][i] + c * y[1][i] + d * y[0][i])
    }
}

pub type WgDelay = DelayLine<1>;
impl DelayLine<1> {
    #[inline]
    pub fn push(&mut self, x: f32) {
        self.write([x]);
    }
    #[inline]
    pub fn sample(&self, tap: CubicTap) -> f32 {
        self.interpolate(tap)[0]
    }
    #[cfg(test)]
    fn at(&self, d: usize) -> f32 {
        // d = 1 → last pushed
        self.buf[(self.w + 1).wrapping_sub(d) & self.mask][0]
    }
    #[inline]
    pub fn read(&self, d: f32) -> f32 {
        self.sample(CubicTap::new(d))
    }
}

/// Coefficients stay fixed between delay-length updates.
#[derive(Clone, Copy)]
pub struct CubicTap {
    offset: usize,
    weights: [f32; 4],
}
impl CubicTap {
    #[inline]
    pub fn new(d: f32) -> Self {
        let d = d.max(2.0);
        let i = d.floor();
        let f = d - i;
        let i = i as usize;
        let c0 = -f * (f - 1.0) * (f - 2.0) * (1.0 / 6.0);
        let c1 = (f + 1.0) * (f - 1.0) * (f - 2.0) * 0.5;
        let c2 = -(f + 1.0) * f * (f - 2.0) * 0.5;
        let c3 = (f + 1.0) * f * (f - 1.0) * (1.0 / 6.0);
        Self {
            offset: i,
            weights: [c0, c1, c2, c3],
        }
    }
}

/// Phase delay (samples) at f of the loss filter y = g((1−p) x + p y₋₁) at rate fs.
pub fn lossfilt_phase_delay(p: f32, f: f32, fs: f32) -> f32 {
    let w = TAU * f / fs;
    (p * w.sin()).atan2(1.0 - p * w.cos()) / w
}

/// Phase delay (samples) at f of a first-order allpass (a + z⁻¹)/(1 + a z⁻¹) at rate fs.
pub fn allpass1_phase_delay(a: f32, f: f32, fs: f32) -> f32 {
    let w = (TAU * f / fs) as f64;
    let a = a as f64;
    // numerator a + e^{-jw}, denominator 1 + a e^{-jw}
    let (nr, ni) = (a + w.cos(), -w.sin());
    let (dr, di) = (1.0 + a * w.cos(), -a * w.sin());
    let ph = ni.atan2(nr) - di.atan2(dr);
    let mut ph = -ph;
    while ph < 0.0 {
        ph += 2.0 * std::f64::consts::PI;
    }
    (ph / w) as f32
}

/// 2× decimator: 31-tap windowed-sinc half-band low-pass, evaluated once per output sample.
pub struct Halfband {
    h: [f32; 31],
    x: [f32; 64],
    i: usize,
}
impl Halfband {
    pub fn reset(&mut self) {
        self.x.fill(0.);
        self.i = 0;
    }
    pub fn new() -> Self {
        let mut h = [0f32; 31];
        let m = 15.0f64;
        let mut s = 0.0;
        for (k, tap) in h.iter_mut().enumerate() {
            let n = k as f64 - m;
            let sinc = if n == 0.0 {
                0.5
            } else {
                (0.5 * std::f64::consts::PI * n).sin() / (std::f64::consts::PI * n)
            };
            // Blackman window
            let t = k as f64 / 30.0 * 2.0 * std::f64::consts::PI;
            let w = 0.42 - 0.5 * t.cos() + 0.08 * (2.0 * t).cos();
            *tap = (sinc * w) as f32;
            s += sinc * w;
        }
        for v in h.iter_mut() {
            *v /= s as f32;
        }
        Halfband {
            h,
            x: [0.0; 64],
            i: 0,
        }
    }
    /// Push two input samples (at 2×), return one output sample.
    #[inline]
    pub fn tick(&mut self, a: f32, b: f32) -> f32 {
        self.x[self.i & 63] = a;
        self.x[(self.i + 1) & 63] = b;
        self.i = (self.i + 2) & 63;
        let mut y = 0.0;
        let last = self.i.wrapping_sub(1);
        // even taps from the centre: only odd offsets from the centre are non-zero, plus the centre
        y += self.h[15] * self.x[last.wrapping_sub(15) & 63];
        let mut k = 1;
        while k < 16 {
            y += self.h[15 - k]
                * (self.x[last.wrapping_sub(15 - k) & 63] + self.x[last.wrapping_sub(15 + k) & 63]);
            k += 2;
        }
        y
    }
}

/// Complex radix-2 FFT in f32 with precomputed twiddles and bit reversal.
pub struct Fft32 {
    n: usize,
    rev: Vec<usize>,
    tw: Vec<(f32, f32)>,
}
impl Fft32 {
    pub fn new(n: usize) -> Self {
        let bits = n.trailing_zeros();
        let rev = (0..n)
            .map(|i| i.reverse_bits() >> (usize::BITS - bits))
            .collect();
        let tw = (0..n / 2)
            .map(|k| {
                let a = -2.0 * std::f64::consts::PI * k as f64 / n as f64;
                (a.cos() as f32, a.sin() as f32)
            })
            .collect();
        Fft32 { n, rev, tw }
    }
    #[inline]
    fn stage(&self, re: &mut [f32], im: &mut [f32], inv: bool, n: usize, len: usize) {
        let step = n / len;
        for i in (0..n).step_by(len) {
            for k in 0..len / 2 {
                let (wr, mut wi) = self.tw[k * step];
                if inv {
                    wi = -wi;
                }
                let (br, bi) = (re[i + k + len / 2], im[i + k + len / 2]);
                let tr = br * wr - bi * wi;
                let ti = br * wi + bi * wr;
                let (ar, ai) = (re[i + k], im[i + k]);
                re[i + k] = ar + tr;
                im[i + k] = ai + ti;
                re[i + k + len / 2] = ar - tr;
                im[i + k + len / 2] = ai - ti;
            }
        }
    }
    /// In place; `inv` conjugates the twiddles (no 1/n scaling).
    pub fn run(&self, re: &mut [f32], im: &mut [f32], inv: bool) {
        let n = self.n;
        for (i, &j) in self.rev.iter().enumerate() {
            if i < j {
                re.swap(i, j);
                im.swap(i, j);
            }
        }
        // Expose the fixed stage sizes of the 64-frame body convolution to LLVM.
        if n == 128 {
            self.stage(re, im, inv, 128, 2);
            self.stage(re, im, inv, 128, 4);
            self.stage(re, im, inv, 128, 8);
            self.stage(re, im, inv, 128, 16);
            self.stage(re, im, inv, 128, 32);
            self.stage(re, im, inv, 128, 64);
            self.stage(re, im, inv, 128, 128);
            return;
        }
        let mut len = 2;
        while len <= n {
            self.stage(re, im, inv, n, len);
            len <<= 1;
        }
    }
}

/// Uniformly partitioned overlap-save convolution (block B, FFT 2B, complex FFT on real data), mono in, two
/// impulse responses out (stereo). Latency B samples. Allocation only in `new`.
pub struct PartConv {
    b: usize,
    parts: usize,
    fft: Fft32,
    h: [Vec<(Vec<f32>, Vec<f32>)>; 2],
    fdl: Vec<(Vec<f32>, Vec<f32>)>,
    head: usize,
    inbuf: Vec<f32>,
    prev: Vec<f32>,
    out: [Vec<f32>; 2],
    pos: usize,
    re: Vec<f32>,
    im: Vec<f32>,
    acc: [(Vec<f32>, Vec<f32>); 2],
    pub active: bool,
    quiet: usize,
}
impl PartConv {
    pub fn reset(&mut self) {
        self.pos = 0;
        self.head = 0;
        self.quiet = 0;
        self.active = false;
        self.prev.fill(0.);
        for channel in &mut self.out {
            channel.fill(0.);
        }
        for (re, im) in &mut self.fdl {
            re.fill(0.);
            im.fill(0.);
        }
    }

    pub fn new(b: usize, irs: [&[f32]; 2]) -> Self {
        let n = 2 * b;
        let fft = Fft32::new(n);
        let parts = irs[0].len().max(irs[1].len()).div_ceil(b).max(1);
        let mk = |ir: &[f32]| -> Vec<(Vec<f32>, Vec<f32>)> {
            (0..parts)
                .map(|p| {
                    let mut re = vec![0f32; n];
                    let mut im = vec![0f32; n];
                    for (k, sample) in re.iter_mut().take(b).enumerate() {
                        *sample = ir.get(p * b + k).copied().unwrap_or(0.0);
                    }
                    fft.run(&mut re, &mut im, false);
                    (re, im)
                })
                .collect()
        };
        let h = [mk(irs[0]), mk(irs[1])];
        PartConv {
            b,
            parts,
            h,
            fdl: (0..parts).map(|_| (vec![0f32; n], vec![0f32; n])).collect(),
            head: 0,
            inbuf: vec![0.0; b],
            prev: vec![0.0; b],
            out: [vec![0.0; b], vec![0.0; b]],
            pos: 0,
            re: vec![0.0; n],
            im: vec![0.0; n],
            acc: [(vec![0.0; n], vec![0.0; n]), (vec![0.0; n], vec![0.0; n])],
            fft,
            active: false,
            quiet: 0,
        }
    }
    #[inline]
    pub fn tick(&mut self, x: f32) -> [f32; 2] {
        let o = [self.out[0][self.pos], self.out[1][self.pos]];
        self.inbuf[self.pos] = x;
        self.pos += 1;
        if self.pos == self.b {
            self.pos = 0;
            self.block();
        }
        o
    }
    fn block(&mut self) {
        let b = self.b;
        let n = 2 * b;
        let e: f32 = self.inbuf.iter().map(|v| v * v).sum();
        if e < 1e-18 {
            self.quiet += 1;
        } else {
            self.quiet = 0;
            self.active = true;
        }
        if self.active && self.quiet > self.parts + 1 {
            // input and tail silent: sleep
            self.active = false;
            for f in self.fdl.iter_mut() {
                f.0.iter_mut().for_each(|v| *v = 0.0);
                f.1.iter_mut().for_each(|v| *v = 0.0);
            }
        }
        if !self.active {
            self.prev.copy_from_slice(&self.inbuf);
            self.out[0].iter_mut().for_each(|v| *v = 0.0);
            self.out[1].iter_mut().for_each(|v| *v = 0.0);
            return;
        }
        self.re[..b].copy_from_slice(&self.prev);
        self.re[b..].copy_from_slice(&self.inbuf);
        self.im.iter_mut().for_each(|v| *v = 0.0);
        self.prev.copy_from_slice(&self.inbuf);
        self.fft.run(&mut self.re, &mut self.im, false);
        self.head = (self.head + self.parts - 1) % self.parts;
        // real input: only bins 0..=b are needed (Hermitian symmetry)
        self.fdl[self.head].0[..=b].copy_from_slice(&self.re[..=b]);
        self.fdl[self.head].1[..=b].copy_from_slice(&self.im[..=b]);
        for c in 0..2 {
            let (ar, ai) = &mut self.acc[c];
            ar[..=b].iter_mut().for_each(|v| *v = 0.0);
            ai[..=b].iter_mut().for_each(|v| *v = 0.0);
            for p in 0..self.parts {
                let (xr, xi) = &self.fdl[(self.head + p) % self.parts];
                let (hr, hi) = &self.h[c][p];
                let (xr, xi, hr, hi) = (&xr[..=b], &xi[..=b], &hr[..=b], &hi[..=b]);
                let (ar, ai) = (&mut ar[..=b], &mut ai[..=b]);
                for k in 0..=b {
                    ar[k] += xr[k] * hr[k] - xi[k] * hi[k];
                    ai[k] += xr[k] * hi[k] + xi[k] * hr[k];
                }
            }
        }
        // both channels through one inverse FFT: Z = Y_L + j Y_R, so IFFT(Z) = y_L + j y_R
        let (lr, li) = (&self.acc[0].0, &self.acc[0].1);
        let (rr, ri) = (&self.acc[1].0, &self.acc[1].1);
        for k in 0..=b {
            self.re[k] = lr[k] - ri[k];
            self.im[k] = li[k] + rr[k];
        }
        for k in b + 1..n {
            let q = n - k;
            // Y_L[k] = conj(Y_L[q]), Y_R[k] = conj(Y_R[q])
            self.re[k] = lr[q] + ri[q];
            self.im[k] = -li[q] + rr[q];
        }
        self.fft.run(&mut self.re, &mut self.im, true);
        let s = 1.0 / n as f32;
        for k in 0..b {
            self.out[0][k] = self.re[b + k] * s;
            self.out[1][k] = self.im[b + k] * s;
        }
    }
}

#[test]
fn prepared_taps_match_direct_reads_across_wraps() {
    fn direct(line: &WgDelay, d: f32) -> f32 {
        let d = d.max(2.0);
        let i = d.floor();
        let f = d - i;
        let i = i as usize;
        let y0 = line.at(i - 1);
        let y1 = line.at(i);
        let y2 = line.at(i + 1);
        let y3 = line.at(i + 2);
        let c0 = -f * (f - 1.0) * (f - 2.0) * (1.0 / 6.0);
        let c1 = (f + 1.0) * (f - 1.0) * (f - 2.0) * 0.5;
        let c2 = -(f + 1.0) * f * (f - 2.0) * 0.5;
        let c3 = (f + 1.0) * f * (f - 1.0) * (1.0 / 6.0);
        c0 * y0 + c1 * y1 + c2 * y2 + c3 * y3
    }
    let mut line = WgDelay::new(20);
    for n in 0..130 {
        line.push((n as f32 * 0.13).cos());
        for d in [1.1, 2., 2.4, 7.91, 18.25] {
            assert_eq!(
                line.sample(CubicTap::new(d)).to_bits(),
                direct(&line, d).to_bits()
            );
        }
    }
}

#[test]
fn bridge_delays_match_two_independent_rings() {
    let mut bridge = DelayLine::<2>::new(20);
    let mut left = WgDelay::new(20);
    let mut right = WgDelay::new(20);
    let mut rng = Rng::new(543);
    for _ in 0..257 {
        let (a, b) = (rng.bi(), rng.bi());
        bridge.write([a, b]);
        left.push(a);
        right.push(b);
        for d in [2., 2.001, 7.99, 17.33, 20.] {
            assert_eq!(
                bridge.interpolate(CubicTap::new(d)).map(f32::to_bits),
                [left.read(d), right.read(d)].map(f32::to_bits)
            );
        }
    }
}

#[test]
fn convolution_matches_direct_impulse_at_both_block_sizes() {
    for size in [32, 64] {
        let mut rng = Rng::new(872);
        let ir: Vec<_> = (0..179).map(|_| rng.bi()).collect();
        let mut c = PartConv::new(size, [&ir, &ir]);
        for i in 0..(size * 3 + ir.len()) {
            let frame = c.tick(if i == 0 { 1. } else { 0. });
            let expected = if i < size {
                0.
            } else {
                ir.get(i - size).copied().unwrap_or(0.)
            };
            assert!(frame.into_iter().all(|v| (v - expected).abs() < 2e-6));
        }
    }
}
