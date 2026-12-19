//! The part menu (#579): a page that offers a parameter group (native layout `param_groups`)
//! shows „aus Funk ▾“ in the card header. Its menu loads the group's factory parts and the
//! user's saved parts and saves the group's values as a part of one's own. The project stores
//! only parameter values; the menu names the part they match.

use egui::{Context, Id, Rect, Role, Sense, Ui, WidgetInfo, pos2, vec2};
use komponist_i18n::Lang;
use komponist_tokens::egui_support::color32;
use komponist_tokens::{color, device, typography};
use komponist_ui::widgets::context_menu::{ContextMenu, Entry};
use komponist_ui::widgets::rename_field::{RenameField, RenameOutcome, RenameState};
use komponist_ui::widgets::tooltip::Tip;
use komponist_ui::widgets::{self as w};
use komponist_ui::{focus, fonts, px};
use std::collections::BTreeMap;

use super::metrics;
use super::model::{self, Card};
use crate::actions::{Action, PluginAction};
use crate::views::{ViewCtx, elided_galley};

/// Values closer than this fraction of their parameter's range count as equal when the menu
/// looks for the part a group's values come from.
const MATCH_TOLERANCE: f64 = 1e-4;

/// One part of the menu, with the value of every parameter of its group.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Part {
    pub name: String,
    pub values: Vec<(u32, f64)>,
}

/// The part menu of the page a card shows.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PartHead {
    /// The group's key.
    pub group: String,
    /// The group's name in the UI language.
    pub name: String,
    pub factory: Vec<Part>,
    pub saved: Vec<Part>,
    /// The group's values now.
    pub current: BTreeMap<u32, f64>,
    /// The part the values match: saved (`true`) or factory, and its index.
    pub matched: Option<(bool, usize)>,
    /// What the button names: the matched part, else the part last chosen with ` *`, else „—“.
    pub source: String,
    /// The name field of „Teil sichern …“ is open.
    pub naming: bool,
}

/// What a menu entry does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Choice {
    Factory(usize),
    Saved(usize),
    Save,
}

fn source_id(device: komponist_model::DeviceId, group: &str) -> Id {
    Id::unique(("komponist-part-source", device, group))
}

fn naming_id(device: komponist_model::DeviceId, group: &str) -> Id {
    Id::unique(("komponist-part-name", device, group))
}

/// The part menu of `card`'s page, or `None` when the page offers no group.
pub(super) fn head(ui: &Context, ctx: &ViewCtx<'_>, card: &Card) -> Option<PartHead> {
    let layout = card.native_layout.as_ref()?;
    let page = card.page.min(layout.pages.len().checked_sub(1)?);
    // A selected section can offer a more specific part than the page.
    let group = layout.pages[page]
        .cells
        .iter()
        .find_map(|cell| {
            let list = cell.slider_list.as_ref()?;
            let key = cell
                .selector
                .as_ref()
                .map(|s| s.key.as_str())
                .or(cell.follows.as_deref());
            let index = key.map_or(0, |key| {
                super::cells::native_selection(
                    ui,
                    super::cells::native_selection_id(card, key),
                    list.sections.len(),
                )
            });
            list.sections
                .get(index)?
                .iter()
                .find_map(|s| layout.param_group(s.part.as_deref()?))
        })
        .or_else(|| layout.param_group_on_page(page))?;
    let host = ctx.engine.host();
    let infos = host.params(card.device)?;
    let (_, _, device) = ctx.project.find_device(card.device)?;
    let info = |id: u32| infos.iter().find(|info| info.id == id);
    let default = |id: u32| info(id).map(|info| info.default);
    let current: BTreeMap<u32, f64> = group
        .params
        .iter()
        .filter_map(|&id| {
            let value = host
                .param_value(card.device, id)
                .map(|value| value.value)
                .or_else(|| default(id))?;
            Some((id, value))
        })
        .collect();
    let lang = ctx.lang;
    let factory: Vec<Part> = layout
        .group_presets(&group.key)
        .map(|preset| {
            let values = preset
                .values
                .iter()
                .map(|value| (value.param_id, value.value))
                .collect();
            Part {
                name: layout
                    .label(&preset.name, lang.code())
                    .unwrap_or_default()
                    .to_owned(),
                values: crate::parts::group_values(group, &values, default),
            }
        })
        .collect();
    let saved: Vec<Part> = ctx
        .ui
        .user_parts
        .parts(&device.plugin.id, &group.key)
        .into_iter()
        .map(|part| Part {
            name: part.name.clone(),
            values: crate::parts::group_values(
                group,
                &crate::parts::file_values(layout, part),
                default,
            ),
        })
        .collect();
    let same = |part: &Part| {
        part.values.iter().all(|&(id, value)| {
            let span = info(id).map_or(1.0, |info| (info.max - info.min).abs());
            current
                .get(&id)
                .is_some_and(|now| (now - value).abs() <= MATCH_TOLERANCE * span)
        })
    };
    let matched = factory
        .iter()
        .position(same)
        .map(|index| (false, index))
        .or_else(|| saved.iter().position(same).map(|index| (true, index)));
    let id = source_id(card.device, &group.key);
    let source = if let Some((user, index)) = matched {
        let name = if user { &saved } else { &factory }[index].name.clone();
        ui.data_mut(|d| d.insert_temp(id, name.clone()));
        name
    } else if let Some(name) = ui.data(|d| d.get_temp::<String>(id)) {
        format!("{name}{}", model::CHANGED)
    } else {
        lang.devices_part_none().to_owned()
    };
    Some(PartHead {
        group: group.key.clone(),
        name: layout
            .label(&group.name, lang.code())
            .unwrap_or(&group.key)
            .to_owned(),
        factory,
        saved,
        current,
        matched,
        source,
        naming: ui.data(|d| {
            d.get_temp::<RenameState>(naming_id(card.device, &group.key))
                .is_some()
        }),
    })
}

