//! Analysis of one recording into a [`Layer`] (non-RT): spectral analysis, peak picking, peak
//! tracking with decay fits, band power from the tracking STFT, the residual noise bands of the
//! short STFT, the pitch glide and the recorded transient.

use realfft::RealFftPlanner;

use super::{BANDS, BP_MS, Cfg, ENERGY_T, Fit, LONG_T, NB, NBP, median};

/// The analysis of one recording.
pub struct Layer {
    pub(super) vel: f32,
    pub(crate) fits: Vec<Fit>,
    /// Recording band power minus its noise floor, per band and breakpoint (mean-square signal
    /// power in the band).
    pub(super) band_pow: Vec<[f32; NBP]>,
    /// From `LONG_T` on: band power of the tracking STFT (minus floor) and each fit's measured
    /// power there (same order as `fits`), so the residual of N kept partials is the band minus
    /// exactly their bins.
    pub(super) band_long: Vec<[f32; NBP]>,
    /// Median bin power times the band's bin count (from `LONG_T` on): the floor between lines.
    pub(super) band_med: Vec<[f32; NBP]>,
    pub(super) meas: Vec<[f32; NBP]>,
    pub(super) transient: Vec<f32>,
    /// Energy of the recording's first [`ENERGY_T`] seconds.
    pub(super) energy: f32,
    pub(super) fs: f32,
    pub(super) fade: (f32, f32),
    pub(super) ramp_partials: bool,
    pub(super) merge_tol: f32,
    /// Pitch glide: frequencies follow f (1 + g e^(−t / tau)); (g, tau s).
    pub(super) glide: (f32, f32),
}

fn hann(n: usize) -> Vec<f64> {
    (0..n)
        .map(|i| 0.5 - 0.5 * (2.0 * std::f64::consts::PI * i as f64 / n as f64).cos())
        .collect()
}

/// Power spectra (a sinusoid of amplitude a sums to a²/2 over its bins; white noise of variance
/// s² gives s² · bandwidth / (fs / 2) in a band). Frame i is centred at i · hop.
fn stft_power(x: &[f32], n: usize, nfft: usize, hop: usize, frames: usize) -> Vec<Vec<f32>> {
    let w = hann(n);
    let sw2: f64 = w.iter().map(|v| v * v).sum();
    // Zero padding spreads |X|² over nfft / n times more bins.
    let norm = 2.0 / (n as f64 * sw2) * (n as f64 / nfft as f64);
    let fft = RealFftPlanner::<f64>::new().plan_fft_forward(nfft);
    let mut input = fft.make_input_vec();
    let mut spec = fft.make_output_vec();
    let mut scratch = fft.make_scratch_vec();
    let mut out = Vec::with_capacity(frames);
    for i in 0..frames {
        input.fill(0.0);
        let c = (i * hop) as isize - (n / 2) as isize;
        for (j, (v, w)) in input.iter_mut().zip(&w).enumerate() {
            let k = c + j as isize;
            if k >= 0 && (k as usize) < x.len() {
                *v = f64::from(x[k as usize]) * w;
            }
        }
        let _ = fft.process_with_scratch(&mut input, &mut spec, &mut scratch);
        out.push(
            spec[..nfft / 2]
                .iter()
                .map(|c| (c.norm_sqr() * norm) as f32)
                .collect(),
        );
    }
    out
}

/// Least-squares line through (t, d) on [a, b) from prefix sums: (intercept, slope, sse).
fn line(ps: &[[f64; 5]], a: usize, b: usize) -> (f64, f64, f64) {
    let s: [f64; 5] = std::array::from_fn(|k| ps[b][k] - ps[a][k]);
    let n = (b - a) as f64;
    let [st, sd, stt, std, sdd] = s;
    let den = n * stt - st * st;
    if den.abs() < 1e-12 {
        return (sd / n, 0.0, 0.0);
    }
    let k = (n * std - st * sd) / den;
    let c = (sd - k * st) / n;
    let sse =
        (sdd - 2.0 * c * sd - 2.0 * k * std + c * c * n + 2.0 * c * k * st + k * k * stt).max(0.0);
    (c, k, sse)
}

