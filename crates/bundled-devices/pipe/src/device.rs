use komponist_device_core::{
    CatalogSpec, Preset, Spec, SpecCache,
    layout::{knob, param},
};
use komponist_i18n::Lang;
use komponist_model::{
    DeviceRole,
    format::note_name,
    params::{
        ParamInfo, ParamKind, Unit,
        layout::{Cell, DeviceLayout, Half, Page, WidgetKind},
    },
};

pub const NAME: &str = "Pipe";
pub(crate) const ACCORDION_MODEL_INDEX: u8 = 3;

pub static SPEC: Spec = Spec {
    catalog: CatalogSpec {
        id: "pipe",
        name: NAME,
        name_in: Lang::device_name_pipe,
        description_in: Some(Lang::device_description_pipe),
        role: DeviceRole::Instrument,
        features: &["instrument", "organ", "stereo"],
        vendor: "komponist",
        sidechain: false,
    },
    params,
    layout,
    presets,
    cache: SpecCache::new(),
};

/// Section IDs inside Pipe. The adapter passes the dense index into TABLE and
/// nice-plug hashes the stable author IDs for its external CLAP parameter IDs.
/// Block 32–95 holds the pipes. Block 96–159 holds the free reeds.
#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(u16)]
pub(crate) enum Wire {
    Model = 0,
    Volume = 1,
    Expression = 2,
    Tuning = 3,
    Split = 4,
    Touch = 5,
    StopPrincipal = 32,
    StopOctave = 33,
    StopFifteenth = 34,
    StopMixture = 35,
    StopStopped = 36,
    StopChimney = 37,
    StopNazard = 38,
    StopTierce = 39,
    StopGamba = 40,
    StopTrumpet = 41,
    StopCromorne = 42,
    StopSubbass = 43,
    StopOctaveBass = 44,
    StopTrombone = 45,
    PipeScale = 46,
    PipeChiff = 47,
    PipeNoise = 48,
    WindPressure = 49,
    WindStability = 50,
    TremulantDepth = 51,
    TremulantRate = 52,
    Swell = 53,
    Temperament = 54,
    TemperamentKey = 55,
    Distance = 56,
    AccRegister = 96,
    AccBassRegister = 97,
    AccBassLevel = 98,
    AccMusette = 99,
    AccCassotto = 100,
    AccResponse = 101,
    AccAir = 102,
    AccKeyNoise = 103,
    AccBreathing = 104,
    AccReversal = 105,
    AccBuild = 106,
    Drawbar16 = 160,
    Drawbar513 = 161,
    Drawbar8 = 162,
    Drawbar4 = 163,
    Drawbar223 = 164,
    Drawbar2 = 165,
    Drawbar135 = 166,
    Drawbar113 = 167,
    Drawbar1 = 168,
    Pedal16 = 169,
    Pedal8 = 170,
    Percussion = 171,
    Harmonic = 172,
    PercSoft = 173,
    PercFast = 174,
    Scanner = 175,
    Click = 176,
    Leakage = 177,
    Tab16 = 224,
    Tab8 = 225,
    Tab4 = 226,
    Tab2 = 227,
    Reed = 228,
    Brightness = 229,
    Vibrato = 230,
    VibratoRate = 231,
    Bass16 = 232,
    Bass8 = 233,
    BassLevel = 234,
    Drive = 288,
    RotorSpeed = 289,
    Acceleration = 290,
    Balance = 291,
    Mics = 292,
    Bypass = 293,
}
use Wire::*;

type AuthorParam = (Wire, &'static str, fn(Lang) -> &'static str);

