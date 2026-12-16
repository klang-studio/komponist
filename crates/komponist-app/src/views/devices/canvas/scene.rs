//! Draws a device's display list (#585): shapes under the panel's state and live channels, and
//! the targets the user clicks, drags or steps with the keyboard.

use std::cell::Cell as Flag;
use std::collections::BTreeMap;

use egui::{
    Align2, Color32, Id, Key, Modifiers, Painter, Pos2, Rect, Role, Sense, Shape as EguiShape,
    Stroke, StrokeKind, Ui, WidgetInfo, epaint::RectShape,
};
use komponist_plugin_api::device_canvas::{
    Action as TargetAction, Alignment, Axis, Frame, INK, Live, Paint, PanelState, Shape, Style,
    Text, TextStyle, Value,
};
use komponist_plugin_api::native_layout::{Canvas, NativeLayout};
use komponist_tokens::egui_support::color32;
use komponist_tokens::{TrackPalette, typography};
use komponist_ui::fonts;

use super::geometry::{self, Affine};
use crate::actions::{Action, PluginAction};
use crate::views::devices::cells;
use crate::views::devices::model::{Card, Param};
use crate::views::gesture::gesture_actions;

/// The most dashes the host draws for one dashed outline.
const MAX_DASHES: usize = 2048;

/// How far one arrow key moves a focused target's parameter, in normalized units.
const KEY_STEP: f64 = 0.01;

/// Draws `frame` into `content`, clipped to `rect`, and handles its targets.
#[allow(clippy::too_many_arguments)]
pub(super) fn show(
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
    let lang = komponist_ui::lang(ui.ctx()).code();
    let map = Affine::fit(content, canvas.view_box);
    let channels = channels(ui, card, canvas, id);
    let pointer = id.with("pointer");
    let (hovered, dragged) = ui
        .data(|data| data.get_temp::<(Option<String>, Option<String>)>(pointer))
        .unwrap_or_default();
    let state = State {
        selected: selections(ui.ctx(), card),
        hovered,
        dragged,
        editing: cells::editing(ui.ctx(), card),
    };
    let mut scene = Scene {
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
    let place = Place { map, clip: rect };
    let mut targets = Vec::new();
    for shape in &frame.shapes {
        scene.collect(shape, place, &mut targets);
    }
    let (hovered, dragged) = interact(ui, out, card, &scene, &targets, map, id);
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
    if scene.moving.get() || channels.values().any(|channel| channel.changed) {
        ui.ctx().request_repaint();
    }
}

/// One live channel in this frame: its value, and how long ago (ms) it last changed.
struct Channel {
    value: f32,
    elapsed: Option<f32>,
    changed: bool,
}

/// The canvas's live channels, with the time each last changed kept in the card's memory.
fn channels(ui: &Ui, card: &Card, canvas: &Canvas, id: Id) -> BTreeMap<String, Channel> {
    let Some(source) = &canvas.live else {
        return BTreeMap::new();
    };
    // With the animation off every channel rests at 0, as before the first frame.
    let values = card
        .canvas_live
        .get(&canvas.key)
        .filter(|_| super::motion(ui.ctx(), id));
    let now = ui.input(|input| input.time);
    source
        .channels
        .iter()
        .enumerate()
        .map(|(index, name)| {
            let value = values.map_or(0.0, |values| values.0.get(index).copied().unwrap_or(0.0));
            let memory = id.with(("live", name));
            let previous = ui.data(|data| data.get_temp::<(f32, Option<f64>)>(memory));
            let changed = previous.is_some_and(|(last, _)| last != value);
            let at = match previous {
                Some((_, at)) if !changed => at,
                Some(_) => Some(now),
                None => None,
            };
            ui.data_mut(|data| data.insert_temp(memory, (value, at)));
            let elapsed = at.map(|at| ((now - at) * 1000.0) as f32);
            (
                name.clone(),
                Channel {
                    value,
                    elapsed,
                    changed,
                },
            )
        })
        .collect()
}

/// The option each selector of the shown page has.
fn selections(ctx: &egui::Context, card: &Card) -> BTreeMap<String, u8> {
    card.native_page()
        .into_iter()
        .flat_map(|page| &page.cells)
        .filter_map(|cell| cell.selector.as_ref())
        .map(|selector| {
            let slot = cells::native_selection_id(card, &selector.key);
            let index = cells::native_selection(ctx, slot, selector.options.len());
            (selector.key.clone(), u8::try_from(index).unwrap_or(u8::MAX))
        })
        .collect()
}

struct State {
    selected: BTreeMap<String, u8>,
    hovered: Option<String>,
    dragged: Option<String>,
    /// The parameters a gesture on the card edits now: a two-axis drag edits two.
    editing: Vec<u32>,
}

impl PanelState for State {
    fn selected(&self, selector: &str) -> Option<u8> {
        self.selected.get(selector).copied()
    }

    fn hovered(&self, target: &str) -> bool {
        self.hovered.as_deref() == Some(target)
    }

    fn dragged(&self, target: &str) -> bool {
        self.dragged.as_deref() == Some(target)
    }

    fn editing(&self, param_id: u32) -> bool {
        self.editing.contains(&param_id)
    }
}

/// Where a shape lands: the map from its canvas units to the screen and the clip in effect.
/// Drawing and targets enter groups through [`Scene::enter`], so they agree on both.
#[derive(Clone, Copy)]
struct Place {
    map: Affine,
    clip: Rect,
}

/// A target as it shows in this frame.
struct Target<'a> {
    id: &'a str,
    outline: Vec<Pos2>,
    /// The part of the screen in which it shows: outside it the target takes no input.
    clip: Rect,
    label: &'a str,
    action: &'a TargetAction,
}

