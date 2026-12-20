//! Kessel's parameters (concept §5.2): one table that gives every parameter its stable string id,
//! its object and its slot in the object's block of [`BLOCK`] slots.
//!
//! A parameter has three numbers besides its string id, and they differ:
//!
//! - **Core index:** its position in the table, dense from 0 (`Spec::wire` in the device core,
//!   `Engine::set_param`). The table's order sets it.
//! - **Concept slot:** `(object, slot)`, which the DSP routes by; the concept numbers the slots of
//!   every object's block of [`BLOCK`] ([`Obj::block_start`] + slot: `kick` 0–47, `snare` 48–95 …).
//!   Within a block, slot 0 is the model switch, 1–3 tuning, pan and level, 4–19 the acoustic and
//!   20–33 the analog parameters (34–47 stay free for the FM models, #581). The toms' shared
//!   model switch is slot 0 of tom 1's block; the clap's parameters live in the snare's block.
//! - **CLAP ID:** what the bundle exports to the host, a hash of the string id (the device
//!   adapter's), independent of both.
//!
//! #580 asked for the concept numbers as parameter numbers; the device core numbers its
//! parameters densely, so Kessel keeps them as concept slots instead. Saved states, presets and
//! automation use the string ids (the host the CLAP IDs), so the table's order, and with it the
//! core index, may change between versions.

use std::sync::OnceLock;

use komponist_i18n::Lang;
use komponist_model::params::{ParamId, ParamInfo, ParamKind, Scale, Unit};

pub mod crash;
pub mod hats;
pub mod kick;
pub mod kit;
pub mod ride;
pub mod snare;
pub mod tom;

/// Slots per object block.
pub const BLOCK: usize = 48;

/// The objects of the kit, in block order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Obj {
    Kick,
    Snare,
    Tom1,
    Tom2,
    Tom3,
    Hats,
    Ride,
    Crash,
    Kit,
}

impl Obj {
    /// Every object in block order.
    pub const ALL: [Obj; 9] = [
        Obj::Kick,
        Obj::Snare,
        Obj::Tom1,
        Obj::Tom2,
        Obj::Tom3,
        Obj::Hats,
        Obj::Ride,
        Obj::Crash,
        Obj::Kit,
    ];

    /// The concept number of the object's first slot (`kick` 0, `snare` 48 … `kit` 384).
    pub fn block_start(self) -> usize {
        self as usize * BLOCK
    }

    /// The prefix of the object's parameter ids.
    pub fn prefix(self) -> &'static str {
        match self {
            Obj::Kick => "kick",
            Obj::Snare => "snare",
            Obj::Tom1 => "tom1",
            Obj::Tom2 => "tom2",
            Obj::Tom3 => "tom3",
            Obj::Hats => "hats",
            Obj::Ride => "ride",
            Obj::Crash => "crash",
            Obj::Kit => "kit",
        }
    }
}

/// Slots every component shares.
pub mod common {
    /// The model switch (Akustisch · Analog · FM); the toms' is in tom 1's block.
    pub const MODEL: usize = 0;
    pub const TUNE: usize = 1;
    pub const PAN: usize = 2;
    pub const LEVEL: usize = 3;
    /// The first acoustic slot.
    pub const ACOUSTIC: usize = 4;
    /// The first analog slot.
    pub const ANALOG: usize = 20;
    /// The first FM slot.
    pub const FM: usize = 34;
}

/// One row of the table.
pub struct Def {
    pub obj: Obj,
    pub slot: usize,
    /// The parameter; its name is the full one (part and parameter, „Bassdrum Stimmung“) for
    /// automation lanes and the host's parameter list.
    pub info: ParamInfo,
    /// The short name the card shows under the part's tab („Stimmung“).
    pub short: String,
}

