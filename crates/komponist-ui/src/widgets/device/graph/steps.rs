//! `graph::steps` (#425, Pixel proposal §6.1, mockups `02-steps` and `03-sequences`, internal
//! notes): a step sequence of a device-data array as pixel blocks.
//!
//! **Drawing** (metrics in [`m`]): `surface.1` ground, the title top left, the gutter with the
//! range labels, the marker strip above the plot, the ruler below it. Every visible step is a
//! column; the first 4 of every 8 are shaded. The values in the array's style
//! ([`DataStyle`]): `Stack` blocks from the bottom up to the value, `Bipolar` blocks from the zero
//! line up or down, `Value` one block at the value with its number above (steps ≥ 14 px) and a
//! stem to the zero row, `Rows` one block in the value's labelled row. The value style shows a
//! window of 25 rows of a wider range that follows the visible values and grows to hold them all
//! ([`value_window`]); below [`m::VALUE_ROW_MIN`] per row the blocks keep that height, centred on
//! their rows. The top block is the
//! track's `ink`, the others its `base` at 55 %. The loop is a bracket in the strip over a column
//! band in the track's `body`, the release step a dashed line with its label, every sounding voice
//! a `note-playing` column tint with a triangle, and the steps past the length are hatched (their
//! values stay). A sequence that is off is drawn at 38 % with „Aus“ over it and stays editable.
//!
//! **Visible steps**: at least 16, else the length rounded up to a multiple of 8, never more than
//! the array holds.
//!
//! **Operation**: the editing of [`super::data`] (stroke, Shift line, Alt-click, context menu,
//! keys); the loop's two ends and the release line are handles in the strip: dragged, or with ← →
//! when focused, they report new steps ([`StepsOutput::markers`]) inside the brackets of a
//! one-gesture [`GraphTouch`].
//!
//! **AccessKit**: a group named after the graph, one `Slider` per visible step („Schritt 7, 13“),
//! and one per handle („Schleifenanfang“, „Schleifenende“, „Freigabe“, value „Schritt 11“).

use egui::{
    Color32, CursorIcon, Event, EventFilter, Id, Key, Painter, Pos2, Rect, Response, Role, Sense,
    Shape, Stroke, Ui, Vec2, WidgetInfo, pos2, vec2,
};
use komponist_tokens::egui_support::color32;
use komponist_tokens::typography::{self, TypeStyle};
use komponist_tokens::{TrackPalette, color, radius};

use super::data::{self, DataEdit, DataStyle, DataView, Geometry, Templates};
use super::{GraphTouch, Look};
use crate::widgets::metrics::device::graph::{TITLE_POS, steps as m};
use crate::widgets::number_field::{accesskit_requests, expose_value};
use crate::{focus, fonts, px};

/// A marker of the strip a handle moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StepMarker {
    /// The first step of the loop.
    LoopStart,
    /// The last step of the loop.
    LoopEnd,
    /// The release step.
    Release,
}

/// The result of [`Steps::show`].
pub struct StepsOutput {
    /// The graph's response.
    pub response: Response,
    /// The edit for the device.
    pub edit: Option<DataEdit>,
    /// Markers moved this pass, with their new step (1-based, as the parameters count).
    pub markers: Vec<(StepMarker, u16)>,
    /// What the pointer does with the handles: the host brackets it into one undo gesture.
    pub touch: GraphTouch,
    /// The handle pressed or focused last, for the host's parameter selection.
    pub selected: Option<StepMarker>,
}

/// The step-sequence editor.
pub struct Steps<'a> {
    view: DataView<'a>,
    title: &'a str,
    size: Vec2,
    palette: &'a TrackPalette,
    len: usize,
    looped: Option<(u16, u16)>,
    release: Option<u16>,
    on: bool,
    playheads: &'a [u16],
    look: Look,
    templates: Option<Templates<'a>>,
    description: Option<&'a str>,
    hovered: Option<usize>,
    id: Option<Id>,
}

impl<'a> Steps<'a> {
    /// A step editor of `size` px for `view`, titled `title` (also its accessible name), in the
    /// colours of `palette`.
    pub fn new(view: DataView<'a>, title: &'a str, size: Vec2, palette: &'a TrackPalette) -> Self {
        Self {
            len: view.values.len(),
            view,
            title,
            size,
            palette,
            looped: None,
            release: None,
            on: true,
            playheads: &[],
            look: Look::Normal,
            templates: None,
            description: None,
            hovered: None,
            id: None,
        }
    }

    /// The current length (the `len` slot); steps past it are hatched.
    #[must_use]
    pub fn len(mut self, len: usize) -> Self {
        self.len = len.clamp(1, self.view.values.len().max(1));
        self
    }

    /// The loop from step `start` to step `end` (1-based, inclusive; the `loop_start` and
    /// `loop_end` slots, `None` for no loop).
    #[must_use]
    pub fn looped(mut self, range: Option<(u16, u16)>) -> Self {
        self.looped = range.filter(|(a, b)| *a >= 1 && b >= a);
        self
    }

    /// The release step (1-based; the `release` slot, `None` for none).
    #[must_use]
    pub fn release(mut self, step: Option<u16>) -> Self {
        self.release = step.filter(|s| *s >= 1);
        self
    }

    /// Whether the sequence is on (the `on` slot).
    #[must_use]
    pub fn on(mut self, on: bool) -> Self {
        self.on = on;
        self
    }

    /// The step (0-based) each sounding voice plays.
    #[must_use]
    pub fn playheads(mut self, steps: &'a [u16]) -> Self {
        self.playheads = steps;
        self
    }

    /// Normal, bypassed or disabled.
    #[must_use]
    pub fn look(mut self, look: Look) -> Self {
        self.look = look;
        self
    }

    /// The template submenu of the context menu.
    #[must_use]
    pub fn templates(mut self, templates: Option<Templates<'a>>) -> Self {
        self.templates = templates;
        self
    }

    /// The accessible description of an authored graph.
    #[must_use]
    pub fn description(mut self, description: Option<&'a str>) -> Self {
        self.description = description;
        self
    }

    /// Shows step `i` as hovered (stills and tests).
    #[must_use]
    pub fn hovered(mut self, i: Option<usize>) -> Self {
        self.hovered = i;
        self
    }

    /// The id the editor keeps its stroke and focus under.
    #[must_use]
    pub fn id(mut self, id: Id) -> Self {
        self.id = Some(id);
        self
    }