fn amp_of_db(d: f64) -> f32 {
    (2.0 * 10f64.powf(d / 10.0)).sqrt() as f32
}

/// Frequency (Hz) of the strongest peak within ±12 % of `f` in a 4096 window from `t` (s).
fn track_peak(x: &[f32], fs: f32, t: f32, f: f32) -> f32 {
    let (n, len) = (32768usize, 4096usize);
    let s = (t * fs) as usize;
    let w = hann(len);
    let fft = RealFftPlanner::<f64>::new().plan_fft_forward(n);
    let mut input = fft.make_input_vec();
    let mut spec = fft.make_output_vec();
    for (i, w) in w.iter().enumerate() {
        input[i] = f64::from(*x.get(s + i).unwrap_or(&0.0)) * w;
    }
    let _ = fft.process(&mut input, &mut spec);
    let bin = f64::from(fs) / n as f64;
    let p: Vec<f64> = spec[..n / 2]
        .iter()
        .map(|c| c.norm_sqr().max(1e-30).ln())
        .collect();
    let (a, b) = (
        ((f64::from(f) * 0.88) / bin) as usize,
        ((f64::from(f) * 1.12) / bin) as usize,
    );
    let k = (a..b)
        .fold(a, |m, k| if p[k] > p[m] { k } else { m })
        .clamp(1, n / 2 - 2);
    let d: f64 = 0.5 * (p[k - 1] - p[k + 1]) / (p[k - 1] - 2.0 * p[k] + p[k + 1]);
    ((k as f64 + d.clamp(-0.5, 0.5)) * bin) as f32
}

/// The rate the analysis runs at: the spike's, so its window lengths and thresholds hold as
/// tuned (`analyse` takes any rate, but the windows are counted in samples).
pub const ANALYSIS_RATE: f32 = 48_000.0;

/// Band-limited resampling of a whole recording from 44.1 to 48 kHz (zero-padded spectrum,
/// non-RT).
pub fn to_48k(x: &[f32]) -> Vec<f32> {
    let n = x.len().div_ceil(147) * 147;
    let m = n / 147 * 160;
    let mut planner = RealFftPlanner::<f64>::new();
    let fwd = planner.plan_fft_forward(n);
    let inv = planner.plan_fft_inverse(m);
    let mut input = fwd.make_input_vec();
    for (a, b) in input.iter_mut().zip(x) {
        *a = f64::from(*b);
    }
    let mut spec = fwd.make_output_vec();
    let _ = fwd.process(&mut input, &mut spec);
    let mut wide = inv.make_input_vec();
    let top = spec.len() - 1;
    wide[..top].copy_from_slice(&spec[..top]);
    // For an even length the top bin is the old Nyquist bin, split between its positive and
    // negative frequency; for an odd length it is an ordinary bin.
    wide[top] = if n.is_multiple_of(2) {
        spec[top] * 0.5
    } else {
        spec[top]
    };
    let mut out = inv.make_output_vec();
    let _ = inv.process(&mut wide, &mut out);
    let scale = 1.0 / n as f64;
    out.iter()
        .take(x.len() * 160 / 147)
        .map(|v| (v * scale) as f32)
        .collect()
}

/// Cuts a recording to 1 ms before its onset (−30 dB under the peak), as the spike did.
pub fn trim_onset(x: &[f32], fs: f32) -> Vec<f32> {
    let pk = x.iter().fold(0.0f32, |a, v| a.max(v.abs()));
    let i = x.iter().position(|v| v.abs() > pk * 0.0316).unwrap_or(0);
    x[i.saturating_sub((0.001 * fs) as usize)..].to_vec()
}

