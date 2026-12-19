//! The input of a display list's targets: pointing, clicks that set, toggle, audition or select, drags
//! over one or two axes, and arrow-key steps while a target has the keyboard focus.

use egui::{Id, Key, Modifiers, Pos2, Rect, Role, Sense, Ui, WidgetInfo};
use komponist_plugin_contract::device_canvas::{Action as TargetAction, Axis, PanelState};

use super::geometry::{self, Affine};
use super::traversal::{Scene, Target};
use crate::actions::{Action, EditAction, GestureToken, PluginAction};
use crate::views::devices::cells;
use crate::views::devices::model::{Card, Param};
use crate::views::gesture::{self, gesture_actions};

/// How far one arrow key moves a focused target's continuous parameter, in normalized units; a
/// stepped one moves one step ([`key_step`]).
const KEY_STEP: f64 = 0.01;

/// The drag of a canvas target in progress. There is one at a time, kept for the whole UI; its
/// gesture is held in the shared gesture slot (`views::gesture`), which ends it when its canvas
/// stops drawing the target (its card folds, the track or page changes, its plugin window
/// closes). A drag whose gesture was ended so is over, even if the pointer still holds.
#[derive(Clone, Debug)]
struct ActiveDrag {
    canvas: Id,
    target: String,
    /// The target's response: the owner of the held gesture.
    owner: Id,
    token: GestureToken,
    /// The horizontal and the vertical axis.
    axes: [AxisDrag; 2],
    /// The parameter that travelled furthest since the press: the inspector follows it.
    primary_param: u32,
    /// The undo gesture is open: it opens with the first move, for what moves.
    begun: bool,
}

impl ActiveDrag {
    fn of(&self, canvas: Id, target: &str) -> bool {
        self.canvas == canvas && self.target == target
    }

    fn origins(&self) -> [f64; 2] {
        self.axes.map(|axis| axis.origin)
    }
}

/// One axis of a drag. Only an axis the pointer has moved along sets its parameter, so an axis
/// the drag leaves alone does not hold its parameter against automation; when the pointer first
/// moves along it, it moves the parameter from where it is then, not from a value automation has
/// replaced since the press.
#[derive(Clone, Copy, Debug)]
struct AxisDrag {
    /// The normalized value the pointer's travel moves the parameter from: its value at the
    /// press, or at the axis's first move if that came later.
    origin: f64,
    /// The pointer has moved along the axis.
    taken: bool,
}

fn drag_slot() -> Id {
    Id::NULL.with("komponist_canvas_drag")
}