struct Scene<'a> {
    painter: Painter,
    palette: &'a TrackPalette,
    channels: &'a BTreeMap<String, Channel>,
    /// An envelope of a live value still runs: the panel repaints in the next frame.
    moving: Flag<bool>,
    state: &'a State,
    /// One physical pixel in points.
    pixel: f32,
    label: &'a dyn Fn(&str) -> Option<&'a str>,
}

impl<'a> Scene<'a> {
    fn value(&self, value: &Value) -> f32 {
        match value {
            Value::Fixed(value) => *value,
            Value::Live(live) => self.live(live),
        }
    }

    fn live(&self, live: &Live) -> f32 {
        let channel = self.channels.get(&live.live);
        let elapsed = channel.and_then(|channel| channel.elapsed);
        if live.moving(elapsed) {
            self.moving.set(true);
        }
        live.evaluate(channel.map_or(0.0, |channel| channel.value), elapsed)
    }

    fn colour(&self, paint: &Paint, opacity: f32) -> Color32 {
        let ink = color32(self.palette.base);
        let base = if paint.role == INK {
            ink
        } else {
            komponist_tokens::color::by_name(&paint.role).map_or(Color32::TRANSPARENT, color32)
        };
        let toward = match paint.toward.as_deref() {
            None | Some(INK) => ink,
            Some(role) => komponist_tokens::color::by_name(role).map_or(ink, color32),
        };
        let mixed = if paint.mix > 0.0 {
            base.lerp_to_gamma(toward, paint.mix)
        } else {
            base
        };
        mixed.gamma_multiply((self.value(&paint.opacity) * opacity).clamp(0.0, 1.0))
    }

    fn stroke(&self, style: &Style, opacity: f32) -> Stroke {
        style.stroke.as_ref().map_or(Stroke::NONE, |paint| {
            let width = if style.width > 0.0 {
                style.width
            } else {
                self.pixel
            };
            Stroke::new(width, self.colour(paint, opacity))
        })
    }

