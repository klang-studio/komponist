//! Oversampled phase-modulation drums and cymbals (concept §4.10), adapted from the Kessel listening spike.

use std::f32::consts::TAU;
use std::sync::OnceLock;

use crate::filter::{Biquad, Decim2, Rng, t60_coef};
use crate::grid::Span;

const SINE_STEPS: usize = 2048;
type SineTable = [f32; SINE_STEPS + 1];

fn sine_table() -> &'static SineTable {
    static TABLE: OnceLock<SineTable> = OnceLock::new();
    TABLE.get_or_init(|| {
        let mut table = std::array::from_fn(|i| (TAU * i as f32 / SINE_STEPS as f32).sin());
        table[SINE_STEPS] = table[0];
        table
    })
}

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

/// Optional operators and the output filter of a strike.
#[derive(Default)]
pub(crate) struct Color {
    pub(crate) feedback: f32,
    pub(crate) highpass: f32,
    /// Band-limited noise (level, decay in seconds, high-pass frequency).
    pub(crate) noise: (f32, f32, f32),
    /// Third sine operator (level, frequency, decay in seconds).
    pub(crate) bell: (f32, f32, f32),
}

/// Maximum instantaneous modulator rate for cymbals with phase feedback.
fn metal_modulator_limit(rate: f32, carrier: f32, ratio: f32) -> f32 {
    // At the maximum modulation index and feedback, reserve 40 modulation sidebands
    // inside the decimator's passband.
    let limit = (0.425 * rate - carrier) / 40.0;
    let desired = carrier * ratio;
    // Compress the modulator rate continuously near the ceiling, keeping the ratio
    // control effective at high carrier pitches and low host sample rates.
    desired / (1.0 + desired / limit)
}

/// One ringing object. Repeated strikes add amplitude while keeping both operators in phase.
pub(crate) struct Voice {
    rate: f32,
    sine_table: &'static SineTable,
    exact_kick: bool,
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
    feedback: f32,
    mod_history: [f32; 2],
    noise: f32,
    noise_decay: f32,
    noise_filter: Biquad,
    rng: Rng,
    rng_start: Rng,
    bell: f32,
    bell_level: f32,
    bell_decay: f32,
    bell_phase: f32,
    bell_step: f32,
    choked: f32,
    choke_decay: f32,
}

impl Voice {
    pub(crate) fn new(rate: f32) -> Self {
        Self::with_seed(rate, 0x581)
    }

    /// Retain the already shipped kick's oscillator and decimation rounding.
    pub(crate) fn kick(rate: f32) -> Self {
        let mut voice = Self::new(rate);
        voice.exact_kick = true;
        voice
    }

    pub(crate) fn with_seed(rate: f32, seed: u32) -> Self {
        Decim2::prepare();
        let rng = Rng::new(seed);
        Self {
            rate,
            sine_table: sine_table(),
            exact_kick: false,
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
            feedback: 0.0,
            mod_history: [0.0; 2],
            noise: 0.0,
            noise_decay: 0.0,
            noise_filter: Biquad::default(),
            rng,
            rng_start: rng,
            bell: 0.0,
            bell_level: 0.0,
            bell_decay: 0.0,
            bell_phase: 0.0,
            bell_step: 0.0,
            choked: 0.0,
            choke_decay: t60_coef(0.025, 2.0 * rate),
        }
    }

    pub(crate) fn strike(&mut self, patch: Patch, force: f32) {
        self.strike_operators(patch, force, false);
    }

    pub(crate) fn strike_colored(&mut self, patch: Patch, color: Color, force: f32) {
        let metallic = color.highpass > 0.0;
        self.strike_operators(patch, force, metallic);
        self.feedback = color.feedback * 0.35;
        self.highpass
            .retune(Biquad::highpass(color.highpass.max(20.0), 0.707, self.rate));
        let (level, decay, highpass) = color.noise;
        if level > 0.0 {
            self.noise = (self.noise + level * force).min(1.5);
            self.noise_decay = t60_coef(decay, self.rate);
            self.noise_filter
                .retune(Biquad::highpass(highpass, 0.707, self.rate));
        }
        let (level, frequency, decay) = color.bell;
        if level > 0.0 {
            self.bell = (self.bell + level * force).min(1.5);
            self.bell_step = frequency.min(0.425 * self.rate) / self.rate;
            self.bell_decay = t60_coef(decay, self.rate);
        }
    }

