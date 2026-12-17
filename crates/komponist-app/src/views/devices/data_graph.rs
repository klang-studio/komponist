//! The device-data graphs of a card (#425): `steps` and `sample_grid` cells drawn by
//! `komponist_ui::widgets::device::graph::{steps, sample_grid}` from the card's device-data array
//! ([`Card::data_array`]) and the parameters behind the graph's slots.
//!
//! **Device data (#424).** The values come from [`Card::data_array`]; while it has none (the
//! device has not reported a snapshot yet), the cell keeps the graph placeholder. The widgets'
//! edits ([`DataEdit`]: one write per stroke or command, or a template action) become one
//! [`crate::actions::PluginAction::EditDeviceData`] each in [`data_edit`]: the device applies
//! it as one captured, undoable edit. The loop and release handles set their parameters like any graph handle (one
//! undo gesture per drag).

use egui::{Rect, Ui};
use komponist_model::params::ParamContext;
use komponist_plugin_contract::device_data::Edit;
use komponist_plugin_contract::native_layout::{self, DataFormat, DataStyle, GraphVariant, Widget};
use komponist_tokens::TrackPalette;
use komponist_ui::widgets::device::graph::Look;
use komponist_ui::widgets::device::graph::data::{DataEdit, DataView, Templates};
use komponist_ui::widgets::device::graph::sample_grid::SampleGrid;
use komponist_ui::widgets::device::graph::steps::{StepMarker, Steps};

use super::cells::{action_menu_list, begin_param, edit_device_data, set, touch_action};
use super::layout::{Cell, GraphBinding, GraphConfig};
use super::model::{Card, DataArrayView, Param};
use crate::actions::Action;
use crate::undo_label;
use crate::views::gesture::{Touch, gesture_touch};

/// The data role of the values of a step or sample graph.
const VALUES: &str = "values";

/// What the graph cell knows besides the card: its title, description, the selected variant of a
/// graph that follows a selector, and its parameter slots.
pub(super) struct GraphCell<'a, 'c> {
    pub binding: &'a GraphBinding,
    pub cell: &'a Cell,
    pub ctx: &'a ParamContext,
    pub native: Option<&'a native_layout::Graph>,
    pub variant: Option<&'a GraphVariant>,
    pub title: &'a str,
    pub description: Option<&'a str>,
    pub lookup: &'a dyn Fn(&str) -> Option<&'c Param>,
}