/// The part a parameter belongs to, as its full name starts.
fn part_name(t: Lang, obj: Obj, id: &str) -> String {
    match obj {
        Obj::Kick => t.page_kessel_kick().to_owned(),
        Obj::Snare if id.starts_with("clap_") => t.label_kessel_clap().to_owned(),
        Obj::Snare => t.page_kessel_snare().to_owned(),
        Obj::Tom1 if id == "toms_model" => t.page_kessel_toms().to_owned(),
        Obj::Tom1 => "Tom 1".to_owned(),
        Obj::Tom2 => "Tom 2".to_owned(),
        Obj::Tom3 => "Tom 3".to_owned(),
        Obj::Hats => t.page_kessel_hats().to_owned(),
        Obj::Ride => t.page_kessel_ride().to_owned(),
        Obj::Crash => t.page_kessel_crash().to_owned(),
        Obj::Kit => t.page_kessel_kit().to_owned(),
    }
}

/// Models in the order of the plain values of a part's model parameter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ModelKind {
    Acoustic,
    Analog,
    Fm,
}

impl ModelKind {
    pub(crate) const ALL: [Self; 3] = [Self::Acoustic, Self::Analog, Self::Fm];
    pub(crate) const COUNT: usize = Self::ALL.len();

    pub(crate) const fn index(self) -> usize {
        self as usize
    }

    pub(crate) fn from_plain(value: f32) -> Self {
        Self::ALL
            .get(value.round() as usize)
            .copied()
            .unwrap_or(Self::Acoustic)
    }
}

fn pct(id: ParamId, name: &str, default: f64) -> ParamInfo {
    ParamInfo::new(id, name, ParamKind::lin(0.0, 1.0), default).unit(Unit::Percent)
}

fn signed(id: ParamId, name: &str, default: f64) -> ParamInfo {
    ParamInfo::new(id, name, ParamKind::lin(-1.0, 1.0), default).unit(Unit::Percent)
}

fn seconds(id: ParamId, name: &str, min: f64, max: f64, default: f64) -> ParamInfo {
    ParamInfo::new(id, name, ParamKind::scaled(min, max, Scale::Log), default).unit(Unit::S)
}

fn millis(id: ParamId, name: &str, min: f64, max: f64, default: f64) -> ParamInfo {
    ParamInfo::new(id, name, ParamKind::scaled(min, max, Scale::Log), default).unit(Unit::Ms)
}

fn semitones(id: ParamId, name: &str, range: f64, default: f64) -> ParamInfo {
    ParamInfo::new(id, name, ParamKind::lin(-range, range), default).unit(Unit::Semitones)
}

fn hertz(id: ParamId, name: &str, min: f64, max: f64, default: f64) -> ParamInfo {
    ParamInfo::new(id, name, ParamKind::scaled(min, max, Scale::Log), default).unit(Unit::Hz)
}

fn level(id: ParamId, name: &str) -> ParamInfo {
    ParamInfo::new(id, name, ParamKind::scaled(-24.0, 6.0, Scale::Db), 0.0).unit(Unit::Db)
}

fn choice(id: ParamId, name: &str, options: Vec<&str>, default: f64) -> ParamInfo {
    ParamInfo::new(
        id,
        name,
        ParamKind::Enum(options.into_iter().map(str::to_owned).collect()),
        default,
    )
}

/// A size in inches with half-inch steps.
fn inches(id: ParamId, name: &str, min: f64, max: f64, default: f64) -> ParamInfo {
    ParamInfo::new(
        id,
        name,
        ParamKind::Float {
            min,
            max,
            scale: Scale::Lin,
            steps: ((max - min) * 2.0) as u32,
        },
        default,
    )
    .formatted(|v| {
        if v.fract().abs() < 1e-6 {
            format!("{v:.0}″")
        } else {
            format!("{v:.1}″")
        }
    })
}

/// The model switch's choice names.
pub fn model_names(t: Lang) -> Vec<&'static str> {
    vec![
        t.choice_kessel_model_acoustic(),
        t.choice_kessel_model_analog(),
        t.choice_kessel_model_fm(),
    ]
}

