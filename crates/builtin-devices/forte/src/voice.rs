//! Modal resonators and pickup curves from the approved Forte listening study.
//! All time constants are in seconds. Voices and the pickup run at 4x; each
//! model's [`Bus`] sums its voices there, runs the shared preamp and tone
//! filter, and decimates.
use std::f64::consts::{PI, TAU};

use crate::{Model, Patch};

const OS: usize = 4;
const REFERENCE_RATE: f64 = 48_000.0 * OS as f64;

/// Oversampled steps in `frames` output frames.
pub(super) fn oversampled(frames: f32) -> u32 {
    (frames.round() as u32) * OS as u32
}

/// Map the study's filter coefficients to the current oversampled rate.
fn pole(alpha: f64, sr: f64) -> f64 {
    1. - (1. - alpha).powf(REFERENCE_RATE / sr)
}

#[derive(Clone, Copy, Default)]
struct Mode {
    a: f64,
    b: f64,
    gain: f64,
    y: f64,
    z: f64,
}

impl Mode {
    fn new(rate: f64, freq: f64, gain: f64, seconds: f64) -> Self {
        let r = (-1000f64.ln() / (rate * seconds)).exp();
        let angle = TAU * freq / rate;
        Self {
            a: 2. * r * angle.cos(),
            b: -r * r,
            gain: gain * angle.sin() / r,
            y: 0.,
            z: 0.,
        }
    }

    fn tick(&mut self, force: f64) -> f64 {
        let next = self.a * self.y + self.b * self.z + self.gain * force;
        self.z = self.y;
        self.y = next;
        next
    }

    // Stop subnormal tails before they slow down the audio thread.
    fn silence_floor(&mut self) {
        if self.y.abs().max(self.z.abs()) < 1e-25 {
            self.y = 0.;
            self.z = 0.;
        }
    }
}

struct Hammer {
    length: u32,
    elapsed: u32,
}

impl Hammer {
    fn tick(&mut self) -> f64 {
        if self.elapsed == self.length {
            return 0.;
        }
        let phase = self.elapsed as f64 / self.length as f64;
        self.elapsed += 1;
        (1. - (TAU * phase).cos()) / self.length as f64
    }
}

enum Pickup {
    Magnetic {
        previous: f64,
        derivative: f64,
        rest: f64,
    },
    Capacitive {
        rest: f64,
        zero: f64,
        trim: f64,
    },
}

/// Field strength across the pole face (Tine), or the reed's capacitance to
/// the slotted plate (Reed), `y` in widths from the centre: bell shaped, so a
/// centred tip gives the octave and little fundamental, a tip on the flank
/// mostly the fundamental, and a swing over the centre strong harmonics.
fn field(y: f64) -> f64 {
    1. / (1. + y * y)
}

/// Where the field has no curvature and its steepest slope.
const FLANK: f64 = 0.577_350_269_189_625_8;
/// The closest rest point to the axis, at pickup position 1.
const AXIS: f64 = 0.1;
/// Field width in units of driven motion. Matches the earlier even/odd
/// balance at the default position.
const WIDTH: f64 = 0.8;
/// The rest point at the default pickup position (40 %).
const NOMINAL: f64 = FLANK - (FLANK - AXIS) * 0.4;

fn slope(y: f64) -> f64 {
    2. * y / ((1. + y * y) * (1. + y * y))
}

/// Flux through the coil, at unit small-signal gain at the default position:
/// the flank is a little louder, the axis much quieter.
fn flux(motion: f64, drive: f64, rest: f64) -> f64 {
    let x = motion * drive * WIDTH;
    (field(rest) - field(rest + x)) / (slope(NOMINAL) * WIDTH * drive)
}

