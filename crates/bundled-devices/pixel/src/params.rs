//! Pixel's parameters: wire ids, ranges, defaults and texts (Pixel proposal §4, internal notes).
//!
//! The wire id is the index in [`params`]; [`id`] names every index. Plain values follow the
//! model: Hz, seconds, cents, semitones, a choice's index, **fractions** for everything shown as
//! percent (0.5 = 50 %). The six sequences (`vol`, `arp`, `pitch`, `fine`, `shape`, `pw`) have
//! the same eight settings each, in one block per lane ([`lane_base`], [`lane`]); their step values
//! are device data ([`crate::data`]), not parameters. The sequence switch of the layout is a
//! context selection ([`crate::SEQ_VIEW`]), not a parameter.

use komponist_i18n::Lang;
use komponist_model::format::MINUS;
use komponist_model::params::{ParamInfo, ParamKind, Scale, Unit};

use crate::data::Lane;

/// Declares the wire ids in order (`id::SHAPE` …) and the list of their keys.
macro_rules! ids {
    ($($name:ident = $key:literal,)*) => {
        /// The model id (key) of every wire id, in order.
        pub const KEYS: &[&str] = &[$($key),*];
        /// The wire ids.
        pub mod id {
            ids!(@consts 0usize; $($name,)*);
        }
    };
    (@consts $n:expr; $name:ident, $($rest:ident,)*) => {
        #[allow(missing_docs)]
        pub const $name: usize = $n;
        ids!(@consts $n + 1; $($rest,)*);
    };
    (@consts $n:expr;) => {};
}

ids! {
    SHAPE = "shape",
    PULSE_WIDTH = "pulse_width",
    NOISE_MODE = "noise_mode",
    CHIP = "chip",
    SMOOTH = "smooth",
    BITS = "bits",
    RATE = "rate",
    LOWPASS = "lowpass",
    OCTAVE = "octave",
    SEMITONE = "semitone",
    FINE = "fine",
    BEND = "bend",
    VELOCITY = "velocity",
    GLIDE = "glide",
    ATTACK = "attack",
    RELEASE = "release",
    VOLUME = "volume",
    VOL_ON = "vol_on",
    VOL_LEN = "vol_len",
    VOL_LOOP_START = "vol_loop_start",
    VOL_LOOP_END = "vol_loop_end",
    VOL_RELEASE = "vol_release",
    VOL_RATE = "vol_rate",
    VOL_SYNC = "vol_sync",
    VOL_DIV = "vol_div",
    ARP_ON = "arp_on",
    ARP_LEN = "arp_len",
    ARP_LOOP_START = "arp_loop_start",
    ARP_LOOP_END = "arp_loop_end",
    ARP_RELEASE = "arp_release",
    ARP_RATE = "arp_rate",
    ARP_SYNC = "arp_sync",
    ARP_DIV = "arp_div",
    PITCH_ON = "pitch_on",
    PITCH_LEN = "pitch_len",
    PITCH_LOOP_START = "pitch_loop_start",
    PITCH_LOOP_END = "pitch_loop_end",
    PITCH_RELEASE = "pitch_release",
    PITCH_RATE = "pitch_rate",
    PITCH_SYNC = "pitch_sync",
    PITCH_DIV = "pitch_div",
    FINE_ON = "fine_on",
    FINE_LEN = "fine_len",
    FINE_LOOP_START = "fine_loop_start",
    FINE_LOOP_END = "fine_loop_end",
    FINE_RELEASE = "fine_release",
    FINE_RATE = "fine_rate",
    FINE_SYNC = "fine_sync",
    FINE_DIV = "fine_div",
    SHAPE_ON = "shape_on",
    SHAPE_LEN = "shape_len",
    SHAPE_LOOP_START = "shape_loop_start",
    SHAPE_LOOP_END = "shape_loop_end",
    SHAPE_RELEASE = "shape_release",
    SHAPE_RATE = "shape_rate",
    SHAPE_SYNC = "shape_sync",
    SHAPE_DIV = "shape_div",
    PW_ON = "pw_on",
    PW_LEN = "pw_len",
    PW_LOOP_START = "pw_loop_start",
    PW_LOOP_END = "pw_loop_end",
    PW_RELEASE = "pw_release",
    PW_RATE = "pw_rate",
    PW_SYNC = "pw_sync",
    PW_DIV = "pw_div",
    VOL_AMOUNT = "vol_amount",
    PITCH_AMOUNT = "pitch_amount",
    FINE_AMOUNT = "fine_amount",
    ARP_MODE = "arp_mode",
    PITCH_MODE = "pitch_mode",
    FINE_MODE = "fine_mode",
    VOICE_MODE = "voice_mode",
    VOICES = "voices",
    LEGATO = "legato",
    RETRIGGER = "retrigger",
    CHIP_ARP_ORDER = "chip_arp_order",
    CHIP_ARP_RATE = "chip_arp_rate",
    CHIP_ARP_SYNC = "chip_arp_sync",
    CHIP_ARP_DIV = "chip_arp_div",
    DUO = "duo",
    DUO_WIDTH = "duo_width",
    WHEEL_VIB = "wheel_vib",
    PRESS_VIB = "press_vib",
    PRESS_VOL = "press_vol",
    WHEEL_ARP = "wheel_arp",
    VIB_SHAPE = "vib_shape",
    VIB_DEPTH = "vib_depth",
    VIB_RATE = "vib_rate",
    VIB_SYNC = "vib_sync",
    VIB_DIV = "vib_div",
    VIB_KEY = "vib_key",
    VIB_DELAY = "vib_delay",
    VIB_FADE = "vib_fade",
}

