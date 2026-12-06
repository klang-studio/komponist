//! Bipolar bar (#462): the depth of a modulation route in a parameter list row (Hexa parity
//! proposal, mockup `4-matrix`, internal notes). A 2 px track in `line.2`, an 8 px centre tick in
//! `text.3` and a 3 px fill from the centre to the value in the track colour; the value runs from
//! −1 (the left end) over 0 (the tick) to +1 (the right end), a share of the largest depth.
//!
//! Operation as the knob: drag ↔ (or ↕, up and right raise it; Shift fine, Ctrl coarse),
//! double-click and Alt-click the default, ↑ ↓ and the wheel step by 1 %. The caller shows the
//! value text next to the bar; AccessKit gets it with the value: `Slider`.

use egui::{
    Color32, Context, CursorIcon, Id, Rect, Response, Role, Sense, Ui, Vec2, Widget, pos2, vec2,
};
use komponist_tokens::color;
use komponist_tokens::egui_support::color32;

use crate::drag::{self, ClickAction, ValueDrag};
use crate::state::State;
use crate::widgets::metrics::device::bipolar as metrics;
use crate::widgets::number_field::{
    DoubleClick, accesskit_requests, expose_value, is_still, key_steps, value_control_click,
    wheel_steps,
};
use crate::{focus, px};

/// Share of the range one key step or wheel notch moves (1 % of the largest depth).
const KEY_STEP: f64 = 0.01;

/// The colours of the bar in `state`, with `fill` as the colour of the value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Look {
    /// The track.
    pub track: Color32,
    /// The centre tick.
    pub tick: Color32,
    /// The value.
    pub fill: Color32,
    /// Keyboard focus ring.
    pub focus_ring: bool,
}

/// The [`Look`] of a bar in `state` whose value is drawn in `fill`.
pub fn look(state: State, fill: Color32) -> Look {
    let (track, tick) = if state.hovered || state.pressed {
        (color::TEXT_4, color::TEXT_2)
    } else {
        (color::LINE_2, color::TEXT_3)
    };
    Look {
        track: color32(track),
        tick: color32(tick),
        fill: if state.disabled {
            color32(color::TEXT_4)
        } else {
            fill
        },
        focus_ring: state.focused && !state.disabled,
    }
}

/// Paints the bar in `rect` at `value` (−1 … +1), vertically centred.
pub fn paint(ui: &Ui, rect: Rect, value: f64, l: &Look) {
    let painter = ui.painter();
    let ppp = ui.pixels_per_point();
    let y = rect.center().y;
    let track = Rect::from_min_max(
        pos2(rect.left(), y - metrics::TRACK_H / 2.0),
        pos2(rect.right(), y + metrics::TRACK_H / 2.0),
    );
    px::fill(painter, px::snap_rect(track, ppp), 0.0, l.track);
    let centre = px::snap(rect.center().x, ppp);
    let reach = (value.clamp(-1.0, 1.0) as f32) * rect.width() / 2.0;
    if reach.abs() > 0.0 {
        let (a, b) = if reach > 0.0 {
            (centre, centre + reach)
        } else {
            (centre + reach, centre)
        };
        let fill = Rect::from_min_max(
            pos2(a, y - metrics::FILL_H / 2.0),
            pos2(b, y + metrics::FILL_H / 2.0),
        );
        px::fill(painter, px::snap_rect(fill, ppp), 0.0, l.fill);
    }
    px::vline(
        painter,
        centre,
        y - metrics::TICK_H / 2.0..=y + metrics::TICK_H / 2.0,
        l.tick,
    );
    if l.focus_ring {
        focus::paint_ring(painter, rect, komponist_tokens::radius::S);
    }
}

/// A bipolar bar: `ui.add(BipolarBar::new(&mut share, "Route 3 · Tiefe", "+45 %", fill))`.
pub struct BipolarBar<'a> {
    value: &'a mut f64,
    name: String,
    text: String,
    fill: Color32,
    size: Vec2,
    default: f64,
    id: Option<Id>,
}

impl<'a> BipolarBar<'a> {
    /// A bar for `value` (−1 … +1) named `name`, its value read `text`, drawn in `fill`.
    pub fn new(
        value: &'a mut f64,
        name: impl Into<String>,
        text: impl Into<String>,
        fill: Color32,
    ) -> Self {
        Self {
            value,
            name: name.into(),
            text: text.into(),
            fill,
            size: vec2(metrics::WIDTH, metrics::HEIGHT),
            default: 0.0,
            id: None,
        }
    }

