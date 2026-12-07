//! hexa's parameters, one per patch field, and the device card's layout.
//!
//! The device state stays hexa's [`Patch`] as JSON (see [`crate::state`]); a parameter is a *view
//! onto a patch field*: [`Field::get`] reads it, [`Field::set`] writes it. The processor (on an
//! `EventKind::Param`) and the CLAP adapter run the same `set`, so the running patch and the
//! saved state stay equal, and every field of the patch can be automated and reached by
//! [`param_changes`].
//!
//! # Wire ids
//!
//! `EventKind::Param::id` / the CLAP parameter id. Blocks in this order, contiguous:
//!
//! | Block | First id | Per block | Keys |
//! |---|---:|---:|---|
//! | Global | 0 | 10 | `algorithm`, `feedback`, `volume`, `tune`, `balance`, `glide`, `unison`, `detune`, `spread`, `voice_mode` |
//! | Operator n (1–6) | 10 + 32 · (n − 1) | 32 | `op{n}_pitch_mode`, `_ratio`, `_semitones`, `_frequency`, `_level`, `_output`, `_feedback`, `_wave`, `_type`, `_fm_mode`, `_fold`, `_pan`, `_resonance`, `_key_break`, `_key_left`, `_key_right`, `_key_rate`, `_to{k}` (the five other operators, ascending), `_delay`, `_attack`, `_hold`, `_decay`, `_sustain`, `_release`, `_attack_curve`, `_decay_curve`, `_release_curve`, `_loop` |
//! | LFO n (1–8) | [`LFO_BASE`] + 7 · (n − 1) | 7 | `lfo{n}_shape`, `_rate`, `_delay`, `_fade`, `_phase`, `_key`, `_amount` |
//! | Mod envelope n (1–8) | [`ENV_BASE`] + 10 · (n − 1) | 10 | `env{n}_delay` … `_loop` as an operator's envelope |
//! | Route n (1–32) | [`ROUTE_BASE`] + 4 · (n − 1) | 4 | `mod{n}_dst`, `_src`, `_via`, `_amt` |
//! | Filter | [`FILTER_BASE`] | 7 | `filter_type`, `_slope`, `_cutoff`, `_resonance`, `_drive`, `_key`, `_analyse` |
//! | Effects | [`FX_BASE`] | 34 | `dist_type`, `dist_mix`, `dist_drive`, `dist_tone`, `crush_mix`, `crush_bits`, `crush_rate`, `eq_low`, `eq_low_freq`, `eq_mid`, `eq_mid_freq`, `eq_mid_q`, `eq_high`, `eq_high_freq`, `chorus_mix`, `chorus_rate`, `chorus_depth`, `chorus_delay`, `delay_mode`, `delay_mix`, `delay_time`, `delay_feedback`, `delay_damping`, `reverb_mix`, `reverb_time`, `reverb_pre_delay`, `reverb_damping`, `fx1_pos` … `fx6_pos`, `fx_level` |
//!
//! [`WIRE_COUNT`] = 507. Model ids ([`ParamId`]) are the keys.
//!
//! # Fields
//!
//! Every parameter but two writes exactly its field. Operators and modulators are numbered from 1
//! as in hexa's UI.
//!
//! - `algorithm` and `feedback` are *derived*: `algorithm` 1–32 writes the routing of a fixed
//!   algorithm ([`crate::algorithms::apply`]) and reads the matching one (0 = free routing);
//!   `feedback` sets the feedback of the operator with the most feedback (the others with
//!   feedback scale along). [`param_changes`] leaves them out: the operator parameters carry
//!   everything they write.
//! - `op{n}_to{k}`: the depth with which operator n modulates operator k, 0 = no route.
//! - `mod{n}_amt`: the route's depth as a share of its target's largest depth
//!   ([`ModTarget::max_depth`]), −1 … 1. Setting `mod{n}_dst` keeps that share (the depth in
//!   the new target's unit follows), and a source that cannot drive the new target (an LFO on an
//!   LFO's rate) stays and leaves the route inactive: a route field never changes another one,
//!   which the host would not see (#462, #467).
//! - `fx{k}_pos`: the position (1–6) of effect k (in [`EffectKind::ALL`] order: distortion,
//!   bitcrusher, EQ, chorus, delay, reverb) in the chain; setting it swaps the effect with the
//!   one at that position.
//! - Times with an "off" at the knob's lowest position (`delay`, `hold`, LFO `delay` and `fade`):
//!   exactly [`TIME_MIN`] writes 0.
//!
//! Every `set` ignores non-finite values, clamps to the field's valid range (which may be wider
//! than the knob's: a ratio below [`RATIO_MIN`] stays as it is), keeps a sanitized patch
//! sanitized, allocates nothing and is RT-safe.

use std::sync::OnceLock;

use hexa_core::{
    DistortionKind, EFFECTS, ENVELOPE_STAGES, EffectKind, EffectParams, EnvelopeParams, FilterKind,
    FilterParams, FilterSlope, LfoParams, LfoWaveform, MAX_DETUNE, MAX_ENVELOPES, MAX_FREQUENCY,
    MAX_KEY_SCALING, MAX_LFOS, MAX_PORTAMENTO, MAX_RATIO, MAX_ROUTES, MAX_SEMITONES, MAX_TIME,
    MAX_TUNE, MAX_UNISON, ModRoute, ModSource, ModTarget, ModulationMode, OPERATORS, OperatorKind,
    OperatorParams, Patch, PitchMode, VoiceMode, Waveform, chorus, delay, distortion, eq, filter,
    lfo, reverb,
};
use komponist_device_core::value_texts;
use komponist_i18n::Lang;
use komponist_model::format::{MINUS, note_name};
use komponist_model::params::layout::{
    Cell, CellParam, DeviceLayout, ENV_OP, ENV_VIEW, EntryUnit, GraphBinding, GraphConfig,
    GridBinding, GridCell, GridColumn, GridKind, Half, LFO_VIEW, ListBinding, ListColumn, ListKind,
    Page, TableEntry, TableGroup, ValueTable, WidgetKind,
};
use komponist_model::params::{ParamId, ParamInfo, ParamKind, Scale, Unit};

use crate::algorithms::{self, ALGORITHMS};

/// Shortest time of a time knob (seconds); a delay, hold or LFO fade set to exactly this is 0.
pub const TIME_MIN: f64 = 0.001;

/// Lowest ratio of the knob (a patch may hold less, down to 0; it shows at this end).
pub const RATIO_MIN: f64 = 0.25;

/// Lowest fixed frequency of the knob (a patch may hold less, down to 0).
const FREQUENCY_MIN: f64 = 1.0;

/// Parameters per operator.
pub const OP_COUNT: usize = OpField::PLAIN.len() + (OPERATORS - 1) + EnvField::ALL.len();
/// First wire id of operator 1.
pub const OP_BASE: u32 = Global::ALL.len() as u32;
/// First wire id of LFO 1.
pub const LFO_BASE: u32 = OP_BASE + (OPERATORS * OP_COUNT) as u32;
/// First wire id of modulation envelope 1.
pub const ENV_BASE: u32 = LFO_BASE + (MAX_LFOS * LfoField::ALL.len()) as u32;
/// First wire id of route 1.
pub const ROUTE_BASE: u32 = ENV_BASE + (MAX_ENVELOPES * EnvField::ALL.len()) as u32;
/// First wire id of the filter.
pub const FILTER_BASE: u32 = ROUTE_BASE + (MAX_ROUTES * RouteField::ALL.len()) as u32;
/// First wire id of the effects.
pub const FX_BASE: u32 = FILTER_BASE + FilterField::ALL.len() as u32;
/// Number of parameters (wire ids `0 .. WIRE_COUNT`).
pub const WIRE_COUNT: usize = FX_BASE as usize + FxField::ALL.len();

const _: () = assert!(OP_COUNT == 32 && WIRE_COUNT == 507);

/// How a value is shown, beyond its [`Unit`].
#[derive(Clone, Copy, Debug)]
enum Text {
    /// The unit's text.
    Unit,
    /// A plain number with this many decimals.
    Fixed(usize),
    /// A signed number with this many decimals and a unit after a space.
    Signed(usize, &'static str),
    /// A signed percentage (−1 … 1 shown as −100 … +100).
    SignedPercent,
    /// A whole percentage without a space (0 … 1 shown as "20%"), as the card's Feedback knob
    /// has always shown it.
    WholePercent,
    /// A time that is "off" at [`TIME_MIN`] and below.
    TimeOff,
    /// A MIDI note name.
    Note,
    /// The algorithm number, 0 = free.
    Algorithm,
    /// An effect position, "Pos. 3".
    Position,
    /// A slow rate in hertz with decimals ("0.60 Hz", "4.5 Hz"), where the unit's text rounds to
    /// whole hertz.
    SlowHz,
}

/// The kind and range of a parameter.
#[derive(Clone, Copy, Debug)]
enum Kind {
    /// A number: the knob covers `knob` on `scale`, `set` accepts all of `valid`.
    Float {
        knob: (f64, f64),
        valid: (f64, f64),
        scale: Scale,
        unit: Unit,
        text: Text,
    },
    /// A whole number.
    Int { min: i32, max: i32, text: Text },
    /// One of `count` choices, named by `names`.
    Choice {
        count: usize,
        names: fn(Lang) -> Vec<String>,
    },
    /// Off or on.
    Bool,
}

impl Kind {
    /// `value` (finite) clamped to the valid range, whole for the stepped kinds.
    fn clamp(self, value: f64) -> f64 {
        match self {
            Kind::Float { valid, .. } => value.clamp(valid.0, valid.1),
            Kind::Int { min, max, .. } => value.round().clamp(f64::from(min), f64::from(max)),
            Kind::Choice { count, .. } => value.round().clamp(0.0, (count - 1) as f64),
            Kind::Bool => f64::from(u8::from(value >= 0.5)),
        }
    }

