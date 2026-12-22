//! Keep the calibrated waveguide and body at 48 kHz. A causal windowed
//! sinc interpolates between samples and limits bandwidth on downsampling.
use crate::dsp::FS;
use klang_dsp::resample::{StreamingResampler, Window, prepare};

const N: usize = 32;
const PHASES: usize = 256;
pub struct Rate {
    kernel: Vec<[f32; N]>,
    stream: StreamingResampler<N>,
    phase: f64,
    step: f64,
}
impl Default for Rate {
    fn default() -> Self {
        Self {
            kernel: vec![[0.; N]; PHASES],
            stream: StreamingResampler::default(),
            phase: 1.,
            step: 1.,
        }
    }
}
impl Rate {
    pub fn configure(&mut self, sr: f32) {
        self.step = FS as f64 / sr as f64;
        if sr != FS {
            prepare(
                &mut self.kernel,
                sr / FS,
                0.93,
                Window::Hann,
                f32::sin,
                f32::cos,
            );
        }
        self.reset();
    }
    pub fn reset(&mut self) {
        self.stream.reset();
        self.phase = 1.;
    }
    pub fn latency(&self) -> u32 {
        if self.step == 1. {
            0
        } else {
            (StreamingResampler::<N>::DELAY as f64 / self.step).round() as u32
        }
    }
    pub fn next(&mut self, mut render: impl FnMut() -> [f32; 2]) -> [f32; 2] {
        if self.step == 1. {
            return render();
        }
        while self.phase >= 1. {
            self.stream.push(render());
            self.phase -= 1.;
        }
        let index = (self.phase * PHASES as f64) as usize;
        self.phase += self.step;
        self.stream.read(&self.kernel[index])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_bypass_latency_and_reset_match_the_render_clock() {
        let mut stream = Rate::default();
        for rate in [44100., 48000., 88200., 96000., 192000.] {
            stream.configure(rate);
            let mut input = 0;
            let response: Vec<_> = (0..160)
                .map(|_| {
                    stream.next(|| {
                        input += 1;
                        if input == 1 { [1., -1.] } else { [0.; 2] }
                    })
                })
                .collect();
            let peak = response
                .iter()
                .enumerate()
                .max_by(|a, b| a.1[0].abs().total_cmp(&b.1[0].abs()))
                .unwrap()
                .0;
            assert_eq!(peak, stream.latency() as usize);
            if rate == FS {
                assert_eq!(input, 160);
                assert_eq!(response[0], [1., -1.]);
                assert_eq!(stream.latency(), 0);
            }
            stream.next(|| [1.; 2]);
            stream.reset();
            for _ in 0..160 {
                assert_eq!(stream.next(|| [0.; 2]), [0.; 2]);
            }
        }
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
