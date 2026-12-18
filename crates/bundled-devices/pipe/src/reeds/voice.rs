use klang_dsp::biquad::{Biquad, BiquadCoefs};
use komponist_device_core::dsp::{OnePole, pole};

use crate::{
    dsp::{Noise, smoothing},
    keys::Key,
    temperament::Tuning,
};

use super::{
    Build, Settings,
    banks::{self, BANKS, Rank},
    bipolar, noise,
    reed::{Pressure, Reed, ReedLanes},
};

const PALLET_OPEN_S: f32 = 0.04;
const PALLET_CLOSE_S: f32 = 0.08;
const KEY_NOISE_SCALE: f32 = 0.10;
const TURBULENCE_SCALE: f32 = 0.15;
const SILENT: f32 = 1e-6;
const ORGAN_BANKS: [usize; 3] = [0, 2, 4];
const ORGAN_MASK: u8 = (1 << ORGAN_BANKS[0]) | (1 << ORGAN_BANKS[1]) | (1 << ORGAN_BANKS[2]);

/// The per-note mixer feeds a shared bank body and a separate cabinet path.
#[derive(Default)]
pub(super) struct Mix {
    pub fitted: [f32; 3],
    pub cabinet: f32,
    pub direct: f32,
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
        if push.max(pull) >= 0.44 * tuning.rate {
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

pub(super) struct Voice {
    pub key: Key,
    pub held: bool,
    tuning: VoiceTuning,
    ranks: [Option<Bank>; BANKS],
    // The fitted Orgel register has three selected treble banks for an
    // entire held note. Register edits restore the state to the scalar banks.
    fitted_organ: Option<[ReedLanes; 2]>,
    selected: u8,
    present: u8,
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
    air_filter: Biquad,
    air_coefs: BiquadCoefs,
    pallet_air: Biquad,
    pallet_air_coefs: BiquadCoefs,
}

impl Voice {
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
            ranks: std::array::from_fn(|_| None),
            fitted_organ: None,
            selected: 0,
            present: 0,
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
            air_filter: Biquad::default(),
            air_coefs: BiquadCoefs::band_pass(limit(2_500.0 + 600.0 * rng.unit()), 0.8, rate),
            pallet_air: Biquad::default(),
            pallet_air_coefs: BiquadCoefs::band_pass(limit(900.0 + 300.0 * rng.unit()), 1.2, rate),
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
        if let Some([push, pull]) = self.fitted_organ.take() {
            for (lane, i) in ORGAN_BANKS.into_iter().enumerate() {
                let bank = self.ranks[i].as_mut().expect("fitted bank");
                push.store(lane, &mut bank.push);
                pull.store(lane, bank.pull.as_mut().expect("pull reed"));
            }
        }
        self.selected = mask;
        let mut added = mask & !self.present;
        while added != 0 {
            let bank = added.trailing_zeros() as usize;
            let bit = 1 << bank;
            added &= !bit;
            let (rank, cents) = self.tuning.rank(bank);
            let seed = self.seed ^ (bank as u32 + 1).wrapping_mul(104_729);
            self.ranks[bank] = Bank::new(
                rank,
                self.tuning.frequency,
                self.tuning,
                cents,
                initial,
                seed,
            );
            if self.ranks[bank].is_some() {
                self.present |= bit;
            }
        }
        if !self.tuning.bass
            && self.tuning.build == Build::Accordion
            && mask == ORGAN_MASK
            && self.present == mask
            && ORGAN_BANKS.into_iter().all(|i| {
                self.ranks[i]
                    .as_ref()
                    .is_some_and(|bank| bank.selection == 1.0)
            })
        {
            let banks = ORGAN_BANKS.map(|i| self.ranks[i].as_ref().expect("fitted bank"));
            self.fitted_organ = Some([
                ReedLanes::new(banks.map(|bank| &bank.push)),
                ReedLanes::new(banks.map(|bank| bank.pull.as_ref().expect("pull reed"))),
            ]);
        }
    }

    pub(super) fn release(&mut self, key_noise: f32) {
        self.held = false;
        self.thud = 35.0 * key_noise;
        self.clack = 3.0 * key_noise;
    }

    pub(super) fn tick(
        &mut self,
        bellows: f32,
        air: f32,
        dark_pole: f32,
        bass_level: f32,
        mix: &mut Mix,
    ) -> bool {
        let (target, coeff) = if self.held {
            (1.0, self.pallet_open)
        } else {
            (0.0, self.pallet_close)
        };
        self.pallet += (target - self.pallet) * coeff;
        if !self.held && self.pallet < SILENT {
            self.pallet = 0.0;
        }
        let pressure = bellows * self.pallet;
        let zero = Pressure::new(0.0);
        let driven = Pressure::new(pressure.abs());
        let press = if pressure >= 0.0 {
            [driven, zero]
        } else {
            [zero, driven]
        };
        let idle = [zero; 2];
        let mut open = 0.0;
        let mut body = 0.0;
        let mut awake = false;
        if let Some([push, pull]) = &mut self.fitted_organ {
            let [Some(lo), _, Some(mid), _, Some(hi)] = &mut self.ranks else {
                unreachable!("fitted banks");
            };
            let (a, a_area) = push.tick([&mut lo.push, &mut mid.push, &mut hi.push], &press[0]);
            let (b, b_area) = pull.tick(
                [
                    lo.pull.as_mut().expect("pull reed"),
                    mid.pull.as_mut().expect("pull reed"),
                    hi.pull.as_mut().expect("pull reed"),
                ],
                &press[1],
            );
            let lo_signal = lo.dark.lp(a[0] + b[0], dark_pole);
            let mid_signal = mid.dark.lp(a[1] + b[1], dark_pole);
            mix.fitted[0] += lo_signal * lo.rank.level * 0.25;
            mix.fitted[1] += mid_signal * mid.rank.level * 0.25;
            mix.fitted[2] += (a[2] + b[2]) * hi.rank.level * 0.25;
            open += a_area[0] + b_area[0];
            open += a_area[1] + b_area[1];
            open += a_area[2] + b_area[2];
            awake = push.is_awake() || pull.is_awake();
        } else {
            let mut present = self.present;
            while present != 0 {
                let index = present.trailing_zeros() as usize;
                let bit = 1 << index;
                present &= !bit;
                let bank = self.ranks[index].as_mut().expect("present bank");
                let selected = self.selected & bit != 0;
                let (target, coefficient, pressure) = if selected {
                    (1.0, self.pallet_open, &press)
                } else {
                    (0.0, self.pallet_close, &idle)
                };
                bank.selection += (target - bank.selection) * coefficient;
                let (signal, area) = bank.tick(pressure, dark_pole);
                open += area;
                match bank.rank.body_bank {
                    Some(index) => mix.fitted[index] += signal,
                    None => body += signal,
                }
                awake |= bank.awake();
                if !selected && bank.selection < SILENT {
                    self.ranks[index] = None;
                    self.present &= !bit;
                }
            }
        }

        let mut direct = 0.0;
        if self.thud > 1e-4 || self.clack > 1e-4 {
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
        if air > 0.0 {
            let turbulence = self.air_filter.tick(noise(&mut self.rng), &self.air_coefs);
            direct += turbulence * air * 0.3 * open * flow * TURBULENCE_SCALE;
            let rush = bipolar(&mut self.rng) * air * 0.02 * self.pallet * flow;
            direct += self.pallet_air.tick(rush, &self.pallet_air_coefs) * 0.5;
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
