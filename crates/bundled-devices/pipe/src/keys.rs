//! Map incoming MIDI keys to the manual and the lower division.

const MANUAL_LOW: u8 = 36;
const MANUAL_HIGH: u8 = 96;
const OCTAVE: u8 = 12;

/// The MIDI pitch sent to the model after assigning the division.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Key {
    Manual(u8),
    Lower(u8),
}

/// With the split enabled, keys below it sound an octave lower. The
/// lower division can extend below the manual as far as MIDI allows.
pub(crate) fn map(midi: u8, split: Option<u8>) -> Option<Key> {
    if split.is_some_and(|point| midi < point) {
        return midi.checked_sub(OCTAVE).map(Key::Lower);
    }
    (MANUAL_LOW..=MANUAL_HIGH)
        .contains(&midi)
        .then_some(Key::Manual(midi))
}

#[cfg(test)]
mod tests {
    use super::{Key, map};

    #[test]
    fn split_key_stays_on_the_manual() {
        assert_eq!(map(47, Some(48)), Some(Key::Lower(35)));
        assert_eq!(map(48, Some(48)), Some(Key::Manual(48)));
        assert_eq!(map(47, None), Some(Key::Manual(47)));
    }

    #[test]
    fn manual_range_is_inclusive() {
        assert_eq!(map(35, None), None);
        assert_eq!(map(36, None), Some(Key::Manual(36)));
        assert_eq!(map(96, None), Some(Key::Manual(96)));
        assert_eq!(map(97, None), None);
    }

    #[test]
    fn lower_division_extends_below_the_manual() {
        assert_eq!(map(12, Some(36)), Some(Key::Lower(0)));
        assert_eq!(map(11, Some(36)), None);
    }
}
