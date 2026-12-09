//! Where everything of the arrangement lies, and what is under a point: pure rect math over the
//! project and the view state, tested without a frame.
//!
//! The ruler sits above a scrolling track area and fixed bus and master sections.

use std::collections::BTreeSet;

use egui::{Pos2, Rangef, Rect, pos2};
use komponist_model::automation::{AutomationOwner, LaneId, TrackAutomation};
use komponist_model::project::{TRACK_HEIGHT_MAX, TRACK_HEIGHT_MIN};
use komponist_model::{Clip, ClipId, Project, Tick, TrackId, routing};
use komponist_tokens::size;
use komponist_ui::timeline::{TimeAxis, clip_rect};
use komponist_ui::widgets::metrics::timeline as tm;

use super::metrics;
use crate::ui_state::ArrangementView;

/// Displayed height of a track of stored `height` at vertical zoom `v_zoom`, in whole points,
/// within `size.track.min ..= size.track.max`.
pub fn row_height(height: u16, v_zoom: f32) -> f32 {
    (f32::from(height) * v_zoom)
        .round()
        .clamp(f32::from(TRACK_HEIGHT_MIN), f32::from(TRACK_HEIGHT_MAX))
}

/// The stored height for a displayed height `display` at `v_zoom` (height drag), clamped to the
/// model's range.
pub fn stored_height(display: f32, v_zoom: f32) -> u16 {
    let h = (display / v_zoom.max(f32::EPSILON)).round();
    h.clamp(f32::from(TRACK_HEIGHT_MIN), f32::from(TRACK_HEIGHT_MAX)) as u16
}

/// What a row of the arrangement is (wave 9, routing proposal 05-arrangement).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowKind {
    /// A MIDI track (clips; a member of a group when its `depth` is above 0).
    Track,
    /// A group: a bus shown as a folder, with its members behind it.
    Group {
        /// Its members are folded away.
        folded: bool,
    },
    /// An effect bus, in the „Busse“ section below „Neue Spur“.
    EffectBus,
    /// A track inside a folded group: no height, nothing drawn.
    Hidden,
}

/// The rows of `project` in the order of its tracks: height, kind and depth (how many groups the
/// row is inside). Effect buses leave the flow of the tracks and go into the „Busse“ section.
fn plan(project: &Project, v_zoom: f32) -> Vec<(f32, RowKind, u8)> {
    project
        .tracks
        .iter()
        .map(|t| {
            let groups = routing::group_ancestors(project, t.id);
            let depth = groups.len().min(u8::MAX as usize) as u8;
            let hidden = groups
                .iter()
                .any(|g| project.track(*g).is_some_and(|g| g.folded));
            if hidden {
                (0.0, RowKind::Hidden, depth)
            } else if t.is_group() {
                let h = if t.folded {
                    metrics::GROUP_ROW_FOLDED
                } else {
                    metrics::GROUP_ROW
                };
                (h, RowKind::Group { folded: t.folded }, depth)
            } else if t.is_bus() {
                (metrics::BUS_ROW, RowKind::EffectBus, 0)
            } else {
                (row_height(t.height, v_zoom), RowKind::Track, depth)
            }
        })
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct AutomationRow {
    pub owner: AutomationOwner,
    pub lane: LaneId,
    pub y: Rangef,
    pub depth: u8,
    pub pinned: bool,
}

fn place_automation(
    rows: &mut Vec<AutomationRow>,
    owner: AutomationOwner,
    automation: &TrackAutomation,
    y: &mut f32,
    depth: u8,
    hidden: &BTreeSet<LaneId>,
) {
    if !automation.shown {
        return;
    }
    for lane in &automation.lanes {
        if hidden.contains(&lane.id) {
            continue;
        }
        let bottom = *y + f32::from(lane.height);
        rows.push(AutomationRow {
            owner,
            lane: lane.id,
            y: Rangef::new(*y, bottom),
            depth,
            pinned: false,
        });
        *y = bottom;
    }
}

fn automation_height(automation: &TrackAutomation, hidden: &BTreeSet<LaneId>) -> f32 {
    if !automation.shown {
        return 0.0;
    }
    automation
        .lanes
        .iter()
        .filter(|lane| !hidden.contains(&lane.id))
        .map(|lane| f32::from(lane.height))
        .sum()
}

/// One track row on screen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Row {
    /// The track.
    pub track: TrackId,
    /// Top and bottom on screen (the bottom includes the 1 px separator).
    pub y: Rangef,
    /// What the row is.
    pub kind: RowKind,
    /// How many groups the row is inside (0 at the top level): its header is indented that many
    /// times.
    pub depth: u8,
}

