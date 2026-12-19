//! Free-reed source, bellows and body from the accepted round-three Pipe spike.

mod air;
mod banks;
mod bellows;
mod body;
mod reed;
mod voice;

use klang_dsp::biquad::{Biquad, BiquadCoefs};
use komponist_device_core::dsp::{OnePole, pole};

pub(crate) use banks::{BassRegister, Register};
use bellows::Bellows;
use body::{Cabinet, TrebleBody};
use voice::{KeyPressure, Mix, Voice};

use crate::{
    dsp::{Noise, smoothing},
    keys::Key,
    temperament::Tuning,
};

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Build {
    #[default]
    Accordion,
    Harmonium,
}

#[derive(Clone, Copy)]
pub(crate) struct Settings {
    pub build: Build,
    pub register: Register,
    pub bass_register: BassRegister,
    pub bass_level: f32,
    pub musette: f32,
    pub cassotto: f32,
    pub response: f32,
    pub key_noise: f32,
    pub air: f32,
    pub breathing: f32,
    pub reversal: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            build: Build::Accordion,
            register: Register::Clarinet,
            bass_register: BassRegister::Bass,
            bass_level: 0.8,
            musette: 14.0,
            cassotto: 0.0,
            response: 0.24,
            key_noise: 0.35,
            air: 0.25,
            breathing: 0.2,
            reversal: false,
        }
    }
}

fn bipolar_sample(value: u32) -> f32 {
    value as f32 * (1.0 / 2_147_483_648.0) - 1.0
}

pub(super) fn bipolar(rng: &mut Noise) -> f32 {
    bipolar_sample(rng.next())
}

pub(super) fn noise(rng: &mut Noise) -> f32 {
    (bipolar(rng) + bipolar(rng) + bipolar(rng) + bipolar(rng)) * 0.866
}

// At most one voice for each MIDI pitch in either division, including release
// when a held note crosses an automated split. Allocate this storage once.
const MAX_VOICES: usize = 2 * 128;
const VOICING_TRIM: f32 = 0.40;
pub(crate) const ACOUSTIC_CHUNK: usize = 16;

pub(crate) struct Accordion {
    settings: Settings,
    rate: f32,
    voices: Vec<Voice>,
    seed: u32,
    drawing_keys: usize,
    bellows: Bellows,
    fitted: TrebleBody,
    bass_box: Cabinet,
    harmonium_box: Cabinet,
    shelf: Biquad,
    shelf_coefs: BiquadCoefs,
    shelf_pressure: f32,
    shelf_in: u8,
    dark_pole: f32,
    bass_level: f32,
    bass_slew: f32,
    out: [OnePole; 2],
    out_pole: f32,
}

impl Accordion {
    pub(crate) fn bellows_motion(&self) -> [f32; 2] {
        self.bellows.motion()
    }

    pub(crate) fn reed_activity(&self) -> [f32; 5] {
        let mut peaks = [0.0; 5];
        for voice in &self.voices {
            voice.measure_activity(&mut peaks);
        }
        peaks.reverse();
        peaks
    }

    pub(crate) fn new(rate: f32) -> Self {
        let settings = Settings::default();
        Self {
            settings,
            rate,
            voices: Vec::with_capacity(MAX_VOICES),
            seed: 3,
            drawing_keys: 0,
            bellows: Bellows::new(rate),
            fitted: TrebleBody::new(rate),
            bass_box: Cabinet::new(rate, true),
            harmonium_box: Cabinet::new(rate, false),
            shelf: Biquad::default(),
            shelf_coefs: BiquadCoefs::high_shelf(1_500.0, 0.0, rate),
            shelf_pressure: -1.0,
            shelf_in: 0,
            dark_pole: pole(4_800.0, rate),
            bass_level: settings.bass_level,
            bass_slew: smoothing(0.005, rate),
            out: [OnePole::default(); 2],
            out_pole: pole(16_000.0, rate),
        }
    }

    pub(crate) fn build(&self) -> Build {
        self.settings.build
    }

    pub(crate) fn configure(&mut self, settings: Settings) {
        let previous = self.settings;
        self.settings = settings;
        if previous.cassotto != settings.cassotto {
            self.dark_pole = pole(1_800.0 + 3_000.0 * (1.0 - settings.cassotto), self.rate);
        }
        if previous.build == settings.build
            && (previous.register != settings.register
                || previous.bass_register != settings.bass_register)
        {
            self.drawing_keys = 0;
            for voice in &mut self.voices {
                voice.set_register(settings, 0.0);
                self.drawing_keys += usize::from(voice.draws_wind());
            }
        }
    }

    pub(crate) fn reset(&mut self) {
        self.voices.clear();
        self.drawing_keys = 0;
        self.bellows = Bellows::new(self.rate);
        self.fitted.reset();
        self.bass_box.reset();
        self.harmonium_box.reset();
        self.shelf.reset();
        self.shelf_pressure = -1.0;
        self.shelf_in = 0;
        self.out.iter_mut().for_each(OnePole::reset);
        self.bass_level = self.settings.bass_level;
    }

