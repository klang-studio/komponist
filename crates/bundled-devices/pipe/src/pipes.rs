//! Pipe organ registration, voice pool, and wind-driven acoustic stage.

mod flue;
mod reed;
mod stops;
#[cfg(test)]
mod tests;
mod waveguide;
mod wind;

use komponist_device_core::dsp::{OnePole, pole};

use crate::{
    dsp::{Delay, db_gain, smoothing},
    keys::Key,
    temperament::Tuning,
};

use flue::{Flue, LANES, OpenLane};
use reed::Reed;
use stops::{Family, MANUAL_COUNT, STOP_COUNT, STOPS};
use waveguide::Line;
use wind::{CONTROL_FRAMES, Wind, WindSettings};

const POLYPHONY: usize = 256;
const METER_DECAY: f32 = 0.999;

#[derive(Clone, Copy, Default)]
pub(crate) enum Distance {
    #[default]
    Case,
    Choir,
    Nave,
}

#[derive(Clone, Copy)]
pub(crate) struct Settings {
    pub(crate) stops: [bool; STOP_COUNT],
    pub(crate) scale: f32,
    pub(crate) chiff: f32,
    pub(crate) noise: f32,
    pub(crate) wind_pressure: f32,
    pub(crate) wind_stability: f32,
    pub(crate) tremulant_depth: f32,
    pub(crate) tremulant_rate: f32,
    pub(crate) swell: bool,
    pub(crate) distance: Distance,
    pub(crate) touch: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            stops: [false; STOP_COUNT],
            scale: 0.5,
            chiff: 0.5,
            noise: 0.5,
            wind_pressure: 1.0,
            wind_stability: 0.8,
            tremulant_depth: 0.0,
            tremulant_rate: 5.5,
            swell: false,
            distance: Distance::Case,
            touch: 0.0,
        }
    }
}

#[derive(Clone, Copy, Default)]
struct Pressure {
    wind: f32,
    sqrt: f32,
    inverse: f32,
}

#[derive(Clone, Copy)]
struct Request {
    key: Key,
    stop: usize,
    family: Family,
    frequency: f32,
    touch: f32,
    seed: u32,
    mix: [f32; 2],
    air: f32,
    length_class: usize,
}

#[derive(Clone, Copy)]
struct Held {
    key: Key,
    velocity: f32,
    fundamental: f32,
}

enum Source {
    Flue(Flue),
    Reed(Reed),
}

struct Voice {
    request: Request,
    source: Source,
    open: bool,
    quiet: u8,
    meter: f32,
}

impl Voice {
    fn flow(&self) -> f32 {
        match &self.source {
            Source::Flue(pipe) => pipe.flow(),
            Source::Reed(pipe) => pipe.flow(),
        }
    }

    fn audible_peak(&self) -> f32 {
        let [left, right] = self.request.mix;
        self.meter * left.max(right)
    }

    fn finished(&mut self, sample: f32) -> bool {
        if self.open {
            return false;
        }
        let valve_closed = match &self.source {
            Source::Flue(pipe) => pipe.closing(),
            Source::Reed(pipe) => pipe.flow() < 1e-4,
        };
        if valve_closed && sample.abs() < 1e-6 {
            self.quiet += 1;
            return self.quiet == 128;
        }
        self.quiet = 0;
        false
    }
}

struct Slot {
    /// Larger values serve longer pedal pipes. Smaller pipes can use any
    /// compatible slot, preferring shorter storage.
    length_class: usize,
    lines: [Line; 3],
    voice: Option<Voice>,
    pending: Option<Request>,
    fade: u32,
}

impl Slot {
    fn new(index: usize, rate: f32) -> Self {
        // For each extra low pedal octave reserve enough storage for every
        // key on its three stops. Above the bottom three octaves the
        // shorter buffers also cover the entire manual.
        let lower = index / (12 * (STOP_COUNT - MANUAL_COUNT));
        let class = 3 - lower.min(3);
        let longest_period = rate / [28.0, 14.0, 7.0, 3.5][class];
        Self {
            length_class: class,
            lines: [
                Line::new(longest_period * 1.25),
                Line::new(longest_period * 3.5),
                // Chimney occurs only on the manual's 4′ stop.
                Line::new(rate / 100.0 * 0.22),
            ],
            voice: None,
            pending: None,
            fade: 0,
        }
    }

