//! Suggestion: a value the app found and offers to apply, never applies on its own (#454, the
//! tempo-suggestion proposal, variant A, internal notes).
//!
//! [`Chip`]: `h 20 · px 7 · radius.m`, text in `type.value.s` (Mono 10), a 6 × 4 caret ▾ 6 px after
//! it ("Erkannt 180.00 BPM ▾"). A click opens the caller's menu, so its accessible name ends with
//! "…".
//!
//! | | surface | border | text |
//! |---|---|---|---|
//! | rest | accent.surface | accent at 25 % | accent |
//! | hover / pressed | accent.surface | accent | accent.hover |
//! | disabled | surface.2 | – | text.4 |
//!
//! [`paint_frame`] paints the same surface and border behind a row of its own (the inspector's
//! „Erkannt 180.00 BPM · Übernehmen ▾“).

use egui::{
    Color32, Rect, Response, Role, Sense, Stroke, StrokeKind, Ui, Widget, WidgetInfo, vec2,
};
use komponist_tokens::egui_support::color32;
use komponist_tokens::{color, radius, size, typography};

use super::metrics::suggestion as m;
use crate::icons::{self, Caret};
use crate::state::State;
use crate::theme::corner_radius;
use crate::{focus, fonts, px};

/// Colours of a suggestion in a state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SuggestionLook {
    /// Surface.
    pub fill: Color32,
    /// 1 px border inside the surface; `None` = none.
    pub border: Option<Color32>,
    /// Text and caret.
    pub text: Color32,
    /// Draw the focus ring.
    pub focus_ring: bool,
}

/// The [`SuggestionLook`] in `state` (table in the module docs).
pub fn look(state: State) -> SuggestionLook {
    if state.disabled {
        return SuggestionLook {
            fill: color32(color::SURFACE_2),
            border: None,
            text: color32(color::TEXT_4),
            focus_ring: false,
        };
    }
    let active = state.hovered || state.pressed;
    SuggestionLook {
        fill: color32(color::ACCENT_SURFACE),
        border: Some(if active {
            color32(color::ACCENT)
        } else {
            color32(color::ACCENT).gamma_multiply(m::BORDER_OPACITY)
        }),
        text: color32(if active {
            color::ACCENT_HOVER
        } else {
            color::ACCENT
        }),
        focus_ring: state.focused,
    }
}

/// Paints the surface and the border of a suggestion in `rect` (a row that holds its own
/// controls, the inspector's).
pub fn paint_frame(ui: &Ui, rect: Rect) {
    paint_surface(ui, rect, &look(State::REST));
}

fn paint_surface(ui: &Ui, rect: Rect, l: &SuggestionLook) {
    let painter = ui.painter();
    let ppp = ui.pixels_per_point();
    px::fill(painter, rect, radius::M, l.fill);
    if let Some(border) = l.border {
        painter.rect_stroke(
            px::snap_rect(rect, ppp),
            corner_radius(radius::M),
            Stroke::new(px::line_width(ppp), border),
            StrokeKind::Inside,
        );
    }
}

/// A suggestion chip ("Erkannt 180.00 BPM ▾"). `clicked()` on its response opens the caller's
/// menu; it takes the keyboard focus like a button (Enter or Space click it).
#[must_use = "add it with `ui.add(…)`"]
#[derive(Clone, Copy, Debug)]
pub struct Chip<'a> {
    text: &'a str,
    name: &'a str,
    value: Option<&'a str>,
}

impl<'a> Chip<'a> {
    /// A chip showing `text`; `name` is its accessible name and tooltip.
    pub fn new(text: &'a str, name: &'a str) -> Self {
        Self {
            text,
            name,
            value: None,
        }
    }

    /// An AccessKit value ("82 % Konfidenz").
    pub fn value(mut self, value: &'a str) -> Self {
        self.value = Some(value);
        self
    }

    /// The width the chip takes for `text` (for layouts that reserve its room in advance).
    pub fn width_for(ui: &Ui, text: &str) -> f32 {
        let style = typography::VALUE_S;
        let galley = super::galley(ui, text, fonts::font_id(&style), style.line_height);
        2.0 * m::PADDING_X
            + galley.size().x.ceil()
            + m::CARET_GAP
            + super::metrics::DROPDOWN_CARET[0]
    }
}

impl Widget for Chip<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let style = typography::VALUE_S;
        let galley = super::galley(ui, self.text, fonts::font_id(&style), style.line_height);
        let width = Self::width_for(ui, self.text);
        let (rect, response) = ui.allocate_exact_size(
            vec2(width, size::CONTROL_COMPACT),
            super::sense(ui, Sense::click()),
        );
        let st = State::of(ui, &response);
        let enabled = ui.is_enabled() && !st.disabled;
        let name = self.name;
        response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, name));
        if let Some(value) = self.value {
            super::accesskit(&response, |node| node.set_value(value));
        }
        if ui.is_rect_visible(rect) {
            let l = look(st);
            paint_surface(ui, rect, &l);
            let ppp = ui.pixels_per_point();
            let pos = super::text_pos(rect, &galley, rect.left() + m::PADDING_X, ppp);
            let [w, h] = super::metrics::DROPDOWN_CARET;
            let caret = px::snap_rect(
                Rect::from_min_size(
                    egui::pos2(rect.right() - m::PADDING_X - w, rect.center().y - h / 2.0),
                    vec2(w, h),
                ),
                ppp,
            );
            ui.painter().galley(pos, galley, l.text);
            icons::paint_caret(ui.painter(), caret, Caret::Down, l.text);
            if l.focus_ring {
                focus::paint_ring(ui.painter(), rect, radius::M);
            }
        }
        if !super::is_still(ui) {
            super::tooltip::Tip::new(name).attach(&response);
        }
        response
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chip_follows_the_state_rules() {
        let rest = look(State::REST);
        assert_eq!(rest.fill, color32(color::ACCENT_SURFACE));
        assert_eq!(rest.text, color32(color::ACCENT));
        assert_eq!(
            rest.border,
            Some(color32(color::ACCENT).gamma_multiply(m::BORDER_OPACITY))
        );
        assert!(!rest.focus_ring);
        let hover = look(State::HOVERED);
        assert_eq!(hover.border, Some(color32(color::ACCENT)));
        assert_eq!(hover.text, color32(color::ACCENT_HOVER));
        assert!(look(State::FOCUSED).focus_ring);
        let off = look(State::DISABLED);
        assert_eq!(off.fill, color32(color::SURFACE_2));
        assert_eq!(off.border, None);
        assert_eq!(off.text, color32(color::TEXT_4));
    }
}