    /// The knob's range.
    fn range(self) -> (f64, f64) {
        match self {
            Kind::Float { knob, .. } => knob,
            Kind::Int { min, max, .. } => (f64::from(min), f64::from(max)),
            Kind::Choice { count, .. } => (0.0, (count - 1) as f64),
            Kind::Bool => (0.0, 1.0),
        }
    }
}

/// One row of a block's table: key, name, kind and how it reads and writes its field in `T`.
struct Spec<T> {
    /// The key, or the part after the block's prefix (`op1_`, `lfo2_`, …).
    key: &'static str,
    /// The name without the block's number or prefix.
    name: fn(Lang) -> &'static str,
    kind: Kind,
    get: fn(&T) -> f64,
    /// Writes a value already clamped by [`Kind::clamp`].
    set: fn(&mut T, f64),
}

/// A row for an `f32` field: `place` is the field reached from the closure's argument.
macro_rules! spec {
    ($key:literal, $name:expr, $kind:expr, |$x:ident| $place:expr) => {
        Spec {
            key: $key,
            name: $name,
            kind: $kind,
            get: |$x| f64::from($place),
            set: |$x, v| $place = v as f32,
        }
    };
    ($key:literal, $name:expr, bool |$x:ident| $place:expr) => {
        Spec {
            key: $key,
            name: $name,
            kind: Kind::Bool,
            get: |$x| f64::from(u8::from($place)),
            set: |$x, v| $place = v >= 0.5,
        }
    };
    ($key:literal, $name:expr, choice $all:ident $names:expr, |$x:ident| $place:expr) => {
        Spec {
            key: $key,
            name: $name,
            kind: Kind::Choice {
                count: $all.len(),
                names: $names,
            },
            get: |$x| index_of(&$all, $place),
            set: |$x, v| $place = $all[v as usize],
        }
    };
}

/// A table of specs over `T` and the enum naming its rows, in wire order.
macro_rules! table {
    ($(#[$meta:meta])* $name:ident: $target:ty { $($(#[$vmeta:meta])* $variant:ident = $spec:expr,)* }) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum $name {
            $($(#[$vmeta])* $variant,)*
        }

        impl $name {
            /// All of them in wire order.
            pub const ALL: [$name; [$(stringify!($variant)),*].len()] = [$($name::$variant),*];

            fn spec(self) -> &'static Spec<$target> {
                static SPECS: [Spec<$target>; $name::ALL.len()] = [$($spec),*];
                &SPECS[self as usize]
            }
        }
    };
}

/// The index of `x` in `all` (0 if missing, which a sanitized patch never has).
fn index_of<T: PartialEq>(all: &[T], x: T) -> f64 {
    all.iter().position(|a| *a == x).unwrap_or_default() as f64
}

/// Float kind helpers.
const fn float(knob: (f64, f64), valid: (f64, f64), scale: Scale, unit: Unit, text: Text) -> Kind {
    Kind::Float {
        knob,
        valid,
        scale,
        unit,
        text,
    }
}

const fn lin(min: f64, max: f64, unit: Unit) -> Kind {
    float((min, max), (min, max), Scale::Lin, unit, Text::Unit)
}

const fn percent() -> Kind {
    lin(0.0, 1.0, Unit::Percent)
}

/// A frequency knob (log) whose valid range is the knob's.
const fn hz(min: f32, max: f32) -> Kind {
    let range = (min as f64, max as f64);
    float(range, range, Scale::Log, Unit::Hz, Text::Unit)
}

/// A time knob (log) from [`TIME_MIN`] to `max`; the patch may hold 0.
const fn time(max: f32, text: Text) -> Kind {
    float(
        (TIME_MIN, max as f64),
        (0.0, max as f64),
        Scale::Log,
        Unit::S,
        text,
    )
}

/// A centred knob −`max` … `max` in `unit` (decibels or semitones) with a signed text; the unit
/// lets a typed value with its suffix (`+6.0 dB`) parse.
const fn signed(max: f32, decimals: usize, unit: Unit) -> Kind {
    let range = (-(max as f64), max as f64);
    let suffix = match unit {
        Unit::Db => "dB",
        Unit::Semitones => "st",
        _ => panic!("a signed knob in decibels or semitones"),
    };
    float(
        range,
        range,
        Scale::Pan,
        unit,
        Text::Signed(decimals, suffix),
    )
}

/// A stage curve, −1 … 1 as a signed percentage.
const fn curve() -> Kind {
    float(
        (-1.0, 1.0),
        (-1.0, 1.0),
        Scale::Pan,
        Unit::Percent,
        Text::SignedPercent,
    )
}

/// 0 for a time set to exactly [`TIME_MIN`] (the knob's "off").
fn off_at_min(v: f64) -> f32 {
    if v == TIME_MIN { 0.0 } else { v as f32 }
}

const VOICE_MODES: [VoiceMode; 3] = [VoiceMode::Poly, VoiceMode::Mono, VoiceMode::Legato];
const PITCH_MODES: [PitchMode; 3] = [PitchMode::Ratio, PitchMode::Semitone, PitchMode::Frequency];
const WAVES: [Waveform; 6] = [
    Waveform::Sine,
    Waveform::Triangle,
    Waveform::Sawtooth,
    Waveform::Square,
    Waveform::Half,
    Waveform::Noise,
];
const OPERATOR_KINDS: [OperatorKind; 4] = [
    OperatorKind::Oscillator,
    OperatorKind::LowPass,
    OperatorKind::HighPass,
    OperatorKind::BandPass,
];
const FM_MODES: [ModulationMode; 5] = [
    ModulationMode::Phase,
    ModulationMode::Frequency,
    ModulationMode::PulseWidth,
    ModulationMode::Sync,
    ModulationMode::Ring,
];
const LFO_SHAPES: [LfoWaveform; 7] = [
    LfoWaveform::Sine,
    LfoWaveform::Triangle,
    LfoWaveform::SawUp,
    LfoWaveform::SawDown,
    LfoWaveform::Square,
    LfoWaveform::SampleHold,
    LfoWaveform::SmoothRandom,
];
const FILTER_KINDS: [FilterKind; 5] = [
    FilterKind::Off,
    FilterKind::LowPass,
    FilterKind::BandPass,
    FilterKind::HighPass,
    FilterKind::Notch,
];
const FILTER_SLOPES: [FilterSlope; 2] = [FilterSlope::Db12, FilterSlope::Db24];
const DISTORTION_KINDS: [DistortionKind; 3] = [
    DistortionKind::Soft,
    DistortionKind::Hard,
    DistortionKind::Fold,
];
const DELAY_MODES: [bool; 2] = [false, true];

/// Number of modulation sources a route can pick, "none" included.
pub const SOURCE_COUNT: usize = 1 + MAX_LFOS + MAX_ENVELOPES + 6;

/// The sources in menu order: none, LFO 1–8, envelope 1–8, velocity, key, aftertouch, mod wheel,
/// pitch bend, random.
pub const SOURCES: [ModSource; SOURCE_COUNT] = {
    let mut all = [ModSource::None; SOURCE_COUNT];
    let mut i = 0;
    while i < MAX_LFOS {
        all[1 + i] = ModSource::Lfo(i);
        i += 1;
    }
    let mut e = 0;
    while e < MAX_ENVELOPES {
        all[1 + MAX_LFOS + e] = ModSource::Envelope(e);
        e += 1;
    }
    let rest = [
        ModSource::Velocity,
        ModSource::KeyTrack,
        ModSource::Aftertouch,
        ModSource::ModWheel,
        ModSource::PitchBend,
        ModSource::Random,
    ];
    let mut r = 0;
    while r < rest.len() {
        all[1 + MAX_LFOS + MAX_ENVELOPES + r] = rest[r];
        r += 1;
    }
    all
};

/// Targets per operator: level, pitch, ratio, feedback, fold, pan, six envelope stages and the
/// depths towards the five other operators.
const OP_TARGETS: usize = 6 + ENVELOPE_STAGES + (OPERATORS - 1);

/// Number of modulation targets a route can pick, "none" included.
pub const TARGET_COUNT: usize =
    1 + 4 + OPERATORS * OP_TARGETS + 3 + 3 * MAX_LFOS + ENVELOPE_STAGES * MAX_ENVELOPES;

/// The targets in menu order (as [`ModTarget`]): none; volume, tune, balance, glide; per operator
/// level, pitch, ratio, feedback, fold, pan, envelope stages, depth → each other operator; filter
/// cutoff, resonance, drive; per LFO rate, amount, fade; per modulation envelope its stages.
pub const TARGETS: [ModTarget; TARGET_COUNT] = {
    let mut all = [ModTarget::None; TARGET_COUNT];
    let mut at = 1;
    let globals = [
        ModTarget::Volume,
        ModTarget::Tune,
        ModTarget::Balance,
        ModTarget::Glide,
    ];
    let mut g = 0;
    while g < globals.len() {
        all[at] = globals[g];
        at += 1;
        g += 1;
    }
    let mut op = 0;
    while op < OPERATORS {
        let own = [
            ModTarget::OpLevel(op),
            ModTarget::OpPitch(op),
            ModTarget::OpRatio(op),
            ModTarget::OpFeedback(op),
            ModTarget::OpFold(op),
            ModTarget::OpPan(op),
        ];
        let mut k = 0;
        while k < own.len() {
            all[at] = own[k];
            at += 1;
            k += 1;
        }
        let mut s = 0;
        while s < ENVELOPE_STAGES {
            all[at] = ModTarget::OpEnvelope(op, s);
            at += 1;
            s += 1;
        }
        let mut to = 0;
        while to < OPERATORS {
            if to != op {
                all[at] = ModTarget::OpDepth(op, to);
                at += 1;
            }
            to += 1;
        }
        op += 1;
    }
    all[at] = ModTarget::Cutoff(0);
    all[at + 1] = ModTarget::Resonance(0);
    all[at + 2] = ModTarget::Drive(0);
    at += 3;
    let mut l = 0;
    while l < MAX_LFOS {
        all[at] = ModTarget::LfoRate(l);
        all[at + 1] = ModTarget::LfoAmount(l);
        all[at + 2] = ModTarget::LfoFade(l);
        at += 3;
        l += 1;
    }
    let mut e = 0;
    while e < MAX_ENVELOPES {
        let mut s = 0;
        while s < ENVELOPE_STAGES {
            all[at] = ModTarget::ModEnvelope(e, s);
            at += 1;
            s += 1;
        }
        e += 1;
    }
    assert!(at == TARGET_COUNT);
    all
};

table! {
    /// A global parameter.
    Global: Patch {
        /// Fixed algorithm 1–32, 0 = free routing (derived).
        Algorithm = Spec {
            key: "algorithm",
            name: Lang::param_hexa_algorithm,
            kind: Kind::Int { min: 0, max: ALGORITHMS.len() as i32, text: Text::Algorithm },
            get: |p| algorithms::detect(p).map_or(0.0, |i| (i + 1) as f64),
            set: |p, v| {
                if v >= 1.0 {
                    algorithms::apply(p, v as usize - 1);
                }
            },
        },
        /// Feedback of the feedback operator (derived).
        Feedback = Spec {
            key: "feedback",
            name: Lang::param_feedback,
            kind: float((0.0, 1.0), (0.0, 1.0), Scale::Lin, Unit::Percent, Text::WholePercent),
            get: |p| f64::from(p.operators[feedback_operator(p)].feedback),
            set: set_feedback,
        },
        Volume = spec!("volume", Lang::param_volume, percent(), |p| p.volume),
        Tune = spec!("tune", Lang::param_tune, signed(MAX_TUNE, 1, Unit::Semitones), |p| p.tune),
        Balance = spec!("balance", Lang::param_hexa_balance, lin(-1.0, 1.0, Unit::None), |p| p.balance),
        Glide = spec!("glide", Lang::param_glide, lin(0.0, MAX_PORTAMENTO as f64, Unit::S), |p| p.portamento),
        Unison = Spec {
            key: "unison",
            name: Lang::param_unison,
            kind: Kind::Int { min: 1, max: MAX_UNISON as i32, text: Text::Unit },
            get: |p| f64::from(p.unison),
            set: |p, v| p.unison = v as u8,
        },
        Detune = spec!("detune", Lang::param_detune, lin(0.0, MAX_DETUNE as f64, Unit::Cents), |p| p.detune),
        Spread = spec!("spread", Lang::param_spread, percent(), |p| p.unison_spread),
        VoiceMode = spec!("voice_mode", Lang::param_mode, choice VOICE_MODES voice_mode_names, |p| p.voice_mode),
    }
}

table! {
    /// An operator parameter that is not an envelope stage or a depth (see [`OpField`]).
    OpParam: OperatorParams {
        PitchMode = spec!("pitch_mode", Lang::param_hexa_pitch_mode, choice PITCH_MODES pitch_mode_names, |o| o.pitch_mode),
        Ratio = spec!("ratio", Lang::param_ratio, float((RATIO_MIN, MAX_RATIO as f64), (0.0, MAX_RATIO as f64), Scale::Log, Unit::None, Text::Fixed(2)), |o| o.ratio),
        Semitones = spec!("semitones", Lang::param_hexa_semitones, signed(MAX_SEMITONES, 2, Unit::Semitones), |o| o.semitones),
        Frequency = spec!("frequency", Lang::param_hexa_frequency, float((FREQUENCY_MIN, MAX_FREQUENCY as f64), (0.0, MAX_FREQUENCY as f64), Scale::Log, Unit::Hz, Text::Unit), |o| o.frequency),
        Level = spec!("level", Lang::param_hexa_op_level, percent(), |o| o.level),
        Output = spec!("output", Lang::param_hexa_op_output, bool |o| o.output),
        Feedback = spec!("feedback", Lang::param_feedback, percent(), |o| o.feedback),
        Wave = spec!("wave", Lang::param_hexa_wave, choice WAVES wave_names, |o| o.waveform),
        Type = spec!("type", Lang::param_type, choice OPERATOR_KINDS operator_kind_names, |o| o.kind),
        FmMode = spec!("fm_mode", Lang::param_hexa_fm_mode, choice FM_MODES fm_mode_names, |o| o.mode),
        Fold = spec!("fold", Lang::param_hexa_fold, percent(), |o| o.fold),
        Pan = spec!("pan", Lang::param_pan, lin(-1.0, 1.0, Unit::None), |o| o.pan),
        Resonance = spec!("resonance", Lang::param_hexa_resonance, percent(), |o| o.resonance),
        KeyBreak = spec!("key_break", Lang::param_hexa_key_break, float((0.0, 127.0), (0.0, 127.0), Scale::Lin, Unit::None, Text::Note), |o| o.key_scaling.break_point),
        KeyLeft = spec!("key_left", Lang::param_hexa_key_left, signed(MAX_KEY_SCALING, 1, Unit::Db), |o| o.key_scaling.left),
        KeyRight = spec!("key_right", Lang::param_hexa_key_right, signed(MAX_KEY_SCALING, 1, Unit::Db), |o| o.key_scaling.right),
        KeyRate = spec!("key_rate", Lang::param_hexa_key_rate, percent(), |o| o.key_scaling.rate),
    }
}

table! {
    /// A stage of an envelope: an operator's or a modulation envelope.
    EnvField: EnvelopeParams {
        Delay = Spec {
            key: "delay",
            name: Lang::param_hexa_delay,
            kind: time(MAX_TIME, Text::TimeOff),
            get: |e| f64::from(e.delay),
            set: |e, v| e.delay = off_at_min(v),
        },
        Attack = spec!("attack", Lang::param_attack, time(MAX_TIME, Text::Unit), |e| e.attack),
        Hold = Spec {
            key: "hold",
            name: Lang::param_hexa_hold,
            kind: time(MAX_TIME, Text::TimeOff),
            get: |e| f64::from(e.hold),
            set: |e, v| e.hold = off_at_min(v),
        },
        Decay = spec!("decay", Lang::param_decay, time(MAX_TIME, Text::Unit), |e| e.decay),
        Sustain = spec!("sustain", Lang::param_sustain, percent(), |e| e.sustain),
        Release = spec!("release", Lang::param_release, time(MAX_TIME, Text::Unit), |e| e.release),
        AttackCurve = spec!("attack_curve", Lang::param_hexa_attack_curve, curve(), |e| e.attack_curve),
        DecayCurve = spec!("decay_curve", Lang::param_hexa_decay_curve, curve(), |e| e.decay_curve),
        ReleaseCurve = spec!("release_curve", Lang::param_hexa_release_curve, curve(), |e| e.release_curve),
        Loop = spec!("loop", Lang::param_hexa_loop, bool |e| e.looping),
    }
}

table! {
    /// An LFO parameter.
    LfoField: LfoParams {
        Shape = spec!("shape", Lang::param_hexa_shape, choice LFO_SHAPES lfo_shape_names, |l| l.waveform),
        Rate = spec!("rate", Lang::param_rate, hz(lfo::MIN_LFO_RATE, lfo::MAX_LFO_RATE), |l| l.rate),
        Delay = Spec {
            key: "delay",
            name: Lang::param_hexa_delay,
            kind: time(lfo::MAX_LFO_DELAY, Text::TimeOff),
            get: |l| f64::from(l.delay),
            set: |l, v| l.delay = off_at_min(v),
        },
        Fade = Spec {
            key: "fade",
            name: Lang::param_fade,
            kind: time(lfo::MAX_FADE_IN, Text::TimeOff),
            get: |l| f64::from(l.fade_in),
            set: |l, v| l.fade_in = off_at_min(v),
        },
        Phase = Spec {
            key: "phase",
            name: Lang::param_hexa_phase,
            kind: percent(),
            get: |l| f64::from(l.phase),
            // A whole period is the start again (as `LfoParams::sanitized`).
            set: |l, v| l.phase = (v as f32).fract(),
        },
        Key = spec!("key", Lang::param_key, bool |l| l.key_sync),
        Amount = spec!("amount", Lang::param_hexa_amount, percent(), |l| l.amount),
    }
}

table! {
    /// A parameter of a modulation route, in wire order (the target first).
    RouteField: ModRoute {
        Dst = Spec {
            key: "dst",
            name: Lang::param_hexa_target,
            kind: Kind::Choice { count: TARGET_COUNT, names: target_names },
            get: |r| index_of(&TARGETS, r.target),
            set: |r, v| {
                // The depth keeps its share of the target's largest depth, so `amt` stays.
                let share = r.depth / r.target.max_depth();
                r.target = TARGETS[v as usize];
                r.depth = share * r.target.max_depth();
            },
        },
        Src = Spec {
            key: "src",
            name: Lang::param_hexa_source,
            kind: Kind::Choice { count: SOURCE_COUNT, names: source_names },
            get: |r| index_of(&SOURCES, r.source),
            set: |r, v| r.source = SOURCES[v as usize],
        },
        Via = Spec {
            key: "via",
            name: Lang::param_hexa_via,
            kind: Kind::Choice { count: SOURCE_COUNT, names: source_names },
            get: |r| index_of(&SOURCES, r.via),
            set: |r, v| r.via = SOURCES[v as usize],
        },
        Amt = Spec {
            key: "amt",
            name: Lang::param_hexa_depth,
            kind: float((-1.0, 1.0), (-1.0, 1.0), Scale::Pan, Unit::Percent, Text::SignedPercent),
            get: |r| f64::from(r.depth) / f64::from(r.target.max_depth()),
            set: |r, v| r.depth = (v * f64::from(r.target.max_depth())) as f32,
        },
    }
}

table! {
    /// A parameter of the voice filter.
    FilterField: FilterParams {
        Type = spec!("type", Lang::param_type, choice FILTER_KINDS filter_kind_names, |f| f.kind),
        Slope = spec!("slope", Lang::param_hexa_slope, choice FILTER_SLOPES filter_slope_names, |f| f.slope),
        Cutoff = spec!("cutoff", Lang::param_cutoff, hz(filter::MIN_CUTOFF, filter::MAX_CUTOFF), |f| f.cutoff),
        Resonance = spec!("resonance", Lang::param_resonance, percent(), |f| f.resonance),
        Drive = spec!("drive", Lang::param_drive, percent(), |f| f.drive),
        Key = spec!("key", Lang::param_key, lin(filter::MIN_KEYTRACK as f64, filter::MAX_KEYTRACK as f64, Unit::Percent), |f| f.keytrack),
        Analyse = spec!("analyse", Lang::param_analyse, bool |f| f.analyse),
    }
}

/// `fx{k}_pos`: the position (1–6) of effect `k` (index into [`EffectKind::ALL`]).
macro_rules! position {
    ($key:literal, $k:literal) => {
        Spec {
            key: $key,
            name: Lang::param_hexa_position,
            kind: Kind::Int {
                min: 1,
                max: EFFECTS as i32,
                text: Text::Position,
            },
            get: |e| index_of(&e.order, EffectKind::ALL[$k]) + 1.0,
            set: |e, v| move_effect(e, EffectKind::ALL[$k], v as usize - 1),
        }
    };
}

table! {
    /// A parameter of the master effects.
    FxField: EffectParams {
        DistType = spec!("dist_type", Lang::param_type, choice DISTORTION_KINDS distortion_kind_names, |e| e.distortion.kind),
        DistMix = spec!("dist_mix", Lang::param_mix, percent(), |e| e.distortion.mix),
        DistDrive = spec!("dist_drive", Lang::param_drive, lin(0.0, distortion::MAX_DRIVE_DB as f64, Unit::Db), |e| e.distortion.drive),
        DistTone = spec!("dist_tone", Lang::param_hexa_tone, percent(), |e| e.distortion.tone),
        CrushMix = spec!("crush_mix", Lang::param_mix, percent(), |e| e.bitcrusher.mix),
        CrushBits = spec!("crush_bits", Lang::param_hexa_bits, float((distortion::MIN_BITS as f64, distortion::MAX_BITS as f64), (distortion::MIN_BITS as f64, distortion::MAX_BITS as f64), Scale::Lin, Unit::None, Text::Fixed(1)), |e| e.bitcrusher.bits),
        CrushRate = spec!("crush_rate", Lang::param_rate, hz(distortion::MIN_CRUSH_RATE, distortion::MAX_CRUSH_RATE), |e| e.bitcrusher.rate),
        EqLow = spec!("eq_low", Lang::param_hexa_eq_low, signed(eq::MAX_EQ_GAIN, 1, Unit::Db), |e| e.eq.low_gain),
        EqLowFreq = spec!("eq_low_freq", Lang::param_hexa_eq_low_freq, hz(eq::MIN_LOW_FREQ, eq::MAX_LOW_FREQ), |e| e.eq.low_freq),
        EqMid = spec!("eq_mid", Lang::param_hexa_eq_mid, signed(eq::MAX_EQ_GAIN, 1, Unit::Db), |e| e.eq.mid_gain),
        EqMidFreq = spec!("eq_mid_freq", Lang::param_hexa_eq_mid_freq, hz(eq::MIN_MID_FREQ, eq::MAX_MID_FREQ), |e| e.eq.mid_freq),
        EqMidQ = spec!("eq_mid_q", Lang::param_hexa_eq_q, float((eq::MIN_MID_Q as f64, eq::MAX_MID_Q as f64), (eq::MIN_MID_Q as f64, eq::MAX_MID_Q as f64), Scale::Log, Unit::None, Text::Fixed(2)), |e| e.eq.mid_q),
        EqHigh = spec!("eq_high", Lang::param_hexa_eq_high, signed(eq::MAX_EQ_GAIN, 1, Unit::Db), |e| e.eq.high_gain),
        EqHighFreq = spec!("eq_high_freq", Lang::param_hexa_eq_high_freq, hz(eq::MIN_HIGH_FREQ, eq::MAX_HIGH_FREQ), |e| e.eq.high_freq),
        ChorusMix = spec!("chorus_mix", Lang::param_mix, percent(), |e| e.chorus.mix),
        ChorusRate = spec!("chorus_rate", Lang::param_rate, float((chorus::MIN_RATE as f64, chorus::MAX_RATE as f64), (chorus::MIN_RATE as f64, chorus::MAX_RATE as f64), Scale::Log, Unit::Hz, Text::SlowHz), |e| e.chorus.rate),
        ChorusDepth = spec!("chorus_depth", Lang::param_hexa_depth, percent(), |e| e.chorus.depth),
        ChorusDelay = spec!("chorus_delay", Lang::param_hexa_delay, float((chorus::MIN_DELAY as f64, chorus::MAX_DELAY as f64), (chorus::MIN_DELAY as f64, chorus::MAX_DELAY as f64), Scale::Lin, Unit::S, Text::Unit), |e| e.chorus.delay),
        DelayMode = spec!("delay_mode", Lang::param_mode, choice DELAY_MODES delay_mode_names, |e| e.delay.ping_pong),
        DelayMix = spec!("delay_mix", Lang::param_mix, percent(), |e| e.delay.mix),
        DelayTime = spec!("delay_time", Lang::param_time, float((delay::MIN_TIME as f64, delay::MAX_TIME as f64), (delay::MIN_TIME as f64, delay::MAX_TIME as f64), Scale::Log, Unit::S, Text::Unit), |e| e.delay.time),
        DelayFeedback = spec!("delay_feedback", Lang::param_feedback, lin(0.0, delay::MAX_FEEDBACK as f64, Unit::Percent), |e| e.delay.feedback),
        DelayDamping = spec!("delay_damping", Lang::param_hexa_damping, percent(), |e| e.delay.damping),
        ReverbMix = spec!("reverb_mix", Lang::param_mix, percent(), |e| e.reverb.mix),
        ReverbTime = spec!("reverb_time", Lang::param_time, float((reverb::MIN_TIME as f64, reverb::MAX_TIME as f64), (reverb::MIN_TIME as f64, reverb::MAX_TIME as f64), Scale::Log, Unit::S, Text::Unit), |e| e.reverb.time),
        ReverbPreDelay = spec!("reverb_pre_delay", Lang::param_pre_delay, lin(0.0, reverb::MAX_PRE_DELAY as f64, Unit::S), |e| e.reverb.pre_delay),
        ReverbDamping = spec!("reverb_damping", Lang::param_hexa_damping, percent(), |e| e.reverb.damping),
        Fx1Pos = position!("fx1_pos", 0),
        Fx2Pos = position!("fx2_pos", 1),
        Fx3Pos = position!("fx3_pos", 2),
        Fx4Pos = position!("fx4_pos", 3),
        Fx5Pos = position!("fx5_pos", 4),
        Fx6Pos = position!("fx6_pos", 5),
        Level = spec!("fx_level", Lang::param_hexa_fx_level, percent(), |e| e.level),
    }
}

impl FxField {
    /// The effect this parameter belongs to; `None` for the level after all effects.
    pub fn effect(self) -> Option<EffectKind> {
        use FxField::*;
        Some(match self {
            DistType | DistMix | DistDrive | DistTone | Fx1Pos => EffectKind::Distortion,
            CrushMix | CrushBits | CrushRate | Fx2Pos => EffectKind::Bitcrusher,
            EqLow | EqLowFreq | EqMid | EqMidFreq | EqMidQ | EqHigh | EqHighFreq | Fx3Pos => {
                EffectKind::Eq
            }
            ChorusMix | ChorusRate | ChorusDepth | ChorusDelay | Fx4Pos => EffectKind::Chorus,
            DelayMode | DelayMix | DelayTime | DelayFeedback | DelayDamping | Fx5Pos => {
                EffectKind::Delay
            }
            ReverbMix | ReverbTime | ReverbPreDelay | ReverbDamping | Fx6Pos => EffectKind::Reverb,
            Level => return None,
        })
    }
}

/// Moves `kind` to `position` (0-based) by swapping it with the effect there.
fn move_effect(effects: &mut EffectParams, kind: EffectKind, position: usize) {
    if let Some(from) = effects.order.iter().position(|k| *k == kind) {
        effects.order.swap(from, position.min(EFFECTS - 1));
    }
}

/// Index of the operator the derived `feedback` acts on: the one with the most feedback (the
/// lowest number on a tie); without any feedback the matching algorithm's feedback operator, or
/// operator 2 in free routing.
fn feedback_operator(patch: &Patch) -> usize {
    let mut strongest = None;
    let mut most = 0.0;
    for (i, op) in patch.operators.iter().enumerate() {
        if op.feedback > most {
            most = op.feedback;
            strongest = Some(i);
        }
    }
    strongest.unwrap_or_else(|| algorithms::detect(patch).map_or(1, |a| ALGORITHMS[a].feedback))
}

/// The derived `feedback`: the feedback operator gets `value`, the other operators with feedback
/// keep their proportion to it.
fn set_feedback(patch: &mut Patch, value: f64) {
    let target = feedback_operator(patch);
    let old = patch.operators[target].feedback;
    let value = value as f32;
    for (i, op) in patch.operators.iter_mut().enumerate() {
        if i == target {
            op.feedback = value;
        } else if old > 0.0 && op.feedback > 0.0 {
            op.feedback = (op.feedback * (value / old)).clamp(0.0, 1.0);
        }
    }
}

/// A parameter of an operator: one of [`OpParam`], the depth towards another operator, or an
/// envelope stage.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum OpField {
    /// A field of the operator itself.
    Param(OpParam),
    /// The depth towards operator `.0` (index 0–5, not the operator's own): `op{n}_to{k}`.
    To(usize),
    /// A stage of the operator's envelope.
    Env(EnvField),
}

impl OpField {
    /// The operator's own fields in wire order.
    pub const PLAIN: [OpParam; 17] = OpParam::ALL;

