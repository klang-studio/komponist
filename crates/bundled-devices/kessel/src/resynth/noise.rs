//! The residual's band-pass noise bands.

use super::{BANDS, NB};
use crate::modal::LANES;

/// Band-pass noise bands in lanes of eight (two cascaded RBJ band-passes, Q 2.9, per band; an
/// xorshift generator per lane), so the compiler vectorizes the per-sample loop.
pub(super) struct NoiseBank {
    fs: f32,
    c: [Lane10; GROUPS],
    z: [[[f32; LANES]; 4]; GROUPS],
    s: [[u32; LANES]; GROUPS],
    /// Output variance per band for unit-variance input.
    pub(super) var: [f32; NB],
}

type Lane10 = [[f32; LANES]; 10];

/// Every lane's generator state at construction.
fn seeds() -> [[u32; LANES]; GROUPS] {
    std::array::from_fn(|g| {
        std::array::from_fn(|l| 2_654_435_761u32.wrapping_mul((g * LANES + l) as u32 + 17) | 1)
    })
}
const GROUPS: usize = NB.div_ceil(LANES);

impl NoiseBank {
    pub(super) fn new(fs: f32) -> Self {
        let mut n = NoiseBank {
            fs,
            c: [[[0.0; LANES]; 10]; GROUPS],
            z: [[[0.0; LANES]; 4]; GROUPS],
            s: seeds(),
            var: [1.0; NB],
        };
        n.retune(1.0);
        n
    }

    /// Band centres times `fscale` (RT-safe: the variances come from the filters' Gramian).
    pub(super) fn retune(&mut self, fscale: f32) {
        for (b, &fc) in BANDS.iter().enumerate() {
            let f = f64::from((fc * fscale).min(0.46 * self.fs));
            let w = 2.0 * std::f64::consts::PI * f / f64::from(self.fs);
            let (sn, cs) = w.sin_cos();
            let alpha = sn / (2.0 * 2.9);
            let a0 = 1.0 + alpha;
            let co = [
                alpha / a0,
                0.0,
                -alpha / a0,
                -2.0 * cs / a0,
                (1.0 - alpha) / a0,
            ];
            let (g, l) = (b / LANES, b % LANES);
            for k in 0..5 {
                self.c[g][k][l] = co[k] as f32;
                self.c[g][5 + k][l] = co[k] as f32;
            }
            self.var[b] = cascade_energy(co).max(1e-12) as f32;
        }
    }

    /// Clears the filters and restarts the generators where they started.
    pub(super) fn reset(&mut self) {
        self.z = [[[0.0; LANES]; 4]; GROUPS];
        self.s = seeds();
    }

    /// Adds the bands at `gains` to `out`; `flush` (at a cell's end) clears denormal states.
    pub(super) fn process(&mut self, gains: &[f32; NB], out: &mut [f32], flush: bool) {
        for g in 0..GROUPS {
            let mut gl = [0.0f32; LANES];
            let mut any = false;
            for (l, v) in gl.iter_mut().enumerate() {
                let b = g * LANES + l;
                if b < NB {
                    *v = gains[b];
                    any |= gains[b] > 0.0;
                }
            }
            if !any {
                continue;
            }
            let c = self.c[g];
            let mut z = self.z[g];
            let mut s = self.s[g];
            for o in out.iter_mut() {
                let mut acc = [0.0f32; LANES];
                for l in 0..LANES {
                    let mut x = s[l];
                    x ^= x << 13;
                    x ^= x >> 17;
                    x ^= x << 5;
                    s[l] = x;
                    let v = ((x >> 8) as f32 * (2.0 / 16_777_216.0) - 1.0) * gl[l];
                    let y1 = c[0][l] * v + z[0][l];
                    z[0][l] = c[1][l] * v - c[3][l] * y1 + z[1][l];
                    z[1][l] = c[2][l] * v - c[4][l] * y1;
                    let y2 = c[5][l] * y1 + z[2][l];
                    z[2][l] = c[6][l] * y1 - c[8][l] * y2 + z[3][l];
                    z[3][l] = c[7][l] * y1 - c[9][l] * y2;
                    acc[l] = y2;
                }
                *o += (acc[0] + acc[4]) + (acc[1] + acc[5]) + (acc[2] + acc[6]) + (acc[3] + acc[7]);
            }
            if flush {
                for v in z.iter_mut().flatten() {
                    if v.abs() < 1e-20 {
                        *v = 0.0;
                    }
                }
            }
            self.z[g] = z;
            self.s[g] = s;
        }
    }
}

