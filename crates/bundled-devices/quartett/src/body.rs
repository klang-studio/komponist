//! Bridge and body: bridge hill (and mute), a parallel modal bank for the low, separate modes (driving-point
//! mobility for the string coupling, radiation weights for the sound), and the dense upper part as a short
//! impulse response through a uniformly partitioned convolution. Runs at 48 kHz.

use crate::dsp::*;
use crate::instruments::*;

pub const CONV_BLOCK: usize = 64;

pub struct BodyCfg {
    pub wood: bool,
    /// Frequency scale of all modes (ensemble spread).
    pub fscale: f32,
    /// Wolf amount 0–1 (scales the coupling mobility of the wolf mode).
    pub wolf: f32,
    /// Coupling of the strings to the bridge (Resonanz), 0–1.
    pub resonance: f32,
    pub mute: bool,
    pub seed: u32,
}

pub const MAXM: usize = 32;

pub struct Body {
    b0: [f32; MAXM],
    a1: [f32; MAXM],
    a2: [f32; MAXM],
    y1: [f32; MAXM],
    y2: [f32; MAXM],
    x1: f32,
    x2: f32,
    mob: [f32; MAXM],
    base_mob: [f32; MAXM],
    rl: [f32; MAXM],
    rr: [f32; MAXM],
    hill: Biquad,
    mute_shelf: Option<Biquad>,
    conv: PartConv,
    dl: Delay,
    dr: Delay,
    pub v_br: f32,
    /// Radiation below the air mode A0 falls off (the f-holes and plates cancel): a high-pass per output channel.
    rad_hp: [Biquad; 2],
}

fn bp_coefs(f: f32, q: f32) -> (f32, f32, f32) {
    let w = TAU * f / FS;
    let al = w.sin() / (2.0 * q);
    let a0 = 1.0 + al;
    (al / a0, -2.0 * w.cos() / a0, (1.0 - al) / a0)
}

/// All modes of a model: the signature modes plus deterministic filler modes up to `modal_top`, total ≈ 30.
pub fn mode_table(m: &Model, fscale: f32, seed: u32) -> Vec<(Mode, f32, f32)> {
    let mut rng = Rng::new(seed ^ 0x51ab);
    let mut out: Vec<(Mode, f32, f32)> = Vec::new();
    let mut maxmob = 0f32;
    for md in m.sig_modes {
        maxmob = maxmob.max(md.mob);
        // low modes radiate nearly equally to both microphones
        let s = if md.f < 300.0 * (m.sig_modes[0].f / 275.0) {
            0.1
        } else {
            0.4
        };
        out.push((
            Mode {
                f: md.f * fscale,
                ..*md
            },
            1.0 + s * rng.bi(),
            1.0 + s * rng.bi(),
        ));
    }
    let start = m.sig_modes.iter().map(|x| x.f).fold(0.0, f32::max) * 1.06;
    let nfill = 30usize.saturating_sub(m.sig_modes.len()).max(1);
    let step = (m.modal_top / start).powf(1.0 / nfill as f32);
    let mut f = start;
    for _ in 0..nfill {
        let ff = f * (1.0 + 0.25 * (step - 1.0) * rng.bi());
        let mob = maxmob * 0.35 * (start / ff).sqrt() * (0.3 + 0.7 * rng.uni());
        let rad = 0.25 + 0.55 * rng.uni();
        let q = 30.0 + 30.0 * rng.uni();
        out.push((
            Mode {
                f: ff * fscale,
                q,
                mob,
                rad,
            },
            1.0 + 0.6 * rng.bi(),
            1.0 + 0.6 * rng.bi(),
        ));
        f *= step;
    }
    out
}

