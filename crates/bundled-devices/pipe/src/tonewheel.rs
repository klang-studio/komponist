//! Tonewheel organ ported from the Pipe spike. Contact spread, leakage level,
//! percussion T60 and scanner V3 depth retain the spike's stated assumptions.

use core::f32::consts::TAU;

use komponist_device_core::dsp::{OnePole, pole};

use crate::{
    dsp::{Delay, Noise, db_gain, smoothing},
    keys::Key,
};

const WHEEL_COUNT: usize = 91;
const MANUAL_KEYS: usize = 61;
const MIN_WHEEL_PITCH: u8 = 24;
const OFFSETS: [usize; 9] = [0, 19, 12, 24, 31, 36, 40, 43, 48];
const GEARS: [(f32, f32); 12] = [
    (85.0, 104.0),
    (71.0, 82.0),
    (67.0, 73.0),
    (105.0, 108.0),
    (103.0, 100.0),
    (84.0, 77.0),
    (74.0, 64.0),
    (98.0, 80.0),
    (96.0, 74.0),
    (88.0, 64.0),
    (67.0, 46.0),
    (108.0, 70.0),
];
const BAR_GAINS: [f32; 9] = [
    0.0, 0.089_125, 0.125_893, 0.177_828, 0.251_189, 0.354_813, 0.501_187, 0.707_946, 1.0,
];

fn wheel_hz(index: usize) -> f32 {
    let (shaft, teeth) = if index < 84 {
        (index % 12, (2 << (index / 12)) as f32)
    } else {
        // The F…B shafts carry the special 192-tooth wheels above the seventh octave.
        (index - 79, 192.0)
    };
    let (driver, driven) = GEARS[shaft];
    20.0 * teeth * driver / driven
}

fn wheel_for(key: usize, bar: usize) -> usize {
    let index = key + OFFSETS[bar];
    if index < 12 {
        index + 12
    } else if index >= WHEEL_COUNT {
        index - 12 * (1 + (index - WHEEL_COUNT) / 12)
    } else {
        index
    }
}

fn pedal_wave(
    waves: &[f32; WHEEL_COUNT],
    sub_phases: &[f32; 12],
    pitch: u8,
    down_octave: bool,
) -> f32 {
    let pitch = i16::from(pitch) - if down_octave { 12 } else { 0 };
    let index = pitch - i16::from(MIN_WHEEL_PITCH);
    if index < 0 {
        // Divide the lowest tonewheel octave down for the pedal, so 16′ and
        // 8′ remain an octave apart even below the physical generator's range.
        let class = index.rem_euclid(12) as usize;
        let division = 1u32 << -index.div_euclid(12);
        (TAU * sub_phases[class] / division as f32).sin()
    } else {
        waves[index as usize]
    }
}

#[derive(Clone, Copy, Default)]
struct Contacts {
    held: bool,
    active: bool,
    elapsed: u32,
    offsets: [u32; 9],
    conductance: [f32; 9],
    velocity: f32,
    seed: u32,
}

impl Contacts {
    fn gate(&mut self, held: bool, velocity: f32, click: f32, rate: f32, noise: &mut Noise) {
        if !self.active && !held {
            return;
        }
        let spread = if held {
            0.0005 + 0.0035 * click
        } else {
            0.0003 + 0.002 * click
        };
        self.held = held;
        self.active = true;
        self.elapsed = 0;
        if held {
            self.velocity = velocity;
        }
        self.offsets = std::array::from_fn(|_| (noise.unit() * spread * rate) as u32);
        self.seed = noise.next();
    }

    fn tick(&mut self, step: f32, bounce: u32) {
        let mut audible = self.held;
        for (i, conductance) in self.conductance.iter_mut().enumerate() {
            let contact = match self.elapsed.checked_sub(self.offsets[i]) {
                None => !self.held,
                Some(t) => {
                    let pattern = self
                        .seed
                        .wrapping_mul(2_654_435_761)
                        .wrapping_add(i as u32 * 7919 + t / 3);
                    let closed = t >= bounce || (pattern >> 13) & 3 != 0;
                    closed == self.held
                }
            };
            *conductance += step * (if contact { 1.0 } else { 0.0 } - *conductance);
            audible |= *conductance > 0.000_1 || contact;
        }
        self.elapsed = self.elapsed.saturating_add(1);
        self.active = audible;
    }
}