    /// The steps shown for `len` of `stored`: at least 16, else `len` rounded up to 8.
    pub fn visible_steps(len: usize, stored: usize) -> usize {
        let group = len.div_ceil(m::STEP_GROUP) * m::STEP_GROUP;
        group.max(m::MIN_STEPS).min(stored).max(1)
    }

    /// Draws the editor and handles input.
    pub fn show(self, ui: &mut Ui) -> StepsOutput {
        let t = crate::lang(ui.ctx());
        let disabled = self.look == Look::Disabled;
        let live = !disabled && !crate::widgets::is_still(ui);
        let sense = if live { Sense::click() } else { Sense::hover() };
        let (rect, area) = ui.allocate_exact_size(self.size, sense);
        let id = self.id.unwrap_or(area.id);
        area.widget_info(|| WidgetInfo::labeled(Role::Group, !disabled, self.title));
        if let Some(description) = self.description {
            ui.ctx()
                .accesskit_node_builder(area.id, |node| node.set_description(description));
        }
        let visible = Self::visible_steps(self.len, self.view.values.len());
        // One value window for hit testing, tooltips and drawing: the device's values pick it,
        // so it stays put during a stroke and follows the values once the device has them.
        let geo = StepGeo::new(rect, &self.view, visible, self.view.values);
        let names = |i: usize, v: &str| (t.ui_steps_step(i + 1, v), t.ui_steps_step_tip(i + 1, v));
        let run = data::run(
            ui,
            id,
            &area,
            &geo,
            &self.view,
            &data::Input {
                live,
                len: self.len,
                name: self.title,
                templates: self.templates,
                names: &names,
                hovered: self.hovered,
            },
        );

        // --- Handles of the strip.
        let mut markers = Vec::new();
        let mut touch = GraphTouch::default();
        let mut selected = None;
        let mut hot: Option<StepMarker> = None;
        let mut focused_marker = None;
        let handles = self.handles(&geo);
        let label_w = |s: &str| {
            let job = fonts::layout_job(s, &typography::VALUE_XS, color32(color::TEXT_2));
            ui.painter().layout_job(job).size().x
        };
        let widths = (label_w(&loop_label(t)), label_w(t.ui_steps_release()));
        let hit_labels = strip_labels(
            &geo,
            self.looped,
            self.release,
            widths,
            ui.pixels_per_point(),
        );
        for (marker, step) in &handles {
            let hid = id.with(("komponist_steps_marker", *marker));
            let hit = geo.marker_hit(*marker, *step, &hit_labels);
            let sense = if live {
                Sense::click_and_drag()
            } else {
                Sense::hover()
            };
            let r = ui.interact(hit, hid, sense);
            let name = match marker {
                StepMarker::LoopStart => t.ui_steps_loop_start(),
                StepMarker::LoopEnd => t.ui_steps_loop_end(),
                StepMarker::Release => t.ui_steps_release(),
            };
            expose_value(
                &r,
                Role::Slider,
                name,
                f64::from(*step),
                t.ui_steps_at(*step),
                1.0..=visible as f64,
                1.0,
            );
            if !live {
                continue;
            }
            let (lo, hi) = self.marker_bounds(*marker, visible, &markers);
            let mut target: Option<i32> = None;
            // A value set outright compares with the stored step: a loop end past the visible
            // steps is shown on the last one, and setting that one must still move it.
            let mut stored = *step;
            let (steps, set) = accesskit_requests(ui, hid);
            if steps != 0 {
                target = Some(i32::from(*step) + steps);
            }
            if let Some(v) = set {
                target = Some(v.round() as i32);
                if let (StepMarker::LoopEnd, Some((_, end))) = (marker, self.looped) {
                    stored = end;
                }
            }
            if r.drag_started() || r.clicked() {
                r.request_focus();
            }
            // The handle keeps where it was grabbed: a press on the release's label beside its
            // line moves the line by the pointer's way, not to the pointer.
            let grab = hid.with("komponist_steps_grab");
            if r.drag_started()
                && let Some(origin) = ui.input(|i| i.pointer.press_origin())
            {
                let offset = origin.x - geo.marker_x(*marker, *step);
                ui.ctx().data_mut(|d| d.insert_temp(grab, offset));
            }
            if r.dragged()
                && let Some(pos) = ui.input(|i| i.pointer.latest_pos())
            {
                let offset: f32 = ui.ctx().data(|d| d.get_temp(grab)).unwrap_or(0.0);
                target = Some(geo.marker_step(*marker, pos.x - offset));
            }
            if r.has_focus() {
                focused_marker = Some(*marker);
                ui.ctx().memory_mut(|mem| {
                    mem.set_focus_lock_filter(
                        hid,
                        EventFilter {
                            horizontal_arrows: true,
                            ..Default::default()
                        },
                    );
                });
                if let Some(d) = arrow_keys(ui) {
                    target = Some(i32::from(*step) + d);
                }
            }
            touch.clicked |= r.clicked();
            touch.drag_started |= r.drag_started();
            touch.dragging |= r.dragged();
            touch.drag_stopped |= r.drag_stopped();
            if r.hovered() || r.dragged() {
                hot = Some(*marker);
                ui.set_cursor_icon(CursorIcon::ResizeHorizontal);
            }
            if r.is_pointer_button_down_on() || r.has_focus() {
                selected = Some(*marker);
            }
            if let Some(target) = target {
                let new = target.clamp(i32::from(lo), i32::from(hi)) as u16;
                if new != stored {
                    markers.push((*marker, new));
                }
            }
        }

        // --- Drawing.
        let painter = ui.painter().with_clip_rect(rect);
        let ppp = ui.pixels_per_point();
        crate::widgets::surface::well(ui.painter(), rect, radius::M, color32(color::WELL));
        let opacity = if self.on { 1.0 } else { m::OFF_OPACITY };
        let colors = Colors::new(self.palette, self.look, opacity);
        let moved = |marker: StepMarker, step: u16| {
            markers
                .iter()
                .find(|(m, _)| *m == marker)
                .map_or(step, |(_, s)| *s)
        };
        let looped = self.looped.map(|(a, b)| {
            (
                moved(StepMarker::LoopStart, a),
                moved(StepMarker::LoopEnd, b),
            )
        });
        let release = self.release.map(|r| moved(StepMarker::Release, r));
        let labels = strip_labels(&geo, looped, release, widths, ui.pixels_per_point());
        paint_columns(&painter, &geo, &colors, looped, self.playheads, self.look);
        paint_values(&painter, &geo, &self.view, &run.shown, &colors, ppp);
        paint_hatch(&painter, &geo, self.len, ppp);
        paint_strip(
            &painter,
            &geo,
            &colors,
            looped,
            release,
            hot,
            labels,
            self.playheads,
            self.look,
            t,
            ppp,
        );
        if let Some(i) = run.hovered.filter(|i| *i < visible) {
            let col = with_opacity(color32(color::TEXT_1), m::HOVER_OPACITY);
            px::outline(&painter, geo.column(i), 0.0, 0.0, col);
        }
        paint_gutter(&painter, &geo, &self.view, ppp);
        paint_ruler(&painter, &geo, ppp);
        paint_title(&painter, self.title, rect, ppp);
        if !self.on {
            let g = text(
                &painter,
                t.ui_steps_off(),
                &typography::SMALL,
                color32(color::TEXT_2),
            );
            let at = geo.plot().center() - g.size() / 2.0;
            painter.galley(snap_pos(at, ppp), g, color32(color::TEXT_2));
        }
        if focus::is_visible(ui.ctx()) {
            if let Some(i) = run.focused {
                focus::paint_ring(ui.painter(), geo.column(i), 0.0);
            }
            if let Some(marker) = focused_marker
                && let Some((_, step)) = handles.iter().find(|(h, _)| *h == marker)
            {
                let hit = geo.marker_hit(marker, moved(marker, *step), &labels);
                focus::paint_ring(ui.painter(), hit, 0.0);
            }
        }
        StepsOutput {
            response: area,
            edit: run.edit,
            markers,
            touch,
            selected,
        }
    }