const TABLE: [AuthorParam; 77] = [
    (Model, "model", Lang::pipe_model),
    (Volume, "volume", Lang::pipe_volume),
    (Expression, "expression", Lang::pipe_expression),
    (Tuning, "tuning", Lang::pipe_tuning),
    (Split, "split", Lang::pipe_split),
    (Touch, "touch", Lang::pipe_touch),
    (Drawbar16, "drawbar_16", Lang::pipe_drawbar_16),
    (Drawbar513, "drawbar_5_1_3", Lang::pipe_drawbar_5_1_3),
    (Drawbar8, "drawbar_8", Lang::pipe_drawbar_8),
    (Drawbar4, "drawbar_4", Lang::pipe_drawbar_4),
    (Drawbar223, "drawbar_2_2_3", Lang::pipe_drawbar_2_2_3),
    (Drawbar2, "drawbar_2", Lang::pipe_drawbar_2),
    (Drawbar135, "drawbar_1_3_5", Lang::pipe_drawbar_1_3_5),
    (Drawbar113, "drawbar_1_1_3", Lang::pipe_drawbar_1_1_3),
    (Drawbar1, "drawbar_1", Lang::pipe_drawbar_1),
    (Pedal16, "pedal_16", Lang::pipe_pedal_16),
    (Pedal8, "pedal_8", Lang::pipe_pedal_8),
    (Percussion, "percussion", Lang::pipe_percussion),
    (Harmonic, "perc_harmonic", Lang::pipe_perc_harmonic),
    (PercSoft, "perc_soft", Lang::pipe_perc_soft),
    (PercFast, "perc_fast", Lang::pipe_perc_fast),
    (Scanner, "scanner", Lang::pipe_scanner),
    (Click, "click", Lang::pipe_click),
    (Leakage, "leakage", Lang::pipe_leakage),
    (Tab16, "tab_16", Lang::pipe_tab_16),
    (Tab8, "tab_8", Lang::pipe_tab_8),
    (Tab4, "tab_4", Lang::pipe_tab_4),
    (Tab2, "tab_2", Lang::pipe_tab_2),
    (Reed, "reed", Lang::pipe_reed),
    (Brightness, "brightness", Lang::pipe_brightness),
    (Vibrato, "vibrato_depth", Lang::pipe_vibrato_depth),
    (VibratoRate, "vibrato_rate", Lang::pipe_vibrato_rate),
    (Bass16, "bass_16", Lang::pipe_bass_16),
    (Bass8, "bass_8", Lang::pipe_bass_8),
    (BassLevel, "bass_level", Lang::pipe_bass_level),
    (Drive, "drive", Lang::pipe_drive),
    (RotorSpeed, "rotor_speed", Lang::pipe_rotor_speed),
    (
        Acceleration,
        "rotor_acceleration",
        Lang::pipe_rotor_acceleration,
    ),
    (Balance, "rotor_balance", Lang::pipe_rotor_balance),
    (Mics, "rotor_mics", Lang::pipe_rotor_mics),
    (Bypass, "rotor_off", Lang::pipe_rotor_off),
    (
        StopPrincipal,
        "stop_principal_8",
        Lang::pipe_stop_principal_8,
    ),
    (StopOctave, "stop_octave_4", Lang::pipe_stop_octave_4),
    (
        StopFifteenth,
        "stop_fifteenth_2",
        Lang::pipe_stop_fifteenth_2,
    ),
    (StopMixture, "stop_mixture", Lang::pipe_stop_mixture),
    (StopStopped, "stop_stopped_8", Lang::pipe_stop_stopped_8),
    (StopChimney, "stop_chimney_4", Lang::pipe_stop_chimney_4),
    (
        StopNazard,
        "stop_nazard_2_2_3",
        Lang::pipe_stop_nazard_2_2_3,
    ),
    (
        StopTierce,
        "stop_tierce_1_3_5",
        Lang::pipe_stop_tierce_1_3_5,
    ),
    (StopGamba, "stop_gamba_8", Lang::pipe_stop_gamba_8),
    (StopTrumpet, "stop_trumpet_8", Lang::pipe_stop_trumpet_8),
    (StopCromorne, "stop_cromorne_8", Lang::pipe_stop_cromorne_8),
    (StopSubbass, "stop_subbass_16", Lang::pipe_stop_subbass_16),
    (
        StopOctaveBass,
        "stop_octave_bass_8",
        Lang::pipe_stop_octave_bass_8,
    ),
    (
        StopTrombone,
        "stop_trombone_16",
        Lang::pipe_stop_trombone_16,
    ),
    (PipeScale, "pipe_scale", Lang::pipe_scale),
    (PipeChiff, "pipe_chiff", Lang::pipe_chiff),
    (PipeNoise, "pipe_noise", Lang::pipe_noise),
    (WindPressure, "wind_pressure", Lang::pipe_wind_pressure),
    (WindStability, "wind_stability", Lang::pipe_wind_stability),
    (
        TremulantDepth,
        "tremulant_depth",
        Lang::pipe_tremulant_depth,
    ),
    (TremulantRate, "tremulant_rate", Lang::pipe_tremulant_rate),
    (Swell, "swell", Lang::pipe_swell),
    (Temperament, "temperament", Lang::pipe_temperament),
    (
        TemperamentKey,
        "temperament_key",
        Lang::pipe_temperament_key,
    ),
    (Distance, "distance", Lang::pipe_distance),
    (AccRegister, "acc_register", Lang::pipe_acc_register),
    (
        AccBassRegister,
        "acc_bass_register",
        Lang::pipe_acc_bass_register,
    ),
    (AccBassLevel, "acc_bass_level", Lang::pipe_bass_level),
    (AccMusette, "acc_musette", Lang::pipe_acc_musette),
    (AccCassotto, "acc_cassotto", Lang::pipe_acc_cassotto),
    (AccResponse, "acc_response", Lang::pipe_acc_response),
    (AccAir, "acc_air", Lang::pipe_acc_air),
    (AccKeyNoise, "acc_key_noise", Lang::pipe_acc_key_noise),
    (AccBreathing, "acc_breathing", Lang::pipe_acc_breathing),
    (AccReversal, "acc_reversal", Lang::pipe_acc_reversal),
    (AccBuild, "acc_build", Lang::pipe_acc_build),
];

