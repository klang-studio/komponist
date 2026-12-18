//! The analog snare.

use super::Hit;
use crate::filter::{Biquad, Decim2, Rng, Svf, semis, svf_g, t60_coef};
use crate::grid::Span;

/// Two tuned resonators plus band-limited noise with its own envelope.
pub struct AnalogSnare {
    fs: f32,
    pub f1: f32,
    pub interval: f32,
    pub decay: f32,
    pub noise: f32,
    pub noise_decay: f32,
    /// Brightness in octaves (shifts the noise band).
    pub bright: f32,
    svf: [Svf; 2],
    rim: [Svf; 2],
    k: [f32; 2],
    g: [f32; 2],
    rg: [f32; 2],
    rk: [f32; 2],
    trig_left: f32,
    trig_amp: [f32; 2],
    rim_left: f32,
    rim_amp: f32,
    noise_env: f32,
    noise_c: f32,
    hp: Biquad,
    lp: Biquad,
    dec: Decim2,
    rng: Rng,
    /// The generator's state at construction: a reset restarts it there.
    rng_start: Rng,
    awake: bool,
    /// The output's peak in the current cell so far ([`crate::grid`]).
    cell_peak: f32,
}

impl AnalogSnare {
    pub fn new(fs: f32, seed: u32) -> Self {
        Decim2::prepare();
        AnalogSnare {
            fs,
            f1: 185.0,
            interval: 1.62,
            decay: 0.14,
            noise: 0.8,
            noise_decay: 0.17,
            bright: 0.0,
            svf: [Svf::default(); 2],
            rim: [Svf::default(); 2],
            k: [1.0; 2],
            g: [0.0; 2],
            rg: [0.0; 2],
            rk: [1.0; 2],
            trig_left: 0.0,
            trig_amp: [0.0; 2],
            rim_left: 0.0,
            rim_amp: 0.0,
            noise_env: 0.0,
            noise_c: 0.0,
            hp: Biquad::default(),
            lp: Biquad::default(),
            dec: Decim2::default(),
            rng: Rng::new(seed),
            rng_start: Rng::new(seed),
            awake: false,
            cell_peak: 0.0,
        }
    }

    pub fn strike(&mut self, hit: Hit, vel: f32) {
        let v = vel.clamp(0.01, 1.0);
        let fs2 = 2.0 * self.fs;
        self.awake = true;
        // A cross-stick strikes only the rim: the body and the noise ring on as the last hit or
        // rimshot tuned them.
        let noise_t = match hit {
            Hit::CrossStick => {
                self.rim_left = 0.0006 * fs2;
                self.rim_amp = v;
                None
            }
            Hit::Rimshot => {
                self.trig_left = 0.0008 * fs2;
                self.trig_amp = [v * 1.2, v];
                self.rim_left = 0.0006 * fs2;
                self.rim_amp = v * 0.6;
                self.noise_env += v * 1.1 * self.noise / 0.8;
                Some(self.noise_decay * 0.65)
            }
            _ => {
                self.trig_left = 0.0008 * fs2;
                self.trig_amp = [v, v * 0.7];
                self.noise_env += v * self.noise;
                Some(self.noise_decay)
            }
        };
        if let Some(noise_t) = noise_t {
            self.noise_c = t60_coef(noise_t, self.fs);
            let f = [
                self.f1 * (1.0 + 0.02 * v),
                self.f1 * self.interval * (1.0 + 0.02 * v),
            ];
            let t = [self.decay, self.decay * 0.64];
            for i in 0..2 {
                self.g[i] = svf_g(f[i], fs2);
                self.k[i] = 1.0 / (t[i] * std::f32::consts::PI * f[i] / 6.9).max(0.6);
            }
        }
        let rf = [1720.0, 480.0];
        let rt = [0.03, 0.04];
        for i in 0..2 {
            self.rg[i] = svf_g(rf[i], fs2);
            self.rk[i] = 1.0 / (rt[i] * std::f32::consts::PI * rf[i] / 6.9);
        }
        let b = semis(12.0 * self.bright);
        self.hp.retune(Biquad::highpass(1500.0 * b, 0.7, self.fs));
        self.lp.retune(Biquad::lowpass(
            (8500.0 * b).min(0.45 * self.fs),
            0.6,
            self.fs,
        ));
    }

    /// Adds the frames of `span`; it falls asleep only at a cell's end.
    pub fn render(&mut self, out: &mut [f32], span: Span) {
        if !self.awake {
            return;
        }
        let mut peak = 0.0f32;
        let sat = 1.4f32.tanh();
        for o in out.iter_mut() {
            let mut xs = [0.0f32; 2];
            for x in &mut xs {
                let (ta, tb) = if self.trig_left > 0.0 {
                    self.trig_left -= 1.0;
                    (self.trig_amp[0], self.trig_amp[1])
                } else {
                    (0.0, 0.0)
                };
                let r = if self.rim_left > 0.0 {
                    self.rim_left -= 1.0;
                    self.rim_amp
                } else {
                    0.0
                };
                let a = self.svf[0].run(ta, self.g[0], self.k[0]).1;
                let b = self.svf[1].run(tb, self.g[1], self.k[1]).1;
                let c = self.rim[0].run(r, self.rg[0], self.rk[0]).1
                    + 0.7 * self.rim[1].run(r, self.rg[1], self.rk[1]).1;
                let y = 5.0 * (a + 0.8 * b) + 4.0 * c;
                *x = (1.4 * y).tanh() / sat;
            }
            let tone = self.dec.push(xs[0], xs[1]);
            let nz = if self.noise_env > 1e-6 {
                self.noise_env *= self.noise_c;
                self.lp.run(self.hp.run(self.rng.bi())) * self.noise_env * 1.6
            } else {
                0.0
            };
            let y = tone + nz;
            peak = peak.max(y.abs());
            *o += y;
        }
        self.cell_peak = self.cell_peak.max(peak);
        if !span.last {
            return;
        }
        let peak = std::mem::take(&mut self.cell_peak);
        let e = self.svf[0].energy()
            + self.svf[1].energy()
            + self.rim[0].energy()
            + self.rim[1].energy();
        if peak < 1e-6
            && self.trig_left <= 0.0
            && self.rim_left <= 0.0
            && self.noise_env < 1e-6
            && e < 1e-12
        {
            self.reset();
        }
    }

    pub fn idle(&self) -> bool {
        !self.awake
    }

    pub fn reset(&mut self) {
        self.rng = self.rng_start;
        self.awake = false;
        self.cell_peak = 0.0;
        self.svf = [Svf::default(); 2];
        self.rim = [Svf::default(); 2];
        self.trig_left = 0.0;
        self.rim_left = 0.0;
        self.noise_env = 0.0;
        self.hp.reset();
        self.lp.reset();
        self.dec.reset();
    }
}