pub(super) struct Voice {
    modes: [Mode; 6],
    contact: [Mode; 3],
    contact_frames: u32,
    hammer: Hammer,
    pickup: Pickup,
    drive: f64,
    push: f64,
    relax: f64,
    damping: f64,
    damper_noise: Mode,
    damper_hit: f64,
    release: f64,
    remaining: u32,
    release_frames: u32,
    /// The newest oversampled pickup sample, before the bus.
    pub(super) last: f64,
}

impl Voice {
    pub(super) fn new(p: Patch, rate: f64, key: u8, velocity: u8) -> Self {
        let sr = rate * OS as f64;
        // Stable key-to-key drift, independent of voice allocation.
        let cents = p.age * 8. * (f64::from(key) * 7.31).sin();
        let f = 440. * 2f64.powf((key as f64 - 69. + cents / 100.) / 12.);
        let v = (velocity as f64 / 127.).powf(2f64.powf(2. * p.curve - 1.));
        let v = (0.65 + (v - 0.65) * (2. * p.dynamics)).clamp(0.01, 1.);
        let sustain = 2f64.powf(3. * (p.decay - 0.5));
        let tail = 2f64.powf(2. * (p.release - p.damper));
        let hard = p.hardness;
        let mut modes = [Mode::default(); 6];
        let mut contact = [Mode::default(); 3];
        // The Tine's second mode is the tone bar's partner of the fundamental:
        // brightness leaves the beating alone.
        let partner = |index: usize| index == 0 || (p.model != Model::Reed && index == 1);
        let mut mode = |index: usize, ratio: f64, weight: f64, time: f64| {
            let freq = f * ratio;
            let ceiling = (rate * 0.49).min(match p.model {
                Model::Reed => 16500.,
                // Upright strikes never reach the electric voice.
                Model::Tine | Model::Upright => 18000.,
            });
            let taper = ((ceiling - freq) / (rate * 0.125).min(4500.)).clamp(0., 1.);
            modes[index] = Mode::new(
                sr,
                freq,
                weight
                    * taper
                    * if partner(index) {
                        1.
                    } else {
                        2. * p.brightness
                    },
                time * sustain * if index == 0 { 1. } else { 0.5 + p.resonance },
            );
        };
        let (pickup, drive, push, relax, hammer, damping, decay) = match p.model {
            Model::Tine | Model::Upright => {
                let level = v.powf(1.34) * (220. / f).powf(0.12);
                let decay = (8.8 * (220. / f).powf(0.27)).clamp(3.2, 13.);
                let edge = (0.16 + 0.84 * hard) * (0.14 + 1.6 * v * v);
                let u = ((hard - 0.46) / 0.54).clamp(0., 1.);
                let firm = u * u * (3. - 2. * u);
                mode(0, 1., 0.88 * level, decay);
                mode(1, 1. + 0.65 / f, 0.12 * level, decay * 0.56);
                mode(2, 2.006, 0.032 * edge * level, 0.82);
                for (i, (ratio, weight, time)) in [
                    (6.267, 0.058 * (1. - 0.28 * firm), 0.54 - 0.365 * firm),
                    (16.93, 0.027 * (1. - 0.45 * firm), 0.245 - 0.145 * firm),
                    (32.4, 0.013 * (1. - 0.52 * firm), 0.096 - 0.042 * firm),
                ]
                .into_iter()
                .enumerate()
                {
                    mode(
                        i + 3,
                        ratio,
                        weight * edge * level * (1. - 0.32 * p.wood),
                        time * (1. - 0.35 * p.wood),
                    );
                }
                let scale = (f / 330.).powf(0.085);
                contact = [
                    (315., 0.25, 0.055),
                    (720., 0.17, 0.030),
                    (1180., 0.08, 0.019),
                ]
                .map(|(hz, gain, t)| {
                    Mode::new(sr, hz * scale, gain * level * (0.35 + 0.65 * v) * p.wood, t)
                });
                let hammer =
                    (0.00009 + 0.00055 * (1. - hard) * (1.12 - 0.72 * v)) * (220. / f).powf(0.52);
                (
                    Pickup::Magnetic {
                        previous: 0.,
                        derivative: sr / (TAU * f),
                        rest: FLANK - (FLANK - AXIS) * p.position,
                    },
                    1.85 / (0.91 + 2.35 * p.distance),
                    0.46 * firm * v * v,
                    0.043,
                    (hammer * sr).round().max(4.),
                    0.225,
                    decay,
                )
            }
            Model::Reed => {
                let level = v.powf(1.22) * (220. / f).powf(0.055);
                let edge = 0.32 + 0.68 * hard;
                // Broadband decay of 37 notes of Greg Sullivan's Wurlitzer
                // EP200 samples (CC BY 3.0); see the Reed calibration notes.
                let decay = (9.5 * (220. / f).powf(0.79)).clamp(1.5, 30.);
                mode(0, 1., level, decay);
                mode(1, 7.35, 0.077 * edge * level, 0.14);
                mode(2, 21.2, 0.038 * edge * level, 0.062);
                contact[0] = Mode::new(
                    sr,
                    575. * (f / 220.).powf(0.09),
                    0.18 * p.wood * level,
                    0.037,
                );
                // Position centres the reed in the slot; the swing in slot
                // widths falls with the register (bass reeds bark most).
                let rest = REED_REST + 0.7 * (0.4 - p.position);
                let drive = (REED_SWING * (220. / f).powf(REED_SWING_TILT)).min(REED_SWING_MAX)
                    * 1.12
                    / (0.54 + p.distance);
                let hammer =
                    (0.00024 + 0.00076 * (1. - hard) * (1. - 0.65 * v)) * (220. / f).powf(0.42);
                (
                    Pickup::Capacitive {
                        rest,
                        zero: field(rest),
                        // The bell limits the charge swing; keep the touch's
                        // dynamic range of the earlier model (the recordings
                        // are normalized and say nothing about it).
                        trim: (1. + (drive * level / REED_LEVEL_KNEE).powi(2)).sqrt()
                            / (slope(REED_REST) * drive),
                    },
                    drive,
                    0.85 * v * v * edge,
                    0.079,
                    (hammer * sr).round().max(6.),
                    0.156,
                    decay,
                )
            }
        };
        let drive = drive * (0.5 + p.character);
        Self {
            modes,
            contact,
            // Even the slowest contact mode is below -150 dB by 150 ms.
            contact_frames: if p.wood > 0. { (rate * 0.15) as u32 } else { 0 },
            pickup,
            drive,
            push,
            relax: (-1. / (sr * relax)).exp(),
            hammer: Hammer {
                length: hammer as u32,
                elapsed: 0,
            },
            damper_noise: Mode::new(sr, 370. + 0.15 * f, p.noise * 0.025, 0.045),
            damper_hit: 1.,
            damping: (-1000f64.ln() / (sr * damping * tail)).exp(),
            release: 1.,
            remaining: (2. * decay * sustain * rate) as u32,
            release_frames: (0.42 * tail * rate) as u32,
            last: 0.,
        }
    }

