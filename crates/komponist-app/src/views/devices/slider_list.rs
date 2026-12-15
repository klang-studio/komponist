//! A slider list (#585): sections of labelled horizontal sliders, the sections following a
//! selector of the page. The device names the rows; the host draws and edits them.

use egui::{Align2, Key, Rect, Sense, Stroke, Ui, WidgetInfo, pos2, vec2};
use komponist_plugin_api::native_layout::{SliderRow, SliderSection};
use komponist_tokens::egui_support::color32;
use komponist_tokens::{TrackPalette, color, typography};
use komponist_ui::widgets::metrics::device::slider_list as m;
use komponist_ui::{fonts, px};

use super::cells;
use super::layout::Cell;
use super::model::{Card, Param};
use crate::actions::Action;

pub(super) fn draw(
    ui: &mut Ui,
    out: &mut Vec<Action>,
    card: &Card,
    cell: &Cell,
    palette: &TrackPalette,
    rect: Rect,
) -> bool {
    let Some(native) = card.native_cell(cell) else {
        return false;
    };
    let (Some(list), Some(layout)) = (&native.slider_list, &card.native_layout) else {
        return false;
    };
    let option = native.follows.as_deref().map_or(0, |key| {
        let slot = cells::native_selection_id(card, key);
        cells::native_selection(ui.ctx(), slot, list.sections.len())
    });
    let Some(sections) = list.sections.get(option).or(list.sections.last()) else {
        return false;
    };
    let lang = komponist_ui::lang(ui.ctx()).code();
    let height = rect.height() / sections.len().max(1) as f32;
    for (index, section) in sections.iter().enumerate() {
        let top = rect.top() + index as f32 * height;
        let area = Rect::from_min_max(pos2(rect.left(), top), pos2(rect.right(), top + height));
        if index > 0 {
            px::hline(ui.painter(), rect.x_range(), top, color32(color::LINE_2));
        }
        let header = section
            .labels
            .as_ref()
            .and_then(|labels| layout.label(labels, lang));
        let body = if let Some(header) = header {
            ui.painter().text(
                pos2(x(area, m::NAME_X), top + m::HEADER * 0.5),
                Align2::LEFT_CENTER,
                header,
                fonts::font_id(&typography::UI),
                color32(color::TEXT_1),
            );
            Rect::from_min_max(pos2(area.left(), top + m::HEADER), area.max)
        } else {
            area
        };
        rows(
            ui,
            out,
            card,
            section,
            list.min_rows,
            palette,
            body,
            (option, index),
        );
    }
    true
}

fn x(rect: Rect, fraction: f32) -> f32 {
    rect.left() + fraction * rect.width()
}

/// Whether a row shows: always without a condition or while its driver is unknown.
fn shown(card: &Card, row: &SliderRow) -> bool {
    row.shown_when.is_none_or(|when| {
        card.params
            .iter()
            .find(|p| p.wire == when.param_id)
            .is_none_or(|driver| when.enabled_at(card.wire_value(driver, driver.value)))
    })
}

#[allow(clippy::too_many_arguments)]
fn rows(
    ui: &mut Ui,
    out: &mut Vec<Action>,
    card: &Card,
    section: &SliderSection,
    min_rows: u8,
    palette: &TrackPalette,
    body: Rect,
    key: (usize, usize),
) {
    let lang = komponist_ui::lang(ui.ctx()).code();
    let layout = card.native_layout.as_deref();
    let visible: Vec<(&SliderRow, &Param)> = section
        .rows
        .iter()
        .filter(|row| shown(card, row))
        .filter_map(|row| Some((row, card.params.iter().find(|p| p.wire == row.param_id)?)))
        .collect();
    let count = visible.len().max(usize::from(min_rows)).max(1);
    let ink = color32(palette.base);
    let font = fonts::font_id(&typography::SMALL);
    let names: Vec<&str> = visible
        .iter()
        .map(|(row, p)| {
            row.labels
                .as_ref()
                .zip(layout)
                .and_then(|(labels, layout)| layout.label(labels, lang))
                .unwrap_or(p.name())
        })
        .collect();
    // The rails of a section line up after its widest name.
    let widest = names
        .iter()
        .map(|name| {
            ui.painter()
                .layout_no_wrap((*name).to_owned(), font.clone(), color32(color::TEXT_2))
                .size()
                .x
        })
        .fold(0.0, f32::max);
    let start = x(body, m::RAIL[0]).max(x(body, m::NAME_X) + widest + m::GAP);
    let rail = start..=x(body, m::RAIL[1]).max(start + m::GAP);
    for (index, ((row, p), name)) in visible.into_iter().zip(names).enumerate() {
        let cy = body.top() + (index as f32 + 0.5) * body.height() / count as f32;
        let area = Rect::from_center_size(pos2(body.center().x, cy), vec2(body.width(), m::ROW));
        let id = ui
            .scope_id()
            .with(("slider_list", card.device, key, row.param_id));
        let r = ui.interact(area, id, Sense::click_and_drag());
        let n = p.info.to_normalized(p.value);
        r.widget_info(|| WidgetInfo::slider(true, n, name));
        let change = if (r.clicked() || r.dragged()) && !r.double_clicked() {
            r.interact_pointer_pos()
                .filter(|pos| r.dragged() || rail.contains(&pos.x))
                .map(|pos| f64::from(egui::remap_clamp(pos.x, rail.clone(), 0.0..=1.0)))
        } else if r.has_focus() {
            ui.input(|input| {
                if input.key_pressed(Key::ArrowRight) {
                    Some(n + m::KEY_STEP)
                } else if input.key_pressed(Key::ArrowLeft) {
                    Some(n - m::KEY_STEP)
                } else {
                    None
                }
            })
        } else {
            None
        };
        let text = p.text_at(p.value);
        cells::touch(
            ui,
            out,
            card,
            p,
            &r,
            Some(text.clone()),
            true,
            change.map(|n| card.value_at_normalized(p, n.clamp(0.0, 1.0))),
        );
        let thumb = egui::lerp(rail.clone(), n as f32);
        let line = |end: f32, colour| {
            ui.painter().line_segment(
                [pos2(*rail.start(), cy), pos2(end, cy)],
                Stroke::new(m::RAIL_WIDTH, colour),
            );
        };
        line(*rail.end(), color32(color::LINE_2));
        line(thumb, ink);
        ui.painter()
            .circle_filled(pos2(thumb, cy), m::THUMB, color32(color::TEXT_1));
        ui.painter().text(
            pos2(x(body, m::NAME_X), cy),
            Align2::LEFT_CENTER,
            name,
            font.clone(),
            if r.has_focus() || r.hovered() {
                ink
            } else {
                color32(color::TEXT_2)
            },
        );
        ui.painter().text(
            pos2(x(body, m::VALUE_X), cy),
            Align2::RIGHT_CENTER,
            text,
            font.clone(),
            color32(color::TEXT_1),
        );
    }
}
