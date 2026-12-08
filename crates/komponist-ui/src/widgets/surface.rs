//! Shared finishes from the new-look base widgets.

use egui::{Color32, Painter, Rect, Stroke, StrokeKind};
use komponist_tokens::color;
use komponist_tokens::egui_support::color32;

use crate::px;
use crate::theme::corner_radius;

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