    fn strike_operators(&mut self, patch: Patch, force: f32, metallic: bool) {
        let oversampled_rate = 2.0 * self.rate;
        self.mod_target = patch.index * (0.4 + 0.6 * force);
        // Keep significant sidebands inside the decimator's passband even at the top of
        // the pitch sweep. PM sidebands more than 12 orders beyond the index are negligible.
        let order = (self.modulation.max(self.mod_target) + 12.0).ceil();
        let limit = if metallic {
            0.25 * self.rate
        } else {
            0.425 * self.rate / (1.0 + patch.ratio * order)
        };
        let frequency = patch.frequency.min(limit);
        self.step = frequency / oversampled_rate;
        self.ratio = if metallic {
            metal_modulator_limit(self.rate, frequency, patch.ratio) / frequency
        } else {
            patch.ratio
        };
        self.pitch_sweep = (patch.frequency * patch.pitch_factor).min(limit) / frequency - 1.0;
        self.pitch_decay = (-1.0 / (patch.pitch_time * oversampled_rate)).exp();
        self.mod_decay = t60_coef(patch.mod_decay, oversampled_rate);
        self.decay = t60_coef(patch.decay, oversampled_rate);
        // Feed the new energy into the ringing carrier over a short attack to avoid a step.
        self.excitation = (self.excitation + force).min(1.5);
    }

    /// Damp the already ringing carrier. A closed hi-hat can add its own short strike
    /// immediately afterwards without raising the level of the open tail again.
    pub(crate) fn choke(&mut self, time: f32) {
        if self.idle() {
            return;
        }
        self.choke_decay = t60_coef(time, 2.0 * self.rate);
        self.choked = (self.choked + self.amplitude).min(1.5);
        self.amplitude = 0.0;
        self.excitation = 0.0;
        self.noise_decay = t60_coef(time, self.rate);
        self.bell_decay = self.noise_decay;
    }

    #[inline]
    fn sine(&self, phase: f32) -> f32 {
        let position = phase * SINE_STEPS as f32;
        let whole = position.floor();
        let index = whole as i32 as usize & (SINE_STEPS - 1);
        let a = self.sine_table[index];
        a + (self.sine_table[index + 1] - a) * (position - whole)
    }

    fn sample<const FEEDBACK: bool, const EXACT: bool>(&mut self) -> f32 {
        let new_amplitude = self.excitation * self.attack;
        self.excitation -= new_amplitude;
        self.amplitude = (self.amplitude * self.decay + new_amplitude).min(1.5);
        self.modulation += (self.mod_target - self.modulation) * self.attack;
        let y = if EXACT {
            (TAU * self.phase[0] + self.modulation * (TAU * self.phase[1]).sin()).sin()
        } else {
            let m = if FEEDBACK {
                let feedback =
                    self.feedback * (0.5 / TAU) * (self.mod_history[0] + self.mod_history[1]);
                let m = self.sine(self.phase[1] + feedback);
                self.mod_history = [m, self.mod_history[0]];
                m
            } else {
                self.sine(self.phase[1])
            };
            self.sine(self.phase[0] + (self.modulation / TAU) * m)
        };
        let step = self.step * (1.0 + self.pitch_sweep);
        self.phase[0] += step;
        self.phase[1] += step * self.ratio;
        for phase in &mut self.phase {
            if *phase >= 1.0 {
                *phase -= 1.0;
            }
        }
        self.pitch_sweep *= self.pitch_decay;
        self.mod_target *= self.mod_decay;
        let amplitude = self.amplitude + self.choked;
        self.choked *= self.choke_decay;
        y * amplitude
    }

    pub(crate) fn render(&mut self, out: &mut [f32], span: Span) {
        if self.idle() {
            return;
        }
        if self.exact_kick {
            self.render_samples::<false, true>(out);
        } else if self.feedback > 0.0 {
            self.render_samples::<true, false>(out);
        } else {
            self.render_samples::<false, false>(out);
        }
        // Keep the sleep decision independent of the host's block boundaries.
        if span.last {
            for envelope in [
                &mut self.excitation,
                &mut self.mod_target,
                &mut self.modulation,
                &mut self.pitch_sweep,
                &mut self.choked,
                &mut self.noise,
                &mut self.bell,
                &mut self.bell_level,
            ] {
                if *envelope < 1e-20 {
                    *envelope = 0.0;
                }
            }
            if self.energy() < 1e-6 {
                self.clear();
            }
        }
    }