/// Synthesised dense body response (stereo): many random modes above `dense.0`, decaying in `dense.1` seconds
/// (shorter higher up), rolled off above 6 kHz, with a gentle fade at the end. Length `len` samples at 48 kHz.
pub fn dense_ir(m: &Model, fscale: f32, seed: u32, len: usize) -> [Vec<f32>; 2] {
    let (f_lo, t_lo) = m.dense;
    let f_lo = f_lo * fscale;
    let mut out = [vec![0f32; len], vec![0f32; len]];
    for (c, channel) in out.iter_mut().enumerate() {
        let mut rng = Rng::new(seed.wrapping_mul(7 + c as u32) ^ 0x9e37);
        let nm = 500;
        for _ in 0..nm {
            let f = f_lo * 0.85 + (14000.0 - f_lo * 0.85) * rng.uni();
            let t60 = t_lo * (f_lo / f).powf(0.6) * (0.6 + 0.8 * rng.uni());
            let decay = (-6.91 / (t60 * FS)).exp();
            // smooth spectral envelope: high-pass at f_lo (2nd order), roll-off above 6 kHz (−12 dB/oct)
            let hp = (f / f_lo).powi(2) / (1.0 + (f / f_lo).powi(2));
            let lp = 1.0 / (1.0 + (f / 6000.0).powi(2));
            let amp = rng.gauss() * hp * lp;
            let w = TAU * f / FS;
            let ph = TAU * rng.uni();
            let mut e = 1.0f32;
            for (i, o) in channel.iter_mut().enumerate() {
                *o += amp * e * (w * i as f32 + ph).sin();
                e *= decay;
                if e < 1e-4 {
                    break;
                }
            }
        }
        // Shape the magnitude: the random modes leave steps of several dB (round 3 found 8 dB at 4 kHz). Divide by
        // the third-octave-smoothed magnitude and multiply by the target envelope (high-pass at the start of the
        // dense part, a tilt, a roll-off), keeping the phase.
        {
            let n = (len * 2).next_power_of_two();
            let mut re = vec![0f64; n];
            let mut im = vec![0f64; n];
            for (i, v) in channel.iter().enumerate() {
                re[i] = *v as f64;
            }
            fft(&mut re, &mut im);
            let mag: Vec<f64> = (0..=n / 2)
                .map(|k| (re[k] * re[k] + im[k] * im[k]).sqrt())
                .collect();
            let bin = FS as f64 / n as f64;
            let tilt = m.dense_tilt as f64;
            let dlp = m.dense_lp as f64;
            for k in 1..=n / 2 {
                let f = k as f64 * bin;
                let (lo, hi) = (
                    ((f / 1.12) / bin) as usize,
                    (((f * 1.12) / bin) as usize).min(n / 2),
                );
                let sm = (mag[lo.max(1)..=hi.max(lo.max(1))]
                    .iter()
                    .map(|m| m * m)
                    .sum::<f64>()
                    / (hi.max(lo.max(1)) - lo.max(1) + 1) as f64)
                    .sqrt();
                let x = f / f_lo as f64;
                let target =
                    (x * x / (1.0 + x * x)) / (1.0 + (f / dlp).powi(2)) * x.max(1.0).powf(tilt);
                let g = target / sm.max(1e-12);
                re[k] *= g;
                im[k] *= g;
                if k < n / 2 {
                    re[n - k] = re[k];
                    im[n - k] = -im[k];
                }
            }
            re[0] = 0.0;
            im[0] = 0.0;
            // inverse FFT by conjugation
            for v in im.iter_mut() {
                *v = -*v;
            }
            fft(&mut re, &mut im);
            for (i, o) in channel.iter_mut().enumerate() {
                *o = (re[i] / n as f64) as f32;
            }
        }
        // fade over the last 25 %
        let n0 = len * 3 / 4;
        for (i, sample) in channel.iter_mut().enumerate().skip(n0) {
            let x = (i - n0) as f32 / (len - n0) as f32;
            *sample *= 0.5 * (1.0 + (PI * x).cos());
        }
    }
    out
}

impl Body {
    #[cfg(test)]
    pub fn force(&self) -> f32 {
        self.x1
    }
    pub fn reset(&mut self) {
        self.y1.fill(0.);
        self.y2.fill(0.);
        self.x1 = 0.;
        self.x2 = 0.;
        self.v_br = 0.;
        self.dl.reset();
        self.dr.reset();
        self.conv.reset();
        self.hill.reset();
        if let Some(shelf) = &mut self.mute_shelf {
            shelf.reset();
        }
        for hp in &mut self.rad_hp {
            hp.reset();
        }
    }

