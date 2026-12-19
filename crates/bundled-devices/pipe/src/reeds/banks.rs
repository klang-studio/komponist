use crate::dsp::Noise;

use super::Build;

pub(super) const BANKS: usize = 5;

const L: u8 = 1 << 0;
const M_MINUS: u8 = 1 << 1;
const M: u8 = 1 << 2;
const M_PLUS: u8 = 1 << 3;
const H: u8 = 1 << 4;
const Q: u8 = 1 << 3;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Register {
    Bassoon,
    #[default]
    Clarinet,
    Piccolo,
    Oboe,
    Bandoneon,
    Violin,
    Musette,
    Organ,
    Master,
}

impl Register {
    pub(crate) const ALL: [Self; 9] = [
        Self::Bassoon,
        Self::Clarinet,
        Self::Piccolo,
        Self::Oboe,
        Self::Bandoneon,
        Self::Violin,
        Self::Musette,
        Self::Organ,
        Self::Master,
    ];

    pub(crate) fn banks(self, build: Build, lower: bool) -> u8 {
        if build == Build::Accordion {
            return match self {
                Self::Bassoon => L,
                Self::Clarinet => M,
                Self::Piccolo => H,
                Self::Oboe => M | H,
                Self::Bandoneon => L | H,
                Self::Violin => M | M_PLUS,
                Self::Musette => M_MINUS | M | M_PLUS,
                Self::Organ => L | M | H,
                Self::Master => L | M_MINUS | M | M_PLUS | H,
            };
        }

        // The harmonium uses the same nine positions, with its fourth stop in
        // place of the detuned ranks. The lower division operates 16′ and 8′.
        let stops = match self {
            Self::Bassoon => L,
            Self::Clarinet => M,
            Self::Piccolo => H,
            Self::Oboe => M | H,
            Self::Bandoneon => L | H,
            Self::Violin => M | Q,
            Self::Musette => M | H | Q,
            Self::Organ => L | M | H,
            Self::Master => L | M | H | Q,
        };
        if lower { stops & (L | M) } else { stops }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum BassRegister {
    #[default]
    Bass,
    Contrabass,
    Bright,
}

impl BassRegister {
    pub(crate) const ALL: [Self; 3] = [Self::Bass, Self::Contrabass, Self::Bright];

    pub(super) fn banks(self) -> u8 {
        let base = 0b00011;
        base | match self {
            Self::Bass => 0,
            Self::Contrabass => 0b00100,
            Self::Bright => 0b11000,
        }
    }
}

/// Fold the Stradella pitch class into E2–D♯3 before playing its stacked ranks.
pub(super) fn bass_note(note: u8) -> u8 {
    (i16::from(note) - 40).rem_euclid(12) as u8 + 40
}

#[derive(Clone, Copy)]
pub(super) struct Rank {
    pub ratio: f32,
    pub level: f32,
    pub body_bank: Option<usize>,
    pub chamber: f32,
    pub cassotto: bool,
}

const fn fitted(ratio: f32, level: f32, body_bank: usize, cassotto: bool) -> Rank {
    Rank {
        ratio,
        level,
        body_bank: Some(body_bank),
        chamber: 0.0,
        cassotto,
    }
}

const fn chamber(ratio: f32, level: f32, chamber: f32, cassotto: bool) -> Rank {
    Rank {
        ratio,
        level,
        body_bank: None,
        chamber,
        cassotto,
    }
}

// Accepted round-three bank gains relative to the preceding round.
const BODY_GAIN: [f32; 3] = [0.36, 2.81, 2.26];
pub(super) const TREBLE: [Rank; BANKS] = [
    fitted(0.5, 1.1 * BODY_GAIN[0], 0, true),
    fitted(1.0, 0.8 * BODY_GAIN[1], 1, true),
    fitted(1.0, 0.9 * BODY_GAIN[1], 1, true),
    fitted(1.0, 0.8 * BODY_GAIN[1], 1, false),
    fitted(2.0, 0.6 * BODY_GAIN[2], 2, false),
];
pub(super) const BASS: [Rank; BANKS] = [
    chamber(1.0, 1.0, 900.0, true),
    chamber(2.0, 0.6, 1_400.0, true),
    chamber(0.5, 0.9, 700.0, true),
    chamber(4.0, 0.4, 2_200.0, false),
    chamber(8.0, 0.25, 3_000.0, false),
];
pub(super) const HARMONIUM: [Rank; BANKS] = [
    chamber(0.5, 1.0, 700.0, true),
    chamber(1.0, 0.0, 1_200.0, true), // unused M− position
    chamber(1.0, 1.0, 1_200.0, true),
    chamber(3.0, 0.5, 2_600.0, true),
    chamber(2.0, 0.7, 1_900.0, true),
];

pub(super) fn musette_cents(at_a4: f32, frequency: f32) -> f32 {
    let octaves = (frequency / 440.0).log2();
    let multiplier: f32 = if octaves >= 0.0 { 0.78 } else { 1.04 };
    at_a4 * multiplier.powf(octaves.abs())
}

pub(super) fn musette_spread(at_a4: f32, frequency: f32, note: u8) -> [f32; 2] {
    let cents = musette_cents(at_a4, frequency);
    let mut noise = Noise::new(0x5a5a_1234 ^ u32::from(note).wrapping_mul(104_729));
    [
        -(0.75 + 0.5 * noise.unit()) * cents,
        (0.75 + 0.5 * noise.unit()) * cents,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nine_registers_use_the_intended_choirs() {
        let masks = Register::ALL.map(|r| r.banks(Build::Accordion, false));
        assert_eq!(
            masks,
            [
                L,
                M,
                H,
                M | H,
                L | H,
                M | M_PLUS,
                M_MINUS | M | M_PLUS,
                L | M | H,
                31
            ]
        );
        assert_eq!(
            Register::Master.banks(Build::Harmonium, false),
            L | M | H | Q
        );
        assert_eq!(Register::Master.banks(Build::Harmonium, true), L | M);
    }

    #[test]
    fn measured_musette_curve_changes_the_split_frequency_over_the_range() {
        let cents = 14.0;
        assert_eq!(musette_cents(cents, 440.0), cents);
        assert!((musette_cents(cents, 880.0) - 0.78 * cents).abs() < 1e-5);
        assert!((musette_cents(cents, 220.0) - 1.04 * cents).abs() < 1e-5);
        let hz = |cents: f32| 440.0 * (cents / 1_200.0).exp2();
        let [lo, hi] = musette_spread(cents, 440.0, 69);
        assert!((5.3..9.0).contains(&(hz(hi) - hz(lo))));
    }

    #[test]
    fn the_bass_registers_share_one_ambiguous_pitch_class() {
        assert_eq!(bass_note(28), bass_note(40));
        assert_eq!(bass_note(52), bass_note(40));
        assert_eq!(bass_note(39), 51);
        assert_eq!(BassRegister::ALL.map(BassRegister::banks), [3, 7, 27]);
    }
}