    fn handles(&self, geo: &StepGeo) -> Vec<(StepMarker, u16)> {
        // The release first, so the loop's ends lie on top where they meet it.
        let mut out = Vec::new();
        let visible = geo.visible as u16;
        if let Some(r) = self.release.filter(|r| *r <= visible) {
            out.push((StepMarker::Release, r));
        }
        if let Some((a, b)) = self.looped
            && a <= visible
        {
            out.push((StepMarker::LoopStart, a));
            out.push((StepMarker::LoopEnd, b.min(visible)));
        }
        out
    }

    /// The steps a marker can move between; the loop's other end counts with a move it made
    /// earlier in this pass (`moved`), so one pass never crosses the ends.
    fn marker_bounds(
        &self,
        marker: StepMarker,
        visible: usize,
        moved: &[(StepMarker, u16)],
    ) -> (u16, u16) {
        let visible = visible as u16;
        let now =
            |m: StepMarker, old: u16| moved.iter().find(|(n, _)| *n == m).map_or(old, |(_, s)| *s);
        match (marker, self.looped) {
            (StepMarker::LoopStart, Some((_, end))) => {
                (1, now(StepMarker::LoopEnd, end).min(visible))
            }
            (StepMarker::LoopEnd, Some((start, _))) => (now(StepMarker::LoopStart, start), visible),
            _ => (1, visible),
        }
    }
}

/// ← and → pressed this pass: −1, +1 or their sum.
fn arrow_keys(ui: &Ui) -> Option<i32> {
    let d: i32 = ui.input(|i| {
        i.events
            .iter()
            .map(|e| match e {
                Event::Key {
                    key: Key::ArrowLeft,
                    pressed: true,
                    ..
                } => -1,
                Event::Key {
                    key: Key::ArrowRight,
                    pressed: true,
                    ..
                } => 1,
                _ => 0,
            })
            .sum()
    });
    (d != 0).then_some(d)
}

/// Where the steps are.
struct StepGeo {
    rect: Rect,
    x0: f32,
    sw: f32,
    strip_top: f32,
    py0: f32,
    py1: f32,
    visible: usize,
    style: DataStyle,
    /// The rows shown, low and high (the value style's window, else the shown range).
    window: (i16, i16),
    /// Bipolar: value units per block and blocks per half (wider than the domain, which may
    /// span all of i16).
    unit: i32,
    blocks: i32,
}

impl StepGeo {
    fn new(rect: Rect, view: &DataView<'_>, visible: usize, values: &[i16]) -> Self {
        let gutter = if view.style == DataStyle::Rows {
            m::GUTTER[1]
        } else {
            m::GUTTER[0]
        };
        let x0 = rect.left() + gutter;
        let pw = (rect.right() - m::PAD_RIGHT - x0).max(1.0);
        let strip_top = rect.top() + m::STRIP_TOP;
        let (lo, hi) = view.range;
        let window = if view.style == DataStyle::Value {
            let shown = &values[..visible.min(values.len())];
            value_window((lo, hi), shown, view.format)
        } else {
            (lo, hi)
        };
        let half = i32::from(lo.unsigned_abs().max(hi.unsigned_abs()).max(1));
        let blocks = half.clamp(1, i32::from(m::BIPOLAR_BLOCKS));
        let unit = (half + blocks - 1) / blocks;
        Self {
            rect,
            x0,
            sw: pw / visible as f32,
            strip_top,
            py0: strip_top + m::STRIP_H,
            py1: rect.bottom() - m::PAD_BOTTOM,
            visible,
            style: view.style,
            window,
            unit,
            blocks,
        }
    }

    fn ph(&self) -> f32 {
        (self.py1 - self.py0).max(1.0)
    }

    fn sx(&self, i: usize) -> f32 {
        self.x0 + i as f32 * self.sw
    }

    fn rows(&self) -> i32 {
        (i32::from(self.window.1) - i32::from(self.window.0) + 1).max(1)
    }

    /// Value style: the height of a row and the y of the top of row `v`.
    fn row_h(&self) -> f32 {
        self.ph() / self.rows() as f32
    }

    fn row_top(&self, v: i16) -> f32 {
        match self.style {
            DataStyle::Rows => {
                self.py0 + (i32::from(v) - i32::from(self.window.0)) as f32 * self.row_h()
            }
            _ => self.py0 + (i32::from(self.window.1) - i32::from(v)) as f32 * self.row_h(),
        }
    }

    /// Stack style: the height of one level.
    fn level_h(&self) -> f32 {
        self.ph() / (i32::from(self.window.1) - i32::from(self.window.0)).max(1) as f32
    }

    /// Bipolar style: the zero line and the height of a block.
    fn zero_y(&self) -> f32 {
        self.py0 + self.ph() / 2.0
    }

    fn block_h(&self) -> f32 {
        self.ph() / 2.0 / self.blocks as f32
    }

    fn marker_x(&self, marker: StepMarker, step: u16) -> f32 {
        match marker {
            StepMarker::LoopEnd => self.sx(usize::from(step)),
            _ => self.sx(usize::from(step.saturating_sub(1))),
        }
    }

