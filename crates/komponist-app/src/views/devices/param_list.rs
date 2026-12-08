//! The parameter list of a device card (#462, [`WidgetKind::ParamList`]): rows of parameters,
//! one per column, as the modulation matrix of the Hexa parity proposal draws them (mockup
//! `4-matrix`, internal notes). Nothing in it is particular to Hexa: the layout names the rows,
//! the columns and the value tables.
//!
//! The list is a `surface.1` panel (`radius.m`) with its title at the top left
//! (`type.graph-title`), a switch between pages of [`ListBinding::visible`] rows at the top right
//! (only with more rows than that), the column titles (`type.value-xs`, `text.3`) and a `line.0`
//! under them, then the rows, 20 high with a `line.0` between them: the row number
//! (`type.value-xxs`, `text.3`), a [`TreeDropdown`] per choice column over the parameter's value
//! table and a [`BipolarBar`] per bipolar column with its value right of it (`type.value-xxs`).
//!
//! A row whose first parameter is at its lowest value is empty: it shows only „—“ in its first
//! column (a bare field), and choosing a value there fills it. Choosing the lowest value („—
//! (keine)“) in the first column of a filled row resets every parameter of the row, one undo step.
//! A bipolar column shows its value in the unit of the entry its `unit_from` column has („+2.00
//! st“ towards a pitch), else in percent („+45 %“).
//!
//! AccessKit: every row is a group named „Route 3: Velocity → Op 2 · Level, +45 %“ (the list's
//! [`ListBinding::describe`]), an empty one „Route 7: leer“; each control is named after its row
//! and column („Route 3 · Ziel“).
//!
//! [`WidgetKind::ParamList`]: super::layout::WidgetKind::ParamList

use egui::{Id, Pos2, Rect, Role, Sense, Ui, WidgetInfo, vec2};
use komponist_i18n::Lang;
use komponist_model::params::Unit;
use komponist_tokens::egui_support::color32;
use komponist_tokens::typography::{self, TypeStyle};
use komponist_tokens::{TrackPalette, color, radius};
use komponist_ui::widgets::device::bipolar::BipolarBar;
use komponist_ui::widgets::device::choice::{Segment, SegmentOption};
use komponist_ui::widgets::metrics::param_list::{FIELD_H, FIELD_PADDING_X};
use komponist_ui::widgets::tree_menu::{TreeDropdown, TreeGroup, TreeItem};
use komponist_ui::{fonts, px};

use super::cells::{begin_param, set, touch};
use super::layout::{ListBinding, ListKind, ValueTable};
use super::metrics::param_list as m;
use super::model::{Card, Param};
use crate::actions::{Action, EditAction};
use crate::views::gesture::abandon_gesture;

/// The menu entries and groups of a value table, built once per pass and table.
struct Menu<'t> {
    table: &'t ValueTable,
    items: Vec<TreeItem<'t>>,
    groups: Vec<TreeGroup<'t>>,
}

impl<'t> Menu<'t> {
    fn of(table: &'t ValueTable) -> Self {
        Self {
            table,
            items: (0..table.entries.len())
                .map(|e| TreeItem {
                    label: table.menu_label(e).unwrap_or_default(),
                    group: table.entries[e].group.map(usize::from),
                })
                .collect(),
            groups: table
                .groups
                .iter()
                .map(|g| TreeGroup {
                    label: &g.label,
                    parent: g.parent.map(usize::from),
                })
                .collect(),
        }
    }
}

/// The entry of table parameter `p` (its plain value counted from its lowest).
fn entry_of(p: &Param, entries: usize) -> usize {
    let (min, _) = p.info.range();
    ((p.value - min).round().max(0.0) as usize).min(entries.saturating_sub(1))
}

/// The largest magnitude of a bipolar parameter (its range is symmetric around zero).
fn reach(p: &Param) -> f64 {
    let (min, max) = p.info.range();
    min.abs().max(max.abs()).max(f64::EPSILON)
}

