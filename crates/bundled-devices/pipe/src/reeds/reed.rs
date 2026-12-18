use std::f32::consts::TAU;

use klang_dsp::{phase, sine::sine};

use crate::dsp::{Noise, smoothing};

// The one-sided slot and flow constants fitted in the Pipe spike, round three.
const SLOT_THRESHOLD: f32 = -0.125;
const MIN_CORNER_WIDTH: f32 = 0.05;
const FLOW_INERTANCE_S: f32 = 30e-6;
const ENVELOPE_GAIN: f32 = 0.06;
const DC_CORNER_RATIO: f32 = 0.3;
const OUTPUT_SCALE: f32 = 3.1;
const CONTROL_FRAMES: u8 = 16;

/// Pressure after a key's pallet. All reeds of that key reuse its flow scale.
#[derive(Clone, Copy)]
pub(super) struct Pressure {
    value: f32,
    pub(super) flow_scale: f32,
    pitch_scale: f32,
}

impl Pressure {
    pub(super) fn new(value: f32) -> Self {
        let value = value.max(0.0);
        Self {
            value,
            flow_scale: value.sqrt(),
            pitch_scale: 1.0 - 0.0024 * (value - 1.0).max(0.0),
        }
    }
}

/// A free reed with an averaged van der Pol envelope and a one-sided slot.
/// Its body equaliser runs on the sum of the reeds in the bank.
pub(super) struct Reed {
    phase: u32,
    step: f32,
    phase_step: f32,
    amplitude: f32,
    amplitude_delta: f32,
    corner: f32,
    corner_delta: f32,
    control_in: u8,
    pitch_step: u32,
    response: f32,
    damping_gain: f32,
    normalisation: f32,
    flow: f32,
    flow_rise: f32,
    previous_output: f32,
    dc_pole: f32,
    resting_area: f32,
    seed: Noise,
    below_threshold: bool,
    awake: bool,
}

impl Reed {
    /// Frequency already includes temperament and the reed's footage and detuning.
    pub(super) fn new(frequency: f32, response: f32, rate: f32, seed: u32) -> Self {
        let step = TAU * frequency / rate;
        Self {
            phase: 0,
            step,
            phase_step: phase::increment(frequency, rate) as f32,
            amplitude: 0.0,
            amplitude_delta: 0.0,
            corner: MIN_CORNER_WIDTH.recip(),
            corner_delta: 0.0,
            control_in: 0,
            pitch_step: 0,
            response,
            damping_gain: ENVELOPE_GAIN / response,
            normalisation: OUTPUT_SCALE / (frequency / 261.6).powf(0.15),
            flow: 0.0,
            flow_rise: smoothing(FLOW_INERTANCE_S, rate),
            previous_output: 0.0,
            dc_pole: 1.0 - DC_CORNER_RATIO * step,
            resting_area: (-SLOT_THRESHOLD / MIN_CORNER_WIDTH).tanh(),
            seed: Noise::new(seed),
            below_threshold: true,
            awake: false,
        }
    }

    /// The signed audio flow and the relative open area for air turbulence.
    #[inline]
    pub(super) fn tick(&mut self, pressure: &Pressure) -> (f32, f32) {
        if self.control_in == 0 || !self.awake {
            if !self.envelope(pressure) {
                return (0.0, 0.0);
            }
            self.control_in = CONTROL_FRAMES;
        }
        self.control_in -= 1;
        self.amplitude += self.amplitude_delta;
        self.corner += self.corner_delta;
        self.phase = self.phase.wrapping_add(self.pitch_step);
        let position = self.amplitude * sine(self.phase.wrapping_add(1 << 30));
        let area = slot_area((position - SLOT_THRESHOLD).max(0.0) * self.corner);
        let target_flow = area * pressure.flow_scale;
        let previous_flow = self.flow;
        self.flow = rising_flow(previous_flow, target_flow, self.flow_rise);

        // Block DC below the fundamental so opening the pallet does not thump.
        let output = previous_flow - self.flow + self.dc_pole * self.previous_output;
        self.previous_output = output;
        self.awake = true;
        (output * self.normalisation, area)
    }

