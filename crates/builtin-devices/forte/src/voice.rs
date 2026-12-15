//! Modal resonators and pickup curves from the approved Forte listening study.
//! All time constants are in seconds. The pickup and decimator run at 4x.
use std::f64::consts::TAU;

use crate::{Model, Patch};

const OS: usize = 4;
const REFERENCE_RATE: f64 = 48_000.0 * OS as f64;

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
        offset: f64,
    },
    Capacitive {
        rest: f64,
        zero: f64,
        trim: f64,
    },
}

fn overlap(x: f64) -> f64 {
    x / (1. + x * x).sqrt()
}

fn flux(motion: f64, drive: f64, offset: f64) -> f64 {
    let x = motion * drive;
    (overlap(x) + 1.25 * offset * x * x / (1. + x * x)) / drive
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
    low: [f64; 6],
    pole: f64,
    dc: f64,
    high_pass: f64,
    remaining: u32,
    release_frames: u32,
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
        let mut mode = |index: usize, ratio: f64, weight: f64, time: f64| {
            let freq = f * ratio;
            let ceiling = (rate * 0.49).min(match p.model {
                Model::Tine => 18000.,
                Model::Reed => 16500.,
            });
            let taper = ((ceiling - freq) / (rate * 0.125).min(4500.)).clamp(0., 1.);
            modes[index] = Mode::new(
                sr,
                freq,
                weight * taper * if index == 0 { 1. } else { 2. * p.brightness },
                time * sustain * if index == 0 { 1. } else { 0.5 + p.resonance },
            );
        };
        // Map the study's filter coefficients to the current sample rate.
        let pole = |alpha: f64| 1. - (1. - alpha).powf(REFERENCE_RATE / sr);
        let (pickup, drive, push, relax, hammer, damping, decay, low, high) = match p.model {
            Model::Tine => {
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
                        offset: p.position,
                    },
                    1.85 / (0.91 + 2.35 * p.distance),
                    0.46 * firm * v * v,
                    0.043,
                    (hammer * sr).round().max(4.),
                    0.225,
                    decay,
                    0.47,
                    0.00078,
                )
            }
            Model::Reed => {
                let level = v.powf(1.22) * (220. / f).powf(0.055);
                let edge = 0.32 + 0.68 * hard;
                let decay = (5.7 * (220. / f).powf(0.32)).clamp(2.1, 8.5);
                mode(0, 1., level, decay);
                mode(1, 7.35, 0.077 * edge * level, 0.14);
                mode(2, 21.2, 0.038 * edge * level, 0.062);
                contact[0] = Mode::new(
                    sr,
                    575. * (f / 220.).powf(0.09),
                    0.18 * p.wood * level,
                    0.037,
                );
                let rest = 0.24 + 1.35 * p.position;
                let drive = 2.1 / (0.54 + p.distance);
                let hammer =
                    (0.00024 + 0.00076 * (1. - hard) * (1. - 0.65 * v)) * (220. / f).powf(0.42);
                (
                    Pickup::Capacitive {
                        rest,
                        zero: overlap(rest),
                        trim: (1. + rest * rest).powf(1.5) / drive,
                    },
                    drive,
                    0.85 * v * v * edge,
                    0.079,
                    (hammer * sr).round().max(6.),
                    0.156,
                    decay,
                    0.31,
                    0.00115,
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
            low: [0.; 6],
            pole: pole(low).min(low),
            dc: 0.,
            high_pass: pole(high),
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
        self.low = old.low;
        self.dc = old.dc;
        self.last = old.last;
        if let Pickup::Magnetic {
            previous, offset, ..
        } = &mut self.pickup
        {
            *previous = flux(
                self.modes.iter().map(|m| m.y).sum(),
                self.drive * (1. + self.push),
                *offset,
            );
        }
    }

    pub(super) fn finished(&self) -> bool {
        self.remaining == 0
    }

    pub(super) fn render(&mut self, out: &mut [f32], damped: bool) {
        if damped {
            self.remaining = self.remaining.min(self.release_frames);
        }
        let count = out.len().min(self.remaining as usize);
        for sample in &mut out[..count] {
            for step in 0..OS {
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
                        offset,
                    } => {
                        let motion: f64 = self.modes.iter_mut().map(|m| m.tick(force)).sum();
                        let x = flux(motion * self.release, drive, *offset);
                        let voltage = (x - *previous) * *derivative;
                        *previous = x;
                        voltage + knock
                    }
                    Pickup::Capacitive { rest, zero, trim } => {
                        let motion: f64 = self.modes[..3].iter_mut().map(|m| m.tick(force)).sum();
                        let x = (overlap(*rest + motion * self.release * drive) - *zero) * *trim
                            + knock;
                        self.dc += (x - self.dc) * self.high_pass;
                        let ac = x - self.dc;
                        ac / (1. + 0.46 * ac * ac).sqrt()
                    }
                };
                if damped {
                    y += self.damper_noise.tick(self.damper_hit);
                    self.damper_hit = 0.;
                }
                for stage in &mut self.low {
                    *stage += self.pole * (y - *stage);
                    y = *stage;
                }
                if matches!(self.pickup, Pickup::Magnetic { .. }) {
                    self.dc += self.high_pass * (y - self.dc);
                    y -= self.dc;
                }
                if step == OS - 1 {
                    self.last = y;
                }
            }
            *sample += self.last as f32;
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
