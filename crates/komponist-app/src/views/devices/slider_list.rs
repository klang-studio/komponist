//! A slider list (#585): sections of labelled horizontal sliders, the sections following a
//! selector of the page. The device names the rows; the host draws and edits them.

use std::borrow::Cow;
use std::ops::RangeInclusive;

use egui::{
    Align2, Color32, FontId, Id, Key, Rect, Role, Sense, Stroke, Ui, WidgetInfo, pos2, vec2,
};
use komponist_plugin_contract::native_layout::{SliderRow, SliderSection};
use komponist_tokens::egui_support::color32;
use komponist_tokens::{TrackPalette, color, radius, typography};
use komponist_ui::widgets::metrics::device::slider_list as m;
use komponist_ui::{fonts, px};

use super::cells;
use super::layout::Cell;
use super::model::{Card, Param};
use crate::actions::Action;

pub(super) fn draw(
    ui: &mut Ui,
    out: &mut Vec<Action>,
    card: &Card,
    cell: &Cell,
    palette: &TrackPalette,
    rect: Rect,
) -> bool {
    let Some(native) = card.native_cell(cell) else {
        return false;
    };
    let (Some(list), Some(layout)) = (&native.slider_list, &card.native_layout) else {
        return false;
    };
    let key = native
        .selector
        .as_ref()
        .map(|selector| selector.key.as_str())
        .or(native.follows.as_deref());
    let option = key.map_or(0, |key| {
        let slot = cells::native_selection_id(card, key);
        cells::native_selection(ui.ctx(), slot, list.sections.len())
    });
    let visible = list.tab_sets.as_ref().and_then(|sets| {
        let driver = card.params.iter().find(|p| p.wire == sets.param_id)?;
        let step =
            card.wire_value(driver, driver.value) - card.wire_value(driver, driver.info.range().0);
        sets.variants.get(step.round() as usize)
    });
    let option = match (visible, key) {
        (Some(indices), Some(key)) if !indices.contains(&option) => {
            cells::set_native_selection(ui.ctx(), card, key, indices[0]);
            indices[0]
        }
        _ => option,
    };
    let Some(sections) = list.sections.get(option).or(list.sections.last()) else {
        return false;
    };
    let lang = komponist_ui::lang(ui.ctx()).code();
    let mut rect = rect;
    if let Some(selector) = &native.selector {
        // A line sets the tabs off from the controls above them (Forte proposal).
        px::hline(
            ui.painter(),
            rect.x_range(),
            rect.top(),
            color32(color::LINE_2),
        );
        let names: Vec<_> = card
            .selector_options(selector)
            .iter()
            .enumerate()
            .filter(|(i, _)| visible.is_none_or(|v| v.contains(i)))
            .map(|(i, labels)| (i, layout.label(labels, lang).unwrap_or_default()))
            .collect();
        if list.canvas_navigation {
            if let Some((_, name)) = names.iter().find(|(i, _)| *i == option) {
                ui.painter().text(
                    pos2(x(rect, m::NAME_X), rect.top() + m::HEADER * 0.5),
                    Align2::LEFT_CENTER,
                    name,
                    fonts::font_id(&typography::SMALL),
                    color32(palette.base),
                );
            }
            rect.min.y += m::HEADER;
        } else {
            let cols = komponist_plugin_contract::native_layout::slider_metrics::tab_columns(
                names.len(),
                list.tab_sets.is_some(),
            );
            let well = tabs(
                ui,
                card,
                &selector.key,
                (&names, cols),
                option,
                palette,
                rect,
            );
            rect.min.y = well.bottom() + m::TAB_GAP;
        }
    }
    let height = rect.height() / sections.len().max(1) as f32;
    for (index, section) in sections.iter().enumerate() {
        let top = rect.top() + index as f32 * height;
        let area = Rect::from_min_max(pos2(rect.left(), top), pos2(rect.right(), top + height));
        if index > 0 {
            px::hline(ui.painter(), rect.x_range(), top, color32(color::LINE_2));
        }
        let header = section
            .labels
            .as_ref()
            .and_then(|labels| layout.label(labels, lang));
        let body = if let Some(header) = header {
            ui.painter().text(
                pos2(x(area, m::NAME_X), top + m::HEADER * 0.5),
                Align2::LEFT_CENTER,
                header,
                fonts::font_id(&typography::UI),
                color32(color::TEXT_1),
            );
            Rect::from_min_max(pos2(area.left(), top + m::HEADER), area.max)
        } else {
            area
        };
        rows(
            ui,
            out,
            card,
            section,
            list.min_rows,
            palette,
            body,
            (option, index),
        );
    }
    true
}

