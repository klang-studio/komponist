//! Grid cell (#460): one cell of a parameter grid, such as a route of Hexa's FM routing (Hexa
//! parity proposal, mockup `4-matrix`, internal notes). A `surface.3` field (`radius.s`, one
//! surface up under the pointer) filled to its value in the given colour, from a faint to a strong
//! tint, with its text centred (`type.value-xxs`; `text.1` while the value is above zero, else
//! `text.4`).
//!
//! A level cell holds a share of a continuous range (0 … 1): drag ↕ (up raises it; Shift fine,
//! Ctrl coarse), a click sets it to 0 and back to the last value above zero, `+` and `−` step it by
//! 1 %. A switch cell holds a Boolean: a click switches it, `+` switches it on and `−` off. An
//! Alt-click sets either to its default. Pressing a cell gives it keyboard focus; the arrow keys
//! stay with it, and the grid moves the focus ([`arrow`]). AccessKit: a level cell is a `Slider`
//! with the value text, a switch a `CheckBox`.

use egui::{
    Color32, CursorIcon, Event, EventFilter, Id, Key, Rect, Response, Role, Sense, Ui, Vec2,
    Widget, WidgetInfo, pos2,
};
use komponist_tokens::egui_support::color32;
use komponist_tokens::{color, radius, typography};

use crate::drag::{self, ValueDrag};
use crate::state::State;
use crate::widgets::metrics::device::grid_cell as metrics;
use crate::widgets::number_field::{accesskit_requests, expose_value};
use crate::{focus, fonts, px};

/// Share of the range one key step moves (1 %).
const KEY_STEP: f64 = 0.01;

/// What a cell holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Content {
    /// A share of a continuous range, 0 … 1.
    Level,
    /// A Boolean, 0 or 1.
    Switch,
}

/// The colours of a cell in `state` at `value` (0 … 1), with `fill` as the colour of the value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Look {
    /// The field.
    pub field: Color32,
    /// The value's tint over the field; transparent at 0.
    pub fill: Color32,
    /// The text.
    pub text: Color32,
    /// Keyboard focus ring.
    pub focus_ring: bool,
}

/// The [`Look`] of a cell in `state` at `value` whose value is drawn in `fill`.
pub fn look(state: State, value: f64, fill: Color32) -> Look {
    let set = value > 0.0;
    let alpha = metrics::FILL_ALPHA_MIN + metrics::FILL_ALPHA_RANGE * value.clamp(0.0, 1.0) as f32;
    let tint = if state.disabled {
        color32(color::TEXT_4)
    } else {
        fill
    };
    Look {
        field: color32(if state.hovered || state.pressed {
            color::SURFACE_4
        } else {
            color::SURFACE_3
        }),
        fill: if set {
            tint.gamma_multiply(alpha)
        } else {
            Color32::TRANSPARENT
        },
        text: color32(if set && !state.disabled {
            color::TEXT_1
        } else {
            color::TEXT_4
        }),
        focus_ring: state.focused && !state.disabled,
    }
}

/// Paints a cell in `rect` with `text` centred.
pub fn paint(ui: &Ui, rect: Rect, text: &str, l: &Look) {
    let painter = ui.painter();
    let ppp = ui.pixels_per_point();
    let rect = px::snap_rect(rect, ppp);
    px::fill(painter, rect, radius::S, l.field);
    if l.fill != Color32::TRANSPARENT {
        px::fill(painter, rect, radius::S, l.fill);
    }
    if !text.is_empty() {
        let galley = painter.layout_job(fonts::layout_job(
            text,
            &typography::VALUE_XXS,
            Color32::PLACEHOLDER,
        ));
        let at = rect.center() - galley.size() / 2.0;
        painter.galley(
            pos2(px::snap(at.x, ppp), px::snap(at.y, ppp)),
            galley,
            l.text,
        );
    }
    if l.focus_ring {
        focus::paint_ring(painter, rect, radius::S);
    }
}