impl Row {
    /// Whether the row is drawn at all (a folded group's members are not).
    pub fn shown(&self) -> bool {
        self.kind != RowKind::Hidden
    }

    /// Whether clips can lie on the row: tracks only (a bus holds none).
    pub fn takes_clips(&self) -> bool {
        self.kind == RowKind::Track
    }

    /// Whether the row is part of the flow of tracks (not hidden, not in the „Busse“ section): the
    /// rows a header drag can be inserted between.
    pub fn in_flow(&self) -> bool {
        !matches!(self.kind, RowKind::Hidden | RowKind::EffectBus)
    }
}

/// Which part of a clip a point is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Zone {
    /// Body and head: select, move, open.
    Body,
    /// Audio source start edge.
    Start,
    /// Audio fade-in grip.
    FadeIn,
    /// Audio fade-out grip.
    FadeOut,
    /// Audio gain line or grip.
    Gain,
    /// Right end: drag the length (`ix.clip` "Kante ziehen").
    End,
    /// Top right corner of the head: drag loop repetitions (`ix.clip` "Ecke oben rechts").
    Loop,
}

/// A clip under a point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClipHit {
    /// Index of its track (= row).
    pub row: usize,
    /// The clip.
    pub clip: ClipId,
    /// Its rect on screen.
    pub rect: Rect,
    /// The part under the point.
    pub zone: Zone,
}

/// The part of a clip at `rect` under `pos`: the loop corner (top right of the head,
/// `CLIP_LOOP_HANDLE_WIDTH` × `size.clip-header`), the end (the last [`metrics::CLIP_EDGE_GRAB`]
/// px), else the body. On narrow clips both handles shrink to a third of the width, so the body
/// stays grabbable.
pub fn zone(rect: Rect, pos: Pos2) -> Zone {
    let third = rect.width() / 3.0;
    let loop_w = tm::CLIP_LOOP_HANDLE_WIDTH.min(third);
    let edge_w = metrics::CLIP_EDGE_GRAB.min(third);
    if pos.x >= rect.right() - loop_w && pos.y < rect.top() + size::CLIP_HEADER {
        Zone::Loop
    } else if pos.x >= rect.right() - edge_w {
        Zone::End
    } else {
        Zone::Body
    }
}

/// Audio hit priorities match the visible controls: gain grip, fades, gain line, edges, body.
pub fn audio_zone(rect: Rect, pos: Pos2, a: &komponist_model::AudioClip, ppt: f32) -> Zone {
    let p = komponist_ui::timeline::audio_parts(
        rect,
        a.fade_in.0 as f32 * ppt,
        a.fade_out.0 as f32 * ppt,
        a.gain_db,
    );
    if p.gain.contains(pos) {
        Zone::Gain
    } else if p.fade_in.contains(pos) {
        Zone::FadeIn
    } else if p.fade_out.contains(pos) {
        Zone::FadeOut
    } else if p.gain_band.contains(pos) && p.body.contains(pos) {
        Zone::Gain
    } else if pos.x <= rect.left() + metrics::CLIP_EDGE_GRAB.min(rect.width() / 3.0) {
        Zone::Start
    } else if pos.x >= rect.right() - metrics::CLIP_EDGE_GRAB.min(rect.width() / 3.0) {
        Zone::End
    } else {
        Zone::Body
    }
}

