//! A beating reed coupled to a conical or cylindrical waveguide resonator.

use core::f32::consts::TAU;

use komponist_device_core::dsp::{OnePole, pole};

use super::waveguide::{DcBlock, Line, Tap, dc_phase_delay, low_pass_phase_delay};
use crate::dsp::{Noise, smoothing};

#[derive(Clone, Copy)]
pub(super) struct ReedSpec {
    cylindrical: bool,
    tongue: f32,
    q: f32,
    slot: f32,
    pressure: f32,
    brightness: f32,
    attack: f32,
}

impl ReedSpec {
    pub(super) const TRUMPET: Self = Self {
        cylindrical: false,
        tongue: 1.30,
        q: 12.0,
        slot: 0.35,
        pressure: 0.55,
        brightness: 10.0,
        attack: 0.006,
    };
    pub(super) const TROMBONE: Self = Self {
        cylindrical: false,
        tongue: 1.25,
        q: 10.0,
        slot: 0.40,
        pressure: 0.60,
        brightness: 8.0,
        attack: 0.012,
    };
    // These round-2 values keep the cylindrical reed in the odd-dominant
    // mode over the intended wind range.
    pub(super) const CROMORNE: Self = Self {
        cylindrical: true,
        tongue: 2.0,
        q: 10.0,
        slot: 0.25,
        pressure: 0.80,
        brightness: 7.0,
        attack: 0.006,
    };
}

pub(super) struct Reed {
    resonance: Tap,
    reflection: f32,
    closed_reflection: f32,
    loss: OnePole,
    pole: f32,
    dc: DcBlock,
    tongue: f32,
    velocity: f32,
    spring: f32,
    damping: f32,
    bell: DcBlock,
    previous: f32,
    derivative: f32,
    slot: f32,
    pressure: f32,
    valve: f32,
    attack: f32,
    release: f32,
    noise: Noise,
}

impl Reed {
    pub(super) fn new(f0: f32, rate: f32, spec: ReedSpec, seed: u32, line: &mut Line) -> Self {
        let period = rate / f0;
        let (round, reflection) = if spec.cylindrical {
            (period * 0.5, -0.97)
        } else {
            (period, 0.97)
        };
        let pole = pole(f0 * spec.brightness, rate);
        let dc = 0.15 * f0;
        let compensation = low_pass_phase_delay(pole, f0, rate) + dc_phase_delay(dc, f0, rate);
        let delay = (round - compensation).max(2.0) - 1.0;
        // Prewarp the symplectic Euler step. Velocity is in displacements
        // per frame, so the two coefficients already include the time step.
        let frequency = (f0 * spec.tongue).min(0.3 * rate);
        let w = 2.0 * (TAU * frequency / rate * 0.5).sin();
        line.reset(delay);
        Self {
            resonance: Tap::new(delay),
            reflection,
            closed_reflection: (-round / (0.032 * rate)).exp(),
            loss: OnePole::default(),
            pole,
            dc: DcBlock::new(dc, rate),
            tongue: 0.0,
            velocity: 0.0,
            spring: w * w,
            damping: w / spec.q,
            bell: DcBlock::new((f0 * 0.8).max(80.0), rate),
            previous: 0.0,
            derivative: period / TAU,
            slot: spec.slot,
            pressure: spec.pressure,
            valve: 0.0,
            attack: smoothing(spec.attack / 3.0, rate),
            release: smoothing(0.008, rate),
            noise: Noise::new((seed ^ 0x5eed).wrapping_mul(2_654_435_761)),
        }
    }

    pub(super) fn flow(&self) -> f32 {
        self.valve
    }

    #[inline]
    pub(super) fn tick(&mut self, open: bool, pressure: f32, line: &mut Line) -> f32 {
        let (target, rate) = if open {
            (1.0, self.attack)
        } else {
            (0.0, self.release)
        };
        self.valve += rate * (target - self.valve);
        let pressure = self.pressure * pressure * self.valve * (0.998 + 0.004 * self.noise.unit());
        let back = line.read(self.resonance);
        let reflection = if open {
            self.reflection
        } else {
            self.reflection * (self.closed_reflection + self.valve * (1.0 - self.closed_reflection))
        };
        let returning = reflection * self.loss.lp(back, self.pole);
        // Bernoulli flow through the pressure-controlled slot, solved in
        // closed form for either direction.
        let slot = self.slot * (1.0 + self.tongue).max(0.0);
        let differential = pressure - 2.0 * returning;
        let root = 0.5 * ((slot * slot + 4.0 * differential.abs()).sqrt() - slot);
        let flow = (slot * root).copysign(differential);
        let pressure_drop = (root * root).copysign(differential);
        line.push(self.dc.tick(returning + flow));

        self.velocity -= self.spring * (self.tongue + pressure_drop) + self.damping * self.velocity;
        self.tongue += self.velocity;
        if self.tongue < -1.0 {
            self.tongue = -1.0;
            self.velocity = 0.0;
        }
        let sound = 0.6 * self.bell.tick((back - self.previous) * self.derivative);
        self.previous = back;
        sound
    }
}
