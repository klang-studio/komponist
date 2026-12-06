//! Bracket a control's edits so a drag or wheel burst is one undo step.

use egui::Response;
use komponist_ui::widgets::number_field::{WHEEL_GESTURE_IDLE, wheel_turned};

use super::ViewCtx;
use crate::actions::{Action, EditAction};

/// Sends the change of a continuous control (fader, knob, number field) as an undo step:
/// `BeginGesture { label }` when its drag starts, `action` on every change, `EndGesture` when the
/// drag stops. A change without a drag (double-click, text entry, keys) is one undo step of its own;
/// a burst of wheel notches is one undo step (one gesture).
/// Fader, pan, mute and solo inside a gesture reach the engine on the fast path (the dispatcher).
pub fn send_gesture(
    ctx: &mut ViewCtx<'_>,
    response: &Response,
    label: &str,
    action: impl FnOnce() -> Action,
) {
    let mut out = Vec::new();
    gesture_actions(
        response,
        response.changed(),
        || {
            Action::Edit(EditAction::BeginGesture {
                label: label.to_owned(),
            })
        },
        &mut out,
        |out| out.push(action()),
    );
    for action in out {
        ctx.send(action);
    }
}

/// The gesture bracket of [`send_gesture`] for views that collect their actions in a `Vec` (the
/// device cards): `begin` is pushed when the drag starts or the first wheel notch comes, `change`
/// runs when `changed` (and pushes the edits), `Edit(EndGesture)` follows when the drag stops or the
/// wheel burst ends. A change without drag or wheel is not bracketed: one undo step of its own.
pub fn gesture_actions(
    response: &Response,
    changed: bool,
    begin: impl Fn() -> Action,
    out: &mut Vec<Action>,
    change: impl FnOnce(&mut Vec<Action>),
) {
    let input = Touch {
        drag_started: response.drag_started(),
        dragged: response.dragged(),
        drag_stopped: response.drag_stopped(),
        wheel: !response.dragged() && wheel_turned(response),
        hovered: response.hovered(),
    };
    gesture_touch(
        &response.ctx,
        response.id,
        input,
        changed,
        begin,
        out,
        change,
    );
}

/// What the pointer did to one control in a frame.
#[derive(Clone, Copy, Debug, Default)]
pub struct Touch {
    /// A drag started.
    pub drag_started: bool,
    /// A drag is going on.
    pub dragged: bool,
    /// A drag ended.
    pub drag_stopped: bool,
    /// A wheel notch turned the control.
    pub wheel: bool,
    /// The pointer is over the control.
    pub hovered: bool,
}

/// [`gesture_actions`] for a control whose several parts have no response of their own to ask
/// (the device graph's handles): `id` keeps the wheel burst's state.
pub fn gesture_touch(
    ctx: &egui::Context,
    id: egui::Id,
    touch: Touch,
    changed: bool,
    begin: impl Fn() -> Action,
    out: &mut Vec<Action>,
    change: impl FnOnce(&mut Vec<Action>),
) {
    if touch.drag_started {
        out.push(begin());
    }
    // A burst of wheel notches is one gesture: it opens with the first notch and closes after
    // [`WHEEL_GESTURE_IDLE`] without one, or when the pointer leaves the control.
    let wheel = id.with("komponist_wheel_gesture");
    let turned = !touch.dragged && touch.wheel;
    let now = ctx.input(|i| i.time);
    let mut open: Option<f64> = ctx.data(|d| d.get_temp(wheel));
    if turned {
        if open.is_none() {
            out.push(begin());
        }
        open = Some(now);
    }
    if changed {
        change(out);
    }
    if touch.drag_stopped {
        out.push(Action::Edit(EditAction::EndGesture));
    }
    if let Some(last) = open {
        if !turned && (now - last >= WHEEL_GESTURE_IDLE || !touch.hovered) {
            out.push(Action::Edit(EditAction::EndGesture));
            open = None;
        } else if !turned {
            ctx.request_repaint_after_secs((WHEEL_GESTURE_IDLE - (now - last)).max(0.0) as f32);
        }
    }
    ctx.data_mut(|d| match open {
        Some(t) => {
            d.insert_temp(wheel, t);
        }
        None => {
            d.remove::<f64>(wheel);
        }
    });
}

/// Closes the gesture of the control `id` that is no longer drawn (a depth bar whose row an
/// update emptied mid-drag or mid wheel burst): `dragged` says whether its drag was going on.
/// The control would close it only when it sees the drag stop or the burst end.
pub fn abandon_gesture(ctx: &egui::Context, id: egui::Id, dragged: bool, out: &mut Vec<Action>) {
    let wheel = ctx.data_mut(|d| d.remove_temp::<f64>(id.with("komponist_wheel_gesture")));
    if dragged || wheel.is_some() {
        out.push(Action::Edit(EditAction::EndGesture));
    }
}

#[cfg(test)]
mod tests {
    use egui::{Context, Id, RawInput};

    use super::*;

    #[test]
    fn wheel_bursts_bracket_changes_and_end_on_idle_or_pointer_exit() {
        let ctx = Context::default();
        let id = Id::unique("wheel gesture test");
        let mut actions = Vec::new();
        let mut frame = |time, wheel, hovered| {
            ctx.begin_pass(RawInput {
                time: Some(time),
                ..RawInput::default()
            });
            gesture_touch(
                &ctx,
                id,
                Touch {
                    wheel,
                    hovered,
                    ..Touch::default()
                },
                wheel,
                || {
                    Action::Edit(EditAction::BeginGesture {
                        label: "undo-volume".into(),
                    })
                },
                &mut actions,
                |out| out.push(Action::Edit(EditAction::NudgeSelection(1))),
            );
            ctx.end_pass().textures_delta.clear();
        };

        frame(0.0, true, true);
        frame(WHEEL_GESTURE_IDLE / 2.0, true, true);
        frame(WHEEL_GESTURE_IDLE, false, true);
        frame(WHEEL_GESTURE_IDLE * 2.0, false, true);
        frame(WHEEL_GESTURE_IDLE * 3.0, true, true);
        frame(WHEEL_GESTURE_IDLE * 3.5, false, false);

        use Action::Edit;
        use EditAction::{BeginGesture, EndGesture, NudgeSelection};
        assert!(matches!(
            actions.as_slice(),
            [
                Edit(BeginGesture { .. }),
                Edit(NudgeSelection(1)),
                Edit(NudgeSelection(1)),
                Edit(EndGesture),
                Edit(BeginGesture { .. }),
                Edit(NudgeSelection(1)),
                Edit(EndGesture),
            ]
        ));
    }
}