    /// The field at `index` (0 .. [`OP_COUNT`]) of operator `op`.
    fn at(op: usize, index: usize) -> Option<OpField> {
        let plain = OpField::PLAIN.len();
        let depths = plain + OPERATORS - 1;
        Some(match index {
            i if i < plain => OpField::Param(OpField::PLAIN[i]),
            i if i < depths => {
                let slot = i - plain;
                OpField::To(if slot < op { slot } else { slot + 1 })
            }
            i => OpField::Env(*EnvField::ALL.get(i - depths)?),
        })
    }

    /// The index of this field in operator `op`'s block.
    fn index(self, op: usize) -> usize {
        let plain = OpField::PLAIN.len();
        match self {
            OpField::Param(p) => p as usize,
            OpField::To(k) => plain + k - usize::from(k > op),
            OpField::Env(e) => plain + OPERATORS - 1 + e as usize,
        }
    }
}

/// One parameter: a field of the patch.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Field {
    Global(Global),
    /// An operator field (operator index 0–5).
    Op(usize, OpField),
    /// An LFO field (LFO index 0–7).
    Lfo(usize, LfoField),
    /// A modulation envelope field (envelope index 0–7).
    Env(usize, EnvField),
    /// A route field (route index 0–31).
    Route(usize, RouteField),
    Filter(FilterField),
    Fx(FxField),
}

