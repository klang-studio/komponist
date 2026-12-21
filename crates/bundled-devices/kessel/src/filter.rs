//! Small building blocks: random numbers, RBJ biquads, the Simper state-variable filter, a
//! one-pole smoother and level helpers. All allocation-free.

use klang_dsp::biquad::{Biquad as FilterState, BiquadCoefs};
use std::f64::consts::PI as PI64;

/// xorshift32: deterministic per object, so a project renders the same every time.
#[derive(Clone, Copy, Debug)]
pub struct Rng(klang_dsp::rng::Rng);

impl Rng {
    pub fn new(seed: u32) -> Self {
        Self(klang_dsp::rng::Rng::from_index(seed))
    }

    #[cfg(test)]
    pub fn next_u32(&mut self) -> u32 {
        self.0.next_u32()
    }

    #[inline]
    pub fn bi(&mut self) -> f32 {
        self.0.bipolar()
    }

    #[inline]
    pub fn uni(&mut self) -> f32 {
        self.0.unipolar()
    }

    /// Roughly Gaussian, unit variance.
    pub fn gauss(&mut self) -> f32 {
        (self.uni() + self.uni() + self.uni() + self.uni() - 2.0) * 1.732
    }
}

pub use komponist_device_core::dsp::amplitude_from_db as undb;

/// Per-sample multiplier that falls 60 dB in `t60` seconds at rate `fs`.
#[inline]
pub fn t60_coef(t60: f32, fs: f32) -> f32 {
    (-6.907_755 / (t60.max(1e-4) * fs)).exp()
}

/// `2^(st / 12)`.
#[inline]
pub fn semis(st: f32) -> f32 {
    (st * (std::f32::consts::LN_2 / 12.0)).exp()
}

/// Keep the double-precision design used for low-frequency resonances.
/// Only the normalized coefficients and the processing state are f32.
#[derive(Clone, Copy, Debug)]
pub struct Biquad {
    coefs: BiquadCoefs,
    state: FilterState,
}

impl Default for Biquad {
    fn default() -> Self {
        Self::raw([0.; 3], [0.; 2])
    }
}

impl Biquad {
    fn rbj(kind: u8, f: f32, q: f32, fs: f32, gain_db: f32) -> Self {
        let f = f64::from(f.clamp(5.0, 0.49 * fs));
        let w = 2.0 * PI64 * f / f64::from(fs);
        let (s, c) = w.sin_cos();
        let alpha = s / (2.0 * f64::from(q.max(0.05)));
        let a = 10f64.powf(f64::from(gain_db) / 40.0);
        let (b0, b1, b2, a0, a1, a2) = match kind {
            0 => (
                (1.0 - c) / 2.0,
                1.0 - c,
                (1.0 - c) / 2.0,
                1.0 + alpha,
                -2.0 * c,
                1.0 - alpha,
            ),
            1 => (
                (1.0 + c) / 2.0,
                -(1.0 + c),
                (1.0 + c) / 2.0,
                1.0 + alpha,
                -2.0 * c,
                1.0 - alpha,
            ),
            2 => (alpha, 0.0, -alpha, 1.0 + alpha, -2.0 * c, 1.0 - alpha),
            _ => {
                // High shelf.
                let sq = 2.0 * a.sqrt() * alpha;
                (
                    a * ((a + 1.0) + (a - 1.0) * c + sq),
                    -2.0 * a * ((a - 1.0) + (a + 1.0) * c),
                    a * ((a + 1.0) + (a - 1.0) * c - sq),
                    (a + 1.0) - (a - 1.0) * c + sq,
                    2.0 * ((a - 1.0) - (a + 1.0) * c),
                    (a + 1.0) - (a - 1.0) * c - sq,
                )
            }
        };
        Self::raw(
            [(b0 / a0) as f32, (b1 / a0) as f32, (b2 / a0) as f32],
            [(a1 / a0) as f32, (a2 / a0) as f32],
        )
    }

    /// From normalized numerator and denominator coefficients.
    pub fn raw([b0, b1, b2]: [f32; 3], [a1, a2]: [f32; 2]) -> Self {
        Self {
            coefs: BiquadCoefs { b0, b1, b2, a1, a2 },
            state: FilterState::default(),
        }
    }

    pub fn lowpass(f: f32, q: f32, fs: f32) -> Self {
        Self::rbj(0, f, q, fs, 0.0)
    }

    pub fn highpass(f: f32, q: f32, fs: f32) -> Self {
        Self::rbj(1, f, q, fs, 0.0)
    }

    /// Band-pass with 0 dB at the peak.
    pub fn bandpass(f: f32, q: f32, fs: f32) -> Self {
        Self::rbj(2, f, q, fs, 0.0)
    }

    pub fn high_shelf(f: f32, gain_db: f32, fs: f32) -> Self {
        Self::rbj(3, f, 0.707, fs, gain_db)
    }