    fn start(&mut self, request: Request, rate: f32) {
        let source = match request.family {
            Family::Flue(spec) => Source::Flue(Flue::new(
                request.frequency,
                rate,
                spec,
                request.touch,
                request.seed,
                &mut self.lines,
            )),
            Family::Reed(spec) => Source::Reed(Reed::new(
                request.frequency,
                rate,
                spec,
                request.seed,
                &mut self.lines[0],
            )),
        };
        self.pending = None;
        self.fade = 0;
        self.voice = Some(Voice {
            request,
            source,
            open: true,
            quiet: 0,
            meter: 0.0,
        });
    }

    /// Work a control-rate window per voice, keeping its filters and waveguide
    /// working set hot instead of visiting the whole pool once per sample.
    fn render(
        &mut self,
        pressure: &[Pressure],
        output: &mut [[f32; 2]],
        rate: f32,
        fade_length: u32,
        fade_scale: f32,
    ) {
        let mut start = 0;
        while start < pressure.len() {
            let Some(voice) = &mut self.voice else { return };
            let remaining = pressure.len() - start;
            // The pallet follows the key/stop unless a steal is actually
            // fading it out. A canceled steal reverses its gain from here.
            let recover = self.pending.is_none() && voice.open;
            if recover && self.fade == fade_length {
                self.fade = 0;
            }
            let fading = self.fade != 0;
            let size = if !fading {
                remaining
            } else if recover {
                remaining.min((fade_length - self.fade) as usize)
            } else {
                remaining.min(self.fade as usize)
            };
            let open = voice.open && (!fading || recover);
            let end = start + size;
            let wind = &pressure[start..end];
            let mut mono = [0.0; CONTROL_FRAMES];
            let mono = &mut mono[..size];
            match &mut voice.source {
                Source::Flue(pipe) => {
                    for (sample, wind) in mono.iter_mut().zip(wind) {
                        *sample = pipe.tick(open, wind.sqrt, wind.inverse, &mut self.lines);
                    }
                }
                Source::Reed(pipe) => {
                    for (sample, wind) in mono.iter_mut().zip(wind) {
                        *sample = pipe.tick(open, wind.wind, &mut self.lines[0]);
                    }
                }
            }

            let [left, right] = voice.request.mix;
            let mix_peak = left.max(right);
            let mut meter = voice.meter;
            let mut finished = false;
            for (output, &sample) in output[start..end].iter_mut().zip(mono.iter()) {
                let sample = if fading {
                    let scaled = sample * self.fade as f32 * fade_scale;
                    if recover {
                        self.fade += 1;
                    } else {
                        self.fade -= 1;
                    }
                    scaled
                } else {
                    if !finished {
                        finished = voice.finished(sample * mix_peak);
                    }
                    sample
                };
                meter = sample.abs().max(meter * METER_DECAY);
                output[0] += sample * left;
                output[1] += sample * right;
            }
            voice.meter = meter;
            if recover && self.fade == fade_length {
                self.fade = 0;
            }
            if finished || (fading && !recover && self.fade == 0) {
                if let Some(next) = self.pending {
                    self.start(next, rate);
                } else {
                    self.voice = None;
                }
            }
            start = end;
        }
    }

    fn release(&mut self, matches: impl Fn(Request) -> bool) {
        if let Some(voice) = &mut self.voice
            && matches(voice.request)
        {
            voice.open = false;
        }
        if self.pending.is_some_and(matches) {
            self.pending = None;
        }
    }
}

struct AcousticOutput {
    rate: f32,
    reflections: [Delay; 2],
    taps: [[f32; 2]; 3],
    distance: [f32; 3],
    air: [OnePole; 2],
    shutters: [OnePole; 2],
    shutter_pole: f32,
    air_pole: f32,
    shutter_gain: f32,
    dry_mix: f32,
    smooth: f32,
}

impl AcousticOutput {
    fn new(rate: f32) -> Self {
        Self {
            rate,
            reflections: std::array::from_fn(|_| Delay::new(rate * 0.032)),
            taps: [[0.003, 0.004], [0.009, 0.012], [0.020, 0.027]]
                .map(|pair| pair.map(|seconds| seconds * rate)),
            distance: [1.0, 0.0, 0.0],
            air: [OnePole::default(); 2],
            shutters: [OnePole::default(); 2],
            shutter_pole: pole(18_000.0, rate),
            air_pole: pole(3300.0, rate),
            shutter_gain: 1.0,
            dry_mix: 1.0,
            smooth: smoothing(0.010, rate),
        }
    }