/// The list's own selector as a grid of tabs, in a well at the top of `rect`;
/// returns the well. The arrow keys move between the tabs.
fn tabs(
    ui: &mut Ui,
    card: &Card,
    key: &str,
    (names, cols): (&[(usize, &str)], usize),
    selected: usize,
    palette: &TrackPalette,
    rect: Rect,
) -> Rect {
    let gap = m::TAB_GAP;

    let rows = names.len().div_ceil(cols);
    let size = vec2(
        (rect.width() - (5 + cols) as f32 * gap) / cols as f32,
        m::TAB_HEIGHT,
    );
    let well = Rect::from_min_size(
        rect.min + vec2(2.0 * gap, 2.0 * gap),
        vec2(rect.width() - 4.0 * gap, rows as f32 * (size.y + gap) + gap),
    );
    px::fill(ui.painter(), well, radius::M, color32(color::SURFACE_0));
    let ink = color32(palette.base);
    let id = ui.scope_id().with(("slider_list_tabs", card.device, key));
    let tab_id = |i: usize| id.with(names[i].0);
    for (i, &(index, name)) in names.iter().enumerate() {
        let tab = Rect::from_min_size(
            well.min
                + vec2(gap, gap)
                + vec2(
                    (i % cols) as f32 * (size.x + gap),
                    (i / cols) as f32 * (size.y + gap),
                ),
            size,
        );
        let r = ui.interact(tab, tab_id(i), Sense::click());
        let on = selected == index;
        r.widget_info(|| WidgetInfo::labeled(Role::Tab, true, name));
        // A tab reads as selected, not as toggled.
        ui.ctx()
            .accesskit_node_builder(r.id, |node| node.set_selected(on));
        let mut next = r.clicked().then_some(i);
        if r.has_focus() {
            ui.memory_mut(|memory| {
                memory.set_focus_lock_filter(
                    r.id,
                    egui::EventFilter {
                        horizontal_arrows: true,
                        vertical_arrows: true,
                        ..Default::default()
                    },
                )
            });
            let step = ui.input_mut(|input| {
                [
                    (Key::ArrowLeft, -1),
                    (Key::ArrowRight, 1),
                    (Key::ArrowUp, -(cols as isize)),
                    (Key::ArrowDown, cols as isize),
                ]
                .into_iter()
                .find_map(|(key, step)| {
                    input
                        .consume_key(egui::Modifiers::NONE, key)
                        .then_some(step)
                })
            });
            if let Some(step) = step {
                let target = i as isize + step;
                if (0..names.len() as isize).contains(&target) {
                    next = Some(target as usize);
                }
            }
        }
        if let Some(target) = next {
            cells::set_native_selection(ui.ctx(), card, key, names[target].0);
            ui.memory_mut(|memory| memory.request_focus(tab_id(target)));
        }
        if on || r.hovered() {
            let fill = color32(color::SURFACE_4);
            px::fill(
                ui.painter(),
                tab,
                radius::S,
                if on {
                    fill.lerp_to_gamma(ink, m::TAB_SELECTED_MIX)
                } else {
                    fill
                },
            );
        }
        if r.has_focus() || on {
            px::outline(
                ui.painter(),
                tab,
                radius::S,
                0.0,
                if r.has_focus() {
                    color32(color::TEXT_1)
                } else {
                    ink.gamma_multiply(m::TAB_OUTLINE_OPACITY)
                },
            );
        }
        ui.painter().text(
            tab.center(),
            Align2::CENTER_CENTER,
            name,
            fonts::font_id(&typography::SMALL),
            if on { ink } else { color32(color::TEXT_2) },
        );
    }
    well
}

fn x(rect: Rect, fraction: f32) -> f32 {
    rect.left() + fraction * rect.width()
}

/// Whether a row shows: always without a condition or while its driver is unknown.
fn shown(card: &Card, row: &SliderRow) -> bool {
    row.shown_when.is_none_or(|when| {
        card.params
            .iter()
            .find(|p| p.wire == when.param_id)
            .is_none_or(|driver| when.enabled_at(card.wire_value(driver, driver.value)))
    })
}