    /// Where a group's children land, or `None` while the group is hidden or clipped away.
    fn enter(&self, shape: &Shape, place: Place) -> Option<Place> {
        let Shape::Group {
            transform,
            when,
            clip,
            ..
        } = shape
        else {
            return Some(place);
        };
        let map = place.map;
        if when.as_ref().is_some_and(|when| !when.holds(self.state)) {
            return None;
        }
        let mut inner = Affine::IDENTITY;
        if let Some([x, y]) = &transform.translate {
            inner = Affine::translation(self.value(x), self.value(y));
        }
        if let Some(rotate) = &transform.rotate {
            inner = inner.then(Affine::rotation(rotate.pivot, self.value(&rotate.degrees)));
        }
        if let Some(scale) = &transform.scale {
            inner = inner.then(Affine::scaling(
                scale.pivot,
                self.value(&scale.x),
                self.value(&scale.y),
            ));
        }
        // Live values and nested scales can push a group far off the canvas; such a group
        // draws nothing rather than geometry egui cannot handle.
        let map = Some(map.then(inner)).filter(Affine::bounded)?;
        // The clip is in the parent's coordinates and narrows the one in effect.
        let clip = match clip {
            Some([min, max]) => place.clip.intersect(Rect::from_points(
                &[*min, [max[0], min[1]], *max, [min[0], max[1]]].map(|p| place.map.apply(p)),
            )),
            None => place.clip,
        };
        clip.is_positive().then_some(Place { map, clip })
    }

    /// The targets that show, in painter order.
    fn collect<'s>(&self, shape: &'s Shape, place: Place, targets: &mut Vec<Target<'s>>) {
        match shape {
            Shape::Group { children, .. } => {
                if let Some(inner) = self.enter(shape, place) {
                    for child in children {
                        self.collect(child, inner, targets);
                    }
                }
            }
            Shape::Target {
                id,
                points,
                label,
                action,
            } => targets.push(Target {
                id,
                outline: points.iter().map(|&point| place.map.apply(point)).collect(),
                clip: place.clip,
                label,
                action,
            }),
            _ => {}
        }
    }

    fn paint(&self, painter: &Painter, shape: &Shape, place: Place, opacity: f32) {
        let map = place.map;
        match shape {
            Shape::Path {
                points,
                closed,
                style,
            } => {
                let points: Vec<Pos2> = points.iter().map(|&point| map.apply(point)).collect();
                if *closed {
                    self.polygon(painter, map, points, style, opacity);
                } else {
                    self.outline(painter, map, points, false, style, opacity);
                }
            }
            Shape::Rectangle {
                min,
                max,
                radius,
                style,
            } => {
                if map.axis_scale().is_some() && style.dash.is_none() {
                    let fill = style
                        .fill
                        .as_ref()
                        .map_or(Color32::TRANSPARENT, |paint| self.colour(paint, opacity));
                    painter.add(RectShape::new(
                        Rect::from_two_pos(map.apply(*min), map.apply(*max)),
                        radius * map.scale(),
                        fill,
                        self.stroke(style, opacity),
                        StrokeKind::Middle,
                    ));
                } else {
                    let outline = geometry::rounded_rectangle(*min, *max, *radius);
                    self.polygon(
                        painter,
                        map,
                        outline.into_iter().map(|p| map.apply(p)).collect(),
                        style,
                        opacity,
                    );
                }
            }
            Shape::Ellipse {
                center,
                radius,
                style,
            } => {
                if let Some([sx, sy]) = map.axis_scale().filter(|_| style.dash.is_none()) {
                    let (center, radius) = (
                        map.apply(*center),
                        egui::vec2(radius[0] * sx.abs(), radius[1] * sy.abs()),
                    );
                    if let Some(paint) = &style.fill {
                        painter.add(EguiShape::ellipse_filled(
                            center,
                            radius,
                            self.colour(paint, opacity),
                        ));
                    }
                    if style.stroke.is_some() {
                        painter.add(EguiShape::ellipse_stroke(
                            center,
                            radius,
                            self.stroke(style, opacity),
                        ));
                    }
                } else {
                    let outline = geometry::ellipse(*center, *radius);
                    self.polygon(
                        painter,
                        map,
                        outline.into_iter().map(|p| map.apply(p)).collect(),
                        style,
                        opacity,
                    );
                }
            }
            Shape::Text {
                at,
                text,
                alignment,
                style,
                paint,
            } => {
                let text = match text {
                    Text::Label(key) => (self.label)(key),
                    Text::Value(value) => Some(value.as_str()),
                };
                if let Some(text) = text {
                    painter.text(
                        map.apply(*at),
                        match alignment {
                            Alignment::Left => Align2::LEFT_CENTER,
                            Alignment::Center => Align2::CENTER_CENTER,
                            Alignment::Right => Align2::RIGHT_CENTER,
                        },
                        text,
                        fonts::font_id(type_style(*style)),
                        self.colour(paint, opacity),
                    );
                }
            }
            Shape::Group {
                opacity: group,
                clip,
                children,
                ..
            } => {
                if let Some(inner) = self.enter(shape, place) {
                    let opacity = opacity * self.value(group).clamp(0.0, 1.0);
                    let clipped = clip.map(|_| painter.with_clip_rect(inner.clip));
                    let painter = clipped.as_ref().unwrap_or(painter);
                    for child in children {
                        self.paint(painter, child, inner, opacity);
                    }
                }
            }
            Shape::Target { .. } => {}
        }
    }

    fn polygon(
        &self,
        painter: &Painter,
        map: Affine,
        points: Vec<Pos2>,
        style: &Style,
        opacity: f32,
    ) {
        let stroke = self.stroke(style, opacity);
        if let Some(paint) = &style.fill {
            let fill = self.colour(paint, opacity);
            if geometry::convex(&points) {
                painter.add(EguiShape::convex_polygon(
                    points.clone(),
                    fill,
                    Stroke::NONE,
                ));
            } else {
                painter.add(geometry::fill_mesh(&points, fill));
            }
        }
        if stroke != Stroke::NONE {
            self.outline(painter, map, points, true, style, opacity);
        }
    }

    /// The stroke of an outline, dashed when the style says so.
    fn outline(
        &self,
        painter: &Painter,
        map: Affine,
        mut points: Vec<Pos2>,
        closed: bool,
        style: &Style,
        opacity: f32,
    ) {
        let stroke = self.stroke(style, opacity);
        match style.dash {
            Some([dash, gap]) => {
                if closed && let Some(&first) = points.first() {
                    points.push(first);
                }
                // A device's list must not make the host draw without bound: dashes keep at
                // least a point, and an outline that would need too many is drawn solid.
                let scale = map.scale();
                let [dash, gap] = [dash, gap].map(|length| (length * scale).max(1.0));
                let length: f32 = points
                    .windows(2)
                    .map(|pair| pair[0].distance(pair[1]))
                    .sum();
                if length / (dash + gap) <= MAX_DASHES as f32 {
                    painter.extend(EguiShape::dashed_line(&points, stroke, dash, gap));
                } else {
                    painter.add(EguiShape::line(points, stroke));
                }
            }
            None if closed => {
                painter.add(EguiShape::closed_line(points, stroke));
            }
            None => {
                painter.add(EguiShape::line(points, stroke));
            }
        }
    }
}

