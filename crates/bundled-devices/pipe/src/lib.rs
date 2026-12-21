//! Pipe models organs and free reeds with shared keyboard routing.
#![forbid(unsafe_code)]

use komponist_device_core::dsp::instrument_output;
use std::sync::Arc;

use komponist_device_core::{Dsp, INITIAL_RATE};
use komponist_processor::SampleTap;

pub mod activity;
mod device;
mod dsp;
mod keys;
mod pipes;
mod reeds;
mod rotor;
mod temperament;
#[cfg(test)]
mod tests;
mod tonewheel;
mod transistor;

pub use device::{
    NAME, SPEC, accordion_register_params, accordion_wind_params, intonation_params,
    pipe_register_params, register_params, rotor_params, wind_params,
};

use device::Wire;
use dsp::{Amp, db_gain, smoothing};
use keys::Key;
use reeds::{Accordion, BassRegister, Build, Register, Settings as ReedSettings};
use rotor::{Rotor, RotorSettings, Speed};
use temperament::{Temperament as AcousticTemperament, Tuning as AcousticTuning};
use tonewheel::{ToneSettings, Tonewheel};
use transistor::{Transistor, TransistorSettings};

/// Internal model slots follow the Pipe concept. The CLAP adapter keeps
/// the shipped electric choice indices first and appends the acoustic models.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
#[repr(u8)]
enum Model {
    Pipes = 0,
    Accordion = 1,
    #[default]
    Tonewheel = 2,
    Transistor = 3,
}

struct Patch {
    model: Model,
    volume: f32,
    expression: f32,
    a4: f32,
    temperament: AcousticTemperament,
    temperament_key: u8,
    pipes: pipes::Settings,
    reeds: ReedSettings,
    split: Option<u8>,
    tonewheel: ToneSettings,
    transistor: TransistorSettings,
    drive: f32,
    rotor: RotorSettings,
    bypass: bool,
}

impl Default for Patch {
    fn default() -> Self {
        let mut patch = Self {
            model: Model::default(),
            volume: 0.0,
            expression: 0.0,
            a4: 440.0,
            temperament: AcousticTemperament::Equal,
            temperament_key: 0,
            pipes: pipes::Settings::default(),
            reeds: ReedSettings::default(),
            split: None,
            tonewheel: ToneSettings::default(),
            transistor: TransistorSettings::default(),
            drive: 0.0,
            rotor: RotorSettings {
                speed: Speed::Slow,
                ramp_scale: 1.0,
                balance: 0.5,
                mics: 0.5,
            },
            bypass: false,
        };
        for (index, param) in SPEC.params().iter().enumerate() {
            if let Some(wire) = device::wire(index) {
                patch.set(wire, param.default);
            }
        }
        patch
    }
}