    /// The hit area of a marker's handle: the loop's ends take the bracket's rows of the strip,
    /// the release its whole height and its label where `labels` puts it.
    fn marker_hit(&self, marker: StepMarker, step: u16, labels: &StripLabels) -> Rect {
        let x = self.marker_x(marker, step);
        match marker {
            StepMarker::Release => {
                let (mut left, mut right) = (x - m::HANDLE_HIT, x + m::HANDLE_HIT);
                if let Some(lx) = labels.release {
                    left = left.min(lx);
                    right = right.max(lx + labels.release_w);
                }
                Rect::from_min_max(pos2(left, self.strip_top), pos2(right, self.py0))
            }
            _ => Rect::from_min_max(
                pos2(x - m::HANDLE_HIT, self.strip_top),
                pos2(
                    x + m::HANDLE_HIT,
                    self.strip_top + m::BRACKET[1] + m::BLOCK_GAP,
                ),
            ),
        }
    }

    /// The step a marker dragged to `x` marks (the start and the release sit on the left edge of
    /// their step, the loop end on the right edge).
    fn marker_step(&self, marker: StepMarker, x: f32) -> i32 {
        let edge = ((x - self.x0) / self.sw).round() as i32;
        match marker {
            StepMarker::LoopEnd => edge,
            _ => edge + 1,
        }
    }
}

impl Geometry for StepGeo {
    fn visible(&self) -> std::ops::Range<usize> {
        0..self.visible
    }

    fn plot(&self) -> Rect {
        Rect::from_min_max(
            pos2(self.x0, self.py0),
            pos2(self.sx(self.visible), self.py1),
        )
    }

    fn column(&self, i: usize) -> Rect {
        Rect::from_min_max(pos2(self.sx(i), self.py0), pos2(self.sx(i + 1), self.py1))
    }

    fn at(&self, pos: Pos2) -> (usize, i16) {
        let i = ((pos.x - self.x0) / self.sw).floor() as i64;
        let i = i.clamp(0, self.visible as i64 - 1) as usize;
        let (lo, hi) = self.window;
        let v = match self.style {
            DataStyle::Stack => {
                i32::from(lo) + ((self.py1 - pos.y) / self.level_h()).round() as i32
            }
            DataStyle::Bipolar => {
                let d = (self.zero_y() - pos.y) / self.block_h();
                (d * self.unit as f32).round() as i32
            }
            DataStyle::Value => i32::from(hi) - ((pos.y - self.py0) / self.row_h()).floor() as i32,
            DataStyle::Rows => i32::from(lo) + ((pos.y - self.py0) / self.row_h()).floor() as i32,
        };
        (i, v.clamp(i32::from(lo), i32::from(hi)) as i16)
    }

    fn tip_anchor(&self, i: usize, v: i16) -> Rect {
        let top = match self.style {
            DataStyle::Stack => {
                self.py1 - (i32::from(v) - i32::from(self.window.0)) as f32 * self.level_h()
            }
            DataStyle::Bipolar => {
                let k = blocks_of(v, self.unit);
                if v >= 0 {
                    self.zero_y() - k as f32 * self.block_h()
                } else {
                    self.zero_y()
                }
            }
            // A value outside the window is marked on its edge row.
            DataStyle::Value | DataStyle::Rows => {
                self.row_top(v.clamp(self.window.0, self.window.1))
            }
        };
        Rect::from_min_max(
            pos2(self.sx(i), top.min(self.py1)),
            pos2(self.sx(i + 1), self.py1),
        )
    }
}

/// Bipolar: the blocks a value fills (any value off zero fills at least one).
fn blocks_of(v: i16, unit: i32) -> i32 {
    let unit = unit.max(1);
    (i32::from(v.unsigned_abs()) + unit - 1) / unit
}

/// The rows the value style shows: the whole range when it fits [`m::VALUE_WINDOW`], else a
/// window of that many rows around zero (around C3 for notes) that moves to hold the shown
/// values, and grows to span them all when they lie further apart (36 and 72 show 36 … 72).
pub fn value_window(range: (i16, i16), values: &[i16], format: data::DataFormat) -> (i16, i16) {
    // In i32: the range may span all of i16.
    let (lo, hi) = (i32::from(range.0), i32::from(range.1));
    let rows = i32::from(m::VALUE_WINDOW);
    if hi - lo < rows {
        return range;
    }
    let last_lo = hi - rows + 1;
    let mut start = if format == data::DataFormat::Note {
        // C3 (C4 = 60).
        48
    } else if lo <= 0 && hi >= 0 {
        -(rows - 1) / 2
    } else {
        lo
    }
    .clamp(lo, last_lo);
    let span = values.iter().map(|v| i32::from(*v).clamp(lo, hi));
    let (min, max) = (span.clone().min(), span.max());
    if let Some(max) = max
        && max > start + rows - 1
    {
        start = max - rows + 1;
    }
    if let Some(min) = min
        && min < start
    {
        start = min;
    }
    let start = start.clamp(lo, last_lo);
    let end = max.map_or(start + rows - 1, |max| max.max(start + rows - 1));
    (start as i16, end.min(hi) as i16)
}

/// The colours of the editor in its look.
struct Colors {
    ink: Color32,
    base: Color32,
    body: Color32,
    dim: Color32,
    play: Color32,
    opacity: f32,
}

impl Colors {
    fn new(p: &TrackPalette, look: Look, opacity: f32) -> Self {
        if look == Look::Normal {
            Self {
                ink: color32(p.ink),
                base: color32(p.base),
                body: color32(p.body),
                dim: color32(p.dim),
                play: color32(p.play),
                opacity,
            }
        } else {
            let grey = color32(color::TEXT_4);
            Self {
                ink: grey,
                base: grey,
                body: color32(color::SURFACE_3),
                dim: grey,
                play: grey,
                opacity,
            }
        }
    }

    fn at(&self, c: Color32, opacity: f32) -> Color32 {
        with_opacity(c, opacity * self.opacity)
    }
}

/// `c` at `opacity` (multiplied with its own alpha).
fn with_opacity(c: Color32, opacity: f32) -> Color32 {
    let a = (f32::from(c.a()) * opacity).round() as u8;
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a)
}

/// `p` on the pixel grid.
pub(super) fn snap_pos(p: Pos2, ppp: f32) -> Pos2 {
    pos2(px::snap(p.x, ppp), px::snap(p.y, ppp))
}

fn text(
    painter: &Painter,
    text: &str,
    style: &TypeStyle,
    col: Color32,
) -> std::sync::Arc<egui::Galley> {
    painter.layout_job(fonts::layout_job(text, style, col))
}

