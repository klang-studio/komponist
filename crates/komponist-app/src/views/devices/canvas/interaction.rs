//! The input of a display list's targets: pointing, clicks that set, audition or select, drags
//! over one or two axes, and arrow-key steps while a target has the keyboard focus.

use egui::{Id, Key, Modifiers, Pos2, Rect, Role, Sense, Ui, WidgetInfo};
use komponist_plugin_api::device_canvas::{Action as TargetAction, Axis, PanelState};

use super::geometry::{self, Affine};
use super::traversal::{Scene, Target};
use crate::actions::{Action, EditAction, PluginAction};
use crate::views::devices::cells;
use crate::views::devices::model::{Card, Param};
use crate::views::gesture::gesture_actions;

/// How far one arrow key moves a focused target's parameter, in normalized units.
const KEY_STEP: f64 = 0.01;

/// The drag of one target in progress, kept per canvas: so the canvas can end its undo gesture
/// when the target disappears before the pointer lets go.
#[derive(Clone, Debug)]
struct ActiveDrag {
    target: String,
    /// The parameter the inspector follows.
    param: u32,
    /// Whether the undo gesture is open: it opens with the first move, for the parameter that
    /// moves.
    begun: bool,
}

fn active_slot(canvas: Id) -> Id {
    canvas.with("active_drag")
}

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
    // The target of the drag in progress, if it is still here to end it.
    let mut seen = None;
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
                drag(
                    ui,
                    out,
                    card,
                    &response,
                    &axes,
                    map,
                    inside,
                    (id, target.id),
                );
                if response.dragged() || response.drag_stopped() {
                    seen = Some(target.id);
                }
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
    end_vanished_drag(ui, out, card, id, seen);
    (hovered, dragged)
}

/// Ends the drag of canvas `id` whose target is no longer drawn (`seen` names the dragged target
/// this frame still drew, `None` when it drew none or no list at all). A target can disappear
/// mid-drag: a model or preset change draws another list, a condition hides it, it moves out of
/// its clip. Its gesture ends here, not left open for the next edit to join.
pub(super) fn end_vanished_drag(
    ui: &Ui,
    out: &mut Vec<Action>,
    card: &Card,
    id: Id,
    seen: Option<&str>,
) {
    let active = active_slot(id);
    let Some(gesture) = ui.data(|data| data.get_temp::<ActiveDrag>(active)) else {
        return;
    };
    if seen == Some(gesture.target.as_str()) {
        return;
    }
    if gesture.begun {
        out.push(Action::Edit(EditAction::EndGesture));
    }
    if let Some(p) = card.params.iter().find(|p| p.wire == gesture.param) {
        out.push(cells::touch_action(card, p, false));
    }
    let response = id.with(("target", gesture.target.as_str()));
    ui.data_mut(|data| {
        data.remove::<ActiveDrag>(active);
        data.remove::<[f64; 2]>(response.with("start"));
        data.remove::<u32>(response.with("primary"));
    });
}

/// A target's axes: the axis and the parameter it edits, for x and y.
type Axes<'a> = [Option<(Axis, &'a Param)>; 2];

/// The memory slots of one target's drag.
struct DragSlots {
    /// The normalized positions of the axes' parameters at the press.
    start: Id,
    /// The parameter that moved furthest since the press.
    primary: Id,
    /// The canvas's [`ActiveDrag`].
    active: Id,
}

/// A drag on a target edits its axes' parameters as one gesture, named after the parameter that
/// moves first; the arrow keys step them, a step each, while it has the keyboard focus.
#[allow(clippy::too_many_arguments)]
fn drag(
    ui: &Ui,
    out: &mut Vec<Action>,
    card: &Card,
    response: &egui::Response,
    axes: &Axes<'_>,
    map: Affine,
    inside: impl Fn(Option<Pos2>) -> bool,
    (canvas, target): (Id, &str),
) {
    let slots = DragSlots {
        start: response.id.with("start"),
        primary: response.id.with("primary"),
        active: active_slot(canvas),
    };
    if response.drag_started() && inside(ui.input(|input| input.pointer.press_origin())) {
        begin_drag(ui, &slots, axes, target);
    }
    let origin = ui.data(|data| data.get_temp::<[f64; 2]>(slots.start));
    let mut changes = match origin {
        Some(origin) if response.dragged() => pointer_changes(response, axes, map, origin),
        _ => Vec::new(),
    };
    if response.has_focus() {
        changes.extend(key_changes(ui, axes));
    }
    let Some(first_axis_param) = axes.iter().flatten().next().map(|(_, p)| *p) else {
        return;
    };
    // The parameters that move, and the one that moved furthest since the press: the inspector
    // and the status line follow that one, a canvas shows all of them as edited.
    let changed_params: Vec<(&Param, f64)> = changes
        .iter()
        .filter(|(p, plain)| p.snap(*plain) != p.value)
        .map(|&(p, plain)| (p, plain))
        .collect();
    let primary = primary_param(ui, &slots, axes, &changes, &changed_params, origin)
        .unwrap_or(first_axis_param);
    let changed = !changed_params.is_empty();
    let mut gesture = ui
        .data(|data| data.get_temp::<ActiveDrag>(slots.active))
        .filter(|gesture| gesture.target == target && origin.is_some());
    if changed {
        if let Some(gesture) = gesture.as_mut() {
            open_gesture(ui, out, card, slots.active, gesture, primary);
        }
        for (p, plain) in changes {
            cells::set(out, card, p, plain);
        }
    }
    if response.drag_stopped() && gesture.as_ref().is_some_and(|gesture| gesture.begun) {
        out.push(Action::Edit(EditAction::EndGesture));
    }
    if origin.is_some() && (response.dragged() || response.drag_stopped()) {
        out.push(cells::touch_action(card, primary, response.dragged()));
    } else if changed {
        out.push(cells::touch_action(card, primary, false));
    }
    if changed {
        let wires: Vec<u32> = changed_params.iter().map(|(p, _)| p.wire).collect();
        cells::mark_editing(ui.ctx(), card, &wires);
    }
    if response.drag_stopped() {
        ui.data_mut(|data| {
            data.remove::<[f64; 2]>(slots.start);
            data.remove::<u32>(slots.primary);
            if gesture.is_some() {
                data.remove::<ActiveDrag>(slots.active);
            }
        });
    }
}

