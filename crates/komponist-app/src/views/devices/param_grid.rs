//! The parameter grid of a device card (#460, [`WidgetKind::ParamGrid`]): parameters in named rows
//! and columns, as the FM routing of the Hexa parity proposal draws them (mockup `4-matrix`,
//! internal notes). Nothing in it is particular to Hexa: the layout names the rows, the columns,
//! the kinds of cells and the selection the rows pick.
//!
//! The grid is a `surface.1` panel (`radius.m`) with its title at the top left
//! (`type.graph-title`, the title parameter's value text in it), the column titles above the cells
//! (`type.value-xs`, `text.2`, centred), the row names left of them (`type.value-xxs`, `text.2`) and
//! a [`GridCell`] per filled slot: filled in the track colour, or in `text.2` for a neutral kind,
//! its text the value without its unit after the kind's mark („4“, „FB 20“, „FB“ at 0) or, for a
//! Boolean, „an“ while it is on.
//!
//! The row of the selected entry of the grid's selection has an accent outline; a click on a row
//! name, or a cell taking the focus, selects its row. The arrow keys move the focus from cell to
//! cell, over empty slots.
//!
//! AccessKit: a cell is named after its kind, row and column, with the value text („Op 2 → Op 1,
//! 4 %“, „Feedback Op 6, 20 %“); a Boolean one is a check box („Op 1 hörbar“). A row name is a
//! radio button that is selected with its row.
//!
//! [`WidgetKind::ParamGrid`]: super::layout::WidgetKind::ParamGrid

use egui::{Id, Pos2, Rect, Role, Sense, Ui, WidgetInfo, vec2};
use komponist_model::params::{ParamContext, ParamKind};
use komponist_tokens::egui_support::color32;
use komponist_tokens::typography::{self, TypeStyle};
use komponist_tokens::{TrackPalette, color, radius};
use komponist_ui::widgets::device::grid_cell::{self, Content, GridCell};
use komponist_ui::{fonts, px};

use super::cells::{select_index, selected_index, split_unit, touch};
use super::layout::GridBinding;
use super::metrics::param_grid as m;
use super::model::{Card, Param};
use crate::actions::Action;

/// Draws `text` in `style` and `colour`, its centre at `pos` (`centred`) or its left edge at
/// `pos.x`, vertically centred on `pos.y`.
fn text(ui: &Ui, pos: Pos2, text: &str, style: &TypeStyle, colour: [u8; 4], centred: bool) {
    let painter = ui.painter();
    let galley = painter.layout_job(fonts::layout_job(text, style, egui::Color32::PLACEHOLDER));
    let ppp = ui.pixels_per_point();
    let x = if centred {
        pos.x - galley.size().x / 2.0
    } else {
        pos.x
    };
    let y = pos.y - galley.size().y / 2.0;
    painter.galley(
        egui::pos2(px::snap(x, ppp), px::snap(y, ppp)),
        galley,
        color32(colour),
    );
}

/// The cell in row `r`, column `c` of `card`'s grid at `cell` of its page.
fn cell_id(card: &Card, (col, row): (u8, u8), r: usize, c: usize) -> Id {
    Id::NULL.with((
        "komponist_param_grid_cell",
        card.device.0,
        card.page,
        col,
        row,
        r,
        c,
    ))
}

/// What a cell shows of value text `value`: the number without its unit („4 %“ → „4“), after the
/// kind's `mark` („FB 20“); nothing at the lowest value but the mark.
fn cell_text(value: &str, mark: Option<&str>, lowest: bool) -> String {
    let number = if lowest {
        ""
    } else {
        split_unit(value, true).0
    };
    match (mark, number.is_empty()) {
        (Some(mark), true) => mark.to_owned(),
        (Some(mark), false) => format!("{mark} {number}"),
        (None, _) => number.to_owned(),
    }
}

/// The next filled slot from row `r`, column `c` in direction `(dc, dr)`, over empty slots.
fn neighbour(
    grid: &GridBinding,
    (r, c): (usize, usize),
    (dc, dr): (i32, i32),
) -> Option<(usize, usize)> {
    let (mut r, mut c) = (r as i32, c as i32);
    loop {
        r += dr;
        c += dc;
        let row = grid.cells.get(usize::try_from(r).ok()?)?;
        if row.get(usize::try_from(c).ok()?)?.is_some() {
            return Some((r as usize, c as usize));
        }
    }
}