impl Patch {
    fn set(&mut self, wire: Wire, value: f64) {
        use Wire::*;
        let f = value as f32;
        let on = value >= 0.5;
        match wire {
            Model => {
                self.model = match value as u8 {
                    1 => crate::Model::Transistor,
                    2 => crate::Model::Pipes,
                    device::ACCORDION_MODEL_INDEX => crate::Model::Accordion,
                    _ => crate::Model::Tonewheel,
                }
            }
            Volume => self.volume = db_gain(f),
            Expression => self.expression = f,
            Tuning => self.a4 = f,
            Split => self.split = on.then_some(value as u8 + 35),
            Touch => {
                self.tonewheel.touch = f;
                self.pipes.touch = f;
            }
            StopPrincipal | StopOctave | StopFifteenth | StopMixture | StopStopped
            | StopChimney | StopNazard | StopTierce | StopGamba | StopTrumpet | StopCromorne
            | StopSubbass | StopOctaveBass | StopTrombone => {
                self.pipes.stops[wire as usize - StopPrincipal as usize] = on;
            }
            PipeScale => self.pipes.scale = f,
            PipeChiff => self.pipes.chiff = f,
            PipeNoise => self.pipes.noise = f,
            WindPressure => self.pipes.wind_pressure = f,
            WindStability => self.pipes.wind_stability = f,
            TremulantDepth => self.pipes.tremulant_depth = f,
            TremulantRate => self.pipes.tremulant_rate = f,
            Swell => self.pipes.swell = on,
            Temperament => {
                self.temperament = match value as u8 {
                    1 => AcousticTemperament::WerckmeisterIII,
                    2 => AcousticTemperament::Meantone,
                    3 => AcousticTemperament::KirnbergerIII,
                    4 => AcousticTemperament::Vallotti,
                    _ => AcousticTemperament::Equal,
                };
            }
            TemperamentKey => self.temperament_key = value as u8,
            Distance => {
                self.pipes.distance = match value as u8 {
                    1 => pipes::Distance::Choir,
                    2 => pipes::Distance::Nave,
                    _ => pipes::Distance::Case,
                };
            }
            AccRegister => self.reeds.register = Register::ALL[value as usize],
            AccBassRegister => self.reeds.bass_register = BassRegister::ALL[value as usize],
            AccBassLevel => self.reeds.bass_level = f,
            AccMusette => self.reeds.musette = f,
            AccCassotto => self.reeds.cassotto = f,
            AccResponse => self.reeds.response = f,
            AccKeyNoise => self.reeds.key_noise = f,
            AccAir => self.reeds.air = f,
            AccBreathing => self.reeds.breathing = f,
            AccReversal => self.reeds.reversal = on,
            AccBuild => {
                self.reeds.build = if on {
                    Build::Harmonium
                } else {
                    Build::Accordion
                }
            }
            Drawbar16 | Drawbar513 | Drawbar8 | Drawbar4 | Drawbar223 | Drawbar2 | Drawbar135
            | Drawbar113 | Drawbar1 => {
                self.tonewheel.drawbars[wire as usize - Drawbar16 as usize] = value as u8;
            }
            Pedal16 | Pedal8 => {
                self.tonewheel.pedals[wire as usize - Pedal16 as usize] = value as u8;
            }
            Percussion => self.tonewheel.percussion = on,
            Harmonic => self.tonewheel.third = on,
            PercSoft => self.tonewheel.soft = on,
            PercFast => self.tonewheel.fast = on,
            Scanner => self.tonewheel.scanner = value as u8,
            Click => self.tonewheel.click = f,
            Leakage => self.tonewheel.leakage = f,
            Tab16 | Tab8 | Tab4 | Tab2 => {
                self.transistor.tabs[wire as usize - Tab16 as usize] = on;
            }
            Reed => self.transistor.reed = on,
            Brightness => self.transistor.brightness = f,
            Vibrato => self.transistor.vibrato = f,
            VibratoRate => self.transistor.rate = f,
            Bass16 | Bass8 => {
                self.transistor.bass[wire as usize - Bass16 as usize] = on;
            }
            BassLevel => self.transistor.bass_level = f,
            Drive => self.drive = f,
            RotorSpeed => {
                self.rotor.speed = match value as u8 {
                    0 => Speed::Stop,
                    1 => Speed::Slow,
                    _ => Speed::Fast,
                }
            }
            Acceleration => self.rotor.ramp_scale = 2.0_f32.powf(1.0 - 2.0 * f),
            Balance => self.rotor.balance = f,
            Mics => self.rotor.mics = f,
            Bypass => self.bypass = on,
        }
    }
}

pub fn dsp() -> Box<dyn Dsp> {
    Box::new(Pipe::new())
}

/// Mix outgoing PCM history backwards from the last rendered frame. The old
/// model stops computing at the switch and the outgoing waveform stays continuous
/// even if another switch interrupts the fade.
struct ModelFade {
    history: Vec<[f32; 2]>,
    write: usize,
    read: usize,
    length: usize,
    remaining: usize,
}

impl ModelFade {
    fn new(rate: f32) -> Self {
        let length = (rate * 0.020) as usize;
        // The backward reader and forward writer must remain disjoint for the
        // entire fade, including when both pointers cross the ring boundary.
        Self {
            history: vec![[0.0; 2]; (2 * length + 1).next_power_of_two()],
            write: 0,
            read: 0,
            length,
            remaining: 0,
        }
    }

    fn start(&mut self) {
        self.read = self.write.wrapping_sub(1) & (self.history.len() - 1);
        self.remaining = self.length;
    }

    fn clear(&mut self) {
        self.history.fill([0.0; 2]);
        self.write = 0;
        self.remaining = 0;
    }