#[derive(Clone, Copy, Default)]
pub(crate) struct ToneSettings {
    pub(crate) drawbars: [u8; 9],
    pub(crate) pedals: [u8; 2],
    pub(crate) percussion: bool,
    pub(crate) third: bool,
    pub(crate) soft: bool,
    pub(crate) fast: bool,
    pub(crate) scanner: u8,
    pub(crate) click: f32,
    pub(crate) leakage: f32,
    pub(crate) touch: f32,
}

pub(crate) struct Tonewheel {
    sample_rate: f32,
    tuning: f32,
    settings: ToneSettings,
    cosine: [f32; WHEEL_COUNT],
    sine: [f32; WHEEL_COUNT],
    step_cos: [f32; WHEEL_COUNT],
    step_sin: [f32; WHEEL_COUNT],
    waves: [f32; WHEEL_COUNT],
    sub_phases: [f32; 12],
    sub_steps: [f32; 12],
    renorm_in: u16,
    manual: [Contacts; MANUAL_KEYS],
    pedal: [Contacts; 128],
    held_manual: u8,
    noise: Noise,
    noise_filter: OnePole,
    noise_pole: f32,
    perc_envelope: f32,
    perc_decay: f32,
    bar_gain: [f32; 9],
    pedal_gain: [f32; 2],
    slew: f32,
    contact_steps: [f32; 16],
    default_bounce: u32,
    scanner_line: Delay,
    scanner_filter: OnePole,
    scanner_pole: f32,
    scanner_phase: f32,
}

impl Tonewheel {
    pub(crate) fn motion(&self) -> [f32; 2] {
        [
            self.sine[0].atan2(self.cosine[0]).to_degrees(),
            360.0 * self.scanner_phase,
        ]
    }

    pub(crate) fn new(rate: f32) -> Self {
        let mut noise = Noise::new(0x7069_7065);
        let phase: [f32; WHEEL_COUNT] = std::array::from_fn(|_| noise.unit() * TAU);
        let mut organ = Self {
            sample_rate: rate,
            tuning: 0.0,
            settings: ToneSettings::default(),
            cosine: phase.map(f32::cos),
            sine: phase.map(f32::sin),
            step_cos: [1.0; WHEEL_COUNT],
            step_sin: [0.0; WHEEL_COUNT],
            waves: [0.0; WHEEL_COUNT],
            sub_phases: std::array::from_fn(|_| noise.unit() * 8.0),
            sub_steps: [0.0; 12],
            renorm_in: 4096,
            manual: [Contacts::default(); MANUAL_KEYS],
            pedal: [Contacts::default(); 128],
            held_manual: 0,
            noise,
            noise_filter: OnePole::default(),
            noise_pole: pole(3000.0, rate),
            perc_envelope: 0.0,
            perc_decay: 0.0,
            bar_gain: [0.0; 9],
            pedal_gain: [0.0; 2],
            slew: smoothing(0.005, rate),
            contact_steps: [1.0; 16],
            default_bounce: 0,
            scanner_line: Delay::new(0.0012 * rate + 4.0),
            scanner_filter: OnePole::default(),
            scanner_pole: pole(5500.0, rate),
            scanner_phase: 0.0,
        };
        organ.configure(ToneSettings::default(), 440.0);
        organ
    }

    pub(crate) fn configure(&mut self, settings: ToneSettings, tuning: f32) {
        if tuning != self.tuning {
            for i in 0..WHEEL_COUNT {
                let angle = TAU * wheel_hz(i) * (tuning / 440.0) / self.sample_rate;
                (self.step_sin[i], self.step_cos[i]) = angle.sin_cos();
            }
            self.sub_steps =
                std::array::from_fn(|i| wheel_hz(i) * (tuning / 440.0) / self.sample_rate);
            self.tuning = tuning;
        }
        if !settings.percussion {
            self.perc_envelope = 0.0;
        }
        let t60 = if settings.fast { 1.0 } else { 4.0 };
        self.perc_decay = db_gain(-60.0 / (t60 * self.sample_rate));
        self.contact_steps = std::array::from_fn(|i| {
            let hardness =
                settings.click + settings.touch * i as f32 / 15.0 * (1.0 - settings.click);
            smoothing(
                0.002 * (1.0 - hardness).powi(2) + 0.000_001,
                self.sample_rate,
            )
        });
        self.default_bounce = (0.0004 * self.sample_rate * settings.click.max(0.05)) as u32;
        self.settings = settings;
    }

