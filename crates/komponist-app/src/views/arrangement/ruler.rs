//! Loop editing in the loop strip along the top of the ruler and playhead seeking below it (loop
//! proposal, variant L1, internal notes).
//!
//! In the strip, only dragging the band's ends changes the loop; a drag that leaves the bar it
//! started in sets a new one, and a press that does neither (a click, also on an end, or a small
//! jitter) positions the playhead like a press below the strip. The band's middle does not move
//! the loop.

use egui::{CursorIcon, Id, Rect, Role, Sense, Ui, WidgetInfo, pos2};
use komponist_engine::TransportState;
use komponist_model::format::fmt_pos;
use komponist_model::time::MAX_DOC_TICK;
use komponist_model::{Meter, Project, Tick, TickRange};
use komponist_tokens::color;
use komponist_tokens::egui_support::color32;
use komponist_ui::px;
use komponist_ui::timeline::{RulerKind, RulerModel, paint_ruler, ruler_access};
use komponist_ui::widgets::metrics::timeline::RULER_LOOP_STRIP;

use super::geometry::Geometry;
use super::{Arrangement, Drag};
use crate::actions::{Action, EditAction, TransportAction};
use crate::views::ViewCtx;

/// The playhead tick for a press at fractional tick `t`: on the nearest beat (prototype: quarter
/// of a bar), with `free` (Shift) on the tick; never before 0.
pub fn playhead_at(t: f64, beat: i64, free: bool) -> Tick {
    let t = t.max(0.0);
    if free {
        Tick(t.round() as i64)
    } else {
        Tick((t / beat as f64).round() as i64 * beat)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum LoopAnchor {
    New { bar: i64 },
    Start,
    End,
}

/// Holds a ruler edit out of the document until it is released.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct LoopDrag {
    original: TickRange,
    anchor: LoopAnchor,
    pointer_start: f64,
    preview: Option<TickRange>,
    /// Where the playhead goes if the press ends without setting a new loop.
    seek: Tick,
}

/// Whether `pos` is within grab distance of one of the band's ends.
fn on_edge(g: &Geometry, range: TickRange, x: f32) -> bool {
    [range.start, range.end]
        .iter()
        .any(|t| (g.axis.x(*t) - x).abs() <= super::metrics::LOOP_EDGE_GRAB)
}

impl LoopDrag {
    fn new(g: &Geometry, range: TickRange, pos: egui::Pos2, bar: i64, seek: Tick) -> Self {
        let start = (g.axis.x(range.start) - pos.x).abs();
        let end = (g.axis.x(range.end) - pos.x).abs();
        let pointer_start = g.tick_at(pos.x);
        let anchor = if start <= super::metrics::LOOP_EDGE_GRAB && start <= end {
            LoopAnchor::Start
        } else if end <= super::metrics::LOOP_EDGE_GRAB {
            LoopAnchor::End
        } else {
            let last_full_bar = MAX_DOC_TICK.0.div_euclid(bar) * bar - bar;
            LoopAnchor::New {
                bar: ((pointer_start.max(0.0) as i64).div_euclid(bar) * bar).min(last_full_bar),
            }
        };
        Self {
            original: range,
            anchor,
            pointer_start,
            preview: None,
            seek,
        }
    }

    /// Whether the drag shows a loop edit (an end grabbed, or a new range under way).
    fn edits(&self) -> bool {
        !matches!(self.anchor, LoopAnchor::New { .. }) || self.preview.is_some()
    }

    fn update(&mut self, current: f64, bar: i64) {
        let snap = |value: f64| {
            let value = value.clamp(0.0, MAX_DOC_TICK.0 as f64);
            (value / bar as f64).round() as i64 * bar
        };
        let maximum = MAX_DOC_TICK.0.div_euclid(bar) * bar;
        let delta = current - self.pointer_start;
        let (start, end) = match self.anchor {
            // Within the bar of the press it is still a click that positions the playhead.
            LoopAnchor::New { bar: anchor }
                if self.preview.is_none()
                    && (current.max(0.0) as i64).div_euclid(bar) * bar == anchor =>
            {
                return;
            }
            LoopAnchor::New { bar: anchor } => {
                let edge = snap(current).min(maximum);
                (anchor.min(edge), (anchor + bar).max(edge))
            }
            LoopAnchor::Start => {
                let end = self.original.end.0;
                let maximum = (end - 1).div_euclid(bar) * bar;
                (snap(self.original.start.0 as f64 + delta).min(maximum), end)
            }
            LoopAnchor::End => {
                let start = self.original.start.0;
                let minimum = ((start.div_euclid(bar) + 1) * bar).min(MAX_DOC_TICK.0);
                (
                    start,
                    snap(self.original.end.0 as f64 + delta).clamp(minimum, MAX_DOC_TICK.0),
                )
            }
        };
        self.preview = Some(TickRange::new(Tick(start), Tick(end)));
    }

    /// What the release does: a loop edit, or a playhead position for a press that never became
    /// a loop drag (a click, also on an end of the band, or a press that stayed in its bar).
    pub(super) fn finish(self) -> Option<Action> {
        if self.preview.is_none() {
            return Some(Action::Transport(TransportAction::Locate(self.seek)));
        }
        self.edit().map(Action::Edit)
    }

    fn edit(self) -> Option<EditAction> {
        self.preview
            .filter(|range| *range != self.original)
            .map(|range| EditAction::SetArrangementLoopRange {
                range,
                edge: !matches!(self.anchor, LoopAnchor::New { .. }),
            })
    }
}

/// The accessible name describes both boundaries, including precise positions for non-bar-aligned
/// ranges set by other transport callers.
fn loop_name(lang: komponist_i18n::Lang, range: TickRange, meter: Meter) -> String {
    let bar = meter.ticks_per_bar();
    let span = if range.start.0 % bar == 0 && range.end.0 % bar == 0 {
        lang.a11y_bars(range.start.0 / bar + 1, range.end.0 / bar + 1)
    } else {
        format!(
            "{}–{}",
            fmt_pos(range.start, meter),
            fmt_pos(range.end, meter)
        )
    };
    lang.a11y_loop_range(span)
}

impl Arrangement {
    pub(super) fn shown_loop(&self, project: &Project) -> TickRange {
        match &self.drag {
            Some(Drag::LoopRange(drag)) => drag.preview.unwrap_or(project.loop_range),
            _ => project.loop_range,
        }
    }

    /// Paints the ruler row and handles presses and drags on the ruler.
    pub(super) fn ruler(
        &mut self,
        ui: &mut Ui,
        ctx: &mut ViewCtx<'_>,
        project: &Project,
        g: &Geometry,
    ) {
        let mut upper = g.ruler;
        upper.max.x = super::toolbar::zoom_rect(g.ruler).left();
        upper.max.y = (g.ruler.top() + RULER_LOOP_STRIP).min(g.ruler.bottom());
        let mut lower = upper;
        lower.min.y = upper.max.y;
        lower.max.y = g.ruler.bottom();

        let loop_response = ui.interact(
            upper,
            Id::unique("komponist_arrangement_loop_range"),
            Sense::click_and_drag(),
        );
        let seek_response = ui.interact(
            lower,
            Id::unique("komponist_arrangement_ruler"),
            Sense::click_and_drag(),
        );
        let (pressed, down, pos, shift) = ui.input(|input| {
            (
                input.pointer.primary_pressed(),
                input.pointer.primary_down(),
                input.pointer.interact_pos(),
                input.modifiers.shift,
            )
        });
        let meter = project.meter;
        let bar = meter.ticks_per_bar();
        let on_band_edge =
            loop_response.hovered() && pos.is_some_and(|pos| on_edge(g, project.loop_range, pos.x));
        if on_band_edge || matches!(&self.drag, Some(Drag::LoopRange(drag)) if drag.edits()) {
            ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
        }
        if let Some(pos) = pos {
            if pressed {
                if loop_response.is_pointer_button_down_on() || loop_response.clicked() {
                    let seek = playhead_at(g.tick_at(pos.x), meter.ticks_per_beat(), shift);
                    self.drag = Some(Drag::LoopRange(LoopDrag::new(
                        g,
                        project.loop_range,
                        pos,
                        bar,
                        seek,
                    )));
                } else if seek_response.is_pointer_button_down_on() || seek_response.clicked() {
                    self.drag = Some(Drag::Playhead { last: None });
                }
            }
            match &mut self.drag {
                Some(Drag::LoopRange(drag))
                    if loop_response.dragged() || loop_response.drag_stopped() =>
                {
                    drag.update(g.tick_at(pos.x), bar);
                }
                Some(Drag::Playhead { last }) => {
                    let at = playhead_at(g.tick_at(pos.x), meter.ticks_per_beat(), shift);
                    // Repeated seek commands would restart playback while the pointer is held.
                    if *last != Some(at) {
                        *last = Some(at);
                        ctx.send(Action::Transport(TransportAction::Locate(at)));
                    }
                    if !down {
                        self.drag = None;
                    }
                }
                _ => {}
            }
        }

        let range = self.shown_loop(project);
        let model = RulerModel {
            axis: g.axis,
            meter,
            kind: RulerKind::Arrangement {
                loop_range: Some(range),
                loop_on: project.loop_on,
            },
            playhead: Some(ctx.engine.playhead()).filter(|t| *t >= Tick::ZERO),
            recording: matches!(
                ctx.engine.telemetry().transport(),
                TransportState::Recording | TransportState::CountIn
            ),
        };
        let painter = ui.painter();
        paint_ruler(painter, g.ruler, &model);
        px::hline(
            painter,
            g.body.x_range(),
            g.ruler.bottom() - px::line_width(ui.pixels_per_point()),
            color32(color::SURFACE_0),
        );
        let lang = ctx.lang;
        seek_response.widget_info(|| ruler_access(lang, &model).widget_info());
        let shown = Rect::from_min_max(
            pos2(g.axis.x(range.start), upper.top()),
            pos2(g.axis.x(range.end), upper.bottom()),
        )
        .intersect(upper)
        .intersect(ui.clip_rect());
        if shown.is_positive() {
            let name = loop_name(lang, range, meter);
            loop_response.widget_info(|| WidgetInfo::labeled(Role::Slider, true, &name));
            ui.ctx().accesskit_node_builder(loop_response.id, |node| {
                node.set_bounds(egui::accesskit::Rect {
                    x0: shown.min.x.into(),
                    y0: shown.min.y.into(),
                    x1: shown.max.x.into(),
                    y1: shown.max.y.into(),
                });
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn playhead_snaps_to_beats() {
        assert_eq!(playhead_at(1000.0, 960, false), Tick(960));
        assert_eq!(playhead_at(1500.0, 960, false), Tick(1920));
        assert_eq!(playhead_at(1500.4, 960, true), Tick(1500));
        assert_eq!(playhead_at(-50.0, 960, false), Tick(0));
    }

    #[test]
    fn playhead_drag_seeks_once_per_target_tick() {
        use egui::{Event, Modifiers, PointerButton, RawInput, Rect, pos2, vec2};
        use std::sync::Arc;

        let mut app = crate::App::headless(Project::new("Ruler"));
        let mut arrangement = Arrangement::new();
        let project = Arc::clone(app.project());
        let context = egui::Context::default();
        komponist_ui::install(&context);
        let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(900.0, 500.0));
        let geometry = Geometry::new(screen, &project, &app.ui.arrangement);
        let beat = project.meter.ticks_per_beat();
        let position = |tick| pos2(geometry.axis.x(tick), geometry.ruler.bottom() - 4.0);
        let from = position(Tick(4 * beat));
        let to = position(Tick(5 * beat));
        let button = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        let locate = |tick| Action::Transport(TransportAction::Locate(tick));
        let mut frame = |events| {
            let mut actions = Vec::new();
            let mut output = context.run_ui(
                RawInput {
                    screen_rect: Some(screen),
                    events,
                    ..Default::default()
                },
                |ui| {
                    let mut ctx = ViewCtx::new(
                        &project,
                        &mut app.ui,
                        app.session.engine(),
                        &mut app.meters,
                        &app.keymap,
                        &mut actions,
                    );
                    arrangement.ruler(ui, &mut ctx, &project, &geometry);
                },
            );
            output.textures_delta.clear();
            actions
        };

        assert!(frame(vec![Event::PointerMoved(from)]).is_empty());
        assert_eq!(frame(vec![button(from, true)]), [locate(Tick(4 * beat))]);
        assert!(frame(vec![]).is_empty(), "holding must not seek again");
        assert!(frame(vec![Event::PointerMoved(from + vec2(2.0, 0.0))]).is_empty());
        assert_eq!(
            frame(vec![Event::PointerMoved(to)]),
            [locate(Tick(5 * beat))]
        );
        assert!(frame(vec![button(to, false)]).is_empty());
        assert_eq!(frame(vec![button(to, true)]), [locate(Tick(5 * beat))]);
    }
}