    fn mix(&mut self, mut incoming: [f32; 2]) -> [f32; 2] {
        let mask = self.history.len() - 1;
        if self.remaining > 0 {
            let t = self.remaining as f32 / self.length as f32;
            let old = t * t * (3.0 - 2.0 * t);
            for (value, outgoing) in incoming.iter_mut().zip(self.history[self.read]) {
                *value = (1.0 - old) * *value + old * outgoing;
            }
            self.read = self.read.wrapping_sub(1) & mask;
            self.remaining -= 1;
        }
        self.history[self.write] = incoming;
        self.write = (self.write + 1) & mask;
        incoming
    }
}

struct Pipe {
    patch: Patch,
    tap: Arc<SampleTap>,
    pipes: pipes::Organ,
    accordion: Accordion,
    acoustic_tuning: AcousticTuning,
    active_tuning: (f32, AcousticTemperament, u8),
    tonewheel: Tonewheel,
    transistor: Transistor,
    amp: Amp,
    rotor: Rotor,
    held: [Option<f32>; 128],
    model: Model,
    split: Option<u8>,
    dirty: bool,
    expression_cc: f32,
    rotor_cc: Option<Speed>,
    fade: ModelFade,
    slew: f32,
    level: f32,
    expression: f32,
    drive: f32,
    wet: f32,
}

impl Pipe {
    fn new() -> Self {
        let patch = Patch::default();
        let mut organ = Self {
            tap: Arc::new(SampleTap::new(32)),
            pipes: pipes::Organ::new(INITIAL_RATE),
            accordion: Accordion::new(INITIAL_RATE),
            acoustic_tuning: AcousticTuning::new(
                patch.a4,
                patch.temperament,
                patch.temperament_key,
            ),
            active_tuning: (patch.a4, patch.temperament, patch.temperament_key),
            tonewheel: Tonewheel::new(INITIAL_RATE),
            transistor: Transistor::new(INITIAL_RATE),
            amp: Amp::new(INITIAL_RATE),
            rotor: Rotor::new(INITIAL_RATE, patch.rotor),
            held: [None; 128],
            model: patch.model,
            split: patch.split,
            dirty: true,
            expression_cc: 1.0,
            rotor_cc: None,
            fade: ModelFade::new(INITIAL_RATE),
            slew: smoothing(0.005, INITIAL_RATE),
            level: patch.volume,
            expression: patch.expression,
            drive: patch.drive,
            wet: if patch.bypass { 0.0 } else { 1.0 },
            patch,
        };
        organ.apply();
        organ
    }

    fn gate(&mut self, key: Option<Key>, velocity: Option<f32>) {
        let Some(key) = key else { return };
        match (self.model, velocity) {
            (Model::Pipes, _) => self.pipes.gate(key, velocity, &self.acoustic_tuning),
            (Model::Accordion, _) => {
                self.accordion
                    .gate(key, velocity.is_some(), &self.acoustic_tuning)
            }
            (Model::Tonewheel, Some(v)) => self.tonewheel.note_on(key, v),
            (Model::Tonewheel, None) => self.tonewheel.note_off(key),
            (Model::Transistor, _) => self.transistor.gate(key, velocity.is_some()),
        }
    }

    fn process_pipes(&mut self, left: &mut [f32], right: &mut [f32], expression: f32) {
        const FRAMES: usize = 16;
        for (left, right) in left.chunks_mut(FRAMES).zip(right.chunks_mut(FRAMES)) {
            let size = left.len().min(right.len());
            let mut control = [0.0; FRAMES];
            for parameter in &mut control[..size] {
                self.expression += self.slew * (expression - self.expression);
                *parameter = self.expression;
            }
            let mut output = [[0.0; 2]; FRAMES];
            self.pipes.render(&control[..size], &mut output[..size]);
            for ((l, r), frame) in left.iter_mut().zip(right).zip(output) {
                self.level += self.slew * (self.patch.volume - self.level);
                [*l, *r] = self
                    .fade
                    .mix(frame.map(|sample| instrument_output(sample * self.level, 3.0)));
            }
        }
    }

    fn rotor_settings(&self) -> RotorSettings {
        RotorSettings {
            speed: self.rotor_cc.unwrap_or(self.patch.rotor.speed),
            ..self.patch.rotor
        }
    }

