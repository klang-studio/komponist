use klang_dsp::biquad::{Biquad, BiquadCoefs};
use komponist_device_core::dsp::{OnePole, pole};

use crate::{
    dsp::{Noise, smoothing},
    keys::Key,
    temperament::Tuning,
};

use super::{
    Build, Settings,
    air::{AirFilters, AirNoise},
    banks::{self, BANKS, Rank},
    bipolar,
    reed::{Pressure, Reed, ReedLanes},
};

const PALLET_OPEN_S: f32 = 0.04;
const PALLET_CLOSE_S: f32 = 0.08;
const KEY_NOISE_SCALE: f32 = 0.10;
const SILENT: f32 = 1e-6;
const ORGAN_BANKS: [usize; 3] = [0, 2, 4];
const ORGAN_MASK: u8 = (1 << ORGAN_BANKS[0]) | (1 << ORGAN_BANKS[1]) | (1 << ORGAN_BANKS[2]);

/// The per-note mixer feeds a shared bank body and a separate cabinet path.
#[derive(Clone, Copy, Default)]
pub(super) struct Mix {
    pub fitted: [f32; 3],
    pub cabinet: f32,
    pub direct: f32,
}

/// Keys at the same stage of their pallet motion share this frame's pressure.
/// Every voice uses the same pallet coefficients at the current sample rate.
pub(super) struct KeyPressure {
    bellows: f32,
    last_pallet: f32,
    last_held: bool,
    next_pallet: f32,
    last_pressure: Pressure,
}

impl KeyPressure {
    pub(super) fn new(bellows: f32) -> Self {
        Self {
            bellows: bellows.abs(),
            last_pallet: -1.0,
            last_held: false,
            next_pallet: 0.0,
            last_pressure: Pressure::new(0.0),
        }
    }

    fn advance(&mut self, pallet: f32, held: bool, open: f32, close: f32) -> (f32, Pressure) {
        if self.last_pallet != pallet || self.last_held != held {
            let (target, coefficient) = if held { (1.0, open) } else { (0.0, close) };
            let next = pallet + (target - pallet) * coefficient;
            self.next_pallet = if !held && next < SILENT { 0.0 } else { next };
            self.last_pallet = pallet;
            self.last_held = held;
            self.last_pressure = Pressure::new(self.bellows * self.next_pallet);
        }
        (self.next_pallet, self.last_pressure)
    }
}

struct Bank {
    push: Reed,
    pull: Option<Reed>,
    rank: Rank,
    dark: OnePole,
    chamber: Option<(Biquad, BiquadCoefs, OnePole, f32)>,
    selection: f32,
}

impl Bank {
    fn new(
        rank: Rank,
        frequency: f32,
        tuning: VoiceTuning,
        cents: f32,
        initial: f32,
        seed: u32,
    ) -> Option<Self> {
        let f = frequency * rank.ratio;
        let mut rng = Noise::new(seed);
        let push = f * ((cents + 1.5 * bipolar(&mut rng)) / 1_200.0).exp2();
        let pull = f * ((cents + 1.2 + 1.5 * bipolar(&mut rng)) / 1_200.0).exp2();
        let cutoff = 0.44 * tuning.rate;
        if push >= cutoff || (tuning.build == Build::Accordion && pull >= cutoff) {
            return None;
        }
        let response = tuning.response * (1.0 + 0.15 * (f / 261.6).log2().max(-2.0));
        let chamber = rank.body_bank.is_none().then(|| {
            let coefs =
                BiquadCoefs::peaking(rank.chamber.min(tuning.rate * 0.4), 4.0, 10.0, tuning.rate);
            (
                Biquad::default(),
                coefs,
                OnePole::default(),
                pole(12_000.0, tuning.rate),
            )
        });
        Some(Self {
            push: Reed::new(push, response, tuning.rate, rng.next()),
            pull: (tuning.build == Build::Accordion)
                .then(|| Reed::new(pull, response * 1.05, tuning.rate, rng.next())),
            rank,
            dark: OnePole::default(),
            chamber,
            selection: initial,
        })
    }

