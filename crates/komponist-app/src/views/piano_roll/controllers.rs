//! Controller lanes in the lower piano-roll area, with the same gesture history as notes.

use std::collections::{BTreeMap, BTreeSet};

use egui::accesskit::Role;
use egui::{
    CursorIcon, Key, Painter, Pos2, Rect, Response, Sense, Stroke, Ui, WidgetInfo, pos2, vec2,
};
use komponist_i18n::Lang;
use komponist_model::format::fmt_bar_pos;
use komponist_model::{ClipId, ControllerKind, ControllerLane, Tick};
use komponist_tokens::egui_support::color32;
use komponist_tokens::{color, space};
use komponist_ui::widgets;
use komponist_ui::widgets::context_menu::{ContextMenu, Entry};

use super::{canvas::Frame, metrics};
use crate::actions::{Action, EditAction};
use crate::views::ViewCtx;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum Tool {
    #[default]
    Select,
    Pencil,
    Line,
}

#[derive(Clone, Copy)]
enum Choice {
    Lane(Option<ControllerKind>),
    Tool(Tool),
    Carry,
}

#[derive(Default)]
pub(super) struct Editor {
    tool: Tool,
    key: Option<(ClipId, usize, ControllerKind)>,
    selected: BTreeSet<Tick>,
    drag: Option<Drag>,
    cancelled: bool,
}

struct Drag {
    anchor: Pos2,
    origin: (Tick, u16),
    source: Vec<ControllerLane>,
    tool: Tool,
    // Pending freehand points or the original selection for a move.
    drawn: BTreeMap<Tick, u16>,
    selected: BTreeSet<Tick>,
    last: Option<(Tick, u16)>,
}

pub(super) fn name(
    lang: Lang,
    announced: &[(ControllerKind, String)],
    kind: ControllerKind,
) -> String {
    if let Some((_, label)) = announced.iter().find(|(controller, _)| *controller == kind) {
        return label.clone();
    }
    match kind {
        ControllerKind::Cc(number) => lang.piano_roll_cc(number),
        ControllerKind::PitchBend => lang.piano_roll_pitch_bend().into(),
        ControllerKind::ChannelPressure => lang.piano_roll_channel_pressure().into(),
    }
}

impl Editor {
    pub(super) fn menu(&mut self, ui: &mut Ui, ctx: &mut ViewCtx<'_>, f: &Frame<'_>, label: Rect) {
        let lang = ctx.lang;
        let lane = f.controller;
        let response = ui
            .interact(
                label,
                ui.scope_id().with("piano-roll-lane-menu"),
                Sense::click(),
            )
            .on_hover_cursor(CursorIcon::PointingHand);
        let access = match lane {
            Some(kind) => name(lang, f.announced, kind),
            None => lang.piano_roll_velocity().into(),
        };
        let open = ContextMenu::<Choice>::is_open(ui.ctx(), response.id);
        let clicked = response.clicked();
        response.widget_info(|| WidgetInfo::labeled(Role::Button, true, &access));
        widgets::accesskit(&response, |node| {
            node.set_has_popup(egui::accesskit::HasPopup::Menu);
            node.set_expanded(open ^ clicked);
        });
        komponist_ui::widgets::tooltip::Tip::new(lang.piano_roll_lane_menu())
            .detail(&access)
            .attach(&response);
        if lane.is_some() || response.hovered() || open {
            let side = space::SPACE_1_5;
            let at = pos2(
                label.right() - space::SPACE_2,
                if lane.is_some() {
                    label.bottom() - space::SPACE_1 - side / 2.0
                } else {
                    label.top() + space::SPACE_2 + side / 2.0
                },
            );
            komponist_ui::icons::paint_in(
                ui,
                Rect::from_center_size(at, vec2(side, side)),
                komponist_tokens::Icon::ChevronDown,
                color32(color::TEXT_2),
            );
        }
        if !open && !clicked {
            return;
        }

        let mut seen = std::collections::HashSet::new();
        let recorded: Vec<_> = f
            .controllers
            .iter()
            .map(|lane| (lane.kind, name(lang, f.announced, lane.kind)))
            .collect();
        let mut entries = vec![
            Entry::action(lang.piano_roll_velocity(), Choice::Lane(None)).checked(lane.is_none()),
        ];
        for (kind, label) in &recorded {
            seen.insert(*kind);
            entries
                .push(Entry::action(label, Choice::Lane(Some(*kind))).checked(lane == Some(*kind)));
        }
        for (kind, label) in f.announced {
            if seen.insert(*kind) {
                entries.push(
                    Entry::action(label, Choice::Lane(Some(*kind))).checked(lane == Some(*kind)),
                );
            }
        }
        let other: Vec<_> = [ControllerKind::PitchBend, ControllerKind::ChannelPressure]
            .into_iter()
            .filter(|kind| seen.insert(*kind))
            .map(|kind| (kind, name(lang, f.announced, kind)))
            .collect();
        for (kind, label) in &other {
            entries
                .push(Entry::action(label, Choice::Lane(Some(*kind))).checked(lane == Some(*kind)));
        }
        let cc_names: Vec<_> = (0..128)
            .filter(|number| !seen.contains(&ControllerKind::Cc(*number)))
            .map(|number| (number, name(lang, f.announced, ControllerKind::Cc(number))))
            .collect();
        let ccs: Vec<_> = cc_names
            .iter()
            .map(|(number, label)| {
                let kind = ControllerKind::Cc(*number);
                Entry::action(label, Choice::Lane(Some(kind))).checked(lane == Some(kind))
            })
            .collect();
        entries.push(Entry::scrollable_submenu(lang.piano_roll_all_cc(), &ccs));
        entries.push(Entry::separator());
        if lane.is_some() {
            for (tool, label) in [
                (Tool::Select, lang.piano_roll_controller_select()),
                (Tool::Pencil, lang.piano_roll_controller_pencil()),
                (Tool::Line, lang.piano_roll_controller_line()),
            ] {
                entries.push(Entry::action(label, Choice::Tool(tool)).checked(self.tool == tool));
            }
        }
        entries.push(
            Entry::action(lang.piano_roll_move_with_notes(), Choice::Carry)
                .checked(ctx.ui.piano_roll.move_controllers_with_notes),
        );
        match ContextMenu::new(lang.piano_roll_lane_menu(), &entries)
            .scrollable()
            .show_below(&response)
        {
            Some(Choice::Lane(lane)) => ctx.ui.piano_roll.controller_lane = lane,
            Some(Choice::Tool(tool)) => self.tool = tool,
            Some(Choice::Carry) => ctx.ui.piano_roll.move_controllers_with_notes ^= true,
            None => {}
        }
    }