/// How many parameters there are.
pub const COUNT: usize = KEYS.len();

/// The settings of one sequence lane, as offsets from [`lane_base`].
pub mod lane {
    /// On.
    pub const ON: usize = 0;
    /// Length 1 … 64.
    pub const LEN: usize = 1;
    /// Loop start, 0 = no loop, else the 1-based step.
    pub const LOOP_START: usize = 2;
    /// Loop end, 0 = no loop, else the 1-based step.
    pub const LOOP_END: usize = 3;
    /// Release step, 0 = none, else the 1-based step.
    pub const RELEASE: usize = 4;
    /// Steps per second when not synced.
    pub const RATE: usize = 5;
    /// Synced to the tempo.
    pub const SYNC: usize = 6;
    /// The note value of a step when synced ([`super::SEQ_DIVS`]).
    pub const DIV: usize = 7;
    /// Settings per lane.
    pub const COUNT: usize = 8;
    /// The key suffixes, in offset order.
    pub const SUFFIXES: [&str; COUNT] = [
        "on",
        "len",
        "loop_start",
        "loop_end",
        "release",
        "rate",
        "sync",
        "div",
    ];
}

/// The wire id of the first setting of sequence lane `lane` (index in [`Lane::ALL`]).
pub const fn lane_base(lane: usize) -> usize {
    id::VOL_ON + lane::COUNT * lane
}

/// The model id of setting `offset` ([`lane`]) of `lane`: `{lane}_{setting}` (`arp_len`). The
/// chip arpeggio of the voices has its own `chip_arp_…` parameters, so `arp_rate` is the arpeggio
/// sequence's tempo.
pub fn lane_key(lane: Lane, offset: usize) -> String {
    format!("{}_{}", lane.key(), lane::SUFFIXES[offset])
}

/// The lowest glide, attack and vibrato times: 1 ms, which counts as 0 (shown as "aus" or "0 ms").
pub const OFF_S: f64 = 0.001;

/// The note values of a synced sequence step: label (notation, the same in every language) and
/// length in quarter notes.
pub const SEQ_DIVS: [(&str, f64); 10] = [
    ("1/4", 1.0),
    ("1/4T", 2.0 / 3.0),
    ("1/8", 0.5),
    ("1/8T", 1.0 / 3.0),
    ("1/16", 0.25),
    ("1/16T", 1.0 / 6.0),
    ("1/32", 0.125),
    ("1/32T", 1.0 / 12.0),
    ("1/64", 0.0625),
    ("1/64T", 1.0 / 24.0),
];

/// The default note value of a sequence step: 1/16.
pub const SEQ_DIV_DEFAULT: usize = 4;

/// The note values of the synced chip arpeggio.
pub const ARP_DIVS: [(&str, f64); 8] = [
    ("1/8", 0.5),
    ("1/8T", 1.0 / 3.0),
    ("1/16", 0.25),
    ("1/16T", 1.0 / 6.0),
    ("1/32", 0.125),
    ("1/32T", 1.0 / 12.0),
    ("1/64", 0.0625),
    ("1/64T", 1.0 / 24.0),
];

