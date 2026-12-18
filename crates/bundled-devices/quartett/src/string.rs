//! Bowed and plucked string: digital waveguide split at the bow point (Smith 1986), bow-string friction junction
//! (friction curve after McIntyre, Schumacher and Woodhouse 1983, or a lumped thermal model after Woodhouse 2003),
//! optional torsional waveguide, stiffness allpass, finger and bridge losses, moving bridge termination (body
//! coupling: sympathetic strings and the wolf). Runs at the string rate `fs` (48 or 96 kHz).

use crate::dsp::*;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Friction {
    Curve,
    Thermal,
    Tempered,
}

/// Bow and finger targets for one string, set at control rate.
#[derive(Clone, Copy, Debug, Default)]
pub struct StringCtl {
    /// Fundamental of the stopped (or open) string, Hz.
    pub f0: f32,
    /// Bow-bridge distance relative to the vibrating length.
    pub beta: f32,
    /// Bow velocity, m/s (sign = bow direction).
    pub v: f32,
    /// Normalised bow force F / (2 Z), m/s.
    pub b: f32,
    /// Finger stops the string (vs open string at the nut).
    pub fingered: bool,
    /// Extra damping (released finger, bow resting): 0 = none, 1 = full.
    pub damp: f32,
}

pub struct BowString {
    pub fs: f32,
    neck: WgDelay,
    bridge: DelayLine<2>,
    tn: WgDelay,
    tb: WgDelay,
    pub torsion: bool,
    pub tor_ratio: f32,
    /// Z / Z_torsion.
    pub tor_zr: f32,
    lb_y: f32,
    ltn_y: f32,
    ltb_y: f32,
    ap: [(f32, f32); 2],
    pub disp: f32,
    gn: f32,
    gb: f32,
    pn: f32,
    pb: f32,
    /// T60 of the open string at 4 kHz (s); the fingered string uses `hi_fingered` × this.
    pub t60_hi: f32,
    pub hi_fingered: f32,
    pub t60_open: f32,
    pub f_open: f32,
    // smoothed controls
    pub ctl: StringCtl,
    f0: f32,
    beta: f32,
    v: f32,
    b: f32,
    damp: f32,
    fing: f32,
    a_f0: f32,
    a_beta: f32,
    a_v: f32,
    a_b: f32,
    a_fing: f32,
    a_damp: f32,
    dn: CubicTap,
    db: CubicTap,
    loss_key: [f32; 9],
    phase_delay: [f32; 2],
    dtn: f32,
    dtb: f32,
    upd: u32,
    pub z: f32,
    pub friction: Friction,
    pub mu_s: f32,
    pub mu_d: f32,
    pub v0: f32,
    stuck: bool,
    contact_time: f32,
    th_f: f32,
    th_b: f32,
    kf: f32,
    cf: f32,
    kb: f32,
    cb: f32,
    pub noise_amp: f32,
    rng: Rng,
    nz1: f32,
    phase: f32,
    drive: f32,
    guide: f32,
    corner: f32,
    pub contact: Option<crate::arco::Contact>,
    pl_n: usize,
    pl_i: usize,
    pl_amp: f32,
    quiet: u32,
    pub asleep: bool,
    pub n: u64,
    // regime monitor (always on, cheap): classifies the interval between major slips against the period
    slip_t0: u64,
    last_major: u64,
    per: f32,
    /// Intervals since the player last read them: shorter than 0.8 P (multiple slip), clean, longer than 1.2 P.
    pub mon: [u32; 3],
}