impl Field {
    /// The field with wire id `wire`.
    pub fn from_wire(wire: u32) -> Option<Field> {
        let block = |base: u32, count: usize| {
            let i = wire.checked_sub(base)? as usize;
            Some((i / count, i % count))
        };
        Some(if wire < OP_BASE {
            Field::Global(Global::ALL[wire as usize])
        } else if wire < LFO_BASE {
            let (op, i) = block(OP_BASE, OP_COUNT)?;
            Field::Op(op, OpField::at(op, i)?)
        } else if wire < ENV_BASE {
            let (l, i) = block(LFO_BASE, LfoField::ALL.len())?;
            Field::Lfo(l, LfoField::ALL[i])
        } else if wire < ROUTE_BASE {
            let (e, i) = block(ENV_BASE, EnvField::ALL.len())?;
            Field::Env(e, EnvField::ALL[i])
        } else if wire < FILTER_BASE {
            let (r, i) = block(ROUTE_BASE, RouteField::ALL.len())?;
            Field::Route(r, RouteField::ALL[i])
        } else if wire < FX_BASE {
            Field::Filter(FilterField::ALL[(wire - FILTER_BASE) as usize])
        } else {
            Field::Fx(*FxField::ALL.get((wire - FX_BASE) as usize)?)
        })
    }

    /// The wire id.
    pub fn wire(self) -> u32 {
        let at =
            |base: u32, index: usize, count: usize, i: usize| base + (index * count + i) as u32;
        match self {
            Field::Global(g) => g as u32,
            Field::Op(op, f) => at(OP_BASE, op, OP_COUNT, f.index(op)),
            Field::Lfo(l, f) => at(LFO_BASE, l, LfoField::ALL.len(), f as usize),
            Field::Env(e, f) => at(ENV_BASE, e, EnvField::ALL.len(), f as usize),
            Field::Route(r, f) => at(ROUTE_BASE, r, RouteField::ALL.len(), f as usize),
            Field::Filter(f) => FILTER_BASE + f as u32,
            Field::Fx(f) => FX_BASE + f as u32,
        }
    }

    /// Whether this is a derived control (`algorithm`, `feedback`) that writes other fields.
    pub fn is_derived(self) -> bool {
        matches!(self, Field::Global(Global::Algorithm | Global::Feedback))
    }

    /// The stable key in the parameter model.
    pub fn key(self) -> String {
        match self {
            Field::Global(g) => g.spec().key.to_owned(),
            Field::Op(op, OpField::To(k)) => format!("op{}_to{}", op + 1, k + 1),
            Field::Op(op, f) => format!("op{}_{}", op + 1, self.spec_key(f)),
            Field::Lfo(l, f) => format!("lfo{}_{}", l + 1, f.spec().key),
            Field::Env(e, f) => format!("env{}_{}", e + 1, f.spec().key),
            Field::Route(r, f) => format!("mod{}_{}", r + 1, f.spec().key),
            Field::Filter(f) => format!("filter_{}", f.spec().key),
            Field::Fx(f) => f.spec().key.to_owned(),
        }
    }

