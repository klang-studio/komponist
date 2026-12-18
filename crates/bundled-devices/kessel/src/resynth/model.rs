//! The model of one articulation, merged from its analysed layers (non-RT).

use super::analysis::Layer;
use super::{BANDS, BP_MS, ENERGY_T, Fit, LONG_T, NB, NBP, median};
use crate::filter::undb;

/// The model of one articulation: N partials with per-layer parameters, per-layer residual
/// envelopes and transients.
pub struct Model {
    pub(super) vels: Vec<f32>,
    pub(super) f: Vec<f32>,
    /// Per partial, per layer.
    pub(super) p: Vec<Vec<Fit>>,
    /// Per layer, per band: residual power at the breakpoints.
    pub(super) noise: Vec<Vec<[f32; NBP]>>,
    /// Per layer: the recorded transient at `src_fs` and its RMS.
    pub(super) trans: Vec<Vec<f32>>,
    pub(super) trans_rms: Vec<f32>,
    /// Per layer: the recording's energy over [`ENERGY_T`].
    pub(super) energy: Vec<f32>,
    pub(super) src_fs: f32,
    pub(super) fade: (f32, f32),
    pub(super) ramp_partials: bool,
    pub(super) glide: Vec<(f32, f32)>,
}

/// The layers' partials grouped by frequency: per group one fit (and its index in its layer)
/// per layer, or none.
struct Groups {
    fits: Vec<Vec<Option<Fit>>>,
    /// The frequency of each group's first partial.
    f: Vec<f32>,
    index: Vec<Vec<Option<usize>>>,
}

/// A partial kept for the model: frequency, a fit per layer, its score and its group.
type Kept = (f32, Vec<Fit>, f32, usize);

/// Interpolates `x` and `y` by `w` in the log domain (linearly where one is not positive).
pub(super) fn lerp_log(x: f32, y: f32, w: f32) -> f32 {
    if x <= 0.0 || y <= 0.0 {
        x * (1.0 - w) + y * w
    } else {
        (x.ln() * (1.0 - w) + y.ln() * w).exp()
    }
}

impl Model {
    /// Merges `layers` (sorted by velocity) and keeps the `n` partials with the most energy.
    pub fn new(layers: &[&Layer], n: usize) -> Model {
        let groups = Groups::of(layers);
        let mut filled = groups.filled(layers.len());
        filled.sort_by(|a, b| b.2.total_cmp(&a.2));
        filled.truncate(n);
        filled.sort_by(|a, b| a.0.total_cmp(&b.0));
        let f: Vec<f32> = filled.iter().map(|x| x.0).collect();
        let p: Vec<Vec<Fit>> = filled.iter().map(|x| x.1.clone()).collect();
        let kept: Vec<usize> = filled.iter().map(|x| x.3).collect();
        let noise = layers
            .iter()
            .enumerate()
            .map(|(li, l)| residual(l, li, &f, &p, &kept, &groups))
            .collect();
        let rms = |t: &[f32]| {
            (t.iter().map(|v| v * v).sum::<f32>() / t.len().max(1) as f32)
                .sqrt()
                .max(1e-9)
        };
        Model {
            vels: layers.iter().map(|l| l.vel).collect(),
            f,
            p,
            noise,
            trans: layers.iter().map(|l| l.transient.clone()).collect(),
            trans_rms: layers.iter().map(|l| rms(&l.transient)).collect(),
            energy: layers.iter().map(|l| l.energy.max(1e-20)).collect(),
            src_fs: layers[0].fs,
            fade: layers[0].fade,
            ramp_partials: layers[0].ramp_partials,
            glide: layers.iter().map(|l| l.glide).collect(),
        }
    }

    /// Stored size (f32 partials, envelopes and transients).
    #[cfg(test)]
    pub fn bytes(&self) -> usize {
        let f32s = size_of::<f32>();
        let nl = self.vels.len();
        self.f.len() * (1 + 4 * nl) * f32s
            + nl * NB * NBP * f32s
            + self.trans.iter().map(|t| t.len() * f32s).sum::<usize>()
    }