    // A second blow adds energy to the moving body. Bake any earlier damper
    // loss into both delay samples before lifting the damper. Rebase the flux
    // derivative at the new drive so a changed velocity cannot create an impulse.
    pub(super) fn inherit(&mut self, old: &Self) {
        for (next, prior) in self.modes.iter_mut().zip(&old.modes) {
            next.y = prior.y * old.release;
            next.z = prior.z * old.release;
        }
        self.last = old.last;
        if let Pickup::Magnetic { previous, rest, .. } = &mut self.pickup {
            *previous = flux(
                self.modes.iter().map(|m| m.y).sum(),
                self.drive * (1. + self.push),
                *rest,
            );
        }
    }

    pub(super) fn finished(&self) -> bool {
        self.remaining == 0
    }

    /// Adds the oversampled pickup signal to `bus` (four samples a frame).
    pub(super) fn render(&mut self, bus: &mut [f64], damped: bool) {
        if damped {
            self.remaining = self.remaining.min(self.release_frames);
        }
        let count = (bus.len() / OS).min(self.remaining as usize);
        for frame in bus[..count * OS].as_chunks_mut::<OS>().0 {
            for (step, sample) in frame.iter_mut().enumerate() {
                let force = self.hammer.tick();
                if damped {
                    self.release *= self.damping;
                }
                let drive = self.drive * (1. + self.push);
                self.push *= self.relax;
                let knock = if self.contact_frames == 0 {
                    0.
                } else {
                    self.contact.iter_mut().map(|m| m.tick(force)).sum()
                };
                let mut y = match &mut self.pickup {
                    Pickup::Magnetic {
                        previous,
                        derivative,
                        rest,
                    } => {
                        let motion: f64 = self.modes.iter_mut().map(|m| m.tick(force)).sum();
                        let x = flux(motion * self.release, drive, *rest);
                        let voltage = (x - *previous) * *derivative;
                        *previous = x;
                        voltage + knock
                    }
                    // Charge on the shared plate; the bus runs the preamp.
                    Pickup::Capacitive { rest, zero, trim } => {
                        let motion: f64 = self.modes[..3].iter_mut().map(|m| m.tick(force)).sum();
                        (*zero - field(*rest + motion * self.release * drive)) * *trim + knock
                    }
                };
                if damped {
                    y += self.damper_noise.tick(self.damper_hit);
                    self.damper_hit = 0.;
                }
                *sample += y;
                if step == OS - 1 {
                    self.last = y;
                }
            }
            self.contact_frames = self.contact_frames.saturating_sub(1);
            self.remaining -= 1;
            if self.remaining.is_multiple_of(256) {
                for m in self.modes.iter_mut().chain(&mut self.contact) {
                    m.silence_floor();
                }
                if self.push < 1e-25 {
                    self.push = 0.;
                }
            }
        }
    }
}

