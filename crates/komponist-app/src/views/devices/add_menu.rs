//! The add menu (owner request 2026-11-15; not in the handoff): a small popup with a search field
//! and the catalog's devices, so a device can be added without the browser. One implementation
//! for every entry point, each passing its trigger, the channel to add to and an [`Anchor`]:
//! the chain's drop slot (top left of the slot), „+ Gerät“ in the devices dock header, „+ Effekt“
//! in the inspector's Geräte section and the „+“ slot of the mixer strips, the master's included
//! (all below the button, above it where the window leaves less room below).
//!
//! | Input | What happens |
//! |---|---|
//! | click, Enter or Space on the trigger | opens the menu at the [`Anchor`], the search field focused |
//! | typing | filters with the browser's matching (`browser::model::picker_rows`) |
//! | ↑ ↓ | move the highlighted device (the first hit is highlighted while typing) |
//! | Enter, click on a device | adds it, same rule and same action as dropping it at the end of the chain ([`model::place_plugin`]), one undo step |
//! | Esc, click outside | closes without a change |
//!
//! The list follows the browser's grouping: Instrumente, Effekte under their category sub-headers,
//! MIDI-Effekte; the master chain lists audio effects only. The popup is the dropdown's list
//! (`menu_frame`, rows `size.menu-row`, the highlighted row `accent`), kept inside the window by
//! `Area::constrain`; a long list scrolls.

use std::collections::BTreeSet;

use egui::{Key, Modifiers, Response, Role, ScrollArea, Sense, Ui, WidgetInfo, pos2, vec2};
use komponist_model::{ChannelRef, PluginRef};
use komponist_tokens::egui_support::color32;
use komponist_tokens::typography;
use komponist_tokens::{color, radius, size, space};
use komponist_ui::widgets::dropdown::row_look;
use komponist_ui::widgets::popover::Popover;
use komponist_ui::widgets::text_field::TextField;
use komponist_ui::widgets::{self as w, floating};
use komponist_ui::{fonts, px};

use super::metrics;
use super::model;
use crate::actions::{Action, DropTarget, PluginAction};
use crate::ui_state::BrowserSegment;
use crate::views::ViewCtx;
use crate::views::browser::model::{Input, Row, RowKind, picker_rows};

/// Where the popup sits relative to its trigger.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Anchor {
    /// Its top left on the trigger's top left (the drop slot).
    TopLeft,
    /// Its top left below the trigger's bottom left (buttons); its
    /// bottom left above the trigger's top left if there is more room there.
    Below,
}

/// Where the menu adds to.
struct Target {
    channel: ChannelRef,
}

impl Target {
    fn master(&self) -> bool {
        self.channel == ChannelRef::Master
    }
}

/// The open menu's state between frames.
#[derive(Clone, Debug, Default)]
struct Memory {
    /// The search text.
    query: String,
    /// Index among the listed devices.
    highlight: usize,
}

fn rows(ctx: &ViewCtx<'_>, query: &str, effects_only: bool) -> Vec<Row> {
    let no_exports: [String; 0] = [];
    picker_rows(
        ctx.lang,
        &Input {
            catalog: ctx.engine.host().catalog(),
            favorites: &ctx.ui.browser.favorites,
            segment: BrowserSegment::All,
            query,
            collapsed: &BTreeSet::new(),
            project: ctx.project,
            exports: &no_exports,
        },
        effects_only,
    )
}

fn plugins(rows: &[Row]) -> Vec<PluginRef> {
    rows.iter()
        .filter_map(|r| match &r.kind {
            RowKind::Plugin { plugin, .. } => Some(plugin.clone()),
            _ => None,
        })
        .collect()
}

