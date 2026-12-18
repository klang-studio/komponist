//! Jet-drive physical model. A waveguide reflects the mouth pressure at the top
//! of the pipe. The returning acoustic flow deflects the delayed jet, which
//! feeds the resonator through the labium and the nonlinear vortex loss.

use core::f32::consts::TAU;

use klang_dsp::biquad::{Biquad, BiquadCoefs};
use komponist_device_core::dsp::{OnePole, pole};

use super::waveguide::{DcBlock, Line, Tap, dc_phase_delay, low_pass_phase_delay};
use crate::dsp::{Noise, saturate, smoothing};

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Body {
    Open,
    Stopped,
    Chimney,
}

#[derive(Clone, Copy)]
pub(super) struct FlueSpec {
    pub(super) scale: f32,
    pub(super) chiff: f32,
    pub(super) noise: f32,
    body: Body,
    attack: f32,
    jet_phase: f32,
}

impl FlueSpec {
    pub(super) const fn new(
        body: Body,
        scale: f32,
        chiff: f32,
        noise: f32,
        attack: f32,
        jet_phase: f32,
    ) -> Self {
        Self {
            scale,
            chiff,
            noise,
            body,
            attack,
            jet_phase,
        }
    }
}

pub(super) struct Flue {
    body_tap: Tap,
    body_sign: f32,
    closed_reflection: f32,
    body_low: OnePole,
    body_pole: f32,
    body_dc: DcBlock,
    chimney_delay: usize,
    jet_low: [OnePole; 2],
    jet_poles: [f32; 2],
    jet_dc: DcBlock,
    jet_delay: f32,
    jet_tap: Tap,
    jet_tap_delay: f32,
    scale_gain: f32,
    offset: f32,
    vortex_weight: f32,
    derivative_gain: f32,
    previous_jet_flow: f32,
    previous_velocity: f32,
    noise: Noise,
    radiation: Biquad,
    radiation_coefs: BiquadCoefs,
    wind_noise: f32,
    attack: f32,
    release: f32,
    chiff: f32,
    chiff_decay: f32,
    valve: f32,
    foot: f32,
}

impl Flue {
    pub(super) fn new(
        f0: f32,
        rate: f32,
        spec: FlueSpec,
        touch: f32,
        seed: u32,
        lines: &mut [Line; 3],
    ) -> Self {
        let period = rate / f0;
        let open = spec.body == Body::Open;
        let body_period = if open { period } else { period * 0.5 };
        let w = TAU * f0 / rate;
        let body_pole = pole(f0 * (2.0 + 6.0 * spec.scale * spec.scale), rate);
        let body_dc = 0.2 * f0;
        let (chimney_delay, chimney_phase) = if spec.body == Body::Chimney {
            let delay = ((body_period * 0.22) as usize).max(1);
            let (sin, cos) = (w * delay as f32).sin_cos();
            let phase = -(0.18 * sin).atan2(0.82 - 0.18 * cos) / w;
            (delay, phase)
        } else {
            (0, 0.0)
        };
        let body_compensation = low_pass_phase_delay(body_pole, f0, rate)
            + dc_phase_delay(body_dc, f0, rate)
            + chimney_phase;
        let body_delay = (body_period - body_compensation).max(2.0) - 1.0;
        // A 1.3·f0 jet pole keeps narrow pipes from locking onto upper modes
        // after their attack. The second pole shapes the turbulence.
        let jet_poles = [pole(1.3 * f0, rate), pole(3.0 * f0, rate)];
        let jet_dc = 0.3 * f0;
        let jet_compensation = low_pass_phase_delay(jet_poles[0], f0, rate)
            + low_pass_phase_delay(jet_poles[1], f0, rate)
            + dc_phase_delay(jet_dc, f0, rate);
        let fixed_cycles = 0.25 - f0 / rate * (0.5 + jet_compensation) - spec.jet_phase;
        let cycles = (fixed_cycles - 0.05).rem_euclid(1.0) + 0.05;
        let jet_delay = cycles * period;
        let [body, jet, chimney] = lines;
        body.reset(body_delay);
        jet.reset(jet_delay / 0.3);
        chimney.reset(chimney_delay as f32);
        Self {
            body_tap: Tap::new(body_delay),
            body_sign: if open { -0.99 } else { 0.99 },
            closed_reflection: (-body_period / (0.035 * rate)).exp(),
            body_low: OnePole::default(),
            body_pole,
            body_dc: DcBlock::new(body_dc, rate),
            chimney_delay,
            jet_low: [OnePole::default(); 2],
            jet_poles,
            jet_dc: DcBlock::new(jet_dc, rate),
            jet_delay,
            jet_tap: Tap::new(0.0),
            jet_tap_delay: 0.0,
            scale_gain: 1.0 + 0.8 * spec.scale,
            offset: 0.3 + 0.4 * spec.scale,
            vortex_weight: 4.0 * (0.28 - 0.24 * spec.scale),
            derivative_gain: period / TAU,
            previous_jet_flow: 0.0,
            previous_velocity: 0.0,
            noise: Noise::new(seed.wrapping_mul(2_654_435_761)),
            radiation: Biquad::default(),
            radiation_coefs: BiquadCoefs::band_pass((f0 * 6.0).clamp(1500.0, 9000.0), 0.9, rate),
            wind_noise: spec.noise,
            attack: smoothing(spec.attack / 5.0, rate),
            release: smoothing(0.010, rate),
            chiff: spec.chiff * (0.8 + 0.4 * touch),
            chiff_decay: 1.0 - smoothing(0.015 + 2.0 / f0, rate),
            valve: 0.0,
            foot: 0.0,
        }
    }