    #[inline]
    fn tick(&mut self, pressure: &[Pressure; 2], dark_pole: f32) -> (f32, f32) {
        // Only the driven reed and, briefly after reversal, the other reed's
        // releasing tail need oscillator work.
        let (mut signal, mut area) = if pressure[0].flow_scale > 0.0 || self.push.is_awake() {
            self.push.tick(&pressure[0])
        } else {
            (0.0, 0.0)
        };
        if let Some(pull) = &mut self.pull
            && (pressure[1].flow_scale > 0.0 || pull.is_awake())
        {
            let (y, slot) = pull.tick(&pressure[1]);
            signal += y;
            area += slot;
        }

        if self.rank.cassotto {
            signal = self.dark.lp(signal, dark_pole);
        }
        if let Some((filter, coefs, lp, cut)) = &mut self.chamber {
            signal = lp.lp(filter.tick(signal, coefs), *cut);
        }
        (
            signal * self.rank.level * self.selection * 0.25,
            area * self.selection,
        )
    }

    fn awake(&self) -> bool {
        self.push.is_awake() || self.pull.as_ref().is_some_and(Reed::is_awake)
    }
}

#[derive(Clone, Copy)]
struct VoiceTuning {
    // Voice-response, musette and master tuning are latched at the next key.
    rate: f32,
    frequency: f32,
    response: f32,
    spread: [f32; 2],
    build: Build,
    bass: bool,
}

impl VoiceTuning {
    fn rank(self, bank: usize) -> (Rank, f32) {
        if self.bass {
            (banks::BASS[bank], 0.0)
        } else if self.build == Build::Harmonium {
            (banks::HARMONIUM[bank], 0.0)
        } else {
            let cents = match bank {
                1 => self.spread[0],
                3 => self.spread[1],
                _ => 0.0,
            };
            (banks::TREBLE[bank], cents)
        }
    }
}

#[derive(Default)]
struct ScalarBanks {
    ranks: [Option<Bank>; BANKS],
    selected: u8,
    present: u8,
}

struct FittedOrgan {
    push: ReedLanes,
    pull: ReedLanes,
    pushed: [Reed; 3],
    pulled: [Reed; 3],
    dark: [OnePole; 3],
}

impl FittedOrgan {
    fn new(banks: &mut ScalarBanks) -> Self {
        let [
            (push_l, pull_l, dark_l),
            (push_m, pull_m, dark_m),
            (push_h, pull_h, dark_h),
        ] = ORGAN_BANKS.map(|i| {
            let bank = banks.ranks[i].take().expect("fitted bank");
            (bank.push, bank.pull.expect("pull reed"), bank.dark)
        });
        let pushed = [push_l, push_m, push_h];
        let pulled = [pull_l, pull_m, pull_h];
        Self {
            push: ReedLanes::new(pushed.each_ref()),
            pull: ReedLanes::new(pulled.each_ref()),
            pushed,
            pulled,
            dark: [dark_l, dark_m, dark_h],
        }
    }

    fn unpack(self) -> ScalarBanks {
        let Self {
            push,
            pull,
            pushed,
            pulled,
            dark,
        } = self;
        let mut banks = ScalarBanks {
            selected: ORGAN_MASK,
            present: ORGAN_MASK,
            ..ScalarBanks::default()
        };
        for (lane, ((mut a, mut b), dark)) in pushed.into_iter().zip(pulled).zip(dark).enumerate() {
            push.store(lane, &mut a);
            pull.store(lane, &mut b);
            let i = ORGAN_BANKS[lane];
            banks.ranks[i] = Some(Bank {
                push: a,
                pull: Some(b),
                rank: banks::TREBLE[i],
                dark,
                chamber: None,
                selection: 1.0,
            });
        }
        banks
    }

