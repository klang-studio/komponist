//! Shared finishes from the new-look base widgets.

use egui::{Color32, Painter, Rect, Stroke, StrokeKind};
use komponist_tokens::egui_support::color32;
use komponist_tokens::{color, shadow};

use crate::px;
use crate::theme::{corner_radius, egui_shadow};

use super::metrics::PLASTIC_INK_DROP;
use super::metrics::base::LOCKED_OPACITY;

pub(super) fn field_painter(painter: &Painter, disabled: bool) -> Painter {
    let mut painter = painter.clone();
    if disabled {
        painter.set_opacity(painter.opacity().min(LOCKED_OPACITY));
    }
    painter
}

pub(super) fn field_icon(
    ui: &egui::Ui,
    rect: Rect,
    icon: komponist_tokens::Icon,
    ink: Color32,
    disabled: bool,
) {
    let opacity = ui.painter().opacity();
    let ink = if disabled && opacity > LOCKED_OPACITY {
        ink.gamma_multiply(LOCKED_OPACITY / opacity)
    } else {
        ink
    };
    crate::icons::paint_in(ui, rect, icon, ink);
}

fn top_edge(painter: &Painter, rect: Rect, radius: f32, ink: Color32) {
    let ppp = painter.pixels_per_point();
    let rect = px::snap_rect(rect, ppp);
    let hairline = px::line_width(ppp);
    let clip = rect.with_max_y(rect.top() + radius + hairline);
    painter.with_clip_rect(clip).rect_stroke(
        rect,
        corner_radius(radius),
        Stroke::new(hairline, ink),
        StrokeKind::Inside,
    );
}

pub(super) fn well_edge(painter: &Painter, rect: Rect, radius: f32) {
    top_edge(painter, rect, radius, color32(color::WELL_INSET_SHADOW));
}

pub(super) fn well(painter: &Painter, rect: Rect, radius: f32, fill: Color32) {
    px::fill(painter, rect, radius, fill);
    well_edge(painter, rect, radius);
}

pub(super) fn raised(painter: &Painter, rect: Rect, radius: f32, fill: Color32) {
    px::fill(painter, rect, radius, fill);
    top_edge(painter, rect, radius, color32(color::BUTTON_TOP_HIGHLIGHT));
}

/// A plastic button (header and track headers; button reference design, owner, 2026-12-10):
/// the soft `shadow.button` under it, then [`raised`]: `fill` with the light
/// `button.top-highlight` line along the top edge, into the rounded corners.
pub fn plastic(painter: &Painter, rect: Rect, radius: f32, fill: Color32) {
    let snapped = px::snap_rect(rect, painter.pixels_per_point());
    painter.add(egui_shadow(&shadow::BUTTON).as_shape(snapped, corner_radius(radius)));
    raised(painter, rect, radius, fill);
}

/// The rect to centre a plastic button's content in: `rect`, [`PLASTIC_INK_DROP`] lower.
pub fn ink_rect(rect: Rect) -> Rect {
    rect.translate(egui::vec2(0.0, PLASTIC_INK_DROP))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locked_opacity_preserves_any_stronger_parent_fade() {
        let ctx = egui::Context::default();
        let mut painter = ctx.layer_painter(egui::LayerId::background());
        assert_eq!(field_painter(&painter, false).opacity(), 1.0);
        assert_eq!(field_painter(&painter, true).opacity(), LOCKED_OPACITY);
        painter.set_opacity(0.25);
        assert_eq!(field_painter(&painter, true).opacity(), 0.25);
    }
}