pub(crate) fn wire(index: usize) -> Option<Wire> {
    TABLE.get(index).map(|param| param.0)
}

fn name(wire: Wire) -> &'static str {
    TABLE
        .iter()
        .find(|row| row.0 == wire)
        .expect("known parameter")
        .1
}

fn params(t: Lang) -> Vec<ParamInfo> {
    let choice = |labels: &[&str], value| {
        (
            ParamKind::Enum(labels.iter().map(|name| (*name).to_owned()).collect()),
            value,
            Unit::None,
        )
    };
    let pct = |value| (ParamKind::lin(0.0, 1.0), value, Unit::Percent);
    let flag = |value| (ParamKind::Bool, value, Unit::None);
    let bar = |value| (ParamKind::Int { min: 0, max: 8 }, value, Unit::None);
    TABLE
        .into_iter()
        .map(|(wire, id, label)| {
            let (kind, default, unit) = match wire {
                Model => choice(
                    &[
                        t.pipe_tonewheel(),
                        t.pipe_transistor(),
                        t.pipe_pipes(),
                        t.pipe_accordion(),
                    ],
                    0.0,
                ),
                Volume => (ParamKind::lin(-60.0, 6.0), -6.0, Unit::Db),
                Expression => pct(1.0),
                Tuning => (ParamKind::lin(415.0, 466.0), 440.0, Unit::Hz),
                Split => (ParamKind::Int { min: 0, max: 37 }, 13.0, Unit::None),
                Touch => pct(0.0),
                StopPrincipal | StopSubbass => flag(1.0),
                StopOctave | StopFifteenth | StopMixture | StopStopped | StopChimney
                | StopNazard | StopTierce | StopGamba | StopTrumpet | StopCromorne
                | StopOctaveBass | StopTrombone | Swell => flag(0.0),
                PipeScale | PipeChiff | PipeNoise => pct(0.5),
                WindPressure => (ParamKind::lin(0.7, 1.3), 1.0, Unit::Percent),
                WindStability => pct(0.8),
                TremulantDepth => pct(0.0),
                TremulantRate => (ParamKind::lin(4.0, 8.0), 5.5, Unit::Hz),
                Temperament => choice(
                    &[
                        t.pipe_equal(),
                        t.pipe_werckmeister(),
                        t.pipe_meantone(),
                        t.pipe_kirnberger(),
                        t.pipe_vallotti(),
                    ],
                    0.0,
                ),
                TemperamentKey => (ParamKind::Int { min: 0, max: 11 }, 0.0, Unit::None),
                Distance => choice(&[t.pipe_case(), t.pipe_choir(), t.pipe_nave()], 0.0),
                AccRegister => choice(
                    &[
                        t.pipe_acc_bassoon(),
                        t.pipe_acc_clarinet(),
                        t.pipe_acc_piccolo(),
                        t.pipe_acc_oboe(),
                        t.pipe_acc_bandoneon(),
                        t.pipe_acc_violin(),
                        t.pipe_acc_musette(),
                        t.pipe_acc_organ(),
                        t.pipe_acc_master(),
                    ],
                    1.0,
                ),
                AccBassRegister => choice(
                    &[
                        t.pipe_acc_bass(),
                        t.pipe_acc_contrabass(),
                        t.pipe_acc_bright(),
                    ],
                    0.0,
                ),
                AccBassLevel => pct(0.8),
                AccMusette => (ParamKind::lin(0.0, 30.0), 14.0, Unit::Cents),
                AccCassotto => pct(0.0),
                AccResponse => (ParamKind::lin(0.10, 0.50), 0.24, Unit::Percent),
                AccAir => pct(0.25),
                AccKeyNoise => pct(0.35),
                AccBreathing => pct(0.2),
                AccReversal => choice(&[t.pipe_off(), t.pipe_acc_automatic()], 0.0),
                AccBuild => choice(&[t.pipe_accordion(), t.pipe_harmonium()], 0.0),
                Drawbar16 => bar(8.0),
                Drawbar513 => bar(8.0),
                Drawbar8 => bar(8.0),
                Drawbar4 => bar(0.0),
                Drawbar223 => bar(0.0),
                Drawbar2 => bar(0.0),
                Drawbar135 => bar(0.0),
                Drawbar113 => bar(0.0),
                Drawbar1 => bar(0.0),
                Pedal16 => bar(8.0),
                Pedal8 => bar(4.0),
                Percussion => flag(0.0),
                Harmonic => choice(&[t.pipe_second(), t.pipe_third()], 1.0),
                PercSoft => flag(0.0),
                PercFast => flag(1.0),
                Scanner => choice(
                    &[
                        t.pipe_off(),
                        t.pipe_scanner_v1(),
                        t.pipe_scanner_v2(),
                        t.pipe_scanner_v3(),
                        t.pipe_scanner_c1(),
                        t.pipe_scanner_c2(),
                        t.pipe_scanner_c3(),
                    ],
                    0.0,
                ),
                Click => pct(0.5),
                Leakage => pct(0.15),
                Tab16 => flag(0.0),
                Tab8 => flag(1.0),
                Tab4 => flag(0.0),
                Tab2 => flag(0.0),
                Reed => flag(0.0),
                Brightness => pct(0.5),
                Vibrato => pct(0.0),
                VibratoRate => (ParamKind::lin(1.0, 10.0), 5.5, Unit::Hz),
                Bass16 => flag(1.0),
                Bass8 => flag(0.0),
                BassLevel => pct(0.65),
                Drive => pct(0.2),
                RotorSpeed => choice(&[t.pipe_stop(), t.pipe_slow(), t.pipe_fast()], 1.0),
                Acceleration => pct(0.5),
                Balance => pct(0.5),
                Mics => pct(0.5),
                Bypass => flag(0.0),
            };
            let info = ParamInfo::new(id, label(t), kind, default).unit(unit);
            if wire == Split {
                let off = t.pipe_off();
                info.formatted(move |value| {
                    if value == 0.0 {
                        off.into()
                    } else {
                        note_name(value as u8 + 35)
                    }
                })
            } else if wire == TemperamentKey {
                info.formatted(|value| {
                    let note = note_name(value as u8 + 60);
                    note.trim_end_matches(|character: char| character.is_ascii_digit())
                        .to_owned()
                })
            } else {
                info
            }
        })
        .collect()
}