    pub fn new(m: &Model, cfg: &BodyCfg) -> Self {
        let mut modes = mode_table(m, cfg.fscale, cfg.seed);
        if cfg.wood {
            // Two additional plate resonances in the gap between the wolf and
            // the 160 Hz mode. Their mobility also feeds back into the strings.
            for (f, q, mob, rad, left, right) in [
                (116., 23., 0.0025, 1.05, 1.05, 0.93),
                (133., 30., 0.0020, 0.95, 0.92, 1.08),
            ] {
                modes.push((
                    Mode {
                        f: f * cfg.fscale,
                        q,
                        mob,
                        rad,
                    },
                    left,
                    right,
                ));
            }
            for (md, _, _) in &mut modes {
                let f = md.f / cfg.fscale;
                if (110.0..140.).contains(&f) {
                    md.q = 12.;
                }
                if f < 110. {
                    md.rad *= 1.45;
                    md.q *= 0.86;
                    if f > 80. {
                        md.q = 12.;
                    }
                } else if (155.0..225.0).contains(&f) {
                    md.rad *= 1.35;
                    md.q *= 0.8;
                } else if (370.0..435.0).contains(&f) {
                    md.rad *= 1.4;
                }
            }
        }
        assert!(modes.len() <= MAXM);
        let n = modes.len();
        let mut b0 = Vec::with_capacity(n);
        let mut a1 = Vec::with_capacity(n);
        let mut a2 = Vec::with_capacity(n);
        let mut mob = Vec::with_capacity(n);
        let mut rl = Vec::with_capacity(n);
        let mut rr = Vec::with_capacity(n);
        for (md, wl, wr) in &modes {
            let (b, x1, x2) = bp_coefs(md.f, md.q);
            b0.push(b);
            a1.push(x1);
            a2.push(x2);
            mob.push(md.mob * m.mob_scale * if cfg.wood { 0.25 } else { 2.5 });
            rl.push(md.rad * wl);
            rr.push(md.rad * wr);
        }
        let (hf, hq, hg) = m.hill;
        let hill = if cfg.mute {
            Biquad::new(Kind::Peak(hg - 12.0), hf * 0.6, hq)
        } else {
            Biquad::new(Kind::Peak(hg), hf, hq)
        };
        let mute_shelf = if cfg.mute {
            Some(Biquad::new(Kind::HighShelf(-6.0), 1500.0, 0.7))
        } else {
            None
        };
        let ir = dense_ir(m, cfg.fscale, cfg.seed, 2400);
        // level of the dense part: match the modal bank's mean radiation near the modal top
        let g = dense_gain(&modes, &ir[0], m);
        let irs: [Vec<f32>; 2] = [
            ir[0].iter().map(|v| v * g).collect(),
            ir[1].iter().map(|v| v * g).collect(),
        ];
        let conv = PartConv::new(CONV_BLOCK, [&irs[0], &irs[1]]);
        let arr = |v: &Vec<f32>| -> [f32; MAXM] {
            let mut a = [0f32; MAXM];
            a[..v.len().min(MAXM)].copy_from_slice(&v[..v.len().min(MAXM)]);
            a
        };
        let mut body = Body {
            base_mob: arr(&mob),
            b0: arr(&b0),
            a1: arr(&a1),
            a2: arr(&a2),
            y1: [0.0; MAXM],
            y2: [0.0; MAXM],
            x1: 0.0,
            x2: 0.0,
            mob: arr(&mob),
            rl: arr(&rl),
            rr: arr(&rr),
            hill,
            mute_shelf,
            conv,
            dl: Delay::new(CONV_BLOCK + 4),
            dr: Delay::new(CONV_BLOCK + 4),
            v_br: 0.0,
            rad_hp: {
                let f = m.sig_modes[0].f * cfg.fscale * 0.8;
                [Biquad::new(Kind::Hp, f, 0.7), Biquad::new(Kind::Hp, f, 0.7)]
            },
        };
        body.configure(m, cfg.wood, cfg.mute, cfg.resonance, cfg.wolf);
        body
    }