#[allow(clippy::too_many_arguments)]
fn rows(
    ui: &mut Ui,
    out: &mut Vec<Action>,
    card: &Card,
    section: &SliderSection,
    min_rows: u8,
    palette: &TrackPalette,
    body: Rect,
    key: (usize, usize),
) {
    let rows = layout_rows(ui, card, section, min_rows, body);
    let frame = RowFrame {
        body,
        rail: rows.rail,
        name_room: rows.name_room,
        ink: color32(palette.base),
        font: fonts::font_id(&typography::SMALL),
    };
    for (index, ((row, p), name)) in rows.visible.into_iter().zip(rows.names).enumerate() {
        let cy = body.top() + (index as f32 + 0.5) * body.height() / rows.count as f32;
        let id = ui
            .scope_id()
            .with(("slider_list", card.device, key, row.param_id));
        if let Some(choices) = row_choices(card, p) {
            use komponist_ui::widgets::dropdown::{Dropdown, Item};
            let bypass = row.bypass.as_ref().and_then(|b| {
                let switch = card.params.iter().find(|p| p.wire == b.param_id)?;
                let label = card
                    .native_layout
                    .as_ref()?
                    .label(&b.labels, komponist_ui::lang(ui.ctx()).code())?;
                Some((switch, label))
            });
            let items: Vec<_> = bypass
                .iter()
                .map(|(_, label)| Item::new(label))
                .chain(choices.iter().map(|name| Item::new(name)))
                .collect();
            let offset = usize::from(bypass.is_some());
            let mut selected = if bypass.is_some_and(|(switch, _)| switch.value >= 0.5) {
                0
            } else {
                card.wire_value(p, p.value).round() as usize + offset
            };
            let left = *frame.rail.start();
            let field = Rect::from_min_max(
                pos2(left, cy - m::ROW * 0.5),
                pos2(x(body, m::VALUE_X), cy + m::ROW * 0.5),
            );
            let response = ui.put(
                field,
                Dropdown::new(&name, &mut selected, &items)
                    .compact()
                    .id(id)
                    .width(field.width()),
            );
            ui.painter().text(
                pos2(x(body, m::NAME_X), cy),
                Align2::LEFT_CENTER,
                fitted(ui, &name, &frame.font, frame.name_room),
                frame.font.clone(),
                color32(color::TEXT_2),
            );
            let change = response.changed().then(|| {
                selected
                    .checked_sub(offset)
                    .map_or(p.value, |index| card.value_at_wire(p, index as f64))
            });
            cells::choice_with_switch(
                ui,
                out,
                card,
                p,
                &response,
                change,
                bypass.map(|(switch, _)| (switch, selected == 0)),
            );
        } else {
            slider(ui, out, card, &frame, (id, cy), (p, &name));
        }
    }
}

/// A flat value table names every CLAP step, starting at zero. Numeric
/// stepped rows without a table still use the ordinary slider.
fn row_choices<'a>(card: &Card, p: &'a Param) -> Option<&'a [String]> {
    let table = card.native_layout.as_ref()?.parameter_value_table(p.wire)?;
    match &p.info.kind {
        komponist_model::params::ParamKind::Enum(names) if table.groups.is_empty() => Some(names),
        _ => None,
    }
}

/// The rows of one section that show, with their names, and where their rails run.
struct RowsLayout<'a> {
    /// The rows that show, each with its parameter.
    visible: Vec<(&'a SliderRow, &'a Param)>,
    /// The visible rows' names, in the UI language.
    names: Vec<Cow<'a, str>>,
    /// The number of row slots the body is divided into.
    count: usize,
    /// The rails' horizontal extent.
    rail: RangeInclusive<f32>,
    /// The width a name may take before it is cut.
    name_room: f32,
}