/// Impulse-response energy of two cascaded identical biquads `[b0, b1, b2, a1, a2]`: the output
/// variance for unit-variance white noise, from the controllability Gramian of the 4-state system
/// (squared doubling, no allocation).
fn cascade_energy(co: [f64; 5]) -> f64 {
    type M = [[f64; 4]; 4];
    let [b0, b1, b2, a1, a2] = co;
    let (p, q) = (b1 - a1 * b0, b2 - a2 * b0);
    // State [z0, z1, w0, w1] of two transposed direct-form II sections; y1 = b0 u + z0 feeds the
    // second, whose output is y2 = b0 y1 + w0.
    let a: M = [
        [-a1, 1.0, 0.0, 0.0],
        [-a2, 0.0, 0.0, 0.0],
        [p, 0.0, -a1, 1.0],
        [q, 0.0, -a2, 0.0],
    ];
    let b = [p, q, p * b0, q * b0];
    let c = [b0, 0.0, 1.0, 0.0];
    let d = b0 * b0;
    let mul = |x: &M, y: &M| -> M {
        std::array::from_fn(|i| std::array::from_fn(|j| (0..4).map(|k| x[i][k] * y[k][j]).sum()))
    };
    let tr = |x: &M| -> M { std::array::from_fn(|i| std::array::from_fn(|j| x[j][i])) };
    let mut gram: M = std::array::from_fn(|i| std::array::from_fn(|j| b[i] * b[j]));
    let mut pow = a;
    for _ in 0..40 {
        let add = mul(&mul(&pow, &gram), &tr(&pow));
        for (r, ar) in gram.iter_mut().zip(&add) {
            for (v, av) in r.iter_mut().zip(ar) {
                *v += av;
            }
        }
        pow = mul(&pow, &pow);
        if pow.iter().flatten().all(|v| v.abs() < 1e-15) {
            break;
        }
    }
    let cpc: f64 = (0..4)
        .map(|i| (0..4).map(|j| c[i] * gram[i][j] * c[j]).sum::<f64>())
        .sum();
    d * d + cpc
}

#[cfg(test)]
mod unit {
    use super::*;

    #[test]
    fn the_gramian_matches_the_impulse_response_energy() {
        for (f, fs) in [(125.0, 48_000.0), (2000.0, 44_100.0), (16_000.0, 96_000.0)] {
            let w = 2.0 * std::f64::consts::PI * f / fs;
            let (sn, cs) = w.sin_cos();
            let alpha = sn / (2.0 * 2.9);
            let a0 = 1.0 + alpha;
            let co = [
                alpha / a0,
                0.0,
                -alpha / a0,
                -2.0 * cs / a0,
                (1.0 - alpha) / a0,
            ];
            let (mut z, mut e) = ([0.0f64; 4], 0.0f64);
            for n in 0..200_000 {
                let x = if n == 0 { 1.0 } else { 0.0 };
                let y1 = co[0] * x + z[0];
                z[0] = co[1] * x - co[3] * y1 + z[1];
                z[1] = co[2] * x - co[4] * y1;
                let y2 = co[0] * y1 + z[2];
                z[2] = co[1] * y1 - co[3] * y2 + z[3];
                z[3] = co[2] * y1 - co[4] * y2;
                e += y2 * y2;
            }
            let g = cascade_energy(co);
            assert!((g / e - 1.0).abs() < 1e-6, "{f} Hz: {g} vs {e}");
        }
    }
}