    fn render_samples<const FEEDBACK: bool, const EXACT: bool>(&mut self, out: &mut [f32]) {
        for sample in out.iter_mut() {
            let a = self.sample::<FEEDBACK, EXACT>();
            let b = self.sample::<FEEDBACK, EXACT>();
            let decimated = if EXACT {
                self.decimator.push(a, b)
            } else {
                self.decimator.push_symmetric(a, b)
            };
            *sample += self.highpass.run(decimated);
        }
        if self.noise > 0.0 {
            for sample in out.iter_mut() {
                *sample += self.noise_filter.run(self.rng.bi()) * self.noise;
                self.noise *= self.noise_decay;
            }
        }
        if self.bell + self.bell_level > 0.0 {
            for sample in out {
                self.bell_level += (self.bell - self.bell_level) * self.attack;
                *sample += self.sine(self.bell_phase) * self.bell_level;
                self.bell_phase += self.bell_step;
                self.bell_phase -= self.bell_phase.floor();
                self.bell *= self.bell_decay;
            }
        }
    }

    fn energy(&self) -> f32 {
        self.amplitude + self.excitation + self.choked + self.noise + self.bell + self.bell_level
    }

    pub(crate) fn idle(&self) -> bool {
        self.energy() == 0.0
    }

    pub(crate) fn reset(&mut self) {
        self.clear();
        self.rng = self.rng_start;
    }

    fn clear(&mut self) {
        self.phase = [0.0; 2];
        self.amplitude = 0.0;
        self.excitation = 0.0;
        self.modulation = 0.0;
        self.noise = 0.0;
        self.bell = 0.0;
        self.bell_level = 0.0;
        self.bell_phase = 0.0;
        self.choked = 0.0;
        self.mod_history = [0.0; 2];
        self.noise_filter.reset();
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
            let mut kick = Voice::new(rate);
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

    /// Measure the actual feedback oscillator before decimation. Choose coherent FFT bins so
    /// spectral leakage from the carrier does not hide the out-of-band sidebands.
    #[test]
    fn metallic_feedback_sidebands_stay_below_minus_80_db_at_host_nyquist() {
        let rate = 48_000.0;
        let n = 32_768;
        let bin = 2.0 * rate / n as f32;
        let fft = realfft::RealFftPlanner::<f64>::new().plan_fft_forward(n);
        let mut spectrum = fft.make_output_vec();
        let mut input = fft.make_input_vec();
        for nominal in [390.0, 560.0, 2900.0] {
            for tuning in [0.25, 1.0, 4.0] {
                for ratio in [0.5, 1.41, 2.71, 4.0] {
                    let mut voice = Voice::new(rate);
                    let carrier = (nominal * tuning / bin).floor();
                    let modulator =
                        (metal_modulator_limit(rate, carrier * bin, ratio) / bin).floor();
                    voice.step = carrier / n as f32;
                    voice.ratio = modulator / carrier;
                    voice.feedback = 0.35;
                    voice.mod_target = 6.0;
                    voice.modulation = 6.0;
                    voice.mod_decay = 1.0;
                    voice.amplitude = 1.0;
                    voice.decay = 1.0;
                    for _ in 0..2048 {
                        voice.sample::<true, false>();
                    }
                    for sample in &mut input {
                        *sample = f64::from(voice.sample::<true, false>());
                    }
                    fft.process(&mut input, &mut spectrum).unwrap();
                    let total = spectrum.iter().map(|b| b.norm_sqr()).sum::<f64>();
                    let folding = spectrum[n / 4..].iter().map(|b| b.norm_sqr()).sum::<f64>();
                    let db = 10.0 * (folding / total).log10();
                    assert!(
                        db < -80.0,
                        "{nominal} Hz × {tuning}, ratio {ratio}: {db:.1} dB"
                    );
                }
            }
        }
    }
}
