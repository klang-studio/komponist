//! The two polarizations share the fret, but have different losses and tuning.
mod waveguide;
use crate::{
    builds::Def,
    device::{Params, Wire::*},
    dsp::*,
    excite::Strike,
    fretboard::{Articulation, Attack},
};
use waveguide::*;
pub struct StringVoice {
    def: Def,
    nylon: bool,
    v: Pol,
    h: Pol,
    dc: DcBlock,
    period: f32,
    samples_per_mm: f32,
    open: (u8, u8),
    released: bool,
    fixed: [f32; 2],
    slide: f32,
    elapsed: u32,
    duration: u32,
    steps: u8,
    contact: Option<(f32, f32, u32)>,
    tension: f32,
    obstacle: f32,
    pub played: bool,
    pub fret: u8,
}
impl StringVoice {
    pub fn new(def: Def, nylon: bool) -> Self {
        Self {
            def,
            nylon,
            v: Pol::new(1024),
            h: Pol::new(1024),
            dc: DcBlock::new(5.),
            period: 0.,
            samples_per_mm: 0.,
            open: (0, 0),
            released: false,
            fixed: [0.; 2],
            slide: 0.,
            elapsed: 0,
            duration: 0,
            steps: 0,
            contact: None,
            tension: 0.,
            obstacle: 0.,
            played: false,
            fret: 0,
        }
    }
    pub fn reset(&mut self) {
        self.v.clear();
        self.h.clear();
        self.dc = DcBlock::new(5.);
        self.played = false;
        self.released = false;
        self.contact = None;
        self.obstacle = 0.;
        self.tension = 0.;
        self.duration = 0;
        self.fret = 0;
    }
    pub fn standard_key(&self) -> u8 {
        self.def.key
    }
    pub fn set_def(&mut self, def: Def) {
        self.def = def;
    }
    #[inline]
    pub fn sleeping(&self) -> bool {
        self.v.sleeping && self.h.sleeping
    }
    #[inline]
    pub fn pickup(&self, mm: f32, horizontal: f32) -> f32 {
        let q = mm * self.samples_per_mm;
        self.v.at_pos(q) + horizontal * self.h.at_pos(q)
    }