    pub(crate) fn gate(&mut self, key: Key, on: bool, tuning: &Tuning) {
        let existing = self.voices.iter().position(|voice| voice.key == key);
        if on {
            self.seed = self.seed.wrapping_add(104_729);
            let fresh = Voice::new(key, self.settings, self.rate, tuning, self.seed);
            if let Some(index) = existing {
                self.drawing_keys -= usize::from(self.voices[index].draws_wind());
                self.drawing_keys += usize::from(fresh.draws_wind());
                self.voices[index] = fresh;
            } else if self.voices.len() < MAX_VOICES {
                self.drawing_keys += usize::from(fresh.draws_wind());
                self.voices.push(fresh);
            }
        } else if let Some(index) = existing
            && self.voices[index].held
        {
            self.drawing_keys -= usize::from(self.voices[index].draws_wind());
            self.voices[index].release(self.settings.key_noise);
        }
    }

    pub(crate) fn render(&mut self, expressions: &[f32], stereo: &mut [[f32; 2]]) {
        let settings = self.settings;
        let drawing = self.drawing_keys as f32 * 0.15;
        let mut pressures = [0.0; ACOUSTIC_CHUNK];
        let mut bass_levels = [0.0; ACOUSTIC_CHUNK];
        for (frame, &expression) in expressions.iter().enumerate() {
            pressures[frame] = self.bellows.tick(
                settings.build,
                expression,
                settings.breathing,
                settings.reversal,
                drawing,
            );
            self.bass_level += (settings.bass_level - self.bass_level) * self.bass_slew;
            bass_levels[frame] = self.bass_level;
        }
        let mut wind = pressures.map(KeyPressure::new);
        let air = [settings.air * (0.3 * 0.15), settings.air * 0.02];
        let mut mixes = [Mix::default(); ACOUSTIC_CHUNK];
        // Keep one voice's reed and filter state hot while preserving its
        // position in the sum of each frame.
        self.voices.retain_mut(|voice| {
            for frame in 0..expressions.len() {
                if !voice.tick(
                    pressures[frame] >= 0.0,
                    &mut wind[frame],
                    air,
                    self.dark_pole,
                    bass_levels[frame],
                    &mut mixes[frame],
                ) {
                    return false;
                }
            }
            true
        });
        for ((output, mix), pressure) in stereo.iter_mut().zip(mixes).zip(pressures) {
            *output = self.finish(mix, pressure);
        }
    }

    fn finish(&mut self, mix: Mix, pressure: f32) -> [f32; 2] {
        let settings = self.settings;
        if self.shelf_in == 0 {
            self.shelf_in = 15;
            let absolute = pressure.abs();
            if (absolute - self.shelf_pressure).abs() > 0.03 {
                self.shelf_pressure = absolute;
                let gain = (9.0 * (absolute - 0.8)).clamp(-9.0, 7.0);
                self.shelf_coefs = BiquadCoefs::high_shelf(1_500.0, gain, self.rate);
            }
        } else {
            self.shelf_in -= 1;
        }
        let (treble, bass) = match settings.build {
            Build::Accordion => (
                self.shelf
                    .tick(self.fitted.tick(mix.fitted), &self.shelf_coefs)
                    + mix.direct,
                self.bass_box.tick(mix.cabinet),
            ),
            Build::Harmonium => (
                self.shelf
                    .tick(self.harmonium_box.tick(mix.cabinet), &self.shelf_coefs)
                    + mix.direct,
                0.0,
            ),
        };
        let left = self.out[0].lp(treble * 0.97 + bass, self.out_pole);
        let right = self.out[1].lp(treble + bass * 0.97, self.out_pole);
        [left * VOICING_TRIM, right * VOICING_TRIM]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::temperament::Temperament;

    #[test]
    fn silent_harmonium_keys_keep_their_intent_without_drawing_wind() {
        let settings = Settings {
            build: Build::Harmonium,
            register: Register::Piccolo,
            key_noise: 0.0,
            air: 0.0,
            ..Settings::default()
        };
        let tuning = Tuning::new(440.0, Temperament::Equal, 0);
        let mut upper = Accordion::new(48_000.0);
        let mut split = Accordion::new(48_000.0);
        for reeds in [&mut upper, &mut split] {
            reeds.configure(settings);
            reeds.gate(Key::Manual(69), true, &tuning);
        }
        for note in 24..38 {
            split.gate(Key::Lower(note), true, &tuning);
        }
        assert_eq!(split.drawing_keys, 1);
        let mut expected = [[0.0; 2]; ACOUSTIC_CHUNK];
        let mut actual = expected;
        for _ in 0..1_500 {
            upper.render(&[0.205; ACOUSTIC_CHUNK], &mut expected);
            split.render(&[0.205; ACOUSTIC_CHUNK], &mut actual);
            assert_eq!(actual, expected);
        }
        split.configure(Settings {
            register: Register::Clarinet,
            ..settings
        });
        assert_eq!(split.drawing_keys, 15);
        split.gate(Key::Lower(24), false, &tuning);
        assert_eq!(split.drawing_keys, 14);
        split.gate(Key::Lower(24), true, &tuning);
        assert_eq!(split.drawing_keys, 15);
        split.configure(settings);
        assert_eq!(split.drawing_keys, 1);
    }
}
