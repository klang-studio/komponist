//! Resynthesis of recorded drums and cymbals (concept §4.3, §4.5, §4.11; spike round 4, approach
//! B, and round 5, variant b, internal notes): sinusoids plus noise, SMS style, the sinusoids
//! played by a modal bank. The crash, the toms and the solo clap play this way.
//!
//! Analysis of one recording (one velocity layer, non-RT, at the store's first load):
//! - partial frequencies from a long STFT (16384-sample Hann, zero-padded to 32768) averaged over
//!   the first seconds, peaks at least 3 dB above their third-octave median;
//! - each partial's power traced on a tracking STFT and fitted with one or two exponential slopes
//!   (a fast early decay and a long tail: a hinge fit in dB);
//! - the residual: third-octave band power of the recording minus the modelled power of the kept
//!   partials, minus the recording's noise floor, at 32 time breakpoints;
//! - the first milliseconds of the recording as the attack transient, and for drums the pitch
//!   glide of the strongest low partial.
//!
//! A [`Model`] of one articulation merges the layers (partials matched by frequency), keeps the
//! strongest N partials and interpolates amplitudes (dB) and decay times (log) between layers by
//! velocity. A [`Voice`] plays it: one bank mode per slope (strikes add, as on the instrument),
//! excited by a short contact pulse with its spectrum divided out, 23 band-pass noise bands driven
//! by the residual envelopes, and the recorded transient crossfaded into the synthesis. A voice
//! never allocates after [`Voice::new`].

use realfft::RealFftPlanner;

use crate::exciter::{Contact, PulseBuf};
use crate::filter::{semis, undb};
use crate::modal::{LANES, MAX_BLOCK, ModalBank};

/// Third-octave centres of the residual noise bands (Hz).
pub const BANDS: [f32; NB] = [
    125.0, 160.0, 200.0, 250.0, 315.0, 400.0, 500.0, 630.0, 800.0, 1000.0, 1250.0, 1600.0, 2000.0,
    2500.0, 3150.0, 4000.0, 5000.0, 6300.0, 8000.0, 10000.0, 12500.0, 16000.0, 20000.0,
];
pub const NB: usize = 23;
/// Residual envelope breakpoints (ms).
pub const BP_MS: [f32; NBP] = [
    0.0, 5.0, 10.0, 15.0, 20.0, 30.0, 40.0, 60.0, 80.0, 100.0, 130.0, 160.0, 200.0, 250.0, 320.0,
    400.0, 500.0, 650.0, 800.0, 1000.0, 1300.0, 1600.0, 2000.0, 2500.0, 3200.0, 4000.0, 5000.0,
    6500.0, 8000.0, 10000.0, 13000.0, 16000.0,
];
pub const NBP: usize = 32;
/// Band power below which the residual is silent (−140 dB).
const NOISE_FLOOR: f32 = 1e-14;
/// From this time (s) on the residual comes from the high-resolution tracking STFT.
const LONG_T: f32 = 0.2;
/// The energy that sets a strike's level is measured over this time (s).
const ENERGY_T: f32 = 2.0;
/// The contact pulse at full velocity (stick on metal or head, spike: 0.12 ms).
const CONTACT: Contact = Contact::new(1.5, 0.000_12);
/// Strikes whose noise and transient sound at once; a further one replaces the oldest.
const EVENTS: usize = 4;

/// Analysis settings: cymbals (round 4), drums and claps (round 5).
#[derive(Clone, Copy, Debug)]
pub struct Cfg {
    /// Lowest partial frequency (Hz).
    pub f_lo: f32,
    /// Tracking STFT length (samples).
    pub nt: usize,
    /// Seconds averaged for the partial frequencies.
    pub freq_secs: f32,
    /// Recorded transient length and its crossfade into the synthesis (s).
    pub trans: f32,
    pub fade: (f32, f32),
    /// Measure and play a pitch glide (drum heads: tension rises with amplitude).
    pub glide: bool,
    /// The frequency window starts here (s): after a drum's pitch glide, so a gliding partial
    /// gives one sharp peak instead of a smear.
    pub freq_start: f32,
    /// Relative tolerance for matching partials across layers (a glide moves them by a few %).
    pub merge_tol: f32,
    /// Fit the partial traces with the noise floor subtracted (short drum decays reach the floor
    /// within the file; a floor left in flattens the late slope).
    pub sub_floor: bool,
    /// Partials fade in with the residual behind the recorded transient instead of sounding from
    /// the strike on (claps: a transient that holds the whole burst).
    pub ramp_partials: bool,
}

/// Crash (round 4 B): partials from 110 Hz, 16384 tracking window, frequencies over 2 s.
pub const CYMBAL: Cfg = Cfg {
    f_lo: 110.0,
    nt: 16384,
    freq_secs: 2.0,
    trans: 0.02,
    fade: (0.005, 0.02),
    glide: false,
    freq_start: 0.0,
    merge_tol: 0.001,
    sub_floor: false,
    ramp_partials: false,
};