    pub fn wound(&self) -> bool {
        self.def.wound
    }
    pub fn level(&self) -> f32 {
        self.v.energy.sqrt()
    }
    fn design(&mut self, decay: f32, upper: f32, instant: bool) {
        let f = FS / self.period;
        let w = (TAU * f / FS) as f64;
        let x = (self.fret as f32 / 4.).min(6.);
        let i = (x as usize).min(5);
        let table = self.def.dispersion;
        let c = table[i] + (x - i as f32) * (table[i + 1] - table[i]);
        let nd = self.def.sections;
        let phase = |w| nd as f64 * ap1_delay(c as f64, w);
        let pass = self.period - (phase(w) - phase((TAU * 2000. / FS) as f64)) as f32;
        for (i, pol) in [&mut self.v, &mut self.h].into_iter().enumerate() {
            let (t, h) = if i == 0 {
                (decay, upper)
            } else {
                (1.5 * decay, 1.25 * upper)
            };
            let (g, a) = loss(f, t, h, pass);
            pol.set_loss(g, a, instant);
            pol.set_dispersion(nd, c);
            let fixed = loss_delay(a as f64, w) + phase(w);
            let frac = (self.period as f64 - fixed).rem_euclid(1.);
            self.fixed[i] = (fixed + lagrange_resp(frac, w).0 - frac) as f32;
            pol.set_delay((self.period - self.fixed[i]).max(8.));
        }
    }
    pub fn tune_open(&mut self, key: u8, capo: u8, p: &Params) {
        self.open = (key, capo);
        self.tune(key, capo, p);
    }
    pub fn make_passive(&mut self, p: &Params) {
        self.reset();
        self.tune(self.open.0, self.open.1, p);
    }
    pub fn release_finished(&self) -> bool {
        self.released && self.sleeping()
    }
    // Preserve the current articulation's losses and any slide in progress.
    pub fn retune(&mut self, ratio: f32) {
        self.period *= ratio;
        self.samples_per_mm *= ratio;
        self.slide *= ratio;
    }
    #[cfg(test)]
    pub fn period(&self) -> f32 {
        self.period
    }
    fn tune(&mut self, key: u8, fret: u8, p: &Params) {
        self.fret = fret;
        let f = p[Tuning] * ((key as f32 - 69. + self.def.detune * 0.01) / 12.).exp2();
        self.period = FS / f;
        self.samples_per_mm = 0.5 * self.period * (fret as f32 / 12.).exp2() / p.scale();
        let d = self.def;
        let scale = (f * (-(fret as f32) / 12.).exp2() / 2000.).ln();
        let power = (d.decay / d.upper).ln() / scale;
        let mut decay = d.decay * (fret as f32 / 12. * power).exp2() * (1. - 0.15 * p[Age]);
        let mut upper = d.upper * (1. - 0.65 * p[Age]);
        if p.slot() == 1 && p[Strum] > 0. {
            decay *= 1.5;
            upper *= 1.25;
        }
        self.design(decay, upper, true);
    }
    pub fn start(&mut self, s: Strike, p: &Params) {
        let old = self.current();
        let active = !self.v.sleeping;
        self.steps = if matches!(s.attack, Attack::Slide { .. }) {
            self.fret.abs_diff(s.fret)
        } else {
            0
        };
        self.tune(s.key, s.fret, p);
        self.played = true;
        self.released = false;
        self.obstacle = 0.;
        self.contact = None;
        self.elapsed = 0;
        self.duration = match s.attack {
            Attack::Slide { duration_us } if active => duration_us * 48 / 1000,
            Attack::Hammer | Attack::PullOff if active => 72,
            _ => 0,
        };
        self.slide = old - self.period;
        match s.attack {
            Attack::Pluck(Articulation::PalmMute) => {
                self.design(0.9 * (1. - 0.8 * p[Mute]), 0.05 - 0.03 * p[Mute], true)
            }
            Attack::Pluck(Articulation::Dead) => self.design(0.025, 0.008, true),
            _ => (),
        }
        let (q, a, lo, hi) = if !active && matches!(s.attack, Attack::Slide { .. }) {
            Strike {
                attack: Attack::Pluck(Articulation::Normal),
                ..s
            }
            .pulse(p, self.period * 0.5)
        } else {
            s.pulse(p, self.period * 0.5)
        };
        let wait = if let Some(partial) = s.partial() {
            self.contact = Some((
                0.5 * self.period / partial,
                1.,
                (6. * self.period).max(1920.) as u32,
            ));
            0
        } else if active && matches!(s.attack, Attack::Pluck(_)) {
            self.contact = Some((q, 0.35, 96));
            96
        } else {
            0
        };
        let delay = wait + if s.second { 96 } else { 0 };
        if a > 0. {
            self.v.excite_after(q, a, lo, hi, delay);
            self.h.excite_after(q, 0.45 * a, lo, hi, delay);
        }
    }
    pub fn release_after_tail(&mut self) {
        self.released = true;
    }
    pub fn damp(&mut self) {
        self.release_after_tail();
        self.design(
            if self.fret == 0 { 0.22 } else { 0.09 },
            if self.fret == 0 { 0.05 } else { 0.03 },
            false,
        );
    }
    fn current(&self) -> f32 {
        if self.elapsed >= self.duration {
            return self.period;
        }
        let t = 1. - self.elapsed as f32 / self.duration as f32;
        self.period + self.slide * t * t * (3. - 2. * t)
    }
    pub fn tick(&mut self, drive: f32, pitch: f32, buzz: f32, frame: u64) -> f32 {
        if drive.abs() > 1e-7 {
            self.v.sleeping = false;
        }
        if self.v.sleeping && self.h.sleeping {
            return 0.;
        }
        self.v.drive = drive;
        if frame & 15 == 0 {
            self.tension = if self.contact.is_some() {
                0.
            } else {
                (if self.nylon { 2. } else { 8. }) * (self.v.energy / self.def.tension_ref).min(2.)
            };
        }
        let period =
            self.current() * pitch * (1. - self.tension * (std::f32::consts::LN_2 / 1200.));
        if self.elapsed < self.duration {
            // A quiet fret tick at each crossing of a slide.
            let steps = u32::from(self.steps);
            if steps != 0
                && (self.elapsed + 1) * steps / self.duration
                    != self.elapsed * steps / self.duration
            {
                self.v
                    .excite_after(self.v.half() - 3., 0.015, 1500., 6000., 0);
            }
            self.elapsed += 1;
        }
        if let Some((q, k, n)) = self.contact {
            for pol in [&mut self.v, &mut self.h] {
                pol.contact(q, k);
            }
            self.contact = (n > 1).then_some((q, k, n - 1));
        }
        if buzz > 0. {
            let q = (self.v.half() - 0.028 * period).round();
            let x = self.v.at_pos(q);
            self.obstacle = 0.9995 * self.obstacle + x;
            let limit = -self.def.buzz_ref * (1. - 0.6 * buzz);
            if self.obstacle < limit && x < 0. {
                self.v.contact(q, 1.);
                self.obstacle = limit;
            }
        }
        let v = self.v.tick((period - self.fixed[0]).max(8.));
        self.h.drive = 0.004 * self.dc.tick(v);
        if self.h.drive.abs() > 1e-7 {
            self.h.sleeping = false;
        }
        let h = self.h.tick((0.9994 * period - self.fixed[1]).max(8.));
        if frame & 63 == 63 {
            self.v.check_sleep(64);
            self.h.check_sleep(64);
        }
        v + 0.45 * h
    }
}
