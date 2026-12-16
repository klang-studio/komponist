//! Bracket a control's edits so a drag or wheel burst is one undo step.

use egui::Response;
use komponist_ui::widgets::number_field::{WHEEL_GESTURE_IDLE, wheel_turned};

use super::ViewCtx;
use crate::actions::{Action, EditAction, GestureToken, UiAction};

/// How long a held gesture may go without its control drawing it before it is ended (seconds):
/// longer than a frame of a window that repaints while it drags, shorter than anyone notices.
const ORPHAN_AFTER: f64 = 0.2;

/// The gesture a control holds, kept for the whole UI (one pointer holds one control): a control
/// that stops being drawn mid-drag or mid wheel burst (its card folds, a condition or a model
/// change hides it, its window closes) never sees its drag stop, so [`end_orphaned_gestures`]
/// ends the gesture it no longer confirms.
#[derive(Clone, Copy, Debug)]
struct Held {
    owner: egui::Id,
    token: GestureToken,
    /// When its control last drew it.
    seen: f64,
}

fn held_slot() -> egui::Id {
    egui::Id::NULL.with("komponist_held_gesture")
}

fn held(ctx: &egui::Context) -> Option<Held> {
    ctx.data(|d| d.get_temp::<Held>(held_slot()))
}

/// Control `owner` takes the gesture it is about to begin; returns its token, to send with
/// `TagGesture` after the begin. A gesture another control still holds ends first.
pub fn hold(ctx: &egui::Context, owner: egui::Id, out: &mut Vec<Action>) -> GestureToken {
    if let Some(stale) = held(ctx).filter(|h| h.owner != owner) {
        end(stale, out);
    }
    let token = GestureToken::next();
    let seen = ctx.input(|i| i.time);
    ctx.data_mut(|d| d.insert_temp(held_slot(), Held { owner, token, seen }));
    token
}

/// The token of the gesture `owner` holds, if it holds one.
pub fn holding(ctx: &egui::Context, owner: egui::Id) -> Option<GestureToken> {
    held(ctx).filter(|h| h.owner == owner).map(|h| h.token)
}

/// Control `owner` drew its held gesture this pass. The check runs in the main window's pass,
/// after its views confirmed; a control in a window of its own (a plugin window) confirms in that
/// window's passes, so while it holds a gesture that window keeps repainting, also while the
/// pointer rests.
pub fn confirm(ctx: &egui::Context, owner: egui::Id) {
    if let Some(mut h) = held(ctx).filter(|h| h.owner == owner) {
        h.seen = ctx.input(|i| i.time);
        ctx.data_mut(|d| d.insert_temp(held_slot(), h));
        if ctx.viewport_id() != egui::ViewportId::ROOT {
            ctx.request_repaint();
        }
    }
}

/// Control `owner` ends its gesture itself; returns whether it still held it (else its gesture
/// was already ended for it, and it must send no end).
pub fn release(ctx: &egui::Context, owner: egui::Id) -> bool {
    let holds = holding(ctx, owner).is_some();
    if holds {
        ctx.data_mut(|d| d.remove::<Held>(held_slot()));
    }
    holds
}

/// Ends the gesture of control `owner` now, if it holds one: it is no longer drawn.
pub fn abandon(ctx: &egui::Context, owner: egui::Id, out: &mut Vec<Action>) {
    if let Some(h) = held(ctx).filter(|h| h.owner == owner) {
        ctx.data_mut(|d| d.remove::<Held>(held_slot()));
        end(h, out);
    }
}

/// Ends the held gesture if its control has not drawn it lately: call once per pass of the UI,
/// after every view has drawn.
pub fn end_orphaned_gestures(ctx: &egui::Context, out: &mut Vec<Action>) {
    let now = ctx.input(|i| i.time);
    if let Some(h) = held(ctx).filter(|h| now - h.seen > ORPHAN_AFTER) {
        ctx.data_mut(|d| d.remove::<Held>(held_slot()));
        end(h, out);
    }
}

/// The ends of a gesture its control no longer draws: its undo step and its touch, each only if
/// it is still the open one.
fn end(h: Held, out: &mut Vec<Action>) {
    out.push(Action::Edit(EditAction::EndTaggedGesture(h.token)));
    out.push(Action::Ui(UiAction::EndParamTouch(h.token)));
}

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
    let begin = |out: &mut Vec<Action>| {
        let token = hold(ctx, id, out);
        out.push(begin());
        out.push(Action::Edit(EditAction::TagGesture(token)));
    };
    if touch.drag_started {
        begin(out);
    }
    // A burst of wheel notches is one gesture: it opens with the first notch and closes after
    // [`WHEEL_GESTURE_IDLE`] without one, or when the pointer leaves the control.
    let wheel = id.with("komponist_wheel_gesture");
    let turned = !touch.dragged && touch.wheel;
    let now = ctx.input(|i| i.time);
    let mut open: Option<f64> = ctx.data(|d| d.get_temp(wheel));
    if turned {
        if open.is_none() {
            begin(out);
        }
        open = Some(now);
    }
    if touch.dragged || open.is_some() {
        confirm(ctx, id);
    }
    if changed {
        change(out);
    }
    // A gesture ended for the control while it was not drawn sends no end of its own: that end
    // would close another control's gesture.
    if touch.drag_stopped && release(ctx, id) {
        out.push(Action::Edit(EditAction::EndGesture));
    }
    if let Some(last) = open {
        if !turned && (now - last >= WHEEL_GESTURE_IDLE || !touch.hovered) {
            if release(ctx, id) {
                out.push(Action::Edit(EditAction::EndGesture));
            }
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
/// update emptied mid-drag or mid wheel burst) at once, instead of after [`ORPHAN_AFTER`]. The
/// control would close it only when it sees the drag stop or the burst end.
pub fn abandon_gesture(ctx: &egui::Context, id: egui::Id, out: &mut Vec<Action>) {
    ctx.data_mut(|d| d.remove::<f64>(id.with("komponist_wheel_gesture")));
    abandon(ctx, id, out);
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
        use EditAction::{BeginGesture, EndGesture, NudgeSelection, TagGesture};
        assert!(matches!(
            actions.as_slice(),
            [
                Edit(BeginGesture { .. }),
                Edit(TagGesture(_)),
                Edit(NudgeSelection(1)),
                Edit(NudgeSelection(1)),
                Edit(EndGesture),
                Edit(BeginGesture { .. }),
                Edit(TagGesture(_)),
                Edit(NudgeSelection(1)),
                Edit(EndGesture),
            ]
        ));
    }
}