    /// The modelled energy over [`ENERGY_T`] of layers `i` and `j` mixed by `w` (partials and
    /// residual, as a strike interpolates them).
    pub(super) fn energy_at(&self, i: usize, j: usize, w: f32) -> f32 {
        let lerp = |x: f32, y: f32| lerp_log(x, y, w);
        let part = |a: f32, t60: f32| {
            let k = 2.0 * 6.9078 / t60.max(1e-3);
            0.5 * a * a * (1.0 - (-k * ENERGY_T).exp()) / k
        };
        let mut e = 0.0;
        for v in &self.p {
            let (a, b) = (v[i], v[j]);
            e += part(lerp(a.a_fast, b.a_fast), lerp(a.t60_fast, b.t60_fast));
            e += part(lerp(a.a_slow, b.a_slow), lerp(a.t60_slow, b.t60_slow));
        }
        for b in 0..NB {
            let env = |k: usize| {
                let (x, y) = (
                    self.noise[i][b][k].max(1e-20),
                    self.noise[j][b][k].max(1e-20),
                );
                (x.ln() * (1.0 - w) + y.ln() * w).exp()
            };
            for k in 1..NBP {
                let (t0, t1) = (BP_MS[k - 1] / 1000.0, (BP_MS[k] / 1000.0).min(ENERGY_T));
                if t1 <= t0 {
                    break;
                }
                e += 0.5 * (env(k - 1) + env(k)) * (t1 - t0);
            }
        }
        e.max(1e-20)
    }

    /// Layer pair, weight and gain for a velocity (clamped to the analysed range; below it the
    /// lowest layer, its level falling with half the dB slope between the two lowest layers).
    pub(super) fn interp(&self, v: f32) -> (usize, f32, f32) {
        let n = self.vels.len();
        if n == 1 {
            return (0, 0.0, (v / self.vels[0]).clamp(0.01, 1.0));
        }
        if v <= self.vels[0] {
            let g = undb(12.0 * (v - self.vels[0]) / (self.vels[1] - self.vels[0]).max(1e-3) * 0.5)
                .max(0.01);
            return (0, 0.0, g);
        }
        for i in 0..n - 1 {
            if v <= self.vels[i + 1] {
                return (
                    i,
                    (v - self.vels[i]) / (self.vels[i + 1] - self.vels[i]),
                    1.0,
                );
            }
        }
        (n - 2, 1.0, 1.0)
    }
}

impl Groups {
    /// Greedy groups of the layers' partials sorted by frequency: consecutive within tolerance,
    /// one per layer.
    fn of(layers: &[&Layer]) -> Self {
        let nl = layers.len();
        let mut all: Vec<(f32, usize, Fit, usize)> = Vec::new();
        for (li, l) in layers.iter().enumerate() {
            all.extend(l.fits.iter().enumerate().map(|(k, &f)| (f.f, li, f, k)));
        }
        all.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut groups: Vec<Vec<Option<Fit>>> = Vec::new();
        let mut gf: Vec<f32> = Vec::new();
        let mut gidx: Vec<Vec<Option<usize>>> = Vec::new();
        for (f, li, fit, k) in all {
            let tol = 2.0f32.max(f * layers[0].merge_tol);
            match groups.last_mut() {
                Some(g) if f - gf[gf.len() - 1] < tol && g[li].is_none() => {
                    g[li] = Some(fit);
                    if let Some(gi) = gidx.last_mut() {
                        gi[li] = Some(k);
                    }
                }
                _ => {
                    let mut g = vec![None; nl];
                    g[li] = Some(fit);
                    groups.push(g);
                    gf.push(f);
                    let mut gi = vec![None; nl];
                    gi[li] = Some(k);
                    gidx.push(gi);
                }
            }
        }
        Groups {
            fits: groups,
            f: gf,
            index: gidx,
        }
    }

    /// The median amplitude ratio of layer `a` to layer `b` among the groups within half an
    /// octave of `f` (0.5 without any).
    fn ratio(&self, a: usize, b: usize, f: f32) -> f32 {
        let r: Vec<f32> = self
            .fits
            .iter()
            .zip(&self.f)
            .filter_map(|(g, &gf)| match (g[a], g[b]) {
                (Some(x), Some(y)) if (gf / f).log2().abs() < 0.5 => {
                    Some((x.a_fast + x.a_slow) / (y.a_fast + y.a_slow).max(1e-12))
                }
                _ => None,
            })
            .collect();
        if r.is_empty() { 0.5 } else { median(r) }
    }

