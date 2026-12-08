//! Amber labels and dismissible fields for problems.

use egui::{Frame, Margin, Response, Ui};
use komponist_tokens::egui_support::color32;
use komponist_tokens::{Icon, color, radius, space, typography};

use crate::fonts;
use crate::theme::corner_radius;

use super::button::Button;
use super::metrics::base::PROBLEM_OPACITY;

/// An amber problem label. The triangle is decorative and the supplied message is readable by
/// assistive technology.
pub fn label(ui: &mut Ui, message: &str) -> Response {
    ui.horizontal_centered(|ui| {
        ui.spacing_mut().item_spacing.x = space::SPACE_1;
        let ink = color32(color::STATE_WARNING);
        let style = typography::SMALL;
        let galley = super::galley(ui, "▲", fonts::font_id(&style), style.line_height);
        let (rect, _) = ui.allocate_exact_size(galley.size(), egui::Sense::hover());
        ui.painter().galley(rect.min, galley, ink);
        ui.label(fonts::rich_text(message, &typography::UI).color(ink))
    })
    .inner
}

/// A problem on a faint amber background. Returns the response of the dismiss button so the
/// caller can clear the problem. Both strings come from the caller's catalog.
pub fn field(ui: &mut Ui, message: &str, dismiss_name: &str) -> Response {
    let ink = color32(color::STATE_WARNING);
    Frame::new()
        .fill(ink.gamma_multiply(PROBLEM_OPACITY))
        .corner_radius(corner_radius(radius::M))
        .inner_margin(Margin {
            left: space::SPACE_2 as i8,
            ..Margin::ZERO
        })
        .show(ui, |ui| {
            ui.horizontal_centered(|ui| {
                label(ui, message);
                ui.add(Button::icon(Icon::X, dismiss_name).frameless(1))
            })
            .inner
        })
        .inner
}
