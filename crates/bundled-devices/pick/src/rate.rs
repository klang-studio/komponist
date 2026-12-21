//! Keep the calibrated waveguide and body at 48 kHz. A causal windowed
//! sinc interpolates between samples and limits bandwidth on downsampling.
use crate::dsp::{FS, PI};
const N: usize = 32;
const PHASES: usize = 256;
pub struct Rate {
    kernel: Vec<[f32; N]>,
    history: [[f32; 2]; N],
    index: usize,
    phase: f64,
    step: f64,
}
impl Default for Rate {
    fn default() -> Self {
        Self {
            kernel: vec![[0.; N]; PHASES],
            history: [[0.; 2]; N],
            index: 0,
            phase: 1.,
            step: 1.,
        }
    }
}
impl Rate {
    pub fn configure(&mut self, sr: f32) {
        self.step = FS as f64 / sr as f64;
        self.reset();
        if self.step == 1. {
            return;
        }
        let cutoff = 0.93 * (sr / FS).min(1.);
        for (i, row) in self.kernel.iter_mut().enumerate() {
            for (j, a) in row.iter_mut().enumerate() {
                let x = j as f32 - 16. + i as f32 / PHASES as f32;
                let w = PI * x;
                *a = if x == 0. {
                    cutoff
                } else {
                    (cutoff * w).sin() / w * (0.5 + 0.5 * (w / 16.).cos())
                };
            }
            let sum = row.iter().sum::<f32>();
            for a in row {
                *a /= sum;
            }
        }
    }
    pub fn reset(&mut self) {
        self.history.fill([0.; 2]);
        self.index = 0;
        self.phase = 1.;
    }
    pub fn latency(&self) -> u32 {
        if self.step == 1. {
            0
        } else {
            (16. / self.step).round() as u32
        }
    }
    pub fn next(&mut self, mut render: impl FnMut() -> [f32; 2]) -> [f32; 2] {
        if self.step == 1. {
            return render();
        }
        while self.phase >= 1. {
            self.index = (self.index + 1) % N;
            self.history[self.index] = render();
            self.phase -= 1.;
        }
        let mut out = [0.; 2];
        for (i, &k) in self.kernel[(self.phase * PHASES as f64) as usize]
            .iter()
            .enumerate()
        {
            let [l, r] = self.history[(self.index + N - i) % N];
            out[0] += l * k;
            out[1] += r * k;
        }
        self.phase += self.step;
        out
    }
}

#[test]
fn native_rate_bypasses_conversion_between_host_rate_changes() {
    let mut rate = Rate::default();
    for sr in [44100., FS, 96000., FS, 44100.] {
        rate.configure(sr);
        let mut calls = 0;
        let frames: Vec<_> = (0..64)
            .map(|_| {
                rate.next(|| {
                    calls += 1;
                    [1., -1.]
                })
            })
            .collect();
        if sr == FS {
            assert_eq!(calls, 64);
            assert_eq!(rate.latency(), 0);
            assert_eq!(frames, [[1., -1.]; 64]);
        } else {
            assert_ne!(calls, 64);
            assert!(rate.latency() > 0);
            assert!(frames[0][0].abs() < 0.001);
            assert!((frames[63][0] - 1.).abs() < 0.001);
        }
    }
}