/// The default note value of the chip arpeggio: 1/32.
pub const ARP_DIV_DEFAULT: usize = 4;

/// The note values of a synced vibrato cycle.
pub const VIB_DIVS: [(&str, f64); 6] = [
    ("1/1", 4.0),
    ("1/2", 2.0),
    ("1/4", 1.0),
    ("1/8", 0.5),
    ("1/16", 0.25),
    ("1/32", 0.125),
];

/// The default note value of a vibrato cycle: 1/8.
pub const VIB_DIV_DEFAULT: usize = 3;

/// The pulse widths of `pulse_width` and the pulse-width sequence, in eighths of the period
/// (12.5, 25, 50, 75 %).
pub const PULSE_EIGHTHS: [usize; 4] = [1, 2, 4, 6];

/// `shape`: the oscillator's shapes.
pub mod shape {
    /// Pulse.
    pub const PULSE: usize = 0;
    /// 4-bit triangle.
    pub const TRIANGLE: usize = 1;
    /// The drawn wave.
    pub const CUSTOM: usize = 2;
    /// LFSR noise ([`super::id::NOISE_MODE`] picks long or short).
    pub const NOISE: usize = 3;
}

/// `chip`: the characters of the chip stage.
pub mod chip {
    /// Clean: DC block only.
    pub const CLEAN: usize = 0;
    /// Console: two high passes, a nonlinear mixer and a low pass.
    pub const CONSOLE: usize = 1;
    /// Handheld: a high pass, a hiss floor and a low pass.
    pub const HANDHELD: usize = 2;
    /// Home computer: mild saturation and a low pass.
    pub const HOME: usize = 3;
}

/// `voice_mode`.
pub mod voice_mode {
    /// A channel per note.
    pub const POLY: usize = 0;
    /// One channel, last note priority.
    pub const MONO: usize = 1;
    /// One channel cycling through the held notes.
    pub const CHIP_ARP: usize = 2;
}

/// `arp_order`.
pub mod order {
    /// Lowest note first.
    pub const UP: usize = 0;
    /// Highest note first.
    pub const DOWN: usize = 1;
    /// In the order the keys went down.
    pub const PLAYED: usize = 2;
}

/// `vib_shape`.
pub mod vib_shape {
    /// Sine.
    pub const SINE: usize = 0;
    /// Triangle.
    pub const TRIANGLE: usize = 1;
    /// Square.
    pub const SQUARE: usize = 2;
    /// A triangle in eight steps.
    pub const STEPS: usize = 3;
}

/// What a chip character sets when it is chosen (bits, rate in Hz, low pass in Hz, smooth): the
/// knobs move freely afterwards. Applying them on a selection is the editor's job (Pixel proposal
/// §3.5); the factory presets set them themselves.
pub const CHIP_SETTINGS: [(f64, f64, f64, bool); 4] = [
    (16.0, 48_000.0, 20_000.0, true),
    (4.0, 16_000.0, 14_000.0, true),
    (4.0, 8_000.0, 10_000.0, true),
    (8.0, 22_000.0, 12_000.0, false),
];

/// A choice of `list`.
fn names<S: AsRef<str>>(list: &[S]) -> ParamKind {
    ParamKind::Enum(list.iter().map(|s| s.as_ref().to_owned()).collect())
}

/// A parameter shown in percent, a fraction from `min` to `max`.
fn percent(key: &str, name: &str, min: f64, max: f64, default: f64) -> ParamInfo {
    ParamInfo::new(key, name, ParamKind::lin(min, max), default).unit(Unit::Percent)
}

/// A whole number with its sign (U+2212 for the minus) and a suffix.
fn whole(v: f64, suffix: &str) -> String {
    let r = v.round();
    if r < 0.0 {
        format!("{MINUS}{} {suffix}", -r)
    } else {
        format!("{r} {suffix}")
    }
}

fn cents_text(v: f64) -> String {
    whole(v, "ct")
}

fn semitones_text(v: f64) -> String {
    whole(v, "st")
}