    /// New coefficients, keeping the state (for parameter changes while ringing).
    pub fn retune(&mut self, other: Biquad) {
        self.coefs = other.coefs;
    }

    #[inline]
    pub fn run(&mut self, x: f32) -> f32 {
        self.state.tick(x, &self.coefs)
    }

    pub fn reset(&mut self) {
        self.state.reset();
    }

    pub fn flush(&mut self) {
        self.state.flush_denormals();
    }
}

/// Topology-preserving state-variable filter (Simper), stable under per-sample modulation.
#[derive(Clone, Copy, Default, Debug)]
pub struct Svf {
    ic1: f32,
    ic2: f32,
}

impl Svf {
    /// Returns (low, band, high); `g = tan(π f / fs)`, `k = 1 / Q`.
    #[inline]
    pub fn run(&mut self, x: f32, g: f32, k: f32) -> (f32, f32, f32) {
        let a1 = 1.0 / (1.0 + g * (g + k));
        let a2 = g * a1;
        let a3 = g * a2;
        let v3 = x - self.ic2;
        let v1 = a1 * self.ic1 + a2 * v3;
        let v2 = self.ic2 + a2 * self.ic1 + a3 * v3;
        self.ic1 = 2.0 * v1 - self.ic1;
        self.ic2 = 2.0 * v2 - self.ic2;
        (v2, v1, x - k * v1 - v2)
    }

    pub fn energy(&self) -> f32 {
        self.ic1 * self.ic1 + self.ic2 * self.ic2
    }

    pub fn reset(&mut self) {
        *self = Svf::default();
    }
}

/// `tan(π f / fs)` for [`Svf::run`].
#[inline]
pub fn svf_g(f: f32, fs: f32) -> f32 {
    (std::f32::consts::PI * f.clamp(1.0, 0.49 * fs) / fs).tan()
}

/// Halfband decimator by 2 for the 2× oversampled stages: a 31-tap windowed-sinc low-pass.
#[derive(Clone, Copy, Debug)]
pub struct Decim2 {
    buf: [f32; 32],
    pos: usize,
}

const DECIM_TAPS: usize = 31;

/// Half-band low-pass taps (cut-off at a quarter of the oversampled rate, Blackman window).
fn decim_taps() -> &'static [f32; DECIM_TAPS] {
    static TAPS: std::sync::OnceLock<[f32; DECIM_TAPS]> = std::sync::OnceLock::new();
    TAPS.get_or_init(|| {
        let mut t = [0.0f32; DECIM_TAPS];
        let m = (DECIM_TAPS - 1) as f64;
        let mut sum = 0.0;
        for (i, v) in t.iter_mut().enumerate() {
            let x = i as f64 - m / 2.0;
            let sinc = if x == 0.0 {
                0.5
            } else {
                (PI64 * x / 2.0).sin() / (PI64 * x)
            };
            let w = 0.42 - 0.5 * (2.0 * PI64 * i as f64 / m).cos()
                + 0.08 * (4.0 * PI64 * i as f64 / m).cos();
            *v = (sinc * w) as f32;
            sum += sinc * w;
        }
        for v in &mut t {
            *v /= sum as f32;
        }
        t
    })
}

impl Default for Decim2 {
    fn default() -> Self {
        Decim2 {
            buf: [0.0; 32],
            pos: 0,
        }
    }
}

impl Decim2 {
    /// Pushes two oversampled samples, returns one at the base rate.
    #[inline]
    pub fn push(&mut self, a: f32, b: f32) -> f32 {
        let taps = decim_taps();
        self.buf[self.pos] = a;
        self.pos = (self.pos + 1) & 31;
        self.buf[self.pos] = b;
        self.pos = (self.pos + 1) & 31;
        let mut s = 0.0;
        for (k, t) in taps.iter().enumerate() {
            s += t * self.buf[(self.pos + 31 - k) & 31];
        }
        s
    }

    /// The same halfband response with symmetric taps paired. Apart from the centre,
    /// odd taps are mathematically zero. Pairing changes the rounding of the sum.
    #[inline]
    pub(crate) fn push_symmetric(&mut self, a: f32, b: f32) -> f32 {
        let taps = decim_taps();
        self.buf[self.pos] = a;
        self.buf[(self.pos + 1) & 31] = b;
        self.pos = (self.pos + 2) & 31;
        let newest = self.pos + 31;
        let mut sum = taps[15] * self.buf[(newest - 15) & 31];
        for k in (0..15).step_by(2) {
            let outer = self.buf[(newest - k) & 31];
            let inner = self.buf[(newest - (30 - k)) & 31];
            sum += taps[k] * (outer + inner);
        }
        sum
    }

    pub fn reset(&mut self) {
        self.buf = [0.0; 32];
    }

    /// Makes sure the taps exist before the audio thread needs them (non-RT).
    pub fn prepare() {
        let _ = decim_taps();
    }
}
