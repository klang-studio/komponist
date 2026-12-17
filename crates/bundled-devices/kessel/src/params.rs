//! Kessel's parameters (concept §5.2): one table that gives every parameter its stable string id,
//! its object and its slot in the object's block of [`BLOCK`] slots.
//!
//! The device core's wire id is the dense index into the parameter list, so the wire ids are
//! not the concept's numbers (`kick` 0–47, `snare` 48–95 …): the table keeps the concept's blocks
//! as `(object, slot)` instead, which the DSP routes by. Within a block, slot 0 is the model
//! switch, 1–3 tuning, pan and level, 4–19 the acoustic and 20–33 the analog parameters (34–47
//! stay free for the FM models, #581). The toms' shared model switch is slot 0 of tom 1's block;
//! the clap's parameters live in the snare's block. Saved states, presets and automation use the
//! string ids, so the order of the table may change between versions.

use komponist_i18n::Lang;
use komponist_model::params::{ParamId, ParamInfo, ParamKind, Scale, Unit};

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

    /// The concept's first wire number of the object's block (`kick` 0, `snare` 48 … `kit` 384).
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
    /// The model switch (Akustisch · Analog); the toms' is in tom 1's block.
    pub const MODEL: usize = 0;
    pub const TUNE: usize = 1;
    pub const PAN: usize = 2;
    pub const LEVEL: usize = 3;
    /// The first acoustic slot.
    pub const ACOUSTIC: usize = 4;
    /// The first analog slot.
    pub const ANALOG: usize = 20;
}

/// The kick's slots.
pub mod kick {
    pub const SIZE: usize = 4;
    pub const DROP: usize = 5;
    pub const HEAD: usize = 6;
    pub const RESO_HEAD: usize = 7;
    pub const RESO_TUNE: usize = 8;
    pub const DAMPING: usize = 9;
    pub const SHELL: usize = 10;
    pub const BEATER: usize = 11;
    pub const STRIKE: usize = 12;
    pub const MIC: usize = 13;
    pub const A_CLICK: usize = 20;
    pub const A_DECAY: usize = 21;
    pub const A_DEPTH: usize = 22;
    pub const A_TIME: usize = 23;
    pub const A_DRIVE: usize = 24;
    pub const A_TONE: usize = 25;
}

/// The snare's slots, with the clap's.
pub mod snare {
    pub const SIZE: usize = 4;
    pub const DEPTH: usize = 5;
    pub const HEAD: usize = 6;
    pub const OVERTONES: usize = 7;
    pub const DAMPING: usize = 8;
    pub const SHELL: usize = 9;
    pub const WIRE_TENSION: usize = 10;
    pub const WIRES: usize = 11;
    pub const RIM: usize = 12;
    pub const STICK: usize = 13;
    pub const STRIKE: usize = 14;
    pub const CLAP_HANDS: usize = 15;
    pub const CLAP_SPREAD: usize = 16;
    pub const CLAP_CAVITY: usize = 17;
    pub const A_INTERVAL: usize = 20;
    pub const A_DECAY: usize = 21;
    pub const A_NOISE: usize = 22;
    pub const A_NOISE_DECAY: usize = 23;
    pub const A_BRIGHT: usize = 24;
    pub const A_CLAP_SPREAD: usize = 25;
    pub const A_CLAP_BRIGHT: usize = 26;
    pub const A_CLAP_DECAY: usize = 27;
}

/// A tom's slots (each tom has its own block; the model switch is tom 1's).
pub mod tom {
    pub const DROP: usize = 4;
    pub const DAMPING: usize = 5;
    pub const DECAY: usize = 6;
    pub const STRIKE: usize = 7;
    pub const ATTACK: usize = 8;
    pub const A_DECAY: usize = 20;
    pub const A_DEPTH: usize = 21;
    pub const A_TIME: usize = 22;
    pub const A_NOISE: usize = 23;
}

/// The hi-hat's slots.
pub mod hats {
    pub const OPENING: usize = 4;
    pub const PRESSURE: usize = 5;
    pub const PEDAL: usize = 6;
    pub const TIP: usize = 7;
    pub const DECAY: usize = 8;
    pub const BRIGHT: usize = 9;
    pub const A_SPREAD: usize = 20;
    pub const A_BRIGHT: usize = 21;
    pub const A_RESO: usize = 22;
    pub const A_CLOSED: usize = 23;
    pub const A_OPEN: usize = 24;
}

/// The ride's slots.
pub mod ride {
    pub const BELL: usize = 4;
    pub const RIVETS: usize = 5;
    pub const DECAY: usize = 6;
    pub const BRIGHT: usize = 7;
    pub const A_SPREAD: usize = 20;
    pub const A_BELL: usize = 21;
    pub const A_BRIGHT: usize = 22;
    pub const A_DECAY: usize = 23;
}