const DRAWBARS: [Wire; 11] = [
    Drawbar16, Drawbar513, Drawbar8, Drawbar4, Drawbar223, Drawbar2, Drawbar135, Drawbar113,
    Drawbar1, Pedal16, Pedal8,
];
const STOPS: [Wire; 14] = [
    StopPrincipal,
    StopOctave,
    StopFifteenth,
    StopMixture,
    StopStopped,
    StopChimney,
    StopNazard,
    StopTierce,
    StopGamba,
    StopTrumpet,
    StopCromorne,
    StopSubbass,
    StopOctaveBass,
    StopTrombone,
];
const WIND: [Wire; 5] = [
    WindPressure,
    WindStability,
    TremulantDepth,
    TremulantRate,
    Swell,
];
const INTONATION: [Wire; 6] = [
    PipeScale,
    PipeChiff,
    PipeNoise,
    Temperament,
    TemperamentKey,
    Distance,
];
const ROTOR: [Wire; 6] = [Drive, RotorSpeed, Acceleration, Balance, Mics, Bypass];

fn layout(t: Lang) -> DeviceLayout {
    let knobs = |params: &[Wire], row| {
        params
            .iter()
            .enumerate()
            .map(|(col, wire)| knob(col as u8, row, name(*wire)))
            .collect::<Vec<_>>()
    };
    let half = |col, row, width, slot, kind, wire| {
        Cell::half(col, row, width, slot, kind, param(name(wire)))
    };
    let toggles = |params: &[Wire], row, slot| {
        params
            .iter()
            .enumerate()
            .map(|(col, wire)| half(2 * col as u8, row, 2, slot, WidgetKind::ToggleButton, *wire))
            .collect::<Vec<_>>()
    };

    let mut register = knobs(&DRAWBARS, 0);
    register.extend(toggles(&[Tab16, Tab8, Tab4, Tab2, Reed], 1, Half::Top));
    register.extend(toggles(
        &[Bass16, Bass8, Percussion, PercSoft, PercFast],
        1,
        Half::Bottom,
    ));
    register.extend([
        half(0, 2, 2, Half::Top, WidgetKind::Dropdown, Model),
        half(2, 2, 2, Half::Top, WidgetKind::Dropdown, Harmonic),
        half(4, 2, 2, Half::Top, WidgetKind::Dropdown, Scanner),
    ]);

    let mut works: Vec<_> = knobs(
        &[
            Volume,
            Expression,
            Tuning,
            Touch,
            Click,
            Leakage,
            Brightness,
            Vibrato,
            VibratoRate,
            BassLevel,
        ],
        0,
    );
    works.extend(knobs(&[Drive, Acceleration, Balance, Mics], 1));
    works.extend([
        half(4, 1, 2, Half::Top, WidgetKind::Dropdown, RotorSpeed),
        half(4, 1, 2, Half::Bottom, WidgetKind::ToggleButton, Bypass),
        half(6, 1, 1, Half::Top, WidgetKind::Number, Split),
    ]);
    let stop_cells = STOPS
        .iter()
        .enumerate()
        .map(|(index, wire)| {
            let row = index as u8 / 8;
            let slot = if index % 8 < 4 {
                Half::Top
            } else {
                Half::Bottom
            };
            half(
                (index as u8 % 4) * 3,
                row,
                3,
                slot,
                WidgetKind::ToggleButton,
                *wire,
            )
        })
        .collect();
    let mut pipe_works = knobs(
        &[
            WindPressure,
            WindStability,
            TremulantDepth,
            TremulantRate,
            PipeScale,
            PipeChiff,
            PipeNoise,
        ],
        0,
    );
    pipe_works.extend([
        half(0, 1, 2, Half::Top, WidgetKind::Dropdown, Temperament),
        half(3, 1, 2, Half::Top, WidgetKind::Number, TemperamentKey),
        half(5, 1, 2, Half::Top, WidgetKind::Dropdown, Distance),
        half(7, 1, 3, Half::Top, WidgetKind::ToggleButton, Swell),
    ]);

    let accordion_only = |cell: Cell| {
        cell.enabled_when(
            komponist_model::params::ParamId::new(name(AccBuild)),
            0.0,
            0.0,
        )
    };
    let mut reeds = [
        AccBassLevel,
        AccMusette,
        AccCassotto,
        AccResponse,
        AccAir,
        AccKeyNoise,
        AccBreathing,
    ]
    .into_iter()
    .enumerate()
    .map(|(index, wire)| {
        let control = knob(index as u8, 0, name(wire));
        if matches!(wire, AccBassLevel | AccMusette | AccBreathing) {
            accordion_only(control)
        } else {
            control
        }
    })
    .collect::<Vec<_>>();
    reeds.extend([
        half(0, 1, 2, Half::Top, WidgetKind::Dropdown, AccBuild),
        half(2, 1, 2, Half::Top, WidgetKind::Dropdown, AccRegister),
        accordion_only(half(
            4,
            1,
            2,
            Half::Top,
            WidgetKind::Dropdown,
            AccBassRegister,
        )),
        accordion_only(half(0, 2, 2, Half::Top, WidgetKind::Dropdown, AccReversal)),
        half(2, 2, 2, Half::Top, WidgetKind::Dropdown, Temperament),
        half(4, 2, 1, Half::Top, WidgetKind::Number, TemperamentKey),
    ]);
    DeviceLayout::paged(vec![
        Page {
            name: t.pipe_register().into(),
            cols: 12,
            cells: register,
            dividers: vec![],
        },
        Page {
            name: t.pipe_works().into(),
            cols: 12,
            cells: works,
            dividers: vec![],
        },
        Page {
            name: t.pipe_pipes().into(),
            cols: 12,
            cells: stop_cells,
            dividers: vec![],
        },
        Page {
            name: t.pipe_wind().into(),
            cols: 12,
            cells: pipe_works,
            dividers: vec![],
        },
        Page {
            name: t.pipe_acc_reeds().into(),
            cols: 12,
            cells: reeds,
            dividers: vec![],
        },
    ])
}

