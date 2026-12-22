use crate::{
    Controls,
    breath::{self, Automatic, Character, Input},
    device::Wire::*,
    exciter::{jet, lip, reed, tongue},
    phase::Phase,
    register::Fingering,
    spectrum::{self, Bank, H, Plan, Spectrum},
    tuning::{self, Glide},
};
use std::f32::consts::{PI, TAU};

const TIME_LANES: usize = 16;

// Fuse the harmonic recurrence on targets with single-instruction FMA.
#[inline(always)]
fn multiply_add(a: f32, b: f32, c: f32) -> f32 {
    if cfg!(any(target_arch = "aarch64", target_feature = "fma")) {
        a.mul_add(b, c)
    } else {
        a * b + c
    }
}

fn random(seed: &mut u32) -> f32 {
    *seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
    *seed as i32 as f32 / 2147483648.
}
pub struct Voice {
    pub key: u8,
    pub address: crate::Address,
    pub finger: Fingering,
    pub serial: u64,
    pub release: Option<usize>,
    release_len: usize,
    pub air: f32,
    pub pitch: Glide,
    pub age: usize,
    plan: Plan,
    prior: Plan,
    frozen: Option<Spectrum>,
    blend: usize,
    transition: usize,
    old_valves: [f32; 4],
    old_slide: f32,
    travel_left: usize,
    travel_len: usize,
    target_velocity: f32,
    pub(super) velocity: f32,
    start_velocity: f32,
    start_air: f32,
    target_air: f32,
    seed: u32,
    spread: f32,
    delay: usize,
    phase: Phase,
    phase_step: Phase,
    growl: Option<tongue::Growl>,
    phases: [(f32, f32); H],
    amplitude: Spectrum,
    delta: Spectrum,
    left: usize,
    elapsed: usize,
    count: usize,
    noise: f32,
    noise_delta: f32,
    shape: [f32; 5],
    shaped: [f32; 2],
    breath: Automatic,
    character: Character,
    automatic: bool,
    release_air: f32,
    last: f32,
}
impl Voice {
    pub fn start(
        p: &Controls,
        bank: &Bank,
        key: u8,
        v: u8,
        finger: Fingering,
        serial: u64,
        sr: f32,
    ) -> Self {
        let mut seed = 47;
        let spread = if p[Voices] > 0. { p[Spread] } else { 0. };
        seed += (serial as u32).wrapping_mul(7919).wrapping_rem(65536);
        let detune = spread * random(&mut seed);
        let delay = ((0.5 + 0.5 * random(&mut seed)) * spread * 0.015 * sr) as usize;
        if spread == 0. {
            seed = 47;
        }
        let mut pitch = Glide::default();
        let n = finger.note as f32;
        pitch.start(n, n, 0., sr);
        let plan = spectrum::plan(p, bank, n);
        let character = Character::of(p);
        // The breath has its own seed, also without spread.
        let breath =
            (serial as u32).wrapping_mul(0x2545_f491) ^ u32::from(key).wrapping_mul(0x9e37_79b9);
        Self {
            key,
            address: crate::Address::default(),
            finger,
            serial,
            release: None,
            release_len: 1,
            air: 0.,
            pitch,
            age: 0,
            plan,
            prior: plan,
            frozen: None,
            blend: 0,
            old_valves: [0.; 4],
            old_slide: 0.,
            travel_left: 0,
            travel_len: 1,
            transition: 1,
            target_velocity: v as f32 / 127.,
            velocity: v as f32 / 127.,
            start_velocity: v as f32 / 127.,
            start_air: 0.,
            target_air: 0.,
            spread: detune,
            delay,
            phase: Phase::ZERO,
            phase_step: Phase::ZERO,
            growl: None,
            phases: std::array::from_fn(|_| (PI * random(&mut seed)).sin_cos()),
            seed,
            amplitude: [0.; H],
            delta: [0.; H],
            left: 0,
            elapsed: 0,
            count: 0,
            noise: 0.,
            noise_delta: 0.,
            shape: breath::noise_filter(&character, sr),
            shaped: [0.; 2],
            breath: Automatic::new(breath),
            character,
            automatic: false,
            release_air: 0.,
            last: 0.,
        }
    }
    fn remaining(&self) -> f32 {
        self.travel_left as f32 / self.travel_len as f32
    }
    pub fn valves(&self) -> [f32; 4] {
        std::array::from_fn(|i| {
            let target = f32::from((self.finger.valves >> i) & 1);
            target + (self.old_valves[i] - target) * self.remaining()
        })
    }
    pub fn slide(&self) -> f32 {
        self.finger.slide + (self.old_slide - self.finger.slide) * self.remaining()
    }
    pub fn retune(&mut self, f: Fingering, sr: f32) {
        if self.finger.note != f.note {
            self.rebase();
            self.pitch.start(self.pitch.current, f.note as f32, 30., sr);
        }
        self.move_to(f, (sr * 0.030) as usize);
    }
    fn move_to(&mut self, f: Fingering, samples: usize) {
        // A colour edit may start a spectral morph during an existing movement.
        if self.finger.valves == f.valves && self.finger.slide == f.slide {
            self.finger = f;
            return;
        }
        self.old_valves = self.valves();
        self.old_slide = self.slide();
        self.travel_left = samples;
        self.travel_len = samples.max(1);
        self.finger = f;
    }
    pub fn reshape(&mut self, bank: &Bank, p: &Controls, duration: usize, sr: f32) {
        // A second edit at the same sample replaces only the destination.
        // For an interrupted morph freeze its current spectrum in fixed storage.
        if self.blend == 0 {
            self.prior = self.plan;
            self.frozen = None;
        } else if self.blend < self.transition {
            self.frozen = Some(self.spectrum_at(
                bank,
                self.age as f32 / sr,
                if p[Model] > 0. {
                    ((self.air - 0.18) / 0.76).clamp(0., 1.)
                } else {
                    self.air
                },
                self.blend,
            ));
        }
        self.plan = spectrum::plan(p, bank, self.finger.note as f32);
        self.character = Character::of(p);
        self.shape = breath::noise_filter(&self.character, sr);
        self.transition = duration.max(1);
        self.blend = self.transition;
        self.rebase();
        self.left = 0;
    }
    pub fn slur(&mut self, bank: &Bank, p: &Controls, key: u8, v: u8, f: Fingering, sr: f32) {
        self.rebase();
        let ms = if p[Model] > 0. && p[GlideMode] == 0. {
            if p[Valves] == 2. && (f.slide - self.finger.slide).abs() > 0.05 {
                p[Glide]
            } else if f.valves != self.finger.valves {
                p[ValveTime]
            } else if f.note.abs_diff(self.finger.note) > 5 {
                48.
            } else {
                38.
            }
        } else if p[GlideMode] > 0. {
            p[Glide]
        } else if jet::active(p) && f.register != self.finger.register {
            58.
        } else if f.register != self.finger.register && self.age as f32 > 0.15 * sr {
            40.
        } else {
            16.
        };
        self.pitch.start(self.pitch.current, f.note as f32, ms, sr);
        self.move_to(f, (ms * 0.001 * sr) as usize);
        self.breath.slur(self.age as f32 / sr);
        self.key = key;
        self.target_velocity = v as f32 / 127.;
        if let Some(left) = self.release {
            self.rebase();
            let gain = (left as f32 / self.release_len as f32).powi(2);
            for amp in &mut self.amplitude {
                *amp *= gain;
            }
            self.noise *= gain;
        }
        self.release = None;
        self.reshape(bank, p, (ms * 0.001 * sr) as usize, sr);
    }
    pub fn off(&mut self, p: &Controls, sr: f32, steal: bool) {
        let ms = if steal {
            5.
        } else if p[Model] > 0. {
            lip::release_ms(p)
        } else if (self.age as f32) < sr * 0.3 {
            48.
        } else {
            150.
        };
        let len = (sr * ms * 0.001) as usize;
        if self.release.is_none() {
            self.release = Some(len);
            self.release_len = len;
            self.release_air = self.air;
            self.rebase();
            self.left = 0;
        }
    }
    pub fn done(&self) -> bool {
        self.release == Some(0)
    }
    pub fn last(&self) -> f32 {
        self.last
    }
    fn spectrum_at(&self, bank: &Bank, t: f32, pressure: f32, remaining: usize) -> Spectrum {
        let mut amps = self.plan.get(bank, t, pressure);
        if remaining > 0 {
            let prior = self
                .frozen
                .unwrap_or_else(|| self.prior.get(bank, t, pressure));
            let mix = remaining as f32 / self.transition as f32;
            for (a, b) in amps.iter_mut().zip(prior) {
                *a += mix * (b - *a);
            }
        }
        amps
    }
    pub fn current_pitch(&self) -> f32 {
        let mut pitch = self.pitch;
        pitch.advance(self.elapsed);
        pitch.current
    }
    fn velocity_at(&self, dt: f32) -> f32 {
        if self.target_velocity == self.start_velocity {
            return self.start_velocity;
        }
        self.start_velocity
            + (self.target_velocity - self.start_velocity) * (1. - (-dt / 0.04).exp())
    }
    fn air_at(&self, dt: f32) -> f32 {
        let air = if self.target_air == self.start_air {
            self.start_air
        } else {
            self.start_air + (self.target_air - self.start_air) * (1. - (-dt / 0.003).exp())
        };
        if air < 1e-12 { 0. } else { air }
    }
    fn update(&mut self, bank: &Bank, p: &Controls, input: &Input, sr: f32) {
        // Control clocks belong to each voice, independent of host slicing.
        let step = ((sr / 750.).round() as usize)
            .min(self.release.unwrap_or(usize::MAX))
            .max(1);
        self.left = step;
        self.elapsed = 0;
        let dt = step as f32 / sr;
        let t = (self.age + step) as f32 / sr;
        // Preview the endpoint for synthesis. An event may interrupt this ramp.
        self.start_velocity = self.velocity;
        self.start_air = self.air;
        let velocity = self.velocity_at(dt);
        self.target_air = if let Some(left) = self.release {
            if self.automatic {
                // The automatic breath fades out after the note-off.
                let after = (self.release_len - left + step) as f32 / sr;
                let fade = (1. - after / breath::RELEASE).max(0.);
                self.release_air * fade * fade
            } else {
                self.air
            }
        } else {
            self.automatic = input.automatic(p, self.key);
            let (automatic, character) = (&self.breath, &self.character);
            input.read(p, self.key, || automatic.level(p, character, velocity, t))
        };
        let air = self.air_at(dt);
        let depth = p[Vibrato] * if p[Wheel] > 0. { input.cc[2] } else { 1. };
        let wave = (TAU * p[Rate] * (1. + 0.03 * self.spread) * t + 3. * self.spread).sin()
            * ((t - p[Delay] * 0.001) * 6.).clamp(0., 1.);
        let vibrato = depth * wave;
        let flute = jet::active(p);
        let lip_bias = if p[Model] > 0. {
            p[Tension]
        } else if flute {
            p[JetOffset]
        } else {
            p[WwLip]
        };
        let drift = p[Intonation] * (4. * (12. * t).sin() + 6. * (lip_bias - 0.5));
        let cents = 8. * self.spread
            + drift
            + if p[VibType] == 0. && !flute {
                0.
            } else {
                vibrato
            };
        let mut end = self.pitch;
        end.advance(step);
        let midi = 0.5 * (self.pitch.current + end.current) + p[Bend] * input.bend + cents * 0.01;
        let fundamental = tuning::hz(midi) * p[Tuning] / 440.;
        self.phase.normalize();
        self.phase_step =
            Phase::from_angle(std::f64::consts::TAU * f64::from(fundamental) / f64::from(sr));
        let pressure = (air
            + if p[VibType] == 0. {
                air * vibrato * 0.004
            } else {
                0.
            })
        .clamp(0., 1.);
        let brass = p[Model] > 0.;
        let layer = if brass {
            ((pressure - 0.18) / 0.76).clamp(0., 1.)
        } else {
            pressure
        };
        let mut amps = self.spectrum_at(bank, t, layer, self.blend.saturating_sub(step));
        let cutoff = 10400_f32.min(sr * 0.44);
        let limit = ((cutoff / fundamental) as usize).min(H);
        let edge = if brass {
            lip::edge(p, pressure)
        } else if flute {
            (pressure - 0.5) * 1.5
        } else {
            (pressure - 0.5) * 0.45
        };
        let brightness_vibrato = if p[VibType] == 2. {
            vibrato * 0.004
        } else {
            0.
        };
        let fade_scale = (0.1 * cutoff).recip();
        let mut energy = 0.;
        for (i, a) in amps.iter_mut().enumerate() {
            let freq = (i + 1) as f32 * fundamental;
            let brightness = freq / (freq + 1800.);
            *a *= 1. + brightness_vibrato * brightness;
            *a *= 1. + edge * brightness;
            // The final partial must also fade when it is the only one left.
            energy += *a * *a;
            *a *= ((cutoff - freq) * fade_scale).clamp(0., 1.);
        }
        // Some low notes have nearly all their power in upper partials.
        // Keep a quiet pitch cue below the fade band.
        let floor = if brass { 0.025 } else { 0.006 } * energy.sqrt();
        if fundamental < 0.9 * cutoff && amps[0] < floor {
            energy += floor * floor - amps[0] * amps[0];
            amps[0] = floor;
        }
        let attack_time = if brass {
            t * (1. + p[Tension] * 0.55 + 0.3 * (1. - p[Lips]))
        } else if flute {
            t / (0.65 + 0.7 * p[JetLength])
        } else {
            t
        };
        let envelope = tongue::attack(p, attack_time, velocity) * tongue::flutter(p, t);
        let gain = 0.135 * pressure * envelope * (1. + 0.17 * self.spread);
        let threshold = if brass {
            lip::threshold(p)
        } else if flute {
            jet::threshold(p)
        } else {
            reed::threshold(p)
        };
        let gate = ((pressure - threshold) * 32.).clamp(0., 1.);
        let scale = gain * gate / energy.sqrt().max(1e-6);
        let ramp_scale = (step as f32).recip();
        self.count = limit;
        for (i, amp) in amps.into_iter().enumerate() {
            if self.amplitude[i] != 0. {
                self.count = self.count.max(i + 1);
            }
            self.delta[i] = (amp * scale - self.amplitude[i]) * ramp_scale;
        }
        // The jet's Air control scales the flute's breath noise around its
        // measured level.
        let air_noise = if flute { 2. * p[Air] } else { 1. };
        self.noise_delta = (gain * p[Noise] * air_noise - self.noise) * ramp_scale;
    }