/// Shading, the loop band and the playing columns.
fn paint_columns(
    painter: &Painter,
    geo: &StepGeo,
    colors: &Colors,
    looped: Option<(u16, u16)>,
    playheads: &[u16],
    look: Look,
) {
    let (shade_steps, shade_opacity) = m::SHADE;
    let shade = colors.at(color32(color::TEXT_1), shade_opacity);
    let mut i = 0;
    while i < geo.visible {
        let end = (i + shade_steps).min(geo.visible);
        painter.rect_filled(
            Rect::from_min_max(pos2(geo.sx(i), geo.py0), pos2(geo.sx(end), geo.py1)),
            0.0,
            shade,
        );
        i += 2 * shade_steps;
    }
    if let Some((a, b)) = looped {
        let (a, b) = (usize::from(a) - 1, usize::from(b).min(geo.visible));
        if b > a {
            painter.rect_filled(
                Rect::from_min_max(pos2(geo.sx(a), geo.py0), pos2(geo.sx(b), geo.py1)),
                0.0,
                colors.at(colors.body, m::LOOP_OPACITY),
            );
        }
    }
    if look == Look::Normal {
        for &step in playheads {
            let i = usize::from(step);
            if i < geo.visible {
                painter.rect_filled(
                    geo.column(i),
                    0.0,
                    colors.at(colors.play, m::PLAYHEAD_OPACITY),
                );
            }
        }
    }
}

/// One block of a step: inset by the block gap at both sides.
fn block(geo: &StepGeo, i: usize, top: f32, height: f32, ppp: f32) -> Rect {
    let g = m::BLOCK_GAP;
    px::snap_rect(
        Rect::from_min_size(
            pos2(geo.sx(i) + g, top),
            vec2((geo.sw - 2.0 * g).max(1.0), height.max(1.0)),
        ),
        ppp,
    )
}

fn paint_values(
    painter: &Painter,
    geo: &StepGeo,
    view: &DataView<'_>,
    values: &[i16],
    colors: &Colors,
    ppp: f32,
) {
    let top = colors.at(colors.ink, 1.0);
    let body = colors.at(colors.base, m::BODY_OPACITY);
    let g = m::BLOCK_GAP;
    let (lo, hi) = geo.window;
    match geo.style {
        DataStyle::Stack => {
            let lh = geo.level_h();
            for (i, &v) in values.iter().enumerate().take(geo.visible) {
                // In i32: the range may span all of i16.
                let k = (i32::from(v.clamp(lo, hi)) - i32::from(lo)).max(0);
                if lh < 2.0 * g + 1.0 {
                    // Too many levels for blocks: one bar with the top line.
                    if k > 0 {
                        let y = geo.py1 - k as f32 * lh;
                        painter.rect_filled(block(geo, i, y, geo.py1 - y, ppp), 0.0, body);
                        painter.rect_filled(block(geo, i, y, 1.0, ppp), 0.0, top);
                    }
                    continue;
                }
                for j in 1..=k {
                    let y = geo.py1 - j as f32 * lh;
                    let col = if j == k { top } else { body };
                    painter.rect_filled(block(geo, i, y + g, lh - g, ppp), 0.0, col);
                }
            }
        }
        DataStyle::Bipolar => {
            let zy = geo.zero_y();
            px::hline(
                painter,
                geo.x0..=geo.sx(geo.visible),
                zy,
                colors.at(color32(color::LINE_2), 1.0),
            );
            let bh = geo.block_h();
            for (i, &v) in values.iter().enumerate().take(geo.visible) {
                let k = blocks_of(v, geo.unit).min(geo.blocks);
                for j in 1..=k {
                    let y = if v > 0 {
                        zy - j as f32 * bh
                    } else {
                        zy + (j - 1) as f32 * bh
                    };
                    let col = if j == k { top } else { body };
                    painter.rect_filled(block(geo, i, y + g, bh - g, ppp), 0.0, col);
                }
            }
        }
        DataStyle::Value => {
            let rh = geo.row_h();
            // Notes have no zero to stand on (0 is C−1): no zero row, no stems.
            let zero_in = lo <= 0 && hi >= 0 && view.format != data::DataFormat::Note;
            if zero_in {
                painter.rect_filled(
                    Rect::from_min_size(
                        pos2(geo.x0, geo.row_top(0)),
                        vec2(geo.sx(geo.visible) - geo.x0, rh.max(1.0)),
                    ),
                    0.0,
                    colors.at(color32(color::TEXT_1), m::ZERO_ROW_OPACITY),
                );
            }
            let [label_w, label_gap] = m::VALUE_LABEL;
            // Rows lower than the minimum: each block keeps that height on its row's centre.
            let compressed = rh < m::VALUE_ROW_MIN;
            if geo.py1 <= geo.py0 {
                // A graph too short for a plot draws no values.
                return;
            }
            for (i, &value) in values.iter().enumerate().take(geo.visible) {
                // A value outside the display mode's range (pasted from another mode) is marked
                // on the window's edge row in the body colour, with its own number.
                let outside = value < lo || value > hi;
                let v = value.clamp(lo, hi);
                let fill = if outside { body } else { top };
                let (y, bh) = if compressed {
                    // On its row's centre, so a press on the block edits its value; the plot
                    // clips what lies past its edge.
                    let bh = m::VALUE_ROW_MIN;
                    (geo.row_top(v) + rh / 2.0 - bh / 2.0, bh)
                } else {
                    (geo.row_top(v), rh)
                };
                let cx = geo.sx(i) + geo.sw / 2.0;
                if zero_in && v != 0 {
                    let (a, b) = if v > 0 {
                        (y + bh, geo.row_top(0))
                    } else {
                        (geo.row_top(0) + rh, y)
                    };
                    // A compressed block may reach into the zero row: no stem then.
                    if a <= b {
                        px::vline(painter, cx, a..=b, colors.at(colors.dim, 1.0));
                    }
                }
                let b = block(geo, i, y + g / 2.0, bh - g, ppp);
                let b = if compressed {
                    b.intersect(geo.plot())
                } else {
                    b
                };
                painter.rect_filled(b, 0.0, fill);
                if geo.sw >= label_w {
                    let label = text(
                        painter,
                        &view.text(value),
                        &typography::VALUE_XS,
                        color32(color::TEXT_2),
                    );
                    let ly = if v >= 0 || !zero_in {
                        y - label_gap - label.size().y
                    } else {
                        y + bh + label_gap
                    };
                    let at = pos2(cx - label.size().x / 2.0, ly);
                    painter.galley(
                        snap_pos(at, ppp),
                        label,
                        colors.at(color32(color::TEXT_2), 1.0),
                    );
                }
            }
        }
        DataStyle::Rows => {
            let rh = geo.row_h();
            for r in 1..geo.rows() {
                let y = geo.py0 + r as f32 * rh;
                px::hline(
                    painter,
                    geo.x0..=geo.sx(geo.visible),
                    y,
                    colors.at(color32(color::LINE_0), 1.0),
                );
            }
            for (i, &value) in values.iter().enumerate().take(geo.visible) {
                // Outside the rows: on the edge row in the body colour.
                let fill = if value < lo || value > hi { body } else { top };
                let y = geo.row_top(value.clamp(lo, hi));
                painter.rect_filled(block(geo, i, y + g, rh - 2.0 * g, ppp), 0.0, fill);
            }
        }
    }
}