struct Lines {
    neck: WgDelay,
    bridge: DelayLine<2>,
    tn: WgDelay,
    tb: WgDelay,
}
impl BowString {
    pub fn new(fs: f32, f_open: f32, z: f32, t60_open: f32, disp: f32, seed: u32) -> Self {
        // longest delay: lowest note of the string (open) at this rate, allow an octave down, A4 at 415 Hz and vibrato
        let maxd = (fs / (f_open * 0.45)) as usize + 16;
        let lines = Lines {
            neck: WgDelay::new(maxd),
            bridge: DelayLine::new(maxd / 2 + 8),
            tn: WgDelay::new(maxd / 2 + 8),
            tb: WgDelay::new(maxd / 2 + 8),
        };
        Self::from_lines(fs, f_open, z, t60_open, disp, seed, lines)
    }
    pub fn reset(&mut self, index: u32) {
        let lines = Lines {
            neck: self.neck.cleared(),
            bridge: self.bridge.cleared(),
            tn: self.tn.cleared(),
            tb: self.tb.cleared(),
        };
        let mut fresh = Self::from_lines(
            self.fs,
            self.f_open,
            self.z,
            self.t60_open,
            self.disp,
            31 + index,
            lines,
        );
        fresh.contact = self.contact.take();
        if let Some(bow) = &mut fresh.contact {
            bow.reset(1 ^ (index + 11));
        }
        fresh.friction = self.friction;
        fresh.tor_ratio = self.tor_ratio;
        fresh.noise_amp = self.noise_amp;
        fresh.t60_hi = self.t60_hi;
        fresh.hi_fingered = self.hi_fingered;
        *self = fresh;
    }
    fn from_lines(
        fs: f32,
        f_open: f32,
        z: f32,
        t60_open: f32,
        disp: f32,
        seed: u32,
        lines: Lines,
    ) -> Self {
        let mut s = BowString {
            fs,
            neck: lines.neck,
            bridge: lines.bridge,
            tn: lines.tn,
            tb: lines.tb,
            torsion: false,
            tor_ratio: 4.0,
            tor_zr: 0.4,
            lb_y: 0.0,
            ltn_y: 0.0,
            ltb_y: 0.0,
            ap: [(0.0, 0.0); 2],
            disp,
            gn: 0.99,
            gb: 0.99,
            pn: 0.2,
            pb: 0.2,
            t60_hi: 0.08,
            hi_fingered: 0.7,
            t60_open,
            f_open,
            ctl: StringCtl {
                f0: f_open,
                beta: 0.1,
                v: 0.0,
                b: 0.0,
                fingered: false,
                damp: 0.0,
            },
            f0: f_open,
            beta: 0.1,
            v: 0.0,
            b: 0.0,
            damp: 0.0,
            fing: 0.0,
            a_f0: smoothing(0.0007, fs),
            a_beta: smoothing(0.004, fs),
            a_v: smoothing(0.002, fs),
            a_b: smoothing(0.002, fs),
            a_fing: smoothing(0.003, fs),
            a_damp: smoothing(0.04, fs),
            dn: CubicTap::new(10.),
            db: CubicTap::new(2.),
            loss_key: [f32::NAN; 9],
            phase_delay: [0.; 2],
            dtn: 2.0,
            dtb: 2.0,
            upd: 0,
            z,
            friction: Friction::Curve,
            mu_s: 0.8,
            mu_d: 0.3,
            v0: 0.1,
            stuck: true,
            contact_time: 0.,
            th_f: 0.0,
            th_b: 0.0,
            kf: 0.0,
            cf: 0.0,
            kb: 0.0,
            cb: 0.0,
            noise_amp: 0.0,
            rng: Rng::new(seed),
            nz1: 0.0,
            phase: 0.0,
            drive: 0.0,
            corner: 0.0,
            contact: None,
            guide: 0.65,
            pl_n: 0,
            pl_i: 0,
            pl_amp: 0.0,
            quiet: 0,
            asleep: false,
            n: 0,
            slip_t0: 0,
            last_major: 0,
            per: 100.0,
            mon: [0; 3],
        };
        s.set_thermal(0.1e-3, 5e-3, 6000.);
        s.update_lengths();
        s
    }

    /// Thermal model constants: fast (contact) and bulk time constants, heating rate per second.
    pub fn set_thermal(&mut self, tau_f: f32, tau_b: f32, heat: f32) {
        self.cf = 1.0 / (tau_f * self.fs);
        self.cb = 1.0 / (tau_b * self.fs);
        self.kf = heat / self.fs;
        self.kb = 0.03 * heat / self.fs;
    }

    pub fn pluck(&mut self, amp: f32, width_s: f32, pizzicato: bool) {
        self.pl_n = ((width_s * self.fs) as usize).max(2);
        self.pl_i = 0;
        self.pl_amp = amp;
        // A new pluck releases the damping hand before exciting the string.
        if pizzicato {
            self.damp = 0.0;
            self.f0 = self.ctl.f0;
            self.beta = self.ctl.beta;
            self.update_lengths();
        }
        self.asleep = false;
        self.quiet = 0;
    }

