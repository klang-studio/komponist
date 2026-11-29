//! **Pixel** (#419): a chiptune synthesizer, an internal instrument. Pixel proposal (internal notes,
//! `proposals/pixel/SPEC.md` §3, §4, §7, §8; decisions in `DECISIONS.md`). The name is [`NAME`],
//! the only place it is written.
//!
//! # Signal flow
//!
//! ```text
//! per voice:  oscillator ─► × volume (4 bit) ─► × attack/release ─┐ (+ a second, detuned
//!                                                                 │  channel with Duo)
//! sum of the voices ─► bits ─► rate ─► chip character ─► low pass ─► volume ─► out
//! ```
//!
//! - **Oscillator** ([`chip`]): a 32-step table (pulse in four widths, the 4-bit triangle, the
//!   drawn wave) or 15-bit LFSR noise (long: 32767 steps, short: a 93-step loop) clocked from a
//!   16-entry period table, so the note picks one of 16 coarse noise pitches. With `smooth` every
//!   step is band-limited (polyBLEP, one sample late), without it the steps alias on purpose.
//! - **Six sequences** ([`sequence`]): volume, arpeggio, pitch (whole semitones, owner
//!   2026-11-29), fine (cents), shape and pulse width; one runner per voice and lane, each with
//!   length, loop, release step, its own tempo (Hz, or a note value synced to the tempo and, while
//!   the transport plays, to its grid) and amount. Steps are counted in samples, so timing is
//!   sample-accurate however the host splits blocks. A finished volume sequence ending on 0 ends
//!   the voice.
//! - **Volume:** `round(step × amount × velocity scale + pressure)` in 0 … 15, then the linear
//!   16-entry gain table [`chip::GAIN`]. Attack and release (linear in dB) run in parallel to the
//!   volume sequence; the release ramp starts at note off, together with the sequence's release
//!   part, and the voice ends when the ramp is done.
//! - **Voices:** Poly (up to 8, the oldest stolen), Mono (last note priority, legato glides and
//!   lets the sequences run) and Chip Arp (one channel cycling through the held notes at its own
//!   rate or note value, up / down / as played; the arpeggio sequence still applies). Glide in
//!   every mode (Poly glides from the last note). Duo adds a second channel per voice, detuned by
//!   ± half the Duo cents and spread by its width. The vibrato steps at 60 Hz (sine, triangle,
//!   square, steps), with delay and fade, per voice (`vib_key`) or free running.
//! - **Chip stage** ([`stage`]): bits (quantiser), rate (sample and hold), the character's fixed
//!   high passes, mixer curve or saturation and low pass, the low pass knob, the volume.
//!
//! # Data, state and presets
//!
//! The device state is the parameter map plus `wave` (32 values) and `seq` (one array per lane)
//! ([`data`], [`state`]). The editors change them through a [`DataHandle`], which hands a whole
//! new table set to the processor without locks or allocation on the audio thread and reads the
//! playing step of every voice and lane (the two crate APIs #420 … #425 build on, see [`data`]).
//! The factory presets ([`presets`]) carry their own wave and steps; „Init“ is the default.

use komponist_i18n::Lang;
use komponist_model::params::layout::{Cell, CellParam, DeviceLayout, Half, Page, WidgetKind};
use komponist_model::params::{ParamId, ParamInfo};

use komponist_device_core::layout::{knob, knob_large, template};
use komponist_device_core::{CatalogSpec, Dsp, Spec, SpecCache};

pub mod chip;
pub mod data;
pub mod engine;
pub mod params;
pub mod presets;
pub mod sequence;
pub mod stage;
pub mod state;

pub use data::{Data, DataHandle, Lane, Template, templates};
pub use engine::{Pixel, display_wave};
pub use params::id;

#[cfg(test)]
mod tests;

/// The device's name in the browser and on the card. The only place it is written.
pub const NAME: &str = "Pixel";

/// The stored id of the device in project files; only [`NAME`] is shown to users.
pub const ID: &str = "pixel";

/// The context placeholder of the sequence switch: the selected lane's key (`vol` …), so
/// `{seq_view}_len` names the selected lane's length. A layout selection, not a parameter.
pub const SEQ_VIEW: &str = "seq_view";

/// Catalog, parameters, layout, presets and DSP for Pixel.
pub static SPEC: Spec = Spec {
    catalog: CatalogSpec {
        id: ID,
        name: NAME,
        name_in: Lang::device_name_pixel,
        description_in: Some(Lang::device_description_pixel),
        role: komponist_model::DeviceRole::Instrument,
        features: &["instrument", "synthesizer", "chiptune"],
        vendor: "komponist",
        sidechain: false,
    },
    params,
    layout,
    presets: presets::presets,
    cache: SpecCache::new(),
};

fn params(t: Lang) -> Vec<ParamInfo> {
    params::params(t)
}

/// A processor with the default parameters and „Init“'s data.
pub fn dsp() -> Box<dyn Dsp> {
    Box::new(Pixel::new())
}

fn half(col: u8, row: u8, cols: u8, half: Half, widget: WidgetKind, id: &str) -> Cell {
    Cell::half(
        col,
        row,
        cols,
        half,
        widget,
        CellParam::Id(ParamId::new(id)),
    )
}

fn seq(col: u8, row: u8, cols: u8, half: Half, widget: WidgetKind, setting: &str) -> Cell {
    Cell::half(
        col,
        row,
        cols,
        half,
        widget,
        template(&format!("{{{SEQ_VIEW}}}_{setting}")),
    )
}

