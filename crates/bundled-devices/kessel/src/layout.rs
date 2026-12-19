//! Kessel's card (concept §5.2, mockups in the anatomy proposal, internal notes): the kit page,
//! then one page per pad in pad-bank order (Bassdrum, Snare, Hi-Hat, Toms, Ride, Crash).
//!
//! Every component page keeps its model switch, tuning, pan and level in fixed places; the other
//! cells follow the model switch ([`CellParam::PerValue`]): an acoustic parameter while the part
//! is acoustic, the analog circuit's parameter in the same place while it is analog, and an empty
//! dimmed cell where the analog circuit has fewer controls. The toms page picks tom 1, 2 or 3
//! with a switch ([`TOM_VIEW`]) above the per-tom cells; the model switch is shared.
//!
//! The CLAP bundle adds canvas and contextual controls to this core layout.
//! `tests/contract.rs` checks that every parameter is on the card exactly once.

use komponist_i18n::Lang;
use komponist_model::params::ParamId;
use komponist_model::params::layout::{Cell, CellParam, DeviceLayout, Half, Page, WidgetKind};

use crate::params::Obj;

/// The context key of the toms page's tom switch: `1`, `2` or `3`.
pub const TOM_VIEW: &str = "tom";

/// The toms the switch chooses between: context value and label (the same in every language).
pub const TOMS: &[(&str, &str)] = &[("1", "Tom 1"), ("2", "Tom 2"), ("3", "Tom 3")];

/// Parameter suffixes in cell order, with one entry per available model in each cell.
type ModelCells<const N: usize> = &'static [[Option<&'static str>; N]];

const KICK: ModelCells<3> = &[
    [Some("size"), Some("analog_click"), Some("fm_ratio")],
    [Some("pitch_drop"), Some("analog_decay"), Some("fm_index")],
    [Some("head"), Some("analog_depth"), Some("fm_mod_decay")],
    [Some("reso_head"), Some("analog_time"), Some("fm_decay")],
    [Some("reso_tune"), Some("analog_drive"), Some("fm_depth")],
    [Some("damping"), Some("analog_tone"), Some("fm_time")],
    [Some("shell"), None, None],
    [Some("beater"), None, None],
    [Some("strike"), None, None],
    [Some("mic"), None, None],
];

const SNARE: ModelCells<3> = &[
    [Some("size"), Some("analog_interval"), Some("fm_ratio")],
    [Some("depth"), Some("analog_decay"), Some("fm_index")],
    [Some("head"), Some("analog_noise"), Some("fm_decay")],
    [
        Some("overtones"),
        Some("analog_noise_decay"),
        Some("fm_noise"),
    ],
    [
        Some("damping"),
        Some("analog_bright"),
        Some("fm_noise_decay"),
    ],
    [Some("shell"), None, None],
    [Some("wire_tension"), None, None],
    [Some("wires"), None, None],
    [Some("rim_tone"), None, None],
    [Some("stick"), None, None],
    [Some("strike"), None, None],
];

/// The clap's cells (full ids, not prefixed by `snare_`).
const CLAP: ModelCells<3> = &[
    [
        Some("clap_hands"),
        Some("clap_analog_spread"),
        Some("clap_analog_spread"),
    ],
    [
        Some("clap_spread"),
        Some("clap_analog_bright"),
        Some("clap_analog_bright"),
    ],
    [
        Some("clap_cavity"),
        Some("clap_analog_decay"),
        Some("clap_analog_decay"),
    ],
];

const TOM: ModelCells<3> = &[
    [Some("pitch_drop"), Some("analog_decay"), Some("fm_ratio")],
    [Some("damping"), Some("analog_depth"), Some("fm_index")],
    [Some("decay"), Some("analog_time"), Some("fm_decay")],
    [Some("strike"), Some("analog_noise"), Some("fm_depth")],
    [Some("attack"), None, Some("fm_time")],
];

const HATS: ModelCells<3> = &[
    [Some("opening"), Some("analog_spread"), Some("fm_ratio")],
    [Some("pressure"), Some("analog_bright"), Some("fm_index")],
    [Some("pedal"), Some("analog_reso"), Some("fm_feedback")],
    [Some("tip"), Some("analog_closed"), Some("fm_bright")],
    [Some("decay"), Some("analog_open"), Some("fm_closed")],
    [Some("bright"), None, Some("fm_open")],
];

const RIDE: ModelCells<3> = &[
    [Some("bell"), Some("analog_spread"), Some("fm_ratio")],
    [Some("rivets"), Some("analog_bell"), Some("fm_index")],
    [Some("decay"), Some("analog_bright"), Some("fm_feedback")],
    [Some("bright"), Some("analog_decay"), Some("fm_bell")],
    [None, None, Some("fm_decay")],
];

const CRASH: ModelCells<3> = &[
    [Some("decay"), Some("analog_spread"), Some("fm_ratio")],
    [Some("bright"), Some("analog_noise"), Some("fm_index")],
    [Some("attack"), Some("analog_bright"), Some("fm_feedback")],
    [None, Some("analog_decay"), Some("fm_noise")],
    [None, None, Some("fm_decay")],
];