/// The button's width: its padding, „aus“, the part and the caret, at most a preset button's;
/// the name field's while it is open.
pub(super) fn width(ui: &Ui, lang: Lang, part: &PartHead) -> f32 {
    if part.naming {
        return metrics::PART_FIELD_W;
    }
    let style = typography::SMALL;
    let text = |s: &str| {
        w::galley(ui, s, fonts::font_id(&style), style.line_height)
            .size()
            .x
            .ceil()
    };
    let natural = 2.0 * metrics::PRESET_PAD_X
        + text(lang.devices_part_from())
        + metrics::PART_LABEL_GAP
        + text(&part.source)
        + metrics::HEAD_GAP
        + w::metrics::DROPDOWN_CARET[0];
    natural.min(device::frame::preset_dropdown::MAX_W)
}

/// The recessed part button in the card header, its menu and the name field of
/// „Teil sichern …“; `row` lays out right to left.
pub(super) fn button(row: &mut Ui, out: &mut Vec<Action>, card: &Card, part: &PartHead) {
    let t = komponist_ui::lang(row.ctx());
    let width = width(row, t, part);
    let (rect, r) = row.allocate_exact_size(
        vec2(width, device::frame::preset_dropdown::H),
        Sense::click(),
    );
    if part.naming {
        name_field(row, out, card, part, rect);
        return;
    }
    let name = t.devices_part_menu_source(&part.name, &part.source);
    r.widget_info(|| WidgetInfo::labeled(Role::Button, true, &name));
    let tip = t.devices_part_menu(&part.name);
    Tip::new(&tip).attach(&r);
    let open = ContextMenu::<Choice>::is_open(row.ctx(), r.id);
    let fill = if open || r.hovered() {
        color::SURFACE_0
    } else {
        color::WELL
    };
    px::fill(row.painter(), rect, metrics::HEAD_RADIUS, color32(fill));
    if focus::ring_visible(&r) {
        focus::paint_ring(row.painter(), rect, metrics::HEAD_RADIUS);
    }
    let style = typography::SMALL;
    let ppp = row.pixels_per_point();
    let [caret_width, caret_height] = w::metrics::DROPDOWN_CARET;
    let from = w::galley(
        row,
        t.devices_part_from(),
        fonts::font_id(&style),
        style.line_height,
    );
    let from_pos = w::text_pos(rect, &from, rect.left() + metrics::PRESET_PAD_X, ppp);
    let left = from_pos.x + from.size().x + metrics::PART_LABEL_GAP;
    row.painter().galley(from_pos, from, color32(color::TEXT_3));
    let room =
        (rect.right() - metrics::PRESET_PAD_X - caret_width - metrics::HEAD_GAP - left).max(0.0);
    let source = elided_galley(
        row,
        &part.source,
        fonts::font_id(&style),
        style.line_height,
        room,
    );
    let pos = w::text_pos(rect, &source, left, ppp);
    row.painter().galley(pos, source, color32(color::TEXT_1));
    let caret_rect = Rect::from_center_size(
        pos2(
            rect.right() - metrics::PRESET_PAD_X - caret_width / 2.0,
            rect.center().y,
        ),
        vec2(caret_width, caret_height),
    );
    komponist_ui::icons::paint_caret(
        row.painter(),
        caret_rect,
        komponist_ui::icons::Caret::Down,
        color32(color::TEXT_2),
    );
    if !(open || r.clicked()) {
        return;
    }
    let entries = entries(t, part);
    let Some(choice) = ContextMenu::new(&name, &entries)
        .scrollable()
        .show_below_with_gap(&r, metrics::PART_MENU_GAP)
    else {
        return;
    };
    let chosen = match choice {
        Choice::Factory(index) => part.factory.get(index),
        Choice::Saved(index) => part.saved.get(index),
        Choice::Save => {
            row.ctx().data_mut(|d| {
                d.insert_temp(naming_id(card.device, &part.group), RenameState::new(""));
            });
            return;
        }
    };
    if let Some(chosen) = chosen {
        load(row.ctx(), out, card, part, chosen);
    }
}

