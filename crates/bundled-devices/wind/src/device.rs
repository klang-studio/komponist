use komponist_device_core::{
    CatalogSpec, Preset, Spec, SpecCache,
    layout::{knob, knob_large},
};
use komponist_i18n::Lang;
use komponist_model::{
    DeviceRole,
    params::{
        ParamInfo, ParamKind, Unit,
        layout::{DeviceLayout, Page},
    },
};

pub const NAME: &str = "Wind";

pub static SPEC: Spec = Spec {
    catalog: CatalogSpec {
        id: "wind",
        name: NAME,
        name_in: Lang::device_name_wind,
        description_in: Some(Lang::device_description_wind),
        role: DeviceRole::Instrument,
        features: &["instrument", "stereo"],
        vendor: "komponist",
        sidechain: false,
    },
    params,
    layout,
    presets,
    cache: SpecCache::new(),
};

// Sparse DSP addresses. The generic adapter sends dense spec indices.
// Reserve 0 for the model selector and 128–191 for brass.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(usize)]
pub(crate) enum Wire {
    Voices = 1,
    Polyphony = 2,
    Spread = 3,
    Volume = 4,
    Tuning = 5,
    Source = 6,
    Controller = 7,
    Breath = 8,
    Curve = 9,
    Dynamics = 10,
    Swell = 11,
    Breathing = 12,
    Tongue = 13,
    Legato = 14,
    Glide = 15,
    GlideMode = 16,
    Priority = 17,
    Bend = 18,
    VibType = 19,
    Vibrato = 20,
    Rate = 21,
    Delay = 22,
    Wheel = 23,
    Noise = 24,
    Growl = 25,
    Flutter = 26,
    Intonation = 27,
    Distance = 28,
    Axis = 29,
    Room = 30,
    Width = 31,
    WwExciter = 64,
    WwSize = 65,
    WwTaper = 66,
    WwWidth = 67,
    WwColour = 68,
    WwReed = 69,
    WwOpening = 70,
    WwLip = 71,
    WwDamping = 72,
}
use Wire::*;
type AuthorParam = (Wire, &'static str, fn(Lang) -> &'static str);
const TABLE: [AuthorParam; 40] = [
    (Voices, "voices", Lang::wind_voices),
    (Polyphony, "polyphony", Lang::wind_polyphony),
    (Spread, "spread", Lang::wind_spread),
    (Volume, "volume", Lang::wind_volume),
    (Tuning, "tuning", Lang::wind_tuning),
    (Source, "source", Lang::wind_source),
    (Controller, "controller", Lang::wind_controller),
    (Breath, "breath", Lang::wind_breath),
    (Curve, "curve", Lang::wind_curve),
    (Dynamics, "dynamics", Lang::wind_dynamics),
    (Swell, "swell", Lang::wind_swell),
    (Breathing, "breathing", Lang::wind_breathing),
    (Tongue, "tongue", Lang::wind_tongue),
    (Legato, "legato", Lang::wind_legato),
    (Glide, "glide", Lang::wind_glide),
    (GlideMode, "glide_mode", Lang::wind_glide_mode),
    (Priority, "priority", Lang::wind_priority),
    (Bend, "bend", Lang::wind_bend),
    (VibType, "vib_type", Lang::wind_vib_type),
    (Vibrato, "vibrato", Lang::wind_vibrato),
    (Rate, "rate", Lang::wind_rate),
    (Delay, "delay", Lang::wind_delay),
    (Wheel, "wheel", Lang::wind_wheel),
    (Noise, "noise", Lang::wind_noise),
    (Growl, "growl", Lang::wind_growl),
    (Flutter, "flutter", Lang::wind_flutter),
    (Intonation, "intonation", Lang::wind_intonation),
    (Distance, "distance", Lang::wind_distance),
    (Axis, "axis", Lang::wind_axis),
    (Room, "room", Lang::wind_room),
    (Width, "width", Lang::wind_width),
    (WwExciter, "ww_exciter", Lang::wind_ww_exciter),
    (WwSize, "ww_size", Lang::wind_ww_size),
    (WwTaper, "ww_taper", Lang::wind_ww_taper),
    (WwWidth, "ww_width", Lang::wind_ww_width),
    (WwColour, "ww_colour", Lang::wind_ww_colour),
    (WwReed, "ww_reed", Lang::wind_ww_reed),
    (WwOpening, "ww_opening", Lang::wind_ww_opening),
    (WwLip, "ww_lip", Lang::wind_ww_lip),
    (WwDamping, "ww_damping", Lang::wind_ww_damping),
];
pub(crate) fn wire(index: usize) -> Option<Wire> {
    TABLE.get(index).map(|p| p.0)
}
pub fn group_params(group: &str) -> impl Iterator<Item = &'static str> + '_ {
    TABLE
        .iter()
        .filter(move |(wire, _, _)| match wire {
            Voices | Polyphony | Spread | Volume | Tuning | Source | Controller | Breath
            | Priority | Bend => false,
            Distance | Axis | Room | Width => group == "room",
            _ if *wire as usize >= 64 => group == "instrument",
            _ => group == "player",
        })
        .map(|row| row.1)
}
fn params(t: Lang) -> Vec<ParamInfo> {
    TABLE
        .into_iter()
        .map(|(wire, id, label)| {
            let (kind, default, unit) = match wire {
                Voices => (
                    ParamKind::Enum(vec![
                        t.wind_voices_choice_0().to_owned(),
                        t.wind_voices_choice_1().to_owned(),
                    ]),
                    0.0,
                    Unit::None,
                ),
                Polyphony => (ParamKind::Int { min: 2, max: 8 }, 8.0, Unit::None),
                Spread => (ParamKind::lin(0., 1.), 0.28, Unit::Percent),
                Volume => (ParamKind::lin(-60., 6.), -3.0, Unit::Db),
                Tuning => (ParamKind::lin(415., 466.), 440.0, Unit::Hz),
                Source => (
                    ParamKind::Enum(vec![
                        t.wind_source_choice_0().to_owned(),
                        t.wind_source_choice_1().to_owned(),
                        t.wind_source_choice_2().to_owned(),
                    ]),
                    0.0,
                    Unit::None,
                ),
                Controller => (
                    ParamKind::Enum(vec![
                        t.wind_controller_choice_0().to_owned(),
                        t.wind_controller_choice_1().to_owned(),
                        t.wind_controller_choice_2().to_owned(),
                        t.wind_controller_choice_3().to_owned(),
                        t.wind_controller_choice_4().to_owned(),
                    ]),
                    0.0,
                    Unit::None,
                ),
                Breath => (ParamKind::lin(0., 1.), 0.65, Unit::Percent),
                Curve => (ParamKind::lin(0., 1.), 0.5, Unit::Percent),
                Dynamics => (ParamKind::lin(0., 1.), 0.8, Unit::Percent),
                Swell => (ParamKind::lin(0., 1.), 0.4, Unit::Percent),
                Breathing => (ParamKind::lin(0., 1.), 0.3, Unit::Percent),
                Tongue => (ParamKind::lin(0., 1.), 0.55, Unit::Percent),
                Legato => (
                    ParamKind::Enum(vec![
                        t.wind_legato_choice_0().to_owned(),
                        t.wind_legato_choice_1().to_owned(),
                        t.wind_legato_choice_2().to_owned(),
                    ]),
                    0.0,
                    Unit::None,
                ),
                Glide => (ParamKind::lin(0., 1000.), 85.0, Unit::Ms),
                GlideMode => (
                    ParamKind::Enum(vec![
                        t.wind_glide_mode_choice_0().to_owned(),
                        t.wind_glide_mode_choice_1().to_owned(),
                        t.wind_glide_mode_choice_2().to_owned(),
                    ]),
                    0.0,
                    Unit::None,
                ),
                Priority => (
                    ParamKind::Enum(vec![
                        t.wind_priority_choice_0().to_owned(),
                        t.wind_priority_choice_1().to_owned(),
                        t.wind_priority_choice_2().to_owned(),
                    ]),
                    0.0,
                    Unit::None,
                ),
                Bend => (ParamKind::Int { min: 1, max: 12 }, 2.0, Unit::Semitones),
                VibType => (
                    ParamKind::Enum(vec![
                        t.wind_vib_type_choice_0().to_owned(),
                        t.wind_vib_type_choice_1().to_owned(),
                        t.wind_vib_type_choice_2().to_owned(),
                    ]),
                    1.0,
                    Unit::None,
                ),
                Vibrato => (ParamKind::lin(0., 60.), 17.0, Unit::Cents),
                Rate => (ParamKind::lin(2., 9.), 5.2, Unit::Hz),
                Delay => (ParamKind::lin(0., 1500.), 300.0, Unit::Ms),
                Wheel => (
                    ParamKind::Enum(vec![
                        t.wind_wheel_choice_0().to_owned(),
                        t.wind_wheel_choice_1().to_owned(),
                    ]),
                    0.0,
                    Unit::None,
                ),
                Noise => (ParamKind::lin(0., 1.), 0.3, Unit::Percent),
                Growl => (ParamKind::lin(0., 1.), 0.0, Unit::Percent),
                Flutter => (ParamKind::lin(0., 1.), 0.0, Unit::Percent),
                Intonation => (ParamKind::lin(0., 1.), 0.18, Unit::Percent),
                Distance => (ParamKind::lin(0., 1.), 0.15, Unit::Percent),
                Axis => (ParamKind::lin(0., 1.), 0.12, Unit::Percent),
                Room => (ParamKind::lin(0., 1.), 0.16, Unit::Percent),
                Width => (ParamKind::lin(0., 1.), 0.55, Unit::Percent),
                WwExciter => (
                    ParamKind::Enum(vec![
                        t.wind_ww_exciter_choice_0().to_owned(),
                        t.wind_ww_exciter_choice_1().to_owned(),
                    ]),
                    0.0,
                    Unit::None,
                ),
                WwSize => (ParamKind::lin(32., 64.), 50.0, Unit::None),
                WwTaper => (ParamKind::lin(0., 1.), 0.0, Unit::Percent),
                WwWidth => (ParamKind::lin(0., 1.), 0.5, Unit::Percent),
                WwColour => (ParamKind::lin(0., 1.), 0.5, Unit::Percent),
                WwReed => (ParamKind::lin(0., 1.), 0.5, Unit::Percent),
                WwOpening => (ParamKind::lin(0., 1.), 0.5, Unit::Percent),
                WwLip => (ParamKind::lin(0., 1.), 0.5, Unit::Percent),
                WwDamping => (ParamKind::lin(0., 1.), 0.5, Unit::Percent),
            };
            ParamInfo::new(id, label(t), kind, default).unit(unit)
        })
        .collect()
}
fn layout(t: Lang) -> DeviceLayout {
    let page = |name: &str, cells| Page {
        name: name.into(),
        cols: 12,
        dividers: vec![],
        cells,
    };
    DeviceLayout::paged(vec![
        page(
            t.wind_player(),
            vec![
                knob(0, 0, "voices"),
                knob(1, 0, "polyphony"),
                knob(2, 0, "spread"),
                knob_large(3, 0, "source"),
                knob_large(5, 0, "controller"),
                knob(7, 0, "breath"),
                knob(8, 0, "curve"),
                knob(9, 0, "dynamics"),
                knob(10, 0, "swell"),
                knob(11, 0, "breathing"),
                knob(0, 1, "tongue"),
                knob_large(1, 1, "legato"),
                knob_large(3, 1, "glide"),
                knob_large(5, 1, "glide_mode"),
                knob_large(7, 1, "priority"),
                knob(9, 1, "bend"),
                knob(10, 1, "intonation"),
                knob(11, 1, "volume"),
                knob_large(0, 2, "vib_type"),
                knob_large(2, 2, "vibrato"),
                knob_large(4, 2, "rate"),
                knob(6, 2, "delay"),
                knob_large(7, 2, "wheel"),
                knob(9, 2, "noise"),
                knob(10, 2, "growl"),
                knob(11, 2, "flutter"),
            ],
        ),
        page(
            t.wind_instrument(),
            vec![
                knob_large(0, 0, "ww_exciter"),
                knob(2, 0, "ww_size"),
                knob(3, 0, "ww_taper"),
                knob_large(4, 0, "ww_width"),
                knob_large(6, 0, "ww_colour"),
                knob(0, 1, "ww_reed"),
                knob(1, 1, "ww_opening"),
                knob_large(2, 1, "ww_lip"),
                knob(4, 1, "ww_damping"),
                knob(7, 1, "tuning"),
            ],
        ),
        page(
            t.wind_space(),
            vec![
                knob(0, 0, "distance"),
                knob(1, 0, "axis"),
                knob(2, 0, "room"),
                knob(3, 0, "width"),
            ],
        ),
    ])
}
fn presets() -> &'static [Preset] {
    static PRESETS: [Preset; 12] = [
        Preset::new(
            "Clarinet",
            &[
                ("ww_size", 50.0),
                ("ww_taper", 0.0),
                ("ww_exciter", 0.0),
                ("vibrato", 6.0),
                ("delay", 530.0),
            ],
        ),
        Preset::new(
            "Soprano Sax",
            &[("ww_size", 56.0), ("ww_taper", 1.0), ("ww_exciter", 0.0)],
        ),
        Preset::new(
            "Alto Sax",
            &[("ww_size", 49.0), ("ww_taper", 1.0), ("ww_exciter", 0.0)],
        ),
        Preset::new(
            "Tenor Sax",
            &[("ww_size", 44.0), ("ww_taper", 1.0), ("ww_exciter", 0.0)],
        ),
        Preset::new(
            "Baritone Sax",
            &[
                ("ww_size", 37.0),
                ("ww_taper", 1.0),
                ("ww_exciter", 0.0),
                ("vibrato", 3.0),
            ],
        ),
        Preset::new(
            "Oboe",
            &[("ww_size", 58.0), ("ww_taper", 1.0), ("ww_exciter", 1.0)],
        ),
        Preset::new(
            "Bassoon",
            &[
                ("ww_size", 34.0),
                ("ww_taper", 1.0),
                ("ww_exciter", 1.0),
                ("vibrato", 8.0),
            ],
        ),
        Preset::new(
            "Klezmer Clarinet",
            &[
                ("ww_size", 50.0),
                ("ww_taper", 0.0),
                ("ww_exciter", 0.0),
                ("rate", 6.7),
                ("bend", 5.0),
                ("vibrato", 28.0),
            ],
        ),
        Preset::new(
            "Alto Ballad",
            &[
                ("ww_size", 49.0),
                ("ww_taper", 1.0),
                ("ww_exciter", 0.0),
                ("ww_colour", 0.28),
                ("delay", 480.0),
                ("tongue", 0.25),
            ],
        ),
        Preset::new(
            "Tenor Growl",
            &[
                ("ww_size", 44.0),
                ("ww_taper", 1.0),
                ("ww_exciter", 0.0),
                ("growl", 0.19),
            ],
        ),
        Preset::new(
            "Reed Hybrid",
            &[("ww_size", 45.0), ("ww_taper", 0.12), ("ww_exciter", 1.0)],
        ),
        Preset::new(
            "Sax Section",
            &[
                ("ww_size", 49.0),
                ("ww_taper", 1.0),
                ("ww_exciter", 0.0),
                ("voices", 1.0),
                ("spread", 0.55),
            ],
        ),
    ];
    &PRESETS
}