/// Draws the grid `grid` of `card` in `rect` (the cell at `col`, `row` of its page); `ctx` holds
/// the selections of a card without a native layout.
#[allow(clippy::too_many_arguments)]
pub(super) fn draw(
    cu: &mut Ui,
    out: &mut Vec<Action>,
    card: &Card,
    palette: &TrackPalette,
    grid: &GridBinding,
    ctx: &ParamContext,
    cell: (u8, u8),
    rect: Rect,
) {
    px::fill(cu.painter(), rect, radius::M, color32(color::SURFACE_1));
    let title_value = grid
        .title_param
        .as_ref()
        .and_then(|id| card.param(id))
        .map(|p| p.text_at(p.value));
    let [tx, ty] = komponist_ui::widgets::metrics::device::graph::TITLE_POS;
    {
        let painter = cu.painter().with_clip_rect(rect);
        let galley = painter.layout_job(fonts::layout_job(
            &grid.title(title_value.as_deref()),
            &typography::GRAPH_TITLE,
            color32(color::TEXT_2),
        ));
        let ppp = cu.pixels_per_point();
        painter.galley(
            egui::pos2(
                px::snap(rect.left() + tx, ppp),
                px::snap(rect.top() + ty, ppp),
            ),
            galley,
            color32(color::TEXT_2),
        );
    }

    let rows = grid.rows.len();
    let columns = grid.columns.len();
    let left = rect.left() + m::COLUMNS_X;
    let top = rect.top() + m::ROWS_Y;
    let cw = (rect.right() - m::PAD - left) / columns.max(1) as f32;
    let rh = (rect.bottom() - m::PAD - top) / rows.max(1) as f32;
    for (c, column) in grid.columns.iter().enumerate() {
        text(
            cu,
            egui::pos2(left + (c as f32 + 0.5) * cw, rect.top() + m::COLUMN_TITLE_Y),
            &column.label,
            &typography::VALUE_XS,
            color::TEXT_2,
            true,
        );
    }

    let selected = grid
        .select
        .as_deref()
        .map(|key| (key, selected_index(cu.ctx(), card, ctx, key, rows)));
    let mut select = None;
    let mut focus = None;
    for (r, (row_name, slots)) in grid.rows.iter().zip(&grid.cells).enumerate() {
        let y = top + r as f32 * rh;
        let row_rect =
            Rect::from_min_max(egui::pos2(rect.left(), y), egui::pos2(rect.right(), y + rh));
        let is_selected = selected.is_some_and(|(_, s)| s == r);
        if is_selected {
            let outline = Rect::from_min_max(
                egui::pos2(rect.left() + m::SELECTED_INSET_X, y + m::SELECTED_INSET_Y),
                egui::pos2(
                    rect.right() - m::SELECTED_INSET_X,
                    y + rh - m::SELECTED_INSET_Y,
                ),
            );
            komponist_ui::state::paint_select_ring(cu.painter(), outline, radius::S);
        }
        text(
            cu,
            egui::pos2(rect.left() + m::ROW_NAME_X, row_rect.center().y),
            row_name,
            &typography::VALUE_XXS,
            color::TEXT_2,
            false,
        );
        if selected.is_some() {
            // The row name selects its row.
            let name_rect = Rect::from_min_max(row_rect.min, egui::pos2(left, row_rect.bottom()));
            let response = cu.interact(
                name_rect,
                Id::NULL.with(("komponist_param_grid_row", card.device.0, cell, r)),
                Sense::click(),
            );
            if response.clicked() {
                select = Some(r);
            }
            response.widget_info(|| {
                let mut info = WidgetInfo::labeled(Role::RadioButton, true, row_name);
                info.selected = Some(is_selected);
                info
            });
        }
        for (c, slot) in slots.iter().enumerate() {
            let Some(slot) = slot else {
                continue;
            };
            let Some(p) = card.param(&slot.param) else {
                continue;
            };
            let kind = grid.kinds.get(usize::from(slot.kind));
            let x = left + c as f32 * cw;
            let cell_rect = Rect::from_min_size(
                egui::pos2(x + m::CELL_INSET_X, y + m::CELL_INSET_Y),
                vec2(cw - 2.0 * m::CELL_INSET_X, rh - 2.0 * m::CELL_INSET_Y),
            );
            let id = cell_id(card, cell, r, c);
            let response = draw_cell(cu, out, card, palette, grid, (r, c), p, id, cell_rect, kind);
            if response.gained_focus() {
                select = Some(r);
            }
            if let Some(step) = grid_cell::arrow(cu, &response) {
                focus = neighbour(grid, (r, c), step);
            }
        }
    }
    if let Some((r, c)) = focus {
        // egui reports no gained focus for a request it fulfils in the same pass.
        select = Some(r);
        cu.memory_mut(|mem| mem.request_focus(cell_id(card, cell, r, c)));
    }
    // The selected row too: its option goes again to the selectors linked with the selection
    // (hexa's envelope dropdown may show a modulation envelope meanwhile).
    if let (Some((key, _)), Some(r)) = (selected, select) {
        select_index(cu.ctx(), card, key, r);
    }
}