/// The normalized value of an axis's parameter; 0 without one.
fn normalized(entry: &Option<(Axis, &Param)>) -> f64 {
    entry.map_or(0.0, |(_, p)| p.info.to_normalized(p.value))
}

/// A press on the target: remembers where its parameters start and makes the drag the canvas's
/// active one, its undo gesture not yet open.
fn begin_drag(ui: &Ui, slots: &DragSlots, axes: &Axes<'_>, target: &str) {
    let origin = [normalized(&axes[0]), normalized(&axes[1])];
    let first_axis_param = axes.iter().flatten().next().map_or(0, |(_, p)| p.wire);
    ui.data_mut(|data| {
        data.insert_temp(slots.start, origin);
        data.insert_temp(
            slots.active,
            ActiveDrag {
                target: target.to_owned(),
                param: first_axis_param,
                begun: false,
            },
        );
    });
}

/// The plain values the pointer's travel since the press gives the axes' parameters.
fn pointer_changes<'a>(
    response: &egui::Response,
    axes: &Axes<'a>,
    map: Affine,
    origin: [f64; 2],
) -> Vec<(&'a Param, f64)> {
    let moved = map.units(response.total_drag_delta().unwrap_or_default());
    let mut changes = Vec::new();
    for (k, entry) in axes.iter().enumerate() {
        if let Some((axis, p)) = entry {
            let position = origin[k] + f64::from(axis.per_unit) * f64::from(moved[k]);
            changes.push((*p, p.info.to_plain(position.clamp(0.0, 1.0))));
        }
    }
    changes
}

/// The plain values the arrow keys pressed this frame step the axes' parameters to; consumes
/// those keys.
fn key_changes<'a>(ui: &Ui, axes: &Axes<'a>) -> Vec<(&'a Param, f64)> {
    let keys = [
        (0, Key::ArrowRight, 1.0),
        (0, Key::ArrowLeft, -1.0),
        (1, Key::ArrowDown, 1.0),
        (1, Key::ArrowUp, -1.0),
    ];
    let mut changes = Vec::new();
    for (k, key, sign) in keys {
        if let Some((axis, p)) = axes[k]
            && ui.input_mut(|input| input.consume_key(Modifiers::NONE, key))
        {
            let step = KEY_STEP * sign * f64::from(axis.per_unit.signum());
            changes.push((p, p.info.to_plain(normalized(&axes[k]) + step)));
        }
    }
    changes
}

/// Remembers the parameter the inspector follows, and returns it: during a drag the one that
/// travelled furthest from the press, after a key step the one it moved.
fn primary_param<'a>(
    ui: &Ui,
    slots: &DragSlots,
    axes: &Axes<'a>,
    changes: &[(&Param, f64)],
    changed_params: &[(&Param, f64)],
    origin: Option<[f64; 2]>,
) -> Option<&'a Param> {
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
            ui.data_mut(|data| data.insert_temp(slots.primary, p.wire));
        }
    } else if let Some(&(p, _)) = changed_params.first() {
        // A key step: the parameter it moved.
        ui.data_mut(|data| data.insert_temp(slots.primary, p.wire));
    }
    ui.data(|data| data.get_temp::<u32>(slots.primary))
        .and_then(|wire| axes.iter().flatten().find(|(_, p)| p.wire == wire))
        .map(|(_, p)| *p)
}

/// The undo step opens with the first move, named after what moves; the drag follows `primary`.
fn open_gesture(
    ui: &Ui,
    out: &mut Vec<Action>,
    card: &Card,
    active: Id,
    gesture: &mut ActiveDrag,
    primary: &Param,
) {
    if !gesture.begun {
        out.push(cells::begin_param(card, primary.wire));
        gesture.begun = true;
    }
    gesture.param = primary.wire;
    let gesture = gesture.clone();
    ui.data_mut(|data| data.insert_temp(active, gesture));
}
