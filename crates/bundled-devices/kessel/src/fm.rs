//! The two-operator FM kick (concept §4.10), adapted from the Kessel listening spike.

use std::f32::consts::TAU;

use crate::filter::{Biquad, Decim2, t60_coef};
use crate::grid::Span;

/// The controls latched on a strike, in DSP units.
pub(crate) struct Patch {
    pub(crate) frequency: f32,
    pub(crate) ratio: f32,
    pub(crate) index: f32,
    pub(crate) mod_decay: f32,
    pub(crate) decay: f32,
    pub(crate) pitch_factor: f32,
    pub(crate) pitch_time: f32,
}

/// One ringing object. Repeated strikes add amplitude while keeping both operators in phase.
pub(crate) struct Kick {
    rate: f32,
    phase: [f32; 2],
    step: f32,
    ratio: f32,
    pitch_sweep: f32,
    pitch_decay: f32,
    modulation: f32,
    mod_target: f32,
    mod_decay: f32,
    amplitude: f32,
    excitation: f32,
    attack: f32,
    decay: f32,
    decimator: Decim2,
    highpass: Biquad,
}

impl Kick {
    pub(crate) fn new(rate: f32) -> Self {
        Decim2::prepare();
        Self {
            rate,
            phase: [0.0; 2],
            step: 0.0,
            ratio: 1.0,
            pitch_sweep: 0.0,
            pitch_decay: 0.0,
            modulation: 0.0,
            mod_target: 0.0,
            mod_decay: 0.0,
            amplitude: 0.0,
            excitation: 0.0,
            attack: 1.0 - (-1.0 / (0.0005 * 2.0 * rate)).exp(),
            decay: 0.0,
            decimator: Decim2::default(),
            highpass: Biquad::highpass(20.0, 0.707, rate),
        }
    }

    pub(crate) fn strike(&mut self, patch: Patch, force: f32) {
        let oversampled_rate = 2.0 * self.rate;
        self.mod_target = patch.index * (0.4 + 0.6 * force);
        // Keep significant sidebands inside the decimator's passband even at the top of
        // the pitch sweep. PM sidebands more than 12 orders beyond the index are negligible.
        let order = (self.modulation.max(self.mod_target) + 12.0).ceil();
        let limit = 0.425 * self.rate / (1.0 + patch.ratio * order);
        let frequency = patch.frequency.min(limit);
        self.step = frequency / oversampled_rate;
        self.ratio = patch.ratio;
        self.pitch_sweep = (patch.frequency * patch.pitch_factor).min(limit) / frequency - 1.0;
        self.pitch_decay = (-1.0 / (patch.pitch_time * oversampled_rate)).exp();
        self.mod_decay = t60_coef(patch.mod_decay, oversampled_rate);
        self.decay = t60_coef(patch.decay, oversampled_rate);
        // Feed the new energy into the ringing carrier over a short attack to avoid a step.
        self.excitation = (self.excitation + force).min(1.5);
    }

    fn sample(&mut self) -> f32 {
        let new_amplitude = self.excitation * self.attack;
        self.excitation -= new_amplitude;
        self.amplitude = (self.amplitude * self.decay + new_amplitude).min(1.5);
        self.modulation += (self.mod_target - self.modulation) * self.attack;
        let y = (TAU * self.phase[0] + self.modulation * (TAU * self.phase[1]).sin()).sin();
        let step = self.step * (1.0 + self.pitch_sweep);
        self.phase[0] += step;
        self.phase[1] += step * self.ratio;
        for phase in &mut self.phase {
            *phase -= phase.floor();
        }
        self.pitch_sweep *= self.pitch_decay;
        self.mod_target *= self.mod_decay;
        y * self.amplitude
    }

    pub(crate) fn render(&mut self, out: &mut [f32], span: Span) {
        if self.idle() {
            return;
        }
        for sample in out {
            let a = self.sample();
            let b = self.sample();
            *sample += self.highpass.run(self.decimator.push(a, b));
        }
        // Keep the sleep decision independent of the host's block boundaries.
        if span.last {
            for envelope in [
                &mut self.excitation,
                &mut self.mod_target,
                &mut self.modulation,
                &mut self.pitch_sweep,
            ] {
                if *envelope < 1e-20 {
                    *envelope = 0.0;
                }
            }
            if self.amplitude + self.excitation < 1e-6 {
                self.reset();
            }
        }
    }

    pub(crate) fn idle(&self) -> bool {
        self.amplitude == 0.0 && self.excitation == 0.0
    }

    pub(crate) fn reset(&mut self) {
        self.phase = [0.0; 2];
        self.amplitude = 0.0;
        self.excitation = 0.0;
        self.modulation = 0.0;
        self.decimator.reset();
        self.highpass.reset();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Inspect the unfiltered steady-state sidebands at the maximum index and at the initial
    /// pitch of the most extreme sweep. Any energy above host Nyquist could fold back.
    #[test]
    fn worst_case_kick_sidebands_are_below_minus_80_db_at_host_nyquist() {
        let rate = 48_000.0;
        let analysis_rate = 4 * rate as usize;
        let fft = realfft::RealFftPlanner::<f64>::new().plan_fft_forward(analysis_rate);
        let mut spectrum = fft.make_output_vec();
        let mut input = fft.make_input_vec();

        for step in 1..=8 {
            let ratio = step as f32 * 0.5;
            let mut kick = Kick::new(rate);
            kick.strike(
                Patch {
                    frequency: 47.0 * 4.0,
                    ratio,
                    index: 6.0,
                    mod_decay: 0.3,
                    decay: 3.0,
                    pitch_factor: 8.0,
                    pitch_time: 0.2,
                },
                1.0,
            );
            let peak_frequency = kick.step * (1.0 + kick.pitch_sweep) * 2.0 * rate;
            // An even integer carrier frequency puts every half-integer-ratio sideband on a bin.
            let carrier = f64::from((peak_frequency / 2.0).floor() * 2.0);
            let modulator = carrier * f64::from(ratio);
            for (i, sample) in input.iter_mut().enumerate() {
                let t = std::f64::consts::TAU * i as f64 / analysis_rate as f64;
                *sample = (t * carrier + f64::from(kick.mod_target) * (t * modulator).sin()).sin();
            }
            fft.process(&mut input, &mut spectrum).unwrap();
            let energy = |bins: &[realfft::num_complex::Complex64]| {
                bins.iter().map(|bin| bin.norm_sqr()).sum::<f64>()
            };
            let db = 10.0 * (energy(&spectrum[rate as usize / 2..]) / energy(&spectrum)).log10();
            assert!(db < -80.0, "ratio {ratio}: {db:.1} dB");
        }
    }
}