/// Analyses one onset-trimmed mono recording at rate `fs`, played at velocity `vel` (0 … 1).
pub fn analyse(x: &[f32], fs: f32, vel: f32, cfg: &Cfg) -> Layer {
    // 1. Frequencies: peaks of the long STFT's averaged spectra.
    let (avgs, binl, late) = averaged_spectra(x, fs, cfg);
    let peaks = pick_peaks(&avgs, binl, fs, late, cfg);
    drop(avgs);
    // 2. Tracking STFT: each peak's power traced and fitted, the bands' power from `LONG_T` on.
    let tracking = Tracking::new(x, fs, cfg);
    let mut fits = Vec::new();
    let mut meas: Vec<[f32; NBP]> = Vec::new();
    if tracking.frames > tracking.i0 + 4 {
        for &(f, _, _) in &peaks {
            if let Some((fit, ms)) = tracking.partial(f, cfg) {
                fits.push(fit);
                meas.push(ms);
            }
        }
    }
    let (band_long, band_med) = tracking.bands(fs);
    drop(tracking);
    let mut order: Vec<usize> = (0..fits.len()).collect();
    order.sort_by(|&a, &b| fits[a].f.total_cmp(&fits[b].f));
    let fits: Vec<Fit> = order.iter().map(|&i| fits[i]).collect();
    let meas: Vec<[f32; NBP]> = order.iter().map(|&i| meas[i]).collect();
    // 3. The recording's band power (the residual before the partials are taken out), its
    // transient and its pitch glide.
    let band_pow = band_power(x, fs);
    let transient = x[..((cfg.trans * fs) as usize).min(x.len())].to_vec();
    let glide = glide(x, fs, &fits, cfg);
    Layer {
        vel,
        fits,
        band_pow,
        band_long,
        band_med,
        meas,
        transient,
        energy: x[..((ENERGY_T * fs) as usize).min(x.len())]
            .iter()
            .map(|v| v * v)
            .sum::<f32>()
            / fs,
        fs,
        fade: cfg.fade,
        ramp_partials: cfg.ramp_partials,
        merge_tol: cfg.merge_tol,
        glide,
    }
}

/// The long STFT's power averaged over the frequency window and, for drums (whose window starts
/// late), also over the first frames (a partial that has died by the late window is only found
/// there): (spectra, bin width, whether the window starts late).
fn averaged_spectra(x: &[f32], fs: f32, cfg: &Cfg) -> (Vec<Vec<f32>>, f32, bool) {
    let dur = x.len() as f32 / fs;
    let (nl, nfl, hl) = (16384usize, 32768usize, 4096usize);
    let binl = fs / nfl as f32;
    let frames_l = ((cfg.freq_secs.min(dur) * fs) as usize / hl).max(1);
    let skip = if cfg.freq_start > 0.0 {
        ((cfg.freq_start + nl as f32 / 2.0 / fs) * fs / hl as f32).ceil() as usize
    } else {
        0
    };
    let long = stft_power(x, nl, nfl, hl, skip + frames_l + 2);
    let mut avgs: Vec<Vec<f32>> = Vec::new();
    for (from, to) in [
        (skip, skip + frames_l + 2),
        (0, if skip > 0 { frames_l + 2 } else { 0 }),
    ] {
        if to <= from {
            continue;
        }
        let mut avg = vec![0.0f32; nfl / 2];
        for fr in long.iter().skip(from).take(to - from) {
            for (a, v) in avg.iter_mut().zip(fr) {
                *a += v;
            }
        }
        avgs.push(avg);
    }
    (avgs, binl, skip > 0)
}

