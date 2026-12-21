//! Energy quartiles from the #611 hand-noise survey. Release and pick rest
//! are proxies. The short pick duration is a voicing decision.
use crate::dsp::*;
struct Burst {
    bands: [(Filter, f32); 4],
    rng: Rng,
    phase: f32,
    step: f32,
    gain: f32,
}
impl Burst {
    fn new(edges: [f32; 5], seed: u32) -> Self {
        let bands = std::array::from_fn(|i| {
            let f = (edges[i + 1] + edges[i]) * 0.5;
            let width = edges[i + 1] - edges[i];
            (Filter::new(Kind::Band, f, f / width), (150. / width).sqrt())
        });
        Self {
            bands,
            rng: Rng::new(seed),
            phase: 1.,
            step: 0.,
            gain: 0.,
        }
    }
    fn start(&mut self, ms: f32, gain: f32) {
        // A Hann window's middle 90% of energy spans about 46% of its width.
        self.phase = 0.;
        self.step = 460. / (FS * ms);
        self.gain = gain;
    }
    fn tick(&mut self) -> f32 {
        if self.phase >= 1. {
            return 0.;
        }
        let mut x = 0.;
        for (band, weight) in &mut self.bands {
            x += band.tick(self.rng.bi()) * *weight;
        }
        let y = x * self.gain * (0.5 - 0.5 * (TAU * self.phase).cos());
        self.phase += self.step;
        y
    }
}
pub struct Noises {
    shift: Burst,
    release: Burst,
    pick: Burst,
}
impl Default for Noises {
    fn default() -> Self {
        Self {
            shift: Burst::new([1689.7, 1911.5, 2133.3, 2256.8, 2380.3], 25),
            release: Burst::new([707.7, 865.85, 1024., 1213.15, 1402.3], 26),
            pick: Burst::new([778.56, 889.79, 1001.01, 1334.68, 1668.35], 27),
        }
    }
}
impl Noises {
    pub fn bass(&mut self) {
        self.shift = Burst::new([885.3, 923.7, 962.1, 1156.3, 1350.5], 25);
    }
    pub fn shift(&mut self, mm: f32, speed: f32) {
        let level = (mm / 100.).min(1.) * (speed / 750.).min(1.);
        self.shift
            .start((1000. * mm / speed.max(1.)).clamp(20., 194.), 0.004 * level);
    }
    pub fn lift(&mut self) {
        self.release.start(28., 0.002);
    }
    pub fn pick(&mut self, v: u8) {
        self.pick.start(8., 0.008 * v as f32 / 127.);
    }
    pub fn tick(&mut self) -> f32 {
        self.shift.tick() + self.release.tick() + self.pick.tick()
    }
}