/// The text of a depth: `share` (−1 … +1) of `unit`'s range („+2.00 st“, „+24.0 st“), or of 100
/// percent („+45 %“); signed, with the real minus. A percent unit's `max` is a fraction, as in the
/// layout contract: 1.0 is 100 %.
pub(super) fn depth_text(lang: Lang, share: f64, unit: Option<(f64, Unit)>) -> String {
    let (value, symbol, decimals) = match unit {
        Some((max, unit)) => {
            let scale = if unit == Unit::Percent { 100.0 } else { 1.0 };
            let value = share * max * scale;
            let decimals = if value.abs() < 10.0 {
                2
            } else if value.abs() < 100.0 {
                1
            } else {
                0
            };
            (value, unit_symbol(unit, lang), decimals)
        }
        None => (share * 100.0, lang.value_percent().to_owned(), 0),
    };
    let number = format!("{:.*}", decimals, value.abs());
    let zero = number.bytes().all(|b| b == b'0' || b == b'.');
    let sign = if zero {
        String::new()
    } else if value < 0.0 {
        komponist_model::format::MINUS.to_string()
    } else {
        "+".to_owned()
    };
    format!("{sign}{number}{symbol}")
}

/// What follows the number of a value in `unit`, with its space (the model's value texts).
fn unit_symbol(unit: Unit, lang: Lang) -> String {
    match unit {
        Unit::None => String::new(),
        Unit::Percent => lang.value_percent().to_owned(),
        Unit::Hz => " Hz".into(),
        Unit::Ms => " ms".into(),
        Unit::S => " s".into(),
        Unit::Db | Unit::DbWidth => " dB".into(),
        Unit::Semitones => " st".into(),
        Unit::Cents => " ct".into(),
        Unit::Octaves => " oct".into(),
        Unit::Ratio => ":1".into(),
        Unit::Meters => " m".into(),
    }
}

/// The x range of every column between `left` and `right`, by weight. A column its weight would
/// make narrower than [`m::MIN_COLUMN_W`] gets that width, the others share the rest.
fn column_spans(list: &ListBinding, left: f32, right: f32) -> Vec<(f32, f32)> {
    let weights: Vec<f32> = list.columns.iter().map(|c| f32::from(c.weight)).collect();
    widths(&weights, right - left)
        .into_iter()
        .scan(left, |x, w| {
            let span = (*x, *x + w);
            *x += w + m::COLUMN_GAP;
            Some(span)
        })
        .collect()
}

/// The widths of columns of `weights` in `room`, gaps left out.
fn widths(weights: &[f32], room: f32) -> Vec<f32> {
    let n = weights.len();
    let room = (room - m::COLUMN_GAP * n.saturating_sub(1) as f32).max(0.0);
    let least = m::MIN_COLUMN_W.min(room / n.max(1) as f32);
    let mut fixed = vec![false; n];
    let unit = loop {
        let free: f32 = (0..n).filter(|&i| !fixed[i]).map(|i| weights[i]).sum();
        let held = least * fixed.iter().filter(|&&f| f).count() as f32;
        let unit = ((room - held) / free.max(1.0)).max(0.0);
        let mut more = false;
        for i in 0..n {
            if !fixed[i] && weights[i] * unit < least {
                fixed[i] = true;
                more = true;
            }
        }
        if !more {
            break unit;
        }
    };
    (0..n)
        .map(|i| {
            if fixed[i] {
                least.floor()
            } else {
                (weights[i] * unit).floor()
            }
        })
        .collect()
}

/// Width of a depth's readout (`type.value-xxs`).
fn text_width(ui: &Ui, text: &str) -> f32 {
    let job = fonts::layout_job(text, &typography::VALUE_XXS, egui::Color32::PLACEHOLDER);
    ui.painter().layout_job(job).size().x
}

