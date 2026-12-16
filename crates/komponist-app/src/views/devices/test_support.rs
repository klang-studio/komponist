//! Shared helpers of the device-cell tests (`cells`, `canvas_tests`): a card with one cell of
//! every kind that edits a parameter, and the parameter changes a harness sent.

use egui::{Rect, Ui};
use komponist_model::DeviceId;
use komponist_model::params::{ParamId, ParamInfo, ParamKind};
use komponist_tokens::TrackPalette;

use super::cells::{choice_defaults, draw_cell};
use super::layout::{Cell, CellParam, DeviceLayout, Half, Page, WidgetKind};
use super::model::{Card, Param};
use crate::actions::{Action, PluginAction};

pub(super) fn draw_test_cell(
    ui: &mut Ui,
    out: &mut Vec<Action>,
    card: &Card,
    palette: &TrackPalette,
    cell: &Cell,
    rect: Rect,
) {
    draw_cell(
        ui,
        out,
        card,
        palette,
        cell,
        rect,
        &choice_defaults(&card.layout),
    );
}

pub(super) fn param(wire: u32, name: &str, kind: ParamKind, default: f64, value: f64) -> Param {
    let info = ParamInfo::new(ParamId::new(format!("p{wire}")), name, kind, default);
    let text = info.format(value);
    Param {
        wire,
        info,
        value,
        text,
    }
}

/// A card with one cell of every kind that edits a parameter.
pub(super) fn card() -> Card {
    let id = |w: u32| ParamId::new(format!("p{w}"));
    let cells = vec![
        Cell::half(0, 0, 1, Half::Top, WidgetKind::Number, CellParam::Id(id(1))),
        Cell::half(
            1,
            0,
            2,
            Half::Top,
            WidgetKind::Segment,
            CellParam::Id(id(2)),
        ),
        Cell::half(
            0,
            1,
            1,
            Half::Top,
            WidgetKind::ToggleButton,
            CellParam::Id(id(3)),
        ),
        Cell::half(
            1,
            1,
            2,
            Half::Top,
            WidgetKind::Dropdown,
            CellParam::Id(id(4)),
        ),
        Cell::span(3, 0, 1, 2, WidgetKind::MiniFader, CellParam::Id(id(5))),
        Cell::span(0, 2, 2, 1, WidgetKind::KnobLarge, CellParam::Id(id(5))),
    ];
    Card {
        native_layout: None,
        display: None,
        asset_slots: Vec::new(),
        asset_waveforms: Default::default(),
        asset_names: Default::default(),
        pad_activity: None,
        data: None,
        step_positions: None,
        canvas_live: Default::default(),
        device: DeviceId(7),
        automation_owner: None,
        automation: Default::default(),
        macros: Default::default(),
        macro_mapping: false,
        macro_mappings: 0,
        name: "Test".into(),
        tag: "CLAP",
        instrument: false,
        midi_effect: false,
        bypass: false,
        state: super::model::CardState::Ok,
        warning: None,
        params: vec![
            param(1, "Stimmen", ParamKind::Int { min: 1, max: 16 }, 8.0, 8.0),
            param(
                2,
                "Typ",
                ParamKind::Enum(vec!["LC".into(), "LS".into(), "Gl.".into()]),
                0.0,
                0.0,
            ),
            param(3, "Loop", ParamKind::Bool, 0.0, 0.0),
            param(
                4,
                "Kit",
                ParamKind::Enum(vec!["808".into(), "909".into()]),
                0.0,
                0.0,
            ),
            param(5, "Level", ParamKind::lin(0.0, 1.0), 0.5, 0.5),
        ],
        bundled: false,
        open: false,
        layout: DeviceLayout::single(Page {
            name: String::new(),
            cols: 4,
            cells,
            dividers: Vec::new(),
        }),
        page: 0,
        part: None,
        collapsed: false,
        presets: false,
        user_presets: false,
        preset: None,
        preset_name: None,
        preset_changed: false,
        has_sidechain: false,
        sidechain: None,
        width: 244.0,
        late: None,
        levels: None,
        native_meter_levels: Default::default(),
        analysis: None,
        dynamics: None,
        graph_signals: Default::default(),
    }
}

pub(super) fn set_params(h: &egui_kittest::Harness<'_, (Card, Vec<Action>)>) -> Vec<(u32, f64)> {
    h.state()
        .1
        .iter()
        .filter_map(|a| match a {
            Action::Plugin(PluginAction::SetParam { id, value, .. }) => Some((*id, *value)),
            _ => None,
        })
        .collect()
}