/// Octave offsets: "−1 Okt." in German, "−1 oct" in English.
fn octaves_text(t: Lang) -> impl Fn(f64) -> String + Send + Sync + 'static {
    let unit = t.value_unit_octave();
    move |v| whole(v, unit)
}

/// A time in seconds; the lowest value reads `lowest` ("aus" or "0 ms").
fn seconds_from(lowest: String, max: f64) -> impl Fn(f64) -> String + Send + Sync + 'static {
    move |v| {
        if v <= OFF_S * 1.05 {
            return lowest.clone();
        }
        ParamInfo::new("", "", ParamKind::scaled(OFF_S, max, Scale::Log), v)
            .unit(Unit::S)
            .format(v)
    }
}

/// A time from [`OFF_S`] (counted as 0) to `max` seconds, log scale.
fn time(key: &str, name: &str, max: f64, default: f64, lowest: String) -> ParamInfo {
    ParamInfo::new(
        key,
        name,
        ParamKind::scaled(OFF_S, max, Scale::Log),
        default,
    )
    .unit(Unit::S)
    .formatted(seconds_from(lowest, max))
}

/// A rate: one place under 10 Hz, whole above.
fn rate_text(v: f64) -> String {
    if v < 10.0 {
        format!("{v:.1} Hz")
    } else {
        format!("{} Hz", v.round())
    }
}

/// A step number with "keine" / "none" for 0.
fn step_text(t: Lang) -> impl Fn(f64) -> String + Send + Sync + 'static {
    let none = t.value_none();
    move |v| {
        if v < 0.5 {
            none.to_owned()
        } else {
            format!("{}", v.round())
        }
    }
}

/// The oscillator's shapes in `t`, in the order of [`shape`].
pub fn shape_names(t: Lang) -> [&'static str; 4] {
    [
        t.choice_pixel_shape_pulse(),
        t.choice_pixel_shape_triangle(),
        t.choice_pixel_shape_custom(),
        t.choice_pixel_shape_noise(),
    ]
}

/// The pulse widths in `t` ("12.5 %" in German, "12.5%" in English).
pub fn pulse_width_names(t: Lang) -> [String; 4] {
    let percent = t.value_percent();
    ["12.5", "25", "50", "75"].map(|v| format!("{v}{percent}"))
}

/// The sequence lanes' short names in `t`, in the order of [`Lane::ALL`] (the sequence switch).
pub fn lane_names(t: Lang) -> [&'static str; 6] {
    [
        t.choice_pixel_seq_vol(),
        t.choice_pixel_seq_arp(),
        t.choice_pixel_seq_pitch(),
        t.choice_pixel_seq_fine(),
        t.choice_pixel_seq_shape(),
        t.choice_pixel_seq_pw(),
    ]
}

fn lane_params(t: Lang, lane: Lane) -> Vec<ParamInfo> {
    let key = |offset: usize| lane_key(lane, offset);
    let len_default = if lane == Lane::Vol { 1.0 } else { 16.0 };
    let step = |offset: usize, name: &str| {
        ParamInfo::new(
            key(offset).as_str(),
            name,
            ParamKind::Int { min: 0, max: 64 },
            0.0,
        )
        .formatted(step_text(t))
    };
    vec![
        ParamInfo::new(
            key(lane::ON).as_str(),
            t.param_pixel_seq_on(),
            ParamKind::Bool,
            if lane == Lane::Vol { 1.0 } else { 0.0 },
        ),
        ParamInfo::new(
            key(lane::LEN).as_str(),
            t.param_pixel_seq_length(),
            ParamKind::Int { min: 1, max: 64 },
            len_default,
        ),
        step(lane::LOOP_START, t.param_pixel_seq_loop()),
        step(lane::LOOP_END, t.param_pixel_seq_loop_end()),
        step(lane::RELEASE, t.param_pixel_seq_release()),
        ParamInfo::new(
            key(lane::RATE).as_str(),
            t.param_pixel_seq_tempo(),
            ParamKind::Int { min: 1, max: 240 },
            60.0,
        )
        .formatted(|v| format!("{} Hz", v.round())),
        ParamInfo::new(
            key(lane::SYNC).as_str(),
            t.param_sync(),
            ParamKind::Bool,
            0.0,
        ),
        ParamInfo::new(
            key(lane::DIV).as_str(),
            t.param_pixel_div(),
            names(&SEQ_DIVS.map(|(label, _)| label)),
            SEQ_DIV_DEFAULT as f64,
        ),
    ]
}