/// The arrow key pressed on the focused cell behind `response`: `(columns, rows)` to move, −1, 0
/// or +1 each. The cell keeps the arrow keys while it has the focus, so egui moves no focus.
pub fn arrow(ui: &Ui, response: &Response) -> Option<(i32, i32)> {
    if !response.has_focus() {
        return None;
    }
    ui.input(|i| {
        [
            (Key::ArrowLeft, (-1, 0)),
            (Key::ArrowRight, (1, 0)),
            (Key::ArrowUp, (0, -1)),
            (Key::ArrowDown, (0, 1)),
        ]
        .into_iter()
        .find(|(key, _)| i.key_pressed(*key))
        .map(|(_, step)| step)
    })
}

/// `+` (or `=`, the same key on a US keyboard) minus `−` presses this pass.
fn plus_minus(ui: &Ui) -> i32 {
    ui.input(|i| {
        i.events
            .iter()
            .map(|event| match event {
                Event::Key {
                    key: Key::Plus | Key::Equals,
                    pressed: true,
                    ..
                } => 1,
                Event::Key {
                    key: Key::Minus,
                    pressed: true,
                    ..
                } => -1,
                _ => 0,
            })
            .sum()
    })
}

/// The last value above zero of the level cell `id`, which a click on it at 0 brings back.
fn last_key(id: Id) -> Id {
    id.with("grid_cell_last")
}

/// A grid cell: `ui.put(rect, GridCell::new(id, &mut share, Content::Level, "Op 2 → Op 1",
/// "4", "4 %", fill))`.
pub struct GridCell<'a> {
    id: Id,
    value: &'a mut f64,
    content: Content,
    name: String,
    text: String,
    spoken: String,
    fill: Color32,
    default: f64,
}

impl<'a> GridCell<'a> {
    /// A cell `id` for `value` (0 … 1) holding `content`, named `name`; it shows `text`, a screen
    /// reader reads `spoken` as the value of a level cell, and the value is drawn in `fill`.
    pub fn new(
        id: Id,
        value: &'a mut f64,
        content: Content,
        name: impl Into<String>,
        text: impl Into<String>,
        spoken: impl Into<String>,
        fill: Color32,
    ) -> Self {
        Self {
            id,
            value,
            content,
            name: name.into(),
            text: text.into(),
            spoken: spoken.into(),
            fill,
            default: 0.0,
        }
    }

    /// The value an Alt-click sets (0 … 1; the default: 0).
    #[must_use]
    pub fn default_value(mut self, default: f64) -> Self {
        self.default = default.clamp(0.0, 1.0);
        self
    }
}