/// The arrangement's layout for one frame.
#[derive(Clone, Debug, PartialEq)]
pub struct Geometry {
    /// The whole arrangement panel.
    pub body: Rect,
    /// Left part of the ruler row: the R2 corner tools.
    pub corner: Rect,
    /// The ruler over the lanes.
    pub ruler: Rect,
    /// Entire timeline below the ruler.
    pub tracks: Rect,
    /// Scrolling tracks, groups, and the empty drop area.
    pub flow: Rect,
    /// Visible portion of the pinned bus rows and their automation.
    pub pinned_rows: Rect,
    /// The header column.
    pub header_x: Rangef,
    /// The lanes.
    pub lane_x: Rangef,
    /// Tick ↔ x of the lanes and the ruler.
    pub axis: TimeAxis,
    /// One row per track in display order, scrolled (also the invisible ones).
    pub rows: Vec<Row>,
    /// Screen y below the last row of the track flow.
    pub rows_end: f32,
    /// The label row of the „Busse“ section, when the project has effect buses.
    pub section: Option<Rect>,
    /// Master row in the pinned section.
    pub master: Rangef,
    pub(super) automation: Vec<AutomationRow>,
    scroll_limit: f32,
    pinned_scroll_limit: f32,
    flow_end: usize,
}

impl Geometry {
    /// The layout of `project` in `body` with the view state `view`.
    pub fn new(body: Rect, project: &Project, view: &ArrangementView) -> Geometry {
        Self::with_hidden(body, project, view, &BTreeSet::new())
    }

    pub(super) fn with_hidden(
        body: Rect,
        project: &Project,
        view: &ArrangementView,
        hidden: &BTreeSet<LaneId>,
    ) -> Geometry {
        let header_x = Rangef::new(body.left(), body.left() + view.header_width);
        let lane_x = Rangef::new(header_x.max, body.right().max(header_x.max));
        let ruler_bottom = (body.top() + metrics::RULER_HEIGHT).min(body.bottom());
        let ruler_y = Rangef::new(body.top(), ruler_bottom);
        let corner = Rect::from_x_y_ranges(header_x, ruler_y);
        let ruler = Rect::from_x_y_ranges(lane_x, ruler_y);
        let tracks = Rect::from_min_max(pos2(body.left(), ruler_bottom), body.max);
        let px_per_tick = view.px_per_bar / project.meter.ticks_per_bar() as f32;
        let axis = TimeAxis {
            x0: lane_x.min - (view.scroll_tick * f64::from(px_per_tick)) as f32,
            px_per_tick,
        };
        let plan = plan(project, view.v_zoom);
        let folded = view.effect_buses_folded();
        let mut bus_count = 0;
        let mut buses_height = 0.0;
        for (track, &(height, kind, _)) in project.tracks.iter().zip(&plan) {
            if kind == RowKind::EffectBus {
                bus_count += 1;
                if !folded {
                    buses_height += height + automation_height(&track.automation, hidden);
                }
            }
        }
        let section_h = if bus_count > 0 {
            metrics::SECTION_LABEL
        } else {
            0.0
        };
        let master_h = size::track::MIN.min(tracks.height());
        let master_lanes_h = automation_height(&project.master_automation, hidden);
        let available = (tracks.height() - size::track::MIN)
            .max(section_h + master_h)
            .min(tracks.height());
        let section_h = section_h.min(available - master_h);
        let full = section_h + buses_height + master_h + master_lanes_h;
        let pinned_height = full.min(available);
        let y_pinned = tracks.bottom() - pinned_height;
        let flow = Rect::from_min_max(tracks.min, pos2(tracks.right(), y_pinned));
        let section = (section_h > 0.0)
            .then(|| Rect::from_x_y_ranges(body.x_range(), y_pinned..=y_pinned + section_h));
        let overflowing = full > pinned_height;
        // Keep Master visible even for projects whose pinned content exceeds the window.
        // In that case its automation shares the scrollable area above it with the bus rows.
        let master_top = if overflowing {
            tracks.bottom() - master_h
        } else {
            y_pinned + section_h + buses_height
        };
        let master = Rangef::new(master_top, master_top + master_h);
        let pinned_rows = Rect::from_x_y_ranges(
            body.x_range(),
            Rangef::new(
                y_pinned + section_h,
                if overflowing {
                    master.min
                } else {
                    tracks.bottom()
                },
            ),
        );
        let pinned_scroll_limit = if overflowing {
            (buses_height + master_lanes_h - pinned_rows.height()).max(0.0)
        } else {
            0.0
        };
        let flow_end = plan
            .iter()
            .rposition(|(_, kind, _)| *kind != RowKind::EffectBus)
            .map_or(0, |i| i + 1);
        let mut y = flow.top() - view.scroll_y;
        let mut rows: Vec<Row> = Vec::with_capacity(plan.len());
        let mut automation = Vec::new();
        for (t, &(h, kind, depth)) in project.tracks.iter().zip(&plan) {
            if kind == RowKind::EffectBus {
                // Placed in the pinned section after laying out the track flow.
                rows.push(Row {
                    track: t.id,
                    y: Rangef::new(0.0, 0.0),
                    kind,
                    depth,
                });
                continue;
            }
            rows.push(Row {
                track: t.id,
                y: Rangef::new(y, y + h),
                kind,
                depth,
            });
            y += h;
            if kind != RowKind::Hidden {
                place_automation(
                    &mut automation,
                    AutomationOwner::Track(t.id),
                    &t.automation,
                    &mut y,
                    depth.saturating_add(1),
                    hidden,
                );
            }
        }
        let rows_end = y;
        let first_pinned_lane = automation.len();
        let mut below = pinned_rows.top() - view.pinned_scroll_y.clamp(0.0, pinned_scroll_limit);
        for ((row, &(height, kind, _)), track) in rows.iter_mut().zip(&plan).zip(&project.tracks) {
            if kind == RowKind::EffectBus {
                if folded {
                    row.kind = RowKind::Hidden;
                    continue;
                }
                row.y = Rangef::new(below, below + height);
                below += height;
                place_automation(
                    &mut automation,
                    AutomationOwner::Track(track.id),
                    &track.automation,
                    &mut below,
                    1,
                    hidden,
                );
            }
        }
        if !overflowing {
            below = master.max;
        }
        place_automation(
            &mut automation,
            AutomationOwner::Master,
            &project.master_automation,
            &mut below,
            1,
            hidden,
        );
        for row in &mut automation[first_pinned_lane..] {
            row.pinned = true;
        }
        // Scroll past the last track far enough to accept a drop even in a full arrangement.
        let empty_drop_height = flow.height().min(size::track::MIN);
        let scroll_limit = (rows_end + view.scroll_y + empty_drop_height - flow.bottom()).max(0.0);
        Geometry {
            body,
            corner,
            ruler,
            tracks,
            flow,
            pinned_rows,
            header_x,
            lane_x,
            axis,
            rows,
            rows_end,
            section,
            master,
            automation,
            scroll_limit,
            pinned_scroll_limit,
            flow_end,
        }
    }