    pub(crate) fn reset(&mut self) {
        self.manual.fill(Contacts::default());
        self.pedal.fill(Contacts::default());
        self.held_manual = 0;
        self.perc_envelope = 0.0;
        self.scanner_line.reset();
        self.scanner_filter.reset();
        self.noise_filter.reset();
    }

    fn gate(&mut self, key: Key, held: bool, velocity: f32) {
        let contact = match key {
            Key::Manual(pitch) => {
                let contact = &mut self.manual[usize::from(pitch - 36)];
                if contact.held != held {
                    if held {
                        if self.held_manual == 0 && self.settings.percussion {
                            self.perc_envelope = 1.0;
                        }
                        self.held_manual += 1;
                    } else {
                        self.held_manual -= 1;
                    }
                }
                contact
            }
            Key::Lower(pitch) => &mut self.pedal[usize::from(pitch)],
        };
        contact.gate(
            held,
            velocity,
            self.settings.click,
            self.sample_rate,
            &mut self.noise,
        );
    }

    pub(crate) fn note_on(&mut self, key: Key, velocity: f32) {
        self.gate(key, true, velocity);
    }

    pub(crate) fn note_off(&mut self, key: Key) {
        self.gate(key, false, 0.0);
    }

    pub(crate) fn tick(&mut self) -> f32 {
        // Independent, contiguous rotators; the loop is vectorizable.
        for i in 0..WHEEL_COUNT {
            let c = self.cosine[i];
            let s = self.sine[i];
            let w = c * self.step_sin[i] + s * self.step_cos[i];
            self.cosine[i] = c * self.step_cos[i] - s * self.step_sin[i];
            self.sine[i] = w;
            let harm = if i < 12 {
                0.05
            } else if i < 24 {
                0.02
            } else {
                0.0
            };
            self.waves[i] = w + harm * w * (3.0 - 4.0 * w * w);
        }
        for (phase, step) in self.sub_phases.iter_mut().zip(self.sub_steps) {
            *phase += step;
            if *phase >= 8.0 {
                *phase -= 8.0;
            }
        }
        self.renorm_in -= 1;
        if self.renorm_in == 0 {
            self.renorm_in = 4096;
            for (c, s) in self.cosine.iter_mut().zip(&mut self.sine) {
                let inv = (*c * *c + *s * *s).sqrt().recip();
                *c *= inv;
                *s *= inv;
            }
        }

        let leak = self.settings.leakage * 0.01;
        let mut bus = [0.0; 9];
        for (i, key) in self
            .manual
            .iter_mut()
            .enumerate()
            .filter(|(_, key)| key.active)
        {
            key.tick(
                self.contact_steps[(key.velocity * 15.0) as usize],
                self.default_bounce,
            );
            for (bar, value) in bus.iter_mut().enumerate() {
                let wheel = wheel_for(i, bar);
                let partner = if wheel >= 48 { wheel - 48 } else { wheel + 48 };
                let bleed = self.waves.get(partner).copied().unwrap_or(0.0) * leak;
                *value += (self.waves[wheel] + bleed) * key.conductance[bar];
            }
        }
        let mut y = 0.0;
        for (i, (source, gain)) in bus.into_iter().zip(&mut self.bar_gain).enumerate() {
            let target = BAR_GAINS[usize::from(self.settings.drawbars[i])];
            *gain += self.slew * (target - *gain);
            if i != 8 || !self.settings.percussion {
                y += source * *gain;
            }
        }
        for (i, gain) in self.pedal_gain.iter_mut().enumerate() {
            let target = BAR_GAINS[usize::from(self.settings.pedals[i])];
            *gain += self.slew * (target - *gain);
        }
        for (pitch, key) in self
            .pedal
            .iter_mut()
            .enumerate()
            .filter(|(_, key)| key.active)
        {
            key.tick(self.contact_steps[0], self.default_bounce);
            for i in 0..2 {
                y += pedal_wave(&self.waves, &self.sub_phases, pitch as u8, i == 0)
                    * self.pedal_gain[i]
                    * key.conductance[i];
            }
        }
        if self.settings.percussion {
            let value = if self.settings.third { bus[4] } else { bus[3] };
            let gain = if self.settings.soft { 0.8 } else { 1.6 };
            y += value * gain * self.perc_envelope;
            self.perc_envelope *= self.perc_decay;
            if self.perc_envelope < 0.000_001 {
                self.perc_envelope = 0.0;
            }
        }

        let hiss = self
            .noise_filter
            .lp(self.noise.unit() * 2.0 - 1.0, self.noise_pole);
        let y = y * 0.08 + hiss * self.settings.leakage * 0.0002;
        self.scanner_line.push(y);
        self.scanner_phase = (self.scanner_phase + 6.87 / self.sample_rate).fract();
        if self.settings.scanner == 0 {
            return y;
        }
        let depth = [1.0 / 3.0, 0.5, 1.0][usize::from((self.settings.scanner - 1) % 3)];
        let triangle = 1.0 - (2.0 * self.scanner_phase - 1.0).abs();
        let tap = 2.0 + 0.00109 * self.sample_rate * depth * triangle;
        let scanned = self
            .scanner_filter
            .lp(self.scanner_line.read(tap), self.scanner_pole);
        if self.settings.scanner > 3 {
            0.5 * (scanned + y)
        } else {
            scanned
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Key, ToneSettings, Tonewheel, WHEEL_COUNT, pedal_wave, wheel_for, wheel_hz};

    #[test]
    fn published_gear_table_and_foldback() {
        for index in 0..84 {
            let equal_tuned = 440.0_f32 * 2.0_f32.powf((index as f32 - 45.0) / 12.0);
            let cents = 1200.0 * (wheel_hz(index) / equal_tuned).log2();
            assert!(cents.abs() < 0.72, "wheel {index}: {cents}");
        }
        // The 192-tooth top wheels have their own measured offsets.
        assert!((wheel_hz(84) - 4189.091).abs() < 0.001);
        assert!((wheel_hz(90) - 5924.571).abs() < 0.001);
        assert_eq!(wheel_for(60, 8), 84);
        assert_eq!(wheel_for(0, 0), wheel_for(12, 0));
        assert!(wheel_for(60, 8) < WHEEL_COUNT);
    }

    #[test]
    fn lower_16_foot_uses_a_divided_wave_instead_of_folding_back() {
        let waves = [0.0; WHEEL_COUNT];
        let mut phases = [0.0; 12];
        phases[0] = 0.5;
        assert!(pedal_wave(&waves, &phases, 24, true) > 0.99);
        assert_eq!(pedal_wave(&waves, &phases, 24, false), 0.0);
    }

    #[test]
    fn notes_never_reset_wheel_phase() {
        let mut a = Tonewheel::new(48_000.0);
        let mut b = Tonewheel::new(48_000.0);
        for i in 0..2500 {
            if i == 500 || i == 2000 {
                a.note_on(Key::Manual(60), 0.8);
            }
            if i == 1000 {
                a.note_off(Key::Manual(60));
            }
            a.tick();
            b.tick();
            assert_eq!(a.sine, b.sine);
        }
    }

    #[test]
    fn percussion_is_single_trigger_and_disconnects_the_one_foot_bar() {
        let mut audible = Tonewheel::new(48_000.0);
        let mut zero = Tonewheel::new(48_000.0);
        let mut settings = ToneSettings {
            percussion: true,
            ..ToneSettings::default()
        };
        zero.configure(settings, 440.0);
        settings.drawbars[8] = 8;
        audible.configure(settings, 440.0);
        for organ in [&mut audible, &mut zero] {
            organ.note_on(Key::Manual(60), 0.8);
            for _ in 0..2000 {
                organ.tick();
            }
            let tail = organ.perc_envelope;
            organ.note_on(Key::Manual(64), 0.8);
            assert_eq!(organ.perc_envelope, tail);
        }
        for _ in 0..512 {
            assert_eq!(audible.tick(), zero.tick());
        }
        audible.note_off(Key::Manual(60));
        audible.note_off(Key::Manual(64));
        audible.note_on(Key::Manual(67), 0.8);
        assert_eq!(audible.perc_envelope, 1.0);
    }
}