/// The spectral peaks at least 3 dB above their third-octave median, interpolated, merged when
/// closer than 4 Hz (`late`: the merge tolerance), the 2000 strongest: (f, power, window; 0 =
/// main). A peak of the main window wins over one of the early window (a glide smears the early
/// peak).
fn pick_peaks(
    avgs: &[Vec<f32>],
    binl: f32,
    fs: f32,
    late: bool,
    cfg: &Cfg,
) -> Vec<(f32, f32, usize)> {
    let mut peaks: Vec<(f32, f32, usize)> = Vec::new();
    let (ka, kb) = (
        ((cfg.f_lo / binl) as usize).max(2),
        (20500.0f32.min(0.45 * fs) / binl) as usize,
    );
    for (wi, avg) in avgs.iter().enumerate() {
        for k in ka..kb {
            let p = avg[k];
            if p <= avg[k - 1] || p < avg[k + 1] || p <= avg[k - 2] || p < avg[k + 2] {
                continue;
            }
            let f = k as f32 * binl;
            let half = ((f * (2f32.powf(1.0 / 6.0) - 1.0)) / binl) as usize + 2;
            let med = median(avg[k.saturating_sub(half)..(k + half).min(avg.len())].to_vec());
            if p < med * 2.0 {
                continue;
            }
            let (l, c, r) = (
                (avg[k - 1] + 1e-30).ln(),
                (p + 1e-30).ln(),
                (avg[k + 1] + 1e-30).ln(),
            );
            let den = l - 2.0 * c + r;
            let d = if den.abs() > 1e-9 {
                0.5 * (l - r) / den
            } else {
                0.0
            };
            peaks.push((f + d.clamp(-0.5, 0.5) * binl, p, wi));
        }
    }
    peaks.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut merged: Vec<(f32, f32, usize)> = Vec::new();
    for p in peaks {
        let tol = 4.0f32.max(if late { p.0 * cfg.merge_tol } else { 0.0 });
        match merged.last_mut() {
            Some(m) if p.0 - m.0 < tol => {
                if p.2 < m.2 || (p.2 == m.2 && p.1 > m.1) {
                    *m = p;
                }
            }
            _ => merged.push(p),
        }
    }
    merged.sort_by(|a, b| b.1.total_cmp(&a.1));
    merged.truncate(2000);
    merged
}

/// The tracking STFT of a recording.
struct Tracking {
    /// Power spectra, one per hop.
    tr: Vec<Vec<f32>>,
    nt: usize,
    frames: usize,
    /// Frame spacing (s).
    dt: f64,
    /// Bin width (Hz).
    bint: f32,
    /// First usable frame: the window fully inside the file; drums from three quarters inside (a
    /// short fundamental has lost 10–20 dB by the time a whole window fits).
    i0: usize,
}

impl Tracking {
    fn new(x: &[f32], fs: f32, cfg: &Cfg) -> Self {
        let nt = cfg.nt;
        let hop = nt / 16;
        let frames = x.len() / hop;
        let i0 = if cfg.sub_floor {
            (nt / 4).div_ceil(hop)
        } else {
            (nt / 2).div_ceil(hop)
        };
        Tracking {
            tr: stft_power(x, nt, nt, hop, frames),
            nt,
            frames,
            dt: hop as f64 / f64::from(fs),
            bint: fs / nt as f32,
            i0,
        }
    }

    /// The usable frame at time `t` (s), if any.
    fn frame_at(&self, t: f32) -> Option<usize> {
        let i = (f64::from(t) / self.dt).round() as usize;
        (i >= self.i0 && i < self.frames).then_some(i)
    }

    /// The partial at `f`: its decay fit and its measured power at the breakpoints from `LONG_T`
    /// on, or `None` when it does not stand out of the noise floor long enough.
    fn partial(&self, f: f32, cfg: &Cfg) -> Option<(Fit, [f32; NBP])> {
        let (frames, i0, dt) = (self.frames, self.i0, self.dt);
        let k0 = ((f / self.bint).floor() as usize).saturating_sub(1);
        let e: Vec<f32> = self
            .tr
            .iter()
            .map(|fr| fr[k0.min(fr.len())..(k0 + 4).min(fr.len())].iter().sum())
            .collect();
        // 50 ms moving average (power).
        let sm: Vec<f32> = (0..frames)
            .map(|i| {
                let (a, b) = (i.saturating_sub(2), (i + 3).min(frames));
                e[a..b].iter().sum::<f32>() / (b - a) as f32
            })
            .collect();
        // Noise floor: the lowest 100 ms level in the second half of the file.
        let floor = sm[frames / 2..]
            .iter()
            .copied()
            .fold(f32::MAX, f32::min)
            .max(1e-20);
        let (ip, pk) = sm[i0..]
            .iter()
            .enumerate()
            .fold((0, 0.0f32), |a, (i, &v)| if v > a.1 { (i, v) } else { a });
        let ip = ip + i0;
        if pk < floor * 8.0 {
            return None;
        }
        let end = sm[ip..]
            .iter()
            .position(|&v| v < floor * 2.5)
            .map_or(frames, |p| ip + p);
        if end < ip + 3 {
            return None;
        }
        let mut ps = vec![[0.0f64; 5]; end - ip + 1];
        for i in ip..end {
            let t = i as f64 * dt;
            let v = if cfg.sub_floor {
                (sm[i] - floor).max(floor * 0.05)
            } else {
                sm[i]
            };
            let d = 10.0 * f64::from(v).log10();
            let p = ps[i - ip];
            ps[i - ip + 1] = [p[0] + t, p[1] + d, p[2] + t * t, p[3] + t * d, p[4] + d * d];
        }
        let dpk = 10.0 * f64::from(pk).log10();
        let fit = fit_decay(f, &ps, end - ip, dpk, cfg);
        let mut ms = [0.0f32; NBP];
        for (j, m) in ms.iter_mut().enumerate() {
            let t = BP_MS[j] / 1000.0;
            if let Some(i) = self.frame_at(t).filter(|_| t >= LONG_T) {
                *m = (sm[i] - floor).max(0.0);
            }
        }
        Some((fit, ms))
    }