    /// The header of row `i`, indented for the members of a group.
    pub fn header(&self, i: usize) -> Rect {
        let indent = f32::from(self.rows[i].depth) * metrics::MEMBER_INDENT;
        Rect::from_x_y_ranges(
            Rangef::new(self.header_x.min + indent, self.header_x.max),
            self.rows[i].y,
        )
    }

    /// The whole header column of row `i`, indent included (where a click selects the track).
    pub fn header_full(&self, i: usize) -> Rect {
        Rect::from_x_y_ranges(self.header_x, self.rows[i].y)
    }

    /// The lane of row `i`.
    pub fn lane(&self, i: usize) -> Rect {
        Rect::from_x_y_ranges(self.lane_x, self.rows[i].y)
    }

    /// The lanes area to the right of the headers.
    pub fn lanes(&self) -> Rect {
        Rect::from_x_y_ranges(self.lane_x, self.tracks.y_range())
    }

    /// The empty drop area below the last visible track and above the pinned section.
    pub fn new_track(&self) -> Rect {
        let top = self.rows_end.clamp(self.flow.top(), self.flow.bottom());
        Rect::from_min_max(pos2(self.flow.left(), top), self.flow.max)
    }

    pub(super) fn automation_clip(&self, row: &AutomationRow) -> Rect {
        if row.pinned {
            self.pinned_rows
        } else {
            self.flow
        }
    }

    pub(super) fn automation_at(&self, y: f32) -> bool {
        self.master.contains(y)
            || self
                .automation
                .iter()
                .any(|row| row.y.contains(y) && self.automation_clip(row).y_range().contains(y))
    }

    pub(super) fn row_clip(&self, i: usize) -> Rect {
        if self.rows[i].in_flow() {
            self.flow
        } else {
            self.pinned_rows
        }
    }

    /// Whether row `i` is shown and at least partly visible.
    pub fn row_visible(&self, i: usize) -> bool {
        let r = &self.rows[i];
        let viewport = self.row_clip(i);
        r.shown() && r.y.max > viewport.top() && r.y.min < viewport.bottom()
    }