    /// Sum independent time lanes so the compiler can vectorize the harmonic
    /// recurrence. A host split never advances a lane past an incoming event.
    pub fn add(&mut self, bank: &Bank, p: &Controls, input: &Input, sr: f32, mut out: &mut [f32]) {
        let skip = self.delay.min(out.len());
        self.delay -= skip;
        out = &mut out[skip..];
        if skip > 0 && self.release.is_some() {
            self.release = Some(0);
        }
        while !out.is_empty() && !self.done() {
            if self.left == 0 {
                self.update(bank, p, input, sr);
            }
            let n = self.left.min(out.len());
            let (block, tail) = out.split_at_mut(n);
            out = tail;
            for samples in block.chunks_mut(TIME_LANES) {
                self.lanes(samples, p[Growl], sr);
            }
            // Measure from the same origin even across arbitrary host splits.
            let dt = self.elapsed as f32 / sr;
            self.air = self.air_at(dt);
            self.velocity = self.velocity_at(dt);
            self.left -= n;
            self.blend = self.blend.saturating_sub(n);
            self.travel_left = self.travel_left.saturating_sub(n);
            // Keep the original amplitude across arbitrary host slices. Rebase
            // only when a control update or a note event needs a new ramp.
            if self.left == 0 {
                self.rebase();
            }
        }
    }
    fn rebase(&mut self) {
        self.pitch.advance(self.elapsed);
        for i in 0..self.count {
            self.amplitude[i] += self.delta[i] * self.elapsed as f32;
            if self.amplitude[i].abs() < 1e-9 {
                self.amplitude[i] = 0.;
            }
        }
        self.elapsed = 0;
    }
    fn lanes(&mut self, samples: &mut [f32], depth: f32, sr: f32) {
        let mut sn = [0.; TIME_LANES];
        let mut cs = [0.; TIME_LANES];
        let mut throat = [0.; TIME_LANES];
        if depth == 0. {
            self.growl = None;
        } else {
            self.growl
                .get_or_insert_with(|| tongue::Growl::new(self.age, sr));
        }
        for i in 0..samples.len() {
            let (phase, growl) = if let Some(growl) = &mut self.growl {
                let signal = growl.next(depth);
                (self.phase.modulated(0.24 * signal), signal)
            } else {
                (self.phase, 0.)
            };
            sn[i] = phase.sine as f32;
            cs[i] = phase.cosine as f32;
            throat[i] = (1. + growl) as f32;
            self.phase.advance(self.phase_step);
        }
        // For each sample z = cos(phase) + i sin(phase). Evaluate the complex
        // harmonic sum z*(c1 + z*(c2 + …)) from its highest partial down.
        // Each coefficient combines the voice's fixed phase offset with its
        // amplitude ramp. The imaginary component is the output sample.
        let mut real = [0.; TIME_LANES];
        let mut imaginary = [0.; TIME_LANES];
        let elapsed: [f32; TIME_LANES] = std::array::from_fn(|i| (self.elapsed + i) as f32);
        let partials = self.phases[..self.count]
            .iter()
            .zip(&self.amplitude[..self.count])
            .zip(&self.delta[..self.count]);
        for ((&(sine, cosine), &amplitude), &delta) in partials.rev() {
            let start_real = amplitude * cosine;
            let start_imaginary = amplitude * sine;
            let step_real = delta * cosine;
            let step_imaginary = delta * sine;
            for i in 0..TIME_LANES {
                let ramp_real = multiply_add(step_real, elapsed[i], start_real);
                let ramp_imaginary = multiply_add(step_imaginary, elapsed[i], start_imaginary);
                (real[i], imaginary[i]) = (
                    multiply_add(
                        -imaginary[i],
                        sn[i],
                        multiply_add(real[i], cs[i], ramp_real),
                    ),
                    multiply_add(
                        real[i],
                        sn[i],
                        multiply_add(imaginary[i], cs[i], ramp_imaginary),
                    ),
                );
            }
        }
        let release_scale = (self.release_len as f32).recip();
        let [b0, b1, b2, a1, a2] = self.shape;
        for (i, sample) in samples.iter_mut().enumerate() {
            // Transposed direct form II shapes white noise to the measured
            // breath spectrum.
            let white = random(&mut self.seed);
            let noise = b0 * white + self.shaped[0];
            self.shaped = [
                b1 * white - a1 * noise + self.shaped[1],
                b2 * white - a2 * noise,
            ];
            let partials = multiply_add(real[i], sn[i], imaginary[i] * cs[i]);
            let mut y = partials * throat[i] + noise * self.noise;
            self.noise += self.noise_delta;
            if let Some(left) = &mut self.release {
                y *= (*left as f32 * release_scale).powi(2);
                *left -= 1;
            }
            self.last = y;
            *sample += y;
        }
        self.age += samples.len();
        self.elapsed += samples.len();
    }
}
