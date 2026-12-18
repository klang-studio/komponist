//! Jet-drive physical model. A waveguide reflects the mouth pressure at the top
//! of the pipe. The returning acoustic flow deflects the delayed jet, which
//! feeds the resonator through the labium and the nonlinear vortex loss.

use core::f32::consts::TAU;

use klang_dsp::biquad::{Biquad, BiquadCoefs};
use komponist_device_core::dsp::{flush, pole};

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
    body_low: f32,
    body_pole: f32,
    body_dc: DcBlock,
    chimney_delay: usize,
    jet_low: [f32; 2],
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
        // The biquad must stay below Nyquist even on the lowest host rate.
        let radiation_center = (f0 * 6.0).clamp(1500.0, 9000.0).min(rate * 0.45);
        Self {
            body_tap: Tap::new(body_delay),
            body_sign: if open { -0.99 } else { 0.99 },
            closed_reflection: (-body_period / (0.035 * rate)).exp(),
            body_low: 0.0,
            body_pole,
            body_dc: DcBlock::new(body_dc, rate),
            chimney_delay,
            jet_low: [0.0; 2],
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
            radiation_coefs: BiquadCoefs::band_pass(radiation_center, 0.9, rate),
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
        self.body_low = low_pass(body.read(self.body_tap), self.body_low, self.body_pole);
        let mut reflected = self.body_low;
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

        let jet_back = self.jet_back(jet, inv_speed);
        self.jet_low[0] = low_pass(jet_back, self.jet_low[0], self.jet_poles[0]);
        self.jet_low[1] = low_pass(self.jet_low[0], self.jet_low[1], self.jet_poles[1]);
        let eta = self.jet_low[1];
        self.chiff *= self.chiff_decay;
        let gain = self.scale_gain * (1.0 + 0.6 * self.chiff) * inv_speed;
        let flow = speed * saturate(gain * eta + self.offset);
        let drive = 0.4 * self.derivative_gain * (flow - self.previous_jet_flow);
        self.previous_jet_flow = flow;
        // Solve v + k·v|v| = drive − 2b. This rationalized form avoids
        // subtracting nearly equal numbers while the pipe falls silent.
        let c = drive - 2.0 * reflected;
        let velocity = 2.0 * c / (1.0 + (1.0 + self.vortex_weight * c.abs()).sqrt());
        self.radiate(velocity, reflected, speed, body, jet)
    }

    #[inline]
    fn jet_back(&mut self, jet: &Line, inverse_speed: f32) -> f32 {
        let convection = (self.jet_delay * inverse_speed - 1.0).max(0.0);
        // Keep the tap accurate to 1/256 of a sample as the wind and pallet
        // move. A settled jet reuses its cubic coefficients.
        if (convection - self.jet_tap_delay).abs() >= 1.0 / 256.0 {
            self.jet_tap = Tap::new(convection);
            self.jet_tap_delay = convection;
        }
        jet.read(self.jet_tap)
    }

    pub(super) fn no_chimney(&self) -> bool {
        self.chimney_delay == 0
    }

    #[inline]
    fn radiate(
        &mut self,
        velocity: f32,
        reflected: f32,
        speed: f32,
        body: &mut Line,
        jet: &mut Line,
    ) -> f32 {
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

#[inline]
fn low_pass(x: f32, state: f32, pole: f32) -> f32 {
    flush(x + (state - x) * pole)
}

pub(super) const LANES: usize = 8;
type Lane = [f32; LANES];

pub(super) struct OpenLane<'a> {
    pub(super) pipe: &'a mut Flue,
    pub(super) lines: &'a mut [Line; 3],
    pub(super) meter: &'a mut f32,
    pub(super) mix: [f32; 2],
}