/// The steps past the length: darkened and hatched.
fn paint_hatch(painter: &Painter, geo: &StepGeo, len: usize, ppp: f32) {
    if len >= geo.visible {
        return;
    }
    let (fill, pitch, opacity) = m::HATCH;
    let area = Rect::from_min_max(
        pos2(geo.sx(len), geo.py0),
        pos2(geo.sx(geo.visible), geo.py1),
    );
    painter.rect_filled(area, 0.0, with_opacity(color32(color::SURFACE_0), fill));
    let clipped = painter.with_clip_rect(area.intersect(painter.clip_rect()));
    let col = with_opacity(color32(color::TEXT_1), opacity);
    let h = area.height();
    let mut x = area.left() - h;
    while x < area.right() {
        clipped.line_segment(
            [pos2(x, area.bottom()), pos2(x + h, area.top())],
            Stroke::new(px::line_width(ppp), col),
        );
        x += pitch;
    }
}

/// The text of the loop's label.
fn loop_label(t: crate::Lang) -> String {
    format!("\u{21bb} {}", t.ui_steps_loop())
}

/// Where the strip's labels start (x), for painting and for the release handle's hit area.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct StripLabels {
    looped: Option<f32>,
    release: Option<f32>,
    release_w: f32,
}

/// The loop's label sits after its start, the release's after its line; where they would meet,
/// the release's goes left of its line, or else the loop's moves after the release's. The
/// widths are the two labels'.
fn strip_labels(
    geo: &StepGeo,
    looped: Option<(u16, u16)>,
    release: Option<u16>,
    (loop_w, release_w): (f32, f32),
    ppp: f32,
) -> StripLabels {
    let dx = m::STRIP_LABEL[1];
    let mut loop_x = looped.map(|(a, _)| geo.marker_x(StepMarker::LoopStart, a) + dx);
    let release = release.filter(|r| usize::from(*r) <= geo.visible);
    let release_x = release.map(|r| {
        // On the painted line: snapped to the pixel grid, on the pixel's centre.
        let x = px::snap(geo.marker_x(StepMarker::Release, r), ppp) + 0.5 / ppp;
        let meets = |from: f32, lx: f32| from < lx + loop_w + dx && lx < from + release_w + dx;
        let right = x + dx;
        match loop_x {
            Some(lx) if meets(right, lx) => {
                let left = x - dx - release_w;
                if left >= geo.x0 && !meets(left, lx) {
                    left
                } else {
                    loop_x = Some(right + release_w + 2.0 * dx);
                    right
                }
            }
            _ => right,
        }
    });
    StripLabels {
        looped: loop_x,
        release: release_x,
        release_w,
    }
}

/// The marker strip: loop bracket, release line, playhead triangles and their labels.
#[allow(clippy::too_many_arguments)]
fn paint_strip(
    painter: &Painter,
    geo: &StepGeo,
    colors: &Colors,
    looped: Option<(u16, u16)>,
    release: Option<u16>,
    hot: Option<StepMarker>,
    labels: StripLabels,
    playheads: &[u16],
    look: Look,
    t: crate::Lang,
    ppp: f32,
) {
    let [label_dy, _] = m::STRIP_LABEL;
    let baseline = geo.strip_top + label_dy;
    let label = |s: &str, col: Color32| text(painter, s, &typography::VALUE_XS, col);
    let place = |g: &std::sync::Arc<egui::Galley>, x: f32| {
        // The baseline of `type.value-xs` sits at about 0.8 of its line.
        snap_pos(pos2(x, baseline - g.size().y * 0.8), ppp)
    };
    if let Some((a, b)) = looped {
        let xa = geo.marker_x(StepMarker::LoopStart, a);
        let xb = geo.marker_x(StepMarker::LoopEnd, b.min(geo.visible as u16));
        let [top, end] = m::BRACKET;
        let col = colors.at(colors.base, 1.0);
        let hot_col = color32(color::TEXT_1);
        let stroke = |c| Stroke::new(m::BRACKET_STROKE, c);
        let (y0, y1) = (geo.strip_top + top, geo.strip_top + end);
        painter.line_segment([pos2(xa, y0), pos2(xb, y0)], stroke(col));
        let start_col = if hot == Some(StepMarker::LoopStart) {
            hot_col
        } else {
            col
        };
        let end_col = if hot == Some(StepMarker::LoopEnd) {
            hot_col
        } else {
            col
        };
        painter.line_segment(
            [pos2(xa + 0.75, y0), pos2(xa + 0.75, y1)],
            stroke(start_col),
        );
        painter.line_segment([pos2(xb - 0.75, y0), pos2(xb - 0.75, y1)], stroke(end_col));
    }
    let ink = colors.at(colors.ink, 1.0);
    if let (Some(x), Some(_)) = (labels.looped, looped) {
        let g = label(&loop_label(t), ink);
        painter.galley(place(&g, x), g, ink);
    }
    if let Some(r) = release.filter(|r| usize::from(*r) <= geo.visible) {
        let x = px::snap(geo.marker_x(StepMarker::Release, r), ppp) + 0.5 / ppp;
        let col = if hot == Some(StepMarker::Release) {
            color32(color::TEXT_1)
        } else if look == Look::Normal {
            colors.at(color32(color::TEXT_2), 1.0)
        } else {
            colors.at(color32(color::TEXT_4), 1.0)
        };
        let [dash, gap] = m::RELEASE_DASH;
        painter.extend(Shape::dashed_line(
            &[pos2(x, geo.strip_top + m::RELEASE_TOP), pos2(x, geo.py1)],
            Stroke::new(px::line_width(ppp), col),
            dash,
            gap,
        ));
        if let Some(gx) = labels.release {
            let g = label(t.ui_steps_release(), col);
            painter.galley(place(&g, gx), g, col);
        }
    }
    if look == Look::Normal {
        let [w, h, gap] = m::PLAYHEAD_HEAD;
        let col = colors.at(colors.play, 1.0);
        for &step in playheads {
            let i = usize::from(step);
            if i >= geo.visible {
                continue;
            }
            let cx = geo.sx(i) + geo.sw / 2.0;
            let bottom = geo.py0 - gap;
            painter.add(Shape::convex_polygon(
                vec![
                    pos2(cx - w / 2.0, bottom - h),
                    pos2(cx + w / 2.0, bottom - h),
                    pos2(cx, bottom),
                ],
                col,
                Stroke::NONE,
            ));
        }
    }
}

