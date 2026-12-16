//! The input of a display list's targets: pointing, clicks that set, audition or select, drags
//! over one or two axes, and arrow-key steps while a target has the keyboard focus.

use egui::{Id, Key, Modifiers, Pos2, Rect, Role, Sense, Ui, WidgetInfo};
use komponist_plugin_api::device_canvas::{Action as TargetAction, Axis, PanelState};

use super::geometry::{self, Affine};
use super::traversal::{Scene, Target};
use crate::actions::{Action, PluginAction};
use crate::views::devices::cells;
use crate::views::devices::model::{Card, Param};
use crate::views::gesture::gesture_actions;

/// How far one arrow key moves a focused target's parameter, in normalized units.
const KEY_STEP: f64 = 0.01;

/// Lets the user point at, click, drag and step the targets; returns the target under the
/// pointer (or with the keyboard focus) and the one being dragged.
#[allow(clippy::too_many_arguments)]
pub(super) fn interact(
    ui: &mut Ui,
    out: &mut Vec<Action>,
    card: &Card,
    scene: &Scene<'_>,
    targets: &[Target<'_>],
    map: Affine,
    id: Id,
) -> (Option<String>, Option<String>) {
    let mut hovered = None;
    let mut dragged = None;
    for target in targets {
        // A target clipped out of sight takes no input and does not reach screen readers.
        let bounds = Rect::from_points(&target.outline).intersect(target.clip);
        if !bounds.is_positive() {
            continue;
        }
        let target_id = id.with(("target", target.id));
        let response = ui.interact(bounds, target_id, Sense::click_and_drag());
        let name = (scene.label)(target.label).unwrap_or(target.label);
        let inside = |pos: Option<Pos2>| {
            pos.is_some_and(|pos| {
                target.clip.contains(pos) && geometry::contains(&target.outline, pos)
            })
        };
        match target.action {
            TargetAction::Select { selector, option } => {
                let selected = scene.state.selected(selector) == Some(*option);
                response
                    .widget_info(|| WidgetInfo::selected(Role::RadioButton, true, selected, name));
                if response.clicked()
                    && (response.interact_pointer_pos().is_none()
                        || inside(response.interact_pointer_pos()))
                {
                    cells::set_native_selection(ui.ctx(), card, selector, usize::from(*option));
                }
            }
            TargetAction::Set { param_id, value } => {
                let Some(p) = card.params.iter().find(|p| p.wire == *param_id) else {
                    continue;
                };
                let selected = card.wire_value(p, p.value) == *value;
                response
                    .widget_info(|| WidgetInfo::selected(Role::RadioButton, true, selected, name));
                let clicked = response.clicked()
                    && (response.interact_pointer_pos().is_none()
                        || inside(response.interact_pointer_pos()));
                if clicked && !selected {
                    gesture_actions(
                        &response,
                        true,
                        || cells::begin_param(card, p.wire),
                        out,
                        // The target names a CLAP value; the card edits in its displayed range.
                        |out| cells::set(out, card, p, card.value_at_wire(p, *value)),
                    );
                    out.push(cells::touch_action(card, p, false));
                }
            }
            TargetAction::Audition { key } => {
                response.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
                if response.clicked()
                    && (response.interact_pointer_pos().is_none()
                        || inside(response.interact_pointer_pos()))
                {
                    out.push(Action::Plugin(PluginAction::AuditionNote {
                        device: card.device,
                        key: *key,
                    }));
                }
            }
            TargetAction::Drag { x, y } => {
                let axes = [*x, *y].map(|axis| {
                    axis.and_then(|axis| {
                        Some((axis, card.params.iter().find(|p| p.wire == axis.param_id)?))
                    })
                });
                let Some(first) = axes.iter().flatten().next().map(|(_, p)| *p) else {
                    continue;
                };
                let text = first.text_at(first.value);
                response.widget_info(|| {
                    WidgetInfo::slider(true, first.info.to_normalized(first.value), name)
                });
                ui.ctx()
                    .accesskit_node_builder(response.id, |node| node.set_value(text));
                drag(ui, out, card, &response, &axes, map, inside);
                if response.dragged()
                    && ui.data(|data| data.get_temp::<[f64; 2]>(target_id.with("start")).is_some())
                {
                    dragged = Some(target.id.to_owned());
                }
            }
        }
        if (response.hovered() && inside(response.hover_pos())) || response.has_focus() {
            hovered = Some(target.id.to_owned());
        }
    }
    (hovered, dragged)
}

/// A drag on a target edits its axes' parameters as one gesture; the arrow keys step them
/// while it has the keyboard focus.
fn drag(
    ui: &Ui,
    out: &mut Vec<Action>,
    card: &Card,
    response: &egui::Response,
    axes: &[Option<(Axis, &Param)>; 2],
    map: Affine,
    inside: impl Fn(Option<Pos2>) -> bool,
) {
    let start = response.id.with("start");
    let position =
        |entry: &Option<(Axis, &Param)>| entry.map_or(0.0, |(_, p)| p.info.to_normalized(p.value));
    if response.drag_started() && inside(ui.input(|input| input.pointer.press_origin())) {
        let origin = [position(&axes[0]), position(&axes[1])];
        ui.data_mut(|data| data.insert_temp(start, origin));
    }
    let origin = ui.data(|data| data.get_temp::<[f64; 2]>(start));
    let mut changes: Vec<(&Param, f64)> = Vec::new();
    if let Some(origin) = origin
        && response.dragged()
    {
        let moved = map.units(response.total_drag_delta().unwrap_or_default());
        for (k, entry) in axes.iter().enumerate() {
            if let Some((axis, p)) = entry {
                let position = origin[k] + f64::from(axis.per_unit) * f64::from(moved[k]);
                changes.push((p, p.info.to_plain(position.clamp(0.0, 1.0))));
            }
        }
    }
    if response.has_focus() {
        let keys = [
            (0, Key::ArrowRight, 1.0),
            (0, Key::ArrowLeft, -1.0),
            (1, Key::ArrowDown, 1.0),
            (1, Key::ArrowUp, -1.0),
        ];
        for (k, key, sign) in keys {
            if let Some((axis, p)) = axes[k]
                && ui.input_mut(|input| input.consume_key(Modifiers::NONE, key))
            {
                let step = KEY_STEP * sign * f64::from(axis.per_unit.signum());
                changes.push((p, p.info.to_plain(position(&axes[k]) + step)));
            }
        }
    }
    let Some((_, first)) = axes.iter().flatten().next() else {
        return;
    };
    // The parameters that move, and the one that moved furthest since the press: the inspector
    // and the status line follow that one, a canvas shows all of them as edited.
    let moving: Vec<(&Param, f64)> = changes
        .iter()
        .filter(|(p, plain)| p.snap(*plain) != p.value)
        .map(|&(p, plain)| (p, plain))
        .collect();
    let primary_slot = response.id.with("primary");
    if let Some(origin) = origin {
        let travel = |p: &Param, plain: f64| {
            let k = axes
                .iter()
                .position(|entry| entry.is_some_and(|(_, a)| a.wire == p.wire));
            k.map_or(0.0, |k| (p.info.to_normalized(plain) - origin[k]).abs())
        };
        if let Some(&(p, _)) = changes
            .iter()
            .max_by(|(a, x), (b, y)| travel(a, *x).total_cmp(&travel(b, *y)))
            .filter(|(p, plain)| travel(p, *plain) > 0.0)
        {
            ui.data_mut(|data| data.insert_temp(primary_slot, p.wire));
        }
    } else if let Some(&(p, _)) = moving.first() {
        // A key step: the parameter it moved.
        ui.data_mut(|data| data.insert_temp(primary_slot, p.wire));
    }
    let primary = ui
        .data(|data| data.get_temp::<u32>(primary_slot))
        .and_then(|wire| axes.iter().flatten().find(|(_, p)| p.wire == wire))
        .map_or(*first, |(_, p)| *p);
    let changed = !moving.is_empty();
    let wires: Vec<u32> = moving.iter().map(|(p, _)| p.wire).collect();
    gesture_actions(
        response,
        changed,
        || cells::begin_param(card, first.wire),
        out,
        |out| {
            for (p, plain) in changes {
                cells::set(out, card, p, plain);
            }
        },
    );
    if origin.is_some() && (response.dragged() || response.drag_stopped()) {
        out.push(cells::touch_action(card, primary, response.dragged()));
    } else if changed {
        out.push(cells::touch_action(card, primary, false));
    }
    if changed {
        cells::mark_editing(ui.ctx(), card, &wires);
    }
    if response.drag_stopped() {
        ui.data_mut(|data| {
            data.remove::<[f64; 2]>(start);
            data.remove::<u32>(primary_slot);
        });
    }
}
