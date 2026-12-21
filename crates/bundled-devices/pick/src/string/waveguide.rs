//! The string: a digital waveguide loop per polarization.
//!
//! One circular buffer holds both travelling waves of a polarization. Its write point is the nut (or fret) end:
//! the wave travels towards the bridge for the first half of the loop (`ago(0) … ago(M)`), is inverted at the bridge
//! and travels back for the second half (`ago(M) … ago(2M)`, stored with the bridge's sign flip). All linear loop
//! filters (loss, dispersion, the fractional delay) are lumped at the nut end, where the wave re-enters the buffer.
//! With that layout the wave variable at a distance `q` from the bridge is `B[M − q] − B[M + q]`, so the pluck point,
//! the pickups, the harmonic node and the buzz obstacle all sit at real positions on the string. The waves are
//! velocity waves: the pluck injects a smoothed step's derivative (a pulse whose spectrum falls 6 dB/octave above
//! the finger's corner), the bridge force and the magnetic pickup read them directly, and the buzz obstacle
//! integrates them to a displacement.

use crate::dsp::*;
const MAX_AP: usize = 8;
const MAX_EXC: usize = 4;
/// Phase delay (samples) of the first-order allpass (c + z⁻¹)/(1 + c z⁻¹) at angular frequency w.
pub fn ap1_delay(c: f64, w: f64) -> f64 {
    // arg(c + e^{-jw}) − arg(1 + c e^{-jw})
    let n = (-(w.sin())).atan2(c + w.cos());
    let d = (-(c * w.sin())).atan2(1.0 + c * w.cos());
    -(n - d) / w
}
/// Phase delay of the loss filter g(1+a)/(1 + a z⁻¹).
pub fn loss_delay(a: f64, w: f64) -> f64 {
    (-(a * w.sin())).atan2(1.0 + a * w.cos()) / w
}
pub fn loss_mag(g: f64, a: f64, w: f64) -> f64 {
    let (re, im) = (1.0 + a * w.cos(), -a * w.sin());
    g * (1.0 + a) / (re * re + im * im).sqrt()
}
/// Lagrange-3 coefficients for the points −1, 0, 1, 2 at fraction f.
#[inline]
pub fn lagrange(f: f32) -> [f32; 4] {
    let fm1 = f - 1.0;
    let fm2 = f - 2.0;
    let fp1 = f + 1.0;
    [
        -f * fm1 * fm2 * (1.0 / 6.0),
        fp1 * fm1 * fm2 * 0.5,
        -fp1 * f * fm2 * 0.5,
        fp1 * f * fm1 * (1.0 / 6.0),
    ]
}
/// Phase delay and magnitude of the Lagrange read at fraction f (relative to the point 0).
pub fn lagrange_resp(f: f64, w: f64) -> (f64, f64) {
    let c = lagrange(f as f32);
    let (mut re, mut im) = (0.0, 0.0);
    for (k, &v) in c.iter().enumerate() {
        let t = (k as f64) - 1.0;
        re += v as f64 * (w * t).cos();
        im -= v as f64 * (w * t).sin();
    }
    (-(im.atan2(re)) / w, (re * re + im * im).sqrt())
}

/// Match both magnitudes directly. Squaring the ratio gives a quadratic
/// in the one-pole coefficient. The small root keeps the filter stable.
pub fn loss(f: f32, t0: f32, th: f32, pass: f32) -> (f32, f32) {
    let w = std::f64::consts::TAU * f as f64 / FS as f64;
    let wh = std::f64::consts::TAU * 2000. / FS as f64;
    let m = 10f64.powf(-3. / (f * t0) as f64);
    let high = 10f64.powf(-3. * pass as f64 / (FS * th.min(t0)) as f64);
    let r = (high / m).min(1.).powi(2);
    let b = w.cos() - r * wh.cos();
    let a = (-(1. - r) / (b + (b * b - (1. - r).powi(2)).max(0.).sqrt())).clamp(-0.95, 0.);
    ((m / loss_mag(1., a, w)).min(0.99995) as f32, a as f32)
}
#[derive(Clone)]
pub struct Exc {
    /// Two one-pole low-passes in series shape an impulse into the pluck.
    a1: f32,
    a2: f32,
    s1: f32,
    s2: f32,
    amp: f32,
    started: bool,
    /// Samples to wait before the pulse starts (plectrum contact on a sounding string).
    pub wait: u32,
    left: u32,
    /// Distance from the bridge in samples (scaled with the open string, constant over frets).
    pub q: f32,
}

