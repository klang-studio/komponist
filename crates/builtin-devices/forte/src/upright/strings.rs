//! The sympathetic strings: every string whose damper is lifted resonates with the bridge.

use super::tuning::Tuning;
use super::{CULL_FLOOR, CULL_INTERVAL, FIRST_UNDAMPED, LANES, Lane, lerp};
use crate::upright_table::SLOW_T60;

/// Strings of MIDI 21 … 108, with their eight lowest partials.
pub(super) const FIRST_STRING: u8 = 21;
pub(super) const STRINGS: usize = 88;
/// Input gain of a free string at `pedal_resonance` = 1. A partial that
/// matches a sounding one exactly grows by about this factor times 3.5 per
/// second; a detuned one stays near this factor times 0.55 / Δf (Hz).
const PEDAL: f32 = 0.03;
/// Sympathetic strings stop above this frequency.
const STRING_CEILING: f32 = 6000.;

/// The strings whose dampers are lifted: every key with the pedal down and
/// the undamped treble always. Each is a bank of decaying phasors that the
/// bridge (the sum of the sounding voices) drives; a struck key's own string
/// is its voice and does not resonate here.
pub(super) struct Strings {
    re: Box<[Lane; STRINGS]>,
    im: Box<[Lane; STRINGS]>,
    cr: Box<[Lane; STRINGS]>,
    ci: Box<[Lane; STRINGS]>,
    damp: Box<[Lane; STRINGS]>,
    input: Box<[Lane; STRINGS]>,
    pan: Box<[[f32; 2]; STRINGS]>,
    open: [bool; STRINGS],
    damped: [bool; STRINGS],
    pub(super) active: [bool; STRINGS],
    pub(super) voiced: [bool; STRINGS],
    pub(super) coupling: f32,
    since_cull: u32,
}

impl Strings {
    pub(super) fn new(rate: f32, coupling: f32) -> Self {
        let mut strings = Self {
            re: Box::new([[0.; LANES]; STRINGS]),
            im: Box::new([[0.; LANES]; STRINGS]),
            cr: Box::new([[0.; LANES]; STRINGS]),
            ci: Box::new([[0.; LANES]; STRINGS]),
            damp: Box::new([[1.; LANES]; STRINGS]),
            input: Box::new([[0.; LANES]; STRINGS]),
            pan: Box::new([[1.; 2]; STRINGS]),
            open: [false; STRINGS],
            damped: [true; STRINGS],
            active: [false; STRINGS],
            voiced: [false; STRINGS],
            coupling,
            since_cull: 0,
        };
        for s in 0..STRINGS {
            let key = FIRST_STRING + s as u8;
            let k = f32::from(key);
            let tuning = Tuning::new(key);
            let damper_t60 = lerp(0.45, 0.12, ((k - 21.) / 63.).clamp(0., 1.));
            for n in 0..LANES {
                let freq = tuning.partial(n);
                if freq >= (0.45 * rate).min(STRING_CEILING) {
                    continue;
                }
                let r = (-6.91 / (tuning.t60(&SLOW_T60, n) * rate)).exp();
                let w = std::f32::consts::TAU * freq / rate;
                strings.cr[s][n] = r * w.cos();
                strings.ci[s][n] = r * w.sin();
                strings.input[s][n] = PEDAL * 6.91 / rate;
                let damp_sigma = 6.91 / damper_t60 * (1. + 0.04 * (n + 1) as f32);
                strings.damp[s][n] = (-damp_sigma / rate).exp();
            }
            let p = ((k - 64.) / 44.).clamp(-1., 1.) * 0.5;
            let angle = (p + 1.) * std::f32::consts::FRAC_PI_4;
            strings.pan[s] = [angle.cos(), angle.sin()].map(|g| g * std::f32::consts::SQRT_2);
            // Start damped: apply the damper to the coefficients.
            for n in 0..LANES {
                strings.cr[s][n] *= strings.damp[s][n];
                strings.ci[s][n] *= strings.damp[s][n];
            }
        }
        strings
    }

    pub(super) fn reset(&mut self) {
        for s in 0..STRINGS {
            self.re[s] = [0.; LANES];
            self.im[s] = [0.; LANES];
            self.active[s] = false;
        }
    }

    /// Lifts or drops the dampers; `pedal` lifts all, the treble has none.
    pub(super) fn set_pedal(&mut self, pedal: bool) {
        for s in 0..STRINGS {
            let open = pedal || FIRST_STRING + s as u8 >= FIRST_UNDAMPED;
            self.open[s] = open;
            if open == !self.damped[s] {
                continue;
            }
            self.damped[s] = !open;
            for n in 0..LANES {
                let k = if open {
                    1. / self.damp[s][n]
                } else {
                    self.damp[s][n]
                };
                self.cr[s][n] *= k;
                self.ci[s][n] *= k;
            }
        }
    }

    /// Drives the free strings with `bridge`; adds them to `out` (mono, for the
    /// body) and to the stereo mix.
    pub(super) fn render(
        &mut self,
        bridge: &[f32],
        out: &mut [f32],
        left: &mut [f32],
        right: &mut [f32],
    ) {
        // A silent bridge wakes no string, so idle strings cost nothing.
        if bridge.iter().any(|x| x.abs() > 1e-7) {
            for s in 0..STRINGS {
                if self.open[s] && !self.voiced[s] {
                    self.active[s] = true;
                }
            }
        }
        for (frame, &x) in bridge.iter().enumerate() {
            let (mut l, mut r, mut m) = (0f32, 0f32, 0f32);
            for s in 0..STRINGS {
                if !self.active[s] {
                    continue;
                }
                let drive = if self.open[s] && !self.voiced[s] {
                    x * self.coupling
                } else {
                    0.
                };
                let (re, im) = (&mut self.re[s], &mut self.im[s]);
                let (cr, ci, g) = (&self.cr[s], &self.ci[s], &self.input[s]);
                let mut sum = 0f32;
                for lane in 0..LANES {
                    let next = re[lane] * cr[lane] - im[lane] * ci[lane] + g[lane] * drive;
                    im[lane] = re[lane] * ci[lane] + im[lane] * cr[lane];
                    re[lane] = next;
                    sum += im[lane];
                }
                m += sum;
                l += sum * self.pan[s][0];
                r += sum * self.pan[s][1];
            }
            out[frame] += m;
            left[frame] += l;
            right[frame] += r;
        }
        self.since_cull += bridge.len() as u32;
        if self.since_cull >= CULL_INTERVAL {
            self.since_cull = 0;
            for s in 0..STRINGS {
                if self.active[s] {
                    let energy = (0..LANES)
                        .map(|n| self.re[s][n].powi(2) + self.im[s][n].powi(2))
                        .fold(0f32, f32::max);
                    if energy < CULL_FLOOR {
                        self.active[s] = false;
                        self.re[s] = [0.; LANES];
                        self.im[s] = [0.; LANES];
                    }
                }
            }
        }
    }
}