    /// Band power at the breakpoints from `LONG_T` on (5-frame average) minus the band's floor,
    /// and the median bin power times the band's bin count there: (band_long, band_med).
    fn bands(&self, fs: f32) -> (Vec<[f32; NBP]>, Vec<[f32; NBP]>) {
        let (tr, nt, frames, bint) = (&self.tr, self.nt, self.frames, self.bint);
        let tb: Vec<(usize, usize)> = BANDS
            .iter()
            .map(|&fc| {
                let (lo, hi) = (
                    fc / 2f32.powf(1.0 / 6.0),
                    (fc * 2f32.powf(1.0 / 6.0)).min(0.47 * fs),
                );
                let a = ((lo / bint).ceil() as usize).min(nt / 2);
                (a, ((hi / bint).ceil() as usize).clamp(a, nt / 2))
            })
            .collect();
        let bandp = |i: usize, b: usize| -> f32 {
            let (a, z) = (i.saturating_sub(2), (i + 3).min(frames));
            (a..z)
                .map(|k| tr[k][tb[b].0..tb[b].1].iter().sum::<f32>())
                .sum::<f32>()
                / (z - a).max(1) as f32
        };
        let mut band_long = vec![[0.0f32; NBP]; NB];
        let mut band_med = vec![[0.0f32; NBP]; NB];
        for b in 0..NB {
            let fl = (frames / 2..frames.saturating_sub(3))
                .step_by(2)
                .map(|i| bandp(i, b))
                .fold(f32::MAX, f32::min);
            let fl = if fl == f32::MAX { 0.0 } else { fl };
            for j in 0..NBP {
                let t = BP_MS[j] / 1000.0;
                if let Some(i) = self.frame_at(t).filter(|_| t >= LONG_T) {
                    band_long[b][j] = (bandp(i, b) - fl).max(0.0);
                    let (a, z) = (i.saturating_sub(2), (i + 3).min(frames));
                    let nbin = (tb[b].1 - tb[b].0).max(1);
                    let med: f32 = (a..z)
                        .map(|k| median(tr[k][tb[b].0..tb[b].1].to_vec()))
                        .sum::<f32>()
                        / (z - a) as f32
                        * nbin as f32;
                    band_med[b][j] = (med - fl).max(0.0);
                }
            }
        }
        (band_long, band_med)
    }
}