    fn spec_key(self, f: OpField) -> &'static str {
        match f {
            OpField::Param(p) => p.spec().key,
            OpField::Env(e) => e.spec().key,
            OpField::To(_) => unreachable!("keyed above"),
        }
    }

    /// The value in `patch`.
    pub fn get(self, patch: &Patch) -> f64 {
        match self {
            Field::Global(g) => (g.spec().get)(patch),
            Field::Op(op, OpField::Param(p)) => (p.spec().get)(&patch.operators[op]),
            Field::Op(op, OpField::To(k)) => f64::from(patch.operators[op].depths[k]),
            Field::Op(op, OpField::Env(e)) => (e.spec().get)(&patch.operators[op].envelope),
            Field::Lfo(l, f) => (f.spec().get)(&patch.lfos[l]),
            Field::Env(e, f) => (f.spec().get)(&patch.envelopes[e]),
            Field::Route(r, f) => (f.spec().get)(&patch.modulation[r]),
            Field::Filter(f) => (f.spec().get)(&patch.filters[0]),
            Field::Fx(f) => (f.spec().get)(&patch.effects),
        }
    }

    /// Writes `value` (plain, clamped to the valid range) into `patch`. Non-finite values are
    /// ignored. RT-safe.
    pub fn set(self, patch: &mut Patch, value: f64) {
        if !value.is_finite() {
            return;
        }
        let v = self.kind().clamp(value);
        match self {
            Field::Global(g) => (g.spec().set)(patch, v),
            Field::Op(op, OpField::Param(p)) => (p.spec().set)(&mut patch.operators[op], v),
            Field::Op(op, OpField::To(k)) => patch.operators[op].depths[k] = v as f32,
            Field::Op(op, OpField::Env(e)) => (e.spec().set)(&mut patch.operators[op].envelope, v),
            Field::Lfo(l, f) => (f.spec().set)(&mut patch.lfos[l], v),
            Field::Env(e, f) => (f.spec().set)(&mut patch.envelopes[e], v),
            Field::Route(r, f) => {
                let route = &mut patch.modulation[r];
                (f.spec().set)(route, v);
                *route = route.sanitized();
            }
            Field::Filter(f) => (f.spec().set)(&mut patch.filters[0], v),
            Field::Fx(f) => (f.spec().set)(&mut patch.effects, v),
        }
    }

    fn kind(self) -> Kind {
        match self {
            Field::Global(g) => g.spec().kind,
            Field::Op(_, OpField::Param(p)) => p.spec().kind,
            Field::Op(_, OpField::To(_)) => percent(),
            Field::Op(_, OpField::Env(e)) | Field::Env(_, e) => e.spec().kind,
            Field::Lfo(_, f) => f.spec().kind,
            Field::Route(_, f) => f.spec().kind,
            Field::Filter(f) => f.spec().kind,
            Field::Fx(f) => f.spec().kind,
        }
    }

    /// Lowest and highest plain value of the knob (`set` may accept more, see the module docs).
    pub fn range(self) -> (f64, f64) {
        self.kind().range()
    }

    /// The name in `t`.
    fn name_in(self, t: Lang) -> String {
        match self {
            Field::Global(g) => (g.spec().name)(t).to_owned(),
            Field::Op(op, OpField::Param(p)) => format!("{} {}", (p.spec().name)(t), op + 1),
            Field::Op(op, OpField::To(k)) => t.param_hexa_op_to(op + 1, k + 1),
            Field::Op(op, OpField::Env(e)) => format!("{} {}", (e.spec().name)(t), op + 1),
            Field::Lfo(l, f) => t.param_hexa_lfo((f.spec().name)(t), l + 1),
            Field::Env(e, f) => t.param_hexa_env((f.spec().name)(t), e + 1),
            Field::Route(r, f) => t.param_hexa_route((f.spec().name)(t), r + 1),
            Field::Filter(f) => t.param_hexa_filter((f.spec().name)(t)),
            Field::Fx(f) => {
                let name = (f.spec().name)(t);
                match f.effect() {
                    Some(effect) => t.param_hexa_fx(effect_name(t, effect), name),
                    None => name.to_owned(),
                }
            }
        }
    }

    /// The parameter in the model: id, name, kind, default (the "Init" patch's), unit and text.
    pub fn info(self) -> ParamInfo {
        self.info_in(Lang::De)
    }

    /// [`Field::info`] with the name and the value texts of `t`.
    pub fn info_in(self, t: Lang) -> ParamInfo {
        let kind = self.kind();
        let (min, max) = kind.range();
        // A value below the knob (a delay of 0) is its lowest position.
        let default = self.get(&Patch::default()).clamp(min, max);
        let (param_kind, unit, text) = match kind {
            Kind::Float {
                scale, unit, text, ..
            } => (ParamKind::scaled(min, max, scale), unit, text),
            Kind::Int { min, max, text } => (ParamKind::Int { min, max }, Unit::None, text),
            Kind::Choice { names, .. } => (ParamKind::Enum(names(t)), Unit::None, Text::Unit),
            Kind::Bool => (ParamKind::Bool, Unit::None, Text::Unit),
        };
        let info = ParamInfo::new(
            ParamId::new(self.key()),
            self.name_in(t),
            param_kind,
            default,
        )
        .unit(unit)
        .texts(value_texts(t));
        let (off, percent, free) = (t.value_off(), t.value_percent(), t.value_free());
        match text {
            Text::Unit => info,
            Text::Fixed(decimals) => info.formatted(move |v| format!("{v:.decimals$}")),
            Text::Signed(decimals, unit) => {
                info.formatted(move |v| format!("{} {unit}", signed_text(v, decimals)))
            }
            Text::SignedPercent => {
                info.formatted(move |v| format!("{}{percent}", signed_text((v * 100.0).round(), 0)))
            }
            Text::WholePercent => {
                info.formatted(move |v| format!("{}{percent}", (v * 100.0).round()))
            }
            Text::TimeOff => info.formatted(move |v| {
                if v <= TIME_MIN {
                    off.to_owned()
                } else {
                    seconds_text(v)
                }
            }),
            Text::Note => info.formatted(|v| note_name(v.round().clamp(0.0, 127.0) as u8)),
            Text::Algorithm => info.formatted(move |v| match v.round() as u32 {
                0 => free.to_owned(),
                n => n.to_string(),
            }),
            Text::Position => info.formatted(move |v| t.value_hexa_position(v.round() as u32)),
            Text::SlowHz => info.formatted(|v| {
                if v < 1.0 {
                    format!("{v:.2} Hz")
                } else {
                    format!("{v:.1} Hz")
                }
            }),
        }
    }
}

/// `12 ms`, `1.20 s`, `12.0 s`.
fn seconds_text(v: f64) -> String {
    if v < 1.0 {
        format!("{:.0} ms", v * 1000.0)
    } else if v < 10.0 {
        format!("{v:.2} s")
    } else {
        format!("{v:.1} s")
    }
}

/// `+1.5`, `−3.0`, `0.0`: `decimals` decimals with the real minus.
fn signed_text(v: f64, decimals: usize) -> String {
    let text = format!("{:.*}", decimals, v.abs());
    let zero = text.bytes().all(|b| b == b'0' || b == b'.');
    match v {
        v if v > 0.0 && !zero => format!("+{text}"),
        v if v < 0.0 && !zero => format!("{MINUS}{text}"),
        _ => text,
    }
}

fn voice_mode_names(t: Lang) -> Vec<String> {
    [
        t.choice_hexa_voice_poly(),
        t.choice_hexa_voice_mono(),
        t.choice_hexa_voice_legato(),
    ]
    .map(String::from)
    .into()
}

fn pitch_mode_names(t: Lang) -> Vec<String> {
    [
        t.choice_hexa_pitch_ratio(),
        t.choice_hexa_pitch_semitone(),
        t.choice_hexa_pitch_frequency(),
    ]
    .map(String::from)
    .into()
}

fn wave_names(t: Lang) -> Vec<String> {
    [
        t.choice_hexa_wave_sine(),
        t.choice_hexa_wave_triangle(),
        t.choice_hexa_wave_saw(),
        t.choice_hexa_wave_square(),
        t.choice_hexa_wave_half(),
        t.choice_hexa_wave_noise(),
    ]
    .map(String::from)
    .into()
}

fn operator_kind_names(t: Lang) -> Vec<String> {
    [
        t.choice_hexa_type_oscillator(),
        t.choice_hexa_low_pass(),
        t.choice_hexa_high_pass(),
        t.choice_hexa_band_pass(),
    ]
    .map(String::from)
    .into()
}

fn fm_mode_names(t: Lang) -> Vec<String> {
    [
        t.choice_hexa_fm_phase(),
        t.choice_hexa_fm_linear(),
        t.choice_hexa_fm_pulse_width(),
        t.choice_hexa_fm_sync(),
        t.choice_hexa_fm_ring(),
    ]
    .map(String::from)
    .into()
}

fn lfo_shape_names(t: Lang) -> Vec<String> {
    [
        t.choice_hexa_wave_sine(),
        t.choice_hexa_wave_triangle(),
        t.choice_hexa_lfo_saw_up(),
        t.choice_hexa_lfo_saw_down(),
        t.choice_hexa_wave_square(),
        t.choice_hexa_lfo_sample_hold(),
        t.choice_hexa_lfo_smooth_random(),
    ]
    .map(String::from)
    .into()
}

fn filter_kind_names(t: Lang) -> Vec<String> {
    [
        t.value_off(),
        t.choice_hexa_low_pass(),
        t.choice_hexa_band_pass(),
        t.choice_hexa_high_pass(),
        t.choice_hexa_notch(),
    ]
    .map(String::from)
    .into()
}

fn filter_slope_names(_: Lang) -> Vec<String> {
    // Units are notation, the same in every language.
    vec!["12 dB".into(), "24 dB".into()]
}

fn distortion_kind_names(t: Lang) -> Vec<String> {
    [
        t.choice_hexa_dist_soft(),
        t.choice_hexa_dist_hard(),
        t.choice_hexa_dist_fold(),
    ]
    .map(String::from)
    .into()
}

fn delay_mode_names(t: Lang) -> Vec<String> {
    [t.choice_hexa_delay_stereo(), t.param_delay_ping_pong()]
        .map(String::from)
        .into()
}

/// The name of effect `kind` in `t`.
fn effect_name(t: Lang, kind: EffectKind) -> &'static str {
    match kind {
        EffectKind::Distortion => t.label_hexa_distortion(),
        EffectKind::Bitcrusher => t.label_hexa_bitcrusher(),
        EffectKind::Eq => t.label_hexa_eq(),
        EffectKind::Chorus => t.label_hexa_chorus(),
        EffectKind::Delay => t.label_hexa_delay(),
        EffectKind::Reverb => t.label_hexa_reverb(),
    }
}

/// The text of modulation source `source` in `t`.
pub fn source_text(t: Lang, source: ModSource) -> String {
    match source {
        ModSource::None => t.choice_hexa_none().into(),
        ModSource::Lfo(l) => t.label_hexa_lfo(l + 1),
        ModSource::Envelope(e) => t.label_hexa_env(e + 1),
        ModSource::Velocity => t.choice_hexa_velocity().into(),
        ModSource::KeyTrack => t.choice_hexa_key_track().into(),
        ModSource::Aftertouch => t.choice_hexa_aftertouch().into(),
        ModSource::ModWheel => t.choice_hexa_mod_wheel().into(),
        ModSource::PitchBend => t.choice_hexa_pitch_bend().into(),
        ModSource::Random => t.choice_hexa_random().into(),
    }
}

/// The name of envelope stage `stage` (0 delay … 5 release) in `t`.
fn stage_name(t: Lang, stage: usize) -> &'static str {
    (EnvField::ALL[stage.min(ENVELOPE_STAGES - 1)].spec().name)(t)
}