/// The parameter table in language `t`: the parts in block order, each in its own module
/// with its slots.
pub fn table(t: Lang) -> Vec<Def> {
    let mut table = Table {
        t,
        defs: Vec::with_capacity(140),
    };
    table.kick();
    table.snare();
    table.toms();
    table.hats();
    table.ride();
    table.crash();
    table.kit();
    table.defs
}

/// The table while its parts declare their rows.
struct Table {
    t: Lang,
    defs: Vec<Def>,
}

impl Table {
    /// Adds parameter `info` of `obj` at `slot`; its name becomes the full one, the given name
    /// the card's short one.
    fn push(&mut self, obj: Obj, slot: usize, mut info: ParamInfo) {
        let t = self.t;
        let short = std::mem::take(&mut info.name);
        info.name = t.param_kessel_qualified(part_name(t, obj, info.id.as_str()), &short);
        self.defs.push(Def {
            obj,
            slot,
            info,
            short,
        })
    }

    /// The tuning, pan and level every component has.
    fn shared(&mut self, obj: Obj) {
        let t = self.t;
        self.push(
            obj,
            common::TUNE,
            semitones(id(obj, "tune"), t.param_kessel_tuning(), 12.0, 0.0),
        );
        self.push(
            obj,
            common::PAN,
            ParamInfo::new(
                id(obj, "pan"),
                t.param_pan(),
                ParamKind::scaled(-1.0, 1.0, Scale::Pan),
                0.0,
            ),
        );
        self.push(
            obj,
            common::LEVEL,
            level(id(obj, "level"), t.param_kessel_level()),
        );
    }
}

/// The id `<prefix>_<what>` of a parameter of `obj`.
fn id(obj: Obj, what: &str) -> ParamId {
    ParamId::new(format!("{}_{what}", obj.prefix()))
}

/// A model switch with id `key`.
fn model(t: Lang, key: ParamId) -> ParamInfo {
    choice(key, t.param_kessel_model(), model_names(t), 0.0)
}

fn fm_ratio(t: Lang, o: Obj, stepped: bool, default: f64) -> ParamInfo {
    let kind = if stepped {
        ParamKind::Float {
            min: 0.5,
            max: 4.0,
            scale: Scale::Lin,
            steps: 7,
        }
    } else {
        ParamKind::lin(0.5, 4.0)
    };
    ParamInfo::new(id(o, "fm_ratio"), t.label_kessel_fm_ratio(), kind, default)
}

fn fm_index(t: Lang, o: Obj, default: f64) -> ParamInfo {
    ParamInfo::new(
        id(o, "fm_index"),
        t.label_kessel_fm_modulation(),
        ParamKind::lin(0.0, 6.0),
        default,
    )
}

/// The parameters in language `t`, by core index.
pub fn params(t: Lang) -> Vec<ParamInfo> {
    table(t).into_iter().map(|d| d.info).collect()
}

/// The short card name of every parameter in language `t`: `(id, name)`, by core index.
pub fn short_names(t: Lang) -> Vec<(String, String)> {
    table(t)
        .into_iter()
        .map(|d| (d.info.id.as_str().to_owned(), d.short))
        .collect()
}

/// The text the card shows for every parameter in language `t`, `(id, text)` by core index: the
/// short name, or a shorter one where the short name does not fit one cell (52 points of
/// `type.device-label`). The part's tab names the rest.
pub fn card_names(t: Lang) -> Vec<(String, String)> {
    short_names(t)
        .into_iter()
        .map(|(id, short)| {
            let card = card_text(t, &id).map_or(short, str::to_owned);
            (id, card)
        })
        .collect()
}

