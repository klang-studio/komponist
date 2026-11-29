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
use komponist_model::params::layout::{
    Cell, CellParam, DeviceLayout, GraphBinding, GraphConfig, Half, Page, WidgetKind,
};
use komponist_model::params::{ParamId, ParamInfo};

use komponist_device_core::layout::{knob, knob_large, template};
use komponist_device_core::{CatalogSpec, Dsp, Spec, SpecCache};

pub mod actions;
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

/// A cell bound to setting `setting` of the lane the sequence switch shows (`{seq_view}_len`).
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

/// A cell bound to `{lane}_{suffix}` for the lanes that have it, empty and dimmed for the others
/// (amount and mode).
fn per_lane(col: u8, row: u8, cols: u8, half: Half, widget: WidgetKind, suffix: &str) -> Cell {
    let ids = Lane::ALL
        .into_iter()
        .map(|lane| {
            let id = format!("{}_{suffix}", lane.key());
            let exists = params::KEYS.contains(&id.as_str());
            (lane.key(), exists.then(|| ParamId::new(id)))
        })
        .collect();
    Cell::half(
        col,
        row,
        cols,
        half,
        widget,
        CellParam::PerOption {
            follows: SEQ_VIEW,
            ids,
        },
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

/// The CLAP plain value of parameter `key` at plain value `plain` (an enum's index stays).
fn clap_value(key: &str, plain: f64) -> f64 {
    let info = SPEC
        .params()
        .iter()
        .find(|info| info.id.as_str() == key)
        .expect("a Pixel parameter");
    komponist_device_core::pinned_clap_state::to_clap(info, plain)
}

/// `cell`, used only while the oscillator shape is `shape` (pulse width, noise mode, the wave
/// template).
fn for_shape(cell: Cell, shape: usize) -> Cell {
    cell.enabled_when(ParamId::new("shape"), shape as f64, shape as f64)
}

/// The key of the wave template menu on the sound page.
pub const WAVE_TEMPLATES: &str = "wave_template";
/// The key of the sequence template menu on the sequence page.
pub const SEQUENCE_TEMPLATES: &str = "sequence_template";
/// The device-data key of the drawn wave; the step values are `seq.{lane}`.
pub const WAVE_ARRAY: &str = "wave";

/// The device-data key of `lane`'s step values.
pub fn sequence_array(lane: Lane) -> String {
    format!("seq.{}", lane.key())
}

/// Page 1, "Klang" ("Sound"), 10 columns (Pixel proposal §5.1): the wave and the shape with its
/// pulse width, noise mode and wave template; the chip stage; pitch, attack and release, output.
fn page_sound(t: Lang) -> Page {
    use WidgetKind::{ActionMenu, Dropdown, Number, Segment, ToggleButton};
    let wave = GraphBinding::new(GraphConfig::SampleGrid)
        .data("values", WAVE_ARRAY)
        .actions(WAVE_TEMPLATES);
    let chip = GraphBinding::new(GraphConfig::Quantize)
        .bind("bits", "bits")
        .bind("rate", "rate");
    let cells = vec![
        Cell::graph_half(0, 0, 4, 1, wave),
        half(0, 1, 4, Half::Bottom, Segment, "shape"),
        for_shape(
            half(0, 2, 4, Half::Top, Segment, "pulse_width"),
            params::shape::PULSE,
        ),
        for_shape(
            half(0, 2, 2, Half::Bottom, Segment, "noise_mode"),
            params::shape::NOISE,
        ),
        for_shape(
            Cell::half(
                2,
                2,
                2,
                Half::Bottom,
                ActionMenu,
                CellParam::Actions {
                    key: WAVE_TEMPLATES,
                    label: t.label_pixel_template(),
                    follows: None,
                    lists: vec![actions::wave_menu(t)],
                },
            ),
            params::shape::CUSTOM,
        ),
        Cell::graph_half(4, 0, 3, 1, chip),
        half(4, 1, 2, Half::Bottom, Dropdown, "chip"),
        half(6, 1, 1, Half::Bottom, ToggleButton, "smooth"),
        knob(4, 2, "bits"),
        knob(5, 2, "rate"),
        knob(6, 2, "lowpass"),
        half(7, 0, 1, Half::Top, Number, "octave"),
        half(8, 0, 1, Half::Top, Number, "semitone"),
        half(9, 0, 1, Half::Top, Number, "fine"),
        half(7, 0, 1, Half::Bottom, Number, "bend"),
        knob(7, 1, "attack"),
        knob(8, 1, "release"),
        knob(9, 1, "glide"),
        knob_large(7, 2, "volume"),
        knob(9, 2, "velocity"),
    ];
    Page {
        name: t.page_pixel_sound().into(),
        cols: 10,
        cells,
        dividers: vec![3, 6],
    }
}

/// Page 2, "Sequenzen" ("Sequences"), 10 columns (§5.2): the step editor of the lane the switch
/// shows, its amount, and the lane's settings, mode and templates beside it.
fn page_sequences(t: Lang) -> Page {
    use WidgetKind::{ActionMenu, Dropdown, Number, Segment, ToggleButton};
    let setting = |name: &str| format!("{{{SEQ_VIEW}}}_{name}");
    // Only the arpeggio's mode changes how its values read (offset or a fixed note); the pitch
    // and fine modes change the sound, not the display.
    let steps = GraphBinding::new(GraphConfig::Steps)
        .bind("on", setting("on"))
        .bind("len", setting("len"))
        .bind("loop_start", setting("loop_start"))
        .bind("loop_end", setting("loop_end"))
        .bind("release", setting("release"))
        .bind("mode", "arp_mode")
        .data("values", format!("seq.{{{SEQ_VIEW}}}"))
        .actions(SEQUENCE_TEMPLATES);
    let lists = Lane::ALL
        .into_iter()
        .map(|lane| actions::sequence_menu(t, lane))
        .collect();
    let cells = vec![
        Cell::graph_half(0, 0, 8, 2, steps),
        Cell::half(
            0,
            2,
            7,
            Half::Bottom,
            Segment,
            CellParam::Choice {
                key: SEQ_VIEW,
                label: t.label_pixel_sequence(),
                options: sequence_choices(t),
            },
        ),
        per_lane(7, 2, 1, Half::Bottom, Number, "amount"),
        seq(8, 0, 2, Half::Top, ToggleButton, "on"),
        seq(8, 0, 1, Half::Bottom, Number, "len"),
        seq(9, 0, 1, Half::Bottom, Number, "release"),
        seq(8, 1, 1, Half::Top, Number, "loop_start"),
        seq(9, 1, 1, Half::Top, Number, "loop_end"),
        seq(8, 1, 1, Half::Bottom, Number, "rate"),
        seq(9, 1, 1, Half::Bottom, ToggleButton, "sync"),
        per_lane(8, 2, 2, Half::Top, Dropdown, "mode"),
        Cell::half(
            8,
            2,
            2,
            Half::Bottom,
            ActionMenu,
            CellParam::Actions {
                key: SEQUENCE_TEMPLATES,
                label: t.label_pixel_template(),
                follows: Some(SEQ_VIEW),
                lists,
            },
        ),
    ];
    Page {
        name: t.page_pixel_sequences().into(),
        cols: 10,
        cells,
        dividers: vec![7],
    }
}

/// Page 3, "Spiel" ("Play"), 8 columns (§5.3): voice modes, chip arpeggio, Duo and the wheels;
/// the vibrato.
fn page_play(t: Lang) -> Page {
    use WidgetKind::{Dropdown, Number, ToggleButton};
    let vibrato = GraphBinding::new(GraphConfig::LfoShape)
        .bind("shape", "vib_shape")
        .bind("delay", "vib_delay")
        .bind("fade", "vib_fade");
    // Breite only acts with a second channel: from the first Duo step shown above „aus“.
    let duo_on = clap_value("duo", 0.5);
    let poly = params::voice_mode::POLY as f64;
    let cells = vec![
        half(0, 0, 2, Half::Top, Dropdown, "voice_mode"),
        half(2, 0, 2, Half::Top, Dropdown, "chip_arp_order"),
        half(0, 0, 1, Half::Bottom, Number, "voices").enabled_when(
            ParamId::new("voice_mode"),
            poly,
            poly,
        ),
        half(1, 0, 1, Half::Bottom, ToggleButton, "legato"),
        half(2, 0, 2, Half::Bottom, ToggleButton, "retrigger"),
        knob(0, 1, "chip_arp_rate"),
        knob(1, 1, "duo"),
        knob(2, 1, "duo_width").enabled_when(ParamId::new("duo"), duo_on, 1.0),
        knob(3, 1, "wheel_vib"),
        knob(0, 2, "press_vib"),
        knob(1, 2, "press_vol"),
        knob(2, 2, "wheel_arp"),
        half(3, 2, 1, Half::Top, ToggleButton, "chip_arp_sync"),
        Cell::graph_half(4, 0, 4, 1, vibrato),
        half(4, 1, 2, Half::Bottom, Dropdown, "vib_shape"),
        half(6, 1, 1, Half::Bottom, ToggleButton, "vib_sync"),
        half(7, 1, 1, Half::Bottom, ToggleButton, "vib_key"),
        knob(4, 2, "vib_depth"),
        knob(5, 2, "vib_rate"),
        knob(6, 2, "vib_delay"),
        knob(7, 2, "vib_fade"),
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
