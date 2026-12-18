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
/// The gaps (32–95 and 96–159) are reserved for pipes and free reeds.
#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(u16)]
pub(crate) enum Wire {
    Model = 0,
    Volume = 1,
    Expression = 2,
    Tuning = 3,
    Split = 4,
    Touch = 5,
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

const TABLE: [AuthorParam; 41] = [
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
                Model => choice(&[t.pipe_tonewheel(), t.pipe_transistor()], 0.0),
                Volume => (ParamKind::lin(-60.0, 6.0), -6.0, Unit::Db),
                Expression => pct(1.0),
                Tuning => (ParamKind::lin(415.0, 466.0), 440.0, Unit::Hz),
                Split => (ParamKind::Int { min: 0, max: 37 }, 13.0, Unit::None),
                Touch => pct(0.0),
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

fn presets() -> &'static [Preset] {
    static PRESETS: [Preset; 4] = [
        Preset::new("Gospel", &[("scanner", 6.0), ("rotor_speed", 2.0)]),
        Preset::new("Jazz Trio", &[("percussion", 1.0), ("perc_soft", 1.0)]),
        Preset::new(
            "Full Bars",
            &[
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
    ];
    &PRESETS
}