    fn reset(&mut self) {
        self.reflections.iter_mut().for_each(Delay::reset);
        self.air
            .iter_mut()
            .chain(&mut self.shutters)
            .for_each(OnePole::reset);
    }

    fn set_shutters(&mut self, expression: f32) {
        self.shutter_pole = pole(900.0 * 20.0_f32.powf(expression), self.rate);
        self.shutter_gain = db_gain(-14.0 * (1.0 - expression));
    }

    fn tick(&mut self, input: [f32; 2], settings: Settings) -> [f32; 2] {
        let choice = settings.distance as usize;
        self.dry_mix += self.smooth * (f32::from(!settings.swell) - self.dry_mix);
        for (index, current) in self.distance.iter_mut().enumerate() {
            *current += self.smooth * (f32::from(index == choice) - *current);
        }
        // Direct sound, a near reflection and its opposite-side return.
        // No feedback: this is distance, not a room reverb.
        let reflect = [0.06, 0.13, 0.22];
        let damping = self.distance[0] * 0.02 + self.distance[1] * 0.11 + self.distance[2] * 0.25;
        let mut dry = [0.0; 2];
        for channel in 0..2 {
            let shaded =
                self.shutters[channel].lp(input[channel], self.shutter_pole) * self.shutter_gain;
            dry[channel] = shaded + self.dry_mix * (input[channel] - shaded);
            self.reflections[channel].push(dry[channel]);
        }
        std::array::from_fn(|channel| {
            let mut wet = 0.0;
            for (p, amount) in reflect.into_iter().enumerate() {
                let weight = self.distance[p];
                if weight > 0.001 {
                    wet += weight
                        * amount
                        * (self.reflections[channel].read(self.taps[p][0])
                            + 0.55 * self.reflections[1 - channel].read(self.taps[p][1]));
                }
            }
            0.5 * (dry[channel] + wet - damping * self.air[channel].hp(dry[channel], self.air_pole))
        })
    }
}

pub(crate) struct Organ {
    rate: f32,
    settings: Settings,
    held: [Option<Held>; 128],
    slots: Box<[Slot]>,
    active: Vec<usize>,
    seed: u32,
    wind: Wind,
    wind_frame: usize,
    output: AcousticOutput,
    fade_length: u32,
    fade_scale: f32,
}

impl Organ {
    pub(crate) fn wind_motion(&self) -> [f32; 2] {
        self.wind.motion()
    }

    pub(crate) fn new(rate: f32) -> Self {
        let settings = Settings::default();
        let fade_length = (rate * 0.005).round() as u32;
        Self {
            rate,
            settings,
            held: [None; 128],
            slots: (0..POLYPHONY).map(|i| Slot::new(i, rate)).collect(),
            active: Vec::with_capacity(POLYPHONY),
            seed: 1,
            wind: Wind::new(rate, settings.wind_pressure),
            wind_frame: 0,
            output: AcousticOutput::new(rate),
            fade_length,
            fade_scale: 1.0 / fade_length as f32,
        }
    }

    pub(crate) fn prepare(&mut self, rate: f32) {
        if rate == self.rate {
            // Reuse the preallocated voice lines on reactivation at the
            // same rate, with the state of a fresh organ.
            self.settings = Settings::default();
            self.seed = 1;
            self.output.distance = [1.0, 0.0, 0.0];
            self.output.shutter_gain = 1.0;
            self.output.dry_mix = 1.0;
            self.reset();
        } else {
            // Activation runs outside realtime. Drop the old capacity before
            // allocating the rate-dependent waveguides.
            drop(std::mem::take(&mut self.slots));
            *self = Self::new(rate);
        }
    }

    pub(crate) fn reset(&mut self) {
        self.held.fill(None);
        self.clear_voices();
        self.wind = Wind::new(self.rate, self.settings.wind_pressure);
        self.wind_frame = 0;
        self.output.reset();
    }

    fn clear_voices(&mut self) {
        for index in self.active.drain(..) {
            let slot = &mut self.slots[index];
            slot.voice = None;
            slot.pending = None;
            slot.fade = 0;
        }
    }

    pub(crate) fn retune_reference(&mut self, ratio: f32, settings: Settings) {
        self.clear_voices();
        self.settings = settings;
        for held in self.held.iter_mut().flatten() {
            held.fundamental *= ratio;
        }
        for held in self.held.into_iter().flatten() {
            self.start_held(held);
        }
    }