/// Taps of the decimation filter: a Kaiser-windowed sinc with about 80 dB of
/// stop band, which passes 0.42 and stops 0.58 of the output rate, so
/// nothing folds back below 0.42 of it.
const TAPS: usize = 127;
const KAISER_BETA: f64 = 7.857;
/// The reed's rest in slot widths at the default position, its swing per
/// unit motion at 220 Hz, the swing's fall with the register and its cap in
/// the bass. Fitted to the harmonics of Greg Sullivan's Wurlitzer EP200
/// samples (CC BY 3.0, Reed calibration, internal notes).
const REED_REST: f64 = 0.4;
const REED_SWING: f64 = 3.0;
const REED_SWING_TILT: f64 = 1.3;
const REED_SWING_MAX: f64 = 3.0;
/// Swing above which the Reed's output gain rises to restore its dynamics.
const REED_LEVEL_KNEE: f64 = 0.9;
/// Curvature of the Reed preamp. The study's 0.46 saturated a single voice;
/// on the sum it leaves headroom for chords.
const PREAMP: f64 = 0.46 / 4.;
/// Frames a bus renders in one pass.
pub(super) const CHUNK: usize = 256;
/// How long a bus keeps running after its last voice, in seconds.
const LINGER: f64 = 0.1;

fn bessel_i0(x: f64) -> f64 {
    let (mut sum, mut term, mut k) = (1., 1., 1.);
    while term > 1e-12 * sum {
        term *= (x / (2. * k)) * (x / (2. * k));
        sum += term;
        k += 1.;
    }
    sum
}

