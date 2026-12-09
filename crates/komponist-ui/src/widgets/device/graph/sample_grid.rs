//! `graph::sample_grid` (#425, Pixel proposal §6.2, mockup `05-wave-chip`, internal notes): one
//! period of a device-data array as an n × m grid, n samples by m levels (the array's range).
//!
//! **Drawing** (metrics in [`m`]): `surface.1` ground, the title top left, a 1 px `line.1` dot in
//! every cell (cells of at least 3 px), and per sample the cells from the lowest level up to its
//! value: the top cell the track's `ink`, the others its `base` at 50 %. The sample under the
//! pointer gets a `text.1` column tint and an outline around its value's cell. A drawable grid
//! shows its size („32 × 16“) top right. The device supplies the values for every shape; the
//! grid is drawable only while the array is editable (owner decision Q-D).
//!
//! **Operation**: the editing of [`super::data`] while editable; display only otherwise.
//!
//! **AccessKit**: a group named after the graph and one `Slider` per sample („Probe 12, 13“),
//! disabled while the array is read-only.

use egui::{Color32, Id, Pos2, Rect, Response, Role, Sense, Ui, Vec2, WidgetInfo, pos2, vec2};
use komponist_tokens::egui_support::color32;
use komponist_tokens::typography;
use komponist_tokens::{TrackPalette, color, radius};

use super::Look;
use super::data::{self, DataEdit, DataView, Geometry, Templates};
use super::steps::snap_pos;
use crate::widgets::metrics::device::graph::{TITLE_POS, sample_grid as m};
use crate::{focus, fonts, px};

/// The result of [`SampleGrid::show`].
pub struct SampleGridOutput {
    /// The graph's response.
    pub response: Response,
    /// The edit for the device.
    pub edit: Option<DataEdit>,
}

/// The sample grid.
pub struct SampleGrid<'a> {
    view: DataView<'a>,
    title: &'a str,
    size: Vec2,
    palette: &'a TrackPalette,
    look: Look,
    templates: Option<Templates<'a>>,
    description: Option<&'a str>,
    hovered: Option<usize>,
    id: Option<Id>,
}

impl<'a> SampleGrid<'a> {
    /// A grid of `size` px for `view` (its range gives the levels), titled `title` (also its
    /// accessible name), in the colours of `palette`.
    pub fn new(view: DataView<'a>, title: &'a str, size: Vec2, palette: &'a TrackPalette) -> Self {
        Self {
            view,
            title,
            size,
            palette,
            look: Look::Normal,
            templates: None,
            description: None,
            hovered: None,
            id: None,
        }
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

    /// Shows sample `i` as hovered (stills and tests).
    #[must_use]
    pub fn hovered(mut self, i: Option<usize>) -> Self {
        self.hovered = i;
        self
    }

    /// The id the grid keeps its stroke and focus under.
    #[must_use]
    pub fn id(mut self, id: Id) -> Self {
        self.id = Some(id);
        self
    }

    /// Draws the grid and handles input.
    pub fn show(self, ui: &mut Ui) -> SampleGridOutput {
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
        let geo = GridGeo::new(rect, &self.view);
        let names =
            |i: usize, v: &str| (t.ui_steps_sample(i + 1, v), t.ui_steps_sample_tip(i + 1, v));
        let run = data::run(
            ui,
            id,
            &area,
            &geo,
            &self.view,
            &data::Input {
                live,
                len: self.view.values.len(),
                name: self.title,
                templates: self.templates,
                names: &names,
                hovered: self.hovered,
            },
        );

        // --- Drawing.
        let painter = ui.painter().with_clip_rect(rect);
        let ppp = ui.pixels_per_point();
        crate::widgets::surface::well(ui.painter(), rect, radius::M, color32(color::WELL));
        let normal = self.look == Look::Normal;
        let (ink, base) = if normal {
            (color32(self.palette.ink), color32(self.palette.base))
        } else {
            (color32(color::TEXT_4), color32(color::TEXT_4))
        };
        let body = with_opacity(base, m::BODY_OPACITY);
        let (cw, ch) = (geo.cw, geo.ch);
        if cw >= m::DOT_MIN_CELL && ch >= m::DOT_MIN_CELL {
            let dot = color32(color::LINE_1);
            for c in 0..geo.n {
                for level in geo.lo..=geo.hi {
                    let center = geo.cell(c, level).center();
                    let p = snap_pos(center, ppp);
                    painter.rect_filled(
                        Rect::from_min_size(p, Vec2::splat(1.0 / ppp.max(1.0))),
                        0.0,
                        dot,
                    );
                }
            }
        }
        if let Some(i) = run.hovered.filter(|i| *i < geo.n) {
            let col = with_opacity(color32(color::TEXT_1), m::HOVER_OPACITY);
            painter.rect_filled(geo.column(i), 0.0, col);
        }
        let g = m::CELL_GAP;
        for (c, &v) in run.shown.iter().enumerate().take(geo.n) {
            let v = v.clamp(geo.lo, geo.hi);
            if ch >= 2.0 * g + 1.0 {
                for level in geo.lo..=v {
                    let cell = geo.cell(c, level).shrink(g / 2.0);
                    let col = if level == v { ink } else { body };
                    painter.rect_filled(px::snap_rect(cell, ppp), 0.0, col);
                }
            } else {
                // Too many levels for cells: one bar with the top line.
                let top = geo.cell(c, v).top();
                let x = geo.column(c).x_range().shrink(g / 2.0);
                painter.rect_filled(
                    px::snap_rect(Rect::from_x_y_ranges(x, top..=geo.bottom), ppp),
                    0.0,
                    body,
                );
                px::hline(&painter, x, top, ink);
            }
        }
        if let Some(i) = run.hovered.filter(|i| *i < geo.n)
            && let Some(&v) = run.shown.get(i)
        {
            px::outline(
                &painter,
                geo.cell(i, v.clamp(geo.lo, geo.hi)),
                0.0,
                0.0,
                color32(color::TEXT_1),
            );
        }
        let [dx, dy] = TITLE_POS;
        if !self.title.is_empty() {
            let col = color32(color::TEXT_3);
            let g = painter.layout_job(fonts::layout_job(
                self.title,
                &typography::DEVICE_GRAPH_TITLE,
                col,
            ));
            painter.galley(
                snap_pos(pos2(rect.left() + dx, rect.top() + dy), ppp),
                g,
                col,
            );
        }
        if self.view.editable && !disabled {
            let col = color32(color::TEXT_3);
            let note = t.ui_steps_size(geo.n, geo.levels());
            let g = painter.layout_job(fonts::layout_job(&note, &typography::VALUE_XS, col));
            let [right, baseline] = m::SIZE_NOTE;
            let at = pos2(
                rect.right() - right - g.size().x,
                rect.top() + baseline - g.size().y * 0.8,
            );
            painter.galley(snap_pos(at, ppp), g, col);
        }
        if focus::is_visible(ui.ctx())
            && let Some(i) = run.focused
        {
            focus::paint_ring(ui.painter(), geo.column(i), 0.0);
        }
        SampleGridOutput {
            response: area,
            edit: run.edit,
        }
    }
}

/// `c` at `opacity` (multiplied with its own alpha).
fn with_opacity(c: Color32, opacity: f32) -> Color32 {
    let a = (f32::from(c.a()) * opacity).round() as u8;
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a)
}