    fn apply(&mut self) {
        if !self.dirty {
            return;
        }
        self.dirty = false;
        let build_changed = self.accordion.build() != self.patch.reeds.build;
        let previous_reference = self.active_tuning.0;
        if matches!(self.patch.model, Model::Pipes | Model::Accordion) {
            let tuning = (
                self.patch.a4,
                self.patch.temperament,
                self.patch.temperament_key,
            );
            if tuning != self.active_tuning {
                self.acoustic_tuning = AcousticTuning::new(tuning.0, tuning.1, tuning.2);
                self.active_tuning = tuning;
            }
        }
        match self.patch.model {
            Model::Pipes if self.model == Model::Pipes && previous_reference != self.patch.a4 => {
                self.fade.start();
                self.pipes
                    .retune_reference(self.patch.a4 / previous_reference, self.patch.pipes);
            }
            Model::Pipes => self.pipes.configure(self.patch.pipes),
            Model::Accordion => self.accordion.configure(self.patch.reeds),
            Model::Tonewheel => self
                .tonewheel
                .configure(self.patch.tonewheel, self.patch.a4),
            Model::Transistor => self
                .transistor
                .configure(self.patch.transistor, self.patch.a4),
        }
        self.rotor.set(self.rotor_settings());
        if self.model != self.patch.model || (self.model == Model::Accordion && build_changed) {
            self.fade.start();
            self.model = self.patch.model;
            self.split = self.patch.split;
            self.pipes.reset();
            self.accordion.reset();
            self.tonewheel.reset();
            self.transistor.reset();
            self.amp.reset();
            self.rotor.reset();
            for (note, velocity) in self.held.into_iter().enumerate() {
                if velocity.is_some() {
                    self.gate(keys::map(note as u8, self.split), velocity);
                }
            }
        } else if self.split != self.patch.split {
            for (note, velocity) in self.held.into_iter().enumerate() {
                if velocity.is_some() {
                    let before = keys::map(note as u8, self.split);
                    let after = keys::map(note as u8, self.patch.split);
                    if before != after {
                        self.gate(before, None);
                        self.gate(after, velocity);
                    }
                }
            }
            self.split = self.patch.split;
        }
    }
}

impl Pipe {
    fn render(&mut self, [left, right]: [&mut [f32]; 2]) {
        self.apply();
        let target_expr = self.patch.expression * self.expression_cc;
        if self.model == Model::Pipes {
            self.process_pipes(left, right, target_expr);
            return;
        }
        if self.model == Model::Accordion {
            use reeds::ACOUSTIC_CHUNK;
            for (left, right) in left
                .chunks_mut(ACOUSTIC_CHUNK)
                .zip(right.chunks_mut(ACOUSTIC_CHUNK))
            {
                let count = left.len().min(right.len());
                let mut expressions = [0.0; ACOUSTIC_CHUNK];
                let mut levels = [0.0; ACOUSTIC_CHUNK];
                let mut stereo = [[0.0; 2]; ACOUSTIC_CHUNK];
                for (expression, level) in expressions.iter_mut().zip(&mut levels).take(count) {
                    self.level += self.slew * (self.patch.volume - self.level);
                    self.expression += self.slew * (target_expr - self.expression);
                    *expression = self.expression;
                    *level = self.level;
                }
                self.accordion
                    .render(&expressions[..count], &mut stereo[..count]);
                for (((l, r), frame), level) in left.iter_mut().zip(right).zip(stereo).zip(levels) {
                    [*l, *r] = self.fade.mix(frame.map(|sample| sample * level));
                }
            }
            return;
        }
        let target_wet = if self.patch.bypass { 0.0 } else { 1.0 };
        for (l, r) in left.iter_mut().zip(right) {
            self.level += self.slew * (self.patch.volume - self.level);
            self.expression += self.slew * (target_expr - self.expression);
            let raw = match self.model {
                Model::Pipes | Model::Accordion => {
                    unreachable!("acoustic output is handled before the amp")
                }
                Model::Tonewheel => self.tonewheel.tick(),
                Model::Transistor => self.transistor.tick(),
            };
            self.drive += self.slew * (self.patch.drive - self.drive);
            self.wet += self.slew * (target_wet - self.wet);
            let dry = self.amp.tick(raw, self.expression, self.drive);
            let frame = self.rotor.tick(dry).map(|wet| {
                instrument_output(
                    (dry + self.wet * (wet - dry)) * self.level,
                    std::f32::consts::SQRT_2,
                )
            });
            [*l, *r] = self.fade.mix(frame);
        }
    }