    pub(super) fn deactivate(&mut self, ctx: &mut ViewCtx<'_>) {
        if self.drag.take().is_some_and(|drag| drag.last.is_some()) {
            ctx.send(Action::Edit(EditAction::CancelGesture));
        }
        self.key = None;
        self.selected.clear();
    }

    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        ctx: &mut ViewCtx<'_>,
        f: &Frame<'_>,
        response: &Response,
        kind: ControllerKind,
    ) {
        let key = (f.clip.id, f.take_index, kind);
        if self.key != Some(key) {
            self.deactivate(ctx);
            self.key = Some(key);
        }
        let lane = f.controllers.iter().find(|lane| lane.kind == kind);
        if !f.live {
            self.pointer(ui, ctx, f, response, kind, lane);
            let cursor = match self.tool {
                Tool::Select if self.drag.is_some() => Some(CursorIcon::Grabbing),
                Tool::Select => response
                    .hover_pos()
                    .and_then(|at| hit(f, response.rect, lane?, at))
                    .map(|_| CursorIcon::Grab),
                _ if response.hovered() || self.drag.is_some() => Some(CursorIcon::Crosshair),
                _ => None,
            };
            if let Some(cursor) = cursor {
                ui.set_cursor_icon(cursor);
            }
        }
        if let Some(lane) = lane {
            self.paint(ui, ctx.lang, f, response.rect, lane);
        }
    }

    fn pointer(
        &mut self,
        ui: &Ui,
        ctx: &mut ViewCtx<'_>,
        f: &Frame<'_>,
        response: &Response,
        kind: ControllerKind,
        lane: Option<&ControllerLane>,
    ) {
        let down = ui.input(|input| input.pointer.primary_down());
        if self.cancelled {
            self.cancelled = down;
            return;
        }
        if ui.input(|input| {
            input.raw.events.iter().any(|event| {
                matches!(
                    event,
                    egui::Event::Key {
                        key: Key::Escape,
                        pressed: true,
                        ..
                    }
                )
            })
        }) {
            if let Some(drag) = self.drag.take() {
                self.selected = drag.selected;
                if drag.last.is_some() {
                    ctx.send(Action::Edit(EditAction::CancelGesture));
                }
                self.cancelled = down;
            } else {
                self.selected.clear();
            }
            return;
        }
        if self.drag.is_none()
            && (response.is_pointer_button_down_on() || response.clicked())
            && let Some(at) = ui
                .input(|input| input.pointer.press_origin())
                .or(response.interact_pointer_pos())
        {
            response.request_focus();
            if self.tool == Tool::Select {
                let hit = lane.and_then(|lane| hit(f, response.rect, lane, at));
                let shift = ui.input(|input| input.modifiers.shift);
                match (shift, hit) {
                    (true, Some(tick)) if self.selected.contains(&tick) => {
                        self.selected.remove(&tick);
                        self.cancelled = down;
                        return;
                    }
                    (_, Some(tick)) => {
                        if !shift && !self.selected.contains(&tick) {
                            self.selected.clear();
                        }
                        self.selected.insert(tick);
                    }
                    (false, None) => self.selected.clear(),
                    (true, None) => {}
                }
                if hit.is_none() {
                    return;
                }
            }
            let origin = position(f, response.rect, at);
            self.drag = Some(Drag {
                anchor: at,
                origin,
                source: f.controllers.to_vec(),
                tool: self.tool,
                drawn: BTreeMap::new(),
                selected: self.selected.clone(),
                last: None,
            });
        }
        let Some(drag) = &mut self.drag else { return };
        if let Some(at) = ui
            .input(|input| input.pointer.latest_pos())
            .or(response.interact_pointer_pos())
        {
            let mut point = position(f, response.rect, at);
            if drag.tool == Tool::Select {
                let dx = f64::from(at.x - drag.anchor.x) / f64::from(f.geo.axis.px_per_tick);
                let snap = (f.snap && !ui.input(|input| input.modifiers.shift)).then_some(f.grid);
                point.0 = drag.origin.0 + super::edit::move_delta(dx, snap);
            }
            if drag.last != Some(point)
                && (drag.tool != Tool::Select || point != drag.origin || drag.last.is_some())
            {
                if drag.last.is_none() {
                    ctx.send(Action::Edit(EditAction::BeginGesture {
                        label: "undo-controller-points".into(),
                    }));
                }
                let length = super::edit::content_length(f.clip);
                let mut lanes = drag.source.clone();
                let index = lanes
                    .iter()
                    .position(|lane| lane.kind == kind)
                    .unwrap_or(lanes.len());
                if index == lanes.len() {
                    lanes.push(ControllerLane {
                        kind,
                        high_resolution: false,
                        linear: drag.tool == Tool::Line,
                        initial: None,
                        points: Vec::new(),
                    });
                }
                let lane = &mut lanes[index];
                let points = &mut lane.points;
                let normalized = |value| {
                    if kind == ControllerKind::PitchBend || lane.high_resolution {
                        value
                    } else {
                        value & 0x3f80
                    }
                };
                match drag.tool {
                    Tool::Pencil => {
                        drag.drawn.insert(point.0, normalized(point.1));
                        let mut result: BTreeMap<_, _> = points.iter().copied().collect();
                        result.extend(drag.drawn.iter().map(|(&tick, &value)| (tick, value)));
                        *points = result.into_iter().collect();
                    }
                    Tool::Line => {
                        let mut endpoints = [drag.origin, point];
                        endpoints.sort_by_key(|&(tick, _)| tick);
                        let [(from, first), (to, last)] = endpoints;
                        let mut result: BTreeMap<_, _> = points
                            .iter()
                            .copied()
                            .filter(|&(tick, _)| !(from..=to).contains(&tick))
                            .collect();
                        if !lane.linear && from < to {
                            // Bake a line into the hold lane without changing the existing
                            // interpolation outside the edited interval.
                            let curve = ControllerLane {
                                kind,
                                high_resolution: lane.high_resolution,
                                linear: true,
                                initial: None,
                                points: vec![(from, normalized(first)), (to, normalized(last))],
                            };
                            let _: Result<(), ()> =
                                curve.for_each_change(from, to + Tick(1), |tick, value| {
                                    result.insert(tick, value);
                                    Ok(())
                                });
                        } else {
                            result.insert(from, normalized(first));
                            result.insert(to, normalized(last));
                        }
                        *points = result.into_iter().collect();
                    }
                    Tool::Select => {
                        let offset = point.0 - drag.origin.0;
                        let value_offset = i32::from(point.1) - i32::from(drag.origin.1);
                        let moving: Vec<_> = points
                            .iter()
                            .filter(|(tick, _)| drag.selected.contains(tick))
                            .copied()
                            .collect();
                        let mut result: BTreeMap<_, _> = points
                            .iter()
                            .filter(|(tick, _)| !drag.selected.contains(tick))
                            .copied()
                            .collect();
                        if let (Some(first), Some(last)) = (moving.first(), moving.last()) {
                            let latest = (length - Tick(1)).max(last.0);
                            let offset = offset.clamp(-first.0, latest - last.0);
                            self.selected.clear();
                            for (tick, value) in moving {
                                let tick = tick + offset;
                                let value = (i32::from(value) + value_offset)
                                    .clamp(0, i32::from(ControllerLane::MAX_VALUE))
                                    as u16;
                                result.insert(tick, normalized(value));
                                self.selected.insert(tick);
                            }
                        }
                        *points = result.into_iter().collect();
                    }
                }
                drag.last = Some(point);
                ctx.send(Action::Edit(EditAction::SetControllerLanes {
                    clip: f.clip.id,
                    lanes,
                }));
            }
        }
        if !down {
            if drag.last.is_some() {
                ctx.send(Action::Edit(EditAction::EndGesture));
            }
            self.drag = None;
        }
    }

    fn paint(&self, ui: &mut Ui, lang: Lang, f: &Frame<'_>, rect: Rect, lane: &ControllerLane) {
        let painter: Painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
        let radius = space::SPACE_1;
        let stroke = Stroke::new(1.0 / painter.pixels_per_point(), color32(f.palette.ink));
        let (from, to) = f.geo.visible_local_ticks();
        let from_index = lane.points.partition_point(|&(tick, _)| tick < from);
        let to_index = lane.points.partition_point(|&(tick, _)| tick <= to);
        let mut previous = lane
            .value_at(from)
            .filter(|_| {
                lane.points
                    .get(from_index)
                    .is_none_or(|(tick, _)| *tick != from)
            })
            .map(|value| draw_point(f, rect, from, value));
        for &(tick, value) in &lane.points[from_index..to_index] {
            let at = draw_point(f, rect, tick, value);
            if let Some(last) = previous {
                draw_segment(&painter, stroke, lane.linear, last, at);
            }
            previous = Some(at);
            let selected = self.selected.contains(&tick);
            painter.circle_filled(
                at,
                radius,
                color32(if selected {
                    color::TEXT_1
                } else {
                    f.palette.ink
                }),
            );
        }
        if let Some(last) = previous {
            let end = to.min(super::edit::content_length(f.clip));
            if let Some(value) = lane.value_at(end) {
                draw_segment(
                    &painter,
                    stroke,
                    lane.linear,
                    last,
                    draw_point(f, rect, end, value),
                );
            }
        }
        let lane_name = name(lang, f.announced, lane.kind);
        for &(tick, value) in lane.points[from_index..to_index]
            .iter()
            .take(metrics::MAX_NOTE_NODES)
        {
            let at = draw_point(f, rect, tick, value);
            let hit_rect =
                Rect::from_center_size(at, vec2(radius * 2.0, radius * 2.0)).intersect(rect);
            let node = ui.interact(
                hit_rect,
                ui.scope_id().with(("controller-point", tick.0)),
                Sense::hover(),
            );
            let text = lang.piano_roll_controller_point(
                &lane_name,
                fmt_bar_pos(f.clip.start + tick, f.meter),
                value,
            );
            node.widget_info(|| WidgetInfo::labeled(Role::ListItem, true, &text));
            widgets::accesskit(&node, |node| {
                node.set_selected(self.selected.contains(&tick))
            });
        }
    }
}

