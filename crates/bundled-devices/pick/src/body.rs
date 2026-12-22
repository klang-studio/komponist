//! Low body resonances and a Householder feedback delay network for the diffuse upper band.
use crate::{
    builds,
    device::{Params, Wire::*},
    dsp::*,
};
struct Fdn {
    lines: [Vec<f32>; 8],
    pos: [usize; 8],
    g: [f32; 8],
    lp: [f32; 8],
    pole: f32,
}
impl Fdn {
    pub fn new(tail: f32, warmth: f32) -> Self {
        let len = [113usize, 167, 229, 293, 359, 431, 503, 587];
        let g = len.map(|n| 10f32.powf(-3.0 * n as f32 / (tail * FS)));
        let lines = len.map(|n| vec![0.0; n]);
        Fdn {
            lines,
            pos: [0; 8],
            g,
            lp: [0.0; 8],
            pole: 1.0 - (-TAU * warmth / FS).exp(),
        }
    }
    #[inline]
    pub fn tick(&mut self, x: f32) -> [f32; 2] {
        let mut t = [0f32; 8];
        for (i, sample) in t.iter_mut().enumerate() {
            // The slot about to be overwritten holds the sample from one full line length ago.
            let y = self.lines[i][self.pos[i]] * self.g[i];
            self.lp[i] += self.pole * (y - self.lp[i]);
            *sample = self.lp[i];
        }
        let feedback = klang_dsp::matrix::householder8(t);
        for (i, sample) in feedback.iter().enumerate() {
            let p = self.pos[i];
            self.lines[i][p] = *sample + x;
            self.pos[i] = if p + 1 == self.lines[i].len() {
                0
            } else {
                p + 1
            };
        }
        [
            0.5 * (t[0] - t[2] + t[4] - t[6]),
            0.5 * (t[1] - t[3] + t[5] - t[7]),
        ]
    }
}
struct Mode {
    cr: f32,
    ci: f32,
    re: f32,
    im: f32,
    input: f32,
    hole: f32,
    neck: f32,
}
pub struct Body {
    nylon: bool,
    twelve: bool,
    early: Vec<f32>,
    head: usize,
    modes: Vec<Mode>,
    fdn: Fdn,
    high: Filter,
    direct: Filter,
    far: [Filter; 2],
}
impl Body {
    pub fn new(build: usize) -> Self {
        let nylon = build == 0;
        let modes = builds::modes(nylon)
            .into_iter()
            .enumerate()
            .map(|(i, m)| {
                let r = (-PI * m.f / (m.q * FS)).exp();
                let (sin, cos) = (TAU * m.f / FS).sin_cos();
                Mode {
                    cr: r * cos,
                    ci: r * sin,
                    re: 0.,
                    im: 0.,
                    input: 2. * (1. - r),
                    hole: undb(m.hole_db) * if i % 3 == 2 { -1. } else { 1. },
                    neck: undb(m.fret_db) * if i % 4 == 1 { -1. } else { 1. },
                }
            })
            .collect();
        Self {
            nylon,
            twelve: build == 2,
            early: vec![0.; 1024],
            head: 0,
            modes,
            fdn: Fdn::new(0.16, 5500.),
            high: Filter::new(Kind::High, 1400., 0.7),
            direct: Filter::new(Kind::High, 900., 0.7),
            far: std::array::from_fn(|_| Filter::new(Kind::Low, 4400., 0.7)),
        }
    }
    pub fn reset(&mut self) {
        self.high.reset();
        self.early.fill(0.);
        self.head = 0;
        self.direct.reset();
        for f in &mut self.far {
            f.reset();
        }
        for m in &mut self.modes {
            m.re = 0.;
            m.im = 0.;
        }
        self.fdn.lp.fill(0.);
        self.fdn.pos.fill(0);
        for l in &mut self.fdn.lines {
            l.fill(0.);
        }
    }
    pub fn tick(&mut self, x: f32, p: &Params) -> [f32; 2] {
        let mut hole = 0.;
        let mut neck = 0.;
        for m in &mut self.modes {
            let re = m.re * m.cr - m.im * m.ci + m.input * x;
            m.im = m.re * m.ci + m.im * m.cr;
            m.re = re;
            hole += m.hole * m.im;
            neck += m.neck * m.im;
        }
        let upper = self
            .fdn
            .tick(self.high.tick(x) * if self.nylon { 0.9 } else { 0.4 });
        let strum = !self.nylon && !self.twelve && p[Strum] > 0.;
        let direct = self.direct.tick(x) * if strum || self.twelve { 0.22 } else { 0.35 };
        let (a, b) = if p[Mic] == 1. {
            (neck, hole)
        } else {
            (hole, neck)
        };
        let d = p[Distance];
        // Two non-recirculating early reflections, about 7 and 12 ms apart from the source.
        let close = 0.85 - 0.21 * d;
        self.early[self.head] = (hole + neck) * 0.5;
        let reflected = [353, 587].map(|t| self.early[(self.head + 1024 - t) % 1024]);
        self.head = (self.head + 1) % 1024;
        let modal = if strum { 1.65 } else { 1. };
        std::array::from_fn(|i| {
            let mix = if i == 0 { close } else { close - 0.28 };
            let y = if p[Mic] == 2. && !self.nylon {
                0.65 * x + 0.12 * upper[i]
            } else {
                modal * (mix * a + (1. - mix) * b) + upper[i] + direct
            };
            (1. - d) * y
                + 0.8 * d * self.far[i].tick(y + 0.32 * reflected[i] - 0.13 * reflected[1 - i])
        })
    }
}