/// Author IDs for the registered stops and drawbars used by the CLAP part menu.
pub fn register_params() -> impl Iterator<Item = &'static str> {
    DRAWBARS
        .into_iter()
        .chain([
            Percussion, Harmonic, PercSoft, PercFast, Scanner, Tab16, Tab8, Tab4, Tab2, Reed,
            Bass16, Bass8,
        ])
        .map(name)
}

/// Author IDs for the shared electric models' speaker and amplifier controls.
pub fn rotor_params() -> impl Iterator<Item = &'static str> {
    ROTOR.into_iter().map(name)
}

/// Author IDs for the pipe organ's stop registration.
pub fn pipe_register_params() -> impl Iterator<Item = &'static str> {
    STOPS.into_iter().map(name)
}

/// Author IDs for the pipe organ's wind supply and swell box.
pub fn wind_params() -> impl Iterator<Item = &'static str> {
    WIND.into_iter().map(name)
}

/// Author IDs for the pipe organ's voicing and acoustic perspective.
pub fn intonation_params() -> impl Iterator<Item = &'static str> {
    INTONATION.into_iter().map(name)
}

/// Registration controls for the free-reed instrument.
pub fn accordion_register_params() -> impl Iterator<Item = &'static str> {
    [AccBuild, AccRegister, AccBassRegister, AccBassLevel]
        .into_iter()
        .map(name)
}