fn draw_segment(painter: &Painter, stroke: Stroke, linear: bool, a: Pos2, b: Pos2) {
    if linear {
        painter.line_segment([a, b], stroke);
    } else {
        let corner = pos2(b.x, a.y);
        painter.line_segment([a, corner], stroke);
        painter.line_segment([corner, b], stroke);
    }
}

fn draw_point(f: &Frame<'_>, rect: Rect, tick: Tick, value: u16) -> Pos2 {
    let fraction = f32::from(value) / f32::from(ControllerLane::MAX_VALUE);
    pos2(
        f.geo.x_of_local(tick),
        rect.bottom() - space::SPACE_1 - fraction * metrics::velocity_scale(rect.height()),
    )
}

fn position(f: &Frame<'_>, rect: Rect, at: Pos2) -> (Tick, u16) {
    let tick = super::edit::new_note_start(f.geo.tick_at(at.x), f.clip.start, f.grid, f.snap);
    let last = (super::edit::content_length(f.clip) - Tick(1)).max(Tick::ZERO);
    let fraction = ((rect.bottom() - space::SPACE_1 - at.y)
        / metrics::velocity_scale(rect.height()))
    .clamp(0.0, 1.0);
    (
        tick.clamp(Tick::ZERO, last),
        (fraction * f32::from(ControllerLane::MAX_VALUE)).round() as u16,
    )
}

fn hit(f: &Frame<'_>, rect: Rect, lane: &ControllerLane, at: Pos2) -> Option<Tick> {
    let radius = space::SPACE_2;
    let low = f.geo.local_tick_at(at.x - radius);
    let high = f.geo.local_tick_at(at.x + radius);
    let first = lane
        .points
        .partition_point(|&(tick, _)| (tick.0 as f64) < low);
    lane.points[first..]
        .iter()
        .take_while(|(tick, _)| tick.0 as f64 <= high)
        .map(|&(tick, value)| (tick, draw_point(f, rect, tick, value).distance_sq(at)))
        .filter(|&(_, distance)| distance <= radius * radius)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(tick, _)| tick)
}