/// Where the cells are.
struct GridGeo {
    x0: f32,
    top: f32,
    bottom: f32,
    cw: f32,
    ch: f32,
    n: usize,
    lo: i16,
    hi: i16,
}

impl GridGeo {
    fn new(rect: Rect, view: &DataView<'_>) -> Self {
        let [left, top, right, bottom] = m::PAD;
        let (lo, hi) = view.range;
        let n = view.values.len().max(1);
        // In i32: the range may span all of i16.
        let levels = (i32::from(hi) - i32::from(lo) + 1).max(1) as f32;
        let (x0, y0) = (rect.left() + left, rect.top() + top);
        let pw = (rect.width() - left - right).max(1.0);
        let ph = (rect.height() - top - bottom).max(1.0);
        Self {
            x0,
            top: y0,
            bottom: y0 + ph,
            cw: pw / n as f32,
            ch: ph / levels,
            n: view.values.len(),
            lo,
            hi,
        }
    }

    fn levels(&self) -> usize {
        (i32::from(self.hi) - i32::from(self.lo) + 1).max(1) as usize
    }

    fn cell(&self, c: usize, level: i16) -> Rect {
        let row = (i32::from(self.hi) - i32::from(level)) as f32;
        Rect::from_min_size(
            pos2(self.x0 + c as f32 * self.cw, self.top + row * self.ch),
            vec2(self.cw, self.ch),
        )
    }
}

impl Geometry for GridGeo {
    fn visible(&self) -> std::ops::Range<usize> {
        0..self.n
    }

    fn plot(&self) -> Rect {
        Rect::from_min_max(
            pos2(self.x0, self.top),
            pos2(self.x0 + self.n as f32 * self.cw, self.bottom),
        )
    }

    fn column(&self, i: usize) -> Rect {
        Rect::from_min_size(
            pos2(self.x0 + i as f32 * self.cw, self.top),
            vec2(self.cw, self.bottom - self.top),
        )
    }

    fn at(&self, pos: Pos2) -> (usize, i16) {
        let c = ((pos.x - self.x0) / self.cw).floor() as i64;
        let c = c.clamp(0, self.n.max(1) as i64 - 1) as usize;
        let row = ((pos.y - self.top) / self.ch).floor() as i32;
        let v = i32::from(self.hi) - row;
        (c, v.clamp(i32::from(self.lo), i32::from(self.hi)) as i16)
    }

    fn tip_anchor(&self, i: usize, v: i16) -> Rect {
        self.cell(i, v.clamp(self.lo, self.hi))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_grid_is_the_mockups_and_maps_the_pointer() {
        let values = [8; 32];
        let view = DataView::new(&values, 0, 15);
        let g = GridGeo::new(
            Rect::from_min_size(pos2(0.0, 0.0), vec2(236.0, 98.0)),
            &view,
        );
        // `waveSvg`: x0 6, y0 20, pw = w − 12, ph = h − 26, 32 × 16 cells.
        assert_eq!((g.x0, g.top, g.bottom), (6.0, 20.0, 92.0));
        assert_eq!(g.cw, 224.0 / 32.0);
        assert_eq!(g.ch, 72.0 / 16.0);
        assert_eq!(g.levels(), 16);
        assert_eq!(g.at(pos2(7.0, 21.0)), (0, 15));
        assert_eq!(g.at(pos2(229.0, 91.0)), (31, 0));
        assert_eq!(g.at(pos2(500.0, -40.0)), (31, 15));
        assert_eq!(g.cell(0, 15).top(), 20.0);
        // The whole i16 range: 65 536 levels, no overflow.
        let one = [0];
        let all = DataView::new(&one, i16::MIN, i16::MAX);
        let g = GridGeo::new(Rect::from_min_size(pos2(0.0, 0.0), vec2(236.0, 98.0)), &all);
        assert_eq!(g.levels(), 65_536);
        assert_eq!(g.cell(0, i16::MAX).top(), 20.0);
        assert_eq!(g.at(pos2(7.0, 20.0)).1, i16::MAX);
        assert_eq!(g.at(pos2(7.0, 92.5)).1, i16::MIN);
    }
}