    fn envelope(&mut self, pressure: &Pressure) -> bool {
        let excess = pressure.value - self.response;
        if excess < 0.0 && self.amplitude < 1e-6 && self.previous_output.abs() < 1e-6 {
            self.amplitude = 0.0;
            self.flow = self.resting_area * pressure.flow_scale;
            self.previous_output = 0.0;
            self.below_threshold = true;
            self.awake = false;
            return false;
        }
        let limit = 0.5 + 0.9 * excess.max(0.0).sqrt();
        let onset = excess >= 0.0 && self.below_threshold && self.amplitude < 0.05;
        if onset {
            self.amplitude = 0.25 * limit;
            let jitter = 2.0 * self.seed.unit() - 1.0;
            self.phase = phase::from_unit(0.25 + 0.1 * jitter);
            self.corner = self.corner_gain(self.amplitude);
        }
        self.below_threshold = excess < 0.0;

        // Integrate the averaged van der Pol envelope over one control span
        // at the local pressure. Its squared amplitude has logistic growth
        // above the threshold and decays exponentially below it.
        let damping = (self.damping_gain * excess).clamp(-0.3, 0.25);
        let rate = 0.5 * self.step * damping * f32::from(CONTROL_FRAMES);
        let next = if rate > 0.0 {
            let ratio = limit / self.amplitude.max(1e-3);
            limit / (1.0 + (ratio * ratio - 1.0) * (-2.0 * rate).exp()).sqrt()
        } else {
            self.amplitude * rate.exp()
        };
        let inv_span = f32::from(CONTROL_FRAMES).recip();
        self.amplitude_delta = (next - self.amplitude) * inv_span;
        self.corner_delta = (self.corner_gain(next) - self.corner) * inv_span;
        self.pitch_step = (self.phase_step * pressure.pitch_scale) as u32;
        self.awake = true;
        true
    }

    fn corner_gain(&self, amplitude: f32) -> f32 {
        MIN_CORNER_WIDTH.max(1.5 * amplitude * self.step).recip()
    }

    pub(super) fn is_awake(&self) -> bool {
        self.awake
    }
}

/// Persistent hot state for a matched set of three fitted reeds.
/// The fourth SIMD lane is silent. The cold envelope retains the same
/// per-reed control phase as the scalar path.
pub(super) struct ReedLanes {
    phase: [u32; 4],
    pitch_step: [u32; 4],
    amplitude: [f32; 4],
    amplitude_delta: [f32; 4],
    corner: [f32; 4],
    corner_delta: [f32; 4],
    flow: [f32; 4],
    flow_rise: [f32; 4],
    previous_output: [f32; 4],
    dc_pole: [f32; 4],
    normalisation: [f32; 4],
    awake: u8,
}

impl ReedLanes {
    pub(super) fn new(reeds: [&Reed; 3]) -> Self {
        let mut lanes = Self {
            phase: [0; 4],
            pitch_step: [0; 4],
            amplitude: [0.0; 4],
            amplitude_delta: [0.0; 4],
            corner: [0.0; 4],
            corner_delta: [0.0; 4],
            flow: [0.0; 4],
            flow_rise: [0.0; 4],
            previous_output: [0.0; 4],
            dc_pole: [0.0; 4],
            normalisation: [0.0; 4],
            awake: 0,
        };
        for (i, reed) in reeds.into_iter().enumerate() {
            lanes.load(i, reed);
            lanes.flow_rise[i] = reed.flow_rise;
            lanes.dc_pole[i] = reed.dc_pole;
            lanes.normalisation[i] = reed.normalisation;
        }
        lanes
    }

    fn load(&mut self, i: usize, reed: &Reed) {
        self.phase[i] = reed.phase;
        self.pitch_step[i] = reed.pitch_step;
        self.amplitude[i] = reed.amplitude;
        self.amplitude_delta[i] = reed.amplitude_delta;
        self.corner[i] = reed.corner;
        self.corner_delta[i] = reed.corner_delta;
        self.flow[i] = reed.flow;
        self.previous_output[i] = reed.previous_output;
        self.awake = (self.awake & !(1 << i)) | (u8::from(reed.awake) << i);
    }