fn layout_rows<'a>(
    ui: &Ui,
    card: &'a Card,
    section: &'a SliderSection,
    min_rows: u8,
    body: Rect,
) -> RowsLayout<'a> {
    let lang = komponist_ui::lang(ui.ctx()).code();
    let layout = card.native_layout.as_deref();
    let visible: Vec<(&SliderRow, &Param)> = section
        .rows
        .iter()
        .filter(|row| shown(card, row))
        .filter_map(|row| Some((row, card.params.iter().find(|p| p.wire == row.param_id)?)))
        .collect();
    let count = visible.len().max(usize::from(min_rows)).max(1);
    let font = fonts::font_id(&typography::SMALL);
    let names: Vec<Cow<'_, str>> = visible
        .iter()
        .map(|(row, p)| {
            layout
                .and_then(|layout| {
                    row.card_labels
                        .as_ref()
                        .and_then(|labels| layout.label(labels, lang))
                        .map(Cow::Borrowed)
                        .or_else(|| layout.parameter_name(row.param_id, lang))
                })
                .unwrap_or(Cow::Borrowed(p.name()))
        })
        .collect();
    // The rails of a section line up after its widest name.
    let widest = names
        .iter()
        .map(|name| {
            ui.painter()
                .layout_no_wrap(name.to_string(), font.clone(), color32(color::TEXT_2))
                .size()
                .x
        })
        .fold(0.0, f32::max);
    // The value column comes first, then the rail's least width; the names take what is left.
    let widest_value = visible
        .iter()
        .filter(|(_, p)| row_choices(card, p).is_none())
        .map(|(_, p)| {
            ui.painter()
                .layout_no_wrap(p.text_at(p.value), font.clone(), color32(color::TEXT_1))
                .size()
                .x
        })
        .fold(0.0, f32::max);
    let (rail, name_room) = columns(body, widest, widest_value);
    RowsLayout {
        visible,
        names,
        count,
        rail,
        name_room,
    }
}

/// The rail of a section `body` wide whose widest name and value are `name` and `value` points
/// wide, and the room its names get: the value column and the rail's least width come first,
/// the rail starts after the widest name if that leaves them, and the names are cut otherwise.
fn columns(body: Rect, name: f32, value: f32) -> (RangeInclusive<f32>, f32) {
    let end = x(body, m::RAIL[1]).min(x(body, m::VALUE_X) - value - m::GAP);
    let name_x = x(body, m::NAME_X);
    let start = x(body, m::RAIL[0])
        .max(name_x + name + m::GAP)
        .min(end - m::RAIL_MIN_W)
        .max(name_x);
    (
        start..=end.max(start + m::GAP),
        (start - m::GAP - name_x).max(0.0),
    )
}

/// `name`, or its longest beginning that fits `room` points with „…“, measured as it is drawn.
fn fitted<'n>(ui: &Ui, name: &'n str, font: &FontId, room: f32) -> Cow<'n, str> {
    let width = |text: &str| {
        ui.painter()
            .layout_no_wrap(text.to_owned(), font.clone(), color32(color::TEXT_2))
            .size()
            .x
    };
    if width(name) <= room {
        return Cow::Borrowed(name);
    }
    let chars: Vec<char> = name.chars().collect();
    let (mut lo, mut hi) = (0, chars.len());
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        let candidate: String = chars[..mid].iter().collect::<String>() + "\u{2026}";
        if width(&candidate) <= room {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    Cow::Owned(chars[..lo].iter().collect::<String>() + "\u{2026}")
}

/// What the sliders of one section share.
struct RowFrame {
    /// The section's body below its header.
    body: Rect,
    /// The rails' horizontal extent.
    rail: RangeInclusive<f32>,
    /// The width a name may take before it is cut.
    name_room: f32,
    /// The track colour of the filled rail and the hovered name.
    ink: Color32,
    font: FontId,
}