    /// Identifies the bar (and its drag) independently of the widgets placed before it.
    #[must_use]
    pub fn id(mut self, id: Id) -> Self {
        self.id = Some(id);
        self
    }

    /// The size of the bar's area (the default: [`metrics::WIDTH`] × [`metrics::HEIGHT`]).
    #[must_use]
    pub fn size(mut self, size: Vec2) -> Self {
        self.size = size;
        self
    }

    /// Ends the drag of the bar `id` that is no longer drawn (its row emptied by an update while
    /// the pointer held it): the pointer is shown and released again, which the bar does itself
    /// only when it sees the drag stop. Returns whether the bar was being dragged.
    pub fn abandon(ctx: &Context, id: Id) -> bool {
        ctx.data_mut(|m| m.remove::<ValueDrag>(id.with("bipolar_drag")));
        let dragged = ctx.is_being_dragged(id);
        if dragged {
            drag::release_pointer(ctx);
            ctx.stop_dragging();
        }
        dragged
    }

    /// The value double-click and Alt-click reset to (−1 … +1; the default: 0, the centre).
    #[must_use]
    pub fn default_value(mut self, default: f64) -> Self {
        self.default = default.clamp(-1.0, 1.0);
        self
    }
}

impl Widget for BipolarBar<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let sense = crate::widgets::sense(ui, Sense::click_and_drag());
        let (rect, mut response) = if let Some(id) = self.id {
            let (_, rect) = ui.allocate_space(self.size);
            (rect, ui.interact(rect, id, sense))
        } else {
            ui.allocate_exact_size(self.size, sense)
        };
        let ctx = ui.ctx().clone();
        let old = self.value.clamp(-1.0, 1.0);
        let mut value = old;
        if !is_still(ui) && response.enabled() {
            if value_control_click(&response, DoubleClick::Reset) == ClickAction::Reset {
                value = self.default;
            }
            let key = response.id.with("bipolar_drag");
            if response.drag_started() {
                drag::grab_pointer(&ctx);
                let d = ValueDrag::span(value, -1.0, 1.0, f64::from(rect.width()));
                ctx.data_mut(|m| m.insert_temp(key, d));
            } else if response.dragged() {
                let mut d = ctx
                    .data(|m| m.get_temp::<ValueDrag>(key))
                    .unwrap_or_else(|| ValueDrag::span(value, -1.0, 1.0, f64::from(rect.width())));
                let delta = drag::pointer_delta(&ctx);
                let modifiers = ctx.input(|i| i.modifiers);
                value = d.drag_px(f64::from(delta.x - delta.y), modifiers);
                ctx.data_mut(|m| m.insert_temp(key, d));
            } else if response.drag_stopped() {
                drag::release_pointer(&ctx);
                ctx.data_mut(|m| m.remove::<ValueDrag>(key));
            }
            value += (key_steps(ui, &response) + wheel_steps(ui, &response)) * KEY_STEP;
            let (steps, set) = accesskit_requests(ui, response.id);
            value += f64::from(steps) * KEY_STEP;
            if let Some(v) = set {
                value = v;
            }
            if response.hovered() || response.dragged() {
                ui.set_cursor_icon(CursorIcon::ResizeHorizontal);
            }
        }
        let value = if value.is_finite() {
            value.clamp(-1.0, 1.0)
        } else {
            old
        };
        if value != old {
            *self.value = value;
            response.mark_changed();
        }
        let st = State::of(ui, &response);
        if ui.is_rect_visible(rect) {
            paint(ui, rect, value, &look(st, self.fill));
        }
        expose_value(
            &response,
            Role::Slider,
            &self.name,
            value,
            self.text,
            -1.0..=1.0,
            KEY_STEP,
        );
        response
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bar_brightens_under_the_pointer_and_dims_when_disabled() {
        let fill = Color32::GREEN;
        let rest = look(State::REST, fill);
        assert_eq!(
            (rest.track, rest.tick, rest.fill),
            (color32(color::LINE_2), color32(color::TEXT_3), fill)
        );
        assert_eq!(look(State::HOVERED, fill).tick, color32(color::TEXT_2));
        assert_eq!(look(State::DISABLED, fill).fill, color32(color::TEXT_4));
    }
}