/// Keep lane state packed in contiguous arrays for a complete wind window.
/// The long histories are still separate per pipe because their taps follow
/// each rank's pitch. All coefficients and feedback other than the history
/// reads run lane-wise with the same equations as a scalar open pipe.
pub(super) fn render_open(
    mut lanes: [OpenLane<'_>; LANES],
    pressure: &[super::Pressure],
    output: &mut [[f32; 2]],
) {
    let get =
        |extract: fn(&Flue) -> f32| std::array::from_fn::<_, LANES, _>(|i| extract(lanes[i].pipe));
    let attack = get(|pipe| pipe.attack);
    let chiff_decay = get(|pipe| pipe.chiff_decay);
    let offset = get(|pipe| pipe.offset);
    let scale_gain = get(|pipe| pipe.scale_gain);
    let derivative = get(|pipe| 0.4 * pipe.derivative_gain);
    let vortex = get(|pipe| pipe.vortex_weight);
    let body_pole = get(|pipe| pipe.body_pole);
    let body_sign = get(|pipe| pipe.body_sign);
    let jet_pole_0 = get(|pipe| pipe.jet_poles[0]);
    let jet_pole_1 = get(|pipe| pipe.jet_poles[1]);
    let mut valve = get(|pipe| pipe.valve);
    let mut foot = get(|pipe| pipe.foot);
    let mut chiff = get(|pipe| pipe.chiff);
    let mut body_low = get(|pipe| pipe.body_low);
    let mut jet_low_0 = get(|pipe| pipe.jet_low[0]);
    let mut jet_low_1 = get(|pipe| pipe.jet_low[1]);
    let mut flow = get(|pipe| pipe.previous_jet_flow);
    let mix_l: Lane = std::array::from_fn(|i| lanes[i].mix[0]);
    let mix_r: Lane = std::array::from_fn(|i| lanes[i].mix[1]);
    let mut peak = [0.0_f32; LANES];
    let settled = foot.iter().all(|&value| value >= 0.999_99);

    for (wind, frame) in pressure.iter().zip(output) {
        valve = std::array::from_fn(|i| valve[i] + attack[i] * (1.0 - valve[i]));
        foot = std::array::from_fn(|i| foot[i] + attack[i] * (valve[i] - foot[i]));
        chiff = std::array::from_fn(|i| chiff[i] * chiff_decay[i]);
        let (speed, inverse): (Lane, Lane) = if settled {
            ([wind.sqrt; LANES], [wind.inverse; LANES])
        } else {
            let speed: Lane = std::array::from_fn(|i| {
                if foot[i] >= 0.999_99 {
                    wind.sqrt
                } else {
                    wind.sqrt * foot[i]
                }
            });
            let inverse = std::array::from_fn(|i| {
                if foot[i] >= 0.999_99 {
                    wind.inverse
                } else {
                    speed[i].max(0.3).recip()
                }
            });
            (speed, inverse)
        };
        let body: Lane = std::array::from_fn(|i| lanes[i].lines[0].read(lanes[i].pipe.body_tap));
        let jet: Lane = std::array::from_fn(|i| {
            let lane = &mut lanes[i];
            lane.pipe.jet_back(&lane.lines[1], inverse[i])
        });
        body_low = std::array::from_fn(|i| low_pass(body[i], body_low[i], body_pole[i]));
        jet_low_0 = std::array::from_fn(|i| low_pass(jet[i], jet_low_0[i], jet_pole_0[i]));
        jet_low_1 = std::array::from_fn(|i| low_pass(jet_low_0[i], jet_low_1[i], jet_pole_1[i]));
        let reflected: Lane = std::array::from_fn(|i| body_low[i] * body_sign[i]);
        let previous_flow = flow;
        flow = std::array::from_fn(|i| {
            let gain = scale_gain[i] * (1.0 + 0.6 * chiff[i]) * inverse[i];
            speed[i] * saturate(gain * jet_low_1[i] + offset[i])
        });
        let velocity: Lane = std::array::from_fn(|i| {
            let c = derivative[i] * (flow[i] - previous_flow[i]) - 2.0 * reflected[i];
            2.0 * c / (1.0 + (1.0 + vortex[i] * c.abs()).sqrt())
        });
        let radiated: Lane = std::array::from_fn(|i| {
            let lane = &mut lanes[i];
            lane.pipe.chiff = chiff[i];
            let [body, jet, _] = lane.lines;
            lane.pipe
                .radiate(velocity[i], reflected[i], speed[i], body, jet)
        });
        for i in 0..LANES {
            frame[0] += radiated[i] * mix_l[i];
            frame[1] += radiated[i] * mix_r[i];
            peak[i] = peak[i].max(radiated[i].abs());
        }
    }

    let decay = 1.0 - 0.001 * pressure.len() as f32;
    for (i, lane) in lanes.into_iter().enumerate() {
        lane.pipe.valve = valve[i];
        lane.pipe.foot = foot[i];
        lane.pipe.chiff = chiff[i];
        lane.pipe.body_low = body_low[i];
        lane.pipe.jet_low = [jet_low_0[i], jet_low_1[i]];
        lane.pipe.previous_jet_flow = flow[i];
        *lane.meter = (peak[i] * mix_l[i].max(mix_r[i])).max(*lane.meter * decay);
    }
}