/// One slider, centred at height `cy`, editing `p`: click or drag on the rail, arrow keys, a
/// double click for the default, and the value entry from the context menu.
fn slider(
    ui: &mut Ui,
    out: &mut Vec<Action>,
    card: &Card,
    frame: &RowFrame,
    (id, cy): (Id, f32),
    (p, name): (&Param, &str),
) {
    let RowFrame {
        body,
        rail,
        name_room,
        ink,
        font,
    } = frame;
    let area = Rect::from_center_size(pos2(body.center().x, cy), vec2(body.width(), m::ROW));
    let r = ui.interact(area, id, Sense::click_and_drag());
    let n = card.slider_position(p);
    r.widget_info(|| WidgetInfo::slider(true, n, name));
    let step = match p.info.steps() {
        0 => m::KEY_STEP,
        count => 1.0 / f64::from(count),
    };
    let change = slider_change(ui, &r, n, rail, step);
    let text = p.text_at(p.value);
    // A double click puts the parameter back to its default, as on a knob.
    let plain = if r.double_clicked() {
        Some(p.info.default)
    } else {
        change.map(|n| card.value_at_normalized(p, n.clamp(0.0, 1.0)))
    };
    cells::touch(ui, out, card, p, &r, Some(text.clone()), true, plain);
    let thumb = egui::lerp(rail.clone(), n as f32);
    let line = |end: f32, colour| {
        ui.painter().line_segment(
            [pos2(*rail.start(), cy), pos2(end, cy)],
            Stroke::new(m::RAIL_WIDTH, colour),
        );
    };
    line(*rail.end(), color32(color::LINE_2));
    line(thumb, *ink);
    ui.painter()
        .circle_filled(pos2(thumb, cy), m::THUMB, color32(color::TEXT_1));
    // A name too long for the cell is cut; the slider keeps it whole for screen readers.
    let name_colour = if r.has_focus() || r.hovered() {
        *ink
    } else {
        color32(color::TEXT_2)
    };
    ui.painter().text(
        pos2(x(*body, m::NAME_X), cy),
        Align2::LEFT_CENTER,
        fitted(ui, name, font, *name_room),
        font.clone(),
        name_colour,
    );
    // "Wert eingeben" from the context menu edits the value in place of its text.
    if komponist_ui::widgets::number_field::value_entry_open(ui.ctx(), r.id) {
        let field = Rect::from_min_max(
            pos2(*rail.end() + m::GAP, cy - m::ROW * 0.5),
            pos2(x(*body, m::VALUE_X), cy + m::ROW * 0.5),
        );
        if let Some(entry) =
            komponist_ui::widgets::number_field::show_value_entry(ui, r.id, field, name)
        {
            let unit = cells::split_unit(&text, true).1;
            cells::commit_param_text(
                out,
                card,
                p,
                std::cell::RefCell::new(Some(entry)),
                |entry| cells::parse_display_number(entry, unit, p.info.unit),
            );
        }
    } else {
        ui.painter().text(
            pos2(x(*body, m::VALUE_X), cy),
            Align2::RIGHT_CENTER,
            text,
            font.clone(),
            color32(color::TEXT_1),
        );
    }
}

/// The normalized value a click or drag on the rail, or an arrow key, asks for; `n` is the
/// current one.
fn slider_change(
    ui: &Ui,
    r: &egui::Response,
    n: f64,
    rail: &RangeInclusive<f32>,
    step: f64,
) -> Option<f64> {
    if (r.clicked() || r.dragged()) && !r.double_clicked() {
        r.interact_pointer_pos()
            .filter(|pos| r.dragged() || rail.contains(&pos.x))
            .map(|pos| f64::from(egui::remap_clamp(pos.x, rail.clone(), 0.0..=1.0)))
    } else if r.has_focus() {
        // Left and right step the slider; they must not also move the focus to a neighbour.
        ui.memory_mut(|memory| {
            memory.set_focus_lock_filter(
                r.id,
                egui::EventFilter {
                    horizontal_arrows: true,
                    ..Default::default()
                },
            )
        });
        ui.input_mut(|input| {
            if input.consume_key(egui::Modifiers::NONE, Key::ArrowRight) {
                Some(n + step)
            } else if input.consume_key(egui::Modifiers::NONE, Key::ArrowLeft) {
                Some(n - step)
            } else {
                None
            }
        })
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body(width: f32) -> Rect {
        Rect::from_min_size(pos2(0.0, 0.0), vec2(width, 100.0))
    }

    #[test]
    fn a_wide_cell_keeps_the_proposal_columns() {
        // Forte's slider column: 236 points, short names and values.
        let (rail, room) = columns(body(236.0), 50.0, 30.0);
        assert_eq!(*rail.start(), x(body(236.0), m::RAIL[0]));
        assert_eq!(*rail.end(), x(body(236.0), m::RAIL[1]));
        assert!(room >= 50.0);
    }

    #[test]
    fn long_names_in_a_narrow_cell_give_way_to_the_value_and_the_rail() {
        let narrow = body(116.0);
        let value_left = x(narrow, m::VALUE_X) - 46.0;
        let (rail, room) = columns(narrow, 200.0, 46.0);
        // The value keeps its column, the rail its least width; the name is cut to the rest.
        assert!(*rail.end() + m::GAP <= value_left + 1e-3, "{rail:?}");
        assert!(
            rail.end() - rail.start() >= m::RAIL_MIN_W - 1e-3,
            "{rail:?}"
        );
        assert!(x(narrow, m::NAME_X) + room + m::GAP <= *rail.start() + 1e-3);
        assert!(room < 200.0);
        // Narrower still, nothing leaves the cell.
        let tiny = body(60.0);
        let (rail, room) = columns(tiny, 200.0, 46.0);
        assert!(*rail.start() >= x(tiny, m::NAME_X) && room >= 0.0);
    }
}
