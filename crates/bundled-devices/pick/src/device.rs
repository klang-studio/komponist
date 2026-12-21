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

pub const NAME: &str = "Pick";

pub static SPEC: Spec = Spec {
    catalog: CatalogSpec {
        id: "pick",
        name: NAME,
        name_in: Lang::device_name_pick,
        description_in: Some(Lang::device_description_pick),
        role: DeviceRole::Instrument,
        features: &["instrument", "guitar", "stereo"],
        vendor: "komponist",
        sidechain: false,
    },
    params,
    layout,
    presets,
    cache: SpecCache::new(),
};

/// Sparse control slots. Model (0), per-channel strings (68) and the
/// electric, bass and harp blocks (192 onwards) remain reserved.
#[derive(Clone, Copy)]
pub(crate) enum Wire {
    Volume = 1,
    Tuning = 2,
    Articulation = 3,
    Pluck = 4,
    Hardness = 5,
    Point = 6,
    Variation = 7,
    Noises = 8,
    BendRange = 9,
    VibratoRate = 10,
    LetRing = 11,
    StringTuning = 64,
    Capo = 65,
    Position = 66,
    OpenStrings = 67,
    Strum = 69,
    Window = 70,
    StrumTime = 71,
    Direction = 72,
    Grid = 73,
    Muted = 74,
    Legato = 75,
    SlideTime = 76,
    Mute = 77,
    Build = 128,
    Age = 129,
    Resonance = 130,
    Buzz = 131,
    Mic = 132,
    Distance = 133,
}
use Wire::*;
pub(crate) struct Params(pub [f32; 192]);
impl std::ops::Index<Wire> for Params {
    type Output = f32;
    fn index(&self, w: Wire) -> &f32 {
        &self.0[w as usize]
    }
}
type Entry = (Wire, &'static str, fn(Lang) -> &'static str, &'static str);
const TABLE: &[Entry] = &[
    (Volume, "volume", Lang::pick_volume, "playing"),
    (Tuning, "tuning", Lang::pick_tuning, "strings"),
    (
        Articulation,
        "articulation",
        Lang::pick_articulation,
        "playing",
    ),
    (Pluck, "pluck", Lang::pick_pluck, "playing"),
    (Hardness, "hardness", Lang::pick_hardness, "playing"),
    (Point, "point", Lang::pick_point, "playing"),
    (Variation, "variation", Lang::pick_variation, "playing"),
    (Noises, "noises", Lang::pick_noises, "playing"),
    (BendRange, "bend_range", Lang::pick_bend_range, "playing"),
    (
        VibratoRate,
        "vibrato_rate",
        Lang::pick_vibrato_rate,
        "playing",
    ),
    (LetRing, "let_ring", Lang::pick_let_ring, "playing"),
    (
        StringTuning,
        "string_tuning",
        Lang::pick_string_tuning,
        "strings",
    ),
    (Capo, "capo", Lang::pick_capo, "strings"),
    (Position, "position", Lang::pick_position, "strings"),
    (
        OpenStrings,
        "open_strings",
        Lang::pick_open_strings,
        "strings",
    ),
    (Strum, "strum", Lang::pick_strum, "playing"),
    (Window, "window", Lang::pick_window, "playing"),
    (StrumTime, "strum_time", Lang::pick_strum_time, "playing"),
    (Direction, "direction", Lang::pick_direction, "playing"),
    (Grid, "grid", Lang::pick_grid, "playing"),
    (Muted, "muted", Lang::pick_muted, "playing"),
    (Legato, "legato", Lang::pick_legato, "playing"),
    (SlideTime, "slide_time", Lang::pick_slide_time, "playing"),
    (Mute, "mute", Lang::pick_mute, "playing"),
    (Build, "build", Lang::pick_build, "strings"),
    (Age, "age", Lang::pick_age, "strings"),
    (Resonance, "resonance", Lang::pick_resonance, "body"),
    (Buzz, "buzz", Lang::pick_buzz, "strings"),
    (Mic, "mic", Lang::pick_mic, "body"),
    (Distance, "distance", Lang::pick_distance, "body"),
];
pub fn group_params(group: &str) -> impl Iterator<Item = &'static str> {
    TABLE.iter().filter(move |e| e.3 == group).map(|e| e.1)
}
pub(crate) fn wire(index: usize) -> Option<Wire> {
    TABLE.get(index).map(|e| e.0)
}
fn params(t: Lang) -> Vec<ParamInfo> {
    TABLE
        .iter()
        .map(|&(w, id, label, _)| {
            let (kind, default, unit) = match w {
                Volume => (ParamKind::lin(-48., 6.), -6.0, Unit::Db),
                Tuning => (ParamKind::lin(400., 480.), 440.0, Unit::Hz),
                Articulation => (
                    ParamKind::Enum(vec![
                        Lang::pick_articulation_choice_0(t).into(),
                        Lang::pick_articulation_choice_1(t).into(),
                        Lang::pick_articulation_choice_2(t).into(),
                        Lang::pick_articulation_choice_3(t).into(),
                        Lang::pick_articulation_choice_4(t).into(),
                    ]),
                    0.0,
                    Unit::None,
                ),
                Pluck => (
                    ParamKind::Enum(vec![
                        Lang::pick_pluck_choice_0(t).into(),
                        Lang::pick_pluck_choice_1(t).into(),
                        Lang::pick_pluck_choice_2(t).into(),
                    ]),
                    1.0,
                    Unit::None,
                ),
                Hardness => (ParamKind::lin(0., 1.), 0.5, Unit::Percent),
                Point => (ParamKind::lin(20., 200.), 110.0, Unit::None),
                Variation => (ParamKind::lin(0., 1.), 0.25, Unit::Percent),
                Noises => (ParamKind::lin(0., 1.), 0.3, Unit::Percent),
                BendRange => (ParamKind::Int { min: 1, max: 12 }, 2.0, Unit::Semitones),
                VibratoRate => (ParamKind::lin(2., 10.), 5.5, Unit::Hz),
                LetRing => (ParamKind::Bool, 1.0, Unit::None),
                StringTuning => (
                    ParamKind::Enum(vec![
                        Lang::pick_string_tuning_choice_0(t).into(),
                        Lang::pick_string_tuning_choice_1(t).into(),
                        Lang::pick_string_tuning_choice_2(t).into(),
                        Lang::pick_string_tuning_choice_3(t).into(),
                        Lang::pick_string_tuning_choice_4(t).into(),
                        Lang::pick_string_tuning_choice_5(t).into(),
                    ]),
                    0.0,
                    Unit::None,
                ),
                Capo => (ParamKind::Int { min: 0, max: 12 }, 0.0, Unit::None),
                Position => (ParamKind::Int { min: 0, max: 20 }, 0.0, Unit::None),
                OpenStrings => (ParamKind::Bool, 1.0, Unit::None),
                Strum => (ParamKind::Bool, 1.0, Unit::None),
                Window => (ParamKind::Int { min: 0, max: 60 }, 25.0, Unit::Ms),
                StrumTime => (ParamKind::Int { min: 0, max: 80 }, 30.0, Unit::Ms),
                Direction => (
                    ParamKind::Enum(vec![
                        Lang::pick_direction_choice_0(t).into(),
                        Lang::pick_direction_choice_1(t).into(),
                        Lang::pick_direction_choice_2(t).into(),
                    ]),
                    0.0,
                    Unit::None,
                ),
                Grid => (
                    ParamKind::Enum(vec![
                        Lang::pick_grid_choice_0(t).into(),
                        Lang::pick_grid_choice_1(t).into(),
                    ]),
                    0.0,
                    Unit::None,
                ),
                Muted => (ParamKind::lin(0., 1.), 0.0, Unit::Percent),
                Legato => (
                    ParamKind::Enum(vec![
                        Lang::pick_legato_choice_0(t).into(),
                        Lang::pick_legato_choice_1(t).into(),
                        Lang::pick_legato_choice_2(t).into(),
                    ]),
                    0.0,
                    Unit::None,
                ),
                SlideTime => (ParamKind::lin(10., 500.), 80.0, Unit::Ms),
                Mute => (ParamKind::lin(0., 1.), 0.8, Unit::Percent),
                Build => (
                    ParamKind::Enum(vec![
                        Lang::pick_build_choice_0(t).into(),
                        Lang::pick_build_choice_1(t).into(),
                        Lang::pick_build_choice_2(t).into(),
                    ]),
                    0.0,
                    Unit::None,
                ),
                Age => (ParamKind::lin(0., 1.), 0.0, Unit::Percent),
                Resonance => (ParamKind::lin(0., 1.), 0.3, Unit::Percent),
                Buzz => (ParamKind::lin(0., 1.), 0.0, Unit::Percent),
                Mic => (
                    ParamKind::Enum(vec![
                        Lang::pick_mic_choice_0(t).into(),
                        Lang::pick_mic_choice_1(t).into(),
                        Lang::pick_mic_choice_2(t).into(),
                    ]),
                    0.0,
                    Unit::None,
                ),
                Distance => (ParamKind::lin(0., 1.), 0.2, Unit::Percent),
            };
            ParamInfo::new(id, label(t), kind, default).unit(unit)
        })
        .collect()
}
fn presets() -> &'static [Preset] {
    static BANK: &[Preset] = &[
        Preset::new(
            "Nylon Fingerstyle",
            &[("pluck", 1.), ("let_ring", 1.), ("strum", 0.)],
        ),
        Preset::new(
            "Bossa",
            &[
                ("pluck", 0.),
                ("hardness", 0.28),
                ("strum", 1.),
                ("strum_time", 42.),
                ("let_ring", 0.),
                ("mic", 1.),
            ],
        ),
        Preset::new(
            "Steel Strummer",
            &[
                ("build", 1.),
                ("pluck", 2.),
                ("point", 80.),
                ("strum", 1.),
                ("muted", 0.24),
                ("let_ring", 0.),
            ],
        ),
        Preset::new(
            "Steel Fingerpicking",
            &[
                ("build", 1.),
                ("pluck", 0.),
                ("point", 80.),
                ("legato", 1.),
                ("strum", 0.),
                ("mic", 1.),
            ],
        ),
        Preset::new(
            "Twelve-String Jangle",
            &[
                ("build", 2.),
                ("pluck", 2.),
                ("strum", 1.),
                ("point", 85.),
                ("strum_time", 22.),
                ("distance", 0.35),
            ],
        ),
    ];
    BANK
}
fn layout(t: Lang) -> DeviceLayout {
    use Half::{Bottom, Top};
    use komponist_model::params::layout::CellParam;
    let page = |name: &str, cells| Page {
        name: name.into(),
        cols: 8,
        cells,
        dividers: vec![],
    };
    let choice =
        |col, row, half, id| Cell::half(col, row, 2, half, WidgetKind::Dropdown, param(id));
    let toggle =
        |col, row, half, id| Cell::half(col, row, 2, half, WidgetKind::ToggleButton, param(id));
    DeviceLayout::paged(vec![
        page(
            t.pick_playing(),
            vec![
                choice(0, 0, Top, "articulation"),
                choice(0, 0, Bottom, "pluck"),
                choice(2, 0, Top, "legato"),
                toggle(2, 0, Bottom, "let_ring"),
                knob(4, 0, "hardness"),
                knob(5, 0, "point"),
                knob(6, 0, "variation"),
                knob(7, 0, "volume"),
                toggle(0, 1, Top, "strum"),
                choice(0, 1, Bottom, "direction"),
                choice(2, 1, Top, "grid"),
                knob(4, 1, "window"),
                knob(5, 1, "strum_time"),
                knob(6, 1, "muted"),
                knob(7, 1, "noises"),
                knob(4, 2, "slide_time"),
                knob(5, 2, "mute"),
                knob(6, 2, "vibrato_rate"),
                knob(7, 2, "bend_range"),
            ],
        ),
        page(
            t.pick_strings(),
            vec![
                Cell::span(2, 0, 6, 2, WidgetKind::Canvas, CellParam::None),
                choice(0, 0, Top, "build"),
                choice(0, 0, Bottom, "string_tuning"),
                toggle(0, 1, Top, "open_strings"),
                choice(0, 1, Bottom, "mic"),
                knob(0, 2, "tuning"),
                knob(1, 2, "capo"),
                knob(2, 2, "position"),
                knob(3, 2, "age"),
                knob(4, 2, "buzz"),
                knob(5, 2, "resonance"),
                knob(6, 2, "distance"),
            ],
        ),
    ])
}