/// The card's text for `id` where its short name is too wide for one cell, else `None`.
fn card_text(t: Lang, id: &str) -> Option<&'static str> {
    Some(match id {
        "kit_tune" => t.param_kessel_tuning(),
        "kit_room_size" => t.param_kessel_size(),
        "kit_overheads" => t.label_kessel_card_overheads(),
        "kit_resonance" | "hats_analog_reso" => t.label_kessel_card_resonance(),
        "kick_reso_head" => t.label_kessel_card_reso_head(),
        "kick_reso_tune" => t.label_kessel_card_reso_tuning(),
        "kick_shell" => t.label_kessel_card_shell_ring(),
        _ if id.ends_with("_fm_index") => t.label_kessel_card_fm_modulation(),
        _ if id.ends_with("_fm_feedback") => t.label_kessel_card_fm_feedback(),
        "snare_fm_noise_decay" => t.label_kessel_card_noise_decay(),
        "kick_fm_mod_decay" => t.label_kessel_card_fm_mod_decay(),
        "kick_mic" => t.label_kessel_card_mic(),
        "snare_wire_tension" => t.label_kessel_card_wire_tension(),
        "snare_rim_tone" => t.label_kessel_card_rim_tone(),
        "snare_stick" => t.label_kessel_card_stick(),
        "snare_analog_noise_decay" => t.label_kessel_card_noise_decay(),
        "clap_analog_bright" => t.label_kessel_card_clap_tone(),
        "clap_analog_decay" => t.label_kessel_card_clap_decay(),
        "hats_tip" => t.label_kessel_card_tip(),
        _ if id.ends_with("_strike") => t.label_kessel_card_strike(),
        _ if id.ends_with("_bright") => t.label_kessel_card_brightness(),
        _ => return None,
    })
}

/// What a parameter's change affects in the DSP, and so what a write of it invalidates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Effect {
    /// A part's level or pan, the kit's width, perspective or volume: only output gains and pans.
    Mix,
    /// A part's model selection, latched at its next strike.
    Model,
    /// A part's tuning: the configurations of both its models.
    Tune,
    /// A sound parameter of a part's acoustic model.
    Acoustic,
    /// A sound parameter of a part's analog model.
    Analog,
    /// The kit's tuning: the configurations of every part that caches a tuned one.
    KitTune,
    /// Read where it is used, at a strike or per block (the clap's parameters, the kit's room
    /// size, resonance and dynamics): nothing to invalidate.
    Live,
}

/// DSP routing and invalidation for one core index.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ParameterBinding {
    pub object: Obj,
    pub slot: usize,
    pub effect: Effect,
}

pub(crate) struct EngineParameters {
    pub bindings: Box<[ParameterBinding]>,
    pub defaults: [[f32; BLOCK]; Obj::ALL.len()],
}

/// DSP metadata and initial values, derived together from the parameter table on first use
/// (non-RT). Engines share this metadata and keep their own copies of the values.
pub(crate) fn engine_parameters() -> &'static EngineParameters {
    static PARAMETERS: OnceLock<EngineParameters> = OnceLock::new();
    PARAMETERS.get_or_init(|| {
        let mut defaults = [[0.0; BLOCK]; Obj::ALL.len()];
        let bindings = table(Lang::De)
            .into_iter()
            .map(|def| {
                defaults[def.obj as usize][def.slot] = def.info.default as f32;
                ParameterBinding {
                    object: def.obj,
                    slot: def.slot,
                    effect: effect(&def),
                }
            })
            .collect();
        EngineParameters { bindings, defaults }
    })
}

fn effect(def: &Def) -> Effect {
    if def.obj == Obj::Kit {
        return match def.slot {
            kit::TUNE => Effect::KitTune,
            kit::PERSPECTIVE | kit::WIDTH | kit::VOLUME | kit::ROOM | kit::OVERHEADS => Effect::Mix,
            _ => Effect::Live,
        };
    }
    match def.slot {
        common::MODEL => Effect::Model,
        common::PAN | common::LEVEL => Effect::Mix,
        common::TUNE => Effect::Tune,
        _ if def.info.id.as_str().starts_with("clap_") => Effect::Live,
        slot if slot >= common::FM => Effect::Live,
        slot if slot >= common::ANALOG => Effect::Analog,
        _ => Effect::Acoustic,
    }
}
