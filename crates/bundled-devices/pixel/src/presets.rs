//! Pixel's factory presets (Pixel proposal §8): the parameters that differ from the defaults, by
//! model id, plus the preset's own wave and step values. „Init“ is the default instrument (Poly 8,
//! Smooth on, pulse 50 %, the volume sequence a single 15).
//!
//! Preset names are English in every language (`docs/I18N.md` §8); the categories keep their
//! German name as the stable id and are translated for display (`preset-category-*`).

use std::sync::OnceLock;

use komponist_device_core::Preset;

use crate::data::templates::{
    BASS, BELL, DECAY, DROP, ECHO, HOLD, KICK, MAJOR, MINOR, OCTAVE, RISE, SAW, SINE, SNARE, SWEEP,
};
use crate::data::{Data, LANES, WAVE_LEN};

/// A factory preset with its data.
#[derive(Clone, Copy, Debug)]
pub struct PixelPreset {
    /// Name in the menu (English, stored in the state as the loaded preset).
    pub name: &'static str,
    /// Folder in the menu (the German name is the id).
    pub category: &'static str,
    /// The parameters that differ from the defaults: model id, plain value.
    pub changes: &'static [(&'static str, f64)],
    /// The drawn wave.
    pub wave: &'static [u8; WAVE_LEN],
    /// The step values per lane (the first steps; the rest are 0).
    pub seq: [&'static [i8]; LANES],
}

impl PixelPreset {
    /// The preset's data.
    pub fn data(&self) -> Data {
        Data::new(self.wave, self.seq)
    }
}

const NONE: &[i8] = &[];
/// Init's volume sequence: a single 15.
const FULL: &[i8] = &[15];

/// The categories, in menu order.
pub const CATEGORIES: [&str; 7] = [
    "Init",
    "Leads",
    "Bässe",
    "Arpeggien",
    "Schlagzeug",
    "Effekte",
    "Flächen",
];