    pub(crate) fn configure(&mut self, settings: Settings) {
        let before = self.settings.stops;
        self.settings = settings;
        // Make every retiring voice available for reuse before starting the
        // new stops, so a full pool can keep its unchanged voices sounding.
        for (stop, was_on) in before.into_iter().enumerate() {
            if was_on && !settings.stops[stop] {
                for &index in &self.active {
                    self.slots[index].release(|request| request.stop == stop);
                }
            }
        }
        for (stop, was_on) in before.into_iter().enumerate() {
            if !was_on && settings.stops[stop] {
                for held in self.held.into_iter().flatten() {
                    self.start_stop(held, stop);
                }
            }
        }
    }

    fn held_index(key: Key) -> usize {
        match key {
            Key::Manual(note) => usize::from(note),
            Key::Lower(note) => usize::from(note) + 12,
        }
    }

    pub(crate) fn gate(&mut self, key: Key, velocity: Option<f32>, tuning: &Tuning) {
        let index = Self::held_index(key);
        if let Some(before) = self.held[index].take() {
            for &slot in &self.active {
                self.slots[slot].release(|request| request.key == before.key);
            }
        }
        if let Some(velocity) = velocity {
            let (Key::Manual(note) | Key::Lower(note)) = key;
            // Stops enabled while this key is down share its latched
            // temperament. A reference A change scales all latched pitches.
            let held = Held {
                key,
                velocity,
                fundamental: tuning.frequency(note),
            };
            self.held[index] = Some(held);
            self.start_held(held);
        }
    }

    fn start_held(&mut self, held: Held) {
        for (stop, on) in self.settings.stops.into_iter().enumerate() {
            if on {
                self.start_stop(held, stop);
            }
        }
    }

    fn start_stop(&mut self, held: Held, stop: usize) {
        let Held {
            key,
            velocity,
            fundamental,
        } = held;
        let (note, pedal) = match key {
            Key::Manual(note) => (note, false),
            Key::Lower(note) => (note, true),
        };
        if pedal != (stop >= MANUAL_COUNT) {
            return;
        }
        let definition = &STOPS[stop];
        let slot_class = if pedal {
            3 - usize::from(note / 12).min(3)
        } else {
            0
        };
        let level = definition.level * (fundamental / 261.626).powf(0.08);
        let side = if note.is_multiple_of(2) { -1.0 } else { 1.0 };
        let touch = 0.5 + (velocity - 0.5) * self.settings.touch;
        let family = match definition.family {
            Family::Flue(mut flue) => {
                flue.scale = (flue.scale + (self.settings.scale - 0.5) * 0.7).clamp(0.0, 1.0);
                flue.chiff *= 2.0 * self.settings.chiff;
                flue.noise *= 2.0 * self.settings.noise;
                Family::Flue(flue)
            }
            reed => reed,
        };
        let ranks = definition.ranks();
        let waveguide_limit = self.rate / 6.0;
        for rank in 0..ranks {
            let ratio = definition.ratio(rank, note);
            let mut frequency = fundamental * ratio * (definition.tuning_cents / 1200.0).exp2();
            if ranks > 1 {
                // Preserve the mixture's extra high-rank fallback after the
                // physical rank breaks specified in the stop table.
                let ceiling = 7000.0_f32.min(waveguide_limit);
                while frequency > ceiling {
                    frequency *= 0.5;
                }
            } else if frequency > waveguide_limit {
                // A fixed footage has one pitch. Omit pipes above the model's
                // six-samples-per-period limit to keep its scale intact.
                continue;
            }
            self.seed = self.seed.wrapping_add(7919);
            let pan = 0.5 + 0.25 * side * (0.6 + 0.1 * rank as f32);
            self.start(Request {
                key,
                stop,
                family,
                frequency,
                touch,
                seed: self.seed,
                mix: [level * (1.0 - pan).sqrt(), level * pan.sqrt()],
                air: definition.air * (0.6 + 0.4 * (261.626 / frequency).sqrt().min(3.0)),
                length_class: slot_class,
            });
        }
    }