/// Sends the add of `plugin` at the end of the chain of `channel`, the way dropping it there
/// would.
fn add(ctx: &mut ViewCtx<'_>, channel: ChannelRef, plugin: PluginRef) {
    let Some(role) = ctx.engine.host().role(&plugin) else {
        return;
    };
    let project = std::sync::Arc::clone(ctx.project);
    let devices = match channel {
        ChannelRef::Track(t) => project.track(t).map(|t| &t.channel.devices),
        ChannelRef::Master => Some(&project.master.devices),
    };
    let Some(devices) = devices else {
        return;
    };
    let (first, midi) = model::chain_slots(devices);
    let master = channel == ChannelRef::Master;
    let Some(place) = model::place_plugin(role, master, devices.len(), first, midi) else {
        return;
    };
    ctx.send(Action::Plugin(PluginAction::Add {
        plugin,
        target: DropTarget::Chain {
            channel,
            index: place.index(),
        },
    }));
}

/// Opens, draws and handles the menu of `trigger` for the chain of `channel` at `anchor`; call
/// it every frame.
pub fn show(
    ui: &mut Ui,
    ctx: &mut ViewCtx<'_>,
    trigger: &Response,
    channel: ChannelRef,
    anchor: Anchor,
) {
    let target = Target { channel };
    let ectx = ui.ctx().clone();
    let id = trigger.id.with("add_menu");
    let was_open = floating::is_open(&ectx, id);
    if trigger.clicked() {
        if was_open {
            floating::close(&ectx, id);
            ui.data_mut(|d| d.remove_temp::<Memory>(id));
            return;
        }
        floating::open(&ectx, id);
    } else if !was_open {
        return;
    }

    let mut mem: Memory = if was_open {
        ui.data(|d| d.get_temp(id)).unwrap_or_default()
    } else {
        Memory::default()
    };
    let t = ctx.lang;
    let width = metrics::ADD_MENU_WIDTH.max(trigger.rect.width());
    let field_id = id.with("search");
    let popup = Popover::new(trigger, id, t.devices_add_device())
        .max_height(metrics::ADD_MENU_MAX_HEIGHT, metrics::ADD_MENU_MARGIN)
        .focus_on_outside(false);
    let popup = match anchor {
        Anchor::TopLeft => popup.overlay(trigger.rect),
        Anchor::Below => popup,
    };
    let result = popup.show(|ui, max_h| {
        let mut by_key = false;
        if was_open {
            let (down, up, enter) = ui.input_mut(|i| {
                (
                    i.consume_key(Modifiers::NONE, Key::ArrowDown),
                    i.consume_key(Modifiers::NONE, Key::ArrowUp),
                    i.consume_key(Modifiers::NONE, Key::Enter),
                )
            });
            if down || up || enter {
                let listed = plugins(&rows(ctx, &mem.query, target.master()));
                if down && !listed.is_empty() {
                    mem.highlight = (mem.highlight + 1).min(listed.len() - 1);
                }
                if up {
                    mem.highlight = mem.highlight.saturating_sub(1);
                }
                if enter {
                    return (true, listed.get(mem.highlight).cloned());
                }
                by_key = down || up;
            }
        }
        ui.set_width(width - 2.0 * space::SPACE_1);
        ui.spacing_mut().item_spacing.y = metrics::ADD_MENU_GAP;
        ui.ctx().memory_mut(|m| m.request_focus(field_id));
        let before = mem.query.clone();
        ui.add(
            TextField::new(&mut mem.query, t.devices_add_search())
                .hint(t.devices_add_search())
                .id(field_id),
        );
        let listed = rows(ctx, &mem.query, target.master());
        let count = plugins(&listed).len();
        if mem.query != before {
            mem.highlight = 0;
        }
        mem.highlight = mem.highlight.min(count.saturating_sub(1));
        let mut choice = None;
        let list_h = max_h - 2.0 * space::SPACE_1 - size::CONTROL - metrics::ADD_MENU_GAP;
        ScrollArea::vertical()
            .max_height(list_h.max(0.0))
            .auto_shrink([false, true])
            .show(ui, |ui| list(ui, &listed, &mut mem, &mut choice, by_key));
        (choice.is_some(), choice)
    });
    match result {
        Some((false, _)) => {
            ui.data_mut(|d| d.insert_temp(id, mem));
        }
        Some((true, choice)) => {
            floating::close(&ectx, id);
            ui.data_mut(|d| d.remove_temp::<Memory>(id));
            trigger.request_focus();
            if let Some(plugin) = choice {
                add(ctx, channel, plugin);
            }
        }
        None => {
            ui.data_mut(|d| d.remove_temp::<Memory>(id));
            ectx.memory_mut(|m| m.surrender_focus(field_id));
        }
    }
}