    /// Recompute loss gains and delay lengths from the smoothed controls.
    fn update_lengths(&mut self) {
        let f0 = self.f0.max(10.0);
        let p_total = self.fs / f0;
        self.per = p_total;
        // Idle strings still resonate. Their bow point can move without
        // changing their damping or the phase delay of the loss filters.
        let key = [
            f0,
            self.damp,
            self.fing,
            self.f_open,
            self.t60_open,
            self.t60_hi,
            self.hi_fingered,
            self.disp,
            self.fs,
        ];
        if self.loss_key != key {
            self.loss_key = key;
            // decay: T60 shrinks with pitch above the open string, and with the finger
            // Losses per second, not per reflection: T60 at low frequencies and at 4 kHz give the one-pole loss filter
            // for one round trip (period P), applied at the bridge.
            let damp = 1.0 - 0.97 * self.damp;
            let t60_lo =
                self.t60_open * (self.f_open / f0).powf(0.5) * (1.0 - 0.45 * self.fing) * damp;
            let t60_hi = (self.t60_hi * (1.0 - (1.0 - self.hi_fingered) * self.fing) * damp)
                .min(t60_lo * 0.9);
            let per = 1.0 / f0;
            let g0 = 10f32.powf(-3.0 * per / t60_lo.max(0.005));
            let g1 = 10f32.powf(-3.0 * per / t60_hi.max(0.004));
            let r = (g1 / g0).clamp(1e-4, 0.9999);
            let c = (TAU * 4000.0 / self.fs).cos();
            let a = r * r - 1.0;
            let bq = 2.0 - 2.0 * r * r * c;
            let disc = (bq * bq - 4.0 * a * a).max(0.0);
            let p1 = (-bq + disc.sqrt()) / (2.0 * a);
            let p2 = (-bq - disc.sqrt()) / (2.0 * a);
            let p = if (0.0..1.0).contains(&p1) { p1 } else { p2 };
            self.gb = g0;
            self.pb = p.clamp(0.0, 0.995);
            self.gn = 1.0;
            self.pn = 0.0;
            let pd_n = 2.0 * allpass1_phase_delay(self.disp, f0, self.fs);
            let pd_b = lossfilt_phase_delay(self.pb, f0, self.fs);
            self.phase_delay = [pd_n, pd_b];
        }
        let [pd_n, pd_b] = self.phase_delay;
        let beta = self.beta.clamp(0.02, 0.5);
        let db = ((beta * p_total - pd_b) * 0.5).max(2.0);
        let dn = (p_total - 2.0 * db - pd_b - pd_n).max(2.0);
        self.db = CubicTap::new(db);
        self.dn = CubicTap::new(dn);
        self.dtn = (dn / self.tor_ratio).max(2.0);
        self.dtb = (2.0 * db / self.tor_ratio).max(2.0);
    }

    #[inline]
    fn noise(&mut self) -> f32 {
        // first difference of white noise: a bright grain
        let w = self.rng.bi();
        let y = w - self.nz1;
        self.nz1 = w;
        y
    }

    #[inline]
    fn slip_start(&mut self) {
        self.slip_t0 = self.n;
    }

    #[inline]
    fn slip_end(&mut self) {
        if (self.n - self.slip_t0) as f32 >= 0.025 * self.per {
            let iv = (self.slip_t0 - self.last_major) as f32;
            let k = if iv < 0.8 * self.per {
                0
            } else if iv <= 1.2 * self.per {
                1
            } else {
                2
            };
            self.mon[k] = self.mon[k].saturating_add(1);
            self.last_major = self.slip_t0;
        }
    }