/// The owner and the name of modulation target `target` in `t` („Op 2“, „Level“); no owner for
/// none and the global targets.
fn target_parts(t: Lang, target: ModTarget) -> (Option<String>, String) {
    let op = |n: usize, name: &str| (Some(t.label_hexa_op(n + 1)), name.to_owned());
    let lfo = |n: usize, name: &str| (Some(t.label_hexa_lfo(n + 1)), name.to_owned());
    let filter = |name: &str| (Some(t.label_hexa_filter().to_owned()), name.to_owned());
    let global = |name: &str| (None, name.to_owned());
    match target {
        ModTarget::None => global(t.choice_hexa_none()),
        ModTarget::Volume => global(t.param_volume()),
        ModTarget::Tune => global(t.param_tune()),
        ModTarget::Balance => global(t.param_hexa_balance()),
        ModTarget::Glide => global(t.param_glide()),
        ModTarget::OpLevel(n) => op(n, t.param_hexa_level()),
        ModTarget::OpPitch(n) => op(n, t.param_hexa_pitch()),
        ModTarget::OpRatio(n) => op(n, t.param_ratio()),
        ModTarget::OpFeedback(n) => op(n, t.param_feedback()),
        ModTarget::OpFold(n) => op(n, t.param_hexa_fold()),
        ModTarget::OpPan(n) => op(n, t.param_pan()),
        ModTarget::OpEnvelope(n, s) => op(n, stage_name(t, s)),
        ModTarget::OpDepth(n, k) => op(n, &t.param_hexa_depth_to(k + 1)),
        ModTarget::Cutoff(_) => filter(t.param_cutoff()),
        ModTarget::Resonance(_) => filter(t.param_resonance()),
        ModTarget::Drive(_) => filter(t.param_drive()),
        ModTarget::LfoRate(n) => lfo(n, t.param_rate()),
        ModTarget::LfoAmount(n) => lfo(n, t.param_hexa_amount()),
        ModTarget::LfoFade(n) => lfo(n, t.param_fade()),
        ModTarget::ModEnvelope(n, s) => (Some(t.label_hexa_env(n + 1)), stage_name(t, s).into()),
    }
}

/// The text of modulation target `target` in `t`: "Op 2 · Level", "Lautstärke".
pub fn target_text(t: Lang, target: ModTarget) -> String {
    match target_parts(t, target) {
        (Some(owner), name) => t.choice_hexa_target(owner, name),
        (None, name) => name,
    }
}

/// The groups of the target menu, in [`target_table`] order.
mod target_group {
    use super::{MAX_LFOS, OPERATORS};

    /// Volume, tune, balance and glide.
    pub const GLOBAL: u16 = 0;
    /// Operator `op` (0-based); its envelope stages in the group after it.
    pub const fn op(op: usize) -> u16 {
        1 + 2 * op as u16
    }
    pub const FILTER: u16 = op(OPERATORS);
    /// „LFO 1–8“, then one group per LFO.
    pub const LFOS: u16 = FILTER + 1;
    /// „Hüllkurve 1–8“, then one group per modulation envelope.
    pub const ENVELOPES: u16 = LFOS + 1 + MAX_LFOS as u16;
    pub const COUNT: u16 = ENVELOPES + 1 + super::MAX_ENVELOPES as u16;
}

/// The units of a depth towards a target, in [`target_table`] order.
const TARGET_UNITS: [(f32, Unit); 3] = [
    (hexa_core::MAX_PITCH_DEPTH, Unit::Semitones),
    (filter::MAX_CUTOFF_DEPTH, Unit::Semitones),
    (lfo::MAX_RATE_DEPTH, Unit::Octaves),
];

/// The submenu and the unit of `target`.
fn target_place(target: ModTarget) -> (Option<u16>, Option<u8>) {
    use target_group::*;
    match target {
        ModTarget::None => (None, None),
        ModTarget::Tune => (Some(GLOBAL), Some(0)),
        ModTarget::Volume | ModTarget::Balance | ModTarget::Glide => (Some(GLOBAL), None),
        ModTarget::OpPitch(n) => (Some(op(n)), Some(0)),
        ModTarget::OpEnvelope(n, _) => (Some(op(n) + 1), None),
        ModTarget::OpLevel(n)
        | ModTarget::OpRatio(n)
        | ModTarget::OpFeedback(n)
        | ModTarget::OpFold(n)
        | ModTarget::OpPan(n)
        | ModTarget::OpDepth(n, _) => (Some(op(n)), None),
        ModTarget::Cutoff(_) => (Some(FILTER), Some(1)),
        ModTarget::Resonance(_) | ModTarget::Drive(_) => (Some(FILTER), None),
        ModTarget::LfoRate(n) => (Some(LFOS + 1 + n as u16), Some(2)),
        ModTarget::LfoAmount(n) | ModTarget::LfoFade(n) => (Some(LFOS + 1 + n as u16), None),
        ModTarget::ModEnvelope(n, _) => (Some(ENVELOPES + 1 + n as u16), None),
    }
}

/// The parameters of column `key` of every route (`mod1_dst` …).
fn route_params(key: &str) -> Vec<ParamId> {
    (1..=MAX_ROUTES)
        .map(|n| id(&format!("mod{n}_{key}")))
        .collect()
}

/// The menu text of no source or target in `t`.
fn none_entry(t: Lang) -> TableEntry {
    TableEntry {
        label: t.choice_hexa_none().into(),
        menu_label: Some(t.choice_hexa_none_menu().into()),
        group: None,
        unit: None,
    }
}

/// The targets of the routes' `dst` in `t` (#462): [`TARGETS`] with their texts („Op 2 ·
/// Level“, „Level“ in the menu „Op 2“), the menu groups Global, Op 1–6 (each with its envelope
/// stages in „Hüllkurve“), Filter, „LFO 1–8“ and „Hüllkurve 1–8“ (each with one group per LFO
/// or envelope), and the units of a depth towards them.
pub fn target_table(t: Lang) -> ValueTable {
    use target_group::*;
    let group = |label: String, parent: Option<u16>| TableGroup {
        label,
        parent,
        prefix: None,
    };
    // The full text of a target in an owner's group: „Op 2 · “ before its menu text.
    let owner = |label: String| TableGroup {
        prefix: Some(t.choice_hexa_target(&label, "")),
        label,
        parent: None,
    };
    let mut groups = vec![group(t.label_hexa_global().into(), None)];
    for op in 0..OPERATORS {
        let op_group = owner(t.label_hexa_op(op + 1));
        let stages = TableGroup {
            parent: Some(target_group::op(op)),
            ..group(t.label_hexa_op_envelope().into(), None)
        };
        groups.extend([op_group, stages]);
    }
    groups.push(owner(t.label_hexa_filter().into()));
    groups.push(group(t.label_hexa_lfo_range(1, MAX_LFOS), None));
    groups.extend((0..MAX_LFOS).map(|l| TableGroup {
        parent: Some(LFOS),
        ..owner(t.label_hexa_lfo(l + 1))
    }));
    groups.push(group(t.label_hexa_env_range(1, MAX_ENVELOPES), None));
    groups.extend((0..MAX_ENVELOPES).map(|e| TableGroup {
        parent: Some(ENVELOPES),
        ..owner(t.label_hexa_env(e + 1))
    }));
    debug_assert_eq!(groups.len(), usize::from(COUNT));
    let entries = TARGETS
        .iter()
        .map(|&target| {
            if target == ModTarget::None {
                return none_entry(t);
            }
            let (group, unit) = target_place(target);
            let (owner, name) = target_parts(t, target);
            TableEntry {
                label: target_text(t, target),
                menu_label: owner.map(|_| name),
                group,
                unit,
            }
        })
        .collect();
    ValueTable {
        key: "targets".into(),
        params: route_params("dst"),
        entries,
        groups,
        units: TARGET_UNITS
            .iter()
            .map(|&(max, unit)| EntryUnit {
                max: f64::from(max),
                unit,
            })
            .collect(),
    }
}

/// The sources of the routes' `src` and `via` in `t` (#462): [`SOURCES`] with the LFOs in „LFO
/// 1–8“ and the envelopes in „Hüllkurve 1–8“.
pub fn source_table(t: Lang) -> ValueTable {
    let entries = SOURCES
        .iter()
        .map(|&source| TableEntry {
            group: match source {
                ModSource::Lfo(_) => Some(0),
                ModSource::Envelope(_) => Some(1),
                _ => None,
            },
            ..if source == ModSource::None {
                none_entry(t)
            } else {
                TableEntry {
                    label: source_text(t, source),
                    ..TableEntry::default()
                }
            }
        })
        .collect();
    let mut params = route_params("src");
    params.extend(route_params("via"));
    ValueTable {
        key: "sources".into(),
        params,
        entries,
        groups: vec![
            TableGroup {
                label: t.label_hexa_lfo_range(1, MAX_LFOS),
                ..TableGroup::default()
            },
            TableGroup {
                label: t.label_hexa_env_range(1, MAX_ENVELOPES),
                ..TableGroup::default()
            },
        ],
        units: Vec::new(),
    }
}

/// The modulation matrix (#462): one row per route with its source, via, target and depth, the
/// depth in the target's unit.
fn route_list(t: Lang) -> ListBinding {
    let column = |label: &str, kind, weight| ListColumn {
        label: label.into(),
        kind,
        weight,
    };
    let keys = ["src", "via", "dst", "amt"].map(route_params);
    ListBinding {
        label: t.label_hexa_modulation().into(),
        row_label: t.label_hexa_route("{n}"),
        row_text: Some(t.label_hexa_route_text("{0}", "{1}", "{2}", "{3}")),
        visible: 8,
        columns: vec![
            column(t.param_hexa_source(), ListKind::Choice, 9),
            column(t.param_hexa_via(), ListKind::Choice, 9),
            column(t.param_hexa_target(), ListKind::Choice, 17),
            column(
                t.param_hexa_depth(),
                ListKind::Bipolar { unit_from: Some(2) },
                11,
            ),
        ],
        rows: (0..MAX_ROUTES)
            .map(|r| keys.iter().map(|column| column[r].clone()).collect())
            .collect(),
    }
}

