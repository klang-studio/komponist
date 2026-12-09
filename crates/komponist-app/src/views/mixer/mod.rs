//! The compact dock mixer and the fullscreen centre mixer share strip geometry and selection.

mod groups;
pub mod metrics;
pub mod model;
mod strip;

use std::sync::Arc;

use egui::{Rangef, Rect, Ui, pos2};
use komponist_model::TrackId;
use komponist_model::edits::ExclusiveFlag;
use komponist_tokens::color;
use komponist_tokens::egui_support::color32;
use komponist_ui::px;
use komponist_ui::widgets::rename_field::RenameState;
use komponist_ui::widgets::toggle::{ToggleEvent, ToggleKind};

use self::metrics::{self as m, STRIP_GAP};
pub(crate) use self::strip::dashed_rect;
use self::strip::toggle_prop;
pub use self::strip::{Rows, SlotDrag};
use crate::actions::{Action, EditAction};
use crate::views::ViewCtx;
use crate::views::late::LateTracker;
use komponist_ui::widgets::fader::{self, FaderSize};

/// A strip's name being edited (double-click on the name, "Umbenennen", F2).
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Rename {
    track: TrackId,
    edit: RenameState,
}

/// Which surface hosts the mixer.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mode {
    Compact,
    Fullscreen,
}

impl Mode {
    fn fader_size(self) -> FaderSize {
        match self {
            Self::Compact => FaderSize::Compact,
            Self::Fullscreen => FaderSize::Normal,
        }
    }
}

/// The mixer view. Its view state is [`crate::ui_state::MixerView`] (scroll).
#[derive(Debug, Default)]
pub struct Mixer {
    /// A press on M S R opened a gesture (ended on release).
    toggle_gesture: bool,
    /// The "zu spät" state of the inserts.
    late: LateTracker,
    /// The selection of the last frame: a track selected elsewhere is scrolled into view.
    last_selection: std::collections::BTreeSet<TrackId>,
    /// The name being edited in place.
    rename: Option<Rename>,
}

impl Mixer {
    /// The view.
    pub fn new() -> Mixer {
        Mixer::default()
    }

    /// Applies a toggle event of `track`'s strip; `spans` are the x ranges of all track strips.
    fn toggle(
        &mut self,
        ctx: &mut ViewCtx<'_>,
        strips: &[model::Strip],
        spans: &[(TrackId, Rangef)],
        track: TrackId,
        kind: ToggleKind,
        event: ToggleEvent,
    ) {
        match event {
            ToggleEvent::Set {
                exclusive: true, ..
            } => {
                let flag = if kind == ToggleKind::Solo {
                    ExclusiveFlag::Solo
                } else {
                    ExclusiveFlag::Arm
                };
                ctx.send(Action::Edit(EditAction::SetExclusive { track, flag }));
            }
            ToggleEvent::Set { value, .. } => {
                if !self.toggle_gesture {
                    ctx.send(Action::Edit(EditAction::BeginGesture {
                        label: "undo-toggle-tracks".to_owned(),
                    }));
                    self.toggle_gesture = true;
                }
                ctx.send(Action::Edit(EditAction::SetTrackProp {
                    tracks: vec![track],
                    prop: toggle_prop(kind, value),
                }));
            }
            ToggleEvent::Sweep { value, from, to } => {
                // "Ziehen über Spuren": every strip the pointer crossed.
                let on = |s: &model::Strip| match kind {
                    ToggleKind::Mute => s.mute,
                    ToggleKind::Solo => s.solo,
                    ToggleKind::Arm => s.arm,
                    ToggleKind::Monitor => false,
                };
                let tracks: Vec<TrackId> = spans
                    .iter()
                    .filter(|(_, span)| strip::crosses(*span, from, to))
                    .filter(|(t, _)| {
                        strips
                            .iter()
                            .find(|s| s.track() == Some(*t))
                            .is_some_and(|s| on(s) != value)
                    })
                    .map(|(t, _)| *t)
                    .collect();
                if !tracks.is_empty() {
                    ctx.send(Action::Edit(EditAction::SetTrackProp {
                        tracks,
                        prop: toggle_prop(kind, value),
                    }));
                }
            }
        }
    }
}

