use klang_dsp::biquad::{Biquad, BiquadCoefs};
use komponist_device_core::dsp::{OnePole, pole, smooth_coeff};

pub(crate) fn db_gain(db: f32) -> f32 {
    10.0_f32.powf(db / 20.0)
}

pub(crate) fn tuning(pitch: f32, a4: f32) -> f32 {
    a4 * 2.0_f32.powf((pitch - 69.0) / 12.0)
}

pub(crate) fn smoothing(seconds: f32, rate: f32) -> f32 {
    1.0 - smooth_coeff(seconds, 1, rate)
}

pub(crate) fn saturate(x: f32) -> f32 {
    let x = x.clamp(-3.0, 3.0);
    x * (27.0 + x * x) / (27.0 + 9.0 * x * x)
}

pub(crate) struct Noise(u32);
impl Noise {
    pub(crate) fn new(seed: u32) -> Self {
        Self(seed.max(1))
    }

    pub(crate) fn next(&mut self) -> u32 {
        self.0 = noise_step(self.0);
        self.0
    }

    pub(crate) fn unit(&mut self) -> f32 {
        self.next() as f32 * (1.0 / 4_294_967_296.0)
    }
}

#[inline]
pub(crate) fn noise_step(mut state: u32) -> u32 {
    state ^= state << 13;
    state ^= state >> 17;
    state ^ (state << 5)
}

/// Fractional line as in the Pipe spike, with storage allocated at activation.
pub(crate) struct Delay {
    samples: Vec<f32>,
    write: usize,
}

impl Delay {
    pub(crate) fn new(max_delay: f32) -> Self {
        Self {
            samples: vec![0.0; (max_delay.ceil() as usize + 4).next_power_of_two()],
            write: 0,
        }
    }

    pub(crate) fn reset(&mut self) {
        self.samples.fill(0.0);
        self.write = 0;
    }

    pub(crate) fn push(&mut self, value: f32) {
        self.write = (self.write + 1) & (self.samples.len() - 1);
        self.samples[self.write] = value;
    }

    pub(crate) fn read(&self, delay: f32) -> f32 {
        let n = delay as usize;
        let f = delay - n as f32;
        let at = |d| self.samples[self.write.wrapping_sub(d) & (self.samples.len() - 1)];
        let w = [
            -f * (f - 1.0) * (f - 2.0) / 6.0,
            (f + 1.0) * (f - 1.0) * (f - 2.0) / 2.0,
            -(f + 1.0) * f * (f - 2.0) / 2.0,
            (f + 1.0) * f * (f - 1.0) / 6.0,
        ];
        at(n - 1) * w[0] + at(n) * w[1] + at(n + 1) * w[2] + at(n + 2) * w[3]
    }
}

pub(crate) struct Amp {
    coupling: OnePole,
    coupling_pole: f32,
    in_filters: [Biquad; 2],
    out_filters: [Biquad; 2],
    in_coefs: [BiquadCoefs; 2],
    out_coefs: [BiquadCoefs; 2],
    previous: f32,
}

impl Amp {
    pub(crate) fn new(rate: f32) -> Self {
        let aa = |cutoff: f32| {
            [0.54, 1.31].map(|q| BiquadCoefs::low_pass(cutoff.min(rate * 0.44), q, rate * 2.0))
        };
        Self {
            coupling: OnePole::default(),
            coupling_pole: pole(200.0, rate),
            in_filters: [Biquad::default(); 2],
            out_filters: [Biquad::default(); 2],
            in_coefs: aa(20_000.0),
            out_coefs: aa(21_000.0),
            previous: 0.0,
        }
    }

    pub(crate) fn reset(&mut self) {
        self.coupling.reset();
        self.in_filters.iter_mut().for_each(Biquad::reset);
        self.out_filters.iter_mut().for_each(Biquad::reset);
        self.previous = 0.0;
    }

    pub(crate) fn tick(&mut self, x: f32, expression: f32, drive: f32) -> f32 {
        // The swell circuit loses about 6 dB of bass at half pedal.
        let bass = self.coupling.lp(x, self.coupling_pole);
        let x = (x - (1.0 - expression) * bass) * (0.12 + 0.88 * expression);
        let gain = 1.0 + drive * 6.0;
        let norm = gain.sqrt().recip();
        let oversampled = [(self.previous + x) * 0.5, x];
        self.previous = x;
        let mut y = 0.0;
        for sample in oversampled {
            let up = self.in_filters[0].tick(sample, &self.in_coefs[0]);
            let up = self.in_filters[1].tick(up, &self.in_coefs[1]);
            let shaped = saturate(up * gain) * norm;
            let down = self.out_filters[0].tick(shaped, &self.out_coefs[0]);
            y = self.out_filters[1].tick(down, &self.out_coefs[1]);
        }
        y
    }
}
