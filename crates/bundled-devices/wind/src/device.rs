use komponist_device_core::{
    CatalogSpec, Preset, Spec, SpecCache,
    layout::{knob, knob_large, param},
};
use komponist_i18n::Lang;
use komponist_model::{
    DeviceRole,
    params::{
        ParamId, ParamInfo, ParamKind, Unit,
        layout::{Cell, CellParam, DeviceLayout, Half, Page, WidgetKind},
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
// Model occupies 0, woodwind parameters start at 64 and brass at 128.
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
    JetLength = 73,
    JetOffset = 74,
    Coverage = 75,
    Air = 76,

    Model = 0,
    BrSize = 128,
    Profile = 129,
    Bell = 130,
    Cup = 131,
    Valves = 132,
    Lips = 133,
    Tension = 134,
    Brassiness = 135,
    Mute = 136,
    Opening = 137,
    Stop = 138,
    ValveTime = 139,
    SlideMode = 140,
}
use Wire::*;
type AuthorParam = (Wire, &'static str, fn(Lang) -> &'static str);
const TABLE: [AuthorParam; 58] = [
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
    (Model, "model", Lang::wind_model),
    (BrSize, "br_size", Lang::wind_br_size),
    (Profile, "profile", Lang::wind_profile),
    (Bell, "bell", Lang::wind_bell),
    (Cup, "cup", Lang::wind_cup),
    (Valves, "valves", Lang::wind_valves),
    (Lips, "lips", Lang::wind_lips),
    (Tension, "tension", Lang::wind_tension),
    (Brassiness, "brassiness", Lang::wind_brassiness),
    (Mute, "mute", Lang::wind_mute),
    (Opening, "opening", Lang::wind_opening),
    (Stop, "stop", Lang::wind_stop),
    (ValveTime, "valve_time", Lang::wind_valve_time),
    (SlideMode, "slide_mode", Lang::wind_slide_mode),
    (JetLength, "jet_length", Lang::wind_jet_length),
    (JetOffset, "jet_offset", Lang::wind_jet_offset),
    (Coverage, "coverage", Lang::wind_coverage),
    (Air, "air", Lang::wind_air),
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
            Model => group == "instrument",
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
                Model => (
                    ParamKind::Enum(vec![
                        t.wind_model_choice_0().to_owned(),
                        t.wind_model_choice_1().to_owned(),
                    ]),
                    0.,
                    Unit::None,
                ),
                BrSize => (ParamKind::lin(20., 50.), 46., Unit::None),
                Profile => (ParamKind::lin(0., 1.), 0.5, Unit::Percent),
                Bell => (ParamKind::lin(0., 1.), 0.5, Unit::Percent),
                Cup => (ParamKind::lin(0., 1.), 0.5, Unit::Percent),
                Valves => (
                    ParamKind::Enum(vec![
                        t.wind_valves_choice_0().to_owned(),
                        t.wind_valves_choice_1().to_owned(),
                        t.wind_valves_choice_2().to_owned(),
                    ]),
                    0.,
                    Unit::None,
                ),
                Lips => (ParamKind::lin(0., 1.), 0.5, Unit::Percent),
                Tension => (ParamKind::lin(0., 1.), 0.5, Unit::Percent),
                Brassiness => (ParamKind::lin(0., 1.), 0.5, Unit::Percent),
                Mute => (
                    ParamKind::Enum(vec![
                        t.wind_mute_choice_0().to_owned(),
                        t.wind_mute_choice_1().to_owned(),
                        t.wind_mute_choice_2().to_owned(),
                        t.wind_mute_choice_3().to_owned(),
                        t.wind_mute_choice_4().to_owned(),
                    ]),
                    0.,
                    Unit::None,
                ),
                Opening => (ParamKind::lin(0., 1.), 0.5, Unit::Percent),
                Stop => (ParamKind::lin(0., 1.), 0., Unit::Percent),
                ValveTime => (ParamKind::lin(5., 30.), 12., Unit::Ms),
                SlideMode => (
                    ParamKind::Enum(vec![
                        t.wind_slide_mode_choice_0().to_owned(),
                        t.wind_slide_mode_choice_1().to_owned(),
                    ]),
                    0.,
                    Unit::None,
                ),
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
                        t.wind_ww_exciter_choice_2().to_owned(),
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
                JetLength | JetOffset | Coverage | Air | WwDamping => {
                    (ParamKind::lin(0., 1.), 0.5, Unit::Percent)
                }
            };
            ParamInfo::new(id, label(t), kind, default).unit(unit)
        })
        .collect()
}
fn layout(t: Lang) -> DeviceLayout {
    let page = |name: &str, cells| Page {
        name: name.into(),
        cols: 12,
        cells,
        dividers: vec![],
    };
    let choice = |col, half, id| Cell::half(col, 2, 2, half, WidgetKind::Dropdown, param(id));
    let poly = |col, id| knob(col, 1, id).enabled_when(ParamId::new("voices"), 1., 1.);
    DeviceLayout::paged(vec![
        page(
            t.wind_player(),
            vec![
                Cell::span(0, 0, 6, 2, WidgetKind::Canvas, CellParam::None),
                Cell::half(0, 2, 2, Half::Top, WidgetKind::Segment, param("voices")),
                choice(0, Half::Bottom, "controller").enabled_when(ParamId::new("source"), 1., 1.),
                choice(2, Half::Top, "legato"),
                choice(2, Half::Bottom, "priority"),
                choice(4, Half::Top, "glide_mode"),
                choice(4, Half::Bottom, "wheel"),
                knob(6, 0, "dynamics"),
                knob(7, 0, "swell"),
                knob(8, 0, "breathing"),
                knob(9, 0, "tongue"),
                knob(6, 1, "vibrato"),
                knob(7, 1, "rate"),
                knob(8, 1, "delay"),
                knob(9, 1, "vib_type"),
                knob(6, 2, "growl"),
                knob(7, 2, "flutter"),
                knob(8, 2, "noise"),
                knob(9, 2, "glide"),
                knob_large(10, 0, "volume"),
                poly(10, "polyphony"),
                poly(11, "spread"),
                knob(10, 2, "bend"),
                knob(11, 2, "curve"),
            ],
        ),
        page(
            t.wind_instrument(),
            vec![
                Cell::span(0, 0, 8, 3, WidgetKind::Canvas, CellParam::None),
                knob(8, 0, "tuning"),
                knob(9, 0, "intonation"),
                knob_large(10, 0, "volume"),
                Cell::span(8, 1, 4, 2, WidgetKind::SliderList, CellParam::None),
            ],
        ),
    ])
}
fn presets() -> &'static [Preset] {
    static PRESETS: [Preset; 26] = [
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
        Preset::new(
            "Trumpet",
            &[
                ("model", 1.0),
                ("br_size", 46.0),
                ("profile", 0.12),
                ("bell", 0.58),
                ("cup", 0.35),
                ("valves", 0.0),
                ("vib_type", 2.0),
                ("vibrato", 8.0),
            ],
        ),
        Preset::new(
            "Flugelhorn",
            &[
                ("model", 1.0),
                ("br_size", 46.0),
                ("profile", 0.84),
                ("bell", 0.34),
                ("cup", 0.82),
                ("valves", 0.0),
                ("vib_type", 2.0),
                ("vibrato", 15.0),
            ],
        ),
        Preset::new(
            "Trombone",
            &[
                ("model", 1.0),
                ("br_size", 34.0),
                ("profile", 0.18),
                ("bell", 0.55),
                ("cup", 0.44),
                ("valves", 2.0),
                ("vib_type", 2.0),
                ("vibrato", 8.0),
            ],
        ),
        Preset::new(
            "Horn",
            &[
                ("model", 1.0),
                ("br_size", 29.0),
                ("profile", 0.45),
                ("bell", 0.43),
                ("cup", 0.65),
                ("valves", 0.0),
                ("vib_type", 2.0),
                ("vibrato", 4.0),
            ],
        ),
        Preset::new(
            "Tuba",
            &[
                ("model", 1.0),
                ("br_size", 22.0),
                ("profile", 0.68),
                ("bell", 0.45),
                ("cup", 0.72),
                ("valves", 1.0),
                ("vib_type", 2.0),
                ("vibrato", 4.0),
            ],
        ),
        Preset::new(
            "Harmon Trumpet",
            &[
                ("volume", -4.9),
                ("model", 1.0),
                ("br_size", 46.0),
                ("profile", 0.12),
                ("bell", 0.58),
                ("cup", 0.35),
                ("valves", 0.0),
                ("vib_type", 2.0),
                ("vibrato", 0.0),
                ("mute", 3.0),
                ("opening", 0.25),
            ],
        ),
        Preset::new(
            "Shout Trumpet",
            &[
                ("model", 1.0),
                ("br_size", 46.0),
                ("profile", 0.08),
                ("bell", 0.72),
                ("cup", 0.24),
                ("valves", 0.0),
                ("vib_type", 2.0),
                ("vibrato", 10.0),
                ("brassiness", 0.9),
                ("growl", 0.18),
                ("tongue", 0.85),
            ],
        ),
        Preset::new(
            "Trombone Glissando",
            &[
                ("model", 1.0),
                ("br_size", 34.0),
                ("profile", 0.18),
                ("bell", 0.55),
                ("cup", 0.44),
                ("valves", 2.0),
                ("vib_type", 2.0),
                ("vibrato", 8.0),
                ("glide", 115.0),
            ],
        ),
        Preset::new(
            "Plunger Trombone",
            &[
                ("model", 1.0),
                ("br_size", 34.0),
                ("profile", 0.18),
                ("bell", 0.55),
                ("cup", 0.44),
                ("valves", 2.0),
                ("vib_type", 2.0),
                ("vibrato", 8.0),
                ("mute", 4.0),
                ("opening", 0.36),
            ],
        ),
        Preset::new(
            "Brass Section",
            &[
                ("model", 1.0),
                ("br_size", 40.0),
                ("profile", 0.23),
                ("bell", 0.55),
                ("cup", 0.45),
                ("valves", 0.0),
                ("vib_type", 2.0),
                ("vibrato", 5.0),
                ("voices", 1.0),
                ("spread", 0.55),
            ],
        ),
        Preset::new(
            "Flute",
            &[
                ("ww_exciter", 2.),
                ("ww_size", 60.),
                ("ww_taper", 0.5),
                ("vib_type", 0.),
                ("swell", 0.45),
            ],
        ),
        Preset::new(
            "Bass Flute",
            &[
                ("ww_exciter", 2.),
                ("ww_size", 48.),
                ("ww_taper", 0.5),
                ("ww_width", 0.78),
                ("jet_length", 0.75),
                ("vib_type", 0.),
                ("rate", 4.8),
            ],
        ),
        Preset::new(
            "Airy Flute",
            &[
                ("ww_exciter", 2.),
                ("ww_size", 60.),
                ("ww_taper", 0.5),
                ("air", 0.9),
                ("noise", 0.52),
                ("jet_offset", 0.36),
                ("vib_type", 0.),
                ("rate", 3.9),
                ("delay", 480.),
            ],
        ),
        Preset::new(
            "Woodwind Choir",
            &[
                ("ww_exciter", 2.),
                ("ww_size", 55.),
                ("coverage", 0.9),
                ("voices", 1.),
                ("spread", 0.48),
                ("air", 0.3),
                ("vib_type", 0.),
                ("vibrato", 6.),
            ],
        ),
    ];
    &PRESETS
}