fn id(key: &str) -> CellParam {
    CellParam::Id(ParamId::new(key))
}

/// The first available cell is below the level, followed by the remaining columns.
fn positions(cols: u8, model_cols: u8) -> impl Iterator<Item = (u8, u8)> {
    std::iter::once((1, 2)).chain((2..cols).flat_map(move |col| {
        let first_row = u8::from(col < model_cols);
        (first_row..3).map(move |row| (col, row))
    }))
}

/// Model-dependent cells following `model`; `prefix` makes the full ids (`kick_size`, or
/// `tom{tom}_decay` for the toms' templates).
fn following<const N: usize>(
    model: &str,
    prefix: &str,
    parameters: ModelCells<N>,
    at: &mut dyn Iterator<Item = (u8, u8)>,
    cells: &mut Vec<Cell>,
) {
    for models in parameters {
        let (col, row) = at.next().expect("a free cell");
        let full = |p: &Option<&str>| {
            p.map(|p| {
                if p.starts_with("clap_") {
                    p.to_owned()
                } else {
                    format!("{prefix}_{p}")
                }
            })
        };
        cells.push(Cell::span(
            col,
            row,
            1,
            1,
            WidgetKind::Knob,
            CellParam::PerValue {
                follows: model.to_owned(),
                ids: models.iter().map(full).collect(),
            },
        ));
    }
}

/// A component page with one column per model option in the switch, so its labels fit.
fn component<const N: usize>(name: &str, obj: Obj, cols: u8, groups: &[ModelCells<N>]) -> Page {
    let p = obj.prefix();
    let model = format!("{p}_model");
    let model_cols = N as u8;
    let mut cells = vec![
        Cell::half(0, 0, model_cols, Half::Top, WidgetKind::Segment, id(&model)),
        Cell::knob(0, 1, ParamId::new(format!("{p}_tune"))),
        Cell::knob(0, 2, ParamId::new(format!("{p}_pan"))),
        Cell::knob(1, 1, ParamId::new(format!("{p}_level"))),
    ];
    let mut at = positions(cols, model_cols);
    for pairs in groups {
        following(&model, p, pairs, &mut at, &mut cells);
    }
    Page {
        name: name.to_owned(),
        cols,
        cells,
        dividers: vec![1],
    }
}

/// The toms page: the shared model switch, the tom switch, then tom `{tom}`'s cells.
fn toms(t: Lang) -> Page {
    let tpl = |what: &str| CellParam::Template(format!("tom{{{TOM_VIEW}}}_{what}"));
    let mut cells = vec![
        Cell::half(0, 0, 3, Half::Top, WidgetKind::Segment, id("toms_model")),
        Cell::half(
            3,
            0,
            3,
            Half::Top,
            WidgetKind::Segment,
            CellParam::choice(TOM_VIEW, t.label_kessel_tom(), TOMS.to_vec()),
        ),
        Cell::span(0, 1, 1, 1, WidgetKind::Knob, tpl("tune")),
        Cell::span(0, 2, 1, 1, WidgetKind::Knob, tpl("pan")),
        Cell::span(1, 1, 1, 1, WidgetKind::Knob, tpl("level")),
    ];
    let mut at = std::iter::once((1, 2)).chain((2..6).flat_map(|c| (1..3).map(move |r| (c, r))));
    following(
        "toms_model",
        &format!("tom{{{TOM_VIEW}}}"),
        TOM,
        &mut at,
        &mut cells,
    );
    Page {
        name: t.page_kessel_toms().to_owned(),
        cols: 6,
        cells,
        dividers: vec![1],
    }
}

/// The kit page (the pad bank's overview).
fn kit(t: Lang) -> Page {
    let k = |col, row, key: &str| Cell::knob(col, row, ParamId::new(key));
    Page {
        name: t.page_kessel_kit().to_owned(),
        cols: 5,
        cells: vec![
            k(0, 0, "kit_tune"),
            k(0, 1, "kit_dynamics"),
            Cell::half(
                0,
                2,
                2,
                Half::Top,
                WidgetKind::Segment,
                id("kit_perspective"),
            ),
            k(1, 0, "kit_overheads"),
            k(1, 1, "kit_width"),
            k(2, 0, "kit_room"),
            k(2, 1, "kit_room_size"),
            k(2, 2, "kit_resonance"),
            Cell::span(3, 0, 2, 1, WidgetKind::KnobLarge, id("kit_volume")),
        ],
        dividers: vec![1, 2],
    }
}

/// The pages in pad-bank order: kit, kick, snare, hi-hat, toms, ride, crash.
pub fn layout(t: Lang) -> DeviceLayout {
    DeviceLayout::paged(vec![
        kit(t),
        component(t.page_kessel_kick(), Obj::Kick, 6, &[KICK]),
        component(t.page_kessel_snare(), Obj::Snare, 7, &[SNARE, CLAP]),
        component(t.page_kessel_hats(), Obj::Hats, 4, &[HATS]),
        toms(t),
        component(t.page_kessel_ride(), Obj::Ride, 4, &[RIDE]),
        component(t.page_kessel_crash(), Obj::Crash, 4, &[CRASH]),
    ])
}