    #[inline]
    fn tick(&mut self, press: &[Pressure; 2], dark_pole: f32, mix: &mut Mix) -> (f32, bool) {
        let (a, a_area) = self.push.tick(self.pushed.each_mut(), &press[0]);
        let (b, b_area) = self.pull.tick(self.pulled.each_mut(), &press[1]);
        let lo = self.dark[0].lp(a[0] + b[0], dark_pole);
        let middle = self.dark[1].lp(a[1] + b[1], dark_pole);
        mix.fitted[0] += lo * banks::TREBLE[0].level * 0.25;
        mix.fitted[1] += middle * banks::TREBLE[2].level * 0.25;
        mix.fitted[2] += (a[2] + b[2]) * banks::TREBLE[4].level * 0.25;
        let open =
            0.0 + (a_area[0] + b_area[0]) + (a_area[1] + b_area[1]) + (a_area[2] + b_area[2]);
        (open, self.push.is_awake() || self.pull.is_awake())
    }
}

#[allow(
    clippy::large_enum_variant,
    reason = "Both layouts stay inline so register changes need no allocation"
)]
enum ReedBanks {
    Scalar(ScalarBanks),
    Fitted(FittedOrgan),
}

pub(super) struct Voice {
    pub key: Key,
    pub held: bool,
    tuning: VoiceTuning,
    banks: ReedBanks,
    pallet: f32,
    pallet_open: f32,
    pallet_close: f32,
    rng: Noise,
    seed: u32,
    thud: f32,
    clack: f32,
    thud_filters: [OnePole; 2],
    thud_cut: f32,
    thud_decay: f32,
    clack_decay: f32,
    clack_filter: Biquad,
    clack_coefs: BiquadCoefs,
    air_filters: AirFilters,
    air_noise: AirNoise,
}

impl Voice {
    pub(super) fn measure_activity(&self, peaks: &mut [f32; 5]) {
        if self.tuning.bass {
            return;
        }
        match &self.banks {
            ReedBanks::Scalar(banks) => {
                for (peak, bank) in peaks.iter_mut().zip(&banks.ranks) {
                    if let Some(bank) = bank {
                        *peak = peak.max((self.pallet * bank.selection).clamp(0.0, 1.0));
                    }
                }
            }
            ReedBanks::Fitted(_) => {
                for bank in ORGAN_BANKS {
                    peaks[bank] = peaks[bank].max(self.pallet.clamp(0.0, 1.0));
                }
            }
        }
    }

    pub(super) fn new(key: Key, settings: Settings, rate: f32, tuning: &Tuning, seed: u32) -> Self {
        let (note, lower) = match key {
            Key::Manual(note) => (note, false),
            Key::Lower(note) => (note, true),
        };
        let bass = lower && settings.build == Build::Accordion;
        let pitch = if bass { banks::bass_note(note) } else { note };
        let frequency = tuning.frequency(pitch);
        let bend = banks::musette_spread(settings.musette, frequency, pitch);
        let mut rng = Noise::new(seed);
        let limit = |hz: f32| hz.min(rate * 0.45);
        let mut voice = Self {
            key,
            held: true,
            tuning: VoiceTuning {
                rate,
                frequency,
                response: settings.response,
                spread: bend,
                build: settings.build,
                bass,
            },
            banks: ReedBanks::Scalar(ScalarBanks::default()),
            pallet: 0.0,
            pallet_open: smoothing(PALLET_OPEN_S, rate),
            pallet_close: smoothing(PALLET_CLOSE_S, rate),
            seed: rng.next(),
            thud: 40.0 * settings.key_noise,
            clack: 6.0 * settings.key_noise,
            thud_filters: [OnePole::default(); 2],
            thud_cut: pole(180.0, rate),
            thud_decay: 0.9983_f32.powf(48_000.0 / rate),
            clack_decay: 0.97_f32.powf(48_000.0 / rate),
            clack_filter: Biquad::default(),
            clack_coefs: BiquadCoefs::band_pass(limit(2_800.0), 1.5, rate),
            air_noise: AirNoise::new(seed),
            air_filters: AirFilters::new([
                BiquadCoefs::band_pass(limit(2_500.0 + 600.0 * rng.unit()), 0.8, rate),
                BiquadCoefs::band_pass(limit(900.0 + 300.0 * rng.unit()), 1.2, rate),
            ]),
            rng,
        };
        voice.set_register(settings, 1.0);
        voice
    }

