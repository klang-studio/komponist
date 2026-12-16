//! The input of a display list's targets: pointing, clicks that set, audition or select, drags
//! over one or two axes, and arrow-key steps while a target has the keyboard focus.

use egui::{Id, Key, Modifiers, Pos2, Rect, Role, Sense, Ui, WidgetInfo};
use komponist_plugin_api::device_canvas::{Action as TargetAction, Axis, PanelState};

use super::geometry::{self, Affine};
use super::traversal::{Scene, Target};
use crate::actions::{Action, EditAction, PluginAction, UiAction};
use crate::views::devices::cells;
use crate::views::devices::model::{Card, Param};
use crate::views::gesture::gesture_actions;

/// How far one arrow key moves a focused target's parameter, in normalized units.
const KEY_STEP: f64 = 0.01;

/// How long a drag may go without its canvas drawing its target before it is ended (seconds):
/// longer than a frame of a window that repaints while it drags, shorter than anyone notices.
const ORPHAN_AFTER: f64 = 0.2;

/// The drag of a canvas target in progress. There is one at a time, kept for the whole UI, so a
/// drag whose canvas stops being drawn (its card folds, the track or page changes, its plugin
/// window closes) is still ended: [`end_orphaned_drag`] closes its undo gesture once its canvas
/// has not confirmed it for [`ORPHAN_AFTER`].
#[derive(Clone, Debug)]
struct ActiveDrag {
    canvas: Id,
    target: String,
    device: komponist_model::DeviceId,
    /// The normalized positions of the axes' parameters at the press.
    origin: [f64; 2],
    /// The parameter that travelled furthest since the press: the inspector follows it.
    primary_param: u32,
    primary_id: komponist_model::params::ParamId,
    /// The parameter the undo gesture opened for, once it is open: it opens with the first move,
    /// for what moves.
    gesture: Option<u32>,
    /// When the canvas last drew the target while it was dragged.
    seen: f64,
}

impl ActiveDrag {
    fn of(&self, canvas: Id, target: &str) -> bool {
        self.canvas == canvas && self.target == target
    }

    /// Closes a drag that lost its canvas: its own undo gesture, if no other has begun since, and
    /// the inspector's touch.
    fn end(&self, out: &mut Vec<Action>) {
        if let Some(id) = self.gesture {
            out.push(Action::Edit(EditAction::EndParamGesture {
                device: self.device,
                id,
            }));
        }
        out.push(Action::Ui(UiAction::TouchParam {
            device: self.device,
            param: self.primary_id.clone(),
            dragging: false,
        }));
    }
}

fn drag_slot() -> Id {
    Id::NULL.with("komponist_canvas_drag")
}

fn active_drag(ctx: &egui::Context) -> Option<ActiveDrag> {
    ctx.data(|data| data.get_temp::<ActiveDrag>(drag_slot()))
}

/// Ends the drag in progress if no canvas has drawn its target lately: call once per pass of the
/// UI, after every view has drawn.
pub(crate) fn end_orphaned_drag(ctx: &egui::Context, out: &mut Vec<Action>) {
    let now = ctx.input(|input| input.time);
    if let Some(drag) = active_drag(ctx)
        && now - drag.seen > ORPHAN_AFTER
    {
        drag.end(out);
        ctx.data_mut(|data| data.remove::<ActiveDrag>(drag_slot()));
    }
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
                    && active_drag(ui.ctx()).is_some_and(|drag| drag.of(id, target.id))
                {
                    dragged = Some(target.id.to_owned());
                }
            }
        }
        if (response.hovered() && inside(response.hover_pos())) || response.has_focus() {
            hovered = Some(target.id.to_owned());
        }
    }
    end_vanished_drag(ui, out, id, seen);
    (hovered, dragged)
}

/// Ends this canvas's drag whose target it no longer draws (`seen` names the dragged target this
/// pass still drew, `None` when it drew none or no list at all): a model or preset change draws
/// another list, a condition hides it, it moves out of its clip. A drag of another canvas is not
/// this canvas's to end.
pub(super) fn end_vanished_drag(ui: &Ui, out: &mut Vec<Action>, id: Id, seen: Option<&str>) {
    let Some(drag) = active_drag(ui.ctx()).filter(|drag| drag.canvas == id) else {
        return;
    };
    if seen != Some(drag.target.as_str()) {
        drag.end(out);
        ui.data_mut(|data| data.remove::<ActiveDrag>(drag_slot()));
    }
}