    /// Indices of the visible rows.
    pub fn visible_rows(&self) -> impl Iterator<Item = usize> + '_ {
        (0..self.rows.len()).filter(|&i| self.row_visible(i))
    }

    /// The row under screen `y`, if any.
    pub fn row_at(&self, y: f32) -> Option<usize> {
        self.rows.iter().enumerate().position(|(i, r)| {
            let viewport = self.row_clip(i);
            r.shown() && viewport.top() <= y && y < viewport.bottom() && r.y.min <= y && y < r.y.max
        })
    }

    /// The row a clip dragged to `y` lands on: the row under `y` if it takes clips, else the clip row
    /// nearest to `y` (a bus under the pointer is refused, so the clip stays on the nearest track).
    pub fn nearest_row(&self, y: f32) -> Option<usize> {
        if let Some(i) = self.row_at(y).filter(|&i| self.rows[i].takes_clips()) {
            return Some(i);
        }
        let y = y.clamp(self.flow.top(), self.flow.bottom());
        let distance = |r: &Row| {
            if y < r.y.min {
                r.y.min - y
            } else {
                y - r.y.max
            }
        };
        self.rows
            .iter()
            .enumerate()
            .filter(|(_, r)| r.takes_clips())
            .min_by(|(_, a), (_, b)| distance(a).total_cmp(&distance(b)))
            .map(|(i, _)| i)
    }

    /// Whether `y` is over a bus row (a group or an effect bus), where a clip is refused.
    pub fn bus_row_at(&self, y: f32) -> Option<usize> {
        self.row_at(y).filter(|&i| {
            matches!(
                self.rows[i].kind,
                RowKind::Group { .. } | RowKind::EffectBus
            )
        })
    }

    /// The group or effect bus whose row's middle band lies under `y`: a dragged track header
    /// dropped there sets its output to that bus instead of moving.
    pub fn drop_onto_at(&self, y: f32) -> Option<TrackId> {
        let row = &self.rows[self.bus_row_at(y)?];
        let margin = row.y.span() * (1.0 - metrics::DROP_ONTO_MIDDLE) / 2.0;
        (row.y.min + margin <= y && y < row.y.max - margin).then_some(row.track)
    }

    /// The insert position (0 ..= track count) for a track dragged to `y`: before the first row of
    /// the flow whose middle lies below `y`, else behind the last row of the flow.
    pub fn insert_slot(&self, y: f32) -> usize {
        let y = y.clamp(self.flow.top(), self.flow.bottom());
        self.rows
            .iter()
            .position(|r| r.in_flow() && y < r.y.center())
            .unwrap_or(self.flow_end)
    }

    /// Screen y of insert position `slot` (the top of the next row of the flow, or the bottom of
    /// the last).
    pub fn slot_y(&self, slot: usize) -> f32 {
        self.rows
            .iter()
            .skip(slot)
            .find(|r| r.in_flow())
            .map_or(self.rows_end, |r| r.y.min)
    }

    /// The rect of `clip` in row `i` (`clip_rect`: 1 px in from both ends, 3 px from top and
    /// bottom).
    pub fn clip_rect(&self, i: usize, clip: &Clip) -> Rect {
        clip_rect(
            self.lane(i),
            self.axis.x(clip.start),
            self.axis.x(clip.end()),
        )
    }

    /// The ticks visible in the lanes.
    pub fn visible_ticks(&self) -> (Tick, Tick) {
        self.axis.ticks_in(self.lane_x)
    }

    /// The tick at screen `x` (fractional).
    pub fn tick_at(&self, x: f32) -> f64 {
        self.axis.tick_at(x)
    }

    /// The topmost clip under `pos` (a later clip in a track lies on top), with the part hit.
    pub fn clip_at(&self, project: &Project, pos: Pos2) -> Option<ClipHit> {
        if !self.lane_x.contains(pos.x) || !self.flow.contains(pos) {
            return None;
        }
        let row = self.row_at(pos.y)?;
        let track = project.tracks.get(row)?;
        track.clips.iter().rev().find_map(|c| {
            let rect = self.clip_rect(row, c);
            rect.contains(pos).then(|| ClipHit {
                row,
                clip: c.id,
                rect,
                zone: if let komponist_model::ClipContent::Audio(a) = &c.content {
                    audio_zone(rect, pos, a, self.axis.px_per_tick)
                } else {
                    zone(rect, pos)
                },
            })
        })
    }

    /// The clips whose rects touch `area` (box selection), in display order.
    pub fn clips_in(&self, project: &Project, area: Rect) -> Vec<ClipId> {
        let area = area.intersect(self.flow);
        let mut out = Vec::new();
        for (i, track) in project.tracks.iter().enumerate() {
            let Some(row) = self.rows.get(i) else { break };
            if !row.takes_clips() || row.y.max <= area.top() || row.y.min >= area.bottom() {
                continue;
            }
            out.extend(
                track
                    .clips
                    .iter()
                    .filter(|c| self.clip_rect(i, c).intersects(area))
                    .map(|c| c.id),
            );
        }
        out
    }

    /// Largest vertical scroll in this view.
    pub fn max_scroll_y(&self) -> f32 {
        self.scroll_limit
    }

    pub(super) fn max_pinned_scroll_y(&self) -> f32 {
        self.pinned_scroll_limit
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::vec2;
    use komponist_model::fixtures::demo_project;

    fn view() -> ArrangementView {
        ArrangementView::default()
    }

    fn body() -> Rect {
        Rect::from_min_size(pos2(261.0, 73.0), vec2(1378.0, 663.0))
    }

    #[test]
    fn layout_follows_the_screen() {
        let p = demo_project();
        let g = Geometry::new(body(), &p, &view());
        assert_eq!(g.corner.width(), 224.0);
        assert_eq!(g.ruler.left(), 261.0 + 224.0);
        assert_eq!(g.ruler.height(), 30.0);
        // The ruler's bottom line, then the first row.
        assert_eq!(g.tracks.top(), 73.0 + metrics::RULER_HEIGHT);
        assert_eq!(g.rows.len(), 6);
        assert_eq!(g.rows[0].y, Rangef::new(103.0, 159.0));
        assert_eq!(g.rows[5].y.max, 103.0 + 6.0 * 56.0);
        assert_eq!(g.rows_end, 103.0 + 6.0 * 56.0);
        // 72 px per bar from the lanes' left edge.
        assert_eq!(g.axis.x(Tick(8 * 3840)), 485.0 + 8.0 * 72.0);
        // Lead A (bar 9–10) on Lead.
        let lead_a = &p.tracks[2].clips[0];
        let r = g.clip_rect(2, lead_a);
        assert_eq!(
            r,
            Rect::from_min_size(
                pos2(485.0 + 576.0 + 1.0, 103.0 + 112.0 + 3.0),
                vec2(142.0, 50.0)
            )
        );
    }

    #[test]
    fn heights_follow_the_vertical_zoom() {
        assert_eq!(row_height(56, 1.0), 56.0);
        assert_eq!(row_height(56, 2.0), 112.0);
        assert_eq!(row_height(56, 3.0), 160.0);
        assert_eq!(row_height(40, 0.5), 32.0);
        assert_eq!(stored_height(112.0, 2.0), 56);
        assert_eq!(stored_height(500.0, 1.0), 160);
        assert_eq!(stored_height(10.0, 1.0), 32);
    }

    #[test]
    fn hits_find_clips_and_their_parts() {
        let p = demo_project();
        let g = Geometry::new(body(), &p, &view());
        let lead_a = &p.tracks[2].clips[0];
        let r = g.clip_rect(2, lead_a);
        let hit = g.clip_at(&p, r.center()).unwrap();
        assert_eq!((hit.row, hit.clip, hit.zone), (2, lead_a.id, Zone::Body));
        let end = g
            .clip_at(&p, pos2(r.right() - 2.0, r.bottom() - 4.0))
            .unwrap();
        assert_eq!(end.zone, Zone::End);
        let corner = g.clip_at(&p, pos2(r.right() - 2.0, r.top() + 4.0)).unwrap();
        assert_eq!(corner.zone, Zone::Loop);
        // Lead has no clip in bars 1–8.
        assert!(g.clip_at(&p, pos2(500.0, r.center().y)).is_none());
        // Headers are no clip area.
        assert!(g.clip_at(&p, pos2(300.0, r.center().y)).is_none());
    }

    #[test]
    fn rows_slots_and_boxes() {
        let p = demo_project();
        let g = Geometry::new(body(), &p, &view());
        assert_eq!(g.row_at(107.0), Some(0));
        assert_eq!(g.row_at(2000.0), None);
        assert_eq!(g.nearest_row(10.0), Some(0));
        assert_eq!(g.nearest_row(2000.0), Some(5));
        assert_eq!(g.insert_slot(103.0 + 20.0), 0);
        assert_eq!(g.insert_slot(103.0 + 40.0), 1);
        assert_eq!(g.insert_slot(1000.0), 6);
        assert_eq!(g.slot_y(1), 159.0);
        assert_eq!(g.slot_y(6), g.rows_end);
        // A box over bars 9–10 of Drums and Bass.
        let area = Rect::from_min_max(
            pos2(g.axis.x(Tick(8 * 3840)) + 5.0, 107.0),
            pos2(g.axis.x(Tick(9 * 3840)), 200.0),
        );
        let ids = g.clips_in(&p, area);
        assert_eq!(ids, vec![p.tracks[0].clips[2].id, p.tracks[1].clips[1].id]);
    }

    #[test]
    fn narrow_clips_keep_a_body() {
        let r = Rect::from_min_size(pos2(0.0, 0.0), vec2(12.0, 50.0));
        assert_eq!(zone(r, pos2(3.0, 30.0)), Zone::Body);
        assert_eq!(zone(r, pos2(9.0, 30.0)), Zone::End);
        assert_eq!(zone(r, pos2(9.0, 4.0)), Zone::Loop);
    }

    #[test]
    fn buses_and_master_stay_pinned_when_tracks_scroll_or_buses_fold() {
        use komponist_model::edits::{self, NewBus};

        let (p, bus) = edits::add_bus(&demo_project(), NewBus::effect(Vec::new())).unwrap();
        let index = p.tracks.iter().position(|t| t.id == bus).unwrap();
        let mut v = view();
        let open = Geometry::new(body(), &p, &v);
        v.scroll_y = 56.0;
        let scrolled = Geometry::new(body(), &p, &v);
        assert_eq!(open.section.unwrap().height(), 24.0);
        assert_eq!(scrolled.section, open.section);
        assert_eq!(scrolled.master, open.master);
        assert_eq!(scrolled.rows[index].y, open.rows[index].y);
        assert_eq!(scrolled.rows[0].y.min, open.rows[0].y.min - 56.0);
        assert_eq!(
            scrolled.row_at(scrolled.rows[index].y.center()),
            Some(index)
        );
        assert!(scrolled.row_at(scrolled.master.center()).is_none());

        v.short_window = true;
        let folded = Geometry::new(body(), &p, &v);
        assert!(!folded.row_visible(index));
        assert_eq!(folded.master, open.master);
        assert_eq!(folded.flow.height(), open.flow.height() + metrics::BUS_ROW);
        v.buses_folded = Some(false);
        let reopened = Geometry::new(body(), &p, &v);
        assert!(reopened.row_visible(index));
    }

    #[test]
    fn scrolling_past_tall_tracks_exposes_a_drop_area() {
        let p = demo_project();
        let mut v = view();
        v.v_zoom = 3.0;
        let full = Geometry::new(body(), &p, &v);
        assert!(!full.new_track().is_positive());
        v.scroll_y = full.max_scroll_y();
        let end = Geometry::new(body(), &p, &v);
        let drop = end.new_track();
        assert_eq!(drop.height(), size::track::MIN);
        assert_eq!(drop.bottom(), end.master.min);
        assert_eq!(end.row_at(drop.center().y), None);
        assert!(end.row_visible(p.tracks.len() - 1));
    }

    #[test]
    fn scrolling_moves_rows_and_axis() {
        let p = demo_project();
        let mut v = view();
        v.scroll_y = 56.0;
        v.scroll_tick = 3840.0 * 2.0;
        let g = Geometry::new(body(), &p, &v);
        assert_eq!(g.rows[1].y.min, 103.0);
        assert!(!g.row_visible(0));
        assert_eq!(g.axis.x(Tick(2 * 3840)), 485.0);
        assert_eq!(g.max_scroll_y(), 0.0);
    }
}