    pub(super) fn flow(&self) -> f32 {
        self.valve
    }

    pub(super) fn closing(&self) -> bool {
        self.foot < 1e-4
    }

    #[inline]
    pub(super) fn tick(
        &mut self,
        open: bool,
        sqrt_pressure: f32,
        inverse_pressure: f32,
        lines: &mut [Line; 3],
    ) -> f32 {
        let [body, jet, chimney] = lines;
        let (valve_target, rate) = if open {
            (1.0, self.attack)
        } else {
            (0.0, self.release)
        };
        self.valve += rate * (valve_target - self.valve);
        self.foot += rate * (self.valve - self.foot);
        let (speed, inv_speed) = if open && self.foot >= 0.999_99 {
            (sqrt_pressure, inverse_pressure)
        } else {
            let speed = sqrt_pressure * self.foot;
            (speed, speed.max(0.3).recip())
        };
        let mut reflected = self.body_low.lp(body.read(self.body_tap), self.body_pole);
        if self.chimney_delay != 0 {
            chimney.push(reflected);
            reflected = 0.82 * reflected - 0.18 * chimney.at(self.chimney_delay);
        }
        // Closing the pallet damps the standing wave in seconds rather than
        // in round trips, including the very long runs in the bass register.
        let reflection = if open {
            self.body_sign
        } else {
            self.body_sign * (self.closed_reflection + self.valve * (1.0 - self.closed_reflection))
        };
        let reflected = reflected * reflection;

        let convection = (self.jet_delay * inv_speed - 1.0).max(0.0);
        // Keep the tap accurate to 1/256 of a sample as the wind and pallet
        // move. A settled jet reuses the coefficients instead of rebuilding
        // the cubic interpolation every frame.
        if (convection - self.jet_tap_delay).abs() >= 1.0 / 256.0 {
            self.jet_tap = Tap::new(convection);
            self.jet_tap_delay = convection;
        }
        let first = self.jet_low[0].lp(jet.read(self.jet_tap), self.jet_poles[0]);
        let eta = self.jet_low[1].lp(first, self.jet_poles[1]);
        self.chiff *= self.chiff_decay;
        let gain = self.scale_gain * (1.0 + 0.6 * self.chiff) * inv_speed;
        let flow = speed * saturate(gain * eta + self.offset);
        let drive = 0.4 * self.derivative_gain * (flow - self.previous_jet_flow);
        self.previous_jet_flow = flow;
        // Solve v + k·v|v| = drive − 2b. This rationalized form avoids
        // subtracting nearly equal numbers while the pipe falls silent.
        let c = drive - 2.0 * reflected;
        let velocity = 2.0 * c / (1.0 + (1.0 + self.vortex_weight * c.abs()).sqrt());
        body.push(self.body_dc.tick(velocity + reflected));

        // Four independent parts of the random word approximate the spike's
        // four-uniform turbulence, without four serial RNG advances per voice.
        let bytes = self.noise.next().to_le_bytes();
        let sum =
            u32::from(bytes[0]) + u32::from(bytes[1]) + u32::from(bytes[2]) + u32::from(bytes[3]);
        let gaussian = (sum as f32 * (1.0 / 128.0) - 4.0) * 0.866;
        let turbulence = gaussian * speed * (0.02 + 0.04 * self.wind_noise + 0.6 * self.chiff);
        jet.push(self.jet_dc.tick(velocity) + turbulence);

        let radiation_noise = (2.0 * self.noise.unit() - 1.0)
            * (0.03 * self.wind_noise + 0.15 * self.chiff)
            * speed
            * speed;
        let sound = self.derivative_gain * (velocity - self.previous_velocity)
            + self.radiation.tick(radiation_noise, &self.radiation_coefs);
        self.previous_velocity = velocity;
        0.5 * sound
    }
}
