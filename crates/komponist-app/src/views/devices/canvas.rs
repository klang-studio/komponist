use std::cell::Cell as Flag;

use egui::{Id, Pos2, Rect, Role, Sense, Ui, WidgetInfo};
use komponist_plugin_contract::device_canvas::{
    Action as TargetAction, FmFrame, Frame, REFRESH, Shape,
};
use komponist_plugin_contract::native_layout::{Canvas, FmDiagram, NativeLayout};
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
mod interaction;

mod render;
mod state;
mod traversal;

use self::geometry::Affine;
use self::state::State;
use self::traversal::{Place, Scene};

/// Whether the canvas `id` animates its live channels (the user can switch it off).
fn motion(ctx: &egui::Context, id: egui::Id) -> bool {
    ctx.data(|data| data.get_temp::<bool>(id.with("motion")))
        .unwrap_or(true)
}

/// The visible rectangle that can contain the native part button, if this cell draws it.
pub(super) fn part_menu_anchor(ui: &Ui, card: &Card, cell: &Cell, rect: Rect) -> Option<Rect> {
    let part = card.part.as_ref()?;
    let canvas = card.native_cell(cell)?.canvas.as_ref()?;
    if canvas.fm_topology.is_some() {
        return None;
    }
    let frame = card
        .display
        .as_ref()?
        .frames
        .iter()
        .find(|frame| frame.key == canvas.key)?;
    let content = if canvas.horizontal_viewport {
        viewport_rect(rect, &current_viewport(ui, viewport_id(card, canvas)))
    } else {
        rect
    };
    let map = Affine::fit(content, canvas.view_box);
    let clip = rect.intersect(ui.clip_rect());
    let width = super::parts::width(ui, komponist_ui::lang(ui.ctx()), part);
    frame.shapes.iter().find_map(|shape| {
        let Shape::Target {
            points,
            action: TargetAction::PartMenu,
            ..
        } = shape
        else {
            return None;
        };
        let bounds = points
            .iter()
            .fold(Rect::NOTHING, |mut bounds, &point| {
                bounds.extend_with(map.apply(point));
                bounds
            })
            .intersect(clip);
        (bounds.width() >= width
            && bounds.height() >= komponist_tokens::device::frame::preset_dropdown::H)
            .then_some(bounds)
    })
}

fn viewport_id(card: &Card, canvas: &Canvas) -> Id {
    Id::unique(("device-canvas-viewport", card.device, &canvas.key))
}

fn current_viewport(ui: &Ui, id: Id) -> Viewport {
    ui.data(|data| data.get_temp::<Viewport>(id))
        .unwrap_or_else(|| Viewport::fit(1.0))
}