/// Fits a partial's power trace (prefix sums `ps` of (t, dB) over `n` frames, peak `dpk` dB)
/// with one slope, or two (a fast early decay and a long tail: a hinge fit in dB) where that fits
/// clearly better.
fn fit_decay(f: f32, ps: &[[f64; 5]], n: usize, dpk: f64, cfg: &Cfg) -> Fit {
    let (c1, k1, sse1) = line(ps, 0, n);
    let mut best: Option<(f64, f64, f64, f64, f64)> = None; // sse, c_a, k_a, c_b, k_b
    let mut knee = 0;
    if n >= 8 {
        for j in 3..n - 3 {
            let (ca, ka, sa) = line(ps, 0, j);
            let (cb, kb2, sb) = line(ps, j, n);
            if best.is_none_or(|b| sa + sb < b.0) {
                best = Some((sa + sb, ca, ka, cb, kb2));
                knee = j;
            }
        }
    }
    // Cymbals: the late slope from the last third of the tail only (decays keep flattening, and
    // the end of the tail sets the −40 dB time).
    if let Some(b) = best.as_mut().filter(|_| !cfg.sub_floor) {
        let h = knee + 2 * (n - knee) / 3;
        if n - h >= 4 {
            let (cb, kb2, _) = line(ps, h, n);
            b.3 = cb;
            b.4 = kb2;
        }
    }
    let k1 = k1.min(-0.5);
    let mut fit = Fit {
        f,
        a_fast: 0.0,
        t60_fast: 1.0,
        a_slow: amp_of_db(c1.min(dpk + 3.0)),
        t60_slow: (-60.0 / k1).min(60.0) as f32,
    };
    if let Some((s2, ca, ka, cb, kb2)) = best {
        let kb2 = kb2.min(-0.5);
        if s2 < 0.6 * sse1 && ka < 1.5 * kb2 && ka < -1.0 {
            let a0 = f64::from(amp_of_db(ca.min(dpk + 3.0)));
            let a_s = f64::from(amp_of_db(cb));
            if a0 > a_s * 1.12 {
                let a_f = a0 - a_s;
                let tau_s = 8.6859 / -kb2;
                let inv_f = (-ka / 8.6859 * a0 - a_s / tau_s) / a_f;
                if inv_f > 1.5 / tau_s {
                    fit = Fit {
                        f,
                        a_fast: a_f as f32,
                        t60_fast: (6.9078 / inv_f) as f32,
                        a_slow: a_s as f32,
                        t60_slow: (6.9078 * tau_s).min(60.0) as f32,
                    };
                }
            }
        }
    }
    fit
}

/// For the short STFT, treat each bin as one bin-width of power centred on its frequency.
/// Adjacent bands share a boundary at the geometric mean of their centres (which are rounded
/// to standard values). Each gets only the fraction of a bin that overlaps it.
fn residual_bins(fs: f32, nfft: usize) -> [Vec<(usize, f32)>; NB] {
    let bin_hz = fs / nfft as f32;
    let limit = 0.47 * fs;
    let edge = 2f32.powf(1.0 / 6.0);
    let mut lo = (BANDS[0] / edge).min(limit) / bin_hz;
    std::array::from_fn(|b| {
        let centre = BANDS[b];
        let hi = BANDS
            .get(b + 1)
            .map_or(centre * edge, |next| (centre * next).sqrt())
            .min(limit)
            / bin_hz;
        let first = ((lo + 0.5).floor() as usize).min(nfft / 2);
        let end = ((hi + 0.5).ceil() as usize).min(nfft / 2);
        let weights = (first..end)
            .filter_map(|bin| {
                let centre = bin as f32;
                let weight = hi.min(centre + 0.5) - lo.max(centre - 0.5);
                (weight > 0.0).then_some((bin, weight))
            })
            .collect();
        lo = hi;
        weights
    })
}