/// The range labels left of the plot.
fn paint_gutter(painter: &Painter, geo: &StepGeo, view: &DataView<'_>, ppp: f32) {
    let col = color32(color::TEXT_3);
    let right = geo.x0 - m::GUTTER_LABEL_GAP;
    let put = |s: &str, center_y: f32| {
        let g = text(painter, s, &typography::VALUE_XS, col);
        let lowest = geo.rect.bottom() - g.size().y;
        if lowest < geo.strip_top {
            // A graph too short for the labels draws none.
            return;
        }
        let y = (center_y - g.size().y / 2.0).clamp(geo.strip_top, lowest);
        painter.galley(snap_pos(pos2(right - g.size().x, y), ppp), g, col);
    };
    let (lo, hi) = geo.window;
    match geo.style {
        DataStyle::Stack => {
            put(&view.text(hi), geo.py0);
            put(&view.text(lo), geo.py1);
        }
        DataStyle::Bipolar => {
            put(&view.text(hi), geo.py0);
            put(&view.text(0), geo.zero_y());
            put(&view.text(lo), geo.py1);
        }
        DataStyle::Value => {
            let rh = geo.row_h();
            put(&view.text(hi), geo.row_top(hi) + rh / 2.0);
            if lo < 0 && hi > 0 {
                put(&view.text(0), geo.row_top(0) + rh / 2.0);
            }
            put(&view.text(lo), geo.row_top(lo) + rh / 2.0);
        }
        DataStyle::Rows => {
            let rh = geo.row_h();
            for v in lo..=hi {
                put(&view.text(v), geo.row_top(v) + rh / 2.0);
            }
        }
    }
}

/// The step numbers below the plot.
fn paint_ruler(painter: &Painter, geo: &StepGeo, ppp: f32) {
    let (every, dense, above) = m::RULER_EVERY;
    let step = if geo.visible > above { dense } else { every };
    let col = color32(color::TEXT_3);
    let [dx, baseline] = m::RULER;
    for i in (0..geo.visible).step_by(step) {
        let g = text(painter, &(i + 1).to_string(), &typography::VALUE_XS, col);
        let y = geo.rect.bottom() - baseline - g.size().y * 0.8;
        painter.galley(snap_pos(pos2(geo.sx(i) + dx, y), ppp), g, col);
    }
}