fn type_style(style: TextStyle) -> &'static typography::TypeStyle {
    match style {
        TextStyle::Label => &typography::LABEL,
        TextStyle::Ui => &typography::UI,
        TextStyle::Small => &typography::SMALL,
        TextStyle::ValueXs => &typography::VALUE_XS,
        TextStyle::ValueXxs => &typography::VALUE_XXS,
        TextStyle::GraphTitle => &typography::GRAPH_TITLE,
    }
}

/// Lets the user point at, click, drag and step the targets; returns the target under the
/// pointer (or with the keyboard focus) and the one being dragged.
#[allow(clippy::too_many_arguments)]
fn interact(
    ui: &mut Ui,
    out: &mut Vec<Action>,
    card: &Card,
    scene: &Scene<'_>,
    targets: &[Target<'_>],
    map: Affine,
    id: Id,
) -> (Option<String>, Option<String>) {
    let mut hovered = None;
    let mut dragged = None;
    for target in targets {
        // A target clipped out of sight takes no input and does not reach screen readers.
        let bounds = Rect::from_points(&target.outline).intersect(target.clip);
        if !bounds.is_positive() {
            continue;
        }
        let target_id = id.with(("target", target.id));
        let response = ui.interact(bounds, target_id, Sense::click_and_drag());
        let name = (scene.label)(target.label).unwrap_or(target.label);
        let inside = |pos: Option<Pos2>| {
            pos.is_some_and(|pos| {
                target.clip.contains(pos) && geometry::contains(&target.outline, pos)
            })
        };
        match target.action {
            TargetAction::Select { selector, option } => {
                let selected = scene.state.selected(selector) == Some(*option);
                response
                    .widget_info(|| WidgetInfo::selected(Role::RadioButton, true, selected, name));
                if response.clicked()
                    && (response.interact_pointer_pos().is_none()
                        || inside(response.interact_pointer_pos()))
                {
                    cells::set_native_selection(ui.ctx(), card, selector, usize::from(*option));
                }
            }
            TargetAction::Set { param_id, value } => {
                let Some(p) = card.params.iter().find(|p| p.wire == *param_id) else {
                    continue;
                };
                let selected = card.wire_value(p, p.value) == *value;
                response
                    .widget_info(|| WidgetInfo::selected(Role::RadioButton, true, selected, name));
                let clicked = response.clicked()
                    && (response.interact_pointer_pos().is_none()
                        || inside(response.interact_pointer_pos()));
                if clicked && !selected {
                    gesture_actions(
                        &response,
                        true,
                        || cells::begin_param(card, p.wire),
                        out,
                        // The target names a CLAP value; the card edits in its displayed range.
                        |out| cells::set(out, card, p, card.value_at_wire(p, *value)),
                    );
                    out.push(cells::touch_action(card, p, false));
                }
            }
            TargetAction::Audition { key } => {
                response.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
                if response.clicked()
                    && (response.interact_pointer_pos().is_none()
                        || inside(response.interact_pointer_pos()))
                {
                    out.push(Action::Plugin(PluginAction::AuditionNote {
                        device: card.device,
                        key: *key,
                    }));
                }
            }
            TargetAction::Drag { x, y } => {
                let axes = [*x, *y].map(|axis| {
                    axis.and_then(|axis| {
                        Some((axis, card.params.iter().find(|p| p.wire == axis.param_id)?))
                    })
                });
                let Some(first) = axes.iter().flatten().next().map(|(_, p)| *p) else {
                    continue;
                };
                let text = first.text_at(first.value);
                response.widget_info(|| {
                    WidgetInfo::slider(true, first.info.to_normalized(first.value), name)
                });
                ui.ctx()
                    .accesskit_node_builder(response.id, |node| node.set_value(text));
                drag(ui, out, card, &response, &axes, map, inside);
                if response.dragged()
                    && ui.data(|data| data.get_temp::<[f64; 2]>(target_id.with("start")).is_some())
                {
                    dragged = Some(target.id.to_owned());
                }
            }
        }
        if (response.hovered() && inside(response.hover_pos())) || response.has_focus() {
            hovered = Some(target.id.to_owned());
        }
    }
    (hovered, dragged)
}

/// A drag on a target edits its axes' parameters as one gesture; the arrow keys step them
/// while it has the keyboard focus.
fn drag(
    ui: &Ui,
    out: &mut Vec<Action>,
    card: &Card,
    response: &egui::Response,
    axes: &[Option<(Axis, &Param)>; 2],
    map: Affine,
    inside: impl Fn(Option<Pos2>) -> bool,
) {
    let start = response.id.with("start");
    let position =
        |entry: &Option<(Axis, &Param)>| entry.map_or(0.0, |(_, p)| p.info.to_normalized(p.value));
    if response.drag_started() && inside(ui.input(|input| input.pointer.press_origin())) {
        let origin = [position(&axes[0]), position(&axes[1])];
        ui.data_mut(|data| data.insert_temp(start, origin));
    }
    let origin = ui.data(|data| data.get_temp::<[f64; 2]>(start));
    let mut changes: Vec<(&Param, f64)> = Vec::new();
    if let Some(origin) = origin
        && response.dragged()
    {
        let moved = map.units(response.total_drag_delta().unwrap_or_default());
        for (k, entry) in axes.iter().enumerate() {
            if let Some((axis, p)) = entry {
                let position = origin[k] + f64::from(axis.per_unit) * f64::from(moved[k]);
                changes.push((p, p.info.to_plain(position.clamp(0.0, 1.0))));
            }
        }
    }
    if response.has_focus() {
        let keys = [
            (0, Key::ArrowRight, 1.0),
            (0, Key::ArrowLeft, -1.0),
            (1, Key::ArrowDown, 1.0),
            (1, Key::ArrowUp, -1.0),
        ];
        for (k, key, sign) in keys {
            if let Some((axis, p)) = axes[k]
                && ui.input_mut(|input| input.consume_key(Modifiers::NONE, key))
            {
                let step = KEY_STEP * sign * f64::from(axis.per_unit.signum());
                changes.push((p, p.info.to_plain(position(&axes[k]) + step)));
            }
        }
    }
    let Some((_, first)) = axes.iter().flatten().next() else {
        return;
    };
    // The parameters that move, and the one that moved furthest since the press: the inspector
    // and the status line follow that one, a canvas shows all of them as edited.
    let moving: Vec<(&Param, f64)> = changes
        .iter()
        .filter(|(p, plain)| p.snap(*plain) != p.value)
        .map(|&(p, plain)| (p, plain))
        .collect();
    let primary_slot = response.id.with("primary");
    if let Some(origin) = origin {
        let travel = |p: &Param, plain: f64| {
            let k = axes
                .iter()
                .position(|entry| entry.is_some_and(|(_, a)| a.wire == p.wire));
            k.map_or(0.0, |k| (p.info.to_normalized(plain) - origin[k]).abs())
        };
        if let Some(&(p, _)) = changes
            .iter()
            .max_by(|(a, x), (b, y)| travel(a, *x).total_cmp(&travel(b, *y)))
            .filter(|(p, plain)| travel(p, *plain) > 0.0)
        {
            ui.data_mut(|data| data.insert_temp(primary_slot, p.wire));
        }
    } else if let Some(&(p, _)) = moving.first() {
        // A key step: the parameter it moved.
        ui.data_mut(|data| data.insert_temp(primary_slot, p.wire));
    }
    let primary = ui
        .data(|data| data.get_temp::<u32>(primary_slot))
        .and_then(|wire| axes.iter().flatten().find(|(_, p)| p.wire == wire))
        .map_or(*first, |(_, p)| *p);
    let changed = !moving.is_empty();
    let wires: Vec<u32> = moving.iter().map(|(p, _)| p.wire).collect();
    gesture_actions(
        response,
        changed,
        || cells::begin_param(card, first.wire),
        out,
        |out| {
            for (p, plain) in changes {
                cells::set(out, card, p, plain);
            }
        },
    );
    if origin.is_some() && (response.dragged() || response.drag_stopped()) {
        out.push(cells::touch_action(card, primary, response.dragged()));
    } else if changed {
        out.push(cells::touch_action(card, primary, false));
    }
    if changed {
        cells::mark_editing(ui.ctx(), card, &wires);
    }
    if response.drag_stopped() {
        ui.data_mut(|data| {
            data.remove::<[f64; 2]>(start);
            data.remove::<u32>(primary_slot);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use komponist_plugin_api::device_canvas::Condition;

    #[test]
    fn panel_state_answers_conditions() {
        let state = State {
            selected: [("part".to_owned(), 1)].into(),
            hovered: Some("pickup".into()),
            dragged: None,
            editing: vec![2, 4],
        };
        let shown = Condition::All(vec![
            Condition::Selected {
                selector: "part".into(),
                option: 1,
            },
            Condition::Hovered {
                target: "pickup".into(),
            },
            Condition::Editing { param_id: 4 },
            Condition::Not(Box::new(Condition::Dragged {
                target: "pickup".into(),
            })),
        ]);
        assert!(shown.holds(&state));
        assert!(
            !Condition::Selected {
                selector: "model".into(),
                option: 0
            }
            .holds(&state)
        );
    }

    #[test]
    fn every_type_style_has_a_token() {
        for style in [
            TextStyle::Label,
            TextStyle::Ui,
            TextStyle::Small,
            TextStyle::ValueXs,
            TextStyle::ValueXxs,
            TextStyle::GraphTitle,
        ] {
            assert!(type_style(style).size > 0.0);
        }
    }
}