impl Widget for GridCell<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let sense = crate::widgets::sense(ui, Sense::click_and_drag());
        let size: Vec2 = ui.available_size();
        let (_, rect) = ui.allocate_space(size);
        let mut response = ui.interact(rect, self.id, sense);
        let ctx = ui.ctx().clone();
        let old = self.value.clamp(0.0, 1.0);
        let mut value = old;
        let level = self.content == Content::Level;
        if response.enabled() {
            if response.clicked() || response.drag_started() {
                response.request_focus();
            }
            if response.has_focus() {
                ui.memory_mut(|m| {
                    m.set_focus_lock_filter(
                        response.id,
                        EventFilter {
                            horizontal_arrows: true,
                            vertical_arrows: true,
                            ..Default::default()
                        },
                    );
                });
            }
            let last = last_key(response.id);
            if response.clicked() && ctx.input(|i| i.modifiers.alt) {
                value = self.default;
            } else if response.clicked() {
                value = match self.content {
                    Content::Switch => 1.0 - value.round(),
                    Content::Level if value > 0.0 => {
                        ctx.data_mut(|d| d.insert_temp(last, value));
                        0.0
                    }
                    Content::Level => ctx.data(|d| d.get_temp(last)).unwrap_or(1.0),
                };
            }
            if level {
                let key = response.id.with("grid_cell_drag");
                if response.drag_started() {
                    if value > 0.0 {
                        ctx.data_mut(|d| d.insert_temp(last, value));
                    }
                    drag::grab_pointer(&ctx);
                    let d = ValueDrag::span(value, 0.0, 1.0, drag::KNOB_FULL_RANGE_PX);
                    ctx.data_mut(|m| m.insert_temp(key, d));
                } else if response.dragged() {
                    let mut d = ctx
                        .data(|m| m.get_temp::<ValueDrag>(key))
                        .unwrap_or_else(|| {
                            ValueDrag::span(value, 0.0, 1.0, drag::KNOB_FULL_RANGE_PX)
                        });
                    let delta = drag::pointer_delta(&ctx);
                    let modifiers = ctx.input(|i| i.modifiers);
                    value = d.drag_px(f64::from(-delta.y), modifiers);
                    ctx.data_mut(|m| m.insert_temp(key, d));
                } else if response.drag_stopped() {
                    if value > 0.0 {
                        ctx.data_mut(|d| d.insert_temp(last, value));
                    }
                    drag::release_pointer(&ctx);
                    ctx.data_mut(|m| m.remove::<ValueDrag>(key));
                }
                if response.hovered() || response.dragged() {
                    ui.set_cursor_icon(CursorIcon::ResizeVertical);
                }
            }
            let steps = if response.has_focus() {
                plus_minus(ui)
            } else {
                0
            };
            let (requests, set) = accesskit_requests(ui, response.id);
            let steps = steps + requests;
            if steps != 0 {
                value = match self.content {
                    Content::Switch => f64::from(u8::from(steps > 0)),
                    Content::Level => {
                        let modifiers = ctx.input(|i| i.modifiers);
                        value + drag::step_delta(f64::from(steps), KEY_STEP, modifiers)
                    }
                };
            }
            if let Some(v) = set {
                value = v;
            }
            // The value a click goes back to: the last one above 0 a step left, as a drag's start
            // and end above 0 (a drag down to 0 keeps the value it started at).
            if level && (steps != 0 || set.is_some()) && value > 0.0 {
                ctx.data_mut(|d| d.insert_temp(last, value.min(1.0)));
            }
        }
        let value = if value.is_finite() {
            let value = value.clamp(0.0, 1.0);
            if level { value } else { value.round() }
        } else {
            old
        };
        if value != old {
            *self.value = value;
            response.mark_changed();
        }
        let st = State::of(ui, &response);
        if ui.is_rect_visible(rect) {
            paint(ui, rect, &self.text, &look(st, value, self.fill));
        }
        match self.content {
            Content::Level => expose_value(
                &response,
                Role::Slider,
                &self.name,
                value,
                self.spoken,
                0.0..=1.0,
                KEY_STEP,
            ),
            Content::Switch => {
                let enabled = response.enabled();
                response.widget_info(|| {
                    let mut info = WidgetInfo::labeled(Role::CheckBox, enabled, &self.name);
                    info.selected = Some(value > 0.5);
                    info
                });
            }
        }
        response
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cell_tints_its_value_and_dims_an_empty_one() {
        let fill = Color32::from_rgb(80, 160, 90);
        let empty = look(State::REST, 0.0, fill);
        assert_eq!(empty.fill, Color32::TRANSPARENT);
        assert_eq!(empty.text, color32(color::TEXT_4));
        assert_eq!(empty.field, color32(color::SURFACE_3));
        let full = look(State::REST, 1.0, fill);
        let faint = look(State::REST, 0.01, fill);
        assert_eq!(full.text, color32(color::TEXT_1));
        assert!(full.fill.a() > faint.fill.a(), "{full:?} {faint:?}");
        assert_eq!(
            look(State::HOVERED, 0.0, fill).field,
            color32(color::SURFACE_4)
        );
        assert_eq!(
            look(State::DISABLED, 1.0, fill).text,
            color32(color::TEXT_4)
        );
    }
}