/// Draws a `steps` or `sample_grid` cell; `false` while the card has no values for its array
/// (the caller shows the placeholder).
pub(super) fn show(
    cu: &mut Ui,
    out: &mut Vec<Action>,
    card: &Card,
    palette: &TrackPalette,
    g: &GraphCell<'_, '_>,
    rect: Rect,
) -> bool {
    let key = g
        .variant
        .and_then(|variant| variant.data.get(VALUES).cloned())
        .or_else(|| g.native.and_then(|graph| graph.data.get(VALUES).cloned()))
        .or_else(|| g.binding.resolved_data(VALUES, g.ctx).ok().flatten());
    let Some(key) = key else { return false };
    let Some(data) = card.data_array(&key) else {
        return false;
    };
    let t = komponist_ui::lang(cu.ctx());
    let rows: Vec<String> = data
        .array
        .rows
        .iter()
        .map(|labels| {
            card.native_layout
                .as_ref()
                .and_then(|layout| layout.label(labels, t.code()))
                .unwrap_or_default()
                .to_owned()
        })
        .collect();
    let mode = (g.lookup)("mode").map(|p| p.value.round().max(0.0) as usize);
    // Macro mapping takes the clicks: no stroke the device would never get.
    let view = data_view(&data, &rows, mode).editable(data.editable && !card.macro_mapping);
    let menu = template_menu(cu.ctx(), card, g.binding);
    let entries: Vec<(u32, String)> = menu.as_ref().map_or_else(Vec::new, |(_, list)| {
        list.iter()
            .map(|(id, label)| (*id, (*label).to_owned()))
            .collect()
    });
    let templates = menu.as_ref().map(|(name, _)| Templates {
        label: name,
        entries: &entries,
    });
    let look = if card.bypass || card.macro_mapping {
        Look::Bypass
    } else {
        Look::Normal
    };
    // One editor state per array: a selector that switches arrays mid-stroke starts afresh.
    let id = cu
        .scope_id()
        .with(("komponist_data_graph", g.cell.col, g.cell.row, &key));
    let size = rect.size();
    let edit = match g.binding.config {
        GraphConfig::Steps => {
            let slot = |name: &str| (g.lookup)(name).map(|p| p.value.round());
            let step = |name: &str| {
                slot(name)
                    .filter(|v| *v >= 1.0)
                    .map(|v| v.min(f64::from(u16::MAX)) as u16)
            };
            let len = slot("len").map_or(data.values.len(), |v| v.max(1.0) as usize);
            let looped = step("loop_start").zip(step("loop_end"));
            let shown = cu
                .scope_builder(egui::UiBuilder::new().max_rect(rect), |gu| {
                    Steps::new(view, g.title, size, palette)
                        .len(len)
                        .looped(looped)
                        .release(step("release"))
                        .on((g.lookup)("on").is_none_or(|p| p.value >= 0.5))
                        .playheads(&data.playheads)
                        .look(look)
                        .templates(templates)
                        .description(g.description)
                        .id(id)
                        .show(gu)
                })
                .inner;
            if !card.macro_mapping {
                markers(cu, out, card, g, &shown);
            }
            shown.edit
        }
        _ => {
            let shown = cu
                .scope_builder(egui::UiBuilder::new().max_rect(rect), |gu| {
                    SampleGrid::new(view, g.title, size, palette)
                        .look(look)
                        .templates(templates)
                        .description(g.description)
                        .id(id)
                        .show(gu)
                })
                .inner;
            shown.edit
        }
    };
    if let Some(edit) = edit.filter(|_| !card.macro_mapping) {
        data_edit(out, card, &key, edit, g.title, menu.as_ref());
    }
    true
}

/// The widget's view of `data`: its domain and style, the display range and format of mode
/// `mode` (the plain value of the graph's `mode` slot) when the array declares modes.
pub(super) fn data_view<'a>(
    data: &DataArrayView<'a>,
    rows: &'a [String],
    mode: Option<usize>,
) -> DataView<'a> {
    let array = data.array;
    let mut view = DataView::new(data.values, array.min, array.max)
        .style(array.style.unwrap_or(DataStyle::Stack))
        .default_value(array.default)
        .rows(rows)
        .editable(data.editable)
        .revision(data.revision);
    let format = array.format.unwrap_or(DataFormat::Number);
    view = view.mode((array.min, array.max), format);
    if let Some(m) = mode.and_then(|mode| array.modes.get(mode)) {
        view = view.mode((m.min, m.max), m.format.unwrap_or(format));
    }
    view
}

/// The action menu the graph names (`actions`) for its „Vorlage ▸“ submenu: the menu's name and
/// the entries of its current list, read as the action-menu cell reads them.
fn template_menu<'c>(
    ctx: &egui::Context,
    card: &'c Card,
    binding: &GraphBinding,
) -> Option<(&'c str, Vec<(u32, &'c str)>)> {
    let key = binding.actions.as_deref()?;
    let menu = card
        .native_page()?
        .cells
        .iter()
        .find(|cell| cell.widget == Widget::ActionMenu && cell.key.as_deref() == Some(key))?;
    action_menu_list(ctx, card, menu)
}