/// One cell: parameter `p` of the slot in row `r`, column `c`.
#[allow(clippy::too_many_arguments)]
fn draw_cell(
    cu: &mut Ui,
    out: &mut Vec<Action>,
    card: &Card,
    palette: &TrackPalette,
    grid: &GridBinding,
    (r, c): (usize, usize),
    p: &Param,
    id: Id,
    rect: Rect,
    kind: Option<&super::layout::GridKind>,
) -> egui::Response {
    let t = komponist_ui::lang(cu.ctx());
    let info = &p.info;
    let switch = !matches!(info.kind, ParamKind::Float { .. });
    let mut value = info.to_normalized(p.value);
    let spoken = p.text_at(p.value);
    let name = grid.cell_name(r, c);
    let lowest = value <= 0.0;
    let mark = kind.and_then(|kind| kind.mark.as_deref());
    let (content, shown, label) = if switch {
        let shown = if lowest {
            String::new()
        } else {
            t.devices_param_grid_on().to_owned()
        };
        (Content::Switch, shown, name)
    } else {
        let label = t.devices_param_grid_cell(&name, &spoken);
        (Content::Level, cell_text(&spoken, mark, lowest), label)
    };
    let fill = if kind.is_some_and(|kind| kind.neutral) {
        color32(color::TEXT_2)
    } else {
        color32(palette.base)
    };
    let response = cu.put(
        rect,
        GridCell::new(id, &mut value, content, label, shown, spoken, fill)
            .default_value(info.default_normalized()),
    );
    touch(
        cu,
        out,
        card,
        p,
        &response,
        None,
        false,
        response.changed().then(|| info.to_plain(value)),
    );
    response
}

#[cfg(test)]
mod tests {
    use super::super::layout::{GridCell as Slot, GridColumn, GridKind};
    use super::*;

    #[test]
    fn a_cell_shows_its_number_after_its_mark() {
        assert_eq!(cell_text("4 %", None, false), "4");
        assert_eq!(cell_text("4%", None, false), "4");
        assert_eq!(cell_text("20 %", Some("FB"), false), "FB 20");
        assert_eq!(cell_text("0 %", Some("FB"), true), "FB");
        assert_eq!(cell_text("0 %", None, true), "");
        assert_eq!(cell_text("1.5 st", None, false), "1.5");
    }

    #[test]
    fn the_arrows_skip_empty_slots_and_stop_at_the_edge() {
        let slot = |n: &str| {
            Some(Slot {
                param: komponist_model::params::ParamId::new(n),
                kind: 0,
            })
        };
        let grid = GridBinding {
            label: String::new(),
            title_param: None,
            rows: vec!["A".into(), "B".into()],
            columns: (0..3)
                .map(|_| GridColumn {
                    label: String::new(),
                    name: None,
                })
                .collect(),
            kinds: vec![GridKind {
                name: "{row}".into(),
                mark: None,
                neutral: false,
            }],
            cells: vec![
                vec![slot("a"), None, slot("c")],
                vec![None, slot("e"), slot("f")],
            ],
            select: None,
        };
        assert_eq!(neighbour(&grid, (0, 0), (1, 0)), Some((0, 2)));
        assert_eq!(neighbour(&grid, (0, 2), (1, 0)), None);
        assert_eq!(neighbour(&grid, (0, 0), (0, 1)), None);
        assert_eq!(neighbour(&grid, (1, 2), (0, -1)), Some((0, 2)));
        assert_eq!(neighbour(&grid, (1, 1), (-1, 0)), None);
    }
}