/// The FM routing grid of the Matrix page (#460): a row per modulator, a column per target and
/// OUT; a cell is the depth `op{m}_to{k}`, the diagonal the operator's feedback, OUT whether it is
/// audible. The rows select the operator (`env_op`), as the operator columns do; the title says
/// the algorithm the routing matches.
fn routing_grid(t: Lang) -> GridBinding {
    let cell = |param: String, kind| {
        Some(GridCell {
            param: id(&param),
            kind,
        })
    };
    GridBinding {
        label: t.label_hexa_routing("{0}"),
        title_param: Some(id("algorithm")),
        rows: (1..=OPERATORS).map(|m| t.label_hexa_op(m)).collect(),
        columns: (1..=OPERATORS)
            .map(|k| GridColumn {
                label: t.label_hexa_routing_to(k),
                name: Some(t.label_hexa_op(k)),
            })
            .chain(std::iter::once(GridColumn {
                label: t.label_hexa_routing_out().into(),
                name: None,
            }))
            .collect(),
        kinds: vec![
            GridKind {
                name: t.label_hexa_routing_route("{row}", "{column}"),
                mark: None,
                neutral: false,
            },
            GridKind {
                name: t.label_hexa_routing_feedback("{row}"),
                mark: Some(t.label_hexa_routing_feedback_mark().into()),
                neutral: true,
            },
            GridKind {
                name: t.label_hexa_routing_output("{row}"),
                mark: None,
                neutral: false,
            },
        ],
        cells: (1..=OPERATORS)
            .map(|m| {
                (1..=OPERATORS)
                    .map(|k| {
                        if k == m {
                            cell(format!("op{m}_feedback"), 1)
                        } else {
                            cell(format!("op{m}_to{k}"), 0)
                        }
                    })
                    .chain(std::iter::once(cell(format!("op{m}_output"), 2)))
                    .collect()
            })
            .collect(),
        select: Some(ENV_OP.into()),
    }
}

fn source_names(t: Lang) -> Vec<String> {
    SOURCES.iter().map(|s| source_text(t, *s)).collect()
}

fn target_names(t: Lang) -> Vec<String> {
    TARGETS
        .iter()
        .map(|target| target_text(t, *target))
        .collect()
}

/// One parameter of the card with its wire id.
#[derive(Clone, Debug)]
pub struct CardParam {
    /// The wire id.
    pub wire: u32,
    /// The field it views.
    pub field: Field,
    /// Its description in the parameter model.
    pub info: ParamInfo,
}

/// All parameters in wire order.
pub fn params() -> &'static [CardParam] {
    params_in(Lang::De)
}

/// [`params`] with the names and value texts of `t`. Wire ids, keys, kinds and defaults are the
/// same in every language.
pub fn params_in(t: Lang) -> &'static [CardParam] {
    static PARAMS: [OnceLock<Vec<CardParam>>; Lang::ALL.len()] =
        [const { OnceLock::new() }; Lang::ALL.len()];
    PARAMS[t as usize].get_or_init(|| {
        (0..WIRE_COUNT as u32)
            .map(|wire| {
                let field = Field::from_wire(wire).expect("every wire id below WIRE_COUNT");
                CardParam {
                    wire,
                    field,
                    info: field.info_in(t),
                }
            })
            .collect()
    })
}

/// The parameter with model id `id`.
pub fn param(id: &ParamId) -> Option<&'static CardParam> {
    params().iter().find(|p| p.info.id == *id)
}

/// [`param`] with the names and value texts of `t`.
pub fn param_in(t: Lang, id: &ParamId) -> Option<&'static CardParam> {
    params_in(t).iter().find(|p| p.info.id == *id)
}

/// The parameter changes `(wire id, value)` that turn the running patch `from` into `to` when
/// they reach the processor in this order (as `EventKind::Param`s, which run the same
/// [`Field::set`]): how undo, redo or a preset change reaches a sounding hexa without a fresh
/// processor (issue #19). Empty when the patches are equal.
///
/// Every field has a parameter, so this is `Some` for any two sanitized patches; `None` only
/// when `to` is not sanitized. The derived `algorithm` and `feedback` are left out. Not RT-safe
/// (allocates); the UI thread's.
pub fn param_changes(from: &Patch, to: &Patch) -> Option<Vec<(u32, f64)>> {
    let mut probe = *from;
    let mut changes = Vec::new();
    for field in (0..WIRE_COUNT as u32).filter_map(Field::from_wire) {
        if field.is_derived() {
            continue;
        }
        let value = field.get(to);
        if field.get(&probe) != value {
            field.set(&mut probe, value);
            changes.push((field.wire(), value));
        }
    }
    (probe == *to).then_some(changes)
}

/// Whether operator `op` (0–5) is a carrier of algorithm `number` (1–32).
pub fn is_carrier(number: usize, op: usize) -> bool {
    ALGORITHMS
        .get(number.wrapping_sub(1))
        .is_some_and(|a| a.is_carrier(op))
}

fn id(key: &str) -> ParamId {
    ParamId::new(key)
}

/// The layout of the card: Operatoren (11 columns), Klang (11), Hüllkurven (12), Matrix (12) and
/// Effekte (12).
///
/// *Operatoren:* per operator a column with the pitch knob over the level fader (the fader fills in
/// the track colour for a carrier and `text.2` for a modulator, from the operator's `output`
/// flag); the pitch knob edits the ratio, the semitones or the frequency, as the operator's pitch
/// mode says. A click anywhere in a column selects the operator (`{env_op}`), which the Klang page
/// then shows and the Hüllkurven page as "Op n". Next to them the algorithm display (also
/// selecting), the algorithm number and feedback; on the right the voice block: volume (large),
/// tune, unison voices over the voice mode, detune, spread, glide and balance.
///
/// *Klang:* on the left the selected operator: the operator switch and the pitch mode over its
/// wave, type and FM mode; pitch (by the pitch mode), level, feedback, fold, pan and resonance
/// (only for a filter operator); the key scaling break point, left and right depth and rate. On
/// the right the voice filter: its curve, resonance, drive and key tracking below, type, slope and
/// cutoff (large) beside it.
///
/// *Hüllkurven:* see [`envelope_cells`].
///
/// *Effekte:* see [`effect_cells`].
pub fn layout() -> DeviceLayout {
    layout_in(Lang::De)
}

/// The pitch knob of operator `op` (a number or `{env_op}`): ratio, semitones or frequency by the
/// operator's pitch mode (in the order of `PITCH_MODES`).
fn pitch(col: u8, row: u8, op: &str) -> Cell {
    let key = |key: &str| format!("op{op}_{key}");
    Cell::span(
        col,
        row,
        1,
        1,
        WidgetKind::Knob,
        CellParam::PerValue {
            follows: key("pitch_mode"),
            ids: ["ratio", "semitones", "frequency"]
                .map(|k| Some(key(k)))
                .into(),
        },
    )
}

/// [`layout`] with the page names and the graph title of `t`.
pub fn layout_in(t: Lang) -> DeviceLayout {
    let select = || CellParam::Select {
        key: ENV_OP,
        count: OPERATORS as u8,
    };
    let param = |key: &str| CellParam::Id(id(key));
    let mut cells = Vec::new();
    // The overlay first: it lies below the knobs and faders that cover it.
    cells.push(Cell::span(
        0,
        0,
        OPERATORS as u8,
        3,
        WidgetKind::ColumnSelect,
        select(),
    ));
    for op in 1..=OPERATORS {
        let col = (op - 1) as u8;
        cells.push(pitch(col, 0, &op.to_string()));
        cells.push(
            Cell::span(
                col,
                1,
                1,
                2,
                WidgetKind::MiniFader,
                param(&format!("op{op}_level")),
            )
            .carrier(id(&format!("op{op}_output"))),
        );
    }
    cells.push(Cell::span(
        6,
        0,
        2,
        2,
        WidgetKind::FmAlgorithm,
        param("algorithm"),
    ));
    cells.push(Cell::half(
        6,
        2,
        1,
        Half::Top,
        WidgetKind::Number,
        param("algorithm"),
    ));
    cells.push(Cell::knob(7, 2, id("feedback")));
    // The voice block.
    cells.push(Cell::span(
        8,
        0,
        2,
        1,
        WidgetKind::KnobLarge,
        param("volume"),
    ));
    cells.push(Cell::knob(10, 0, id("tune")));
    cells.push(Cell::half(
        8,
        1,
        1,
        Half::Top,
        WidgetKind::Number,
        param("unison"),
    ));
    cells.push(Cell::half(
        8,
        1,
        1,
        Half::Bottom,
        WidgetKind::Number,
        param("voice_mode"),
    ));
    cells.push(Cell::knob(9, 1, id("detune")));
    cells.push(Cell::knob(10, 1, id("spread")));
    cells.push(Cell::knob(8, 2, id("glide")));
    cells.push(Cell::knob(9, 2, id("balance")));
    let operators = Page {
        name: t.page_hexa_operators().into(),
        cols: 11,
        cells,
        dividers: vec![5, 7],
    };

    let env = |key: &str| CellParam::Template(format!("op{{{ENV_OP}}}_{key}"));
    let tknob =
        |col: u8, row: u8, key: &str| Cell::span(col, row, 1, 1, WidgetKind::Knob, env(key));
    let op = format!("{{{ENV_OP}}}");
    let mut cells = vec![
        Cell::half(0, 0, 3, Half::Top, WidgetKind::Segment, select()),
        Cell::half(3, 0, 3, Half::Top, WidgetKind::Segment, env("pitch_mode")),
        Cell::half(0, 0, 2, Half::Bottom, WidgetKind::Dropdown, env("wave")),
        Cell::half(2, 0, 2, Half::Bottom, WidgetKind::Dropdown, env("type")),
        Cell::half(4, 0, 2, Half::Bottom, WidgetKind::Dropdown, env("fm_mode")),
        pitch(0, 1, &op),
    ];
    for (col, key) in [(1, "level"), (2, "feedback"), (3, "fold"), (4, "pan")] {
        cells.push(tknob(col, 1, key));
    }
    // Resonance only for a filter operator (the types after the oscillator).
    let resonance = format!("op{op}_resonance");
    cells.push(Cell::span(
        5,
        1,
        1,
        1,
        WidgetKind::Knob,
        CellParam::PerValue {
            follows: format!("op{op}_type"),
            ids: std::iter::once(None)
                .chain((1..OPERATOR_KINDS.len()).map(|_| Some(resonance.clone())))
                .collect(),
        },
    ));
    for (col, key) in [
        (0, "key_break"),
        (1, "key_left"),
        (2, "key_right"),
        (3, "key_rate"),
    ] {
        cells.push(tknob(col, 2, key));
    }
    // The voice filter: its curve over the spectrum of the filtered sound (#472).
    cells.push(Cell::graph(
        6,
        0,
        3,
        2,
        GraphBinding::new(GraphConfig::Filter)
            .bind("cutoff", "filter_cutoff")
            .bind("resonance", "filter_resonance")
            .bind("type", "filter_type")
            .bind("slope", "filter_slope")
            .bind("spectrum_enabled", "filter_analyse"),
    ));
    for (col, key) in [
        (6, "filter_resonance"),
        (7, "filter_drive"),
        (8, "filter_key"),
    ] {
        cells.push(Cell::knob(col, 2, id(key)));
    }
    cells.push(Cell::half(
        9,
        0,
        2,
        Half::Top,
        WidgetKind::Dropdown,
        param("filter_type"),
    ));
    cells.push(Cell::half(
        9,
        0,
        2,
        Half::Bottom,
        WidgetKind::Segment,
        param("filter_slope"),
    ));
    cells.push(Cell::span(
        9,
        1,
        2,
        1,
        WidgetKind::KnobLarge,
        param("filter_cutoff"),
    ));
    cells.push(Cell::half(
        9,
        2,
        2,
        Half::Bottom,
        WidgetKind::ToggleButton,
        param("filter_analyse"),
    ));
    let sound = Page {
        name: t.page_hexa_sound().into(),
        cols: 11,
        cells,
        dividers: vec![5, 8],
    };

    let envelopes = Page {
        name: t.page_hexa_envelopes().into(),
        cols: 12,
        cells: envelope_cells(t),
        dividers: vec![6],
    };

    // The FM routing grid (#460) left of the modulation matrix.
    let matrix = Page {
        name: t.page_hexa_matrix().into(),
        cols: 12,
        cells: vec![
            Cell::span(
                0,
                0,
                5,
                3,
                WidgetKind::ParamGrid,
                CellParam::Grid(routing_grid(t)),
            ),
            Cell::span(
                5,
                0,
                7,
                3,
                WidgetKind::ParamList,
                CellParam::List(route_list(t)),
            ),
        ],
        dividers: vec![4],
    };

    let effects = Page {
        name: t.page_hexa_effects().into(),
        cols: 12,
        cells: effect_cells(),
        // A line between two effects.
        dividers: vec![1, 3, 5, 7, 9],
    };

    DeviceLayout {
        pages: vec![operators, sound, envelopes, matrix, effects],
        value_tables: vec![source_table(t), target_table(t)],
    }
}