    #[inline]
    fn solve<const MEMORY: bool>(&mut self, u: f32, b: f32) -> f32 {
        let friction = if MEMORY {
            Friction::Curve
        } else {
            self.friction
        };
        let tempered = friction == Friction::Tempered;
        if tempered {
            // Cool the contact between strokes as well as during sticking.
            self.th_f *= 1. - self.cf;
            self.th_b *= 1. - self.cb;
            if b < 0.02 {
                self.contact_time = 0.;
            } else {
                self.contact_time += 1. / self.fs;
            }
        }
        if b <= 1e-7 {
            self.stuck = false;
            return 0.0;
        }
        let a = u.abs();
        let s = if u >= 0.0 { 1.0 } else { -1.0 };
        let dmu = self.mu_s - self.mu_d;
        // Blend the slip laws in the contact itself, before the waveguide.
        let mix = if tempered {
            ((self.contact_time - 0.024) / 0.035).clamp(0., 1.)
        } else {
            1.
        };
        let mu_hot = if tempered {
            let heat = self.th_f + self.th_b;
            self.mu_d + dmu / (1. + heat * heat)
        } else {
            self.mu_s
        };
        let mu_s = mu_hot + mix * (self.mu_s - mu_hot);
        let mu_d = if mix == 1. {
            self.mu_d
        } else {
            mu_hot + mix * (self.mu_d - mu_hot)
        };
        let dmu = mix * dmu;
        match friction {
            Friction::Curve | Friction::Tempered => {
                let stick_ok = a <= b * mu_s;
                // A stuck contact stays stuck inside the static friction cone.
                if stick_ok && self.stuck {
                    return u;
                }
                let c = a - b * mu_d;
                let v0 = self.v0;
                let disc = (v0 - c) * (v0 - c) + 4.0 * v0 * (c - b * dmu);
                let mut x = -1.0;
                if disc >= 0.0 {
                    x = 0.5 * ((c - v0) + disc.sqrt());
                }
                let slip = if stick_ok {
                    x > 0.0 && !self.stuck
                } else {
                    true
                };
                if !slip {
                    if !self.stuck {
                        self.slip_end();
                    }
                    self.stuck = true;
                    return u;
                }
                if self.stuck {
                    self.slip_start();
                }
                self.stuck = false;
                let x = x.max(0.0);
                let nz = self.noise_amp * self.noise();
                let mu = mu_d + dmu * v0 / (v0 + x) + nz;
                if tempered {
                    let power = b * mu * x;
                    self.th_f += self.kf * power;
                    self.th_b += self.kb * power;
                }
                s * b * mu
            }
            Friction::Thermal => {
                let th = self.th_f + self.th_b;
                let mu = self.mu_d + dmu / (1.0 + th * th);
                let heat;
                let d = if a <= b * mu {
                    if !self.stuck {
                        self.slip_end();
                    }
                    self.stuck = true;
                    heat = 0.0;
                    u
                } else {
                    if self.stuck {
                        self.slip_start();
                    }
                    self.stuck = false;
                    let x = a - b * mu;
                    heat = b * mu * x;
                    let nz = self.noise_amp * self.noise();
                    s * b * (mu + nz)
                };
                self.th_f += self.kf * heat - self.cf * self.th_f;
                self.th_b += self.kb * heat - self.cb * self.th_b;
                d
            }
        }
    }