/// The menu: the factory parts, the saved parts, each under its heading, then „Teil sichern …“.
fn entries<'a>(t: Lang, part: &'a PartHead) -> Vec<Entry<'a, Choice>> {
    let mut entries = Vec::new();
    let section = |entries: &mut Vec<Entry<'a, Choice>>,
                   heading: &'a str,
                   parts: &'a [Part],
                   user: bool,
                   choice: fn(usize) -> Choice| {
        if parts.is_empty() {
            return;
        }
        if !entries.is_empty() {
            entries.push(Entry::separator());
        }
        entries.push(Entry::heading(heading));
        entries.extend(parts.iter().enumerate().map(|(index, p)| {
            Entry::action(&p.name, choice(index))
                .checked(part.matched == Some((user, index)))
                .elide_label()
        }));
    };
    section(
        &mut entries,
        t.devices_part_factory(),
        &part.factory,
        false,
        Choice::Factory,
    );
    section(
        &mut entries,
        t.devices_part_saved(),
        &part.saved,
        true,
        Choice::Saved,
    );
    if !entries.is_empty() {
        entries.push(Entry::separator());
    }
    entries.push(Entry::action(t.devices_part_save(), Choice::Save));
    entries
}

/// Loads `chosen`: one gesture over the parameters of the group whose values change.
fn load(ui: &Context, out: &mut Vec<Action>, card: &Card, part: &PartHead, chosen: &Part) {
    ui.data_mut(|d| d.insert_temp(source_id(card.device, &part.group), chosen.name.clone()));
    let values: Vec<(u32, f64)> = chosen
        .values
        .iter()
        .copied()
        .filter(|(id, value)| part.current.get(id) != Some(value))
        .collect();
    if values.is_empty() {
        return;
    }
    out.push(Action::Plugin(PluginAction::LoadPart {
        device: card.device,
        part: part.name.clone(),
        name: chosen.name.clone(),
        values,
    }));
}

/// The name field over the button: Enter saves the part under the typed name.
fn name_field(row: &mut Ui, out: &mut Vec<Action>, card: &Card, part: &PartHead, rect: Rect) {
    let id = naming_id(card.device, &part.group);
    let Some(mut state) = row.ctx().data(|d| d.get_temp::<RenameState>(id)) else {
        return;
    };
    let font = fonts::font_id(&typography::SMALL);
    let label = komponist_ui::lang(row.ctx()).devices_part_name();
    let field = rect.shrink2(vec2(metrics::PRESET_PAD_X, 0.0));
    match RenameField::new(&mut state, id.with("field"), label, "", font).show(row, field) {
        RenameOutcome::Editing => row.ctx().data_mut(|d| {
            d.insert_temp(id, state);
        }),
        RenameOutcome::Cancel => row.ctx().data_mut(|d| d.remove::<RenameState>(id)),
        RenameOutcome::Commit(name) => {
            row.ctx().data_mut(|d| {
                d.remove::<RenameState>(id);
                d.insert_temp(source_id(card.device, &part.group), name.clone());
            });
            out.push(Action::Plugin(PluginAction::SavePart {
                device: card.device,
                group: part.group.clone(),
                name,
            }));
        }
    }
}