/// The sequence lanes the switch chooses between: context value (the lane's key) and label.
pub fn sequence_choices(t: Lang) -> Vec<(&'static str, &'static str)> {
    Lane::ALL
        .into_iter()
        .zip(params::lane_names(t))
        .map(|(lane, label)| (lane.key(), label))
        .collect()
}

/// Page 1, "Klang" ("Sound"): oscillator, chip stage, pitch and output. Provisional (#421 draws
/// the proposal's pages with the wave and chip graphs).
fn page_sound(t: Lang) -> Page {
    use WidgetKind::{Dropdown, Number, Segment, ToggleButton};
    let cells = vec![
        half(0, 0, 4, Half::Top, Segment, "shape"),
        half(0, 0, 4, Half::Bottom, Segment, "pulse_width"),
        half(0, 1, 2, Half::Top, Segment, "noise_mode"),
        half(2, 1, 2, Half::Top, ToggleButton, "smooth"),
        half(0, 1, 2, Half::Bottom, Dropdown, "chip"),
        knob(0, 2, "bits"),
        knob(1, 2, "rate"),
        knob(2, 2, "lowpass"),
        knob(3, 2, "velocity"),
        knob(4, 0, "attack"),
        knob(5, 0, "release"),
        knob(6, 0, "glide"),
        half(4, 1, 1, Half::Top, Number, "octave"),
        half(5, 1, 1, Half::Top, Number, "semitone"),
        half(6, 1, 1, Half::Top, Number, "fine"),
        half(4, 1, 1, Half::Bottom, Number, "bend"),
        knob_large(4, 2, "volume"),
    ];
    Page {
        name: t.page_pixel_sound().into(),
        cols: 7,
        cells,
        dividers: vec![3],
    }
}

/// Page 2, "Sequenzen" ("Sequences"): the selected sequence's settings and the amounts and modes.
/// Provisional: the step editor comes with #420 / #421.
fn page_sequences(t: Lang) -> Page {
    use WidgetKind::{Dropdown, Number, Segment, ToggleButton};
    let cells = vec![
        Cell::half(
            0,
            0,
            6,
            Half::Top,
            Segment,
            CellParam::Choice {
                key: SEQ_VIEW,
                label: t.label_pixel_sequence(),
                options: sequence_choices(t),
            },
        ),
        seq(6, 0, 1, Half::Top, ToggleButton, "on"),
        seq(7, 0, 1, Half::Top, ToggleButton, "sync"),
        seq(0, 0, 1, Half::Bottom, Number, "len"),
        seq(1, 0, 1, Half::Bottom, Number, "loop_start"),
        seq(2, 0, 1, Half::Bottom, Number, "loop_end"),
        seq(3, 0, 1, Half::Bottom, Number, "release"),
        half(4, 0, 2, Half::Bottom, Dropdown, "arp_mode"),
        half(6, 0, 2, Half::Bottom, Dropdown, "pitch_mode"),
        Cell::span(
            0,
            1,
            1,
            1,
            WidgetKind::Knob,
            template(&format!("{{{SEQ_VIEW}}}_rate")),
        ),
        knob(1, 1, "vol_amount"),
        knob(2, 1, "pitch_amount"),
        knob(3, 1, "fine_amount"),
        half(4, 1, 2, Half::Top, Dropdown, "fine_mode"),
        seq(4, 1, 2, Half::Bottom, Dropdown, "div"),
    ];
    Page {
        name: t.page_pixel_sequences().into(),
        cols: 8,
        cells,
        dividers: vec![3],
    }
}

/// Page 3, "Spiel" ("Play"): voice modes, chip arpeggio, Duo, the wheels and the vibrato.
fn page_play(t: Lang) -> Page {
    use WidgetKind::{Dropdown, Number, ToggleButton};
    let cells = vec![
        half(0, 0, 2, Half::Top, Dropdown, "voice_mode"),
        half(2, 0, 2, Half::Top, Dropdown, "chip_arp_order"),
        half(0, 0, 2, Half::Bottom, Dropdown, "chip_arp_div"),
        half(2, 0, 1, Half::Bottom, Number, "voices"),
        half(3, 0, 1, Half::Bottom, ToggleButton, "legato"),
        knob(0, 1, "chip_arp_rate"),
        knob(1, 1, "duo"),
        knob(2, 1, "duo_width"),
        knob(3, 1, "wheel_vib"),
        knob(0, 2, "press_vib"),
        knob(1, 2, "press_vol"),
        knob(2, 2, "wheel_arp"),
        half(3, 2, 1, Half::Top, ToggleButton, "retrigger"),
        half(3, 2, 1, Half::Bottom, ToggleButton, "chip_arp_sync"),
        half(4, 0, 2, Half::Top, Dropdown, "vib_shape"),
        half(6, 0, 2, Half::Top, Dropdown, "vib_div"),
        half(4, 0, 1, Half::Bottom, ToggleButton, "vib_sync"),
        half(5, 0, 1, Half::Bottom, ToggleButton, "vib_key"),
        knob(4, 1, "vib_depth"),
        knob(5, 1, "vib_rate"),
        knob(6, 1, "vib_delay"),
        knob(7, 1, "vib_fade"),
    ];
    Page {
        name: t.page_pixel_play().into(),
        cols: 8,
        cells,
        dividers: vec![3],
    }
}

fn layout(t: Lang) -> DeviceLayout {
    DeviceLayout {
        pages: vec![page_sound(t), page_sequences(t), page_play(t)],
    }
}