fn paint_title(painter: &Painter, title: &str, rect: Rect, ppp: f32) {
    if title.is_empty() {
        return;
    }
    let col = color32(color::TEXT_3);
    let g = text(painter, title, &typography::DEVICE_GRAPH_TITLE, col);
    let [dx, dy] = TITLE_POS;
    painter.galley(
        snap_pos(pos2(rect.left() + dx, rect.top() + dy), ppp),
        g,
        col,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::widgets::device::graph::data::DataFormat;

    fn geo(view: &DataView<'_>, visible: usize) -> StepGeo {
        StepGeo::new(
            Rect::from_min_size(pos2(0.0, 0.0), vec2(476.0, 166.0)),
            view,
            visible,
            view.values,
        )
    }

    #[test]
    fn the_visible_steps_grow_in_eights_from_sixteen() {
        assert_eq!(Steps::visible_steps(6, 64), 16);
        assert_eq!(Steps::visible_steps(24, 64), 24);
        assert_eq!(Steps::visible_steps(58, 64), 64);
        assert_eq!(Steps::visible_steps(17, 64), 24);
        assert_eq!(Steps::visible_steps(10, 8), 8);
    }

    #[test]
    fn the_geometry_is_the_mockups() {
        let values = [0; 24];
        let view = DataView::new(&values, 0, 15);
        let g = geo(&view, 24);
        // `stepsSvg`: gl 24, pw = w − gl − 6, sy0 19, py0 33, py1 h − 16.
        assert_eq!(g.x0, 24.0);
        assert_eq!(g.sw, (476.0 - 30.0) / 24.0);
        assert_eq!((g.strip_top, g.py0, g.py1), (19.0, 33.0, 150.0));
    }

    #[test]
    fn the_pointer_maps_to_step_and_value_in_every_style() {
        let values = [0; 16];
        let stack = DataView::new(&values, 0, 15);
        let g = geo(&stack, 16);
        // The top of the plot is 15, the bottom 0; x picks the step.
        assert_eq!(g.at(pos2(g.sx(3) + 1.0, g.py0)), (3, 15));
        assert_eq!(g.at(pos2(g.sx(3) + 1.0, g.py1 + 20.0)), (3, 0));
        assert_eq!(g.at(pos2(-50.0, g.py0)).0, 0);
        assert_eq!(g.at(pos2(900.0, g.py0)).0, 15);
        let pitch = DataView::new(&values, -64, 63).style(DataStyle::Bipolar);
        let g = geo(&pitch, 16);
        assert_eq!((g.unit, g.blocks), (8, 8));
        assert_eq!(g.at(pos2(g.x0, g.zero_y())).1, 0);
        assert_eq!(g.at(pos2(g.x0, g.py1)).1, -64);
        assert_eq!(g.at(pos2(g.x0, g.py0)).1, 63);
        let rows = DataView::new(&values, 0, 4).style(DataStyle::Rows);
        let g = geo(&rows, 16);
        assert_eq!(g.at(pos2(g.x0, g.py0 + 1.0)).1, 0);
        assert_eq!(g.at(pos2(g.x0, g.py1 - 1.0)).1, 4);
        let arp = DataView::new(&values, -12, 127)
            .style(DataStyle::Value)
            .mode((-12, 24), DataFormat::Number);
        let g = geo(&arp, 16);
        assert_eq!(g.window, (-12, 12));
        assert_eq!(g.at(pos2(g.x0, g.py0 + 1.0)).1, 12);
        assert_eq!(g.at(pos2(g.x0, g.py1 - 1.0)).1, -12);
    }

    #[test]
    fn the_value_window_holds_zero_and_follows_the_values() {
        use DataFormat::{Note, Number};
        assert_eq!(value_window((-8, 7), &[0], Number), (-8, 7));
        assert_eq!(value_window((-12, 24), &[0, 4, 7], Number), (-12, 12));
        assert_eq!(value_window((-12, 24), &[0, 19], Number), (-5, 19));
        assert_eq!(value_window((0, 127), &[60, 64], Note), (48, 72));
        assert_eq!(value_window((0, 127), &[36], Note), (36, 60));
    }

    #[test]
    fn the_value_window_grows_to_hold_every_visible_value() {
        use DataFormat::{Note, Number};
        // Review of #434: 36 and 72 are 36 apart; a 25-row window would lose one of them.
        assert_eq!(value_window((0, 127), &[36, 72], Note), (36, 72));
        assert_eq!(value_window((0, 127), &[0, 127], Note), (0, 127));
        assert_eq!(value_window((-12, 127), &[-12, 40], Number), (-12, 40));
        // Values outside the domain do not widen it.
        assert_eq!(value_window((0, 127), &[-5, 200], Note), (0, 127));
        let mut values = [60; 16];
        values[3] = 36;
        values[9] = 72;
        let view = DataView::new(&values, -12, 127)
            .style(DataStyle::Value)
            .mode((0, 127), Note);
        let g = geo(&view, 16);
        assert_eq!(g.window, (36, 72));
        // Painting, hit testing and tooltips share the window: every value's row is a pointer
        // target that reads back that value, and its tooltip sits on that row.
        for &v in &[36, 60, 72] {
            let y = g.row_top(v) + g.row_h() / 2.0;
            assert_eq!(g.at(pos2(g.sx(3) + 1.0, y)), (3, v));
            assert_eq!(g.tip_anchor(3, v).top(), g.row_top(v));
        }
        assert!(g.row_h() >= m::VALUE_ROW_MIN, "{}", g.row_h());
        // The whole MIDI range: rows below the minimum, still one target per value's centre.
        let mut wide = [60; 16];
        wide[0] = 0;
        wide[1] = 127;
        let view = DataView::new(&wide, 0, 127)
            .style(DataStyle::Value)
            .mode((0, 127), Note);
        let g = geo(&view, 16);
        assert_eq!(g.window, (0, 127));
        assert!(g.row_h() < m::VALUE_ROW_MIN);
        for &v in &[0, 60, 127] {
            let y = g.row_top(v) + g.row_h() / 2.0;
            assert_eq!(g.at(pos2(g.x0 + 1.0, y)).1, v);
        }
    }

    #[test]
    fn markers_snap_to_step_edges() {
        let values = [0; 16];
        let view = DataView::new(&values, 0, 15);
        let g = geo(&view, 16);
        let x = g.marker_x(StepMarker::LoopStart, 5);
        assert_eq!(x, g.sx(4));
        assert_eq!(g.marker_step(StepMarker::LoopStart, x + 2.0), 5);
        let x = g.marker_x(StepMarker::LoopEnd, 8);
        assert_eq!(x, g.sx(8));
        assert_eq!(g.marker_step(StepMarker::LoopEnd, x - 2.0), 8);
    }

    #[test]
    fn ranges_as_wide_as_i16_do_not_overflow() {
        let values = [i16::MIN, 0, i16::MAX, 5];
        for (style, range) in [
            (DataStyle::Stack, (0, i16::MAX)),
            (DataStyle::Stack, (i16::MIN, i16::MAX)),
            (DataStyle::Bipolar, (i16::MIN, i16::MAX)),
            (DataStyle::Value, (i16::MIN, i16::MAX)),
            (DataStyle::Rows, (i16::MIN, i16::MAX)),
        ] {
            let view = DataView::new(&values, range.0, range.1).style(style);
            let g = geo(&view, 4);
            let (_, top) = g.at(pos2(g.x0 + 1.0, g.py0 + 0.5));
            let (_, bottom) = g.at(pos2(g.x0 + 1.0, g.py1 - 0.5));
            assert!(top >= range.0 && bottom >= range.0, "{style:?}");
            for v in values {
                let _ = g.tip_anchor(0, v.clamp(range.0, range.1));
            }
        }
        use DataFormat::{Note, Number};
        assert_eq!(value_window((i16::MIN, i16::MAX), &[0], Number), (-12, 12));
        assert_eq!(
            value_window((i16::MIN, i16::MAX), &[i16::MAX], Note),
            (i16::MAX - 24, i16::MAX)
        );
        assert_eq!(
            value_window((i16::MIN, i16::MAX), &[i16::MIN], Number),
            (i16::MIN, i16::MIN + 24)
        );
    }

    #[test]
    fn the_release_handle_covers_its_label_where_it_is_painted() {
        let values = [0; 16];
        let view = DataView::new(&values, 0, 15);
        let g = geo(&view, 16);
        let widths = (50.0, 45.0);
        let contains = |labels: &StripLabels, release: u16| {
            let hit = g.marker_hit(StepMarker::Release, release, labels);
            let x = labels.release.expect("a release label");
            hit.left() <= x && hit.right() >= x + widths.1
        };
        // Just before the loop's label: the release's goes left of its line.
        let left = strip_labels(&g, Some((6, 9)), Some(5), widths, 1.0);
        let line = g.marker_x(StepMarker::Release, 5);
        assert!(left.release.unwrap() < line, "{left:?}");
        assert!(contains(&left, 5));
        // Inside the loop near its start: the loop's label moves after the release's.
        let moved = strip_labels(&g, Some((3, 9)), Some(4), widths, 1.0);
        assert!(moved.release.unwrap() > g.marker_x(StepMarker::Release, 4));
        assert!(moved.looped.unwrap() >= moved.release.unwrap() + widths.1);
        assert!(contains(&moved, 4));
        // Apart: both after their lines.
        let apart = strip_labels(&g, Some((1, 4)), Some(12), widths, 1.0);
        assert_eq!(
            apart.looped,
            Some(g.marker_x(StepMarker::LoopStart, 1) + m::STRIP_LABEL[1])
        );
        assert!(contains(&apart, 12));
    }

    #[test]
    fn bipolar_values_off_zero_fill_at_least_one_block() {
        assert_eq!(blocks_of(i16::MIN, 4096), 8);
        assert_eq!(blocks_of(0, 8), 0);
        assert_eq!(blocks_of(3, 8), 1);
        assert_eq!(blocks_of(-64, 8), 8);
        assert_eq!(blocks_of(17, 8), 3);
    }
}