impl Mixer {
    pub(crate) fn show(&mut self, ui: &mut Ui, ctx: &mut ViewCtx<'_>, mode: Mode) {
        let project = Arc::clone(ctx.project);
        let mut strips = model::strips(
            ctx.lang,
            &project,
            &ctx.ui.selection.tracks,
            ctx.engine.host(),
        );
        if let Some(master) = strips.last_mut().filter(|strip| strip.is_master()) {
            master.selected = ctx.ui.selection.master;
        }
        if self
            .rename
            .as_ref()
            .is_some_and(|r| project.track(r.track).is_none())
        {
            self.rename = None;
        }
        // F2 with the mixer in view: the selected track's name goes into the edit mode.
        if let Some(id) = ctx.ui.mixer.rename_request.take()
            && let Some(track) = project.track(id)
        {
            self.rename = Some(Rename {
                track: id,
                edit: RenameState::new(&track.name),
            });
        }
        let now = ui.input(|i| i.time);
        for s in &mut strips {
            for insert in &mut s.inserts {
                let running = insert.state == model::SlotState::Ok;
                insert.late = self
                    .late
                    .state(ctx.engine.host(), insert.device, running, now);
            }
        }
        let live: Vec<_> = strips
            .iter()
            .flat_map(|s| s.inserts.iter().map(|i| i.device))
            .collect();
        self.late.retain(&live);
        let body = ui.max_rect();
        px::fill(ui.painter(), body, 0.0, color32(color::SURFACE_0));
        let Some((master, rest)) = strips.split_last() else {
            return;
        };
        // Only effect buses stand in the pinned band. Groups scroll with the other tracks.
        let bus_from = rest
            .iter()
            .position(model::Strip::is_effect_bus)
            .unwrap_or(rest.len());
        let (tracks, buses) = rest.split_at(bus_from);
        let width_class = crate::layout::SizeClass::for_width(ui.ctx().content_rect().width());
        let strip_width = width_class.mixer_strip_width();
        let groups = groups::Layout::new(ui, &project, tracks, strip_width, ctx.lang);
        let bus_band = if buses.is_empty() {
            0.0
        } else {
            m::BUS_LABEL_BAND
        };
        let strips_top = body.top() + groups.band.max(bus_band);
        let master_rect =
            Rect::from_min_max(pos2(body.right() - m::MASTER_WIDTH, strips_top), body.max);
        let pitch = strip_width + STRIP_GAP;
        let track_left = body.left() + m::SCALE_WIDTH;
        let buses_width = buses.len() as f32 * pitch;
        let bus_right = master_rect.left() - STRIP_GAP;
        let bus_min = if tracks.is_empty() {
            track_left
        } else {
            track_left + strip_width + m::BUS_GAP
        };
        let buses_left =
            (bus_right - (buses_width - STRIP_GAP).max(0.0)).max(bus_min.min(bus_right));
        let area_right = if buses.is_empty() {
            bus_right
        } else {
            buses_left - m::BUS_GAP
        };
        let area = Rect::from_min_max(
            pos2(track_left, strips_top),
            pos2(area_right.max(track_left), body.bottom()),
        );
        let row_layout = Rows::new(master_rect, mode);
        let layout = strip::fader_layout(row_layout.fader, mode);
        fader::paint_scale(ui.painter(), &layout, track_left - m::PAD_X);

        let bus_area =
            Rect::from_min_max(pos2(buses_left, strips_top), pos2(bus_right, body.bottom()));
        let max_scroll = (groups.width - area.width()).max(0.0);
        let max_bus_scroll = (buses_width - STRIP_GAP - bus_area.width()).max(0.0);
        let mut scroll = ctx.ui.mixer.scroll_x.clamp(0.0, max_scroll);
        let mut bus_scroll = ctx.ui.mixer.bus_scroll_x.clamp(0.0, max_bus_scroll);
        if self.last_selection != ctx.ui.selection.tracks {
            // A strip selected in another view comes into view in its own viewport.
            if let Some(index) = tracks.iter().position(|s| s.selected) {
                scroll = model::scroll_to_span(groups.columns[index], area.width(), scroll)
                    .clamp(0.0, max_scroll);
            }
            if let Some(index) = buses.iter().position(|s| s.selected) {
                bus_scroll =
                    model::scroll_to_strip(index, pitch, strip_width, bus_area.width(), bus_scroll)
                        .clamp(0.0, max_bus_scroll);
            }
            self.last_selection.clone_from(&ctx.ui.selection.tracks);
        }
        let offset = area.left() - scroll;
        let mut spans: Vec<_> = tracks
            .iter()
            .zip(&groups.columns)
            .filter_map(|(strip, column)| {
                Some((
                    strip.track()?,
                    Rangef::new(column.min + offset, column.max + offset),
                ))
            })
            .collect();
        spans.extend(buses.iter().enumerate().filter_map(|(index, strip)| {
            let x = buses_left + index as f32 * pitch - bus_scroll;
            Some((strip.track()?, Rangef::new(x, x + strip_width)))
        }));
        groups.show(ui, ctx, area, body.top(), scroll);
        let mut events = Vec::new();
        for (s, (track, span)) in rest.iter().zip(&spans) {
            let clip = if s.is_effect_bus() { bus_area } else { area };
            if span.max <= clip.left() || span.min >= clip.right() {
                continue;
            }
            let rect = Rect::from_x_y_ranges(*span, strips_top..=body.bottom());
            for (kind, event) in strip::show(ui, ctx, s, rect, clip, mode, &mut self.rename) {
                events.push((*track, kind, event));
            }
        }
        strip::show(ui, ctx, master, master_rect, body, mode, &mut self.rename);
        if !buses.is_empty() {
            strip::bus_label(
                ui,
                ctx.lang,
                Rect::from_min_max(
                    pos2(buses_left, body.top()),
                    pos2(master_rect.left(), body.top() + bus_band),
                ),
            );
        }
        for (track, kind, event) in events {
            self.toggle(ctx, rest, &spans, track, kind, event);
        }

        // A wheel scrolls either the tracks or the effect-bus viewport under the pointer.
        ctx.ui.mixer.scroll_x = horizontal_scroll(ui, area, scroll, max_scroll).unwrap_or(scroll);
        ctx.ui.mixer.bus_scroll_x =
            horizontal_scroll(ui, bus_area, bus_scroll, max_bus_scroll).unwrap_or(bus_scroll);
        if self.toggle_gesture && !ui.input(|i| i.pointer.primary_down()) {
            ctx.send(Action::Edit(EditAction::EndGesture));
            self.toggle_gesture = false;
        }
    }
}

fn horizontal_scroll(ui: &mut Ui, area: Rect, current: f32, max: f32) -> Option<f32> {
    if max <= 0.0 || !ui.rect_contains_pointer(area) {
        return None;
    }
    let delta = ui.input(|i| i.smooth_scroll_delta);
    let distance = delta.x + delta.y;
    if distance == 0.0 {
        return None;
    }
    ui.input_mut(|i| i.smooth_scroll_delta = egui::Vec2::ZERO);
    Some((current - distance).clamp(0.0, max))
}