    pub fn configure(&mut self, m: &Model, wood: bool, mute: bool, resonance: f32, wolf: f32) {
        for (dest, base) in self.mob.iter_mut().zip(self.base_mob) {
            *dest = base * resonance;
        }
        if let Some(mode) = self.mob.get_mut(m.wolf_mode) {
            *mode *= if wood { wolf * 0.75 } else { 0.4 + 10. * wolf };
        }
        if mute != self.mute_shelf.is_some() {
            let (f, q, g) = m.hill;
            self.hill.set(
                Kind::Peak(if mute { g - 12. } else { g }),
                if mute { f * 0.6 } else { f },
                q,
            );
            self.mute_shelf = mute.then(|| Biquad::new(Kind::HighShelf(-6.), 1500., 0.7));
        }
    }

    /// One sample: total bridge force in, stereo pressure out. Updates `v_br` for the strings' next sample.
    #[inline]
    pub fn tick(&mut self, force: f32) -> [f32; 2] {
        let mut x = self.hill.tick(force);
        if let Some(s) = self.mute_shelf.as_mut() {
            x = s.tick(x);
        }
        // modal bank (driven by the raw force: the bridge hill lies far above the modes)
        let xd = force - self.x2;
        self.x2 = self.x1;
        self.x1 = force;
        // all MAXM lanes (unused modes have zero coefficients), so the loop vectorises
        let mut y = [0f32; MAXM];
        for k in 0..MAXM {
            y[k] = self.b0[k] * xd - self.a1[k] * self.y1[k] - self.a2[k] * self.y2[k];
        }
        self.y2 = self.y1;
        self.y1 = y;
        let (mut v, mut l, mut r) = ([0f32; 8], [0f32; 8], [0f32; 8]);
        for k in 0..MAXM {
            v[k & 7] += self.mob[k] * y[k];
            l[k & 7] += self.rl[k] * y[k];
            r[k & 7] += self.rr[k] * y[k];
        }
        let (v, l, r) = (
            v.iter().sum::<f32>(),
            l.iter().sum::<f32>(),
            r.iter().sum::<f32>(),
        );
        self.v_br = v;
        let c = self.conv.tick(x);
        // delay the modal part by the convolution's block latency so both parts line up
        self.dl.push(l);
        self.dr.push(r);
        let o = [self.dl.at(CONV_BLOCK) + c[0], self.dr.at(CONV_BLOCK) + c[1]];
        [self.rad_hp[0].tick(o[0]), self.rad_hp[1].tick(o[1])]
    }
}

/// Gain for the dense IR so that its mean magnitude just above its start matches the modal bank's mean
/// radiation magnitude in the top third of the modal range.
fn dense_gain(modes: &[(Mode, f32, f32)], ir: &[f32], m: &Model) -> f32 {
    let modal_mag = |f: f32| -> f32 {
        // |Σ rad_k H_k(f)| with H the unit-peak band-pass
        let (mut re, mut im) = (0.0f32, 0.0f32);
        for (md, wl, _) in modes {
            let x = md.f / f - f / md.f;
            let den = 1.0 + (md.q * x).powi(2);
            re += md.rad * wl / den;
            im += -md.rad * wl * md.q * x / den;
        }
        (re * re + im * im).sqrt()
    };
    let top = m.modal_top;
    let mut a = 0.0;
    let mut k = 0;
    let mut f = top * 0.6;
    while f < top {
        a += modal_mag(f);
        k += 1;
        f *= 1.01;
    }
    let modal = a / k as f32;
    let n = 8192;
    let mut re = vec![0f64; n];
    let mut im = vec![0f64; n];
    for (i, v) in ir.iter().enumerate().take(n) {
        re[i] = *v as f64;
    }
    fft(&mut re, &mut im);
    let (f0, f1) = (m.dense.0 * 1.2, m.dense.0 * 2.5);
    let bin = FS as f64 / n as f64;
    let (k0, k1) = ((f0 as f64 / bin) as usize, (f1 as f64 / bin) as usize);
    let mut s = 0.0;
    for k in k0..k1 {
        s += (re[k] * re[k] + im[k] * im[k]).sqrt();
    }
    let dense = (s / (k1 - k0) as f64) as f32;
    // the dense part sits about 4 dB under the modal peaks' mean (the radiation falls off past the modes)
    0.63 * modal / dense.max(1e-9)
}