/// The factory presets, in menu order.
pub static LIST: [PixelPreset; 26] = [
    PixelPreset {
        name: "Init",
        category: "Init",
        changes: &[],
        wave: &SAW,
        seq: [FULL, NONE, NONE, NONE, NONE, NONE],
    },
    // Leads.
    PixelPreset {
        name: "Pulse Lead",
        category: "Leads",
        changes: &[
            ("volume", -6.0),
            ("pulse_width", 1.0),
            ("voice_mode", 1.0),
            ("legato", 1.0),
            ("glide", 0.04),
            ("release", 0.12),
            ("vol_len", 5.0),
            ("vib_depth", 18.0),
            ("vib_delay", 0.25),
            ("vib_fade", 0.3),
        ],
        wave: &SAW,
        seq: [HOLD.values, NONE, NONE, NONE, NONE, NONE],
    },
    PixelPreset {
        name: "Thin Pulse",
        category: "Leads",
        changes: &[
            ("volume", -8.6),
            ("pulse_width", 0.0),
            ("release", 0.1),
            ("vol_len", 7.0),
            ("duo", 6.0),
            ("duo_width", 0.3),
        ],
        wave: &SAW,
        seq: [&[15, 14, 13, 12, 11, 10, 10], NONE, NONE, NONE, NONE, NONE],
    },
    PixelPreset {
        name: "Half Wave",
        category: "Leads",
        changes: &[
            ("volume", -11.4),
            ("release", 0.15),
            ("vol_len", 5.0),
            ("pw_on", 1.0),
            ("pw_len", 6.0),
            ("pw_loop_start", 1.0),
            ("pw_loop_end", 6.0),
            ("pw_rate", 12.0),
        ],
        wave: &SAW,
        seq: [HOLD.values, NONE, NONE, NONE, NONE, SWEEP.values],
    },
    PixelPreset {
        name: "Duo Lead",
        category: "Leads",
        changes: &[
            ("volume", -9.9),
            ("pulse_width", 1.0),
            ("release", 0.2),
            ("vol_len", 5.0),
            ("duo", 14.0),
            ("duo_width", 0.6),
            ("vib_depth", 10.0),
        ],
        wave: &SAW,
        seq: [HOLD.values, NONE, NONE, NONE, NONE, NONE],
    },
    PixelPreset {
        name: "Late Vibrato",
        category: "Leads",
        changes: &[
            ("volume", -7.9),
            ("voice_mode", 1.0),
            ("release", 0.2),
            ("vib_shape", 0.0),
            ("vib_depth", 40.0),
            ("vib_delay", 0.45),
            ("vib_fade", 0.6),
        ],
        wave: &SAW,
        seq: [FULL, NONE, NONE, NONE, NONE, NONE],
    },
    // Basses.
    PixelPreset {
        name: "Triangle Bass",
        category: "Bässe",
        changes: &[
            ("volume", -6.0),
            ("shape", 1.0),
            ("octave", -1.0),
            ("release", 0.05),
            ("vol_len", 5.0),
        ],
        wave: &SAW,
        seq: [HOLD.values, NONE, NONE, NONE, NONE, NONE],
    },
    PixelPreset {
        name: "Pulse Bass",
        category: "Bässe",
        changes: &[
            ("volume", -2.8),
            ("pulse_width", 1.0),
            ("octave", -1.0),
            ("release", 0.05),
            ("vol_len", 31.0),
            ("chip", 1.0),
            ("bits", 4.0),
            ("rate", 16_000.0),
            ("lowpass", 14_000.0),
        ],
        wave: &SAW,
        seq: [DECAY.values, NONE, NONE, NONE, NONE, NONE],
    },
    PixelPreset {
        name: "Custom Bass",
        category: "Bässe",
        changes: &[
            ("volume", -6.0),
            ("shape", 2.0),
            ("octave", -1.0),
            ("release", 0.08),
            ("vol_len", 5.0),
        ],
        wave: &BASS,
        seq: [HOLD.values, NONE, NONE, NONE, NONE, NONE],
    },
    PixelPreset {
        name: "Octave Bass",
        category: "Bässe",
        changes: &[
            ("volume", -11.7),
            ("octave", -1.0),
            ("release", 0.05),
            ("vol_len", 5.0),
            ("arp_on", 1.0),
            ("arp_len", 2.0),
            ("arp_loop_start", 1.0),
            ("arp_loop_end", 2.0),
            ("arp_sync", 1.0),
            ("arp_div", 4.0),
        ],
        wave: &SAW,
        seq: [HOLD.values, OCTAVE.values, NONE, NONE, NONE, NONE],
    },
    // Arpeggios.
    PixelPreset {
        name: "Major Arp",
        category: "Arpeggien",
        changes: &[
            ("volume", -10.7),
            ("pulse_width", 1.0),
            ("release", 0.15),
            ("vol_len", 8.0),
            ("arp_on", 1.0),
            ("arp_len", 3.0),
            ("arp_loop_start", 1.0),
            ("arp_loop_end", 3.0),
            ("arp_rate", 20.0),
        ],
        wave: &SAW,
        seq: [
            &[15, 14, 13, 12, 11, 10, 9, 8],
            MAJOR.values,
            NONE,
            NONE,
            NONE,
            NONE,
        ],
    },
    PixelPreset {
        name: "Minor Arp",
        category: "Arpeggien",
        changes: &[
            ("volume", -10.4),
            ("pulse_width", 1.0),
            ("release", 0.15),
            ("vol_len", 8.0),
            ("arp_on", 1.0),
            ("arp_len", 3.0),
            ("arp_loop_start", 1.0),
            ("arp_loop_end", 3.0),
            ("arp_rate", 20.0),
            ("chip", 2.0),
            ("bits", 4.0),
            ("rate", 8_000.0),
            ("lowpass", 10_000.0),
        ],
        wave: &SAW,
        seq: [
            &[15, 14, 13, 12, 11, 10, 9, 8],
            MINOR.values,
            NONE,
            NONE,
            NONE,
            NONE,
        ],
    },
    PixelPreset {
        name: "Octave Hopper",
        category: "Arpeggien",
        changes: &[
            ("volume", -8.4),
            ("pulse_width", 0.0),
            ("release", 0.1),
            ("vol_len", 5.0),
            ("arp_on", 1.0),
            ("arp_len", 2.0),
            ("arp_loop_start", 1.0),
            ("arp_loop_end", 2.0),
            ("arp_rate", 15.0),
        ],
        wave: &SAW,
        seq: [&[15, 13, 11, 10, 9], OCTAVE.values, NONE, NONE, NONE, NONE],
    },
    PixelPreset {
        name: "Chip Chord",
        category: "Arpeggien",
        changes: &[
            ("volume", -6.0),
            ("voice_mode", 2.0),
            ("chip_arp_rate", 30.0),
            ("release", 0.1),
            ("vol_len", 5.0),
        ],
        wave: &SAW,
        seq: [HOLD.values, NONE, NONE, NONE, NONE, NONE],
    },
    // Drums: a fixed arpeggio note, so they sound the same on every key.
    PixelPreset {
        name: "Kick",
        category: "Schlagzeug",
        changes: &[
            ("volume", -13.7),
            ("vol_len", 11.0),
            ("arp_on", 1.0),
            ("arp_len", 1.0),
            ("arp_mode", 1.0),
            ("pitch_on", 1.0),
            ("pitch_len", 12.0),
            ("pitch_mode", 1.0),
            ("shape_on", 1.0),
            ("shape_len", 2.0),
        ],
        wave: &SAW,
        seq: [
            &[15, 15, 14, 13, 12, 10, 8, 6, 4, 2, 0],
            &[50],
            DROP.values,
            NONE,
            KICK.values,
            NONE,
        ],
    },
    PixelPreset {
        name: "Snare",
        category: "Schlagzeug",
        changes: &[
            ("volume", -16.4),
            ("vol_len", 14.0),
            ("arp_on", 1.0),
            ("arp_len", 1.0),
            ("arp_mode", 1.0),
            ("shape_on", 1.0),
            ("shape_len", 2.0),
        ],
        wave: &SAW,
        seq: [
            &[15, 13, 12, 10, 9, 8, 7, 6, 5, 4, 3, 2, 1, 0],
            &[57],
            NONE,
            NONE,
            SNARE.values,
            NONE,
        ],
    },
    PixelPreset {
        name: "Closed Hat",
        category: "Schlagzeug",
        changes: &[
            ("volume", -3.6),
            ("shape", 3.0),
            ("vol_len", 7.0),
            ("arp_on", 1.0),
            ("arp_len", 1.0),
            ("arp_mode", 1.0),
        ],
        wave: &SAW,
        seq: [&[12, 9, 6, 4, 2, 1, 0], &[100], NONE, NONE, NONE, NONE],
    },
    PixelPreset {
        name: "Open Hat",
        category: "Schlagzeug",
        changes: &[
            ("volume", -6.0),
            ("shape", 3.0),
            ("vol_len", 20.0),
            ("arp_on", 1.0),
            ("arp_len", 1.0),
            ("arp_mode", 1.0),
        ],
        wave: &SAW,
        seq: [
            &[
                12, 11, 10, 10, 9, 8, 8, 7, 6, 6, 5, 4, 4, 3, 3, 2, 2, 1, 1, 0,
            ],
            &[96],
            NONE,
            NONE,
            NONE,
            NONE,
        ],
    },
    PixelPreset {
        name: "Tom",
        category: "Schlagzeug",
        changes: &[
            ("volume", -6.0),
            ("shape", 1.0),
            ("vol_len", 12.0),
            ("pitch_on", 1.0),
            ("pitch_len", 8.0),
            ("pitch_mode", 1.0),
        ],
        wave: &SAW,
        seq: [
            &[15, 14, 13, 11, 9, 7, 5, 4, 3, 2, 1, 0],
            NONE,
            &[0, -1, -1, -1, -1, -1, -1, -1],
            NONE,
            NONE,
            NONE,
        ],
    },
    // Effects.
    PixelPreset {
        name: "Coin",
        category: "Effekte",
        changes: &[
            ("volume", -11.8),
            ("pulse_width", 1.0),
            ("vol_len", 20.0),
            ("arp_on", 1.0),
            ("arp_len", 2.0),
            ("arp_rate", 12.0),
        ],
        wave: &SAW,
        seq: [
            &[
                15, 15, 15, 15, 15, 14, 13, 12, 11, 10, 9, 8, 7, 6, 5, 4, 3, 2, 1, 0,
            ],
            &[0, 12],
            NONE,
            NONE,
            NONE,
            NONE,
        ],
    },
    PixelPreset {
        name: "Jump",
        category: "Effekte",
        changes: &[
            ("volume", -10.8),
            ("pulse_width", 1.0),
            ("vol_len", 16.0),
            ("pitch_on", 1.0),
            ("pitch_len", 12.0),
            ("pitch_mode", 1.0),
        ],
        wave: &SAW,
        seq: [
            &[15, 14, 13, 12, 11, 10, 9, 8, 7, 6, 5, 4, 3, 2, 1, 0],
            NONE,
            RISE.values,
            NONE,
            NONE,
            NONE,
        ],
    },
    PixelPreset {
        name: "Laser",
        category: "Effekte",
        changes: &[
            ("volume", -9.3),
            ("pulse_width", 0.0),
            ("octave", 1.0),
            ("vol_len", 16.0),
            ("pitch_on", 1.0),
            ("pitch_len", 12.0),
            ("pitch_mode", 1.0),
        ],
        wave: &SAW,
        seq: [
            &[15, 14, 13, 12, 11, 10, 9, 8, 7, 6, 5, 4, 3, 2, 1, 0],
            NONE,
            DROP.values,
            NONE,
            NONE,
            NONE,
        ],
    },
    PixelPreset {
        name: "1-Up",
        category: "Effekte",
        changes: &[
            ("volume", -14.1),
            ("release", 0.1),
            ("arp_on", 1.0),
            ("arp_len", 6.0),
            ("arp_rate", 10.0),
        ],
        wave: &SAW,
        seq: [FULL, &[0, 3, 12, 8, 10, 15], NONE, NONE, NONE, NONE],
    },
    PixelPreset {
        name: "Explosion",
        category: "Effekte",
        changes: &[
            ("volume", -20.0),
            ("shape", 3.0),
            ("vol_len", 31.0),
            ("vol_rate", 30.0),
            ("arp_on", 1.0),
            ("arp_len", 1.0),
            ("arp_mode", 1.0),
            ("pitch_on", 1.0),
            ("pitch_len", 16.0),
            ("pitch_mode", 1.0),
            ("pitch_rate", 15.0),
        ],
        wave: &SAW,
        seq: [
            DECAY.values,
            &[56],
            &[
                0, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
            ],
            NONE,
            NONE,
            NONE,
        ],
    },
    // Pads.
    PixelPreset {
        name: "Duo Pad",
        category: "Flächen",
        changes: &[
            ("volume", -8.7),
            ("shape", 2.0),
            ("attack", 0.4),
            ("release", 1.2),
            ("duo", 18.0),
            ("duo_width", 0.8),
            ("vib_depth", 8.0),
        ],
        wave: &SINE,
        seq: [FULL, NONE, NONE, NONE, NONE, NONE],
    },
    PixelPreset {
        name: "Echo Bell",
        category: "Flächen",
        changes: &[
            ("volume", -9.2),
            ("shape", 2.0),
            ("release", 1.5),
            ("vol_len", 21.0),
            ("vol_release", 5.0),
            ("vol_rate", 30.0),
        ],
        wave: &BELL,
        seq: [ECHO.values, NONE, NONE, NONE, NONE, NONE],
    },
];

/// The presets as the device core lists them (name, category, parameter changes), in menu order.
pub fn presets() -> &'static [Preset] {
    static PRESETS: OnceLock<Vec<Preset>> = OnceLock::new();
    PRESETS.get_or_init(|| {
        LIST.iter()
            .map(|preset| Preset {
                name: preset.name,
                category: Some(preset.category),
                changes: preset.changes,
            })
            .collect()
    })
}

/// The data of preset `index`.
pub fn preset_data(index: usize) -> Option<Data> {
    LIST.get(index).map(PixelPreset::data)
}