/// The low-pass in front of taking every fourth sample, cut at the output
/// rate's Nyquist frequency.
fn decimator() -> Vec<f64> {
    let cutoff = 0.5 / OS as f64;
    let middle = (TAPS - 1) as f64 / 2.;
    let taps: Vec<f64> = (0..TAPS)
        .map(|n| {
            let t = n as f64 - middle;
            let sinc = if t == 0. {
                2. * cutoff
            } else {
                (TAU * cutoff * t).sin() / (PI * t)
            };
            let window = bessel_i0(KAISER_BETA * (1. - (t / middle).powi(2)).sqrt())
                / bessel_i0(KAISER_BETA);
            sinc * window
        })
        .collect();
    let sum: f64 = taps.iter().sum();
    taps.into_iter().map(|c| c / sum).collect()
}

/// One model's shared signal path at 4x: every voice of the model adds its
/// pickup signal, then one preamp (Reed: AC coupling and a saturating stage
/// on the sum, so chords intermodulate like on the shared plate), the tone
/// filter of the study, and the decimator.
pub(super) struct Bus {
    reed: bool,
    pole: f64,
    high_pass: f64,
    low: [f64; 6],
    dc: f64,
    fir: Vec<f64>,
    /// `TAPS - 1` filtered samples of history, then one pass of input.
    buffer: Vec<f64>,
    ring: u32,
    linger: u32,
}

impl Bus {
    /// Off the audio thread: allocates its buffers.
    pub(super) fn new(rate: f64, model: Model) -> Self {
        let sr = rate * OS as f64;
        let reed = model == Model::Reed;
        let (low, high) = if reed {
            (0.31, 0.00115)
        } else {
            (0.47, 0.00078)
        };
        Self {
            reed,
            pole: pole(low, sr).min(low),
            high_pass: pole(high, sr),
            low: [0.; 6],
            dc: 0.,
            fir: decimator(),
            buffer: vec![0.; TAPS - 1 + CHUNK * OS],
            ring: 0,
            linger: (LINGER * rate) as u32,
        }
    }

    pub(super) fn reset(&mut self) {
        self.low = [0.; 6];
        self.dc = 0.;
        self.buffer.fill(0.);
        self.ring = 0;
    }

    /// Starts a pass of `frames` (at most [`CHUNK`]) and returns its zeroed input.
    pub(super) fn begin(&mut self, frames: usize) -> &mut [f64] {
        if self.ring > 0 {
            self.ring = self.ring.saturating_sub(frames as u32);
            if self.ring == 0 {
                self.reset();
            }
        }
        let input = &mut self.buffer[TAPS - 1..][..frames * OS];
        input.fill(0.);
        input
    }

    /// The input of the current pass; marks the bus as sounding.
    pub(super) fn input(&mut self, frames: usize) -> &mut [f64] {
        self.ring = self.linger;
        &mut self.buffer[TAPS - 1..][..frames * OS]
    }

    /// Runs the shared stages over the pass and adds it to `out`.
    pub(super) fn finish(&mut self, out: &mut [f32]) {
        if self.ring == 0 {
            return;
        }
        let history = TAPS - 1;
        let count = out.len() * OS;
        for y in &mut self.buffer[history..history + count] {
            let mut x = *y;
            if self.reed {
                self.dc += (x - self.dc) * self.high_pass;
                let ac = x - self.dc;
                x = ac / (1. + PREAMP * ac * ac).sqrt();
            }
            for stage in &mut self.low {
                *stage += self.pole * (x - *stage);
                x = *stage;
            }
            if !self.reed {
                self.dc += self.high_pass * (x - self.dc);
                x -= self.dc;
            }
            *y = x;
        }
        for (k, sample) in out.iter_mut().enumerate() {
            let newest = history + k * OS + OS - 1;
            let window = &self.buffer[newest + 1 - TAPS..=newest];
            let y: f64 = self
                .fir
                .iter()
                .zip(window.iter().rev())
                .map(|(c, x)| c * x)
                .sum();
            *sample += y as f32;
        }
        self.buffer.copy_within(count..count + history, 0);
        if self.dc.abs() < 1e-25 {
            self.dc = 0.;
        }
        for stage in &mut self.low {
            if stage.abs() < 1e-25 {
                *stage = 0.;
            }
        }
    }
}