    pub(super) fn store(&self, i: usize, reed: &mut Reed) {
        reed.phase = self.phase[i];
        reed.pitch_step = self.pitch_step[i];
        reed.amplitude = self.amplitude[i];
        reed.amplitude_delta = self.amplitude_delta[i];
        reed.corner = self.corner[i];
        reed.corner_delta = self.corner_delta[i];
        reed.flow = self.flow[i];
        reed.previous_output = self.previous_output[i];
    }

    pub(super) fn is_awake(&self) -> bool {
        self.awake != 0
    }

    #[inline(always)]
    pub(super) fn tick(
        &mut self,
        reeds: [&mut Reed; 3],
        pressure: &Pressure,
    ) -> ([f32; 4], [f32; 4]) {
        let driven = pressure.flow_scale > 0.0;
        if !driven && !self.is_awake() {
            return ([0.0; 4], [0.0; 4]);
        }
        for (i, reed) in reeds.into_iter().enumerate() {
            if !driven && !reed.awake {
                continue;
            }
            if reed.control_in == 0 || !reed.awake {
                self.store(i, reed);
                let awake = reed.envelope(pressure);
                self.load(i, reed);
                if !awake {
                    continue;
                }
                reed.control_in = CONTROL_FRAMES;
            }
            reed.control_in -= 1;
        }

        if self.awake == 0 {
            return ([0.0; 4], [0.0; 4]);
        }
        if self.awake != 0b111 {
            let mut signal = [0.0; 4];
            let mut area = [0.0; 4];
            let mut active = self.awake;
            while active != 0 {
                let i = active.trailing_zeros() as usize;
                active &= active - 1;
                self.amplitude[i] += self.amplitude_delta[i];
                self.corner[i] += self.corner_delta[i];
                self.phase[i] = self.phase[i].wrapping_add(self.pitch_step[i]);
                let position = self.amplitude[i] * sine(self.phase[i].wrapping_add(1 << 30));
                area[i] = slot_area((position - SLOT_THRESHOLD).max(0.0) * self.corner[i]);
                let next = area[i] * pressure.flow_scale;
                let flow = self.flow[i];
                self.flow[i] = rising_flow(flow, next, self.flow_rise[i]);
                let output = flow - self.flow[i] + self.dc_pole[i] * self.previous_output[i];
                self.previous_output[i] = output;
                signal[i] = output * self.normalisation[i];
            }
            return (signal, area);
        }

        self.amplitude = std::array::from_fn(|i| self.amplitude[i] + self.amplitude_delta[i]);
        self.corner = std::array::from_fn(|i| self.corner[i] + self.corner_delta[i]);
        self.phase = std::array::from_fn(|i| self.phase[i].wrapping_add(self.pitch_step[i]));
        let wave = [
            sine(self.phase[0].wrapping_add(1 << 30)),
            sine(self.phase[1].wrapping_add(1 << 30)),
            sine(self.phase[2].wrapping_add(1 << 30)),
            0.0,
        ];
        let displacement: [f32; 4] = std::array::from_fn(|i| {
            (self.amplitude[i] * wave[i] - SLOT_THRESHOLD).max(0.0) * self.corner[i]
        });
        let area = displacement.map(slot_area);
        let previous_flow = self.flow;
        self.flow = std::array::from_fn(|i| {
            rising_flow(
                previous_flow[i],
                area[i] * pressure.flow_scale,
                self.flow_rise[i],
            )
        });
        self.previous_output = std::array::from_fn(|i| {
            previous_flow[i] - self.flow[i] + self.dc_pole[i] * self.previous_output[i]
        });
        let output = std::array::from_fn(|i| self.previous_output[i] * self.normalisation[i]);
        (output, area)
    }
}

#[inline]
fn rising_flow(previous: f32, target: f32, rise: f32) -> f32 {
    if target > previous {
        previous + rise * (target - previous)
    } else {
        target
    }
}