/// The Effekte page (12 columns, #463): all six effects at once, two columns each, in their
/// default order (distortion, bitcrusher, EQ, chorus, delay, reverb; the columns stay when the
/// chain order changes). The first field of an effect carries its name ([`page_label`]) and
/// shows its position in the chain („Pos. 3“); setting it swaps the effect with the one at that
/// position. A mix of 0 is off: the patch has no on/off switch. Next to the reverb the level
/// after all effects.
fn effect_cells() -> Vec<Cell> {
    use Half::{Bottom, Top};
    use WidgetKind::{Dropdown, Knob, Number};
    let cell = |col: u8, row: u8, cols: u8, half: Half, widget: WidgetKind, key: &str| {
        Cell::half(col, row, cols, half, widget, CellParam::Id(id(key)))
    };
    let knob =
        |col: u8, row: u8, key: &str| Cell::span(col, row, 1, 1, Knob, CellParam::Id(id(key)));
    let mut cells = Vec::new();
    // The position fields, one per effect, at the head of its two columns.
    for (k, col) in (0..EFFECTS).zip((0..).step_by(2)) {
        cells.push(cell(col, 0, 1, Top, Number, &format!("fx{}_pos", k + 1)));
    }
    cells.extend([
        // Distortion.
        cell(0, 0, 2, Bottom, Dropdown, "dist_type"),
        knob(0, 1, "dist_mix"),
        knob(1, 1, "dist_drive"),
        knob(0, 2, "dist_tone"),
        // Bitcrusher.
        knob(2, 1, "crush_mix"),
        knob(3, 1, "crush_bits"),
        knob(2, 2, "crush_rate"),
        // EQ: the mid's width and the two shelf corners as numbers, the gains as knobs.
        cell(5, 0, 1, Top, Number, "eq_mid_q"),
        cell(4, 0, 1, Bottom, Number, "eq_low_freq"),
        cell(5, 0, 1, Bottom, Number, "eq_high_freq"),
        knob(4, 1, "eq_low"),
        knob(5, 1, "eq_high"),
        knob(4, 2, "eq_mid"),
        knob(5, 2, "eq_mid_freq"),
        // Chorus.
        knob(6, 1, "chorus_mix"),
        knob(7, 1, "chorus_rate"),
        knob(6, 2, "chorus_depth"),
        knob(7, 2, "chorus_delay"),
        // Delay.
        cell(8, 0, 2, Bottom, Dropdown, "delay_mode"),
        knob(8, 1, "delay_mix"),
        knob(9, 1, "delay_time"),
        knob(8, 2, "delay_feedback"),
        knob(9, 2, "delay_damping"),
        // Reverb, and the level after all effects.
        cell(11, 0, 1, Top, Number, "fx_level"),
        knob(10, 1, "reverb_mix"),
        knob(11, 1, "reverb_time"),
        knob(10, 2, "reverb_pre_delay"),
        knob(11, 2, "reverb_damping"),
    ]);
    cells
}

/// The context values of the envelope dropdown (`{env_view}`): the operator envelopes, then the
/// modulation envelopes, each the prefix of the envelope's parameters (`op2_attack`,
/// `env3_attack`).
pub const ENVELOPE_VIEWS: [&str; OPERATORS + MAX_ENVELOPES] = [
    "op1", "op2", "op3", "op4", "op5", "op6", "env1", "env2", "env3", "env4", "env5", "env6",
    "env7", "env8",
];

/// The title of the envelope graph in `t` while it shows entry `view` of [`ENVELOPE_VIEWS`]:
/// „Op 2 · Amplitude“, „Mod 3 · Hüllkurve“.
pub fn envelope_title(t: Lang, view: usize) -> String {
    if view < OPERATORS {
        t.graph_title_hexa_amp(view + 1)
    } else {
        t.graph_title_hexa_mod_env(view - OPERATORS + 1)
    }
}

/// The shorter name of a control on the Hüllkurven and Effekte pages.
///
/// The Hüllkurven page shows one envelope and one LFO at a time: an envelope stage without the
/// envelope's number („Attack“, the dropdown names the envelope), an LFO parameter without the
/// LFO's number („LFO-Delay“, so it differs from the envelope's delay).
///
/// The Effekte page names each effect once, on its position field („Delay“, showing „Pos. 5“),
/// and the effect's other controls below it without the effect's name („Mix“, „Zeit“). The level
/// after all effects keeps its name.
///
/// `None` for the other parameters, which keep their full name.
pub fn page_label(t: Lang, field: Field) -> Option<String> {
    match field {
        Field::Op(_, OpField::Env(stage)) | Field::Env(_, stage) => {
            Some((stage.spec().name)(t).to_owned())
        }
        Field::Lfo(_, LfoField::Amount) => Some(t.label_hexa_lfo_amount().to_owned()),
        Field::Lfo(_, f) => Some(t.label_hexa_lfo_control((f.spec().name)(t))),
        Field::Fx(f) => {
            let effect = f.effect()?;
            Some(match f {
                FxField::Fx1Pos
                | FxField::Fx2Pos
                | FxField::Fx3Pos
                | FxField::Fx4Pos
                | FxField::Fx5Pos
                | FxField::Fx6Pos => effect_name(t, effect).to_owned(),
                _ => (f.spec().name)(t).to_owned(),
            })
        }
        _ => None,
    }
}

/// The context values of the LFO dropdown (`{lfo_view}`), the LFO's number (`lfo3_rate`).
pub const LFO_VIEWS: [&str; MAX_LFOS] = ["1", "2", "3", "4", "5", "6", "7", "8"];

/// The entries of the envelope and LFO dropdowns in one language.
struct ViewOptions {
    envelopes: Vec<(&'static str, &'static str)>,
    lfos: Vec<(&'static str, &'static str)>,
}

/// The dropdown entries in `t` ("Op 2", "Mod 3", "LFO 1"), made once per language: a
/// [`CellParam::Choice`] takes static texts.
fn view_options(t: Lang) -> &'static ViewOptions {
    static OPTIONS: [OnceLock<ViewOptions>; Lang::ALL.len()] =
        [const { OnceLock::new() }; Lang::ALL.len()];
    let text = |s: String| -> &'static str { Box::leak(s.into_boxed_str()) };
    OPTIONS[t as usize].get_or_init(|| ViewOptions {
        envelopes: ENVELOPE_VIEWS
            .iter()
            .enumerate()
            .map(|(i, &value)| {
                let label = if i < OPERATORS {
                    t.label_hexa_op(i + 1)
                } else {
                    t.label_hexa_mod_env(i - OPERATORS + 1)
                };
                (value, text(label))
            })
            .collect(),
        lfos: LFO_VIEWS
            .iter()
            .enumerate()
            .map(|(i, &value)| (value, text(t.label_hexa_lfo(i + 1))))
            .collect(),
    })
}

/// The Hüllkurven page (12 columns, #461): on the left the envelope the dropdown chooses (an
/// operator's or a modulation envelope; choosing an operator anywhere chooses "Op n" here), with
/// its graph, loop, the three curves and below delay, attack, hold, decay, sustain and release;
/// on the right the LFO the second dropdown chooses, with its shape graph (delay and fade
/// drawn), shape, key sync and below rate, delay, fade, phase and amount.
fn envelope_cells(t: Lang) -> Vec<Cell> {
    use WidgetKind::{Dropdown, Knob, ToggleButton};
    let options = view_options(t);
    let env = |key: &str| CellParam::Template(format!("{{{ENV_VIEW}}}_{key}"));
    let lfo = |key: &str| CellParam::Template(format!("lfo{{{LFO_VIEW}}}_{key}"));
    let mut cells = vec![
        Cell::graph(
            0,
            0,
            4,
            2,
            GraphBinding::new(GraphConfig::Envelope)
                .titled(format!("{{{ENV_VIEW}_label}}"))
                .bind("attack", format!("{{{ENV_VIEW}}}_attack"))
                .bind("decay", format!("{{{ENV_VIEW}}}_decay"))
                .bind("sustain", format!("{{{ENV_VIEW}}}_sustain"))
                .bind("release", format!("{{{ENV_VIEW}}}_release")),
        ),
        Cell::half(
            4,
            0,
            3,
            Half::Top,
            Dropdown,
            CellParam::Choice {
                key: ENV_VIEW,
                label: t.label_hexa_envelope_view(),
                options: options.envelopes.clone(),
                headings: vec![
                    (0, t.label_hexa_heading_operators()),
                    (OPERATORS as u8, t.label_hexa_heading_modulation()),
                ],
                mirrors: Some(ENV_OP),
            },
        ),
        Cell::half(4, 0, 3, Half::Bottom, ToggleButton, env("loop")),
        Cell::graph(
            7,
            0,
            3,
            2,
            GraphBinding::new(GraphConfig::LfoShape)
                .bind("shape", format!("lfo{{{LFO_VIEW}}}_shape"))
                .bind("delay", format!("lfo{{{LFO_VIEW}}}_delay"))
                .bind("fade", format!("lfo{{{LFO_VIEW}}}_fade")),
        ),
        Cell::half(
            10,
            0,
            2,
            Half::Top,
            Dropdown,
            CellParam::choice(LFO_VIEW, t.label_hexa_lfo_view(), options.lfos.clone()),
        ),
        Cell::half(10, 0, 2, Half::Bottom, Dropdown, lfo("shape")),
        Cell::half(10, 1, 2, Half::Top, ToggleButton, lfo("key")),
    ];
    let knob = |col: u8, row: u8, param: CellParam| Cell::span(col, row, 1, 1, Knob, param);
    for (col, key) in [
        (4, "attack_curve"),
        (5, "decay_curve"),
        (6, "release_curve"),
    ] {
        cells.push(knob(col, 1, env(key)));
    }
    for (col, key) in ["delay", "attack", "hold", "decay", "sustain", "release"]
        .into_iter()
        .enumerate()
    {
        cells.push(knob(col as u8, 2, env(key)));
    }
    for (col, key) in ["rate", "delay", "fade", "phase", "amount"]
        .into_iter()
        .enumerate()
    {
        cells.push(knob(7 + col as u8, 2, lfo(key)));
    }
    cells
}
