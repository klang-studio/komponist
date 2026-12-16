use egui::{Pos2, Rect, Role, Sense, Ui, WidgetInfo};
use komponist_plugin_api::device_canvas::{FmFrame, REFRESH};
use komponist_plugin_api::native_layout::{Canvas, FmDiagram};
use komponist_tokens::egui_support::color32;
use komponist_tokens::{TrackPalette, color, radius, typography};
use komponist_ui::timeline::wheel;
use komponist_ui::widgets::context_menu::{ContextMenu, Entry};
use komponist_ui::widgets::device::fm_algorithm::{FmAlgorithm, Topology};
use komponist_ui::{fonts, px};

use super::cells::{native_selection, native_selection_id, set_native_selection};
use super::layout::Cell;
use super::model::Card;
use super::viewport::Viewport;
use crate::actions::Action;

// Keep at least one half-percent of the display's source range visible.
const MIN_CANVAS_WIDTH: f64 = 1.0 / 200.0;

mod geometry;
mod scene;

/// Whether the canvas `id` animates its live channels (the user can switch it off).
fn motion(ctx: &egui::Context, id: egui::Id) -> bool {
    ctx.data(|data| data.get_temp::<bool>(id.with("motion")))
        .unwrap_or(true)
}

pub(super) fn draw(
    ui: &mut Ui,
    out: &mut Vec<Action>,
    card: &Card,
    cell: &Cell,
    palette: &TrackPalette,
    rect: Rect,
) -> bool {
    let Some(layout) = &card.native_layout else {
        return false;
    };
    let Some(canvas) = card.native_cell(cell).and_then(|cell| cell.canvas.as_ref()) else {
        return false;
    };
    let lang = komponist_ui::lang(ui.ctx()).code();
    let name = layout.label(&canvas.name, lang).unwrap_or_default();
    let description = layout.label(&canvas.description, lang);
    ui.ctx().request_repaint_after(REFRESH);
    if let Some(diagram) = &canvas.fm_topology
        && let Some(frame) = fm_frame(card, canvas, diagram)
    {
        let selection = native_selection_id(card, &diagram.selector);
        let selected = native_selection(ui.ctx(), selection, frame.modulates.len());
        let topology = Topology {
            modulates: &frame.modulates,
            outputs: Some(frame.outputs),
            feedback: frame.feedback.map(usize::from),
        };
        let mut widget =
            FmAlgorithm::new(frame.algorithm.map_or(1, usize::from), topology, palette);
        if frame.algorithm.is_none() {
            widget = widget.titled(name);
        }
        let response = ui
            .scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
                widget
                    .cells(cell.cols, cell.rows)
                    .selected(Some(selected))
                    .show(ui)
            })
            .inner;
        if let Some(description) = description {
            ui.ctx()
                .accesskit_node_builder(response.response.id, |node| {
                    node.set_description(description);
                });
        }
        if let Some(operator) = response.clicked {
            set_native_selection(ui.ctx(), card, &diagram.selector, operator);
        }
        return true;
    }
    let id = ui.scope_id().with((&canvas.key, card.device));
    // The context menu of a canvas with live channels switches its animation.
    let sense = if canvas.horizontal_viewport || canvas.live.is_some() {
        Sense::click()
    } else {
        Sense::hover()
    };
    let response = ui.interact(rect, id, sense);
    response.widget_info(|| WidgetInfo::labeled(Role::Group, true, name));
    if canvas.live.is_some() {
        let moving = motion(ui.ctx(), id);
        let t = komponist_ui::lang(ui.ctx());
        let entries = [Entry::action(t.devices_canvas_animation(), ()).checked(moving)];
        if ContextMenu::new(name, &entries)
            .show_on(&response)
            .is_some()
        {
            ui.ctx()
                .data_mut(|data| data.insert_temp(id.with("motion"), !moving));
        }
    }
    if let Some(description) = description {
        ui.ctx()
            .accesskit_node_builder(response.id, |node| node.set_description(description));
    }
    px::fill(ui.painter(), rect, radius::M, color32(color::SURFACE_1));
    if canvas.fm_topology.is_none()
        && let Some(frame) = card
            .display
            .as_ref()
            .and_then(|display| display.frames.iter().find(|frame| frame.key == canvas.key))
    {
        let content = if canvas.horizontal_viewport {
            let memory = id.with("viewport");
            let mut view = ui
                .data(|data| data.get_temp::<Viewport>(memory))
                .unwrap_or_else(|| Viewport::fit(1.0));
            if response.double_clicked() {
                view = Viewport::fit(1.0);
            } else if response.hovered()
                && let Some(input) = wheel(ui, rect)
                && let Some(next) = view.wheel(input, rect, 1.0, MIN_CANVAS_WIDTH)
            {
                view = next;
                input.consume(ui);
            }
            let width = rect.width() / view.width() as f32;
            let left = rect.left() - width * view.start as f32;
            ui.data_mut(|data| data.insert_temp(memory, view));
            Rect::from_min_max(
                Pos2::new(left, rect.top()),
                Pos2::new(left + width, rect.bottom()),
            )
        } else {
            rect
        };
        scene::show(
            ui, out, card, layout, canvas, frame, palette, id, rect, content,
        );
    }
    if canvas.show_title {
        let [x, y] = komponist_ui::widgets::metrics::device::graph::TITLE_POS;
        let title = color32(color::TEXT_2);
        let painter = ui.painter().with_clip_rect(rect);
        let galley = painter.layout_job(fonts::layout_job(name, &typography::GRAPH_TITLE, title));
        let ppp = ui.pixels_per_point();
        painter.galley(
            Pos2::new(
                px::snap(rect.left() + x, ppp),
                px::snap(rect.top() + y, ppp),
            ),
            galley,
            title,
        );
    }
    true
}

fn fm_frame<'a>(card: &'a Card, canvas: &Canvas, diagram: &FmDiagram) -> Option<&'a FmFrame> {
    let operators = card
        .native_page()?
        .cells
        .iter()
        .filter_map(|cell| cell.selector.as_ref())
        .find(|selector| selector.key == diagram.selector)?
        .options
        .len();
    card.display
        .as_ref()?
        .fm_topologies
        .iter()
        .find(|frame| frame.key == canvas.key && frame.modulates.len() == operators)
}

pub(super) fn fm_carrier(card: &Card, cell: &Cell) -> Option<bool> {
    card.native_page()?
        .cells
        .iter()
        .filter_map(|cell| cell.canvas.as_ref())
        .find_map(|canvas| {
            let diagram = canvas.fm_topology.as_ref()?;
            let binding = diagram
                .carriers
                .iter()
                .find(|binding| binding.col == cell.col && binding.row == cell.row)?;
            Some(
                fm_frame(card, canvas, diagram)
                    .is_some_and(|frame| frame.is_carrier(usize::from(binding.operator))),
            )
        })
}
