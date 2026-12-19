//! The recordings (Karoryfer Samples: Unruly Drums, Unruly Cymbals and Big Rusty Drums, close
//! mics; VCSL solo claps; all CC0): a process-wide store, and the player of the acoustic hi-hat
//! and ride.
//!
//! - Store: the files in `samples/` (FLAC, the claps WAV) are compiled into the binary and
//!   decoded once per process on the first activation (never on the audio thread), shared by
//!   every instance. The hi-hat and ride recordings are trimmed (onset, tail below −70 dB) and
//!   kept as 16-bit mono at their recorded 44.1 kHz. The crash, tom and clap recordings are only
//!   analysed for their resynthesis ([`crate::resynth`]); the store keeps the models, not the
//!   audio. The build verifies each embedded recording against its manifest's SHA-256 digest.
//!   A runtime decode failure disables only the affected acoustic part and is reported to the
//!   host on first activation.
//! - Velocity: the nearest recorded layer, with a gain that follows the layers' loudness
//!   (interpolated in dB between neighbouring layers, extrapolated below the softest); the round
//!   robins of a layer take turns.
//! - Tuning and rate: Blackman-windowed sinc interpolation. The usual range uses 16 taps.
//!   Above a 4:1 playback ratio, longer kernels with lower cut-offs suppress aliasing down to
//!   8 kHz output at +24 semitones (22.05 source frames per output frame).
//! - Decay: an extra exponential fade after 50 ms (only shortening; lengthening a recording
//!   raises its noise floor). Brightness: a gentle shelf around 2 kHz. Choke: a short
//!   exponential ramp.
//! - Slot limit: each cymbal has 12 playback slots. When all are busy, a new recording takes
//!   the slot with the lowest measured 10 ms RMS at its playback position, scaled by gain and
//!   the current fade. The displaced recording continues through a 5 ms fade in one of three
//!   reserved slots. If these too are busy, incoming recordings that need a slot are dropped.
//! - Hi-hat: the opening crossfades between loose, quarter, half and open recordings; the
//!   pressure of a closed hit between loose, closed and tight, tip and shoulder blend; a closed
//!   or pedal hit chokes the ringing open recordings.
//!
//! Spike round 4, approach A (internal notes).
//!
//! `store` loads the recordings and models once per process, `decoding` reads the embedded files
//! and `player` plays the hi-hat and ride.

mod decoding;
mod player;
mod store;

pub use player::{Controls, Cymbal};
pub use store::*;

/// The rate of the recordings.
pub const SOURCE_RATE: f32 = 44_100.0;

/// A recorded articulation.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Set {
    ClosedTip,
    ClosedShank,
    Tight,
    Loose,
    Quarter,
    Half,
    Open,
    Pedal,
    Bow,
    Bell,
}

impl Set {
    pub const ALL: [Set; 10] = [
        Set::ClosedTip,
        Set::ClosedShank,
        Set::Tight,
        Set::Loose,
        Set::Quarter,
        Set::Half,
        Set::Open,
        Set::Pedal,
        Set::Bow,
        Set::Bell,
    ];

    /// File prefix, recorded layers, the highest layer number of the original library, round
    /// robins.
    pub(super) fn files(self) -> (&'static str, &'static [u8], f32, &'static [u8]) {
        const HAT: &[u8] = &[2, 3];
        match self {
            Set::ClosedTip => ("hh_closed_tip", &[1, 3, 5, 7], 7.0, HAT),
            Set::ClosedShank => ("hh_closed_shank", &[1, 3, 4, 6], 6.0, HAT),
            Set::Tight => ("hh_tight_tip", &[1, 3, 4, 6], 6.0, HAT),
            Set::Loose => ("hh_loose_tip", &[1, 3, 4, 6], 6.0, HAT),
            Set::Quarter => ("hh_quarter_tip", &[1, 3, 4, 6], 6.0, HAT),
            Set::Half => ("hh_half_tip", &[1, 3, 4, 6], 6.0, HAT),
            Set::Open => ("hh_open_tip", &[1, 3, 5, 7], 7.0, HAT),
            Set::Pedal => ("hh_footchik", &[1, 3, 4, 6], 6.0, HAT),
            Set::Bow => ("ride_bow", &[1, 3, 6, 8], 8.0, HAT),
            Set::Bell => ("ride_bell", &[1, 3, 4, 6], 6.0, HAT),
        }
    }

    /// The hi-hat recordings a closed or pedal hit chokes.
    pub fn opened(self) -> bool {
        matches!(self, Set::Loose | Set::Quarter | Set::Half | Set::Open)
    }
}
