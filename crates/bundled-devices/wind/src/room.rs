use crate::{Controls, device::Wire::*};
pub struct Reflections {
    buffer: Vec<f32>,
    write: usize,
    taps: [usize; 3],
    lp: f32,
}
impl Reflections {
    pub fn new(sr: f32) -> Self {
        Self {
            buffer: vec![0.; (sr * 0.06) as usize],
            write: 0,
            taps: [0.011, 0.023, 0.041].map(|s| (s * sr) as usize),
            lp: 0.,
        }
    }
    pub fn reset(&mut self) {
        self.buffer.fill(0.);
        self.write = 0;
        self.lp = 0.;
    }
    #[inline]
    pub fn tick(&mut self, p: &Controls, s: f32) -> [f32; 2] {
        let n = self.buffer.len();
        let [a, b, c] = self.taps.map(|delay| {
            let read = if self.write >= delay {
                self.write - delay
            } else {
                self.write + n - delay
            };
            self.buffer[read]
        });
        self.lp += (1. - 0.8 * p[Axis]) * (s - self.lp);
        if self.lp.abs() < 1e-20 {
            self.lp = 0.;
        }
        let dry = self.lp * (1. - 0.48 * p[Distance]);
        self.buffer[self.write] = dry;
        self.write += 1;
        if self.write == n {
            self.write = 0;
        }
        let mid = dry + p[Room] * (0.25 * (a + b) + 0.19 * c);
        let side = p[Room] * p[Width] * 0.22 * (a - b);
        [mid + side, mid - side]
    }
}