    pub(super) fn set_register(&mut self, settings: Settings, initial: f32) {
        if !self.held {
            return;
        }
        let mask = if self.tuning.bass {
            settings.bass_register.banks()
        } else {
            settings
                .register
                .banks(settings.build, matches!(self.key, Key::Lower(_)))
        };
        if matches!(self.banks, ReedBanks::Fitted(_)) {
            let ReedBanks::Fitted(fitted) =
                std::mem::replace(&mut self.banks, ReedBanks::Scalar(ScalarBanks::default()))
            else {
                unreachable!("fitted organ");
            };
            self.banks = ReedBanks::Scalar(fitted.unpack());
        }
        let ReedBanks::Scalar(banks) = &mut self.banks else {
            unreachable!("scalar banks");
        };
        banks.selected = mask;
        let mut added = mask & !banks.present;
        while added != 0 {
            let index = added.trailing_zeros() as usize;
            let bit = 1 << index;
            added &= !bit;
            let (rank, cents) = self.tuning.rank(index);
            let seed = self.seed ^ (index as u32 + 1).wrapping_mul(104_729);
            banks.ranks[index] = Bank::new(
                rank,
                self.tuning.frequency,
                self.tuning,
                cents,
                initial,
                seed,
            );
            if banks.ranks[index].is_some() {
                banks.present |= bit;
            }
        }
        if !self.tuning.bass
            && self.tuning.build == Build::Accordion
            && mask == ORGAN_MASK
            && banks.present == mask
            && ORGAN_BANKS.into_iter().all(|i| {
                banks.ranks[i]
                    .as_ref()
                    .is_some_and(|bank| bank.selection == 1.0)
            })
        {
            self.banks = ReedBanks::Fitted(FittedOrgan::new(banks));
        }
    }

    pub(super) fn draws_wind(&self) -> bool {
        self.held
            && match &self.banks {
                ReedBanks::Scalar(banks) => banks.selected & banks.present != 0,
                ReedBanks::Fitted(_) => true,
            }
    }

    pub(super) fn release(&mut self, key_noise: f32) {
        self.held = false;
        self.thud = 35.0 * key_noise;
        self.clack = 3.0 * key_noise;
    }