    fn start(&mut self, request: Request) {
        if let Some((index, slot)) = self
            .slots
            .iter_mut()
            .enumerate()
            .rev()
            .find(|(_, slot)| slot.voice.is_none() && slot.length_class >= request.length_class)
        {
            slot.start(request, self.rate);
            self.active.push(index);
            return;
        }
        let candidate = self
            .active
            .iter()
            .copied()
            .filter(|&index| self.slots[index].length_class >= request.length_class)
            .min_by(|&a, &b| {
                let a = &self.slots[a];
                let b = &self.slots[b];
                let va = a.voice.as_ref().unwrap();
                let vb = b.voice.as_ref().unwrap();
                a.pending
                    .is_some()
                    .cmp(&b.pending.is_some())
                    .then(va.open.cmp(&vb.open))
                    .then_with(|| va.audible_peak().total_cmp(&vb.audible_peak()))
                    .then_with(|| va.request.seed.cmp(&vb.request.seed))
            });
        if let Some(index) = candidate {
            let slot = &mut self.slots[index];
            slot.pending = Some(request);
            if slot.fade == 0 {
                slot.fade = self.fade_length;
            }
        }
    }

    pub(crate) fn render(&mut self, expressions: &[f32], stereo: &mut [[f32; 2]]) {
        let mut start = 0;
        while start < expressions.len() {
            if self.wind_frame == 0 {
                let load = self
                    .active
                    .iter()
                    .filter_map(|&index| self.slots[index].voice.as_ref())
                    .map(|voice| voice.flow() * voice.request.air)
                    .sum();
                let expression = expressions[start];
                let expression_wind = if self.settings.swell {
                    1.0
                } else {
                    0.92 + 0.08 * expression
                };
                self.wind.advance(
                    load,
                    WindSettings {
                        pressure: self.settings.wind_pressure * expression_wind,
                        stability: self.settings.wind_stability,
                        tremulant_depth: self.settings.tremulant_depth,
                        tremulant_rate: self.settings.tremulant_rate,
                    },
                );
                self.output.set_shutters(expression);
            }

            let size = (CONTROL_FRAMES - self.wind_frame).min(expressions.len() - start);
            let end = start + size;
            let output = &mut stereo[start..end];
            output.fill([0.0; 2]);
            let mut pressure = [Pressure::default(); CONTROL_FRAMES];
            for (frame, pressure) in pressure[..size].iter_mut().enumerate() {
                let wind = self.wind.at(self.wind_frame + frame);
                let sqrt = wind.sqrt();
                *pressure = Pressure {
                    wind,
                    sqrt,
                    inverse: sqrt.max(0.3).recip(),
                };
            }
            let mut cursor = 0;
            let mut group = [0; LANES];
            let mut group_len = 0;
            while cursor < self.active.len() {
                let index = self.active[cursor];
                let slot = &mut self.slots[index];
                let open_flue = size >= LANES
                    && slot.fade == 0
                    && slot.voice.as_ref().is_some_and(|voice| {
                        voice.open
                            && matches!(&voice.source, Source::Flue(pipe) if pipe.no_chimney())
                    });
                if open_flue {
                    group[group_len] = index;
                    group_len += 1;
                    cursor += 1;
                    if group_len == LANES {
                        let slots = self
                            .slots
                            .get_disjoint_mut(group)
                            .expect("active slots are unique");
                        let lanes = slots.map(|slot| {
                            let voice = slot.voice.as_mut().expect("grouped pipe is active");
                            let Source::Flue(pipe) = &mut voice.source else {
                                unreachable!()
                            };
                            OpenLane {
                                pipe,
                                lines: &mut slot.lines,
                                meter: &mut voice.meter,
                                mix: voice.request.mix,
                            }
                        });
                        flue::render_open(lanes, &pressure[..size], output);
                        group_len = 0;
                    }
                    continue;
                }
                slot.render(
                    &pressure[..size],
                    output,
                    self.rate,
                    self.fade_length,
                    self.fade_scale,
                );
                if slot.voice.is_some() {
                    cursor += 1;
                } else {
                    self.active.swap_remove(cursor);
                }
            }
            for &index in &group[..group_len] {
                self.slots[index].render(
                    &pressure[..size],
                    output,
                    self.rate,
                    self.fade_length,
                    self.fade_scale,
                );
            }

            for frame in output {
                *frame = self.output.tick(*frame, self.settings);
            }
            self.wind_frame = (self.wind_frame + size) % CONTROL_FRAMES;
            start = end;
        }
    }

    #[cfg(test)]
    fn tick(&mut self, expression: f32) -> [f32; 2] {
        let mut output = [[0.0; 2]];
        self.render(&[expression], &mut output);
        output[0]
    }
}