/// Toms (round 5 b): partials down to 35 Hz, an 8192 tracking window (the 22″ fundamental and its
/// (1,1) mode 22 Hz apart stay separate), frequencies over the first 0.6 s after the glide.
pub const DRUM: Cfg = Cfg {
    f_lo: 35.0,
    nt: 8192,
    freq_secs: 0.6,
    trans: 0.02,
    fade: (0.005, 0.02),
    glide: true,
    freq_start: 0.08,
    merge_tol: 0.04,
    sub_floor: true,
    ramp_partials: false,
};

/// Solo clap (round 5 b): few partials worth keeping, a 40 ms recorded burst, then noise bands.
pub const CLAP: Cfg = Cfg {
    f_lo: 300.0,
    nt: 2048,
    freq_secs: 0.2,
    trans: 0.04,
    fade: (0.02, 0.04),
    glide: false,
    freq_start: 0.0,
    merge_tol: 0.01,
    sub_floor: true,
    ramp_partials: true,
};

/// One partial: frequency and two decaying components (amplitude, T60). `a_fast == 0` for a
/// single slope.
#[derive(Clone, Copy, Debug, Default)]
pub struct Fit {
    pub f: f32,
    pub a_fast: f32,
    pub t60_fast: f32,
    pub a_slow: f32,
    pub t60_slow: f32,
}

impl Fit {
    /// Integral of the power.
    fn energy(&self) -> f32 {
        (self.a_fast * self.a_fast * self.t60_fast + self.a_slow * self.a_slow * self.t60_slow)
            / (4.0 * 6.9078)
    }

    /// Power at time `t` (components summed incoherently).
    fn power(&self, t: f32) -> f32 {
        let c = |a: f32, t60: f32| {
            if a > 0.0 {
                0.5 * a * a * (-2.0 * 6.9078 * t / t60).exp()
            } else {
                0.0
            }
        };
        c(self.a_fast, self.t60_fast) + c(self.a_slow, self.t60_slow)
    }
}