/// The loop and release handles: their parameters, one undo gesture per drag.
fn markers(
    cu: &Ui,
    out: &mut Vec<Action>,
    card: &Card,
    g: &GraphCell<'_, '_>,
    shown: &komponist_ui::widgets::device::graph::steps::StepsOutput,
) {
    let slot = |marker: StepMarker| match marker {
        StepMarker::LoopStart => "loop_start",
        StepMarker::LoopEnd => "loop_end",
        StepMarker::Release => "release",
    };
    let first = shown
        .selected
        .or(shown.markers.first().map(|(m, _)| *m))
        .and_then(|m| (g.lookup)(slot(m)));
    let wire = first.map_or(u32::MAX, |p| p.wire);
    let touch = Touch {
        drag_started: shown.touch.drag_started,
        dragged: shown.touch.dragging,
        drag_stopped: shown.touch.drag_stopped,
        wheel: false,
        hovered: shown.response.hovered(),
    };
    let owner = shown.response.id.with("komponist_step_markers");
    gesture_touch(
        cu.ctx(),
        owner,
        touch,
        !shown.markers.is_empty(),
        || begin_param(card, wire),
        out,
        |out| {
            for (marker, step) in &shown.markers {
                if let Some(p) = (g.lookup)(slot(*marker)) {
                    set(out, card, p, f64::from(*step));
                }
            }
        },
    );
    if (shown.touch.clicked || shown.touch.dragging || !shown.markers.is_empty())
        && let Some(p) = first
    {
        let gesture = crate::views::gesture::holding(cu.ctx(), owner);
        out.push(touch_action(card, p, shown.touch.dragging, gesture));
    }
}

/// An edit of the device-data array `key` of the card's device, computed from the values at the
/// edit's revision, as one device edit and one undo step: a write named after its [`DataOp`] and
/// the graph `title` („Spur A: Zeichnen“), a template after the action menu and its entry
/// („Vorlage: Kurz“), the label the action-menu cell gives the same action. A template that is no
/// longer in `menu` is dropped.
///
/// [`DataOp`]: undo_label::DataOp
fn data_edit(
    out: &mut Vec<Action>,
    card: &Card,
    key: &str,
    edit: DataEdit,
    title: &str,
    menu: Option<&(&str, Vec<(u32, &str)>)>,
) {
    let (revision, edit, label) = match edit {
        DataEdit::Write {
            revision,
            offset,
            values,
            op,
        } => {
            let Some(array) = card.data_index(key) else {
                return;
            };
            let edit = Edit::Write {
                array,
                offset,
                values,
            };
            (revision, edit, undo_label::device_data(op, title))
        }
        DataEdit::Action { revision, id } => {
            let Some(label) = menu.and_then(|(name, list)| {
                let (_, entry) = list.iter().find(|(entry, _)| *entry == id)?;
                Some(undo_label::device_action(name, entry))
            }) else {
                return;
            };
            (revision, Edit::Action { id }, label)
        }
    };
    out.push(edit_device_data(card, revision, edit, label));
}

#[cfg(test)]
mod tests {
    use super::*;
    use komponist_plugin_contract::native_layout::{DataArray, DataMode};

    #[test]
    fn the_view_takes_the_mode_of_the_mode_slot() {
        let array = DataArray {
            key: "seq.arp".into(),
            len: 4,
            min: -12,
            max: 127,
            default: 0,
            style: Some(DataStyle::Value),
            format: None,
            modes: vec![
                DataMode {
                    min: -12,
                    max: 24,
                    format: None,
                },
                DataMode {
                    min: 0,
                    max: 127,
                    format: Some(DataFormat::Note),
                },
            ],
            rows: Vec::new(),
        };
        let values = [0, 4, 7, 12];
        let data = DataArrayView {
            array: &array,
            values: &values,
            editable: true,
            revision: 3,
            playheads: vec![1],
        };
        let offset = data_view(&data, &[], Some(0));
        assert_eq!(
            (offset.range, offset.format),
            ((-12, 24), DataFormat::Number)
        );
        assert_eq!((offset.style, offset.revision), (DataStyle::Value, 3));
        let fixed = data_view(&data, &[], Some(1));
        assert_eq!((fixed.range, fixed.format), ((0, 127), DataFormat::Note));
        let none = data_view(&data, &[], None);
        assert_eq!(none.range, (-12, 127));
        assert_eq!(data_view(&data, &[], Some(9)).range, (-12, 127));
    }
}