/// The width of a depth bar in a column `column` wide whose readout is `readout` wide, and
/// whether the readout shows right of it. The bar keeps its width while both fit; in a narrower
/// column it shrinks, down to [`m::DEPTH_BAR_MIN_W`], and below that it takes the column alone
/// (its value stays with the bar's AccessKit node and the row's name).
fn depth_fit(column: f32, readout: f32) -> (f32, bool) {
    let room = column - readout - m::DEPTH_TEXT_GAP;
    if room >= m::DEPTH_BAR_MIN_W {
        (
            komponist_ui::widgets::metrics::device::bipolar::WIDTH.min(room),
            true,
        )
    } else {
        (
            komponist_ui::widgets::metrics::device::bipolar::WIDTH.min(column.max(0.0)),
            false,
        )
    }
}

fn text(ui: &Ui, pos: Pos2, text: &str, style: &TypeStyle, colour: [u8; 4], right: bool) {
    let painter = ui.painter();
    let galley = painter.layout_job(fonts::layout_job(text, style, egui::Color32::PLACEHOLDER));
    let ppp = ui.pixels_per_point();
    let x = if right {
        pos.x - galley.size().x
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

/// The page of rows `card`'s list at `cell` of the card's page shows, kept in egui memory: two
/// lists at the same cell of different pages keep their own.
fn page_id(card: &Card, (col, row): (u8, u8)) -> Id {
    Id::NULL.with((
        "komponist_param_list_page",
        card.device.0,
        card.page,
        col,
        row,
    ))
}

/// The field (dropdown or depth bar) of row `r`, column `c` of `card`'s list at `cell`: the same
/// ID however many rows above it are empty.
fn field_id(card: &Card, (col, row): (u8, u8), r: usize, c: usize) -> Id {
    Id::NULL.with((
        "komponist_param_list_cell",
        card.device.0,
        card.page,
        col,
        row,
        r,
        c,
    ))
}

/// Draws the list `list` of `card` in `rect` (the cell at `col`, `row` of its page).
#[allow(clippy::too_many_arguments)]
pub(super) fn draw(
    cu: &mut Ui,
    out: &mut Vec<Action>,
    card: &Card,
    palette: &TrackPalette,
    list: &ListBinding,
    cell: (u8, u8),
    rect: Rect,
) {
    let t = komponist_ui::lang(cu.ctx());
    px::fill(cu.painter(), rect, radius::M, color32(color::SURFACE_1));
    let [tx, ty] = komponist_ui::widgets::metrics::device::graph::TITLE_POS;
    {
        let painter = cu.painter().with_clip_rect(rect);
        let galley = painter.layout_job(fonts::layout_job(
            &list.label,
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

    // The switch between pages of rows.
    let visible = usize::from(list.visible.max(1));
    let pages = list.rows.len().div_ceil(visible).max(1);
    let id = page_id(card, cell);
    let mut page: usize = cu.data(|d| d.get_temp(id)).unwrap_or(0).min(pages - 1);
    let before = page;
    if pages > 1 {
        let names: Vec<String> = (0..pages)
            .map(|p| {
                let first = p * visible + 1;
                let last = ((p + 1) * visible).min(list.rows.len());
                t.devices_param_list_rows(first, last)
            })
            .collect();
        let options: Vec<SegmentOption<'_>> =
            names.iter().map(|n| SegmentOption::text(n)).collect();
        let width = m::SWITCH_PAGE_W * pages as f32 + 2.0;
        let [right, top] = m::SWITCH_POS;
        let at = Rect::from_min_size(
            egui::pos2(rect.right() - right - width, rect.top() + top),
            vec2(
                width,
                komponist_ui::widgets::metrics::device::COMPACT_SEGMENT_TRACK_H,
            ),
        );
        cu.put(
            at,
            Segment::new(t.devices_param_list_pages(), &options, &mut page).compact(width),
        );
        cu.data_mut(|d| d.insert_temp(id, page));
        if page != before {
            // The rows of the page left are no longer drawn: a list one of them had open closes.
            for r in before * visible..((before + 1) * visible).min(list.rows.len()) {
                for c in 0..list.columns.len() {
                    TreeDropdown::close(cu.ctx(), field_id(card, cell, r, c));
                }
            }
        }
    }

    // Column titles.
    let left = rect.left() + m::COLUMNS_X;
    let right = rect.right() - m::PAD_RIGHT;
    let spans = column_spans(list, left, right);
    let title_y = rect.top() + m::COLUMN_TITLE_TOP + typography::VALUE_XS.line_height / 2.0;
    text(
        cu,
        egui::pos2(rect.left() + m::NUMBER_X, title_y),
        "#",
        &typography::VALUE_XS,
        color::TEXT_3,
        false,
    );
    for (column, &(x, _)) in list.columns.iter().zip(&spans) {
        let x = match column.kind {
            ListKind::Choice => x + FIELD_PADDING_X,
            ListKind::Bipolar { .. } => x,
        };
        text(
            cu,
            egui::pos2(x, title_y),
            &column.label,
            &typography::VALUE_XS,
            color::TEXT_3,
            false,
        );
    }
    let line = |ui: &Ui, y: f32| {
        px::hline(
            ui.painter(),
            rect.left() + m::LINE_INSET..=rect.right() - m::LINE_INSET,
            y,
            color32(color::LINE_0),
        );
    };
    line(cu, rect.top() + m::HEADER_H);

    let mut menus: Vec<Menu<'_>> = Vec::new();
    let first = page * visible;
    let shown = (first..(first + visible).min(list.rows.len())).collect::<Vec<_>>();
    for (i, &r) in shown.iter().enumerate() {
        let top = rect.top() + m::HEADER_H + i as f32 * m::ROW_H;
        let row_rect = Rect::from_min_max(
            egui::pos2(rect.left(), top),
            egui::pos2(rect.right(), top + m::ROW_H),
        );
        if i + 1 < shown.len() {
            line(cu, row_rect.bottom());
        }
        draw_row(
            cu, out, card, palette, list, cell, r, row_rect, &spans, &mut menus,
        );
    }
}

/// One row of the list.
#[allow(clippy::too_many_arguments)]
fn draw_row<'c>(
    cu: &mut Ui,
    out: &mut Vec<Action>,
    card: &'c Card,
    palette: &TrackPalette,
    list: &ListBinding,
    cell: (u8, u8),
    r: usize,
    row_rect: Rect,
    spans: &[(f32, f32)],
    menus: &mut Vec<Menu<'c>>,
) {
    let t = komponist_ui::lang(cu.ctx());
    let ids = &list.rows[r];
    let params: Vec<Option<&Param>> = ids.iter().map(|id| card.param(id)).collect();
    let Some(Some(_)) = params.first().copied() else {
        return;
    };
    let mid = row_rect.center().y;
    text(
        cu,
        egui::pos2(row_rect.left() + m::NUMBER_X, mid),
        &(r + 1).to_string(),
        &typography::VALUE_XXS,
        color::TEXT_3,
        false,
    );
    let row_name = list.row_name(r);
    // The row as a whole, for screen readers; its controls follow.
    let group = cu.interact(
        row_rect,
        Id::NULL.with(("komponist_param_list_row", card.device.0, cell, r)),
        Sense::hover(),
    );
    // The menus of the row's choice columns.
    let mut entries: Vec<Option<(usize, usize)>> = Vec::with_capacity(ids.len());
    for ((column, id), p) in list.columns.iter().zip(ids).zip(&params) {
        let table = card.layout.value_table(id);
        let entry = match (column.kind, p, table) {
            (ListKind::Choice, Some(p), Some(table)) => {
                let menu = match menus.iter().position(|menu| menu.table.key == table.key) {
                    Some(at) => at,
                    None => {
                        menus.push(Menu::of(table));
                        menus.len() - 1
                    }
                };
                Some((menu, entry_of(p, table.entries.len())))
            }
            _ => None,
        };
        entries.push(entry);
    }
    let empty = entries
        .first()
        .copied()
        .flatten()
        .is_some_and(|(_, e)| e == 0);
    let mut texts = Vec::new();
    let mut lowest = Vec::new();
    for (c, column) in list.columns.iter().enumerate() {
        if empty && c > 0 {
            // An empty row draws its source alone: a list another field of it had open (the
            // source emptied by an update or an undo) closes with the field, and a depth bar's
            // drag ends with its gesture.
            for c in c..list.columns.len() {
                let id = field_id(card, cell, r, c);
                TreeDropdown::close(cu.ctx(), id);
                let dragged = BipolarBar::abandon(cu.ctx(), id);
                abandon_gesture(cu.ctx(), id, dragged, out);
            }
            break;
        }
        let (x0, x1) = spans[c];
        let Some(p) = params.get(c).copied().flatten() else {
            texts.push(String::new());
            lowest.push(true);
            continue;
        };
        let name = t.devices_param_list_cell(&row_name, &column.label);
        match column.kind {
            ListKind::Choice => {
                let Some((menu, entry)) = entries[c] else {
                    texts.push(p.text_at(p.value));
                    lowest.push(false);
                    continue;
                };
                let menu = &menus[menu];
                let label = menu.table.entries[entry].label.as_str();
                texts.push(label.to_owned());
                lowest.push(entry == 0);
                let mut selected = entry;
                let field = Rect::from_min_size(
                    egui::pos2(x0, mid - FIELD_H / 2.0),
                    vec2(x1 - x0, FIELD_H),
                );
                let response = cu.put(
                    field,
                    TreeDropdown::new(
                        &name,
                        label,
                        &mut selected,
                        &menu.items,
                        &menu.groups,
                        x1 - x0,
                    )
                    .id(field_id(card, cell, r, c))
                    .empty(entry == 0)
                    .bare(empty),
                );
                if !response.changed() {
                    touch(cu, out, card, p, &response, None, false, None);
                    continue;
                }
                let (min, _) = p.info.range();
                // A track macro that maps or drives the source takes its edit (it answers or
                // follows the macro), as for any other control.
                let redirected = card
                    .macros
                    .get(&p.info.id)
                    .is_some_and(|control| control.redirects());
                if c == 0 && selected == 0 && !redirected {
                    // „— (keine)“ empties the row in one step: the source to its lowest entry,
                    // the other parameters back to their defaults; one a track macro drives
                    // keeps following its macro (`set` leaves it).
                    out.push(begin_param(card, p.wire));
                    for q in params.iter().flatten() {
                        let value = if q.wire == p.wire {
                            min
                        } else {
                            q.info.default
                        };
                        set(out, card, q, value);
                    }
                    out.push(Action::Edit(EditAction::EndGesture));
                    touch(cu, out, card, p, &response, None, false, None);
                } else {
                    touch(
                        cu,
                        out,
                        card,
                        p,
                        &response,
                        None,
                        false,
                        Some(min + selected as f64),
                    );
                }
            }
            ListKind::Bipolar { unit_from } => {
                let max = reach(p);
                let mut share = (p.value / max).clamp(-1.0, 1.0);
                let unit = unit_from
                    .and_then(|from| entries.get(usize::from(from)).copied().flatten())
                    .and_then(|(menu, entry)| menus[menu].table.unit(entry))
                    .map(|unit| (unit.max, unit.unit));
                let value = depth_text(t, share, unit);
                texts.push(value.clone());
                lowest.push(false);
                let (bar_w, readout) = depth_fit(x1 - x0, text_width(cu, &value));
                let bar =
                    Rect::from_min_size(egui::pos2(x0, row_rect.top()), vec2(bar_w, m::ROW_H));
                let fill = color32(palette.base);
                let response = cu.put(
                    bar,
                    BipolarBar::new(&mut share, name, value.clone(), fill)
                        .id(field_id(card, cell, r, c))
                        .size(bar.size())
                        .default_value(p.info.default / max),
                );
                let shown = if response.changed() {
                    depth_text(t, share, unit)
                } else {
                    value
                };
                if readout {
                    text(
                        cu,
                        egui::pos2(x1, mid),
                        &shown,
                        &typography::VALUE_XXS,
                        color::TEXT_1,
                        true,
                    );
                }
                touch(
                    cu,
                    out,
                    card,
                    p,
                    &response,
                    None,
                    true,
                    response.changed().then_some(share * max),
                );
            }
        }
    }
    let label = if empty {
        t.devices_param_list_empty(&row_name)
    } else {
        t.devices_param_list_row(&row_name, list.describe(&texts, &lowest))
    };
    group.widget_info(|| WidgetInfo::labeled(Role::Group, true, &label));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_depth_bar_leaves_its_readout_room_or_takes_a_narrow_column_alone() {
        let full = komponist_ui::widgets::metrics::device::bipolar::WIDTH;
        // The matrix's depth column holds the bar and its readout side by side …
        assert_eq!(depth_fit(100.0, 30.0), (full, true));
        // … a narrower one shrinks the bar, never under the readout …
        let (bar, shown) = depth_fit(60.0, 30.0);
        assert!(shown && bar + m::DEPTH_TEXT_GAP + 30.0 <= 60.0, "{bar}");
        assert!(bar >= m::DEPTH_BAR_MIN_W);
        // … and one too narrow for both draws the bar alone.
        assert_eq!(depth_fit(m::MIN_COLUMN_W, 30.0), (m::MIN_COLUMN_W, false));
    }

    #[test]
    fn a_light_column_keeps_room_for_its_field() {
        // Hexa's matrix keeps its weighted widths …
        let weights = [9.0, 9.0, 17.0, 11.0];
        let unit = (388.0 - 3.0 * m::COLUMN_GAP) / 46.0;
        let weighted: Vec<f32> = weights.iter().map(|w| (w * unit).floor()).collect();
        assert_eq!(widths(&weights, 388.0), weighted);
        // … and a column of weight 1 beside heavy ones gets the least width.
        let light = widths(&[1.0, 32.0, 32.0, 32.0, 32.0, 32.0], 208.0);
        assert_eq!(light[0], m::MIN_COLUMN_W);
        let used: f32 = light.iter().sum::<f32>() + 5.0 * m::COLUMN_GAP;
        assert!(used <= 208.0, "{light:?}");
    }

    #[test]
    fn a_depth_reads_in_the_unit_of_its_target_with_a_sign() {
        let t = Lang::De;
        assert_eq!(
            depth_text(t, 2.0 / 48.0, Some((48.0, Unit::Semitones))),
            "+2.00 st"
        );
        assert_eq!(
            depth_text(t, 0.25, Some((96.0, Unit::Semitones))),
            "+24.0 st"
        );
        assert_eq!(depth_text(t, -0.25, None), "\u{2212}25 %");
        assert_eq!(depth_text(t, 0.45, None), "+45 %");
        assert_eq!(depth_text(t, 0.0, None), "0 %");
        assert_eq!(depth_text(Lang::En, 0.45, None), "+45%");
        // A percent unit counts its largest depth as a fraction: 1.0 is 100 %.
        assert_eq!(
            depth_text(Lang::En, 0.5, Some((1.0, Unit::Percent))),
            "+50.0%"
        );
        assert_eq!(
            depth_text(t, -0.25, Some((0.5, Unit::Percent))),
            "\u{2212}12.5 %"
        );
    }
}