fn list(ui: &mut Ui, rows: &[Row], mem: &mut Memory, choose: &mut Option<PluginRef>, by_key: bool) {
    let t = komponist_ui::lang(ui.ctx());
    let ppp = ui.pixels_per_point();
    let width = ui.available_width();
    ui.spacing_mut().item_spacing.y = 0.0;
    if !rows
        .iter()
        .any(|r| matches!(r.kind, RowKind::Plugin { .. }))
    {
        let (rect, r) = ui.allocate_exact_size(vec2(width, size::MENU_ROW), Sense::hover());
        r.widget_info(|| WidgetInfo::labeled(Role::Label, true, t.devices_add_no_match()));
        let style = typography::UI;
        let g = w::galley(
            ui,
            t.devices_add_no_match(),
            fonts::font_id(&style),
            style.line_height,
        );
        let pos = w::text_pos(rect, &g, rect.left() + space::SPACE_2, ppp);
        ui.painter().galley(pos, g, color32(color::TEXT_3));
        return;
    }
    let moved = ui.input(|i| i.pointer.delta() != egui::Vec2::ZERO || i.pointer.any_pressed());
    let mut index = 0;
    for row in rows {
        let sense = if matches!(row.kind, RowKind::Plugin { .. }) {
            Sense::click()
        } else {
            Sense::hover()
        };
        let (rect, r) = ui.allocate_exact_size(vec2(width, size::MENU_ROW), sense);
        let left = rect.left() + space::SPACE_2;
        match &row.kind {
            RowKind::Plugin { plugin, .. } => {
                let mine = index;
                index += 1;
                if r.hovered() && moved {
                    mem.highlight = mine;
                }
                let highlighted = mem.highlight == mine;
                r.widget_info(|| {
                    WidgetInfo::selected(Role::ListBoxOption, true, highlighted, &row.name)
                });
                w::accesskit(&r, |n| {
                    n.set_selected(highlighted);
                    if !row.tag.is_empty() {
                        n.set_description(row.tag.as_str());
                    }
                });
                if r.clicked() {
                    *choose = Some(plugin.clone());
                }
                if by_key && highlighted {
                    r.scroll_to_me(None);
                }
                let look = row_look(highlighted, true);
                if let Some(fill) = look.fill {
                    px::fill(ui.painter(), rect, radius::S, fill);
                }
                let style = typography::UI;
                let g = w::galley(ui, &row.name, fonts::font_id(&style), style.line_height);
                let pos = w::text_pos(rect, &g, left, ppp);
                ui.painter().galley(pos, g, look.text);
                let small = typography::SMALL;
                let g = w::galley(ui, &row.tag, fonts::font_id(&small), small.line_height);
                let x = rect.right() - space::SPACE_2 - g.size().x;
                let ink = if highlighted {
                    look.text
                } else {
                    color32(color::TEXT_3)
                };
                ui.painter().galley(w::text_pos(rect, &g, x, ppp), g, ink);
            }
            RowKind::Section => {
                let g = w::styled_galley(ui, &row.name, &typography::LABEL);
                let y = rect.bottom() - space::SPACE_1 - g.size().y;
                let pos = pos2(px::snap(left, ppp), px::snap(y, ppp));
                ui.painter().galley(pos, g, color32(color::TEXT_3));
            }
            _ => {
                let small = typography::SMALL;
                let g = w::galley(ui, &row.name, fonts::font_id(&small), small.line_height);
                let pos = w::text_pos(rect, &g, left, ppp);
                ui.painter().galley(pos, g, color32(color::TEXT_3));
            }
        }
    }
}