/// A target's axes: the axis and the parameter it edits, for x and y.
type Axes<'a> = [Option<(Axis, &'a Param)>; 2];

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
    let Some(first_axis_param) = axes.iter().flatten().next().map(|(_, p)| *p) else {
        return;
    };
    let now = ui.input(|input| input.time);
    if response.drag_started() && inside(ui.input(|input| input.pointer.press_origin())) {
        // A drag left over from a canvas that went away ends before the new one starts.
        if let Some(stale) = active_drag(ui.ctx()) {
            stale.end(out);
        }
        let drag = ActiveDrag {
            canvas,
            target: target.to_owned(),
            device: card.device,
            origin: [normalized(&axes[0]), normalized(&axes[1])],
            primary_param: first_axis_param.wire,
            primary_id: first_axis_param.info.id.clone(),
            gesture: None,
            seen: now,
        };
        ui.data_mut(|data| data.insert_temp(drag_slot(), drag));
    }
    let mut drag = active_drag(ui.ctx()).filter(|drag| drag.of(canvas, target));
    let mut changes = match &mut drag {
        Some(drag) if response.dragged() => {
            drag.seen = now;
            // While it drags, the canvas draws every frame and so keeps confirming the drag.
            ui.ctx().request_repaint();
            pointer_changes(response, axes, map, drag.origin)
        }
        _ => Vec::new(),
    };
    if response.has_focus() {
        // The arrows of the axes the target has step it; they must not also move the focus.
        ui.memory_mut(|memory| {
            memory.set_focus_lock_filter(
                response.id,
                egui::EventFilter {
                    horizontal_arrows: axes[0].is_some(),
                    vertical_arrows: axes[1].is_some(),
                    ..Default::default()
                },
            )
        });
        changes.extend(key_changes(ui, axes));
    }
    // The parameters that move: a canvas shows all of them as edited.
    let changed_params: Vec<(&Param, f64)> = changes
        .iter()
        .filter(|(p, plain)| p.snap(*plain) != p.value)
        .map(|&(p, plain)| (p, plain))
        .collect();
    let primary = match &mut drag {
        Some(drag) => {
            if let Some(p) = furthest(axes, &changes, drag.origin) {
                drag.primary_param = p.wire;
                drag.primary_id = p.info.id.clone();
            }
            axes.iter()
                .flatten()
                .find(|(_, p)| p.wire == drag.primary_param)
                .map_or(first_axis_param, |(_, p)| *p)
        }
        // A key step follows the parameter it moved.
        None => changed_params.first().map_or(first_axis_param, |(p, _)| *p),
    };
    let changed = !changed_params.is_empty();
    if changed {
        if let Some(drag) = drag.as_mut().filter(|drag| drag.gesture.is_none()) {
            out.push(cells::begin_param(card, primary.wire));
            drag.gesture = Some(primary.wire);
        }
        for (p, plain) in changes {
            cells::set(out, card, p, plain);
        }
        let wires: Vec<u32> = changed_params.iter().map(|(p, _)| p.wire).collect();
        cells::mark_editing(ui.ctx(), card, &wires);
    }
    match drag {
        Some(drag) if response.drag_stopped() => {
            if drag.gesture.is_some() {
                out.push(Action::Edit(EditAction::EndGesture));
            }
            out.push(cells::touch_action(card, primary, false));
            ui.data_mut(|data| data.remove::<ActiveDrag>(drag_slot()));
        }
        Some(drag) => {
            if response.dragged() {
                out.push(cells::touch_action(card, primary, true));
            }
            ui.data_mut(|data| data.insert_temp(drag_slot(), drag));
        }
        None if changed => out.push(cells::touch_action(card, primary, false)),
        None => {}
    }
}

/// The normalized value of an axis's parameter; 0 without one.
fn normalized(entry: &Option<(Axis, &Param)>) -> f64 {
    entry.map_or(0.0, |(_, p)| p.info.to_normalized(p.value))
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

/// The parameter of `changes` that travelled furthest from `origin`, if any moved at all.
fn furthest<'a>(
    axes: &Axes<'a>,
    changes: &[(&'a Param, f64)],
    origin: [f64; 2],
) -> Option<&'a Param> {
    let travel = |p: &Param, plain: f64| {
        let k = axes
            .iter()
            .position(|entry| entry.is_some_and(|(_, a)| a.wire == p.wire));
        k.map_or(0.0, |k| (p.info.to_normalized(plain) - origin[k]).abs())
    };
    changes
        .iter()
        .max_by(|(a, x), (b, y)| travel(a, *x).total_cmp(&travel(b, *y)))
        .filter(|(p, plain)| travel(p, *plain) > 0.0)
        .map(|(p, _)| *p)
}