// A rational approximation of tanh on [0, 5], constrained to unit slope
// at zero. Its maximum deviation from the one-sided slot is below 0.00006.
#[inline]
fn slot_area(displacement: f32) -> f32 {
    let x = displacement.min(5.0);
    let s = x * x;
    #[cfg(any(target_arch = "aarch64", target_feature = "fma"))]
    let (numerator, denominator) = (
        s.mul_add(s.mul_add(0.000_671_936_46, 0.102_494_76), 1.0),
        s.mul_add(s.mul_add(0.012_837_363, 0.435_562_22), 1.0),
    );
    #[cfg(not(any(target_arch = "aarch64", target_feature = "fma")))]
    let (numerator, denominator) = (
        1.0 + s * (0.102_494_76 + s * 0.000_671_936_46),
        1.0 + s * (0.435_562_22 + s * 0.012_837_363),
    );
    (x * numerator / denominator).min(1.0)
}

#[cfg(test)]
mod tests {
    use super::{Pressure, Reed, ReedLanes, TAU, slot_area};

    const RATE: f32 = 48_000.0;

    #[test]
    fn packed_reeds_match_scalar_when_lanes_enter_leave_and_unpack() {
        let reeds = || {
            [
                Reed::new(220.0, 0.26, RATE, 19),
                Reed::new(440.0, 0.35, RATE, 21),
                Reed::new(880.0, 0.48, RATE, 24),
            ]
        };
        let mut scalar = reeds();
        let mut packed = reeds();
        let mut lanes = ReedLanes::new(packed.each_ref());
        for frame in 0..48_000 {
            let time = (frame % 24_000) as f32 / RATE;
            let pressure = Pressure::new(1.25 - 8.0 * (time - 0.25).abs());
            let expected = scalar.each_mut().map(|reed| {
                if pressure.flow_scale > 0.0 || reed.is_awake() {
                    reed.tick(&pressure)
                } else {
                    (0.0, 0.0)
                }
            });
            let actual = if frame == 13_250 {
                for (i, reed) in packed.iter_mut().enumerate() {
                    lanes.store(i, reed);
                }
                let output = packed.each_mut().map(|reed| reed.tick(&pressure));
                lanes = ReedLanes::new(packed.each_ref());
                output
            } else {
                let (signal, area) = lanes.tick(packed.each_mut(), &pressure);
                std::array::from_fn(|i| (signal[i], area[i]))
            };
            assert_eq!(actual, expected, "frame {frame}");
        }
    }

    #[test]
    fn the_slot_curve_matches_the_fitted_tanh() {
        for i in 0..=4_000 {
            let input = i as f32 * 0.002;
            assert!((slot_area(input) - input.tanh()).abs() < 0.000_1);
        }
    }

    #[test]
    fn a_reed_at_rest_is_silent_below_response_pressure() {
        let mut reed = Reed::new(440.0, 0.3, RATE, 19);
        let pressure = Pressure::new(0.24);
        for _ in 0..4_800 {
            assert_eq!(reed.tick(&pressure), (0.0, 0.0));
        }
        assert!(!reed.is_awake());

        let pressure = Pressure::new(1.0);
        assert!(reed.tick(&pressure).0.abs() > 0.0);
        assert!(reed.is_awake());
    }

    #[test]
    fn the_one_sided_slot_keeps_the_second_harmonic_weak() {
        let mut reed = Reed::new(440.0, 0.22, RATE, 19);
        let pressure = Pressure::new(1.0);
        for _ in 0..12_000 {
            reed.tick(&pressure);
        }
        let mut real = [0.0_f32; 2];
        let mut imag = [0.0_f32; 2];
        for i in 0..4_800 {
            let sample = reed.tick(&pressure).0;
            for harmonic in 0..2 {
                let phase = TAU * 440.0 * (harmonic + 1) as f32 * i as f32 / RATE;
                let (sine, cosine) = phase.sin_cos();
                real[harmonic] += sample * cosine;
                imag[harmonic] += sample * sine;
            }
        }
        let first = real[0].hypot(imag[0]);
        let second = real[1].hypot(imag[1]);
        assert!(first > 100.0, "fundamental: {first}");
        let relative_db = 20.0 * (second / first).log10();
        assert!(
            relative_db < -19.0,
            "H2 relative to H1: {relative_db:.1} dB"
        );
    }
}
