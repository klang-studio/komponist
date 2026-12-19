//! Keyboard temperament shared by the acoustic pipe and free-reed engines.

const MIDI_NOTES: usize = 128;
const A4: usize = 69;
const SEMITONES: i32 = 12;
const CENTS_PER_OCTAVE: f64 = 1200.0;

// Cents for the pure 3:2 fifth and the 81:80 syntonic comma.
const PURE_FIFTH: f64 = 701.955_000_865_387;
const SYNTONIC_COMMA: f64 = 21.506_289_596_715;
const PYTHAGOREAN_COMMA: f64 = 12.0 * PURE_FIFTH - 7.0 * CENTS_PER_OCTAVE;

// The eleven ordinary fifths of quarter-comma meantone run from E♭ to G♯.
// Closing the circle between G♯ and E♭ leaves the wolf fifth.
const FIFTH_CHAIN: [usize; 12] = [3, 10, 5, 0, 7, 2, 9, 4, 11, 6, 1, 8];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Temperament {
    #[default]
    Equal,
    WerckmeisterIII,
    Meantone,
    KirnbergerIII,
    Vallotti,
}

impl Temperament {
    fn fifth_cents(self, source: usize) -> f64 {
        // The temperaments place their narrowed fifths around the selected key.
        // See Lindley, "Descriptions of various theoretical schemes of well-tempered tuning".
        let narrowing = match (self, source) {
            (Self::Equal, _) => return 700.0,
            (Self::WerckmeisterIII, 0 | 7 | 2 | 11) => PYTHAGOREAN_COMMA * 0.25,
            (Self::Meantone, _) | (Self::KirnbergerIII, 0 | 7 | 2 | 9) => SYNTONIC_COMMA * 0.25,
            (Self::KirnbergerIII, 6) => PYTHAGOREAN_COMMA - SYNTONIC_COMMA,
            (Self::Vallotti, 5 | 0 | 7 | 2 | 9 | 4) => PYTHAGOREAN_COMMA / 6.0,
            _ => 0.0,
        };
        PURE_FIFTH - narrowing
    }

    fn offsets(self) -> [f64; 12] {
        let mut cents = [0.0; 12];
        for pair in FIFTH_CHAIN.windows(2) {
            let from = pair[0];
            let to = pair[1];
            cents[to] = cents[from] + self.fifth_cents(from) - 700.0;
        }
        cents
    }
}

/// A fixed MIDI frequency table, rebuilt only when the tuning changes. Voices
/// read it at note onset and keep the selected frequency.
pub(crate) struct Tuning {
    frequency: [f32; MIDI_NOTES],
}

impl Tuning {
    /// `tonic` is the chromatic pitch class (C = 0). A4 retains the selected
    /// absolute reference frequency in every temperament and key.
    pub(crate) fn new(a4: f32, temperament: Temperament, tonic: u8) -> Self {
        let cents = temperament.offsets();
        let pitch_class =
            |note: usize| (note as i32 - i32::from(tonic)).rem_euclid(SEMITONES) as usize;
        let anchor = cents[pitch_class(A4)];
        Self {
            frequency: std::array::from_fn(|note| {
                let tempered_offset = cents[pitch_class(note)] - anchor;
                let equal_cents = (note as f64 - A4 as f64) * 100.0;
                (f64::from(a4) * ((equal_cents + tempered_offset) / CENTS_PER_OCTAVE).exp2()) as f32
            }),
        }
    }

    pub(crate) fn frequency(&self, note: u8) -> f32 {
        self.frequency[usize::from(note)]
    }
}

#[cfg(test)]
mod tests {
    use super::{PURE_FIFTH, PYTHAGOREAN_COMMA, SYNTONIC_COMMA, Temperament, Tuning};

    fn interval_cents(tuning: &Tuning, lower: u8, upper: u8) -> f64 {
        1200.0 * (f64::from(tuning.frequency(upper)) / f64::from(tuning.frequency(lower))).log2()
    }

    fn close(actual: f64, expected: f64) {
        assert!((actual - expected).abs() < 0.001, "{actual} != {expected}");
    }

    #[test]
    fn concert_a_and_octaves_hold_across_keys() {
        for temperament in [
            Temperament::Equal,
            Temperament::WerckmeisterIII,
            Temperament::Meantone,
            Temperament::KirnbergerIII,
            Temperament::Vallotti,
        ] {
            for tonic in 0..12 {
                let tuning = Tuning::new(415.0, temperament, tonic);
                assert_eq!(tuning.frequency(69), 415.0);
                close(interval_cents(&tuning, 48, 60), 1200.0);
            }
        }
        let equal = Tuning::new(466.0, Temperament::Equal, 5);
        close(interval_cents(&equal, 60, 67), 700.0);
    }

    #[test]
    fn quarter_comma_meantone_transposes_its_pure_major_thirds() {
        for tonic in 0..12 {
            let tuning = Tuning::new(440.0, Temperament::Meantone, tonic);
            close(
                interval_cents(&tuning, 60 + tonic, 64 + tonic),
                1200.0 * 1.25_f64.log2(),
            );
        }
        let tuning = Tuning::new(440.0, Temperament::Meantone, 0);
        close(
            interval_cents(&tuning, 68, 75),
            8400.0 - 11.0 * (PURE_FIFTH - SYNTONIC_COMMA * 0.25),
        );
    }

    #[test]
    fn well_temperaments_place_their_narrowed_fifths() {
        for (temperament, tempered_c_g, tempered_f_c, tempered_f_sharp_c_sharp) in [
            (
                Temperament::WerckmeisterIII,
                PYTHAGOREAN_COMMA * 0.25,
                0.0,
                0.0,
            ),
            (
                Temperament::KirnbergerIII,
                SYNTONIC_COMMA * 0.25,
                0.0,
                PYTHAGOREAN_COMMA - SYNTONIC_COMMA,
            ),
            (
                Temperament::Vallotti,
                PYTHAGOREAN_COMMA / 6.0,
                PYTHAGOREAN_COMMA / 6.0,
                0.0,
            ),
        ] {
            let tuning = Tuning::new(440.0, temperament, 0);
            for (lower, upper, narrowing) in [
                (60, 67, tempered_c_g),
                (65, 72, tempered_f_c),
                (66, 73, tempered_f_sharp_c_sharp),
            ] {
                close(
                    interval_cents(&tuning, lower, upper),
                    PURE_FIFTH - narrowing,
                );
            }
        }
    }
}