/// The analysis of one recording.
pub struct Layer {
    vel: f32,
    pub(crate) fits: Vec<Fit>,
    /// Recording band power minus its noise floor, per band and breakpoint (mean-square signal
    /// power in the band).
    band_pow: Vec<[f32; NBP]>,
    /// From `LONG_T` on: band power of the tracking STFT (minus floor) and each fit's measured
    /// power there (same order as `fits`), so the residual of N kept partials is the band minus
    /// exactly their bins.
    band_long: Vec<[f32; NBP]>,
    /// Median bin power times the band's bin count (from `LONG_T` on): the floor between lines.
    band_med: Vec<[f32; NBP]>,
    meas: Vec<[f32; NBP]>,
    transient: Vec<f32>,
    /// Energy of the recording's first [`ENERGY_T`] seconds.
    energy: f32,
    fs: f32,
    fade: (f32, f32),
    ramp_partials: bool,
    merge_tol: f32,
    /// Pitch glide: frequencies follow f (1 + g e^(−t / tau)); (g, tau s).
    glide: (f32, f32),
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

fn median(mut v: Vec<f32>) -> f32 {
    if v.is_empty() {
        return 0.0;
    }
    v.sort_by(f32::total_cmp);
    v[v.len() / 2]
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
    // The old Nyquist bin is split between its positive and negative frequency.
    wide[top] = spec[top] * 0.5;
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
    let dur = x.len() as f32 / fs;
    // 1. Frequencies: long STFT, power averaged over the frequency window.
    let (nl, nfl, hl) = (16384usize, 32768usize, 4096usize);
    let binl = fs / nfl as f32;
    let frames_l = ((cfg.freq_secs.min(dur) * fs) as usize / hl).max(1);
    let skip = if cfg.freq_start > 0.0 {
        ((cfg.freq_start + nl as f32 / 2.0 / fs) * fs / hl as f32).ceil() as usize
    } else {
        0
    };
    let long = stft_power(x, nl, nfl, hl, skip + frames_l + 2);
    // Averaged spectra: the frequency window, and for drums also the first frames (a partial
    // that has died by the late window is only found there).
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
    drop(long);
    let mut peaks: Vec<(f32, f32, usize)> = Vec::new(); // (f, power, window: 0 = main)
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
    // Merge peaks closer than 4 Hz (drums: the merge tolerance), keep the 2000 strongest; a peak
    // of the main window wins over one of the early window (a glide smears the early peak).
    let mut merged: Vec<(f32, f32, usize)> = Vec::new();
    for p in peaks {
        let tol = 4.0f32.max(if skip > 0 { p.0 * cfg.merge_tol } else { 0.0 });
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

    // 2. Tracking STFT and fits.
    let nt = cfg.nt;
    let hop = nt / 16;
    let bint = fs / nt as f32;
    let frames = x.len() / hop;
    let tr = stft_power(x, nt, nt, hop, frames);
    let dt = hop as f64 / f64::from(fs);
    // First usable frame: the window fully inside the file; drums from three quarters inside (a
    // short fundamental has lost 10–20 dB by the time a whole window fits).
    let i0 = if cfg.sub_floor {
        (nt / 4).div_ceil(hop)
    } else {
        (nt / 2).div_ceil(hop)
    };
    let frame_at = |t: f32| -> Option<usize> {
        let i = (f64::from(t) / dt).round() as usize;
        (i >= i0 && i < frames).then_some(i)
    };
    let mut fits = Vec::new();
    let mut meas: Vec<[f32; NBP]> = Vec::new();
    if frames > i0 + 4 {
        for &(f, _, _) in &merged {
            let k0 = ((f / bint).floor() as usize).saturating_sub(1);
            let e: Vec<f32> = tr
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
                continue;
            }
            let end = sm[ip..]
                .iter()
                .position(|&v| v < floor * 2.5)
                .map_or(frames, |p| ip + p);
            if end < ip + 3 {
                continue;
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
            let n = end - ip;
            let dpk = 10.0 * f64::from(pk).log10();
            let (c1, k1, sse1) = line(&ps, 0, n);
            let mut best: Option<(f64, f64, f64, f64, f64)> = None; // sse, c_a, k_a, c_b, k_b
            let mut knee = 0;
            if n >= 8 {
                for j in 3..n - 3 {
                    let (ca, ka, sa) = line(&ps, 0, j);
                    let (cb, kb2, sb) = line(&ps, j, n);
                    if best.is_none_or(|b| sa + sb < b.0) {
                        best = Some((sa + sb, ca, ka, cb, kb2));
                        knee = j;
                    }
                }
            }
            // Cymbals: the late slope from the last third of the tail only (decays keep
            // flattening, and the end of the tail sets the −40 dB time).
            if let Some(b) = best.as_mut().filter(|_| !cfg.sub_floor) {
                let h = knee + 2 * (n - knee) / 3;
                if n - h >= 4 {
                    let (cb, kb2, _) = line(&ps, h, n);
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
            fits.push(fit);
            let mut ms = [0.0f32; NBP];
            for (j, m) in ms.iter_mut().enumerate() {
                let t = BP_MS[j] / 1000.0;
                if let Some(i) = frame_at(t).filter(|_| t >= LONG_T) {
                    *m = (sm[i] - floor).max(0.0);
                }
            }
            meas.push(ms);
        }
    }
    // Band power of the tracking STFT at the breakpoints from LONG_T on (5-frame average).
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
            if let Some(i) = frame_at(t).filter(|_| t >= LONG_T) {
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
    drop(tr);
    let mut order: Vec<usize> = (0..fits.len()).collect();
    order.sort_by(|&a, &b| fits[a].f.total_cmp(&fits[b].f));
    let fits: Vec<Fit> = order.iter().map(|&i| fits[i]).collect();
    let meas: Vec<[f32; NBP]> = order.iter().map(|&i| meas[i]).collect();

    // 3. Band power of the recording (short STFT), minus its noise floor, at the breakpoints.
    let (ns, hs) = (1024usize, (0.005 * fs) as usize);
    let bins = fs / ns as f32;
    let fr_s = x.len() / hs;
    let st = stft_power(x, ns, ns, hs, fr_s);
    let band_bins: Vec<(usize, usize)> = BANDS
        .iter()
        .map(|&fc| {
            let (lo, hi) = (
                fc / 2f32.powf(1.0 / 6.0),
                (fc * 2f32.powf(1.0 / 6.0)).min(0.47 * fs),
            );
            let a = ((lo / bins).ceil() as usize).min(ns / 2 - 1);
            (a, ((hi / bins).ceil() as usize).max(a + 1).min(ns / 2))
        })
        .collect();
    let bp: Vec<[f32; NB]> = st
        .iter()
        .map(|fr| std::array::from_fn(|b| fr[band_bins[b].0..band_bins[b].1].iter().sum()))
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
    let transient = x[..((cfg.trans * fs) as usize).min(x.len())].to_vec();
    // Pitch glide of the strongest partial below 300 Hz: windows from 0, 150 and 500 ms.
    let glide = match fits
        .iter()
        .filter(|f| cfg.glide && f.f < 300.0)
        .max_by(|a, b| a.energy().total_cmp(&b.energy()))
    {
        Some(fp) => {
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
        None => (0.0, 0.1),
    };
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

/// The model of one articulation: N partials with per-layer parameters, per-layer residual
/// envelopes and transients.
pub struct Model {
    vels: Vec<f32>,
    f: Vec<f32>,
    /// Per partial, per layer.
    p: Vec<Vec<Fit>>,
    /// Per layer, per band: residual power at the breakpoints.
    noise: Vec<Vec<[f32; NBP]>>,
    /// Per layer: the recorded transient at `src_fs` and its RMS.
    trans: Vec<Vec<f32>>,
    trans_rms: Vec<f32>,
    /// Per layer: the recording's energy over [`ENERGY_T`].
    energy: Vec<f32>,
    src_fs: f32,
    fade: (f32, f32),
    ramp_partials: bool,
    glide: Vec<(f32, f32)>,
}

impl Model {
    /// Merges `layers` (sorted by velocity) and keeps the `n` partials with the most energy.
    pub fn new(layers: &[&Layer], n: usize) -> Model {
        let nl = layers.len();
        let mut all: Vec<(f32, usize, Fit, usize)> = Vec::new();
        for (li, l) in layers.iter().enumerate() {
            all.extend(l.fits.iter().enumerate().map(|(k, &f)| (f.f, li, f, k)));
        }
        all.sort_by(|a, b| a.0.total_cmp(&b.0));
        // Greedy groups: consecutive within tolerance, one per layer.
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
        // Fill missing layers: the neighbouring layer's fit, 6 dB below the local amplitude ratio.
        let ratio = |a: usize, b: usize, f: f32| -> f32 {
            let r: Vec<f32> = groups
                .iter()
                .zip(&gf)
                .filter_map(|(g, &gf)| match (g[a], g[b]) {
                    (Some(x), Some(y)) if (gf / f).log2().abs() < 0.5 => {
                        Some((x.a_fast + x.a_slow) / (y.a_fast + y.a_slow).max(1e-12))
                    }
                    _ => None,
                })
                .collect();
            if r.is_empty() { 0.5 } else { median(r) }
        };
        let mut filled: Vec<(f32, Vec<Fit>, f32, usize)> = Vec::new();
        for (gi, g) in groups.iter().enumerate() {
            let f = gf[gi];
            let mut v: Vec<Fit> = Vec::with_capacity(nl);
            for li in 0..nl {
                v.push(match g[li] {
                    Some(x) => x,
                    None => {
                        let src = (0..nl)
                            .filter(|&k| g[k].is_some())
                            .min_by_key(|&k| k.abs_diff(li))
                            .unwrap_or(0);
                        let s = 0.5 * ratio(li, src, f);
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
        filled.sort_by(|a, b| b.2.total_cmp(&a.2));
        filled.truncate(n);
        filled.sort_by(|a, b| a.0.total_cmp(&b.0));
        let f: Vec<f32> = filled.iter().map(|x| x.0).collect();
        let p: Vec<Vec<Fit>> = filled.iter().map(|x| x.1.clone()).collect();
        // Residual: before LONG_T the short-STFT band power minus the kept partials' modelled
        // power; from LONG_T on the tracking-STFT band power minus their measured power.
        let kept: Vec<usize> = filled.iter().map(|x| x.3).collect();
        let mut noise = Vec::new();
        for (li, l) in layers.iter().enumerate() {
            let mut nz = l.band_pow.clone();
            for (b, &fc) in BANDS.iter().enumerate() {
                let (lo, hi) = (fc / 2f32.powf(1.0 / 6.0), fc * 2f32.powf(1.0 / 6.0));
                let inb = |ff: f32| ff >= lo && ff < hi;
                for j in 0..NBP {
                    let t = BP_MS[j] / 1000.0;
                    if t < LONG_T {
                        let pp: f32 = p
                            .iter()
                            .zip(&f)
                            .filter(|(_, ff)| inb(**ff))
                            .map(|(v, _)| v[li].power(t))
                            .sum();
                        nz[b][j] = (nz[b][j] - pp).max(0.0);
                    } else {
                        let pm: f32 = kept
                            .iter()
                            .zip(&f)
                            .filter(|(_, ff)| inb(**ff))
                            .filter_map(|(&gi, _)| gidx[gi][li].map(|k| l.meas[k][j]))
                            .sum();
                        nz[b][j] = (l.band_long[b][j] - pm).max(0.0).min(l.band_med[b][j]);
                    }
                }
            }
            noise.push(nz);
        }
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

    /// Bank modes a voice of this model needs (one per slope).
    pub fn modes(&self) -> usize {
        self.p
            .iter()
            .map(|v| 1 + usize::from(v.iter().any(|x| x.a_fast > 0.0)))
            .sum()
    }

    /// The partials' frequencies (Hz).
    pub fn freqs(&self) -> &[f32] {
        &self.f
    }

    /// Stored size (f32 partials and envelopes, 16-bit transients).
    pub fn bytes(&self) -> usize {
        let nl = self.vels.len();
        self.f.len() * (1 + 4 * nl) * 4
            + nl * NB * NBP * 4
            + self.trans.iter().map(|t| t.len() * 2).sum::<usize>()
    }

    /// The modelled energy over [`ENERGY_T`] of layers `i` and `j` mixed by `w` (partials and
    /// residual, as a strike interpolates them).
    fn energy_at(&self, i: usize, j: usize, w: f32) -> f32 {
        let lerp = |x: f32, y: f32| -> f32 {
            if x <= 0.0 || y <= 0.0 {
                x * (1.0 - w) + y * w
            } else {
                (x.ln() * (1.0 - w) + y.ln() * w).exp()
            }
        };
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
    fn interp(&self, v: f32) -> (usize, f32, f32) {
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

/// The settings a strike latches.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Controls {
    /// Semitones (frequencies only; decay times stay).
    pub tune: f32,
    /// Decay time factor (partials and residual envelope).
    pub decay: f32,
    /// Spectral tilt in dB per octave around 1 kHz (partials and noise bands).
    pub bright: f32,
    /// Gain of the recorded transient.
    pub attack: f32,
    /// Factor on the measured pitch glide.
    pub glide: f32,
}

impl Default for Controls {
    fn default() -> Self {
        Controls {
            tune: 0.0,
            decay: 1.0,
            bright: 0.0,
            attack: 1.0,
            glide: 1.0,
        }
    }
}

/// The residual envelope of one strike.
#[derive(Clone, Copy)]
struct Event {
    on: bool,
    t: u64,
    g: f32,
    env: [[f32; NBP]; NB],
    /// Breakpoint time (ms, before the decay control) after which every band stays below the
    /// noise floor: the strike's residual ends there.
    end: f32,
}

/// A recorded transient playing: layers `i` and `j` mixed by `w`, scaled by `s`.
#[derive(Clone, Copy)]
struct Trans {
    on: bool,
    t: u64,
    i: usize,
    j: usize,
    w: f32,
    s: f32,
    pos: f32,
}

/// Plays a [`Model`]: modal bank, noise bands, transients. Allocates only in [`Voice::new`].
pub struct Voice {
    model: &'static Model,
    fs: f32,
    bank: ModalBank,
    /// Bank mode → (partial, fast component).
    map: Box<[(usize, bool)]>,
    freq: Box<[f32]>,
    sign: Box<[f32]>,
    /// T60 of each mode after the last strike (s).
    open: Box<[f32]>,
    pulses: PulseBuf,
    noise: NoiseBank,
    events: [Event; EVENTS],
    trans: [Trans; EVENTS],
    now: u64,
    choke_at: Option<(u64, f32)>,
    c: Controls,
    tilt: [f32; NB],
    /// Pitch glide of the last strike: (strike time, g, tau).
    glide: (u64, f32, f32),
    input: [f32; MAX_BLOCK],
    tmp: [f32; MAX_BLOCK],
}

impl Voice {
    /// A silent voice of `model` at rate `fs` (non-RT).
    pub fn new(model: &'static Model, fs: f32) -> Box<Voice> {
        // One mode per component, sorted by decay so whole lane groups fall asleep together.
        let mut map: Vec<(usize, bool, f32)> = Vec::new();
        for (i, v) in model.p.iter().enumerate() {
            let t_s = v.iter().map(|x| x.t60_slow).fold(0.0, f32::max);
            map.push((i, false, t_s));
            if v.iter().any(|x| x.a_fast > 0.0) {
                let t_f = v.iter().map(|x| x.t60_fast).fold(0.0, f32::max);
                map.push((i, true, t_f));
            }
        }
        map.sort_by(|a, b| a.2.total_cmp(&b.2));
        let mut rng = crate::filter::Rng::new(4711);
        let sign: Box<[f32]> = map
            .iter()
            .map(|_| if rng.uni() < 0.5 { 1.0 } else { -1.0 })
            .collect();
        // Fast and slow components of a partial a fraction of a hertz apart, so they beat slowly
        // while both ring (a doublet), as the recordings do.
        let freq: Box<[f32]> = map
            .iter()
            .map(|&(i, fast, _)| {
                let df = if fast {
                    0.15 + 0.3 * ((i * 7919) % 100) as f32 / 100.0
                } else {
                    0.0
                };
                model.f[i] + df
            })
            .collect();
        let open: Box<[f32]> = map.iter().map(|m| m.2.max(1e-3)).collect();
        let mut bank = ModalBank::new(map.len().max(1), fs);
        for (k, (&f, &t)) in freq.iter().zip(open.iter()).enumerate() {
            bank.set_mode(k, f, t, 0.0, sign[k]);
        }
        bank.commit();
        let mut v = Box::new(Voice {
            model,
            fs,
            bank,
            map: map.iter().map(|&(i, f, _)| (i, f)).collect(),
            freq,
            sign,
            open,
            pulses: PulseBuf::new(),
            noise: NoiseBank::new(fs),
            events: [Event {
                on: false,
                t: 0,
                g: 0.0,
                env: [[0.0; NBP]; NB],
                end: 0.0,
            }; EVENTS],
            trans: [Trans {
                on: false,
                t: 0,
                i: 0,
                j: 0,
                w: 0.0,
                s: 0.0,
                pos: 0.0,
            }; EVENTS],
            now: 0,
            choke_at: None,
            c: Controls::default(),
            tilt: [1.0; NB],
            glide: (0, 0.0, 0.1),
            input: [0.0; MAX_BLOCK],
            tmp: [0.0; MAX_BLOCK],
        });
        // Weights of the middle layer, so an input reaches the modes before the first strike
        // (the sympathetic resonance of the toms).
        let mid = v.model.vels[v.model.vels.len() / 2];
        v.configure(mid, 1.0, Controls::default());
        v.glide.1 = 0.0;
        v.bank.commit_scaled(1.0);
        v
    }

    /// Bank modes in use.
    pub fn modes(&self) -> usize {
        self.map.len()
    }

    /// A strike at velocity `vel` (0 … 1) with gain `gain`, latching `c`.
    pub fn strike(&mut self, vel: f32, gain: f32, c: Controls) {
        if vel <= 0.0 || gain <= 0.0 {
            return;
        }
        let (i, j, w, g) = self.configure(vel, gain, c);
        self.choke_at = None;
        self.pulses.strike(CONTACT, vel, 1.0 / vel, self.fs, 0);
        self.events_and_transient(i, j, w, g, c);
    }

    /// Sets the modes for a strike at `vel` with `gain` and `c`: (layer pair, weight, gain).
    fn configure(&mut self, vel: f32, gain: f32, c: Controls) -> (usize, usize, f32, f32) {
        let m = self.model;
        let (i, w, g) = m.interp(vel);
        let j = (i + 1).min(m.vels.len() - 1);
        // The level follows the recordings' energy (interpolated in dB), not the partials'
        // amplitudes: interpolating those leaves the middle 4–8 dB too quiet (spike round 4).
        let target = (m.energy[i].ln() * (1.0 - w) + m.energy[j].ln() * w).exp();
        let g = g * gain * (target / m.energy_at(i, j, w)).sqrt();
        let ft = semis(c.tune);
        if c.tune != self.c.tune || c.bright != self.c.bright {
            self.noise.retune(ft);
            for (t, &fc) in self.tilt.iter_mut().zip(&BANDS) {
                *t = undb(c.bright * (fc / 1000.0).log2());
            }
        }
        self.c = c;
        // Contact pulse of unit area; its spectrum (a half sine of length `len`) is divided out
        // per partial, so the analysed amplitudes are reproduced.
        let len = (CONTACT.time(vel) * self.fs).round().max(1.0) / self.fs;
        for (k, &(pi, fast)) in self.map.iter().enumerate() {
            let (a, b) = (m.p[pi][i], m.p[pi][j]);
            let lerp = |x: f32, y: f32| -> f32 {
                if x <= 0.0 || y <= 0.0 {
                    x * (1.0 - w) + y * w
                } else {
                    (x.ln() * (1.0 - w) + y.ln() * w).exp()
                }
            };
            let (amp, t60) = if fast {
                (lerp(a.a_fast, b.a_fast), lerp(a.t60_fast, b.t60_fast))
            } else {
                (lerp(a.a_slow, b.a_slow), lerp(a.t60_slow, b.t60_slow))
            };
            let f = m.f[pi] * ft;
            let x = 2.0 * f * len;
            let pm = if (x - 1.0).abs() < 1e-3 {
                std::f32::consts::FRAC_PI_4
            } else {
                ((std::f32::consts::FRAC_PI_2 * x).cos() / (1.0 - x * x)).abs()
            }
            .max(0.25);
            let tilt = undb(c.bright * (m.f[pi] / 1000.0).log2());
            let t60 = (t60 * c.decay).max(1e-3);
            self.open[k] = t60;
            self.bank
                .set_mode(k, self.freq[k], t60, amp * g * tilt / pm, self.sign[k]);
        }
        let (ga, gb) = (m.glide[i], m.glide[j]);
        self.glide = (
            self.now,
            (ga.0 * (1.0 - w) + gb.0 * w) * c.glide,
            ga.1 * (1.0 - w) + gb.1 * w,
        );
        self.bank.commit_scaled(ft * (1.0 + self.glide.1));
        (i, j, w, g)
    }

    /// Starts the residual envelope and the recorded transient of a strike.
    fn events_and_transient(&mut self, i: usize, j: usize, w: f32, g: f32, c: Controls) {
        let m = self.model;
        // The residual envelope of this strike (dB interpolation between layers).
        let k = slot(self.events.iter().map(|e| (e.on, e.t)));
        let e = &mut self.events[k];
        e.on = true;
        e.t = self.now;
        e.g = g * g;
        for (b, env) in e.env.iter_mut().enumerate() {
            for (k, v) in env.iter_mut().enumerate() {
                let (x, y) = (m.noise[i][b][k].max(1e-20), m.noise[j][b][k].max(1e-20));
                *v = (x.ln() * (1.0 - w) + y.ln() * w).exp();
            }
        }
        let quiet = |k: usize| e.env.iter().all(|env| e.g * env[k] < NOISE_FLOOR);
        let last = (0..NBP)
            .rev()
            .find(|&k| !quiet(k))
            .map_or(0, |k| (k + 1).min(NBP - 1));
        e.end = BP_MS[last];
        // The recorded transient, at the layers' interpolated level.
        if c.attack > 0.0 {
            let (ta, tb) = (&m.trans[i], &m.trans[j]);
            let n = ta.len().min(tb.len());
            let mix = (ta[..n]
                .iter()
                .zip(&tb[..n])
                .map(|(a, b)| (a * (1.0 - w) + b * w).powi(2))
                .sum::<f32>()
                / n.max(1) as f32)
                .sqrt()
                .max(1e-9);
            let target = (m.trans_rms[i].ln() * (1.0 - w) + m.trans_rms[j].ln() * w).exp() * g;
            let k = slot(self.trans.iter().map(|t| (t.on, t.t)));
            self.trans[k] = Trans {
                on: true,
                t: self.now,
                i,
                j,
                w,
                s: target / mix * c.attack,
                pos: 0.0,
            };
        }
    }

    /// Damps the voice: partials towards `t60` (s), residual and transient by the same rate.
    pub fn choke(&mut self, t60: f32) {
        if self.idle() {
            return;
        }
        for (k, &t) in self.open.iter().enumerate() {
            self.bank.set_t60(k, t.min(t60));
        }
        let s = self.bank.fscale();
        self.bank.commit_scaled(s);
        self.choke_at = Some((self.now, t60));
    }

    pub fn idle(&self) -> bool {
        self.bank.idle()
            && !self.pulses.busy()
            && !self.events.iter().any(|e| e.on)
            && !self.trans.iter().any(|t| t.on)
    }

    pub fn reset(&mut self) {
        self.bank.reset();
        self.pulses.reset();
        self.noise.reset();
        for e in &mut self.events {
            e.on = false;
        }
        for t in &mut self.trans {
            t.on = false;
        }
        self.choke_at = None;
    }

    /// Adds `out.len() ≤ MAX_BLOCK` frames to `out`.
    pub fn render(&mut self, out: &mut [f32]) {
        self.render_with(&[], out);
    }

    /// [`Voice::render`] with `input` (as many frames, or none) added to the strike force: a
    /// sympathetic excitation through the weights of the last strike.
    pub fn render_with(&mut self, input: &[f32], out: &mut [f32]) {
        let n = out.len().min(MAX_BLOCK);
        if self.idle() && input.iter().all(|x| x.abs() < 1e-9) {
            self.now += n as u64;
            return;
        }
        let m = self.model;
        let fs = self.fs;
        let ft = semis(self.c.tune);
        let (fa, fb) = (
            (m.fade.0 * fs) as u64,
            (m.fade.1 * fs).max(m.fade.0 * fs + 1.0) as u64,
        );
        let ramp = |age: u64| -> f32 {
            let r = (age.saturating_sub(fa) as f32 / (fb - fa) as f32).min(1.0);
            r * r
        };
        if self.glide.1 != 0.0 {
            let age = (self.now - self.glide.0) as f32 / fs;
            let g = self.glide.1 * (-age / self.glide.2).exp();
            if g.abs() > 1e-5 {
                self.bank.set_fscale(ft * (1.0 + g));
            } else {
                self.bank.set_fscale(ft);
                self.glide.1 = 0.0;
            }
        }
        self.pulses.read(&mut self.input[..n]);
        for (a, b) in self.input[..n].iter_mut().zip(input) {
            *a += b;
        }
        self.tmp[..n].fill(0.0);
        self.bank.process(&self.input[..n], &mut self.tmp[..n]);
        if m.ramp_partials {
            for (k, v) in self.tmp[..n].iter_mut().enumerate() {
                *v *= ramp((self.now + k as u64).saturating_sub(self.glide.0));
            }
        }
        // The choke's gain on noise and transients.
        let choke = |t: u64| -> f32 {
            match self.choke_at {
                Some((tc, t60)) if t > tc => undb(-60.0 * (t - tc) as f32 / (t60 * fs)),
                _ => 1.0,
            }
        };
        let t_mid = self.now + n as u64 / 2;
        let cg = choke(t_mid);
        // Residual noise: band power summed over the sounding strikes at the block's middle.
        let dec = self.c.decay;
        let last = BP_MS[NBP - 1] / 1000.0 * dec;
        let mut pows = [0.0f32; NB];
        for e in self.events.iter_mut().filter(|e| e.on) {
            let age = t_mid.saturating_sub(e.t);
            if age as f32 / fs >= last.min(e.end / 1000.0 * dec) || cg < 1e-4 {
                e.on = false;
                continue;
            }
            let ts = age as f32 / fs * 1000.0 / dec;
            let k = BP_MS.iter().position(|&b| b > ts).unwrap_or(NBP - 1).max(1);
            let u = ((ts - BP_MS[k - 1]) / (BP_MS[k] - BP_MS[k - 1])).clamp(0.0, 1.0);
            let r = ramp(age);
            for (p, env) in pows.iter_mut().zip(&e.env) {
                let (x, y) = (env[k - 1].max(1e-20), env[k].max(1e-20));
                *p += e.g * (x.ln() * (1.0 - u) + y.ln() * u).exp() * r;
            }
        }
        let mut gains = [0.0f32; NB];
        let mut any = false;
        for b in 0..NB {
            let p = pows[b] * cg * cg;
            if p >= NOISE_FLOOR {
                any = true;
                gains[b] = (p / self.noise.var[b]).sqrt() * self.tilt[b] * 1.732_050_8;
            }
        }
        if any {
            self.noise.process(&gains, &mut self.tmp[..n]);
        }
        // Recorded transients, faded out into the synthesis.
        let rate = m.src_fs / fs * ft;
        let (sa, sb) = (
            m.fade.0 * m.src_fs,
            (m.fade.1 * m.src_fs).max(m.fade.0 * m.src_fs + 1.0),
        );
        for t in self.trans.iter_mut().filter(|t| t.on) {
            let (ta, tb) = (&m.trans[t.i], &m.trans[t.j]);
            let len = ta.len().min(tb.len());
            for (k, o) in self.tmp[..n].iter_mut().enumerate() {
                let i = t.pos as usize;
                if i + 1 >= len {
                    t.on = false;
                    break;
                }
                let fr = t.pos - i as f32;
                let a = ta[i] + (ta[i + 1] - ta[i]) * fr;
                let b = tb[i] + (tb[i + 1] - tb[i]) * fr;
                let v = a + (b - a) * t.w;
                let x = 1.0 - ((t.pos - sa) / (sb - sa)).clamp(0.0, 1.0);
                *o += v * t.s * x * x * choke(self.now + k as u64);
                t.pos += rate;
            }
        }
        for (o, v) in out[..n].iter_mut().zip(&self.tmp[..n]) {
            *o += v;
        }
        self.now += n as u64;
    }
}

/// A free slot (`on` false), else the oldest one (smallest time).
fn slot(items: impl Iterator<Item = (bool, u64)>) -> usize {
    let mut best = (0, u64::MAX);
    for (i, (on, t)) in items.enumerate() {
        if !on {
            return i;
        }
        if t < best.1 {
            best = (i, t);
        }
    }
    best.0
}

/// Band-pass noise bands in lanes of eight (two cascaded RBJ band-passes, Q 2.9, per band; an
/// xorshift generator per lane), so the compiler vectorizes the per-sample loop.
struct NoiseBank {
    fs: f32,
    c: [Lane10; GROUPS],
    z: [[[f32; LANES]; 4]; GROUPS],
    s: [[u32; LANES]; GROUPS],
    /// Output variance per band for unit-variance input.
    var: [f32; NB],
}

type Lane10 = [[f32; LANES]; 10];
const GROUPS: usize = NB.div_ceil(LANES);

impl NoiseBank {
    fn new(fs: f32) -> Self {
        let mut n = NoiseBank {
            fs,
            c: [[[0.0; LANES]; 10]; GROUPS],
            z: [[[0.0; LANES]; 4]; GROUPS],
            s: std::array::from_fn(|g| {
                std::array::from_fn(|l| {
                    2_654_435_761u32.wrapping_mul((g * LANES + l) as u32 + 17) | 1
                })
            }),
            var: [1.0; NB],
        };
        n.retune(1.0);
        n
    }

    /// Band centres times `fscale` (RT-safe: the variances come from the filters' Gramian).
    fn retune(&mut self, fscale: f32) {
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

    fn reset(&mut self) {
        self.z = [[[0.0; LANES]; 4]; GROUPS];
    }

    fn process(&mut self, gains: &[f32; NB], out: &mut [f32]) {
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
            for v in z.iter_mut().flatten() {
                if v.abs() < 1e-20 {
                    *v = 0.0;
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