/// Bellows controls for the free-reed instrument.
pub fn accordion_wind_params() -> impl Iterator<Item = &'static str> {
    [AccResponse, AccAir, AccBreathing, AccReversal]
        .into_iter()
        .map(name)
}

fn presets() -> &'static [Preset] {
    const ACCORDION: f64 = ACCORDION_MODEL_INDEX as f64;
    static PRESETS: [Preset; 12] = [
        Preset::new("Gospel", &[("scanner", 6.0), ("rotor_speed", 2.0)]),
        Preset::new("Jazz Trio", &[("percussion", 1.0), ("perc_soft", 1.0)]),
        Preset::new(
            "Full Bars",
            &[
                ("volume", -8.8),
                ("drawbar_4", 8.0),
                ("drawbar_2_2_3", 8.0),
                ("drawbar_2", 8.0),
                ("drawbar_1_3_5", 8.0),
                ("drawbar_1_1_3", 8.0),
                ("drawbar_1", 8.0),
                ("drive", 0.55),
            ],
        ),
        Preset::new(
            "Sixties",
            &[
                ("model", 1.0),
                ("tab_4", 1.0),
                ("reed", 1.0),
                ("vibrato_depth", 0.65),
            ],
        ),
        Preset::new(
            "Plenum",
            &[
                ("model", 2.0),
                ("stop_principal_8", 1.0),
                ("stop_octave_4", 1.0),
                ("stop_fifteenth_2", 1.0),
                ("stop_mixture", 1.0),
                ("stop_stopped_8", 0.0),
                ("stop_chimney_4", 0.0),
                ("stop_nazard_2_2_3", 0.0),
                ("stop_tierce_1_3_5", 0.0),
                ("stop_gamba_8", 0.0),
                ("stop_trumpet_8", 0.0),
                ("stop_cromorne_8", 0.0),
                ("stop_subbass_16", 1.0),
                ("stop_octave_bass_8", 1.0),
                ("stop_trombone_16", 0.0),
                ("wind_stability", 0.6),
            ],
        ),
        Preset::new(
            "Flute Choir",
            &[
                ("volume", -4.5),
                ("model", 2.0),
                ("stop_principal_8", 0.0),
                ("stop_octave_4", 0.0),
                ("stop_fifteenth_2", 0.0),
                ("stop_mixture", 0.0),
                ("stop_stopped_8", 1.0),
                ("stop_chimney_4", 1.0),
                ("stop_nazard_2_2_3", 1.0),
                ("stop_tierce_1_3_5", 0.0),
                ("stop_gamba_8", 0.0),
                ("stop_trumpet_8", 0.0),
                ("stop_cromorne_8", 0.0),
                ("stop_subbass_16", 1.0),
                ("stop_octave_bass_8", 0.0),
                ("stop_trombone_16", 0.0),
            ],
        ),
        Preset::new(
            "Cornet",
            &[
                ("model", 2.0),
                ("stop_principal_8", 0.0),
                ("stop_octave_4", 0.0),
                ("stop_fifteenth_2", 1.0),
                ("stop_mixture", 0.0),
                ("stop_stopped_8", 1.0),
                ("stop_chimney_4", 1.0),
                ("stop_nazard_2_2_3", 1.0),
                ("stop_tierce_1_3_5", 1.0),
                ("stop_gamba_8", 0.0),
                ("stop_trumpet_8", 0.0),
                ("stop_cromorne_8", 0.0),
                ("stop_subbass_16", 0.0),
                ("stop_octave_bass_8", 0.0),
                ("stop_trombone_16", 0.0),
            ],
        ),
        Preset::new(
            "Trumpet Solo",
            &[
                ("volume", -3.1),
                ("model", 2.0),
                ("stop_principal_8", 0.0),
                ("stop_octave_4", 0.0),
                ("stop_fifteenth_2", 0.0),
                ("stop_mixture", 0.0),
                ("stop_stopped_8", 0.0),
                ("stop_chimney_4", 0.0),
                ("stop_nazard_2_2_3", 0.0),
                ("stop_tierce_1_3_5", 0.0),
                ("stop_gamba_8", 0.0),
                ("stop_trumpet_8", 1.0),
                ("stop_cromorne_8", 0.0),
                ("stop_subbass_16", 1.0),
                ("stop_octave_bass_8", 0.0),
                ("stop_trombone_16", 0.0),
            ],
        ),
        Preset::new(
            "Chapel",
            &[
                ("volume", 3.8),
                ("model", 2.0),
                ("stop_principal_8", 0.0),
                ("stop_octave_4", 0.0),
                ("stop_fifteenth_2", 0.0),
                ("stop_mixture", 0.0),
                ("stop_stopped_8", 1.0),
                ("stop_chimney_4", 0.0),
                ("stop_nazard_2_2_3", 0.0),
                ("stop_tierce_1_3_5", 0.0),
                ("stop_gamba_8", 1.0),
                ("stop_trumpet_8", 0.0),
                ("stop_cromorne_8", 0.0),
                ("stop_subbass_16", 1.0),
                ("stop_octave_bass_8", 0.0),
                ("stop_trombone_16", 0.0),
                ("swell", 1.0),
                ("expression", 0.5),
                ("wind_stability", 0.15),
                ("distance", 1.0),
            ],
        ),
        Preset::new(
            "Musette",
            &[
                ("model", ACCORDION),
                ("expression", 0.625),
                ("acc_register", 6.0),
                ("acc_musette", 22.0),
            ],
        ),
        Preset::new(
            "Tango",
            &[
                ("volume", -4.7),
                ("model", ACCORDION),
                ("expression", 0.625),
                ("acc_register", 4.0),
                ("acc_musette", 0.0),
            ],
        ),
        Preset::new(
            "Harmonium",
            &[
                ("volume", -11.4),
                ("model", ACCORDION),
                ("expression", 0.625),
                ("acc_build", 1.0),
                ("acc_register", 3.0),
            ],
        ),
    ];
    &PRESETS
}