/// The parameters; the index is the wire id ([`id`]).
pub fn params(t: Lang) -> Vec<ParamInfo> {
    let off = t.value_off_lower().to_owned();
    let zero = "0 ms".to_owned();
    let mut p = vec![
        ParamInfo::new("shape", t.param_pixel_shape(), names(&shape_names(t)), 0.0),
        ParamInfo::new(
            "pulse_width",
            t.param_pixel_pulse_width(),
            names(&pulse_width_names(t)),
            2.0,
        ),
        ParamInfo::new(
            "noise_mode",
            t.param_pixel_noise(),
            names(&[t.choice_pixel_noise_long(), t.choice_pixel_noise_short()]),
            0.0,
        ),
        ParamInfo::new(
            "chip",
            t.param_pixel_chip(),
            names(&[
                t.choice_pixel_chip_clean(),
                t.choice_pixel_chip_console(),
                t.choice_pixel_chip_handheld(),
                t.choice_pixel_chip_home(),
            ]),
            0.0,
        ),
        ParamInfo::new("smooth", t.param_pixel_smooth(), ParamKind::Bool, 1.0),
        ParamInfo::new(
            "bits",
            t.param_pixel_bits(),
            ParamKind::Int { min: 2, max: 16 },
            16.0,
        ),
        ParamInfo::new(
            "rate",
            t.param_rate(),
            ParamKind::scaled(1_000.0, 48_000.0, Scale::Log),
            48_000.0,
        )
        .unit(Unit::Hz)
        .flags(true, true),
        ParamInfo::new(
            "lowpass",
            t.param_pixel_lowpass(),
            ParamKind::scaled(200.0, 20_000.0, Scale::Log),
            20_000.0,
        )
        .unit(Unit::Hz)
        .flags(true, true),
        ParamInfo::new(
            "octave",
            t.param_pixel_octave(),
            ParamKind::Int { min: -3, max: 3 },
            0.0,
        )
        .formatted(octaves_text(t)),
        ParamInfo::new(
            "semitone",
            t.param_pixel_semitone(),
            ParamKind::Int { min: -12, max: 12 },
            0.0,
        )
        .formatted(semitones_text),
        ParamInfo::new(
            "fine",
            t.param_pixel_fine(),
            ParamKind::lin(-100.0, 100.0),
            0.0,
        )
        .unit(Unit::Cents)
        .formatted(cents_text)
        .flags(true, true),
        ParamInfo::new(
            "bend",
            t.param_bend(),
            ParamKind::Int { min: 0, max: 24 },
            2.0,
        )
        .formatted(semitones_text),
        percent("velocity", t.param_velocity(), 0.0, 1.0, 0.5),
        time("glide", t.param_glide(), 2.0, OFF_S, off.clone()),
        time("attack", t.param_attack(), 2.0, OFF_S, zero.clone()),
        time("release", t.param_release(), 5.0, 0.005, zero.clone()),
        ParamInfo::new(
            "volume",
            t.param_volume(),
            ParamKind::scaled(-60.0, 6.0, Scale::Db),
            -14.0,
        )
        .unit(Unit::Db)
        .flags(true, true),
    ];
    for lane in Lane::ALL {
        p.extend(lane_params(t, lane));
    }
    let offset_names = |second: &'static str| names(&[t.choice_pixel_mode_offset(), second]);
    p.extend([
        percent("vol_amount", t.param_pixel_amount(), 0.0, 1.0, 1.0),
        percent("pitch_amount", t.param_pixel_amount(), 0.0, 2.0, 1.0),
        percent("fine_amount", t.param_pixel_amount(), 0.0, 2.0, 1.0),
        ParamInfo::new(
            "arp_mode",
            t.param_mode(),
            offset_names(t.choice_pixel_mode_fixed()),
            0.0,
        ),
        ParamInfo::new(
            "pitch_mode",
            t.param_mode(),
            offset_names(t.choice_pixel_mode_cumulative()),
            0.0,
        ),
        ParamInfo::new(
            "fine_mode",
            t.param_mode(),
            offset_names(t.choice_pixel_mode_cumulative()),
            0.0,
        ),
        ParamInfo::new(
            "voice_mode",
            t.param_mode(),
            names(&[
                t.choice_pixel_voice_poly(),
                t.choice_pixel_voice_mono(),
                t.choice_pixel_voice_chip_arp(),
            ]),
            0.0,
        ),
        ParamInfo::new(
            "voices",
            t.param_pixel_voices(),
            ParamKind::Int { min: 1, max: 8 },
            8.0,
        ),
        ParamInfo::new("legato", t.param_pixel_legato(), ParamKind::Bool, 0.0),
        ParamInfo::new("retrigger", t.param_pixel_retrigger(), ParamKind::Bool, 1.0),
        ParamInfo::new(
            "chip_arp_order",
            t.param_pixel_order(),
            names(&[
                t.choice_pixel_order_up(),
                t.choice_pixel_order_down(),
                t.choice_pixel_order_played(),
            ]),
            0.0,
        ),
        ParamInfo::new(
            "chip_arp_rate",
            t.param_pixel_arp_rate(),
            ParamKind::scaled(5.0, 60.0, Scale::Log),
            30.0,
        )
        .unit(Unit::Hz)
        .formatted(rate_text)
        .flags(true, true),
        ParamInfo::new(
            "chip_arp_sync",
            t.param_pixel_arp_sync(),
            ParamKind::Bool,
            0.0,
        ),
        ParamInfo::new(
            "chip_arp_div",
            t.param_pixel_arp_div(),
            names(&ARP_DIVS.map(|(label, _)| label)),
            ARP_DIV_DEFAULT as f64,
        ),
        // 0 ct is one channel: "aus" like the glide (Pixel proposal, sheet 04).
        ParamInfo::new("duo", t.param_pixel_duo(), ParamKind::lin(0.0, 50.0), 0.0)
            .unit(Unit::Cents)
            .formatted({
                let off = off.clone();
                move |v| {
                    if v.round() <= 0.0 {
                        off.clone()
                    } else {
                        cents_text(v)
                    }
                }
            })
            .flags(true, true),
        percent("duo_width", t.param_width(), 0.0, 1.0, 0.5),
        ParamInfo::new(
            "wheel_vib",
            t.param_pixel_wheel_vib(),
            ParamKind::lin(0.0, 100.0),
            30.0,
        )
        .unit(Unit::Cents)
        .formatted(cents_text),
        ParamInfo::new(
            "press_vib",
            t.param_pixel_press_vib(),
            ParamKind::lin(0.0, 100.0),
            0.0,
        )
        .unit(Unit::Cents)
        .formatted(cents_text),
        percent("press_vol", t.param_pixel_press_vol(), 0.0, 1.0, 0.0),
        percent("wheel_arp", t.param_pixel_wheel_arp(), 0.0, 1.0, 0.0),
        ParamInfo::new(
            "vib_shape",
            t.param_pixel_shape(),
            names(&[
                t.choice_pixel_vib_sine(),
                t.choice_pixel_shape_triangle(),
                t.choice_pixel_vib_square(),
                t.choice_pixel_vib_steps(),
            ]),
            vib_shape::TRIANGLE as f64,
        ),
        ParamInfo::new(
            "vib_depth",
            t.param_pixel_depth(),
            ParamKind::lin(0.0, 100.0),
            0.0,
        )
        .unit(Unit::Cents)
        .formatted(cents_text)
        .flags(true, true),
        ParamInfo::new(
            "vib_rate",
            t.param_rate(),
            ParamKind::scaled(0.1, 20.0, Scale::Log),
            6.0,
        )
        .unit(Unit::Hz)
        .formatted(rate_text)
        .flags(true, true),
        ParamInfo::new("vib_sync", t.param_sync(), ParamKind::Bool, 0.0),
        ParamInfo::new(
            "vib_div",
            t.param_pixel_div(),
            names(&VIB_DIVS.map(|(label, _)| label)),
            VIB_DIV_DEFAULT as f64,
        ),
        ParamInfo::new("vib_key", t.param_key(), ParamKind::Bool, 1.0),
        time("vib_delay", t.param_pixel_delay(), 2.0, OFF_S, zero.clone()),
        time("vib_fade", t.param_fade(), 2.0, OFF_S, zero),
    ]);
    p
}