    #[inline(always)]
    pub(super) fn tick(
        &mut self,
        pushing: bool,
        wind: &mut KeyPressure,
        air: [f32; 2],
        dark_pole: f32,
        bass_level: f32,
        mix: &mut Mix,
    ) -> bool {
        let (pallet, driven) =
            wind.advance(self.pallet, self.held, self.pallet_open, self.pallet_close);
        self.pallet = pallet;
        let zero = Pressure::new(0.0);
        let press = if pushing {
            [driven, zero]
        } else {
            [zero, driven]
        };
        let mut open = 0.0;
        let mut body = 0.0;
        let mut awake = false;
        if let ReedBanks::Fitted(organ) = &mut self.banks {
            (open, awake) = organ.tick(&press, dark_pole, mix);
        } else if let ReedBanks::Scalar(banks) = &mut self.banks {
            let mut present = banks.present;
            while present != 0 {
                let index = present.trailing_zeros() as usize;
                let bit = 1 << index;
                present &= !bit;
                let bank = banks.ranks[index].as_mut().expect("present bank");
                let selected = banks.selected & bit != 0;
                let (signal, area) = if selected {
                    bank.selection += (1.0 - bank.selection) * self.pallet_open;
                    bank.tick(&press, dark_pole)
                } else {
                    bank.selection -= bank.selection * self.pallet_close;
                    let fading = Pressure::new(wind.bellows * self.pallet * bank.selection);
                    let pressure = if pushing {
                        [fading, zero]
                    } else {
                        [zero, fading]
                    };
                    bank.tick(&pressure, dark_pole)
                };
                open += area;
                match bank.rank.body_bank {
                    Some(index) => mix.fitted[index] += signal,
                    None => body += signal,
                }
                awake |= bank.awake();
                if !selected && bank.selection < SILENT {
                    banks.ranks[index] = None;
                    banks.present &= !bit;
                }
            }
        }

        let mut direct = 0.0;
        let tapping = self.thud > 1e-4 || self.clack > 1e-4;
        if tapping {
            let t = self.thud_filters[0].lp(bipolar(&mut self.rng) * self.thud, self.thud_cut);
            let t = self.thud_filters[1].lp(t, self.thud_cut);
            let clack = self
                .clack_filter
                .tick(bipolar(&mut self.rng) * self.clack, &self.clack_coefs);
            direct += (t + clack) * KEY_NOISE_SCALE;
            self.thud *= self.thud_decay;
            self.clack *= self.clack_decay;
        }
        let flow = driven.flow_scale;
        if air[0] > 0.0 {
            let (gust, rush) = self.air_noise.next();
            let rush = rush * self.pallet * (air[1] * flow);
            let [turbulence, pallet] = self.air_filters.tick([gust, rush]);
            direct += turbulence * open * (air[0] * flow);
            direct += pallet * 0.5;
        }

        if self.tuning.bass {
            mix.cabinet += (body + direct * 0.25) * bass_level;
        } else {
            mix.cabinet += body;
            mix.direct += direct * 0.25;
        }
        self.held || awake || self.pallet > 0.0 || self.thud > 1e-4 || self.clack > 1e-4
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{reeds::Register, temperament::Temperament};

    #[test]
    fn harmonium_checks_only_the_push_reed_at_the_cutoff() {
        let tuning = Tuning::new(440.0, Temperament::Equal, 0);
        let settings = Settings {
            build: Build::Harmonium,
            register: Register::Piccolo,
            ..Settings::default()
        };
        // This note and onset seed place push just below the cutoff and pull just above it.
        let seed = 3 + 3 * 104_729;
        assert!(Voice::new(Key::Manual(93), settings, 8_000.0, &tuning, seed).draws_wind());
        let accordion = Settings {
            build: Build::Accordion,
            ..settings
        };
        assert!(!Voice::new(Key::Manual(93), accordion, 8_000.0, &tuning, seed).draws_wind());
    }

    #[test]
    fn a_register_change_preserves_pressure_on_the_first_outgoing_frame() {
        let settings = Settings {
            key_noise: 0.0,
            ..Settings::default()
        };
        let tuning = Tuning::new(440.0, Temperament::Equal, 0);
        for pushing in [true, false] {
            let start = || Voice::new(Key::Manual(69), settings, 48_000.0, &tuning, 3);
            let mut reference = start();
            let mut switched = start();
            let tick = |voice: &mut Voice| {
                let mut mix = Mix::default();
                voice.tick(
                    pushing,
                    &mut KeyPressure::new(1.0),
                    [0.0; 2],
                    0.0,
                    0.0,
                    &mut mix,
                );
                mix.fitted[1]
            };
            for _ in 0..12_000 {
                tick(&mut reference);
                tick(&mut switched);
            }
            // Compare a nonzero sample at the same oscillator phase, before the
            // incoming bassoon rank can contribute to the middle-rank output.
            let baseline = (0..256)
                .find_map(|_| {
                    let sample = tick(&mut reference);
                    if sample.abs() > 0.005 {
                        Some(sample)
                    } else {
                        tick(&mut switched);
                        None
                    }
                })
                .expect("a nonzero middle-rank sample");
            switched.set_register(
                Settings {
                    register: Register::Bassoon,
                    ..settings
                },
                0.0,
            );
            let actual = tick(&mut switched);
            assert!(
                (actual - baseline).abs() < baseline.abs() * 0.02,
                "{actual} vs {baseline}"
            );
        }
    }
}