    fn activity_frame(&self, energy: f32) -> [f32; 16] {
        let mut frame = [0.0; 16];
        match self.model {
            Model::Pipes => {
                let [wind, tremulant] = self.pipes.wind_motion();
                frame[0] = -12.0 * wind.clamp(0.0, 1.0);
                frame[1] = tremulant;
            }
            Model::Accordion => {
                let [pressure, direction] = self.accordion.bellows_motion();
                frame[6] = pressure * 7.0;
                frame[7..12].copy_from_slice(&self.accordion.reed_activity());
                frame[12] = direction;
            }
            Model::Tonewheel | Model::Transistor => {
                [frame[2], frame[3]] = self.rotor.motion();
                if self.model == Model::Tonewheel {
                    [frame[4], frame[5]] = self.tonewheel.motion();
                }
            }
        }
        frame[13] = energy.min(1.0);
        frame
    }
}

impl Dsp for Pipe {
    fn activate(&mut self, sample_rate: f32) {
        self.pipes.prepare(sample_rate);
        self.accordion = Accordion::new(sample_rate);
        self.tonewheel = Tonewheel::new(sample_rate);
        self.transistor = Transistor::new(sample_rate);
        self.amp = Amp::new(sample_rate);
        self.rotor = Rotor::new(sample_rate, self.patch.rotor);
        self.fade = ModelFade::new(sample_rate);
        self.slew = smoothing(0.005, sample_rate);
        self.reset();
        self.model = self.patch.model;
        self.split = self.patch.split;
        self.level = self.patch.volume;
        self.expression = self.patch.expression;
        self.drive = self.patch.drive;
        self.wet = if self.patch.bypass { 0.0 } else { 1.0 };
        self.dirty = true;
        self.apply();
    }

    fn set_param(&mut self, index: usize, value: f64) {
        if let Some(wire) = device::wire(index) {
            let value = SPEC.params()[index].snap(value);
            self.patch.set(wire, value);
            if wire == Wire::RotorSpeed {
                self.rotor_cc = None;
            }
            self.dirty = true;
        }
    }

    fn tap(&self) -> Option<Arc<SampleTap>> {
        Some(Arc::clone(&self.tap))
    }

    fn process(&mut self, _input: [&[f32]; 2], [left, right]: [&mut [f32]; 2]) {
        let observed = self.tap.begin(left.len().min(right.len()));
        self.render([left, right]);
        if observed {
            let energy = left
                .iter()
                .chain(right.iter())
                .fold(0.0_f32, |peak, sample| peak.max(sample.abs()));
            self.tap.push(&self.activity_frame(energy));
        }
    }

    fn reset(&mut self) {
        self.all_notes_off();
        self.expression_cc = 1.0;
        self.rotor_cc = None;
        self.dirty = true;
    }

    fn is_instrument(&self) -> bool {
        true
    }

    fn note_on(&mut self, key: u8, velocity: u8) {
        if key < 128 {
            self.apply();
            let velocity = Some(f32::from(velocity.min(127)) / 127.0);
            self.held[usize::from(key)] = velocity;
            self.gate(keys::map(key, self.split), velocity);
        }
    }

    fn note_off(&mut self, key: u8) {
        if key < 128 {
            self.apply();
            self.held[usize::from(key)] = None;
            self.gate(keys::map(key, self.split), None);
        }
    }

    fn all_notes_off(&mut self) {
        self.held.fill(None);
        self.pipes.reset();
        self.accordion.reset();
        self.tonewheel.reset();
        self.transistor.reset();
        self.amp.reset();
        self.rotor.reset();
        self.fade.clear();
    }

    fn controller(&mut self, _channel: u8, cc: u8, value: u8) {
        match cc {
            1 => {
                self.rotor_cc = Some(if value > 64 { Speed::Fast } else { Speed::Slow });
                self.dirty = true;
            }
            11 => self.expression_cc = f32::from(value.min(127)) / 127.0,
            120 | 123 => self.all_notes_off(),
            _ => {}
        }
    }
}