/// The residual's source: band power of the recording (short STFT), minus its noise floor, at the
/// breakpoints.
fn band_power(x: &[f32], fs: f32) -> Vec<[f32; NBP]> {
    let (ns, hs) = (1024usize, (0.005 * fs) as usize);
    let fr_s = x.len() / hs;
    let st = stft_power(x, ns, ns, hs, fr_s);
    let bands = residual_bins(fs, ns);
    let bp: Vec<[f32; NB]> = st
        .iter()
        .map(|frame| {
            bands
                .each_ref()
                .map(|bins| bins.iter().map(|&(i, weight)| frame[i] * weight).sum())
        })
        .collect();
    drop(st);
    let mut band_pow = vec![[0.0f32; NBP]; NB];
    for (b, bpow) in band_pow.iter_mut().enumerate() {
        let floor = (fr_s / 2..fr_s.saturating_sub(20))
            .step_by(10)
            .map(|i| bp[i..i + 20].iter().map(|v| v[b]).sum::<f32>() / 20.0)
            .fold(f32::MAX, f32::min);
        let floor = if floor == f32::MAX { 0.0 } else { floor };
        for (j, out) in bpow.iter_mut().enumerate() {
            let t = BP_MS[j] / 1000.0;
            let lo = if j == 0 {
                0.0
            } else {
                0.5 * (BP_MS[j - 1] + BP_MS[j]) / 1000.0
            };
            let hi = if j + 1 == NBP {
                t + 1.5
            } else {
                0.5 * (BP_MS[j] + BP_MS[j + 1]) / 1000.0
            };
            let (ia, ib) = (
                ((lo * fs) as usize / hs).min(fr_s),
                (((hi * fs) as usize / hs) + 1).min(fr_s),
            );
            let v = if ib > ia {
                bp[ia..ib].iter().map(|v| v[b]).sum::<f32>() / (ib - ia) as f32
            } else {
                0.0
            };
            *out = (v - floor).max(0.0);
        }
    }
    band_pow
}

/// Pitch glide of the strongest partial below 300 Hz (drums only): its peak in windows from 0,
/// 150 and 500 ms, as (g, tau s) of f (1 + g e^(−t / tau)).
fn glide(x: &[f32], fs: f32, fits: &[Fit], cfg: &Cfg) -> (f32, f32) {
    let Some(fp) = fits
        .iter()
        .filter(|f| cfg.glide && f.f < 300.0)
        .max_by(|a, b| a.energy().total_cmp(&b.energy()))
    else {
        return (0.0, 0.1);
    };
    let (f0, f1, f2) = (
        track_peak(x, fs, 0.0, fp.f),
        track_peak(x, fs, 0.15, fp.f),
        track_peak(x, fs, 0.5, fp.f),
    );
    let g0 = f0 / f2 - 1.0;
    let g1 = f1 / f2 - 1.0;
    let tau = if g0.abs() > 1e-4 && g1 / g0 > 0.02 && g1 / g0 < 0.98 {
        0.15 / (g0 / g1).ln()
    } else {
        0.08
    };
    let tau = tau.clamp(0.02, 0.5);
    // Back to t = 0 from the first window centre; at most −5 … +15 %.
    let centre = 2048.0 / fs;
    ((g0 * (centre / tau).exp()).clamp(-0.05, 0.15), tau)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_stft_partitions_power_across_low_residual_bands() {
        let nfft = 1024;
        let bands = residual_bins(ANALYSIS_RATE, nfft);

        let share = |band: usize, bin| {
            bands[band]
                .iter()
                .find(|&&(i, _)| i == bin)
                .map_or(0.0, |&(_, weight)| weight)
        };
        // At 48 kHz, bin 4 is centred at 187.5 Hz. Its interval straddles the
        // 160/200 Hz boundary. The 125 Hz band also gets power from a partial bin.
        assert!((0.3..0.4).contains(&share(1, 4)));
        assert!((0.6..0.7).contains(&share(2, 4)));
        assert!((0.5..0.6).contains(&share(0, 3)));

        let mut totals = vec![0.0; nfft / 2];
        for &(bin, weight) in bands.iter().flatten() {
            totals[bin] += weight;
        }
        let bin_hz = ANALYSIS_RATE / nfft as f32;
        let lo = BANDS[0] / 2f32.powf(1.0 / 6.0) / bin_hz;
        let hi = (20_000.0 * 2f32.powf(1.0 / 6.0)).min(0.47 * ANALYSIS_RATE) / bin_hz;
        for (bin, total) in totals.into_iter().enumerate() {
            let bin = bin as f32;
            let expected = ((bin + 0.5).min(hi) - (bin - 0.5).max(lo)).max(0.0);
            assert!(
                (total - expected).abs() < 1e-6,
                "bin {bin}: {total} != {expected}"
            );
        }
    }
}
