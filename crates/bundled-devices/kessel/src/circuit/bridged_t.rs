//! The bridged-T drum of the analog kick and toms.

use crate::filter::{Biquad, Decim2, Rng, Svf, svf_g, t60_coef};
use crate::grid::Span;

/// Trigger pulse, resonator with pitch envelope, clipping, tone. Kick and toms.
pub struct BridgedT {
    fs: f32,
    pub f0: f32,
    pub decay: f32,
    /// Pitch envelope depth as a frequency factor minus 1.
    pub depth: f32,
    pub time: f32,
    pub click: f32,
    pub drive: f32,
    pub noise: f32,
    pub tone: f32,
    svf: Svf,
    vel: f32,
    trig_left: f32,
    pe: f32,
    pe_c: f32,
    noise_env: f32,
    noise_c: f32,
    noise_bp: Biquad,
    tone_lp: Biquad,
    dec: Decim2,
    rng: Rng,
    /// The generator's state at construction: a reset restarts it there.
    rng_start: Rng,
    awake: bool,
    /// The output's peak in the current cell so far ([`crate::grid`]).
    cell_peak: f32,
}

impl BridgedT {
    pub fn new(fs: f32, seed: u32) -> Self {
        Decim2::prepare();
        BridgedT {
            fs,
            f0: 49.0,
            decay: 0.65,
            depth: 1.6,
            time: 0.012,
            click: 0.35,
            drive: 1.6,
            noise: 0.0,
            tone: 5500.0,
            svf: Svf::default(),
            vel: 0.0,
            trig_left: 0.0,
            pe: 0.0,
            pe_c: 0.0,
            noise_env: 0.0,
            noise_c: 0.0,
            noise_bp: Biquad::default(),
            tone_lp: Biquad::default(),
            dec: Decim2::default(),
            rng: Rng::new(seed),
            rng_start: Rng::new(seed),
            awake: false,
            cell_peak: 0.0,
        }
    }

    pub fn strike(&mut self, vel: f32) {
        let fs2 = 2.0 * self.fs;
        self.vel = vel.clamp(0.01, 1.0);
        self.trig_left = 0.001 * fs2;
        self.pe = 1.0;
        self.pe_c = (-1.0 / (self.time.max(1e-4) * fs2)).exp();
        self.noise_c = t60_coef(0.06, fs2);
        self.noise_bp
            .retune(Biquad::bandpass(self.f0 * 3.0, 0.8, fs2));
        self.tone_lp
            .retune(Biquad::lowpass(self.tone, 0.707, self.fs));
        self.noise_env += self.noise * self.vel;
        self.awake = true;
    }

    /// Adds the frames of `span`; it falls asleep only at a cell's end.
    pub fn render(&mut self, out: &mut [f32], span: Span) {
        if !self.awake {
            return;
        }
        let fs2 = 2.0 * self.fs;
        let mut peak = 0.0f32;
        let d = self.drive * (0.6 + 0.6 * self.vel);
        let dn = d.tanh().max(1e-6);
        for o in out.iter_mut() {
            let mut xs = [0.0f32; 2];
            for x in &mut xs {
                // Hard hits sit slightly higher (concept §4.9).
                let f = self.f0 * (1.0 + 0.03 * self.vel) * (1.0 + self.depth * self.vel * self.pe);
                self.pe *= self.pe_c;
                let q = (self.decay * std::f32::consts::PI * f / 6.907_755).max(0.6);
                let trig = if self.trig_left > 0.0 {
                    self.trig_left -= 1.0;
                    self.vel
                } else {
                    0.0
                };
                let (_, bp, _) = self.svf.run(trig, svf_g(f, fs2), 1.0 / q);
                let nz = if self.noise_env > 1e-6 {
                    self.noise_env *= self.noise_c;
                    self.noise_bp.run(self.rng.bi()) * self.noise_env
                } else {
                    0.0
                };
                let y = bp * 6.0 + trig * self.click + nz;
                *x = (d * y).tanh() / dn;
            }
            let y = self.tone_lp.run(self.dec.push(xs[0], xs[1]));
            peak = peak.max(y.abs());
            *o += y;
        }
        self.cell_peak = self.cell_peak.max(peak);
        if !span.last {
            return;
        }
        let peak = std::mem::take(&mut self.cell_peak);
        if peak < 1e-6
            && self.trig_left <= 0.0
            && self.svf.energy() < 1e-12
            && self.noise_env < 1e-6
        {
            self.awake = false;
            self.svf.reset();
            self.noise_env = 0.0;
            self.tone_lp.reset();
            self.noise_bp.reset();
            self.dec.reset();
        }
    }

    pub fn idle(&self) -> bool {
        !self.awake
    }

    pub fn reset(&mut self) {
        self.rng = self.rng_start;
        self.awake = false;
        self.cell_peak = 0.0;
        self.svf.reset();
        self.noise_env = 0.0;
        self.trig_left = 0.0;
        self.tone_lp.reset();
        self.noise_bp.reset();
        self.dec.reset();
    }
}