    /// Every group with its missing layers filled: the neighbouring layer's fit, 6 dB below the
    /// local amplitude ratio; scored by its strongest layer's energy.
    fn filled(&self, nl: usize) -> Vec<Kept> {
        let mut filled: Vec<Kept> = Vec::new();
        for (gi, g) in self.fits.iter().enumerate() {
            let f = self.f[gi];
            let mut v: Vec<Fit> = Vec::with_capacity(nl);
            for li in 0..nl {
                v.push(match g[li] {
                    Some(x) => x,
                    None => {
                        let src = (0..nl)
                            .filter(|&k| g[k].is_some())
                            .min_by_key(|&k| k.abs_diff(li))
                            .unwrap_or(0);
                        let s = 0.5 * self.ratio(li, src, f);
                        let y = g[src].unwrap_or_default();
                        Fit {
                            f,
                            a_fast: y.a_fast * s,
                            a_slow: y.a_slow * s,
                            ..y
                        }
                    }
                });
            }
            let score = v.iter().map(Fit::energy).fold(0.0, f32::max);
            filled.push((f, v, score, gi));
        }
        filled
    }
}

/// The residual of layer `l` (index `li`) per band and breakpoint: before `LONG_T` the short-STFT
/// band power minus the kept partials' modelled power; from `LONG_T` on the tracking-STFT band
/// power minus their measured power, in the band of the layer's own fit.
fn residual(
    l: &Layer,
    li: usize,
    f: &[f32],
    p: &[Vec<Fit>],
    kept: &[usize],
    groups: &Groups,
) -> Vec<[f32; NBP]> {
    let mut nz = l.band_pow.clone();
    for (b, &fc) in BANDS.iter().enumerate() {
        let (lo, hi) = (fc / 2f32.powf(1.0 / 6.0), fc * 2f32.powf(1.0 / 6.0));
        let inb = |ff: f32| ff >= lo && ff < hi;
        for j in 0..NBP {
            let t = BP_MS[j] / 1000.0;
            if t < LONG_T {
                let pp: f32 = p
                    .iter()
                    .zip(f)
                    .filter(|(_, ff)| inb(**ff))
                    .map(|(v, _)| v[li].power(t))
                    .sum();
                nz[b][j] = (nz[b][j] - pp).max(0.0);
            } else {
                // Measured bins: the band that holds this layer's own fit, not the group's.
                let pm: f32 = kept
                    .iter()
                    .filter_map(|&gi| groups.index[gi][li])
                    .filter(|&k| inb(l.fits[k].f))
                    .map(|k| l.meas[k][j])
                    .sum();
                nz[b][j] = (l.band_long[b][j] - pm).max(0.0).min(l.band_med[b][j]);
            }
        }
    }
    nz
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A layer whose bands all hold `band` from `LONG_T` on, with one fit at `f` measured at
    /// `meas` there.
    fn layer(f: f32, band: f32, meas: f32) -> Layer {
        Layer {
            vel: 1.0,
            fits: vec![Fit {
                f,
                ..Fit::default()
            }],
            band_pow: vec![[band; NBP]; NB],
            band_long: vec![[band; NBP]; NB],
            band_med: vec![[band; NBP]; NB],
            meas: vec![[meas; NBP]],
            transient: Vec::new(),
            energy: 0.0,
            fs: 48_000.0,
            fade: (0.0, 0.0),
            ramp_partials: false,
            merge_tol: 0.04,
            glide: (0.0, 0.1),
        }
    }

    /// A group at 885 Hz (the 800 Hz band) whose second layer measured its partial at 910 Hz
    /// (the 1 kHz band): the late residual takes that power out of the 1 kHz band.
    #[test]
    fn the_late_residual_subtracts_a_partial_where_it_was_measured() {
        let groups = Groups {
            fits: vec![vec![None, None]],
            f: vec![885.0],
            index: vec![vec![Some(0), Some(0)]],
        };
        let l = layer(910.0, 1.0, 0.75);
        let p = vec![vec![Fit::default(); 2]];
        let nz = residual(&l, 1, &[885.0], &p, &[0], &groups);
        let late = BP_MS.iter().position(|&ms| ms / 1000.0 >= LONG_T).unwrap();
        let band = |fc: f32| BANDS.iter().position(|&b| b == fc).unwrap();
        assert_eq!(nz[band(800.0)][late], 1.0, "the 800 Hz band lost power");
        assert_eq!(
            nz[band(1000.0)][late],
            0.25,
            "the 1 kHz band kept the partial"
        );
    }
}