#[derive(Clone)]
pub struct Pol {
    buf: Vec<f32>,
    mask: usize,
    w: usize,
    /// Buffer delay of the loop (samples): the whole period minus the loss and dispersion delays.
    d: f32,
    offset: usize,
    weights: [f32; 4],
    exciting: bool,
    g: f32,
    a: f32,
    gt: f32,
    at: f32,
    lp: f32,
    nd: usize,
    c: f32,
    apx: [f32; MAX_AP],
    apy: [f32; MAX_AP],
    exc: [Option<Exc>; MAX_EXC],
    /// Bridge input from outside (coupling, sympathetic drive), added where the wave leaves the bridge.
    pub drive: f32,
    pub energy: f32,
    pub sleeping: bool,
    quiet: u32,
}

impl Pol {
    pub fn new(max_period: usize) -> Self {
        let n = (max_period + 16).next_power_of_two();
        Pol {
            buf: vec![0.0; n],
            mask: n - 1,
            w: 0,
            d: 100.0,
            offset: 99,
            weights: lagrange(0.),
            exciting: false,
            g: 0.99,
            a: -0.1,
            gt: 0.99,
            at: -0.1,
            lp: 0.0,
            nd: 0,
            c: 0.0,
            apx: [0.0; MAX_AP],
            apy: [0.0; MAX_AP],
            exc: Default::default(),
            drive: 0.0,
            energy: 0.0,
            sleeping: true,
            quiet: 0,
        }
    }
    #[inline]
    fn ago(&self, i: usize) -> f32 {
        self.buf[self.w.wrapping_sub(i) & self.mask]
    }
    #[inline]
    fn add_ago(&mut self, i: usize, v: f32) {
        let k = self.w.wrapping_sub(i) & self.mask;
        self.buf[k] += v;
    }
    pub fn set_loss(&mut self, g: f32, a: f32, immediate: bool) {
        self.gt = g;
        self.at = a;
        if immediate {
            self.g = g;
            self.a = a;
        }
    }
    pub fn set_dispersion(&mut self, nd: usize, c: f32) {
        self.nd = nd.min(MAX_AP);
        self.c = c;
    }
    /// Half the loop: the distance bridge → nut in samples.
    #[inline]
    pub fn half(&self) -> f32 {
        0.5 * self.d
    }
    /// Displacement at q samples from the bridge (linear between samples).
    #[inline]
    pub fn at_pos(&self, q: f32) -> f32 {
        let m = self.half();
        let q = q.clamp(0.5, m - 1.5);
        let i1 = m - q;
        let i2 = m + q;
        let lin = |s: &Self, x: f32| {
            let i = x as usize;
            let f = x - i as f32;
            s.ago(i) * (1.0 - f) + s.ago(i + 1) * f
        };
        lin(self, i1) - lin(self, i2)
    }
    /// Apply the transpose of the interpolating read. This removes
    /// energy even when neither travelling wave lands on a sample.
    pub fn contact(&mut self, q: f32, strength: f32) {
        let m = self.half();
        let q = q.clamp(1., m - 2.);
        let change = 0.5 * strength * self.at_pos(q);
        for (x, delta) in [(m - q, -change), (m + q, change)] {
            let i = x as usize;
            let f = x - i as f32;
            self.add_ago(i, (1. - f) * delta);
            self.add_ago(i + 1, f * delta);
        }
    }
    pub fn add_pos(&mut self, q: f32, v: f32) {
        let m = self.half();
        let q = q.clamp(1.0, m - 2.0);
        let i1 = (m - q).round() as usize;
        let i2 = (m + q).round() as usize;
        self.add_ago(i1, 0.5 * v);
        self.add_ago(i2, -0.5 * v);
    }
    pub fn excite_after(&mut self, q: f32, amp: f32, fc_lo: f32, fc_hi: f32, wait: u32) {
        let a1 = 1.0 - (-TAU * fc_lo / FS).exp();
        let a2 = 1.0 - (-TAU * fc_hi / FS).exp();
        // The pulse's area is `amp` (unit DC gain), its width follows the two corners.
        let e = Exc {
            a1,
            a2,
            s1: 0.0,
            s2: 0.0,
            amp,
            started: false,
            wait: 0,
            left: (6.0 * FS / fc_lo.min(fc_hi)) as u32 + 8,
            q,
        };
        // replace the oldest slot
        let slot = self.exc.iter().position(|x| x.is_none()).unwrap_or(0);
        self.exciting = true;
        self.exc[slot] = Some(Exc { wait, ..e });
        self.sleeping = false;
        self.quiet = 0;
    }
    pub fn clear(&mut self) {
        self.buf.iter_mut().for_each(|x| *x = 0.0);
        self.lp = 0.0;
        self.apx = [0.0; MAX_AP];
        self.apy = [0.0; MAX_AP];
        self.drive = 0.;
        self.quiet = 0;
        self.exciting = false;
        self.exc = Default::default();
        self.energy = 0.0;
        self.sleeping = true;
    }
    // Tension changes every 16 frames. Reuse the exact interpolation kernel
    // between changes, but follow slides and pitch modulation sample by sample.
    #[inline]
    pub fn set_delay(&mut self, d: f32) {
        if self.d != d {
            self.d = d;
            let r = d - 1.;
            self.offset = r as usize;
            self.weights = lagrange(r - self.offset as f32);
        }
    }
    /// One sample. `d` is the buffer delay to realise this sample (modulated by the caller).
    #[inline]
    pub fn tick(&mut self, d: f32) -> f32 {
        self.set_delay(d);
        if self.drive.abs() >= 1e-7 {
            self.quiet = 0;
        }
        // Coefficient glide (damping, palm mute): ~2 ms.
        self.g += 0.01 * (self.gt - self.g);
        self.a += 0.01 * (self.at - self.a);
        let x = {
            // Delay d with read-before-push: index d − 1 (points around it).
            let i = self.offset;
            let c = self.weights;
            c[0] * self.ago(i - 1)
                + c[1] * self.ago(i)
                + c[2] * self.ago(i + 1)
                + c[3] * self.ago(i + 2)
        };
        // Bridge reflection carries the outside drive; the loss and dispersion filters follow.
        let x = x + self.drive;
        self.lp = self.g * (1.0 + self.a) * x - self.a * self.lp;
        let mut y = self.lp;
        for k in 0..self.nd {
            let o = self.c * y + self.apx[k] - self.c * self.apy[k];
            self.apx[k] = y;
            self.apy[k] = o;
            y = o;
        }
        self.w = (self.w + 1) & self.mask;
        self.buf[self.w] = y;
        if self.exciting {
            self.inject();
        }
        self.energy += 0.002 * (x * x - self.energy);
        x
    }
    // Pulses last only a few milliseconds. Keep their slots off the sustain path.
    #[inline(never)]
    fn inject(&mut self) {
        for k in 0..MAX_EXC {
            if let Some(e) = &mut self.exc[k] {
                if e.wait > 0 {
                    e.wait -= 1;
                    continue;
                }
                let imp = if e.started { 0.0 } else { e.amp };
                e.started = true;
                e.s1 += e.a1 * (imp - e.s1);
                e.s2 += e.a2 * (e.s1 - e.s2);
                let v = e.s2;
                let q = e.q;
                e.left -= 1;
                let done = e.left == 0;
                self.add_pos(q, v);
                if done {
                    self.exc[k] = None;
                }
            }
        }
        self.exciting = self.exc.iter().any(Option::is_some);
    }
    /// Sleep test every block: −120 dB and no excitation pending.
    pub fn check_sleep(&mut self, block: u32) {
        if self.sleeping {
            return;
        }
        if self.energy < 1e-12 && !self.exciting && self.drive.abs() < 1e-7 {
            self.quiet += block;
            // A short pulse can still be travelling to the loop read head.
            // Discount the partial first block, then wait one full delay.
            if self.quiet >= (self.d.ceil() as u32 + block).max(128) {
                self.clear();
            }
        } else {
            self.quiet = 0;
        }
    }
}

#[test]
fn delay_tracks_fractional_slides_and_delayed_plucks() {
    let mut pol = Pol::new(128);
    pol.excite_after(12., 1., 1500., 6000., 0);
    pol.excite_after(18., 0.5, 2000., 7000., 300);
    let mut peak = 0.0_f32;
    for frame in 0..1024 {
        // Hold the initial pitch, slide through integer delays, then hold again.
        let delay = 100. - (frame as f32 - 256.).clamp(0., 512.) / 16.;
        let r = delay - 1.;
        let i = r as usize;
        let expected = lagrange(r.fract())
            .into_iter()
            .enumerate()
            .map(|(k, weight)| weight * pol.ago(i + k - 1))
            .sum::<f32>();
        let sample = pol.tick(delay);
        assert_eq!(sample, expected);
        peak = peak.max(sample.abs());
        assert_eq!(pol.exciting, pol.exc.iter().any(Option::is_some));
    }
    assert!(peak > 0.001);
    assert!(!pol.exciting);
    pol.excite_after(10., 1., 1500., 6000., 2);
    pol.clear();
    assert!(!pol.exciting);
    assert_eq!(pol.tick(100.), 0.);
}