fn viewport_rect(rect: Rect, view: &Viewport) -> Rect {
    let width = rect.width() / view.width() as f32;
    let left = rect.left() - width * view.start as f32;
    Rect::from_min_max(
        Pos2::new(left, rect.top()),
        Pos2::new(left + width, rect.bottom()),
    )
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
            let memory = viewport_id(card, canvas);
            let mut view = current_viewport(ui, memory);
            if response.double_clicked() {
                view = Viewport::fit(1.0);
            } else if response.hovered()
                && let Some(input) = wheel(ui, rect)
                && let Some(next) = view.wheel(input, rect, 1.0, MIN_CANVAS_WIDTH)
            {
                view = next;
                input.consume(ui);
            }
            let content = viewport_rect(rect, &view);
            ui.data_mut(|data| data.insert_temp(memory, view));
            content
        } else {
            rect
        };
        draw_frame(
            ui, out, card, layout, canvas, frame, palette, id, rect, content,
        );
    } else {
        // No list to draw: a drag in progress has lost its target.
        interaction::end_vanished_drag(ui, out, id, None);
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

/// Draws a device's display list `frame` (#585) into `content`, clipped to `rect`: the shapes
/// under the panel's state and live channels, and the targets the user clicks, drags or steps
/// with the keyboard.
#[allow(clippy::too_many_arguments)]
fn draw_frame(
    ui: &mut Ui,
    out: &mut Vec<Action>,
    card: &Card,
    layout: &NativeLayout,
    canvas: &Canvas,
    frame: &Frame,
    palette: &TrackPalette,
    id: Id,
    rect: Rect,
    content: Rect,
) {
    let language = komponist_ui::lang(ui.ctx());
    let lang = language.code();
    let map = Affine::fit(content, canvas.view_box);
    let channels = state::channels(ui, card, canvas, id);
    let pointer = id.with("pointer");
    let (hovered, dragged) = ui
        .data(|data| data.get_temp::<(Option<String>, Option<String>)>(pointer))
        .unwrap_or_default();
    let state = State {
        selected: state::selections(ui.ctx(), card),
        hovered,
        dragged,
        editing: super::cells::editing(ui.ctx(), card),
    };
    let mut scene = Scene {
        percent: language.value_percent(),
        painter: ui.painter().with_clip_rect(rect),
        palette,
        channels: &channels,
        moving: Flag::new(false),
        state: &state,
        pixel: 1.0 / ui.pixels_per_point(),
        label: &|key: &str| {
            canvas
                .labels
                .get(key)
                .and_then(|labels| layout.label(labels, lang))
        },
    };
    let place = Place::canvas(map, rect, canvas.view_box);
    let mut targets = Vec::new();
    for shape in &frame.shapes {
        scene.collect(shape, place, &mut targets);
    }
    // Validate individual values before hit testing, including overlapping targets.
    targets.retain(|target| match target.action {
        TargetAction::Set { param_id, value } => card.accepts_set(*param_id, *value),
        _ => true,
    });
    let (hovered, dragged) = interaction::interact(ui, out, card, &scene, &targets, map, id);
    if (hovered.clone(), dragged.clone()) != (state.hovered.clone(), state.dragged.clone()) {
        ui.ctx().request_repaint();
    }
    ui.data_mut(|data| data.insert_temp(pointer, (hovered.clone(), dragged.clone())));
    let painted = State {
        selected: state.selected.clone(),
        hovered,
        dragged,
        editing: state.editing.clone(),
    };
    scene.state = &painted;
    let painter = scene.painter.clone();
    for shape in &frame.shapes {
        scene.paint(&painter, shape, place, 1.0);
    }
    // Host widgets go above the device drawing. Keep popups outside the canvas clip.
    for target in &targets {
        let TargetAction::Dropdown { param_id, options } = target.action else {
            continue;
        };
        let Some(param) = card.params.iter().find(|p| p.wire == *param_id) else {
            continue;
        };
        let bounds = Rect::from_points(&target.outline);
        if !bounds.intersect(target.clip).is_positive() {
            continue;
        }
        let Some(name) = (scene.label)(target.label) else {
            continue;
        };
        use komponist_ui::widgets::dropdown::{Dropdown, Item};
        let Some(items) = options
            .iter()
            .map(|key| (scene.label)(key).map(Item::new))
            .collect::<Option<Vec<_>>>()
        else {
            continue;
        };
        let mut selected = card.wire_value(param, param.value).round() as usize;
        if selected >= items.len() {
            continue;
        }
        let dropdown = Dropdown::new(name, &mut selected, &items)
            .id(id.with(("target", target.id)))
            .width(bounds.width());
        let mut field = ui.new_child(egui::UiBuilder::new().max_rect(bounds));
        field.shrink_clip_rect(target.clip);
        let response = field.put(bounds, dropdown);
        let change = response
            .changed()
            .then(|| card.value_at_wire(param, selected as f64));
        super::cells::choice_touch(ui, out, card, param, &response, change);
    }
    if scene.moving.get() || channels.values().any(|channel| channel.changed) {
        ui.ctx().request_repaint();
    }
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
