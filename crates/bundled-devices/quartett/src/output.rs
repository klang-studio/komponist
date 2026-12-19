//! Streaming output at the host rate. The room remains outside the dry instrument.
use crate::LATENCY_FRAMES;
use crate::dsp::{Delay, FS, PI, TAU};

const TAPS: usize = 64;
const PHASES: usize = 512;
pub struct Converter {
    kernels: Vec<[f32; TAPS]>,
    history: [[f32; 2]; TAPS],
    write: usize,
    phase: f64,
    rate: f64,
}
impl Converter {
    pub fn new(rate: f32) -> Self {
        let mut result = Self {
            kernels: Vec::new(),
            history: [[0.; 2]; TAPS],
            write: 0,
            phase: 0.,
            rate: rate.into(),
        };
        if rate != FS {
            // Windowed sinc with a lower cutoff when downsampling. Precompute
            // all phases on activation, and bypass entirely at native rate.
            let cutoff = 0.93 * (rate / FS).min(1.);
            for phase in 0..PHASES {
                let mut kernel = std::array::from_fn(|i| {
                    let x = i as f32 - (TAPS / 2) as f32 + phase as f32 / PHASES as f32;
                    let a = TAU * x / TAPS as f32;
                    let window = 0.42 + 0.5 * a.cos() + 0.08 * (2. * a).cos();
                    window
                        * if x == 0. {
                            cutoff
                        } else {
                            (PI * x * cutoff).sin() / (PI * x)
                        }
                });
                let sum = kernel.iter().sum::<f32>();
                for tap in &mut kernel {
                    *tap /= sum;
                }
                result.kernels.push(kernel);
            }
        }
        result
    }
    pub fn latency(&self) -> u32 {
        if self.kernels.is_empty() {
            return LATENCY_FRAMES as u32;
        }
        ((LATENCY_FRAMES + TAPS / 2) as f64 * self.rate / f64::from(FS)).round() as u32
    }
    pub fn reset(&mut self) {
        self.history.fill([0.; 2]);
        self.write = 0;
        self.phase = 0.;
    }
    pub fn next(&mut self, mut tick: impl FnMut() -> [f32; 2]) -> [f32; 2] {
        if self.kernels.is_empty() {
            return tick();
        }
        while self.phase >= 0. {
            self.write = (self.write + 1) % TAPS;
            self.history[self.write] = tick();
            self.phase -= self.rate;
        }
        let index = ((self.phase / self.rate + 1.) * PHASES as f64) as usize;
        self.phase += f64::from(FS);
        let mut out = [0.; 2];
        for (i, &weight) in self.kernels[index.min(PHASES - 1)].iter().enumerate() {
            let frame = self.history[(self.write + TAPS - i) % TAPS];
            out[0] += weight * frame[0];
            out[1] += weight * frame[1];
        }
        out
    }
}

// Eight feedback lines and six early reflections from the listening reference.
pub struct Room {
    lines: [Delay; 8],
    lengths: [usize; 8],
    gains: [f32; 8],
    low: [f32; 8],
    wall: f32,
    pre: Delay,
    early: Delay,
}
impl Room {
    pub fn new() -> Self {
        let lengths =
            [1031, 1327, 1523, 1801, 2063, 2371, 2633, 2971].map(|n| (n as f32 * 0.8) as usize);
        Self {
            lines: lengths.map(Delay::new),
            lengths,
            gains: lengths.map(|n| 10f32.powf(-3. * n as f32 / (0.85 * FS))),
            low: [0.; 8],
            wall: 0.,
            pre: Delay::new(700),
            early: Delay::new(1623),
        }
    }
    pub fn reset(&mut self) {
        for line in &mut self.lines {
            line.reset();
        }
        self.pre.reset();
        self.early.reset();
        self.wall = 0.;
        self.low.fill(0.);
    }
    pub fn tick(&mut self, mut dry: [f32; 2], amount: f32) -> [f32; 2] {
        let mono = 0.5 * (dry[0] + dry[1]);
        self.wall += (1. - (-TAU * 3800. / FS).exp()) * (mono - self.wall);
        self.early.push(self.wall);
        self.pre.push(mono);
        let injection = self.pre.at((0.018 * FS * 0.8) as usize) * 0.35;
        for (i, out) in self.low.iter_mut().enumerate() {
            *out += (1. - (-TAU * 5200. / FS).exp())
                * (self.lines[i].at(self.lengths[i]) * self.gains[i] - *out);
        }
        let mean = self.low.iter().sum::<f32>() * 0.25;
        for (i, line) in self.lines.iter_mut().enumerate() {
            line.push(self.low[i] - mean + if i % 2 == 0 { injection } else { -injection });
        }
        let o = self.low;
        dry[0] += amount * 0.05 * (o[0] - o[2] + o[4] - o[6] + 0.5 * (o[1] - o[5]));
        dry[1] += amount * 0.05 * (o[1] - o[3] + o[5] - o[7] + 0.5 * (o[2] - o[6]));
        for (frames, l, r) in [
            (350, 0.118, 0.041),
            (533, 0.036, 0.123),
            (802, -0.076, -0.034),
            (1051, 0.029, 0.075),
            (1373, 0.052, 0.016),
            (1622, -0.013, -0.047),
        ] {
            let echo = self.early.at(frames) * amount;
            dry[0] += l * echo;
            dry[1] += r * echo;
        }
        dry
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reported_latency_matches_the_peak_of_the_decimated_impulse() {
        use crate::{body::CONV_BLOCK, dsp::Halfband};
        for rate in [8000., 44100., 48000., 88200., 96000., 192000., 384000.] {
            let mut output = Converter::new(rate);
            let mut hb = Halfband::new();
            let mut i = 0;
            let latency = output.latency();
            let (peak, level) = (0..latency + 32)
                .map(|host_frame| {
                    let frame = output.next(|| {
                        let impulse = if i == CONV_BLOCK { 1. } else { 0. };
                        i += 1;
                        [hb.tick(impulse, 0.); 2]
                    });
                    (host_frame, frame[0].abs())
                })
                .max_by(|a, b| a.1.total_cmp(&b.1))
                .unwrap();
            assert!(level > 0.01);
            assert_eq!(peak, latency, "{rate} Hz");
        }
    }
}