/// The drag in progress, while its gesture is still held.
fn active_drag(ctx: &egui::Context) -> Option<ActiveDrag> {
    ctx.data(|data| data.get_temp::<ActiveDrag>(drag_slot()))
        .filter(|drag| gesture::holding(ctx, drag.owner) == Some(drag.token))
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
    let pointed = pointed(ui, targets);
    let dragging = active_drag(ui.ctx())
        .filter(|drag| drag.canvas == id)
        .map(|drag| drag.target);
    for (index, target) in targets.iter().enumerate() {
        if matches!(target.action, TargetAction::PartMenu) {
            continue;
        }
        // A target clipped out of sight takes no input and does not reach screen readers.
        let bounds = Rect::from_points(&target.outline).intersect(target.clip);
        if !bounds.is_positive() {
            continue;
        }
        let target_id = id.with(("target", target.id));
        if let TargetAction::Describe { reading } = target.action {
            let name = (scene.label)(target.label).unwrap_or(target.label);
            let name = reading.as_ref().map_or_else(
                || name.to_owned(),
                |v| name.replace("{0}", &format!("{:.0}", scene.value(v))),
            );
            ui.interact(bounds, target_id, Sense::hover())
                .widget_info(|| WidgetInfo::labeled(Role::Label, true, &name));
            continue;
        }
        // egui hits rectangles: where another target's outline holds the pointer, this one's
        // bounding box gives way to it (the later one would win, also outside its outline). It
        // still takes the keyboard focus and reaches screen readers.
        let takes_pointer =
            pointed.is_none_or(|k| k == index) || dragging.as_deref() == Some(target.id);
        let sense = if takes_pointer {
            Sense::click_and_drag()
        } else {
            Sense::focusable_noninteractive()
        };
        let response = ui.interact(bounds, target_id, sense);
        let name = (scene.label)(target.label).unwrap_or(target.label);
        let inside = |pos: Option<Pos2>| {
            pos.is_some_and(|pos| {
                target.clip.contains(pos) && geometry::contains(&target.outline, pos)
            })
        };
        let activated = || {
            // Hit testing gives only the pointed target click sense. Other targets still
            // receive keyboard focus and the screen reader's Click action.
            if !takes_pointer && response.enabled() {
                ui.ctx().accesskit_node_builder(response.id, |node| {
                    node.add_action(egui::accesskit::Action::Click);
                });
                let focused = response.has_focus();
                ui.input(|input| {
                    input.has_accesskit_action_request(response.id, egui::accesskit::Action::Click)
                        || (focused
                            && (input.key_pressed(Key::Space) || input.key_pressed(Key::Enter)))
                })
            } else {
                response.clicked()
                    && (response.interact_pointer_pos().is_none()
                        || inside(response.interact_pointer_pos()))
            }
        };
        match target.action {
            TargetAction::Select { selector, option } => {
                let selected = scene.state.selected(selector) == Some(*option);
                response
                    .widget_info(|| WidgetInfo::selected(Role::RadioButton, true, selected, name));
                if activated() {
                    cells::set_native_selection(ui.ctx(), card, selector, usize::from(*option));
                }
            }
            TargetAction::Describe { .. } | TargetAction::PartMenu => {
                unreachable!("the host widget handles the part menu")
            }
            TargetAction::SelectPad { pad, selection } => {
                let Some(bank) = card.pad_bank() else {
                    continue;
                };
                let pad = usize::from(*pad);
                if pad >= bank.pads.len() {
                    continue;
                }
                response.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
                if activated() {
                    if let Some(selection) = selection {
                        cells::set_pad_selection(ui.ctx(), card, pad, selection);
                    }
                    cells::choose_pad(ui.ctx(), card.device, pad);
                    ui.ctx().request_repaint();
                }
            }
            TargetAction::Set { param_id, value } => {
                let Some(p) = card.params.iter().find(|p| p.wire == *param_id) else {
                    continue;
                };
                let selected = card.wire_value(p, p.value) == *value;
                response
                    .widget_info(|| WidgetInfo::selected(Role::RadioButton, true, selected, name));
                if activated() && !selected {
                    gesture_actions(
                        &response,
                        true,
                        || cells::begin_param(card, p.wire),
                        out,
                        // The target names a CLAP value; the card edits in its displayed range.
                        |out| cells::set(out, card, p, card.value_at_wire(p, *value)),
                    );
                    out.push(cells::touch_action(card, p, false, None));
                }
            }
            TargetAction::Toggle { param_id } => {
                let (Some(p), Some(name)) = (
                    card.params.iter().find(|p| p.wire == *param_id),
                    (scene.label)(target.label),
                ) else {
                    continue;
                };
                let checked = card.wire_value(p, p.value) == 1.0;
                response.widget_info(|| WidgetInfo::selected(Role::CheckBox, true, checked, name));
                if activated() {
                    // End this activation's gesture immediately so bridged device snapshots
                    // cannot coalesce two toggles into one undo step.
                    let token = gesture::hold(ui.ctx(), response.id, out);
                    out.push(cells::begin_param(card, p.wire));
                    out.push(Action::Edit(EditAction::TagGesture(token)));
                    let value = if checked { 0.0 } else { 1.0 };
                    cells::set(out, card, p, card.value_at_wire(p, value));
                    if gesture::release(ui.ctx(), response.id) {
                        out.push(Action::Edit(EditAction::EndTaggedGesture(token)));
                    }
                    out.push(cells::touch_action(card, p, false, None));
                }
            }
            TargetAction::Audition { key } => {
                response.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
                if activated() {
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

/// The topmost target (the last drawn) whose outline holds the pointer, if any does.
fn pointed(ui: &Ui, targets: &[Target<'_>]) -> Option<usize> {
    let pos = ui.input(|input| input.pointer.latest_pos())?;
    targets.iter().rposition(|t| {
        !matches!(
            t.action,
            TargetAction::PartMenu | TargetAction::Describe { .. }
        ) && t.clip.contains(pos)
            && geometry::contains(&t.outline, pos)
    })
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
        gesture::abandon(ui.ctx(), drag.owner, out);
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
    if response.drag_started() && inside(ui.input(|input| input.pointer.press_origin())) {
        // A gesture left over from a control that went away ends before the new one starts.
        let drag = ActiveDrag {
            canvas,
            target: target.to_owned(),
            owner: response.id,
            token: gesture::hold(ui.ctx(), response.id, out),
            axes: [&axes[0], &axes[1]].map(|axis| AxisDrag {
                origin: normalized(axis),
                taken: false,
            }),
            primary_param: first_axis_param.wire,
            begun: false,
        };
        ui.data_mut(|data| data.insert_temp(drag_slot(), drag));
    }
    let mut drag = active_drag(ui.ctx()).filter(|drag| drag.of(canvas, target));
    let mut changes = match &mut drag {
        Some(drag) if response.dragged() => {
            // While it drags, the canvas draws every frame and so keeps confirming the drag.
            gesture::confirm(ui.ctx(), drag.owner);
            pointer_changes(response, axes, map, drag)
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
            if let Some(p) = furthest(axes, &changes, drag.origins()) {
                drag.primary_param = p.wire;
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
        if let Some(drag) = drag.as_mut().filter(|drag| !drag.begun) {
            out.push(cells::begin_param(card, primary.wire));
            out.push(Action::Edit(EditAction::TagGesture(drag.token)));
            drag.begun = true;
        }
        for (p, plain) in changes {
            cells::set(out, card, p, plain);
        }
        let wires: Vec<u32> = changed_params.iter().map(|(p, _)| p.wire).collect();
        cells::mark_editing(ui.ctx(), card, &wires);
    }
    match drag {
        Some(drag) if response.drag_stopped() => {
            if gesture::release(ui.ctx(), drag.owner) && drag.begun {
                out.push(Action::Edit(EditAction::EndGesture));
            }
            out.push(cells::touch_action(card, primary, false, None));
            ui.data_mut(|data| data.remove::<ActiveDrag>(drag_slot()));
        }
        Some(drag) => {
            if response.dragged() {
                out.push(cells::touch_action(card, primary, true, Some(drag.token)));
            }
            ui.data_mut(|data| data.insert_temp(drag_slot(), drag));
        }
        None if changed => out.push(cells::touch_action(card, primary, false, None)),
        None => {}
    }
}

/// The normalized value of an axis's parameter; 0 without one.
fn normalized(entry: &Option<(Axis, &Param)>) -> f64 {
    entry.map_or(0.0, |(_, p)| p.info.to_normalized(p.value))
}

/// The plain values the pointer's travel since the press gives the parameters of the axes it
/// has moved along ([`AxisDrag`]).
fn pointer_changes<'a>(
    response: &egui::Response,
    axes: &Axes<'a>,
    map: Affine,
    drag: &mut ActiveDrag,
) -> Vec<(&'a Param, f64)> {
    let moved = map.units(response.total_drag_delta().unwrap_or_default());
    let mut changes = Vec::new();
    for (k, entry) in axes.iter().enumerate() {
        if let Some((axis, p)) = entry {
            let state = &mut drag.axes[k];
            if !state.taken && moved[k] != 0.0 {
                // Until now the pointer kept to the press along this axis: it takes the
                // parameter from its value now.
                *state = AxisDrag {
                    origin: normalized(entry),
                    taken: true,
                };
            }
            if state.taken {
                let position = state.origin + f64::from(axis.per_unit) * f64::from(moved[k]);
                changes.push((*p, p.info.to_plain(position.clamp(0.0, 1.0))));
            }
        }
    }
    changes
}

/// One arrow key's move of `p` in normalized units: [`KEY_STEP`] for a continuous parameter,
/// one step of a stepped one (fewer steps snapped [`KEY_STEP`] back, more skipped values).
fn key_step(p: &Param) -> f64 {
    match p.info.steps() {
        0 => KEY_STEP,
        steps => 1.0 / f64::from(steps),
    }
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
            let step = key_step(p) * sign * f64::from(axis.per_unit.signum());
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
