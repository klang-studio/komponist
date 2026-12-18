//! Kessel's card (concept §5.2, mockups in the anatomy proposal, internal notes): the kit page,
//! then one page per pad in pad-bank order (Bassdrum, Snare, Hi-Hat, Toms, Ride, Crash).
//!
//! Every component page keeps its model switch, tuning, pan and level in fixed places; the other
//! cells follow the model switch ([`CellParam::PerValue`]): an acoustic parameter while the part
//! is acoustic, the analog circuit's parameter in the same place while it is analog, and an empty
//! dimmed cell where the analog circuit has fewer controls. The toms page picks tom 1, 2 or 3
//! with a switch ([`TOM_VIEW`]) above the per-tom cells; the model switch is shared.
//!
//! The drawings and the playing feedback come with #582; the pages are plain cells until then.
//! `tests/contract.rs` checks that every parameter is on the card exactly once.

use komponist_i18n::Lang;
use komponist_model::params::ParamId;
use komponist_model::params::layout::{Cell, CellParam, DeviceLayout, Half, Page, WidgetKind};

use crate::params::Obj;

/// The context key of the toms page's tom switch: `1`, `2` or `3`.
pub const TOM_VIEW: &str = "tom";

/// The toms the switch chooses between: context value and label (the same in every language).
pub const TOMS: &[(&str, &str)] = &[("1", "Tom 1"), ("2", "Tom 2"), ("3", "Tom 3")];

/// `(acoustic, analog)` parameter ids (suffixes after the object prefix, or `None` for an empty
/// cell) of a component page, in cell order.
type Pairs = &'static [(Option<&'static str>, Option<&'static str>)];

const KICK: Pairs = &[
    (Some("size"), Some("analog_click")),
    (Some("pitch_drop"), Some("analog_decay")),
    (Some("head"), Some("analog_depth")),
    (Some("reso_head"), Some("analog_time")),
    (Some("reso_tune"), Some("analog_drive")),
    (Some("damping"), Some("analog_tone")),
    (Some("shell"), None),
    (Some("beater"), None),
    (Some("strike"), None),
    (Some("mic"), None),
];

const SNARE: Pairs = &[
    (Some("size"), Some("analog_interval")),
    (Some("depth"), Some("analog_decay")),
    (Some("head"), Some("analog_noise")),
    (Some("overtones"), Some("analog_noise_decay")),
    (Some("damping"), Some("analog_bright")),
    (Some("shell"), None),
    (Some("wire_tension"), None),
    (Some("wires"), None),
    (Some("rim_tone"), None),
    (Some("stick"), None),
    (Some("strike"), None),
];

/// The clap's cells (full ids, not prefixed by `snare_`).
const CLAP: Pairs = &[
    (Some("clap_hands"), Some("clap_analog_spread")),
    (Some("clap_spread"), Some("clap_analog_bright")),
    (Some("clap_cavity"), Some("clap_analog_decay")),
];

const TOM: Pairs = &[
    (Some("pitch_drop"), Some("analog_decay")),
    (Some("damping"), Some("analog_depth")),
    (Some("decay"), Some("analog_time")),
    (Some("strike"), Some("analog_noise")),
    (Some("attack"), None),
];

const HATS: Pairs = &[
    (Some("opening"), Some("analog_spread")),
    (Some("pressure"), Some("analog_bright")),
    (Some("pedal"), Some("analog_reso")),
    (Some("tip"), Some("analog_closed")),
    (Some("decay"), Some("analog_open")),
    (Some("bright"), None),
];

const RIDE: Pairs = &[
    (Some("bell"), Some("analog_spread")),
    (Some("rivets"), Some("analog_bell")),
    (Some("decay"), Some("analog_bright")),
    (Some("bright"), Some("analog_decay")),
];

const CRASH: Pairs = &[
    (Some("decay"), Some("analog_spread")),
    (Some("bright"), Some("analog_noise")),
    (Some("attack"), Some("analog_bright")),
    (None, Some("analog_decay")),
];

fn id(key: &str) -> CellParam {
    CellParam::Id(ParamId::new(key))
}

/// The cell positions after the fixed cells: column 1 row 2 (rows 0–1 hold the model switch and
/// the level), then the further columns top to bottom.
fn positions(cols: u8) -> impl Iterator<Item = (u8, u8)> {
    std::iter::once((1, 2)).chain((2..cols).flat_map(|c| (0..3).map(move |r| (c, r))))
}

/// `pairs` as cells following `model`; `prefix` makes the full ids (`kick_size`, or
/// `tom{tom}_decay` for the toms' templates).
fn following(
    model: &str,
    prefix: &str,
    pairs: Pairs,
    at: &mut dyn Iterator<Item = (u8, u8)>,
    cells: &mut Vec<Cell>,
) {
    for (acoustic, analog) in pairs {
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
                ids: vec![full(acoustic), full(analog)],
            },
        ));
    }
}

/// A component page: the model switch over columns 0–1, tuning and pan in column 0, level in
/// column 1, the rest following the model.
fn component(name: &str, obj: Obj, cols: u8, groups: &[Pairs]) -> Page {
    let p = obj.prefix();
    let model = format!("{p}_model");
    let mut cells = vec![
        Cell::half(0, 0, 2, Half::Top, WidgetKind::Segment, id(&model)),
        Cell::knob(0, 1, ParamId::new(format!("{p}_tune"))),
        Cell::knob(0, 2, ParamId::new(format!("{p}_pan"))),
        Cell::knob(1, 1, ParamId::new(format!("{p}_level"))),
    ];
    let mut at = positions(cols);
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
        Cell::half(0, 0, 2, Half::Top, WidgetKind::Segment, id("toms_model")),
        Cell::half(
            2,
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
    let mut at = std::iter::once((1, 2)).chain((2..5).flat_map(|c| (1..3).map(move |r| (c, r))));
    following(
        "toms_model",
        &format!("tom{{{TOM_VIEW}}}"),
        TOM,
        &mut at,
        &mut cells,
    );
    Page {
        name: t.page_kessel_toms().to_owned(),
        cols: 5,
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
        component(t.page_kessel_kick(), Obj::Kick, 5, &[KICK]),
        component(t.page_kessel_snare(), Obj::Snare, 7, &[SNARE, CLAP]),
        component(t.page_kessel_hats(), Obj::Hats, 4, &[HATS]),
        toms(t),
        component(t.page_kessel_ride(), Obj::Ride, 3, &[RIDE]),
        component(t.page_kessel_crash(), Obj::Crash, 3, &[CRASH]),
    ])
}
