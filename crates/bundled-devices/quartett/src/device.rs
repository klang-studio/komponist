use komponist_device_core::{
    CatalogSpec, Preset, Spec, SpecCache,
    layout::{knob, param},
};
use komponist_i18n::Lang;
use komponist_model::{
    DeviceRole,
    params::{
        ParamInfo, ParamKind, Unit,
        layout::{Cell, DeviceLayout, Half, Page, WidgetKind},
    },
};

pub const NAME: &str = "Quartett";

pub static SPEC: Spec = Spec {
    catalog: CatalogSpec {
        id: "quartett",
        name: NAME,
        name_in: Lang::device_name_quartett,
        description_in: Some(Lang::device_description_quartett),
        role: DeviceRole::Instrument,
        features: &["instrument", "strings", "stereo"],
        vendor: "komponist",
        sidechain: false,
    },
    params,
    layout,
    presets,
    cache: SpecCache::new(),
};

// Sparse section IDs are private. The adapter passes the dense TABLE index,
// and the author IDs remain stable across both state and CLAP automation.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u16)]
pub(crate) enum Wire {
    Model = 0,
    Volume = 1,
    Dynamics = 2,
    AutoDynamics = 3,
    Tuning = 4,
    Players = 5,
    Width = 6,
    Articulation = 64,
    KeySwitches = 65,
    StringAuto = 66,
    OpenStrings = 67,
    PortamentoThreshold = 68,
    PortamentoTime = 69,
    BendRange = 70,
    Vibrato = 71,
    VibratoRate = 72,
    VibratoOnset = 73,
    TremoloRate = 74,
    TremoloSync = 75,
    SpiccatoLength = 76,
    Release = 77,
    Pressure = 128,
    ContactPoint = 129,
    BowNoise = 130,
    Attack = 131,
    Strings = 192,
    PluckPosition = 193,
    Snap = 194,
    Mute = 195,
    Resonance = 196,
    Wolf = 197,
    Body = 198,
    Perspective = 199,
}
use Wire::*;
type AuthorParam = (Wire, &'static str, fn(Lang) -> &'static str);
const TABLE: [AuthorParam; 33] = [
    (Model, "model", Lang::quartett_model),
    (Volume, "volume", Lang::quartett_volume),
    (Dynamics, "dynamics", Lang::quartett_dynamics),
    (AutoDynamics, "auto_dynamics", Lang::quartett_auto_dynamics),
    (Tuning, "tuning", Lang::quartett_tuning),
    (Players, "players", Lang::quartett_players),
    (Width, "width", Lang::quartett_width),
    (Articulation, "articulation", Lang::quartett_articulation),
    (KeySwitches, "key_switches", Lang::quartett_key_switches),
    (StringAuto, "string_auto", Lang::quartett_string_auto),
    (OpenStrings, "open_strings", Lang::quartett_open_strings),
    (
        PortamentoThreshold,
        "portamento_threshold",
        Lang::quartett_portamento_threshold,
    ),
    (
        PortamentoTime,
        "portamento_time",
        Lang::quartett_portamento_time,
    ),
    (BendRange, "bend_range", Lang::quartett_bend_range),
    (Vibrato, "vibrato", Lang::quartett_vibrato),
    (VibratoRate, "vibrato_rate", Lang::quartett_vibrato_rate),
    (VibratoOnset, "vibrato_onset", Lang::quartett_vibrato_onset),
    (TremoloRate, "tremolo_rate", Lang::quartett_tremolo_rate),
    (TremoloSync, "tremolo_sync", Lang::quartett_tremolo_sync),
    (
        SpiccatoLength,
        "spiccato_length",
        Lang::quartett_spiccato_length,
    ),
    (Release, "release", Lang::quartett_release),
    (Pressure, "pressure", Lang::quartett_pressure),
    (ContactPoint, "contact_point", Lang::quartett_contact_point),
    (BowNoise, "bow_noise", Lang::quartett_bow_noise),
    (Attack, "attack", Lang::quartett_attack),
    (Strings, "strings", Lang::quartett_strings),
    (
        PluckPosition,
        "pluck_position",
        Lang::quartett_pluck_position,
    ),
    (Snap, "snap", Lang::quartett_snap),
    (Mute, "mute", Lang::quartett_mute),
    (Resonance, "resonance", Lang::quartett_resonance),
    (Wolf, "wolf", Lang::quartett_wolf),
    (Body, "body", Lang::quartett_body),
    (Perspective, "perspective", Lang::quartett_perspective),
];
pub(crate) fn wire(index: usize) -> Option<Wire> {
    TABLE.get(index).map(|p| p.0)
}
pub fn group_params(block: u16) -> impl Iterator<Item = &'static str> {
    TABLE
        .iter()
        .filter(move |(wire, _, _)| {
            (*wire as u16) / 64 == block && !matches!(wire, KeySwitches | BendRange)
        })
        .map(|row| row.1)
}
fn params(t: Lang) -> Vec<ParamInfo> {
    let choice =
        |labels: &[&str]| ParamKind::Enum(labels.iter().map(|name| (*name).to_owned()).collect());
    TABLE
        .into_iter()
        .map(|(wire, id, label)| {
            let (kind, default, unit) = match wire {
                Model => (
                    choice(&[
                        t.quartett_model_choice_0(),
                        t.quartett_model_choice_1(),
                        t.quartett_model_choice_2(),
                        t.quartett_model_choice_3(),
                    ]),
                    0.0,
                    Unit::None,
                ),
                Volume => (ParamKind::lin(-60.0, 6.0), 0.0, Unit::Db),
                Dynamics => (ParamKind::lin(0.0, 1.0), 0.5, Unit::Percent),
                AutoDynamics => (ParamKind::Bool, 1.0, Unit::None),
                Tuning => (ParamKind::lin(415.0, 466.0), 440.0, Unit::Hz),
                Players => (
                    choice(&[t.quartett_players_choice_0(), t.quartett_players_choice_1()]),
                    0.0,
                    Unit::None,
                ),
                Width => (ParamKind::lin(0.0, 1.0), 1.0, Unit::Percent),
                Articulation => (
                    choice(&[
                        t.quartett_articulation_choice_0(),
                        t.quartett_articulation_choice_1(),
                        t.quartett_articulation_choice_2(),
                        t.quartett_articulation_choice_3(),
                        t.quartett_articulation_choice_4(),
                        t.quartett_articulation_choice_5(),
                    ]),
                    0.0,
                    Unit::None,
                ),
                KeySwitches => (ParamKind::Bool, 0.0, Unit::None),
                StringAuto => (
                    choice(&[
                        t.quartett_string_auto_choice_0(),
                        t.quartett_string_auto_choice_1(),
                        t.quartett_string_auto_choice_2(),
                        t.quartett_string_auto_choice_3(),
                        t.quartett_string_auto_choice_4(),
                    ]),
                    0.0,
                    Unit::None,
                ),
                OpenStrings => (
                    choice(&[
                        t.quartett_open_strings_choice_0(),
                        t.quartett_open_strings_choice_1(),
                    ]),
                    0.0,
                    Unit::None,
                ),
                PortamentoThreshold => (ParamKind::Int { min: 0, max: 127 }, 40.0, Unit::None),
                PortamentoTime => (ParamKind::lin(0.0, 500.0), 120.0, Unit::Ms),
                BendRange => (ParamKind::Int { min: 1, max: 12 }, 2.0, Unit::Semitones),
                Vibrato => (ParamKind::lin(0.0, 1.0), 0.6, Unit::Percent),
                VibratoRate => (ParamKind::lin(4.5, 7.0), 5.8, Unit::Hz),
                VibratoOnset => (ParamKind::lin(0.0, 1500.0), 250.0, Unit::Ms),
                TremoloRate => (ParamKind::lin(2.0, 16.0), 7.0, Unit::Hz),
                TremoloSync => (
                    choice(&[
                        t.quartett_tremolo_sync_choice_0(),
                        t.quartett_tremolo_sync_choice_1(),
                        t.quartett_tremolo_sync_choice_2(),
                    ]),
                    0.0,
                    Unit::None,
                ),
                SpiccatoLength => (ParamKind::lin(30.0, 250.0), 90.0, Unit::Ms),
                Release => (
                    choice(&[
                        t.quartett_release_choice_0(),
                        t.quartett_release_choice_1(),
                        t.quartett_release_choice_2(),
                    ]),
                    1.0,
                    Unit::None,
                ),
                Pressure => (ParamKind::lin(-1.0, 1.0), 0.0, Unit::None),
                ContactPoint => (ParamKind::lin(-1.0, 1.0), 0.0, Unit::None),
                BowNoise => (ParamKind::lin(0.0, 2.0), 1.0, Unit::None),
                Attack => (ParamKind::lin(0.0, 2.0), 1.0, Unit::None),
                Strings => (
                    choice(&[
                        t.quartett_strings_choice_0(),
                        t.quartett_strings_choice_1(),
                        t.quartett_strings_choice_2(),
                    ]),
                    1.0,
                    Unit::None,
                ),
                PluckPosition => (ParamKind::lin(0.05, 0.5), 0.2, Unit::None),
                Snap => (ParamKind::lin(0.0, 1.0), 0.0, Unit::Percent),
                Mute => (ParamKind::Bool, 0.0, Unit::None),
                Resonance => (ParamKind::lin(0.0, 1.0), 1.0, Unit::Percent),
                Wolf => (ParamKind::lin(0.0, 1.0), 0.2, Unit::Percent),
                Body => (ParamKind::lin(-1.0, 1.0), 0.0, Unit::None),
                Perspective => (
                    choice(&[
                        t.quartett_perspective_choice_0(),
                        t.quartett_perspective_choice_1(),
                        t.quartett_perspective_choice_2(),
                    ]),
                    1.0,
                    Unit::None,
                ),
            };
            ParamInfo::new(id, label(t), kind, default).unit(unit)
        })
        .collect()
}
fn layout(t: Lang) -> DeviceLayout {
    let mut play = Vec::new();
    let mut body = Vec::new();
    for (wire, id, _) in TABLE {
        let (cells, col, row) = match wire {
            Model => (&mut play, 0, 0),
            Articulation => (&mut play, 2, 0),
            Players => (&mut play, 4, 0),
            StringAuto => (&mut play, 0, 1),
            OpenStrings => (&mut play, 2, 1),
            Release => (&mut play, 4, 1),
            TremoloSync => (&mut play, 6, 0),
            AutoDynamics => (&mut play, 6, 1),
            Strings => (&mut body, 0, 0),
            Perspective => (&mut body, 2, 0),
            Mute => (&mut body, 4, 0),
            KeySwitches => (&mut body, 6, 0),
            _ => continue,
        };
        let kind = if matches!(wire, AutoDynamics | Mute | KeySwitches) {
            WidgetKind::ToggleButton
        } else {
            WidgetKind::Dropdown
        };
        cells.push(Cell::half(
            col,
            0,
            2,
            if row == 0 { Half::Top } else { Half::Bottom },
            kind,
            param(id),
        ));
    }
    let knobs = |cells: &mut Vec<Cell>, row, wires: &[Wire]| {
        for (col, wire) in wires.iter().enumerate() {
            let id = TABLE.iter().find(|p| p.0 == *wire).unwrap().1;
            cells.push(knob(col as u8, row, id));
        }
    };
    knobs(
        &mut play,
        1,
        &[
            Volume,
            Dynamics,
            Vibrato,
            VibratoRate,
            VibratoOnset,
            PortamentoThreshold,
            PortamentoTime,
        ],
    );
    knobs(
        &mut play,
        2,
        &[
            Pressure,
            ContactPoint,
            BowNoise,
            Attack,
            TremoloRate,
            SpiccatoLength,
        ],
    );
    knobs(
        &mut body,
        1,
        &[
            Tuning,
            BendRange,
            Width,
            Resonance,
            Wolf,
            Body,
            PluckPosition,
            Snap,
        ],
    );
    DeviceLayout::paged(vec![
        Page {
            name: t.quartett_play().into(),
            cols: 8,
            cells: play,
            dividers: vec![],
        },
        Page {
            name: t.quartett_corpus().into(),
            cols: 8,
            cells: body,
            dividers: vec![],
        },
    ])
}
fn presets() -> &'static [Preset] {
    static PRESETS: [Preset; 12] = [
        Preset::new("Violin Solo", &[]),
        Preset::new(
            "Baroque Violin",
            &[
                ("tuning", 415.0),
                ("vibrato", 0.18),
                ("vibrato_onset", 420.0),
                ("attack", 0.8),
                ("strings", 0.0),
            ],
        ),
        Preset::new(
            "Fiddle",
            &[
                ("vibrato", 0.2),
                ("bow_noise", 1.2),
                ("attack", 1.2),
                ("strings", 2.0),
                ("perspective", 0.0),
            ],
        ),
        Preset::new(
            "Ponticello Tremolo",
            &[("articulation", 2.0), ("contact_point", 0.45)],
        ),
        Preset::new(
            "Viola Warm",
            &[
                ("model", 1.0),
                ("vibrato_rate", 5.1),
                ("contact_point", -0.25),
            ],
        ),
        Preset::new("Cello Solo", &[("model", 2.0), ("wolf", 0.6)]),
        Preset::new(
            "Cello Pizzicato",
            &[("model", 2.0), ("articulation", 3.0), ("wolf", 0.6)],
        ),
        Preset::new(
            "Cello Harmonics",
            &[
                ("model", 2.0),
                ("articulation", 5.0),
                ("vibrato", 0.0),
                ("wolf", 0.6),
            ],
        ),
        Preset::new(
            "Jazz Bass",
            &[
                ("model", 3.0),
                ("articulation", 3.0),
                ("release", 2.0),
                ("snap", 0.1),
                ("perspective", 0.0),
            ],
        ),
        Preset::new("Bass Arco", &[("model", 3.0)]),
        Preset::new(
            "Con Sordino",
            &[("volume", -3.0), ("mute", 1.0), ("perspective", 2.0)],
        ),
        Preset::new(
            "Quartet Desk",
            &[("model", 2.0), ("players", 1.0), ("wolf", 0.6)],
        ),
    ];
    &PRESETS
}