    /// One sample at the string rate. `v_br` is the bridge velocity (m/s). Returns the force on the bridge (N).
    // The specialised path is selected once for the 2x bowed bass.
    #[inline(always)]
    pub(crate) fn advance<const MEMORY: bool>(&mut self, v_br: f32) -> f32 {
        self.n += 1;
        let c = self.ctl;
        let active = c.b > 0.0 || self.pl_n > 0;
        if self.asleep {
            if !active && v_br.abs() < 1e-7 {
                return 0.0;
            }
            self.asleep = false;
            self.quiet = 0;
        }
        // control smoothing
        self.f0 += self.a_f0 * (c.f0 - self.f0);
        self.beta += self.a_beta * (c.beta - self.beta);
        self.v += self.a_v * (c.v - self.v);
        self.b += self.a_b * (c.b - self.b);
        // a lifted finger or a resting bow damps over about 40 ms, not at once
        self.damp += self.a_damp * (c.damp - self.damp);
        let ft = if c.fingered { 1.0 } else { 0.0 };
        self.fing += self.a_fing * (ft - self.fing);
        self.upd += 1;
        if self.upd >= 8 {
            self.upd = 0;
            self.update_lengths();
        }
        // reads
        let [arr_br, vin_b] = self.bridge.interpolate(self.db);
        let mut x = self.neck.sample(self.dn);
        // stiffness: two first-order allpasses in the neck path
        for k in 0..2 {
            let (x1, y1) = self.ap[k];
            let y = self.disp * x + x1 - self.disp * y1;
            self.ap[k] = (x, y);
            x = y;
        }
        let vin_n = -x;
        // bridge: moving termination
        self.lb_y = self.gb * ((1.0 - self.pb) * arr_br + self.pb * self.lb_y);
        let la = self.lb_y;
        let v_out_br = v_br - la;
        let force = self.z * (2.0 * la - v_br);
        // bow junction
        let vh = vin_b + vin_n;
        let (mut d_tr, d_t, tin_n, tin_b);
        if !MEMORY && self.torsion {
            let gt = 0.92;
            self.ltn_y = 0.5 * (self.tn.read(self.dtn) + self.ltn_y);
            self.ltb_y = 0.5 * (self.tb.read(self.dtb) + self.ltb_y);
            tin_n = -gt * self.ltn_y;
            tin_b = -gt * self.ltb_y;
            let k = 1.0 + self.tor_zr;
            let dt = self.solve::<MEMORY>(self.v - (vh + tin_n + tin_b), self.b * k);
            d_tr = dt / k;
            d_t = dt * self.tor_zr / k;
        } else {
            tin_n = 0.0;
            tin_b = 0.0;
            d_t = 0.0;
            d_tr = self.solve::<MEMORY>(self.v - vh, self.b);
        }
        if self.pl_n > 0 {
            let ph = PI * (self.pl_i as f32 + 0.5) / self.pl_n as f32;
            d_tr += self.pl_amp * ph.sin();
            self.pl_i += 1;
            if self.pl_i >= self.pl_n {
                self.pl_n = 0;
            }
        }

        // Stabilise the outgoing wave against a travelling Helmholtz corner.
        // Over a round trip to the bridge (beta periods) its ramp rises by the bow speed.
        self.phase += self.f0 / if MEMORY { 2. * FS } else { self.fs };
        if self.phase >= 1.0 {
            self.phase -= 1.0;
        }
        let v = self.v;
        let beta = self.beta;
        let engaged = (self.b * beta / (1.3 * v.abs() + 0.005)).min(1.0);
        self.drive += self.a_v * (engaged - self.drive);
        let ramp = (self.phase - 0.5) * v / beta;
        self.corner += 0.39 * (ramp - self.corner);
        let free = vin_n + d_tr;
        let g = self.guide * self.drive;
        self.neck.push(vin_b + d_tr);
        let outgoing = match &mut self.contact {
            Some(bow) => bow.outgoing(free, self.corner, self.f0, v, self.drive),
            None => free + g * (self.corner - free),
        };
        self.bridge.write([outgoing, v_out_br]);
        if !MEMORY && self.torsion {
            self.tn.push(tin_b + d_t);
            self.tb.push(tin_n + d_t);
        }
        // sleep
        if !active && force.abs() < 1e-7 && vh.abs() < 1e-7 {
            self.quiet += 1;
            if self.quiet > 256 {
                self.asleep = true;
            }
        } else {
            self.quiet = 0;
        }
        force
    }
}

#[test]
fn cached_lengths_match_fresh_filter_design() {
    let mut s = BowString::new(96000., 110., 1., 4., 0.1, 1);
    let design = |s: &mut BowString| {
        s.update_lengths();
        let mut line = WgDelay::new(2048);
        for i in 0..2048 {
            line.push((i as f32 * 0.17).sin());
        }
        [
            s.gb,
            s.pb,
            line.sample(s.db),
            line.sample(s.dn),
            s.dtn,
            s.dtb,
        ]
        .map(f32::to_bits)
    };
    for i in 0..12 {
        match i {
            0 => s.f0 = 155.,
            1 => s.beta = 0.12,
            2 => s.damp = 0.2,
            3 => s.fing = 0.7,
            4 => s.f_open = 98.,
            5 => s.t60_open = 3.,
            6 => s.t60_hi = 0.22,
            7 => s.hi_fingered = 0.7,
            8 => s.disp = 0.2,
            9 => s.fs = 48000.,
            10 => s.tor_ratio = 2.2,
            _ => s.f0 = 119.,
        }
        let cached = design(&mut s);
        s.loss_key = [f32::NAN; 9];
        assert_eq!(cached, design(&mut s), "step {i}");
    }
}