/// The crash's slots.
pub mod crash {
    pub const DECAY: usize = 4;
    pub const BRIGHT: usize = 5;
    pub const ATTACK: usize = 6;
    pub const A_SPREAD: usize = 20;
    pub const A_NOISE: usize = 21;
    pub const A_BRIGHT: usize = 22;
    pub const A_DECAY: usize = 23;
}

/// The kit bus's slots (block `kit`).
pub mod kit {
    pub const TUNE: usize = 0;
    pub const DYNAMICS: usize = 1;
    pub const PERSPECTIVE: usize = 2;
    pub const OVERHEADS: usize = 3;
    pub const WIDTH: usize = 4;
    pub const ROOM: usize = 5;
    pub const ROOM_SIZE: usize = 6;
    pub const RESONANCE: usize = 7;
    pub const VOLUME: usize = 8;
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

/// The model switch's choices, by index.
pub const ACOUSTIC: usize = 0;
pub const ANALOG: usize = 1;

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
    ]
}

/// The parameter table in language `t`.
pub fn table(t: Lang) -> Vec<Def> {
    let mut d: Vec<Def> = Vec::with_capacity(140);
    let mut push = |obj: Obj, slot: usize, mut info: ParamInfo| {
        let short = std::mem::take(&mut info.name);
        info.name = t.param_kessel_qualified(part_name(t, obj, info.id.as_str()), &short);
        d.push(Def {
            obj,
            slot,
            info,
            short,
        })
    };
    let id = |obj: Obj, what: &str| ParamId::new(format!("{}_{what}", obj.prefix()));
    let model = |key: ParamId| choice(key, t.param_kessel_model(), model_names(t), 0.0);
    let shared = |push: &mut dyn FnMut(Obj, usize, ParamInfo), obj: Obj| {
        push(
            obj,
            common::TUNE,
            semitones(id(obj, "tune"), t.param_kessel_tuning(), 12.0, 0.0),
        );
        push(
            obj,
            common::PAN,
            ParamInfo::new(
                id(obj, "pan"),
                t.param_pan(),
                ParamKind::scaled(-1.0, 1.0, Scale::Pan),
                0.0,
            ),
        );
        push(
            obj,
            common::LEVEL,
            level(id(obj, "level"), t.param_kessel_level()),
        );
    };

    // Kick.
    let o = Obj::Kick;
    push(o, common::MODEL, model(id(o, "model")));
    shared(&mut push, o);
    push(
        o,
        kick::SIZE,
        inches(id(o, "size"), t.param_kessel_size(), 16.0, 26.0, 22.0),
    );
    push(
        o,
        kick::DROP,
        pct(id(o, "pitch_drop"), t.param_kessel_pitch_drop(), 0.4),
    );
    push(
        o,
        kick::HEAD,
        pct(id(o, "head"), t.param_kessel_head(), 0.5),
    );
    push(
        o,
        kick::RESO_HEAD,
        choice(
            id(o, "reso_head"),
            t.param_kessel_reso_head(),
            vec![
                t.choice_kessel_head_closed(),
                t.choice_kessel_head_ported(),
                t.choice_kessel_head_none(),
            ],
            1.0,
        ),
    );
    push(
        o,
        kick::RESO_TUNE,
        semitones(id(o, "reso_tune"), t.param_kessel_reso_tuning(), 12.0, 0.0),
    );
    push(
        o,
        kick::DAMPING,
        pct(id(o, "damping"), t.param_kessel_damping(), 0.5),
    );
    push(
        o,
        kick::SHELL,
        pct(id(o, "shell"), t.param_kessel_shell_resonance(), 0.5),
    );
    push(
        o,
        kick::BEATER,
        choice(
            id(o, "beater"),
            t.param_kessel_beater(),
            vec![
                t.choice_kessel_beater_felt(),
                t.choice_kessel_beater_wood(),
                t.choice_kessel_beater_plastic(),
            ],
            0.0,
        ),
    );
    push(
        o,
        kick::STRIKE,
        pct(id(o, "strike"), t.param_kessel_strike(), 0.15),
    );
    push(o, kick::MIC, pct(id(o, "mic"), t.param_kessel_mic(), 0.3));
    push(
        o,
        kick::A_CLICK,
        pct(id(o, "analog_click"), t.param_kessel_click(), 0.35),
    );
    push(
        o,
        kick::A_DECAY,
        seconds(
            id(o, "analog_decay"),
            t.param_kessel_decay(),
            0.05,
            3.0,
            0.65,
        ),
    );
    push(
        o,
        kick::A_DEPTH,
        ParamInfo::new(
            id(o, "analog_depth"),
            t.param_kessel_depth(),
            ParamKind::lin(0.0, 36.0),
            16.5,
        )
        .unit(Unit::Semitones),
    );
    push(
        o,
        kick::A_TIME,
        millis(id(o, "analog_time"), t.param_time(), 2.0, 200.0, 12.0),
    );
    push(
        o,
        kick::A_DRIVE,
        pct(id(o, "analog_drive"), t.param_kessel_drive(), 0.43),
    );
    push(
        o,
        kick::A_TONE,
        hertz(
            id(o, "analog_tone"),
            t.param_kessel_tone(),
            500.0,
            16000.0,
            5500.0,
        ),
    );

    // Snare and clap.
    let o = Obj::Snare;
    push(o, common::MODEL, model(id(o, "model")));
    shared(&mut push, o);
    push(
        o,
        snare::SIZE,
        inches(id(o, "size"), t.param_kessel_size(), 12.0, 14.0, 14.0),
    );
    push(
        o,
        snare::DEPTH,
        inches(id(o, "depth"), t.param_kessel_depth(), 4.0, 8.0, 5.5),
    );
    push(
        o,
        snare::HEAD,
        pct(id(o, "head"), t.param_kessel_head(), 0.4),
    );
    push(
        o,
        snare::OVERTONES,
        pct(id(o, "overtones"), t.param_kessel_overtones(), 0.5),
    );
    push(
        o,
        snare::DAMPING,
        pct(id(o, "damping"), t.param_kessel_damping(), 0.3),
    );
    push(
        o,
        snare::SHELL,
        choice(
            id(o, "shell"),
            t.param_kessel_shell(),
            vec![
                t.choice_kessel_shell_wood(),
                t.choice_kessel_shell_brass(),
                t.choice_kessel_shell_steel(),
            ],
            0.0,
        ),
    );
    push(
        o,
        snare::WIRE_TENSION,
        pct(id(o, "wire_tension"), t.param_kessel_wire_tension(), 0.55),
    );
    push(
        o,
        snare::WIRES,
        pct(id(o, "wires"), t.param_kessel_wires(), 0.5),
    );
    push(
        o,
        snare::RIM,
        pct(id(o, "rim_tone"), t.param_kessel_rim_tone(), 0.5),
    );
    push(
        o,
        snare::STICK,
        pct(id(o, "stick"), t.param_kessel_stick(), 0.5),
    );
    push(
        o,
        snare::STRIKE,
        pct(id(o, "strike"), t.param_kessel_strike(), 0.35),
    );
    push(
        o,
        snare::CLAP_HANDS,
        ParamInfo::new(
            "clap_hands",
            t.param_kessel_hands(),
            ParamKind::Int { min: 1, max: 8 },
            8.0,
        ),
    );
    push(
        o,
        snare::CLAP_SPREAD,
        ParamInfo::new(
            "clap_spread",
            t.param_kessel_spread(),
            ParamKind::lin(0.0, 120.0),
            65.0,
        )
        .unit(Unit::Ms),
    );
    push(
        o,
        snare::CLAP_CAVITY,
        pct("clap_cavity".into(), t.param_kessel_cavity(), 0.5),
    );
    push(
        o,
        snare::A_INTERVAL,
        ParamInfo::new(
            id(o, "analog_interval"),
            t.param_kessel_interval(),
            ParamKind::lin(1.2, 2.2),
            1.62,
        )
        .unit(Unit::Ratio),
    );
    push(
        o,
        snare::A_DECAY,
        seconds(
            id(o, "analog_decay"),
            t.param_kessel_decay(),
            0.03,
            1.0,
            0.14,
        ),
    );
    push(
        o,
        snare::A_NOISE,
        pct(id(o, "analog_noise"), t.param_kessel_noise(), 0.5),
    );
    push(
        o,
        snare::A_NOISE_DECAY,
        seconds(
            id(o, "analog_noise_decay"),
            t.param_kessel_noise_decay(),
            0.03,
            1.0,
            0.17,
        ),
    );
    push(
        o,
        snare::A_BRIGHT,
        signed(id(o, "analog_bright"), t.param_kessel_brightness(), 0.0),
    );
    push(
        o,
        snare::A_CLAP_SPREAD,
        millis(
            "clap_analog_spread".into(),
            t.param_kessel_spread(),
            4.0,
            25.0,
            10.0,
        ),
    );
    push(
        o,
        snare::A_CLAP_BRIGHT,
        hertz(
            "clap_analog_bright".into(),
            t.param_kessel_brightness(),
            500.0,
            4000.0,
            1150.0,
        ),
    );
    push(
        o,
        snare::A_CLAP_DECAY,
        seconds(
            "clap_analog_decay".into(),
            t.param_kessel_decay(),
            0.05,
            1.0,
            0.18,
        ),
    );

    // Toms: one shared model switch, every other parameter per tom.
    push(Obj::Tom1, common::MODEL, model("toms_model".into()));
    for (i, o) in [Obj::Tom1, Obj::Tom2, Obj::Tom3].into_iter().enumerate() {
        shared(&mut push, o);
        push(
            o,
            tom::DROP,
            pct(id(o, "pitch_drop"), t.param_kessel_pitch_drop(), 0.4),
        );
        push(
            o,
            tom::DAMPING,
            pct(id(o, "damping"), t.param_kessel_damping(), 0.3),
        );
        push(
            o,
            tom::DECAY,
            ParamInfo::new(
                id(o, "decay"),
                t.param_kessel_decay(),
                ParamKind::lin(0.25, 2.0),
                1.0,
            )
            .unit(Unit::Percent),
        );
        push(
            o,
            tom::STRIKE,
            pct(id(o, "strike"), t.param_kessel_strike(), 0.35),
        );
        push(o, tom::ATTACK, pct(id(o, "attack"), t.param_attack(), 0.5));
        push(
            o,
            tom::A_DECAY,
            seconds(
                id(o, "analog_decay"),
                t.param_kessel_decay(),
                0.05,
                3.0,
                [0.45, 0.55, 0.75][i],
            ),
        );
        push(
            o,
            tom::A_DEPTH,
            ParamInfo::new(
                id(o, "analog_depth"),
                t.param_kessel_depth(),
                ParamKind::lin(0.0, 24.0),
                6.4,
            )
            .unit(Unit::Semitones),
        );
        push(
            o,
            tom::A_TIME,
            millis(id(o, "analog_time"), t.param_time(), 2.0, 300.0, 40.0),
        );
        push(
            o,
            tom::A_NOISE,
            pct(id(o, "analog_noise"), t.param_kessel_noise(), 0.25),
        );
    }

    // Hi-hat.
    let o = Obj::Hats;
    push(o, common::MODEL, model(id(o, "model")));
    shared(&mut push, o);
    push(
        o,
        hats::OPENING,
        pct(id(o, "opening"), t.param_kessel_opening(), 1.0),
    );
    push(
        o,
        hats::PRESSURE,
        pct(id(o, "pressure"), t.param_kessel_pressure(), 0.5),
    );
    push(
        o,
        hats::PEDAL,
        pct(id(o, "pedal"), t.param_kessel_pedal(), 0.6),
    );
    push(o, hats::TIP, pct(id(o, "tip"), t.param_kessel_tip(), 0.25));
    push(
        o,
        hats::DECAY,
        ParamInfo::new(
            id(o, "decay"),
            t.param_kessel_decay(),
            ParamKind::lin(0.25, 1.0),
            1.0,
        )
        .unit(Unit::Percent),
    );
    push(
        o,
        hats::BRIGHT,
        signed(id(o, "bright"), t.param_kessel_brightness(), 0.0),
    );
    push(
        o,
        hats::A_SPREAD,
        ParamInfo::new(
            id(o, "analog_spread"),
            t.param_kessel_spread(),
            ParamKind::lin(0.5, 1.5),
            1.0,
        )
        .unit(Unit::Percent),
    );
    push(
        o,
        hats::A_BRIGHT,
        signed(id(o, "analog_bright"), t.param_kessel_brightness(), 0.0),
    );
    push(
        o,
        hats::A_RESO,
        pct(id(o, "analog_reso"), t.param_resonance(), 0.35),
    );
    push(
        o,
        hats::A_CLOSED,
        seconds(
            id(o, "analog_closed"),
            t.param_kessel_closed(),
            0.02,
            0.4,
            0.11,
        ),
    );
    push(
        o,
        hats::A_OPEN,
        seconds(id(o, "analog_open"), t.param_kessel_open(), 0.2, 3.0, 1.1),
    );

    // Ride.
    let o = Obj::Ride;
    push(o, common::MODEL, model(id(o, "model")));
    shared(&mut push, o);
    push(
        o,
        ride::BELL,
        pct(id(o, "bell"), t.param_kessel_bell(), 0.5),
    );
    push(
        o,
        ride::RIVETS,
        pct(id(o, "rivets"), t.param_kessel_rivets(), 0.0),
    );
    push(
        o,
        ride::DECAY,
        ParamInfo::new(
            id(o, "decay"),
            t.param_kessel_decay(),
            ParamKind::lin(0.25, 1.0),
            1.0,
        )
        .unit(Unit::Percent),
    );
    push(
        o,
        ride::BRIGHT,
        signed(id(o, "bright"), t.param_kessel_brightness(), 0.0),
    );
    push(
        o,
        ride::A_SPREAD,
        ParamInfo::new(
            id(o, "analog_spread"),
            t.param_kessel_spread(),
            ParamKind::lin(0.5, 1.5),
            1.0,
        )
        .unit(Unit::Percent),
    );
    push(
        o,
        ride::A_BELL,
        pct(id(o, "analog_bell"), t.param_kessel_bell(), 0.5),
    );
    push(
        o,
        ride::A_BRIGHT,
        signed(id(o, "analog_bright"), t.param_kessel_brightness(), 0.0),
    );
    push(
        o,
        ride::A_DECAY,
        seconds(id(o, "analog_decay"), t.param_kessel_decay(), 0.3, 6.0, 2.8),
    );

    // Crash.
    let o = Obj::Crash;
    push(o, common::MODEL, model(id(o, "model")));
    shared(&mut push, o);
    push(
        o,
        crash::DECAY,
        ParamInfo::new(
            id(o, "decay"),
            t.param_kessel_decay(),
            ParamKind::lin(0.25, 1.5),
            1.0,
        )
        .unit(Unit::Percent),
    );
    push(
        o,
        crash::BRIGHT,
        signed(id(o, "bright"), t.param_kessel_brightness(), 0.0),
    );
    push(
        o,
        crash::ATTACK,
        pct(id(o, "attack"), t.param_attack(), 0.5),
    );
    push(
        o,
        crash::A_SPREAD,
        ParamInfo::new(
            id(o, "analog_spread"),
            t.param_kessel_spread(),
            ParamKind::lin(0.5, 1.5),
            1.0,
        )
        .unit(Unit::Percent),
    );
    push(
        o,
        crash::A_NOISE,
        pct(id(o, "analog_noise"), t.param_kessel_noise(), 0.5),
    );
    push(
        o,
        crash::A_BRIGHT,
        signed(id(o, "analog_bright"), t.param_kessel_brightness(), 0.0),
    );
    push(
        o,
        crash::A_DECAY,
        seconds(id(o, "analog_decay"), t.param_kessel_decay(), 0.3, 6.0, 2.4),
    );

    // Kit bus.
    let o = Obj::Kit;
    push(
        o,
        kit::TUNE,
        semitones(id(o, "tune"), t.param_kessel_kit_tuning(), 12.0, 0.0),
    );
    push(
        o,
        kit::DYNAMICS,
        pct(id(o, "dynamics"), t.param_kessel_dynamics(), 0.5),
    );
    push(
        o,
        kit::PERSPECTIVE,
        choice(
            id(o, "perspective"),
            t.param_kessel_perspective(),
            vec![
                t.choice_kessel_perspective_drummer(),
                t.choice_kessel_perspective_audience(),
            ],
            0.0,
        ),
    );
    push(
        o,
        kit::OVERHEADS,
        level(id(o, "overheads"), t.param_kessel_overheads()),
    );
    push(o, kit::WIDTH, pct(id(o, "width"), t.param_width(), 0.7));
    push(o, kit::ROOM, pct(id(o, "room"), t.param_kessel_room(), 0.3));
    push(
        o,
        kit::ROOM_SIZE,
        pct(id(o, "room_size"), t.param_kessel_room_size(), 0.5),
    );
    push(
        o,
        kit::RESONANCE,
        pct(id(o, "resonance"), t.param_resonance(), 0.3),
    );
    push(o, kit::VOLUME, level(id(o, "volume"), t.param_volume()));
    d
}

/// The parameters in language `t`, in wire order.
pub fn params(t: Lang) -> Vec<ParamInfo> {
    table(t).into_iter().map(|d| d.info).collect()
}

/// The short card name of every parameter in language `t`: `(id, name)`, in wire order.
pub fn short_names(t: Lang) -> Vec<(String, String)> {
    table(t)
        .into_iter()
        .map(|d| (d.info.id.as_str().to_owned(), d.short))
        .collect()
}

/// The text the card shows for every parameter in language `t`, `(id, text)` in wire order: the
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

/// The `(object, slot)` of every wire id, in wire order.
pub fn routes() -> Vec<(Obj, usize)> {
    table(Lang::De)
        .into_iter()
        .map(|d| (d.obj, d.slot))
        .collect()
}
