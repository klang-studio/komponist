//! The cells of a device body (WP-83, WP-84): every [`WidgetKind`] is drawn by its widget from
//! `komponist_ui::widgets::device`, bound to the parameter the cell names (a graph to the
//! parameters of its slots, [`GraphBinding`]). Values
//! travel as the parameter model gives them: knobs, mini faders and continuous number fields in
//! normalised 0–1 space (so log and dB scales turn evenly), integer, stepped and enum parameters
//! as plain values. Every change goes out as `PluginAction::SetParam`, an undo step per drag (or
//! wheel burst) and per click, key step, text entry or reset ([`touch`]).
//!
//! A widget that edits no parameter (the pad grid, the gain-reduction meter) keeps its small state
//! (selected pad, held reduction) in egui memory until the device runtime (WP-85, WP-87) feeds it.

use egui::{Id, Rect, Role, Sense, Ui, WidgetInfo};
use komponist_device_dsp::eq_curve::CURVE_RATE;
use komponist_i18n::Lang;
use komponist_model::DeviceId;
use komponist_model::params::{ParamContext, ParamId, ParamKind, Scale, Unit, resolve};
use komponist_plugin_api::device_assets::{AssetKind, AssetStatus};
use komponist_plugin_api::native_layout::PadBank;
use komponist_tokens::egui_support::color32;
use komponist_tokens::typography;
use komponist_tokens::{TrackPalette, color, device, radius};
use komponist_ui::widgets::context_menu::{ContextMenu, Entry};
use komponist_ui::widgets::device::KnobCellOptions;
use komponist_ui::widgets::device::choice::{
    DropdownCell, Glyph, Segment, SegmentOption, ToggleButton, Wave,
};
use komponist_ui::widgets::device::graph::configs::{self, band};
use komponist_ui::widgets::device::graph::{
    AreaAction, Axis, AxisKind, Bind, Graph, GraphEvent, GraphSpec, Handle, HandleLook, Look,
    MarkerHead, Pred, SlotInfo,
};
use komponist_ui::widgets::device::knob_cell::KnobCell;
use komponist_ui::widgets::device::meter_gr::{self, GrHold, MeterGr};
use komponist_ui::widgets::device::mini_fader::{Fill, MiniFader};
use komponist_ui::widgets::device::number::Number;
use komponist_ui::widgets::device::pad_grid::{Pad, PadGrid};
use komponist_ui::widgets::dropdown::{Item, RowDetails};
use komponist_ui::widgets::number_field::{open_value_entry, parse_number};
use komponist_ui::{fonts, px};

use super::asset_waveform::{self, TrimScale};
use super::layout::{
    BAND, Cell, CellParam, ENV_OP, GraphBinding, GraphConfig, LFO_VIEW, OSC_VIEW, SEL, WidgetKind,
};
use super::metrics;
use super::model::{self, Card, Param};
use super::waveform_slices;
use crate::actions::{Action, EditAction, PluginAction, UiAction};
use crate::platform::Platform;
use crate::views::gesture::{Touch, gesture_actions, gesture_touch};
use crate::views::track_macros::Pick as ParamMenu;
use komponist_model::format::note_name;

/// The memory slot of the context placeholders (`{band}`, `{env_op}`, `{sel}`) of a device.
fn context_id(device: DeviceId) -> Id {
    Id::NULL.with(("komponist_device_context", device.0))
}

/// The placeholders a device's layout resolves with until a view sets them: operator 1, band 1,
/// pad 1.
pub(super) fn default_context() -> ParamContext {
    ParamContext::new()
        .with(ENV_OP, 1)
        .with(BAND, 1)
        .with(SEL, 1)
}

/// Populate a panel's named choices before any selector has been used.
pub(crate) fn choice_defaults(layout: &super::layout::DeviceLayout) -> ParamContext {
    let mut ctx = ParamContext::new();
    for cell in layout.pages.iter().flat_map(|page| &page.cells) {
        if let CellParam::Choice { key, options, .. } = &cell.param
            && ctx.get(key).is_none()
        {
            choose(&mut ctx, key, options, 0);
        }
    }
    ctx
}

/// Sets placeholder `key` to the value of entry `index` of `options` and `{key}_label` to its
/// label ([`CellParam::Choice`]).
fn choose(ctx: &mut ParamContext, key: &str, options: &[(&str, &str)], index: usize) {
    if let Some((value, label)) = options.get(index) {
        ctx.set(key, value);
        ctx.set(&format!("{key}_label"), label);
    }
}

/// The context of `device`'s cells: the defaults with what the views set ([`set_context`]).
pub(super) fn context(ctx: &egui::Context, device: DeviceId) -> ParamContext {
    ctx.data(|d| d.get_temp::<ParamContext>(context_id(device)))
        .unwrap_or_else(default_context)
}

/// The pad (0-based) the sampler `device` has selected (`{sel}`).
pub(crate) fn selected_pad(ctx: &egui::Context, device: DeviceId) -> usize {
    selected_entry(&context(ctx, device), SEL, 255).saturating_sub(1)
}

/// Selects pad `pad` (0-based) of the sampler `device` and shows its page.
pub(crate) fn select_pad(ctx: &egui::Context, device: DeviceId, pad: usize) {
    set_context(ctx, device, SEL, pad + 1);
    set_context(ctx, device, PAD_OVERVIEW, 0);
}

/// The context placeholder that is `0` while a pad bank with an overview page shows a pad's page;
/// unset (the start) or `1`, the overview page shows.
const PAD_OVERVIEW: &str = "pad_overview";

/// Shows the overview page of `device`'s pad bank; the selected pad stays selected.
pub(crate) fn show_pad_overview(ctx: &egui::Context, device: DeviceId) {
    set_context(ctx, device, PAD_OVERVIEW, 1);
}

/// Whether `device` shows the overview page if its pad bank has one.
pub(crate) fn pad_overview_page(ctx: &egui::Context, device: DeviceId) -> bool {
    context(ctx, device).get(PAD_OVERVIEW) != Some("0")
}

/// The page `device`'s pad bank `bank` shows: the overview page, or the selected pad's page.
/// Local navigation: it never writes a parameter.
pub(crate) fn pad_bank_page(ctx: &egui::Context, device: DeviceId, bank: &PadBank) -> usize {
    if bank.overview && pad_overview_page(ctx, device) {
        0
    } else {
        bank.first_pad_page() + selected_pad(ctx, device).min(bank.pads.len().saturating_sub(1))
    }
}

/// Sets placeholder `key` of `device`'s context (the selected EQ band, the operator whose envelope
/// shows) to `value`. Returns whether it changed.
pub(super) fn set_context(
    cu: &egui::Context,
    device: DeviceId,
    key: &str,
    value: impl std::fmt::Display,
) -> bool {
    let mut ctx = context(cu, device);
    let before = ctx.get(key).map(str::to_owned);
    ctx.set(key, &value);
    let changed = before.as_deref() != ctx.get(key);
    if changed {
        cu.data_mut(|d| d.insert_temp(context_id(device), ctx));
    }
    changed
}

/// One cell: the widget of its kind bound to its parameter; the placeholder for a widget the
/// parameter's kind does not fit.
pub(crate) fn draw_cell(
    cu: &mut Ui,
    out: &mut Vec<Action>,
    card: &Card,
    palette: &TrackPalette,
    cell: &Cell,
    rect: Rect,
    defaults: &ParamContext,
) {
    let mut ctx = context(cu.ctx(), card.device);
    ctx.fill_missing(defaults);
    let native = card.native_cell(cell);
    // A slider list draws its own selector as tabs.
    if let Some(selector) = native
        .filter(|_| cell.widget != WidgetKind::SliderList)
        .and_then(|cell| cell.selector.as_ref())
    {
        let layout = card.native_layout.as_ref().expect("native selector");
        let locale = komponist_ui::lang(cu.ctx()).code();
        let text = |labels| layout.label(labels, locale).unwrap_or_default();
        let label = text(&selector.labels);
        let options = card.selector_options(selector);
        let id = native_selection_id(card, &selector.key);
        let count = options.len();
        let mut selected = native_selection(cu.ctx(), id, count);
        let changed = if cell.widget == WidgetKind::ColumnSelect {
            draw_column_selector(cu, cell, rect, count, selected, |index| {
                format!("{label} {}", text(&options[index]))
            })
        } else if cell.widget == WidgetKind::Dropdown {
            let names: Vec<_> = options.iter().map(text).collect();
            let items: Vec<Item<'_>> = names.iter().map(|name| Item::new(name)).collect();
            let mut details = vec![RowDetails::default(); count];
            for heading in &selector.option_headings {
                if let Some(row) = details.get_mut(usize::from(heading.before)) {
                    row.heading = Some(text(&heading.labels));
                }
            }
            cu.put(
                rect,
                DropdownCell::new(label, &items, &mut selected)
                    .cols(cell.cols)
                    .headings(&details),
            )
            .changed()
            .then_some(selected)
        } else {
            let entries: Vec<_> = options
                .iter()
                .map(|labels| SegmentOption::text(text(labels)))
                .collect();
            cu.put(
                rect,
                Segment::new(label, &entries, &mut selected).cols(cell.cols),
            )
            .changed()
            .then_some(selected)
        };
        if let Some(selected) = changed {
            set_native_selection(cu.ctx(), card, &selector.key, selected);
        }
        return;
    }
    if let CellParam::List(list) = &cell.param {
        // A list under a condition that is not met is dimmed and takes no input.
        cu.add_enabled_ui(enabled(card, cell), |cu| {
            super::param_list::draw(cu, out, card, palette, list, (cell.col, cell.row), rect);
        });
        return;
    }
    if let CellParam::Grid(grid) = &cell.param {
        super::param_grid::draw(
            cu,
            out,
            card,
            palette,
            grid,
            &ctx,
            (cell.col, cell.row),
            rect,
        );
        return;
    }
    if let CellParam::Select { key, count } = &cell.param {
        match cell.widget {
            WidgetKind::Segment => select_segment(cu, card, cell, key, *count, &ctx, rect),
            WidgetKind::ColumnSelect => column_select(cu, card, cell, key, *count, &ctx, rect),
            _ => placeholder(cu, cell, None, rect),
        }
        return;
    }
    if let CellParam::Choice {
        key,
        label,
        options,
        headings,
        ..
    } = &cell.param
    {
        let picked = match cell.widget {
            WidgetKind::Segment | WidgetKind::Dropdown => {
                choice(cu, cell, (key, label), options, headings, &ctx, rect)
            }
            _ => {
                placeholder(cu, cell, None, rect);
                None
            }
        };
        if let Some(index) = picked {
            select_in_context(cu.ctx(), card, key, index);
        }
        return;
    }
    let band = ctx
        .get(BAND)
        .and_then(|band| band.parse::<usize>().ok())
        .unwrap_or(1);
    // A control without a parameter under the selected option (#421) or under the value of the
    // parameter it follows (#459) stays in place, dimmed; it is named after a binding it has.
    let mut unused = false;
    let mut named = native.and_then(|cell| cell.variant_bindings().next());
    let variant_control = native.and_then(|cell| {
        let selected = |count| {
            cell.follows
                .as_ref()
                .map(|key| native_selection(cu.ctx(), native_selection_id(card, key), count))
        };
        if !cell.value_variants.is_empty() {
            let entry = cell
                .value_variants
                .get(selected(cell.value_variants.len()).unwrap_or(0))?;
            named = entry.variants.iter().flatten().next();
            let binding = card
                .param(&ParamId::plugin(entry.param_id))
                .and_then(|driver| {
                    let minimum = card.wire_value(driver, driver.info.range().0);
                    entry.binding_at(card.wire_value(driver, driver.value), minimum)
                });
            unused = binding.is_none();
            return binding;
        }
        if let Some(index) = selected(cell.variants.len()) {
            let variant = cell.variants.get(index)?;
            unused = variant.is_none();
            return variant.as_ref();
        }
        let last = cell.band_controls.len().checked_sub(1)?;
        cell.band_controls.get(band.saturating_sub(1).min(last))
    });
    if unused {
        let name = named
            .and_then(|binding| {
                let layout = card.native_layout.as_ref()?;
                let labels = native?.card_labels.as_ref().or(binding.labels.as_ref())?;
                layout.label(labels, komponist_ui::lang(cu.ctx()).code())
            })
            .or_else(|| {
                let binding = named?;
                Some(card.param(&ParamId::plugin(binding.param_id))?.name())
            })
            .unwrap_or_default();
        let description = named
            .and_then(|binding| card.param(&ParamId::plugin(binding.param_id)))
            .map(Param::name)
            .filter(|full| *full != name);
        unused_control(cu, cell, name, description, rect);
        return;
    }
    // A control whose value the device does not use now (pulse width without the pulse shape)
    // is dimmed and takes no input.
    if !enabled(card, cell) {
        cu.visuals_mut().disabled_alpha = komponist_ui::widgets::metrics::base::LOCKED_OPACITY;
        let mut inner = cell.clone();
        inner.enabled_when = None;
        cu.add_enabled_ui(false, |cu| {
            draw_cell(cu, out, card, palette, &inner, rect, defaults);
        });
        return;
    }
    let param = if let Some(binding) = variant_control {
        card.param(&ParamId::plugin(binding.param_id))
    } else {
        match &cell.param {
            CellParam::Id(id) => card.param(id),
            CellParam::Template(t) => resolve(t, &ctx).ok().and_then(|id| card.param(&id)),
            _ => None,
        }
    };
    if param.is_some_and(|p| waveform_slices::hides_control(card, p.wire)) {
        return;
    }
    // The card shows the cell's card labels (#471), else the parameter's name.
    let localized = param.and_then(|param| {
        let layout = card.native_layout.as_ref()?;
        let labels = if let Some(labels) = native?.card_labels.as_ref() {
            labels
        } else if let Some(binding) = variant_control {
            binding.labels.as_ref()?
        } else {
            native?.labels.as_ref()?
        };
        let label = layout.label(labels, komponist_ui::lang(cu.ctx()).code())?;
        let mut localized = param.clone();
        localized.info.name = label.to_owned();
        Some(localized)
    });
    let param = localized.as_ref().or(param);
    let param = param.map(|p| control_alternate(card, p));
    if let Some(control) = param.and_then(|p| card.macros.get(&p.info.id)) {
        control.paint_ground(cu, rect);
    }
    let drawn = match (cell.widget, param) {
        (WidgetKind::Knob | WidgetKind::KnobLarge, Some(p)) => {
            knob(cu, out, card, cell, p, palette, rect);
            true
        }
        (WidgetKind::Number, Some(p)) => number(cu, out, card, cell, p, rect),
        (WidgetKind::Segment, Some(p)) => segment(cu, out, card, cell, p, rect),
        (WidgetKind::ToggleButton, Some(p)) => toggle(cu, out, card, cell, p, palette, rect),
        (WidgetKind::Dropdown, Some(p)) => dropdown(cu, out, card, cell, p, rect),
        (WidgetKind::MiniFader, Some(p)) => {
            mini_fader(cu, out, card, cell, p, palette, rect);
            true
        }
        (WidgetKind::MeterGr, _) => {
            meter(cu, card, cell, rect);
            true
        }
        (WidgetKind::PadGrid, _) => card.pad_bank().is_some_and(|bank| {
            native_pads(cu, out, card, cell, palette, rect, bank);
            true
        }),
        (WidgetKind::Graph, _) => graph(cu, out, card, palette, cell, &ctx, rect),
        (WidgetKind::ActionMenu, _) => action_menu(cu, out, card, cell, rect),
        (WidgetKind::Canvas, _) => super::canvas::draw(cu, out, card, cell, palette, rect),
        (WidgetKind::SliderList, _) => super::slider_list::draw(cu, out, card, cell, palette, rect),
        _ => false,
    };
    if !drawn {
        placeholder(cu, cell, param, rect);
    }
}

/// Whether the parameter `cell` names in its condition has a value in which the cell's control is
/// used (always without a condition or while the parameter is unknown).
fn enabled(card: &Card, cell: &Cell) -> bool {
    cell.enabled_when.as_ref().is_none_or(|condition| {
        card.param(&condition.param).is_none_or(|driver| {
            let wire = card.wire_value(driver, driver.value);
            (condition.min..=condition.max).contains(&wire)
        })
    })
}

/// A control in place for a selection under which it has no parameter: its kind with an empty
/// value („—“; a toggle button off), dimmed, with its role and name.
/// A dimmed control without a parameter now, named `name`; `description` is the full name of a
/// shorter card label (#471).
fn unused_control(cu: &mut Ui, cell: &Cell, name: &str, description: Option<&str>, rect: Rect) {
    let empty = komponist_ui::lang(cu.ctx()).devices_unused_value();
    cu.visuals_mut().disabled_alpha = komponist_ui::widgets::metrics::base::LOCKED_OPACITY;
    let response = cu.add_enabled_ui(false, |cu| match cell.widget {
        WidgetKind::Dropdown | WidgetKind::ActionMenu => {
            let mut none = usize::MAX;
            Some(
                cu.put(
                    rect,
                    DropdownCell::new(name, &[], &mut none)
                        .cols(cell.cols)
                        .placeholder(empty),
                ),
            )
        }
        WidgetKind::Number => {
            let mut value = 0.0;
            Some(
                cu.put(
                    rect,
                    Number::new(&mut value, name.to_owned())
                        .cols(cell.cols)
                        .format(|_| empty.to_owned()),
                ),
            )
        }
        WidgetKind::Knob | WidgetKind::KnobLarge => {
            let mut value = 0.0;
            let mut knob = KnobCell::new(&mut value, name.to_owned())
                .format(|_| empty.to_owned())
                .options(KnobCellOptions {
                    disabled: true,
                    ..KnobCellOptions::default()
                });
            if cell.widget == WidgetKind::KnobLarge {
                knob = knob.large();
            }
            let knob =
                cu.scope_builder(
                    egui::UiBuilder::new().max_rect(rect).layout(
                        egui::Layout::centered_and_justified(egui::Direction::TopDown),
                    ),
                    |ui| ui.add(knob),
                );
            Some(knob.inner)
        }
        WidgetKind::Segment => {
            // One unselected segment that reads „—“.
            let options = [SegmentOption::text(empty)];
            let mut none = usize::MAX;
            Some(
                cu.put(
                    rect,
                    Segment::new(name, &options, &mut none)
                        .cols(cell.cols)
                        .description(description),
                ),
            )
        }
        WidgetKind::ToggleButton => {
            // Off: a switch has no empty value of its own.
            let mut off = false;
            Some(cu.put(rect, ToggleButton::new(name, &mut off).cols(cell.cols)))
        }
        WidgetKind::MiniFader => {
            let mut value = 0.0;
            Some(
                cu.put(
                    rect,
                    MiniFader::new(&mut value, name.to_owned())
                        .rows(cell.rows)
                        .format(|_| empty.to_owned()),
                ),
            )
        }
        _ => {
            placeholder(cu, cell, None, rect);
            None
        }
    });
    if let (Some(response), Some(description)) = (response.inner, description) {
        cu.ctx()
            .accesskit_node_builder(response.id, |node| node.set_description(description));
    }
}

pub(super) fn set(out: &mut Vec<Action>, card: &Card, p: &Param, plain: f64) {
    if card
        .macros
        .get(&p.info.id)
        .is_some_and(|control| control.driver.is_some())
    {
        return;
    }
    let plain = p.snap(plain);
    if plain != p.value {
        out.push(Action::Plugin(PluginAction::SetParam {
            device: card.device,
            id: p.wire,
            value: card.wire_value(p, plain),
        }));
    }
}

/// A parameter's control was touched: the inspector and the status line follow (`TouchParam`).
/// `r` is the control's response; `entry` is the text its entry opens with (`None`: a choice, a
/// switch: no "Wert eingeben"); `double_click_resets` is true for knobs and faders (the menu's
/// shortcut column says "Doppelklick"), false for the others ("Alt-Klick"). `change` is the plain
/// value the control just gave, if it changed.
///
/// The change is one undo step: a drag or a burst of wheel notches is bracketed into a gesture
/// (`BeginParamGesture` … `EndGesture`, like the mixer's faders); a click, a key step, a text entry
/// and the menu's reset are a step each.
///
/// The right-click menu: "Auf Standard" (the reset) and, for a control with text entry, "Wert
/// eingeben" and "Automation zeigen" for automatable parameters.
#[allow(clippy::too_many_arguments)]
pub(super) fn touch(
    cu: &Ui,
    out: &mut Vec<Action>,
    card: &Card,
    p: &Param,
    r: &egui::Response,
    entry: Option<String>,
    double_click_resets: bool,
    change: Option<f64>,
) {
    let t = komponist_ui::lang(cu.ctx());
    let full = full_name(card, p);
    if let Some(description) = described(card, p) {
        cu.ctx()
            .accesskit_node_builder(r.id, |node| node.set_description(description));
    }
    let control = card.macros.get(&p.info.id);
    if let Some(control) = control {
        let range = control.driver.as_ref().map(|driver| {
            t.devices_range(
                p.text_at(card.value_at_normalized(p, f64::from(driver.range.0))),
                p.text_at(card.value_at_normalized(p, f64::from(driver.range.1))),
            )
        });
        control.decorate(cu, r, r.rect, range.as_deref());
    }
    let intercepted = control.is_some_and(|control| control.intercept(r, change.is_some(), out));
    if !intercepted {
        gesture_actions(
            r,
            change.is_some(),
            || begin_param(card, p.wire),
            out,
            |out| {
                if let Some(plain) = change {
                    set(out, card, p, plain);
                }
            },
        );
    }
    if r.is_pointer_button_down_on() || r.drag_stopped() || r.clicked() {
        out.push(touch_action(card, p, r.dragged()));
    }
    if r.is_pointer_button_down_on() || r.dragged() {
        mark_editing(cu.ctx(), card, &[p.wire]);
    }
    let mut enter = Entry::action(t.devices_enter_value(), ParamMenu::Enter);
    if entry.is_none() {
        enter = enter.disabled();
    }
    let mut entries = vec![
        Entry::action(t.devices_to_default(), ParamMenu::Default).shortcut(
            if double_click_resets {
                t.devices_to_default_shortcut()
            } else {
                Platform::current().pick(
                    t.devices_to_default_alt_shortcut(),
                    t.devices_to_default_alt_shortcut_mac(),
                )
            },
        ),
        enter,
    ];
    let owner = card.automation_owner.filter(|_| p.info.automatable);
    if owner.is_some() {
        entries.push(Entry::action(
            t.automation_show_menu(),
            ParamMenu::Automation,
        ));
    }
    let pick = if let Some(control) = control {
        control.menu(t, &entries, r)
    } else {
        ContextMenu::new(t.devices_parameter(), &entries).show_on(r)
    };
    if let Some(action) = pick.and_then(|pick| control?.menu_action(pick)) {
        out.push(action);
        return;
    }
    match pick {
        Some(ParamMenu::Default) => {
            set(out, card, p, p.info.default);
            out.push(touch_action(card, p, false));
        }
        Some(ParamMenu::Enter) => {
            if let Some(text) = entry {
                open_value_entry(cu.ctx(), r.id, text);
            }
            out.push(touch_action(card, p, false));
        }
        Some(ParamMenu::Automation) => {
            if let Some(owner) = owner {
                out.push(Action::Automation(
                    crate::views::automation::Action::ShowTarget {
                        owner,
                        replace: None,
                        target: komponist_model::automation::AutomationTarget::Param {
                            device: card.device,
                            param: p.info.id.clone(),
                        },
                        label: format!("{} · {full}", card.name),
                    },
                ));
            }
        }
        _ => {}
    }
}

/// The full name of the parameter the card shows as `p`, which may carry a shorter card label.
fn full_name<'c>(card: &'c Card, p: &'c Param) -> &'c str {
    card.param(&p.info.id).map_or(p.name(), Param::name)
}

/// The accessible description of a control the card names shorter than its parameter („Attack“
/// under „Hüllkurve: Mod 3“): the full name, which screen readers announce after it (#471).
fn described<'c>(card: &'c Card, p: &'c Param) -> Option<&'c str> {
    Some(full_name(card, p)).filter(|full| *full != p.name())
}

/// Records that a gesture on the parameters `wires` of the card's device is in progress in this
/// frame, for canvases that show it ([`editing`]); a two-axis drag edits two at once.
pub(super) fn mark_editing(ctx: &egui::Context, card: &Card, wires: &[u32]) {
    let frame = ctx.cumulative_frame_nr();
    ctx.data_mut(|data| {
        let slot = editing_slot(card);
        let mut edited = data
            .get_temp::<(Vec<u32>, u64)>(slot)
            .filter(|(_, at)| *at == frame)
            .map(|(edited, _)| edited)
            .unwrap_or_default();
        for wire in wires {
            if !edited.contains(wire) {
                edited.push(*wire);
            }
        }
        data.insert_temp(slot, (edited, frame));
    });
}

/// The parameters a gesture on the card's device edits, if one was in progress in this frame or
/// the last one (a canvas may draw before the control that is held).
pub(super) fn editing(ctx: &egui::Context, card: &Card) -> Vec<u32> {
    let frame = ctx.cumulative_frame_nr();
    ctx.data(|data| data.get_temp::<(Vec<u32>, u64)>(editing_slot(card)))
        .filter(|(_, at)| at + 1 >= frame)
        .map(|(edited, _)| edited)
        .unwrap_or_default()
}

fn editing_slot(card: &Card) -> Id {
    Id::unique(("komponist_editing", card.device))
}

/// Opens the undo gesture of parameter `id` of the card's device.
pub(super) fn begin_param(card: &Card, id: u32) -> Action {
    Action::Plugin(PluginAction::BeginParamGesture {
        device: card.device,
        id,
    })
}

pub(super) fn touch_action(card: &Card, p: &Param, dragging: bool) -> Action {
    Action::Ui(UiAction::TouchParam {
        device: card.device,
        param: p.info.id.clone(),
        dragging,
    })
}

/// Memory slot of a cell's own state.
fn slot(cu: &Ui, cell: &Cell, what: &str) -> Id {
    cu.scope_id().with((
        "komponist_cell",
        cell.col,
        cell.row,
        match cell.half {
            None => 0,
            Some(super::layout::Half::Top) => 1,
            Some(super::layout::Half::Bottom) => 2,
        },
        what,
    ))
}

/// `text` split into the number and its trailing unit: „420 Hz“ → („420“, „Hz“), „L 14“ stays whole.
pub(super) use komponist_ui::widgets::device::split_value_unit as split_unit;

/// Keep a value editor attached to its wire parameter when a cell is rebound.
fn put_param_editor(
    cu: &mut Ui,
    rect: Rect,
    cell: &Cell,
    param: &Param,
    widget: impl egui::Widget,
) -> egui::Response {
    cu.scope_builder(
        egui::UiBuilder::new()
            .id_salt(slot(cu, cell, "parameter-entry").with(param.wire))
            .max_rect(rect)
            .layout(egui::Layout::centered_and_justified(
                egui::Direction::TopDown,
            )),
        |ui| ui.add(widget),
    )
    .inner
}

pub(super) fn parse_display_number(text: &str, displayed_unit: &str, unit: Unit) -> Option<f64> {
    let percent =
        unit == Unit::Percent && (displayed_unit == "%" || text.trim_end().ends_with('%'));
    if unit == Unit::Hz {
        // A frequency shown in kilohertz („6.0 kHz“) takes a bare number in kilohertz too; a
        // typed unit wins over the shown one.
        let typed = text.trim_end().to_lowercase();
        let kilo = typed.ends_with("khz") || (!typed.ends_with("hz") && displayed_unit == "kHz");
        let suffix = if typed.ends_with("khz") {
            "kHz"
        } else if typed.ends_with("hz") {
            "Hz"
        } else {
            ""
        };
        return parse_number(text, suffix).map(|value| if kilo { value * 1000.0 } else { value });
    }
    let suffix = if percent { "%" } else { displayed_unit };
    parse_number(text, suffix).map(|value| if percent { value / 100.0 } else { value })
}

/// Keep a typed edit out of the frame's numeric gesture until CLAP parses it.
pub(super) fn commit_param_text(
    out: &mut Vec<Action>,
    card: &Card,
    p: &Param,
    edit: std::cell::RefCell<Option<String>>,
    fallback: impl FnOnce(&str) -> Option<f64>,
) {
    if let Some(text) = edit.into_inner() {
        let fallback = fallback(&text).map(|plain| card.wire_value(p, plain));
        out.push(Action::Plugin(PluginAction::SetParamText {
            device: card.device,
            id: p.wire,
            text,
            fallback,
        }));
    }
}

/// Pan and symmetric signed pitch-like ranges have their zero at the centre.
fn bipolar_knob(info: &komponist_model::params::ParamInfo) -> bool {
    match info.kind {
        ParamKind::Float {
            scale: Scale::Pan, ..
        } => true,
        ParamKind::Float {
            min,
            max,
            scale: Scale::Lin,
            ..
        } => min < 0.0 && min == -max,
        ParamKind::Int { min, max } => min < 0 && min.checked_neg() == Some(max),
        _ => false,
    }
}

/// A knob, driven in normalised space (so log and dB parameters turn evenly).
fn knob(
    cu: &mut Ui,
    out: &mut Vec<Action>,
    card: &Card,
    cell: &Cell,
    p: &Param,
    palette: &TrackPalette,
    rect: Rect,
) {
    let info = &p.info;
    let mut value = info.to_normalized(p.value);
    let mix_ab = info.id.as_str() == "osc_mix"
        || card
            .native_layout
            .as_ref()
            .and_then(|layout| layout.author_ids())
            .and_then(|ids| ids.get("osc_mix"))
            .is_some_and(|wire| *wire == p.wire);
    let text_entry = std::cell::RefCell::new(None);
    let mut w = KnobCell::new(&mut value, p.name().to_owned())
        .default_value(info.default_normalized())
        .redirect(
            card.macros
                .get(&p.info.id)
                .is_some_and(crate::views::track_macros::Control::redirects),
        )
        .bipolar(mix_ab || bipolar_knob(info))
        .format(|n| p.text_at(info.to_plain(n)));
    if card
        .parameter_display(p)
        .is_some_and(|display| display.plugin_text)
    {
        w = w.parse(|text| {
            text_entry.replace(Some(text.to_owned()));
            None
        });
    }
    if cell.widget == WidgetKind::KnobLarge {
        w = w.large();
    }
    // A knob whose value is not used while a switch is on (makeup under auto-makeup).
    let unused = cell
        .disabled_by
        .as_ref()
        .and_then(|id| card.param(id))
        .is_some_and(|flag| flag.value >= 0.5);
    w = w.options(KnobCellOptions {
        disabled: unused,
        value_color: Some(color32(palette.base)),
        automation_dot: card
            .automation
            .contains_key(&p.info.id)
            .then(|| color32(palette.base)),
        modulation: card
            .macros
            .get(&p.info.id)
            .and_then(|control| control.modulation())
            .map(|mut arc| {
                arc.color = color32(palette.ink);
                arc
            }),
        ..KnobCellOptions::default()
    });
    let r = put_param_editor(cu, rect, cell, p, w);
    touch(
        cu,
        out,
        card,
        p,
        &r,
        Some(p.text_at(p.value)),
        true,
        r.changed().then(|| info.to_plain(value)),
    );
    let current = p.text_at(p.value);
    let unit = split_unit(&current, true).1;
    commit_param_text(out, card, p, text_entry, |text| {
        parse_display_number(text, unit, info.unit)
    });
}

/// A compact number field: plain values for integer and stepped parameters, normalised for
/// continuous ones.
fn number(
    cu: &mut Ui,
    out: &mut Vec<Action>,
    card: &Card,
    cell: &Cell,
    p: &Param,
    rect: Rect,
) -> bool {
    if let Some(duration_ms) = asset_waveform::trim_milliseconds(card, p.wire) {
        let trim = TrimScale::new(card, p, duration_ms);
        let display = |ms| komponist_ui::widgets::number_field::format_number(ms, 0);
        let current = trim.to_milliseconds(p.value);
        let mut time = current;
        let response = cu.put(
            rect,
            Number::new(&mut time, p.name())
                .range(0.0..=duration_ms)
                .default_value(trim.to_milliseconds(p.info.default))
                .unit("ms")
                .cols(cell.cols)
                .format(display),
        );
        touch(
            cu,
            out,
            card,
            p,
            &response,
            Some(display(current)),
            false,
            response.changed().then(|| trim.to_plain(time)),
        );
        return true;
    }
    let info = &p.info;
    let (min, max) = info.range();
    let steps = info.steps();
    let plain_step = match &info.kind {
        ParamKind::Int { .. } => Some(1.0),
        // A note value in place of a rate while synced (a parameter alternate, #421).
        ParamKind::Bool | ParamKind::Enum(_) if card.native_layout.is_some() => Some(1.0),
        ParamKind::Float { .. } if steps > 0 => Some((max - min) / f64::from(steps)),
        ParamKind::Float { .. } => None,
        _ => return false,
    };
    // The compatibility parameter model keeps compact localized values such as "15%".
    let native = card.native_layout.is_some();
    let current = p.text_at(p.value);
    let unit = split_unit(&current, native).1.to_owned();
    let plain_text = |v: f64| {
        let text = p.text_at(v);
        let (number, suffix) = split_unit(&text, native);
        if !unit.is_empty() && suffix == unit {
            number.to_owned()
        } else {
            text
        }
    };
    let text_entry = std::cell::RefCell::new(None);
    let use_plugin_text = card
        .parameter_display(p)
        .is_some_and(|display| display.plugin_text);
    let parse_plain = |text: &str| parse_display_number(text, &unit, info.unit);
    let read_text = |text: &str| {
        if use_plugin_text {
            text_entry.replace(Some(text.to_owned()));
            None
        } else {
            parse_plain(text)
        }
    };
    match plain_step {
        Some(step) => {
            let mut value = p.value;
            let w = Number::new(&mut value, p.name().to_owned())
                .range(min..=max)
                .step(step)
                .default_value(info.default)
                .unit(unit.clone())
                .cols(cell.cols)
                .format(plain_text)
                .parse(read_text);
            let r = put_param_editor(cu, rect, cell, p, w);
            touch(
                cu,
                out,
                card,
                p,
                &r,
                Some(plain_text(p.value)),
                false,
                r.changed().then_some(value),
            );
        }
        None => {
            let mut value = info.to_normalized(p.value);
            let w = Number::new(&mut value, p.name().to_owned())
                .default_value(info.default_normalized())
                .unit(unit.clone())
                .cols(cell.cols)
                .format(|n| plain_text(info.to_plain(n)))
                .parse(|t| read_text(t).map(|plain| info.to_normalized(plain)));
            let r = put_param_editor(cu, rect, cell, p, w);
            touch(
                cu,
                out,
                card,
                p,
                &r,
                Some(plain_text(p.value)),
                false,
                r.changed().then(|| info.to_plain(value)),
            );
        }
    }
    commit_param_text(out, card, p, text_entry, parse_plain);
    true
}

fn native_choices<'a>(
    card: &'a Card,
    cell: &Cell,
    wire: u32,
) -> Option<&'a [komponist_plugin_api::native_layout::Choice]> {
    let native = card.native_cell(cell)?;
    native
        .variant_bindings()
        .find(|binding| binding.param_id == wire)
        .map_or(native.choices.as_deref(), |binding| {
            binding.choices.as_deref()
        })
}

fn choices<'a>(
    card: &Card,
    cell: &Cell,
    p: &'a Param,
    lang: Lang,
) -> Option<(std::borrow::Cow<'a, [String]>, f64)> {
    use std::borrow::Cow;
    if let Some(layout) = &card.native_layout
        && let Some(choices) = native_choices(card, cell, p.wire)
    {
        let names = choices
            .iter()
            .map(|choice| {
                layout
                    .label(&choice.labels, lang.code())
                    .unwrap_or_default()
                    .to_owned()
            })
            .collect();
        return Some((Cow::Owned(names), f64::from(choices.first()?.value)));
    }
    p.info
        .switch_choices()
        .filter(|names| !names.is_empty())
        .map(|names| (Cow::Borrowed(names), 0.0))
}

fn index_of(value: f64, first: f64, n: usize) -> usize {
    ((value - first).round().max(0.0) as usize).min(n.saturating_sub(1))
}

fn segment(
    cu: &mut Ui,
    out: &mut Vec<Action>,
    card: &Card,
    cell: &Cell,
    p: &Param,
    rect: Rect,
) -> bool {
    let Some((names, first)) = choices(card, cell, p, komponist_ui::lang(cu.ctx())) else {
        return false;
    };
    let authored = native_choices(card, cell, p.wire);
    let options: Vec<SegmentOption<'_>> = names
        .iter()
        .enumerate()
        .map(|(i, n)| match choice_wave(card, p, authored, i) {
            Some(wave) => SegmentOption::glyph(n, Glyph::Wave(wave)),
            None => SegmentOption::text(n),
        })
        .collect();
    let mut selected = index_of(p.value, first, names.len());
    let r = cu.put(
        rect,
        Segment::new(p.name(), &options, &mut selected)
            .cols(cell.cols)
            .description(described(card, p)),
    );
    touch(
        cu,
        out,
        card,
        p,
        &r,
        None,
        false,
        r.changed().then_some(first + selected as f64),
    );
    true
}

fn choice_wave(
    card: &Card,
    param: &Param,
    authored: Option<&[komponist_plugin_api::native_layout::Choice]>,
    index: usize,
) -> Option<Wave> {
    use komponist_plugin_api::native_layout::ChoiceGlyph;
    if card.native_layout.is_some() || param.info.id.plugin_id().is_some() {
        return match authored?.get(index)?.glyph? {
            ChoiceGlyph::WaveSine => Some(Wave::Sine),
            ChoiceGlyph::WaveTriangle => Some(Wave::Triangle),
            ChoiceGlyph::WaveSaw => Some(Wave::Saw),
            ChoiceGlyph::WaveSquare => Some(Wave::Square),
        };
    }
    wave_of(param, index)
}

/// The icon of choice `index` of an oscillator wave or LFO shape parameter: the first four choices
/// are sine, triangle, saw and square in every language (`va_curve::WAVES`); anything else is text.
fn wave_of(p: &Param, index: usize) -> Option<Wave> {
    const WAVE_PARAMS: [&str; 4] = ["osc_a_wave", "osc_b_wave", "lfo1_shape", "lfo2_shape"];
    if !WAVE_PARAMS.contains(&p.info.id.as_str()) {
        return None;
    }
    [Wave::Sine, Wave::Triangle, Wave::Saw, Wave::Square]
        .get(index)
        .copied()
}

fn toggle(
    cu: &mut Ui,
    out: &mut Vec<Action>,
    card: &Card,
    cell: &Cell,
    p: &Param,
    palette: &TrackPalette,
    rect: Rect,
) -> bool {
    if card.native_layout.is_none() && !matches!(p.info.kind, ParamKind::Bool) {
        return false;
    }
    let mut on = p.value >= 0.5;
    let r = cu.put(
        rect,
        ToggleButton::new(p.name(), &mut on)
            .lamp_color(color32(palette.base))
            .cols(cell.cols),
    );
    touch(
        cu,
        out,
        card,
        p,
        &r,
        None,
        false,
        r.changed().then_some(if on { 1.0 } else { 0.0 }),
    );
    true
}

fn dropdown(
    cu: &mut Ui,
    out: &mut Vec<Action>,
    card: &Card,
    cell: &Cell,
    p: &Param,
    rect: Rect,
) -> bool {
    let Some((names, first)) = choices(card, cell, p, komponist_ui::lang(cu.ctx())) else {
        return false;
    };
    let authored = native_choices(card, cell, p.wire);
    let settings = |index: usize| {
        authored
            .and_then(|choices| choices.get(index))
            .map_or(&[][..], |choice| choice.settings.as_slice())
    };
    let current = index_of(p.value, first, names.len());
    // A choice that set other parameters reads as changed once one of them moved (Pixel's chip
    // character after a knob turn, proposal Q6), like a changed preset.
    let changed = settings(current).iter().any(|setting| {
        card.params
            .iter()
            .find(|param| param.wire == setting.param_id)
            .is_some_and(|param| {
                (card.wire_value(param, param.value) - setting.value).abs() > CHOICE_SETTING_EPSILON
            })
    });
    let marked = changed.then(|| format!("{}{}", names[current], super::model::CHANGED));
    let items: Vec<Item<'_>> = names
        .iter()
        .enumerate()
        .map(|(i, n)| match &marked {
            Some(marked) if i == current => Item::new(marked),
            _ => Item::new(n),
        })
        .collect();
    let mut selected = current;
    let r = cu.put(
        rect,
        DropdownCell::new(p.name(), &items, &mut selected).cols(cell.cols),
    );
    let chosen = r.changed().then_some(selected);
    if let Some(index) = chosen.filter(|index| !settings(*index).is_empty()) {
        // The choice and what it sets are one undo step, named after the choice's parameter.
        out.push(begin_param(card, p.wire));
        set(out, card, p, first + index as f64);
        for setting in settings(index) {
            out.push(Action::Plugin(PluginAction::SetParam {
                device: card.device,
                id: setting.param_id,
                value: setting.value,
            }));
        }
        out.push(Action::Edit(crate::actions::EditAction::EndGesture));
        touch(cu, out, card, p, &r, None, false, None);
        return true;
    }
    touch(
        cu,
        out,
        card,
        p,
        &r,
        None,
        false,
        chosen.map(|index| first + index as f64),
    );
    true
}

/// How far a parameter a choice set may be from the choice's value (CLAP plain values, a
/// normalized value's `f32` precision) and still count as unchanged.
const CHOICE_SETTING_EPSILON: f64 = 1e-4;

/// The actions of an action menu (#424) under the current selection of the selector it follows:
/// its native cell, its localized name and its `(id, label)` entries.
pub(super) fn action_menu_list<'c>(
    ctx: &egui::Context,
    card: &'c Card,
    cell: &'c komponist_plugin_api::native_layout::Cell,
) -> Option<(&'c str, Vec<(u32, &'c str)>)> {
    let layout = card.native_layout.as_ref()?;
    let locale = komponist_ui::lang(ctx).code();
    let index = match &cell.follows {
        Some(key) => native_selection(ctx, native_selection_id(card, key), cell.actions.len()),
        None => 0,
    };
    let list = cell.actions.get(index)?;
    let name = layout.label(cell.labels.as_ref()?, locale)?;
    Some((
        name,
        list.iter()
            .filter_map(|action| Some((action.id, layout.label(&action.labels, locale)?)))
            .collect(),
    ))
}

/// An action menu (#424): a device dropdown whose closed field reads „Auswählen …“; choosing an
/// entry runs the device's action as one undo step („Vorlage: Zupfen“).
fn action_menu(cu: &mut Ui, out: &mut Vec<Action>, card: &Card, cell: &Cell, rect: Rect) -> bool {
    let Some(native) = card.native_cell(cell) else {
        return false;
    };
    let Some((name, list)) = action_menu_list(cu.ctx(), card, native) else {
        return false;
    };
    let items: Vec<Item<'_>> = list.iter().map(|(_, label)| Item::new(label)).collect();
    let mut chosen = usize::MAX;
    let choose = komponist_ui::lang(cu.ctx()).devices_action_menu_choose();
    let enabled = card.data.is_some() && !card.bypass && !card.macro_mapping;
    let r = cu
        .add_enabled_ui(enabled, |mu| {
            mu.put(
                rect,
                DropdownCell::new(name, &items, &mut chosen)
                    .cols(cell.cols)
                    .placeholder(choose),
            )
        })
        .inner;
    if r.changed()
        && let (Some(&(id, label)), Some(data)) = (list.get(chosen), card.data.as_ref())
    {
        out.push(edit_device_data(
            card,
            data.revision,
            komponist_plugin_api::device_data::Edit::Action { id },
            crate::undo_label::device_action(name, label),
        ));
    }
    true
}

/// One device-data edit (#424) of `card`'s device against the values at `revision`: one undo
/// step named `label` (an action menu's entry, a step graph's stroke, command or template).
pub(super) fn edit_device_data(
    card: &Card,
    revision: u64,
    edit: komponist_plugin_api::device_data::Edit,
    label: String,
) -> Action {
    Action::Plugin(PluginAction::EditDeviceData {
        device: card.device,
        request: komponist_plugin_api::device_data::Request { revision, edit },
        label,
    })
}

fn mini_fader(
    cu: &mut Ui,
    out: &mut Vec<Action>,
    card: &Card,
    cell: &Cell,
    p: &Param,
    palette: &TrackPalette,
    rect: Rect,
) {
    let info = &p.info;
    let mut value = info.to_normalized(p.value);
    let w = MiniFader::new(&mut value, p.name().to_owned())
        .default_value(info.default_normalized())
        .rows(cell.rows)
        .fill(if carrier(card, cell) {
            Fill::Track(color32(palette.base))
        } else {
            Fill::Neutral
        })
        .format(|n| p.text_at(info.to_plain(n)));
    let r = cu.put(rect, w);
    touch(
        cu,
        out,
        card,
        p,
        &r,
        Some(p.text_at(p.value)),
        true,
        r.changed().then(|| info.to_plain(value)),
    );
}

/// Whether the mini fader of `cell` fills as a carrier (the track colour): the Bool parameter the
/// cell names says so; without one (or while it is unknown) it does.
fn carrier(card: &Card, cell: &Cell) -> bool {
    if let Some(carrier) = super::canvas::fm_carrier(card, cell) {
        return carrier;
    }
    let Some(id) = &cell.carrier else {
        return true;
    };
    card.param(id).is_none_or(|p| p.value >= 0.5)
}

/// The selected entry (1-based) of context placeholder `key`, 1 without one.
fn selected_entry(ctx: &ParamContext, key: &str, count: u8) -> usize {
    ctx.get(key)
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(1)
        .clamp(1, usize::from(count.max(1)))
}

/// A switch of 1 … `count` bound to context placeholder `key` (the operator whose envelope shows).
fn select_segment(
    cu: &mut Ui,
    card: &Card,
    cell: &Cell,
    key: &str,
    count: u8,
    ctx: &ParamContext,
    rect: Rect,
) {
    let t = komponist_ui::lang(cu.ctx());
    let labels: Vec<String> = (1..=count).map(|n| n.to_string()).collect();
    let options: Vec<SegmentOption<'_>> = labels.iter().map(|n| SegmentOption::text(n)).collect();
    let mut selected = selected_entry(ctx, key, count) - 1;
    let r = cu.put(
        rect,
        Segment::new(t.devices_operator(), &options, &mut selected).cols(cell.cols),
    );
    if r.changed() {
        select_in_context(cu.ctx(), card, key, selected);
    }
}

/// A native selector stores only its index. Its localized labels remain in the layout.
pub(super) fn native_selection_id(card: &Card, key: &str) -> Id {
    selection_slot(card, (!shares(card, key)).then_some(card.page), key)
}

/// Whether the shown page has selector `key` as a shared one.
fn shares(card: &Card, key: &str) -> bool {
    card.native_page().is_some_and(|page| {
        page.cells
            .iter()
            .filter_map(|cell| cell.selector.as_ref())
            .any(|selector| selector.key == key && selector.shared)
    })
}

/// The entry (0-based) selected of the selection `key` with `count` entries that a parameter
/// grid's rows select (#460): the shared native selector `key` of `card`, whichever page shows
/// it, else a [`CellParam::Select`] or [`CellParam::Choice`] of its layout read from `ctx`.
pub(super) fn selected_index(
    cu: &egui::Context,
    card: &Card,
    ctx: &ParamContext,
    key: &str,
    count: usize,
) -> usize {
    if card.native_layout.is_some() {
        return native_selection(cu, selection_slot(card, None, key), count);
    }
    let choice = card
        .layout
        .pages
        .iter()
        .flat_map(|page| &page.cells)
        .find_map(|cell| match &cell.param {
            CellParam::Choice {
                key: k, options, ..
            } if *k == key => Some(options),
            _ => None,
        });
    match choice {
        Some(options) => ctx
            .get(key)
            .and_then(|v| options.iter().position(|(value, _)| *value == v))
            .unwrap_or(0),
        None => selected_entry(ctx, key, u8::try_from(count).unwrap_or(u8::MAX)) - 1,
    }
}

/// Selects entry `index` (0-based) of the selection `key` that a parameter grid's rows select:
/// the shared native selector `key` of `card` and the selectors linked with it, else the selection
/// of its layout and the ones mirrored with it.
pub(super) fn select_index(cu: &egui::Context, card: &Card, key: &str, index: usize) {
    if card.native_layout.is_some() {
        set_selection(cu, card, key, true, index);
    } else {
        select_in_context(cu, card, key, index);
    }
}

/// The memory slot of selector `key`: one per page, `page` `None` for a shared one.
fn selection_slot(card: &Card, page: Option<usize>, key: &str) -> Id {
    Id::unique(("native-device-selection", card.device, page, key))
}

/// Selects option `index` of the native selector `key` on the shown page, and the same option of
/// the selectors linked with it on any page (#461): one whose first options are this selector's
/// (hexa's envelope dropdown after a click on operator column 3), and the one this selector
/// names in `linked` while `index` is one of its options.
pub(super) fn set_native_selection(cu: &egui::Context, card: &Card, key: &str, index: usize) {
    set_selection(cu, card, key, shares(card, key), index);
}

/// Selects option `index` of the native selector `key`, the shared one or the shown page's own,
/// and the selectors linked with it. A shared selector's link counts from any page that shares it.
fn set_selection(cu: &egui::Context, card: &Card, key: &str, shared: bool, index: usize) {
    let own = selection_slot(card, (!shared).then_some(card.page), key);
    cu.data_mut(|data| data.insert_temp(own, index));
    cu.request_repaint();
    let Some(layout) = &card.native_layout else {
        return;
    };
    let declaring: Vec<&komponist_plugin_api::native_layout::Page> = if shared {
        layout.pages.iter().collect()
    } else {
        card.native_page().into_iter().collect()
    };
    let linked: Vec<&str> = declaring
        .into_iter()
        .flat_map(|page| page.cells.iter().filter_map(|cell| cell.selector.as_ref()))
        .filter(|selector| selector.key == key && selector.shared == shared)
        .filter_map(|selector| selector.linked.as_deref())
        .collect();
    for (number, page) in layout.pages.iter().enumerate() {
        for selector in page.cells.iter().filter_map(|cell| cell.selector.as_ref()) {
            let follows =
                selector.linked.as_deref() == Some(key) || linked.contains(&selector.key.as_str());
            if follows && index < selector.options.len() {
                let slot =
                    selection_slot(card, (!selector.shared).then_some(number), &selector.key);
                cu.data_mut(|data| data.insert_temp(slot, index));
            }
        }
    }
}

pub(super) fn native_selection(ctx: &egui::Context, id: Id, count: usize) -> usize {
    ctx.data(|data| data.get_temp::<usize>(id))
        .filter(|&index| index < count)
        .unwrap_or_default()
}

/// A switch or a dropdown with named entries bound to context placeholder `key`
/// ([`CellParam::Choice`]); a dropdown shows `headings` in its list. Returns the entry picked.
fn choice(
    cu: &mut Ui,
    cell: &Cell,
    (key, label): (&str, &str),
    options: &[(&str, &str)],
    headings: &[(u8, &str)],
    ctx: &ParamContext,
    rect: Rect,
) -> Option<usize> {
    let mut selected = ctx
        .get(key)
        .and_then(|v| options.iter().position(|(value, _)| *value == v))
        .unwrap_or(0);
    let r = if cell.widget == WidgetKind::Dropdown {
        let items: Vec<Item<'_>> = options.iter().map(|(_, name)| Item::new(name)).collect();
        let mut details = vec![RowDetails::default(); options.len()];
        for (before, heading) in headings {
            if let Some(row) = details.get_mut(usize::from(*before)) {
                row.heading = Some(heading);
            }
        }
        cu.put(
            rect,
            DropdownCell::new(label, &items, &mut selected)
                .cols(cell.cols)
                .headings(&details),
        )
    } else {
        let entries: Vec<SegmentOption<'_>> = options
            .iter()
            .map(|(_, name)| SegmentOption::text(name))
            .collect();
        cu.put(
            rect,
            Segment::new(label, &entries, &mut selected).cols(cell.cols),
        )
    };
    r.changed().then_some(selected)
}

/// Picks entry `index` (0-based) of the selection `key` of `card`'s layout: a
/// [`CellParam::Select`] sets its placeholder to `index + 1`, a [`CellParam::Choice`] to the
/// entry's value and `{key}_label` to its label. The selections mirrored with it follow (#461):
/// a choice that mirrors `key`, and the selection `key` mirrors while `index` is one of its
/// entries.
fn select_in_context(cu: &egui::Context, card: &Card, key: &str, index: usize) {
    let cells = || card.layout.pages.iter().flat_map(|page| &page.cells);
    let mirrored = cells().find_map(|cell| match &cell.param {
        CellParam::Choice {
            key: k, mirrors, ..
        } if *k == key => *mirrors,
        _ => None,
    });
    let mut done = Vec::new();
    let mut changed = false;
    for cell in cells() {
        let (selection, count, mirrors) = match &cell.param {
            CellParam::Select { key, count } => (*key, usize::from(*count), None),
            CellParam::Choice {
                key,
                options,
                mirrors,
                ..
            } => (*key, options.len(), *mirrors),
            _ => continue,
        };
        let follows = selection == key || mirrors == Some(key) || mirrored == Some(selection);
        if !follows || index >= count || done.contains(&selection) {
            continue;
        }
        done.push(selection);
        changed |= match &cell.param {
            CellParam::Choice { options, .. } => {
                let (value, label) = options[index];
                set_context(cu, card.device, selection, value)
                    | set_context(cu, card.device, &format!("{selection}_label"), label)
            }
            _ => set_context(cu, card.device, selection, index + 1),
        };
    }
    if changed {
        cu.request_repaint();
    }
}

/// The parameter the cell presents while its declared switch is on.
fn control_alternate<'c>(card: &'c Card, p: &'c Param) -> &'c Param {
    if let Some(layout) = &card.native_layout {
        return layout
            .parameter_alternate(p.wire)
            .filter(|alternate| {
                card.param(&ParamId::plugin(alternate.when))
                    .is_some_and(|toggle| toggle.value >= 0.5)
            })
            .and_then(|alternate| card.param(&ParamId::plugin(alternate.binding.param_id)))
            .unwrap_or(p);
    }
    p
}

/// The columns of a [`WidgetKind::ColumnSelect`] overlay: a press anywhere in a column (also on
/// the knob or fader that covers it) selects it in context placeholder `key`; the selected column
/// has the accent outline. One AccessKit button per column.
fn column_select(
    cu: &mut Ui,
    card: &Card,
    cell: &Cell,
    key: &str,
    count: u8,
    ctx: &ParamContext,
    rect: Rect,
) {
    let t = komponist_ui::lang(cu.ctx());
    let selected = selected_entry(ctx, key, count) - 1;
    if let Some(index) =
        draw_column_selector(cu, cell, rect, usize::from(count), selected, |index| {
            t.devices_operator_n(index + 1)
        })
    {
        select_in_context(cu.ctx(), card, key, index);
    }
}

fn draw_column_selector(
    cu: &mut Ui,
    cell: &Cell,
    rect: Rect,
    count: usize,
    selected: usize,
    label: impl Fn(usize) -> String,
) -> Option<usize> {
    let step = device::grid::CELL[0] + device::grid::GAP;
    let pressed = cu.input(|i| {
        i.pointer
            .primary_pressed()
            .then(|| i.pointer.interact_pos())
            .flatten()
    });
    let mut changed = None;
    for index in 0..count {
        let left = rect.left() + index as f32 * step;
        let column = Rect::from_min_max(
            egui::pos2(left, rect.top()),
            egui::pos2(left + device::grid::CELL[0], rect.bottom()),
        );
        let name = label(index);
        let r = cu.interact(
            column,
            slot(cu, cell, "column").with(index + 1),
            komponist_ui::widgets::sense(cu, Sense::click()),
        );
        let selected = index == selected;
        r.widget_info(|| WidgetInfo::selected(Role::Button, true, selected, &name));
        komponist_ui::widgets::accesskit(&r, |node| node.set_selected(selected));
        if r.clicked() || pressed.is_some_and(|p| column.contains(p)) {
            changed = Some(index);
        }
        if selected {
            komponist_ui::state::paint_select_ring(cu.painter(), column, radius::M);
        }
    }
    changed
}

/// The gain-reduction meter: In, GR and Out from the device's level feed (`card.levels`, WP-89;
/// empty without one); the read-out is the largest reduction of the last 1.5 s. The click resets
/// the held reduction.
fn meter(cu: &mut Ui, card: &Card, cell: &Cell, rect: Rect) {
    let id = slot(cu, cell, "gr_hold").with(card.page);
    let now = cu.input(|i| i.time);
    let mut hold: GrHold = cu.data(|d| d.get_temp(id)).unwrap_or_default();
    let levels = card
        .native_meter_levels
        .get(&cell.col)
        .copied()
        .or(card.levels);
    if let Some(levels) = levels {
        hold.push(now, levels.reduction_db);
    }
    let text = meter_gr::readout(hold.max(now));
    let bars = levels.map_or([0.0; 3], |l| l.bars);
    let r = cu.put(rect, MeterGr::new(bars, &text).rows(cell.rows));
    if r.clicked() {
        hold.reset();
    }
    cu.data_mut(|d| d.insert_temp(id, hold));
}

/// What a pad's context menu offers.
#[derive(Clone, Copy)]
enum PadMenu {
    /// "Sample laden …" (or "Suchen …" for a missing one): the file browser.
    Pick,
    /// "Sample entfernen".
    Clear,
}

fn native_pads(
    cu: &mut Ui,
    out: &mut Vec<Action>,
    card: &Card,
    cell: &Cell,
    palette: &TrackPalette,
    rect: Rect,
    bank: &PadBank,
) {
    let lang = komponist_ui::lang(cu.ctx());
    let slot = |id: Option<u32>| {
        let id = id?;
        card.asset_slots
            .iter()
            .find(|(slot, _)| slot.id == id && slot.kind == AssetKind::AudioSample)
    };
    let linked_name =
        |pad: &komponist_plugin_api::native_layout::Pad| card.asset_names.get(&pad.asset_slot?);
    // The layout names a pad's page after the pad (or its page labels).
    let names: Vec<_> = bank
        .pads
        .iter()
        .enumerate()
        .map(|(index, pad)| {
            linked_name(pad).cloned().unwrap_or_else(|| {
                card.layout.pages[bank.first_pad_page() + index]
                    .name
                    .clone()
            })
        })
        .collect();
    let notes: Vec<_> = bank
        .pads
        .iter()
        .map(
            |pad| match slot(pad.asset_slot).map(|(asset, _)| &asset.status) {
                Some(AssetStatus::Missing) => lang.devices_pad_missing().into(),
                Some(AssetStatus::Loading) => lang.devices_pad_loading().into(),
                Some(AssetStatus::Failed(_)) => lang.devices_pad_failed().into(),
                Some(AssetStatus::Empty) | None if linked_name(pad).is_some() => {
                    lang.devices_pad_loading().into()
                }
                _ => note_name(pad.note),
            },
        )
        .collect();
    let pads: Vec<_> = names
        .iter()
        .zip(&notes)
        .map(|(name, note)| Pad::new(name, note))
        .collect();
    let playing: Vec<_> = card
        .pad_activity
        .iter()
        .flat_map(|activity| {
            activity
                .playheads
                .iter()
                .enumerate()
                .filter_map(|(index, head)| head.map(|_| index))
        })
        .collect();
    let shown = cu
        .scope_builder(egui::UiBuilder::new().max_rect(rect), |cu| {
            PadGrid::new(&pads, cell.cols, palette)
                .selected(bank.pad_of_page(card.page))
                .playing(&playing)
                .show(cu)
        })
        .inner;
    if let Some(index) = shown.clicked {
        select_pad(cu.ctx(), card.device, index);
        out.push(Action::Plugin(PluginAction::AuditionNote {
            device: card.device,
            key: bank.pads[index].note,
        }));
        cu.ctx().request_repaint();
    }
    if card.macro_mapping {
        return;
    }
    for (index, response) in shown.pads.iter().enumerate() {
        let Some((asset, linked)) = slot(bank.pads[index].asset_slot) else {
            continue;
        };
        let id = asset.id;
        if let Some(path) = asset_waveform::dropped_file(cu, card, response.rect, id) {
            select_pad(cu.ctx(), card.device, index);
            out.push(Action::Plugin(PluginAction::SetPluginAsset {
                device: card.device,
                slot: id,
                path: Some(path),
            }));
            cu.ctx().request_repaint();
        }
        let pick = if asset.status == AssetStatus::Missing {
            lang.devices_search()
        } else {
            lang.devices_load_sample()
        };
        let clear = Entry::action(lang.devices_remove_sample(), PadMenu::Clear);
        let entries = [
            Entry::action(pick, PadMenu::Pick),
            if *linked { clear } else { clear.disabled() },
        ];
        match ContextMenu::new(&lang.devices_pad_menu(&names[index]), &entries).show_on(response) {
            Some(PadMenu::Pick) => out.push(Action::Plugin(PluginAction::PickPluginAsset {
                device: card.device,
                slot: id,
            })),
            Some(PadMenu::Clear) => out.push(Action::Plugin(PluginAction::SetPluginAsset {
                device: card.device,
                slot: id,
                path: None,
            })),
            None => {}
        }
    }
}

/// The value a slot without a parameter holds.
fn fallback(slot: &str) -> f64 {
    match slot {
        "curve" | "knee" => 0.5,
        "type" => 1.0,
        s if s.ends_with("_on") || s.ends_with("_q") => 1.0,
        s if s.ends_with("_type") => band::BELL,
        _ => 0.0,
    }
}

/// The axis of a parameter for the XY field: its range, logarithmic for a log scale.
fn axis_of(p: &Param) -> Axis {
    let (min, max) = p.info.range();
    let log = matches!(
        p.info.kind,
        ParamKind::Float {
            scale: Scale::Log,
            ..
        }
    );
    Axis::new(if log { AxisKind::Log } else { AxisKind::Lin }, min, max)
}

/// The parameter of `card` behind slot `slot` of `binding` under `ctx`.
fn slot_param<'c>(
    card: &'c Card,
    binding: &GraphBinding,
    ctx: &ParamContext,
    slot: &str,
) -> Option<&'c Param> {
    let id = binding.resolved(slot, ctx).ok()??;
    card.param(&id)
}

/// The configuration `binding` asks for; `None` if a parameter it needs is missing (the XY field
/// takes its axes from its two parameters).
fn spec_of<'c>(
    t: Lang,
    binding: &GraphBinding,
    osc: usize,
    title: &str,
    rate: Option<f32>,
    lookup: &dyn Fn(&str) -> Option<&'c Param>,
    sample_length: Option<f64>,
) -> Option<GraphSpec> {
    let spec = match binding.config {
        GraphConfig::Envelope => configs::envelope(t),
        GraphConfig::Eq { bands } => {
            // ±12 or ±24 dB, from the range of the gain parameters.
            let range = lookup("b1_gain").map_or(18.0, |p| p.info.range().1.abs());
            // The curve is the filters' response at the device's sample rate (WP-92).
            configs::eq_at(
                t,
                usize::from(bands),
                range,
                rate.map_or(CURVE_RATE, f64::from),
            )
        }
        GraphConfig::Filter => configs::filter(t),
        GraphConfig::Transfer => configs::transfer(t),
        GraphConfig::Compressor => configs::compressor(t),
        GraphConfig::GrHistory => configs::gr_history(t),
        // Start and end are in milliseconds; the axis spans the sample's real length when the
        // asset provides it, else the range of the end.
        GraphConfig::Waveform => configs::waveform(
            t,
            sample_length
                .filter(|l| *l > 0.0)
                .unwrap_or_else(|| lookup("end").map_or(1.0, |p| p.info.range().1 / 1000.0)),
        ),
        GraphConfig::Xy => {
            let (x, y) = (lookup("x")?, lookup("y")?);
            configs::xy(t, axis_of(x), axis_of(y), x.name(), y.name())
        }
        GraphConfig::Lfo { points } => configs::lfo(t, usize::from(points)),
        GraphConfig::FilterVa => configs::filter_va(t),
        GraphConfig::Signal => configs::signal(t),
        // A device that binds a delay or a fade (Pixel's vibrato) gets them drawn, scaled by
        // the longest time its parameters allow.
        GraphConfig::LfoShape => {
            let longest = |slot: &str| lookup(slot).map(|p| p.info.range().1);
            match (longest("delay"), longest("fade")) {
                (None, None) => configs::lfo_shape(t),
                (delay, fade) => {
                    configs::lfo_shape_timed(t, Some((delay.unwrap_or(0.0), fade.unwrap_or(0.0))))
                }
            }
        }
        GraphConfig::Wavetable => configs::wavetable(t, osc),
        // The axes span the ranges of the parameters behind `rate` (Hz) and `bits`.
        GraphConfig::Quantize => {
            let range = |slot: &str, default| lookup(slot).map_or(default, |p| p.info.range());
            configs::quantize(
                t,
                range("rate", (1000.0, 48_000.0)),
                range("bits", (2.0, 16.0)),
            )
        }
        // Drawn from the device's data, not from a spec (`data_graph`).
        GraphConfig::Steps | GraphConfig::SampleGrid => return None,
    };
    Some(if title.is_empty() {
        spec
    } else {
        spec.titled(title)
    })
}

/// A graph: the configuration of the cell's binding with the values of the parameters behind its
/// slots (the envelope's in normalised space, so segments stay proportional on log time
/// scales). Changes go out as `SetParam`. A selected handle sets the binding's context
/// placeholder (the EQ band). Double-click and Entf on an EQ add and remove a band
/// (`b{n}_on`); the LFO's point count is the layout's.
fn graph(
    cu: &mut Ui,
    out: &mut Vec<Action>,
    card: &Card,
    palette: &TrackPalette,
    cell: &Cell,
    ctx: &ParamContext,
    rect: Rect,
) -> bool {
    let t = komponist_ui::lang(cu.ctx());
    let CellParam::Graph(binding) = &cell.param else {
        return false;
    };
    let native = card.native_cell(cell);
    let native_graph = native.and_then(|cell| cell.graph.as_ref());
    let selected = native.and_then(|cell| {
        let key = cell.follows.as_deref()?;
        let id = native_selection_id(card, key);
        Some(native_selection(cu.ctx(), id, native_graph?.variants.len()))
    });
    let variant = selected.and_then(|index| native_graph?.variants.get(index));
    let lookup = |slot: &str| {
        variant
            .and_then(|variant| variant.slots.get(slot))
            .and_then(|&wire| card.param(&ParamId::plugin(wire)))
            .or_else(|| slot_param(card, binding, ctx, slot))
    };
    let mut title = resolve(&binding.title, ctx).map_or(String::new(), |t| t.as_str().to_owned());
    // The title names the graph and its context. The parameter fields show its settings.
    match binding.config {
        GraphConfig::FilterVa if lookup("type").is_some() => {
            title = t.devices_filter().to_owned();
        }
        GraphConfig::LfoShape if lookup("shape").is_some() => {
            if let Some(index) = selected {
                title = format!("{} {}", t.devices_lfo(), index + 1);
            } else if let Some(n) = ctx.get(LFO_VIEW) {
                title = format!("{} {n}", t.devices_lfo());
            }
        }
        GraphConfig::Wavetable if lookup("table").is_some() => {
            let label = native
                .and_then(|cell| {
                    let key = cell.follows.as_deref()?;
                    let page = card.native_page()?;
                    let selector = page
                        .cells
                        .iter()
                        .filter_map(|cell| cell.selector.as_ref())
                        .find(|selector| selector.key == key)?;
                    let labels = card.selector_options(selector).get(selected?)?;
                    card.native_layout.as_ref()?.label(labels, t.code())
                })
                .or_else(|| ctx.get(&format!("{OSC_VIEW}_label")));
            if let Some(label) = label {
                title = format!("{} {label}", t.devices_osc());
            }
        }
        _ => {}
    }
    let asset_slot = native_graph.and_then(|graph| graph.asset_slot);
    let fractional_trim = native_graph.is_some_and(|graph| {
        graph.trim_unit == Some(komponist_plugin_api::native_layout::TrimUnit::SourceFraction)
    });
    let asset = asset_slot.and_then(|id| card.asset_waveforms.get(&id));
    let length = asset.map(|source| source.duration);
    let signals = card.graph_signals.get(&(cell.row, cell.col));
    let analysis = signals.map_or(card.analysis.as_ref(), |signals| signals.analysis.as_ref());
    let rate = analysis.map(|a| a.rate).filter(|r| *r > 0.0);
    // surf: the range on the stack follows the shown oscillator's position.
    let osc = selected.unwrap_or_else(|| usize::from(ctx.get(OSC_VIEW) == Some("b")));
    let (title, description) = card.native_layout.as_ref().zip(native_graph).map_or(
        (title.as_str(), None),
        |(layout, graph)| {
            let labels = variant
                .and_then(|variant| variant.name.as_ref())
                .unwrap_or(&graph.name);
            let name = if matches!(
                binding.config,
                GraphConfig::FilterVa | GraphConfig::LfoShape | GraphConfig::Wavetable
            ) && !title.is_empty()
            {
                &title
            } else {
                layout.label(labels, t.code()).unwrap_or(&title)
            };
            (name, layout.label(&graph.description, t.code()))
        },
    );
    // A native graph may name the current values of parameters after its title („Welle · Puls“).
    let valued_title = native_graph
        .filter(|graph| !graph.title_params.is_empty())
        .map(|graph| {
            graph
                .title_params
                .iter()
                .filter_map(|&wire| card.param(&ParamId::plugin(wire)))
                .fold(title.to_owned(), |title, p| {
                    format!("{title} · {}", p.text_at(p.value))
                })
        });
    let title = valued_title.as_deref().unwrap_or(title);
    let pad_title = card.pad_for_asset(asset_slot).map(|pad| {
        let name = asset_slot
            .and_then(|slot| card.asset_names.get(&slot))
            .map_or_else(|| t.devices_no_sample(), String::as_str);
        let page = card.pad_bank().map_or(0, PadBank::first_pad_page) + pad;
        format!("{} · {name}", card.layout.pages[page].name)
    });
    let title = pad_title.as_deref().unwrap_or(title);
    if matches!(binding.config, GraphConfig::Steps | GraphConfig::SampleGrid) {
        let graph = super::data_graph::GraphCell {
            binding,
            cell,
            ctx,
            native: native_graph,
            variant,
            title,
            description,
            lookup: &lookup,
        };
        return super::data_graph::show(cu, out, card, palette, &graph, rect);
    }
    let Some(mut spec) = spec_of(
        komponist_ui::lang(cu.ctx()),
        binding,
        osc,
        title,
        rate,
        &lookup,
        length.or(fractional_trim.then_some(1.0)),
    ) else {
        return false;
    };
    if native_graph.is_some_and(|graph| graph.hide_title) {
        spec.title.clear();
    }
    let has_waveform_toolbar = native_graph.is_some_and(|graph| graph.waveform_toolbar);
    if has_waveform_toolbar {
        asset_waveform::style(&mut spec);
    }
    let full_rect = rect;
    let rect = native_graph.map_or(rect, |native| {
        asset_waveform::toolbar(
            cu,
            out,
            card,
            cell,
            rect,
            native,
            signals.and_then(|signals| signals.playhead),
        )
    });
    let viewport =
        asset_slot.and_then(|slot| asset_waveform::view(cu, card, cell, rect, spec.x.pad, slot));
    let full_end = spec.x.max;
    // The waveform draws trim in milliseconds even when the plugin stores source fractions.
    let trim_duration_ms = fractional_trim.then_some(full_end * 1000.0);
    if let Some(view) = &viewport {
        spec.x.min = view.start;
        spec.x.max = view.end;
        spec.on_double_click = AreaAction::ResetZoom;
        for (slot, handle) in spec.handles.iter_mut().enumerate() {
            let visible_ms = view.start * 1000.0..=view.end * 1000.0;
            handle.visible = Some(Pred::new(move |values| visible_ms.contains(&values[slot])));
        }
    }
    if has_waveform_toolbar {
        asset_waveform::time_ticks(&mut spec);
    }
    let normalized = binding.config == GraphConfig::Envelope;
    let mut values = Vec::with_capacity(spec.slots.len());
    let mut infos = Vec::with_capacity(spec.slots.len());
    for name in &spec.slots {
        match lookup(name) {
            Some(p) => {
                let (value, info) = if let Some(duration_ms) = trim_duration_ms {
                    let trim = TrimScale::new(card, p, duration_ms);
                    let info =
                        SlotInfo::new(0.0, duration_ms, trim.to_milliseconds(p.info.default))
                            .format(|ms| {
                                komponist_ui::widgets::number_field::format_number(ms, 0) + " ms"
                            });
                    (trim.to_milliseconds(p.value), info)
                } else {
                    let value = if normalized {
                        p.info.to_normalized(p.value)
                    } else {
                        p.value
                    };
                    (value, SlotInfo::from_param(&p.info, normalized))
                };
                values.push(value);
                let driven = card
                    .macros
                    .get(&p.info.id)
                    .is_some_and(|control| control.driver.is_some());
                infos.push(
                    if driven || card.macro_mapping || fractional_trim && length.is_none() {
                        info.locked()
                    } else {
                        info
                    },
                );
            }
            None => {
                let v = if asset_slot.is_some() && name == "end" {
                    full_end * 1000.0
                } else {
                    fallback(name)
                };
                values.push(v);
                infos.push(SlotInfo::new(0.0, 1.0, v).locked());
            }
        }
    }
    // An end beyond the sample (the maximum means "to the end") shows at the sample's end, a start
    // never behind it.
    if let Some(len) = length {
        let max_ms = len * 1000.0;
        for (i, name) in spec.slots.iter().enumerate() {
            if name == "end" || name == "start" {
                values[i] = values[i].min(max_ms);
            }
        }
    }
    let graph_id = slot(cu, cell, "graph");
    let marker_drag_id = graph_id.with("marker-drag");
    let snapshot = signals.and_then(|signals| signals.markers.as_ref());
    let slice_controls = native_graph.filter(|graph| graph.waveform_slice_controls.is_some());
    if has_waveform_toolbar && let Some(status) = snapshot.and_then(|snapshot| snapshot.preparation)
    {
        asset_waveform::preparation(cu, card, cell, full_rect, status);
    }
    let markers = asset
        .and(snapshot)
        .filter(|snapshot| slice_controls.is_none() || snapshot.slice_options.is_some());
    let trim_position = |name: &str, fallback| {
        spec.slot(name)
            .map_or(fallback, |index| values[index] / 1000.0)
    };
    let trim = trim_position("start", 0.0)..trim_position("end", full_end);
    let mut slices = slice_controls.zip(snapshot).and_then(|(graph, snapshot)| {
        let note = graph.audition_note?;
        let root = card.params.iter().find(|param| param.wire == note)?.value;
        waveform_slices::SliceView::new(
            cu,
            graph_id.with("slices"),
            snapshot,
            trim.clone(),
            root as u8,
        )
    });
    let editable_markers = markers.filter(|markers| markers.editable && !card.macro_mapping);
    let first_marker_slot = spec.slots.len();
    let first_marker_handle = spec.handles.len();
    if let Some(markers) = markers {
        let rate = asset
            .and_then(|asset| asset.peaks.as_ref())
            .map_or(48_000, |peaks| peaks.sample_rate());
        let gap = 1.0 / f64::from(rate);
        let preview = editable_markers.and_then(|markers| {
            cu.data(|data| data.get_temp::<asset_waveform::MarkerDrag>(marker_drag_id))
                .filter(|drag| drag.revision == markers.revision)
        });
        if editable_markers.is_some()
            && (slices.is_some() || cu.input(|input| input.modifiers.shift))
        {
            spec.on_double_click = AreaAction::NewPoint;
        }
        spec.deletable = editable_markers.is_some();
        for (index, &seconds) in markers.positions.iter().enumerate() {
            let slot = values.len();
            let visible = spec.x.min..=spec.x.max;
            let position = preview
                .filter(|drag| usize::from(drag.index) == index)
                .map_or(seconds, |drag| drag.seconds);
            let min = index
                .checked_sub(1)
                .map_or(gap, |i| markers.positions[i] + gap);
            let max = markers
                .positions
                .get(index + 1)
                .map_or(full_end, |time| time - gap);
            values.push(position);
            let info = SlotInfo::new(min.min(seconds), max.max(seconds), seconds).format(|time| {
                komponist_ui::widgets::number_field::format_number(time * 1000.0, 0) + " ms"
            });
            infos.push(if editable_markers.is_some() {
                info
            } else {
                info.locked()
            });
            spec.slots.push(format!("marker-{index}"));
            let name = slices.as_ref().map_or_else(
                || t.devices_sampler_slice(index + 1),
                |view| view.marker_name(t, index),
            );
            spec.handles.push(
                Handle::dot(name)
                    .look(HandleLook::Marker(MarkerHead::Down))
                    .x(Bind::axis(slot, t.ui_graph_position()))
                    .visible_if(Pred::new(move |values| visible.contains(&values[slot]))),
            );
        }
        if let Some(slices) = &slices {
            slices.add_layers(&mut spec, &mut values, &mut infos, first_marker_slot);
        }
    }
    if slice_controls.is_some()
        && slices.is_none()
        && asset.is_some()
        && let Some(defaults) = snapshot.and_then(|snapshot| snapshot.default_options)
    {
        waveform_slices::playback_fades(&mut spec, &mut values, &mut infos, defaults);
    }
    // The live spectrum; empty while hidden, bypassed or switched off.
    let spectrum: &[f32] = analysis.map_or(&[], |a| &a.spectrum);
    // An asset waveform uses the linked file's peaks, independently of the device's live signal.
    let asset_data = asset
        .zip(viewport.as_ref())
        .map_or_else(Vec::new, |(source, view)| {
            source.amplitudes(view, rect.width().ceil() as usize)
        });
    let peaks: &[f32] = if asset_slot.is_some() {
        &asset_data
    } else {
        spectrum
    };
    let mut playhead = signals
        .and_then(|signals| signals.playhead)
        .zip(length)
        .map(|(h, len)| f64::from(h) * len);
    // The compressor (WP-93): its live level on the transfer curve, and the history of the input
    // level and the reduction, with „now“ at the right edge.
    let dynamics = signals
        .and_then(|signals| signals.dynamics.as_ref())
        .or(card.dynamics.as_ref());
    let (mut peaks, mut trace, mut level): (&[f32], &[f32], Option<f64>) = (peaks, &[], None);
    match binding.config {
        GraphConfig::Compressor => {
            level = dynamics
                .and_then(|d| d.level_db)
                .map(|db| f64::from(db).clamp(spec.x.min, spec.x.max));
        }
        GraphConfig::GrHistory => {
            if let Some(d) = dynamics {
                peaks = &d.input;
                trace = &d.reduction;
                playhead = Some(configs::GR_HISTORY_SECONDS);
            }
        }
        _ => {}
    }
    // presse with an external sidechain source: the detector listens to that source.
    let detector_note = (binding.config == GraphConfig::Compressor && card.sidechain.is_some())
        .then_some((t.devices_detector(), t.devices_detector_external()));
    let look = if card.bypass || card.macro_mapping {
        Look::Bypass
    } else {
        Look::Normal
    };
    let id = markers.map_or(graph_id, |markers| graph_id.with(markers.revision));
    if let Some(slices) = &slices {
        slices.select_handle(cu, id, first_marker_handle);
    }
    let size = rect.size();
    let shown = cu
        .scope_builder(egui::UiBuilder::new().max_rect(rect), |gu| {
            Graph::new(&spec, &mut values, &infos, size)
                .track(color32(palette.base))
                .look(look)
                .data(peaks)
                .trace(trace)
                .level(level)
                .levels_note(detector_note)
                .description(description)
                .playhead(playhead)
                .id(id)
                .show(gu)
        })
        .inner;
    if let Some(slot) = asset_slot
        && shown.events.contains(&GraphEvent::ResetZoom)
    {
        asset_waveform::reset(cu, card, cell, slot);
    }
    let request = editable_markers.and_then(|markers| {
        asset_waveform::marker_request(
            cu,
            marker_drag_id,
            markers,
            first_marker_slot,
            first_marker_handle,
            &shown,
        )
    });
    if let Some(slot) = asset_slot {
        let request = if let Some(slices) = &mut slices {
            slices.observe(cu, &shown, first_marker_slot);
            slices.show(
                cu,
                card,
                cell,
                full_rect,
                slot,
                viewport.as_ref(),
                playhead,
                request,
            )
        } else {
            request
        };
        if let Some(request) = request {
            out.push(Action::Plugin(PluginAction::EditWaveformMarkers {
                device: card.device,
                slot,
                request,
            }));
        }
    }
    if card.macro_mapping {
        return true;
    }
    if let Some((slot, note)) = asset_slot.zip(native_graph.and_then(|graph| graph.audition_note))
        && asset.is_some()
        && !card.bypass
        && asset_waveform::preview_enabled(cu, card, cell, slot)
        && cu.input(|input| {
            !input.modifiers.shift && input.pointer.button_pressed(egui::PointerButton::Primary)
        })
        && (shown.response.is_pointer_button_down_on()
            || shown.response.clicked_by(egui::PointerButton::Primary))
        && let Some(param) = card.params.iter().find(|param| param.wire == note)
        && param.value.is_finite()
    {
        let preview = if native_graph.is_some_and(|graph| graph.waveform_markers) {
            snapshot.and_then(|markers| {
                if markers.editable || markers.slice_options.is_some() {
                    let position = |name: &str, fallback| {
                        spec.slots
                            .iter()
                            .position(|slot| slot == name)
                            .map_or(fallback, |index| values[index] / 1000.0)
                    };
                    let trim = position("start", 0.0)..position("end", full_end);
                    shown.pointer_x.filter(|time| trim.contains(time)).map(Some)
                } else {
                    Some(None)
                }
            })
        } else {
            Some(None)
        };
        if let Some(slice_time) = preview {
            out.push(Action::Plugin(PluginAction::PreviewWaveform {
                device: card.device,
                slot,
                key: param.value.round().clamp(0.0, 127.0) as u8,
                slice_time,
            }));
        }
    }
    if let Some(slot) = asset_slot
        && let Some(path) = asset_waveform::dropped_file(cu, card, full_rect, slot)
    {
        out.push(Action::Plugin(PluginAction::SetPluginAsset {
            device: card.device,
            slot,
            path: Some(path),
        }));
    }
    let changed_params = shown.changed.iter().any(|(i, _)| *i < first_marker_slot);
    // One undo step per drag of a handle (or burst of wheel notches); the first parameter the
    // handle edits names it.
    let first = shown.selected_slot.or(shown.changed.first().map(|c| c.0));
    let first_wire = first
        .and_then(|i| spec.slots.get(i))
        .and_then(|s| lookup(s))
        .map_or(u32::MAX, |p| p.wire);
    let parameter_touch = first_wire != u32::MAX || markers.is_none();
    let touch = Touch {
        drag_started: parameter_touch && shown.touch.drag_started,
        dragged: parameter_touch && shown.touch.dragging,
        drag_stopped: parameter_touch && shown.touch.drag_stopped,
        wheel: parameter_touch && shown.touch.wheel,
        hovered: shown.response.hovered(),
    };
    gesture_touch(
        cu.ctx(),
        shown.response.id,
        touch,
        changed_params,
        || begin_param(card, first_wire),
        out,
        |out| {
            for (i, v) in &shown.changed {
                if let Some(p) = lookup(&spec.slots[*i]) {
                    set(
                        out,
                        card,
                        p,
                        if let Some(duration_ms) = trim_duration_ms {
                            TrimScale::new(card, p, duration_ms).to_plain(*v)
                        } else if normalized {
                            p.info.to_plain(*v)
                        } else {
                            *v
                        },
                    );
                }
            }
        },
    );
    // Touching a handle selects the parameter it edits (the axis moved last).
    let touched = shown.response.is_pointer_button_down_on()
        || shown.response.drag_stopped()
        || !shown.changed.is_empty();
    if touched
        && let Some(slot) = shown.selected_slot.or(shown.changed.first().map(|c| c.0))
        && let Some(p) = spec.slots.get(slot).and_then(|s| lookup(s))
    {
        out.push(touch_action(card, p, shown.response.dragged()));
    }
    if let (Some(key), Some(handle)) = (binding.select, shown.selected) {
        set_context(cu.ctx(), card.device, key, handle + 1);
    }
    if let GraphConfig::Eq { bands } = binding.config {
        for event in &shown.events {
            eq_event(out, card, &lookup, bands, *event);
        }
    }
    true
}

/// An EQ event: a double-click turns on the first band that is off at the pointer's frequency and
/// gain (as a bell); Entf turns the focused band off.
fn eq_event<'c>(
    out: &mut Vec<Action>,
    card: &Card,
    lookup: &dyn Fn(&str) -> Option<&'c Param>,
    bands: u8,
    event: GraphEvent,
) {
    let band_param = |n: usize, what: &str| -> Option<&'c Param> {
        let name = format!("b{n}_{what}");
        lookup(&name)
    };
    match event {
        GraphEvent::AddPoint { x, y } => {
            let free = (1..=usize::from(bands))
                .find(|&n| band_param(n, "on").is_some_and(|p| p.value < 0.5));
            let Some(n) = free else { return };
            // Four parameters, one undo step.
            out.push(Action::Edit(EditAction::BeginGesture {
                label: "undo-add-band".to_owned(),
            }));
            for (what, v) in [("freq", x), ("gain", y), ("type", band::BELL), ("on", 1.0)] {
                if let Some(p) = band_param(n, what) {
                    set(out, card, p, v);
                }
            }
            out.push(Action::Edit(EditAction::EndGesture));
        }
        GraphEvent::Delete(i) => {
            if let Some(p) = band_param(i + 1, "on") {
                set(out, card, p, 0.0);
            }
        }
        GraphEvent::ResetZoom => {}
    }
}

/// The placeholder of a cell without a widget (a widget kind the parameter does not fit): a
/// `surface.1` box with the kind's name and the parameter's.
fn placeholder(cu: &mut Ui, cell: &Cell, param: Option<&Param>, rect: Rect) {
    let t = komponist_ui::lang(cu.ctx());
    let ppp = cu.pixels_per_point();
    px::fill(cu.painter(), rect, radius::M, color32(color::SURFACE_1));
    let kind = model::widget_name(t, cell.widget);
    let label = match param {
        Some(p) => format!("{kind} {}", p.name()),
        None => kind.to_owned(),
    };
    let style = typography::LABEL;
    let mut job = fonts::layout_job(&label, &style, color32(color::TEXT_3));
    job.wrap.max_width = rect.width() - 2.0 * metrics::CELL_GAP * 2.0;
    job.halign = egui::Align::Center;
    let g = cu.painter().layout_job(job);
    let pos = egui::pos2(
        px::snap(rect.center().x, ppp),
        px::snap(rect.center().y - g.size().y / 2.0, ppp),
    );
    let r = cu.allocate_rect(rect, Sense::hover());
    r.widget_info(|| WidgetInfo::labeled(Role::Label, true, &label));
    cu.painter().galley(pos, g, color32(color::TEXT_3));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::views::devices::layout::{DeviceLayout, Half, Page};
    use egui::accesskit::Role;
    use egui_kittest::kittest::NodeT as _;
    use egui_kittest::kittest::Queryable as _;
    use komponist_model::DeviceId;
    use komponist_model::params::{ParamId, ParamInfo};
    use komponist_session::spectrum::{Analysis, SpectrumAnalyzer};
    use komponist_ui::widgets::device::cell_rect;

    fn draw_test_cell(
        ui: &mut Ui,
        out: &mut Vec<Action>,
        card: &Card,
        palette: &TrackPalette,
        cell: &Cell,
        rect: Rect,
    ) {
        draw_cell(
            ui,
            out,
            card,
            palette,
            cell,
            rect,
            &choice_defaults(&card.layout),
        );
    }

    #[test]
    fn quantize_and_lfo_delay_take_their_parameters_ranges() {
        let rate = param(1, "Rate", ParamKind::lin(500.0, 32_000.0), 32_000.0, 8000.0);
        let bits = param(2, "Bits", ParamKind::lin(1.0, 12.0), 12.0, 4.0);
        let delay = param(3, "Delay", ParamKind::lin(0.0, 4.0), 0.0, 1.0);
        let lookup = |slot: &str| match slot {
            "rate" => Some(&rate),
            "bits" => Some(&bits),
            "delay" => Some(&delay),
            _ => None,
        };
        let spec_for = |config| {
            spec_of(
                Lang::En,
                &GraphBinding::new(config),
                0,
                "",
                None,
                &lookup,
                None,
            )
            .expect("a spec")
        };
        let quantize = spec_for(GraphConfig::Quantize);
        assert_eq!((quantize.x.min, quantize.x.max), (500.0, 32_000.0));
        assert_eq!((quantize.y.min, quantize.y.max), (1.0, 12.0));
        assert_eq!(quantize.slots, ["bits", "rate"]);
        let lfo = spec_for(GraphConfig::LfoShape);
        assert!(
            lfo.layers
                .iter()
                .any(|l| matches!(l, komponist_ui::widgets::device::graph::Layer::Dashed(_))),
            "a bound delay draws the timed shape"
        );
        let none = |_: &str| None;
        let plain = spec_of(
            Lang::En,
            &GraphBinding::new(GraphConfig::LfoShape),
            0,
            "",
            None,
            &none,
            None,
        )
        .expect("a spec");
        assert_eq!(plain.layers.len(), 1, "volt's LFO keeps its one cycle");
        for config in [GraphConfig::Steps, GraphConfig::SampleGrid] {
            assert!(
                spec_of(
                    Lang::En,
                    &GraphBinding::new(config),
                    0,
                    "",
                    None,
                    &none,
                    None
                )
                .is_none()
            );
        }
    }

    #[test]
    fn percent_fallback_uses_the_displayed_suffix() {
        assert_eq!(parse_display_number("0.25", "", Unit::Percent), Some(0.25));
        assert_eq!(parse_display_number("25", "%", Unit::Percent), Some(0.25));
        assert_eq!(parse_display_number("25 %", "", Unit::Percent), Some(0.25));
    }

    /// A frequency shown in kilohertz takes a bare number in kilohertz (#463: Hexa's EQ corner
    /// „6.0 kHz“ plus a typed 8 is 8 kHz, not 8 Hz); a typed unit wins.
    #[test]
    fn frequency_fallback_follows_the_displayed_kilohertz() {
        assert_eq!(parse_display_number("8", "kHz", Unit::Hz), Some(8000.0));
        assert_eq!(parse_display_number("8 kHz", "kHz", Unit::Hz), Some(8000.0));
        assert_eq!(parse_display_number("2.5khz", "Hz", Unit::Hz), Some(2500.0));
        assert_eq!(parse_display_number("900 Hz", "kHz", Unit::Hz), Some(900.0));
        assert_eq!(parse_display_number("150", "Hz", Unit::Hz), Some(150.0));
        assert_eq!(parse_display_number("x", "kHz", Unit::Hz), None);
    }

    fn param(wire: u32, name: &str, kind: ParamKind, default: f64, value: f64) -> Param {
        let info = ParamInfo::new(ParamId::new(format!("p{wire}")), name, kind, default);
        let text = info.format(value);
        Param {
            wire,
            info,
            value,
            text,
        }
    }

    /// A card with one cell of every kind that edits a parameter.
    fn card() -> Card {
        let id = |w: u32| ParamId::new(format!("p{w}"));
        let cells = vec![
            Cell::half(0, 0, 1, Half::Top, WidgetKind::Number, CellParam::Id(id(1))),
            Cell::half(
                1,
                0,
                2,
                Half::Top,
                WidgetKind::Segment,
                CellParam::Id(id(2)),
            ),
            Cell::half(
                0,
                1,
                1,
                Half::Top,
                WidgetKind::ToggleButton,
                CellParam::Id(id(3)),
            ),
            Cell::half(
                1,
                1,
                2,
                Half::Top,
                WidgetKind::Dropdown,
                CellParam::Id(id(4)),
            ),
            Cell::span(3, 0, 1, 2, WidgetKind::MiniFader, CellParam::Id(id(5))),
            Cell::span(0, 2, 2, 1, WidgetKind::KnobLarge, CellParam::Id(id(5))),
        ];
        Card {
            native_layout: None,
            display: None,
            asset_slots: Vec::new(),
            asset_waveforms: Default::default(),
            asset_names: Default::default(),
            pad_activity: None,
            data: None,
            step_positions: None,
            canvas_live: Default::default(),
            device: DeviceId(7),
            automation_owner: None,
            automation: Default::default(),
            macros: Default::default(),
            macro_mapping: false,
            macro_mappings: 0,
            name: "Test".into(),
            tag: "CLAP",
            instrument: false,
            midi_effect: false,
            bypass: false,
            state: super::super::model::CardState::Ok,
            warning: None,
            params: vec![
                param(1, "Stimmen", ParamKind::Int { min: 1, max: 16 }, 8.0, 8.0),
                param(
                    2,
                    "Typ",
                    ParamKind::Enum(vec!["LC".into(), "LS".into(), "Gl.".into()]),
                    0.0,
                    0.0,
                ),
                param(3, "Loop", ParamKind::Bool, 0.0, 0.0),
                param(
                    4,
                    "Kit",
                    ParamKind::Enum(vec!["808".into(), "909".into()]),
                    0.0,
                    0.0,
                ),
                param(5, "Level", ParamKind::lin(0.0, 1.0), 0.5, 0.5),
            ],
            bundled: false,
            open: false,
            layout: DeviceLayout::single(Page {
                name: String::new(),
                cols: 4,
                cells,
                dividers: Vec::new(),
            }),
            page: 0,
            collapsed: false,
            presets: false,
            user_presets: false,
            preset: None,
            preset_name: None,
            preset_changed: false,
            has_sidechain: false,
            sidechain: None,
            width: 244.0,
            late: None,
            levels: None,
            native_meter_levels: Default::default(),
            analysis: None,
            dynamics: None,
            graph_signals: Default::default(),
        }
    }

    fn harness() -> egui_kittest::Harness<'static, (Card, Vec<Action>)> {
        let mut h = komponist_ui::snapshot::builder(1.0)
            .with_size(egui::vec2(260.0, 240.0))
            .build_ui_state(
                |ui, (card, out): &mut (Card, Vec<Action>)| {
                    let palette = TrackPalette::new(150);
                    let page = card.current_page().unwrap().clone();
                    let origin = ui.min_rect().min;
                    for cell in &page.cells {
                        let rect = cell_rect(cell).translate(origin.to_vec2());
                        draw_test_cell(ui, out, card, &palette, cell, rect);
                    }
                },
                (card(), Vec::new()),
            );
        h.run();
        h
    }

    fn set_params(h: &egui_kittest::Harness<'_, (Card, Vec<Action>)>) -> Vec<(u32, f64)> {
        h.state()
            .1
            .iter()
            .filter_map(|a| match a {
                Action::Plugin(PluginAction::SetParam { id, value, .. }) => Some((*id, *value)),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn native_column_and_segment_keep_the_same_selection_across_pages() {
        use serde_json::json;

        let options: Vec<_> = (1..=6).map(|n| json!({"en":n.to_string()})).collect();
        let selector =
            json!({"key":"op","labels":{"en":"Operator"},"options":options,"shared":true});
        let variants: Vec<_> = (1..=6).map(|id| json!({"param_id":id})).collect();
        let document = json!({
            "default_locale":"en","locales":["en"],
            "required_capabilities":["cell-selections","panel-selections"],
            "pages":[
                {"key":"operators","labels":{"en":"Operators"},"columns":6,"cells":[
                    {"widget":"column_selector","col":0,"row":0,"cols":6,"rows":3,"selector":selector},
                    {"widget":"knob","col":0,"row":0,"cols":1,"rows":1,"param_id":10}
                ]},
                {"key":"envelopes","labels":{"en":"Envelopes"},"columns":6,"cells":[
                    {"widget":"selector","col":0,"row":0,"cols":6,"rows":1,"half":"top","selector":selector},
                    {"widget":"knob","col":0,"row":1,"cols":1,"rows":1,"follows":"op","variants":variants}
                ]}
            ]
        });
        let layout = komponist_plugin_api::native_layout::NativeLayout::parse(
            &serde_json::to_vec(&document).unwrap(),
        )
        .unwrap();
        let mut card = card();
        card.layout = model::native_card_layout(&layout, Lang::En);
        card.native_layout = Some(std::sync::Arc::new(layout));
        card.params = (1..=6)
            .map(|id| {
                param(
                    id,
                    &format!("Attack {id}"),
                    ParamKind::lin(0.0, 1.0),
                    0.5,
                    0.5,
                )
            })
            .chain(std::iter::once(param(
                10,
                "Ratio",
                ParamKind::lin(0.0, 1.0),
                0.5,
                0.5,
            )))
            .collect();

        let mut h = graph_harness_sized(card, egui::vec2(440.0, 240.0));
        h.get_by_role_and_label(Role::Button, "Operator 6")
            .click_accesskit();
        h.run_steps(3);
        h.state_mut().0.page = 1;
        h.run_steps(3);
        h.get_by_role_and_label(Role::Slider, "Attack 6");
        h.get_by_role_and_label(Role::RadioButton, "Operator: 2")
            .click();
        h.run_steps(3);
        h.get_by_role_and_label(Role::Slider, "Attack 2");
        h.state_mut().0.page = 0;
        h.run_steps(3);
        assert_eq!(
            h.get_by_role_and_label(Role::Button, "Operator 2")
                .accesskit_node()
                .is_selected(),
            Some(true),
        );
        assert!(h.state().1.is_empty());
        h.get_by_role_and_label(Role::Slider, "Ratio")
            .increment_accesskit();
        h.run_steps(3);
        let values = set_params(&h);
        assert_eq!(values.len(), 1);
        assert_eq!(values[0].0, 10);
        assert!(values[0].1 > 0.5);
    }

    #[test]
    fn an_authored_fm_diagram_selects_and_colors_using_the_same_routing() {
        use komponist_plugin_api::device_canvas::DisplayList;
        use komponist_plugin_api::native_layout::NativeLayout;

        let layout = NativeLayout::parse(br#"{
          "default_locale":"en","locales":["en"],
          "required_capabilities":["cell-selections","fm-topology"],
          "pages":[{"key":"main","labels":{"en":"Main"},"columns":4,"cells":[
            {"widget":"selector","col":0,"row":0,"cols":2,"rows":1,"half":"top",
             "selector":{"key":"op","labels":{"en":"Operator"},"options":[{"en":"1"},{"en":"2"}]}},
            {"widget":"canvas","col":2,"row":0,"cols":2,"rows":2,
             "canvas":{"key":"routing","name":{"en":"Free algorithm"},"description":{"en":"FM routing"},
                       "fm_topology":{"selector":"op","carriers":[{"col":0,"row":1,"operator":0},
                                                                      {"col":1,"row":1,"operator":1}]}}},
            {"widget":"mini_fader","col":0,"row":1,"cols":1,"rows":2,"param_id":40},
            {"widget":"mini_fader","col":1,"row":1,"cols":1,"rows":2,"param_id":41},
            {"widget":"knob","col":2,"row":2,"cols":1,"rows":1,"follows":"op","variants":[{"param_id":42},{"param_id":43}]}
          ]}]
        }"#).unwrap();
        let display = DisplayList::decode(
            br#"{"frames":[],"fm_topologies":[
            {"key":"routing","modulates":[2,1],"outputs":1,"feedback":1}
        ]}"#,
        )
        .unwrap();
        let mut card = card();
        card.layout = model::native_card_layout(&layout, Lang::En);
        card.native_layout = Some(std::sync::Arc::new(layout));
        card.display = Some(std::sync::Arc::new(display));
        card.params = [
            (40, "Level 1"),
            (41, "Level 2"),
            (42, "Attack 1"),
            (43, "Attack 2"),
        ]
        .into_iter()
        .map(|(id, name)| param(id, name, ParamKind::lin(0.0, 1.0), 0.5, 0.5))
        .collect();
        let cells = &card.layout.pages[0].cells;
        assert!(carrier(&card, &cells[2]));
        assert!(!carrier(&card, &cells[3]));

        let mut harness = localized_graph_harness(card, egui::vec2(300.0, 240.0), Lang::En);
        harness.get_by_role_and_label(Role::Group, "Free algorithm");
        harness.get_by_role_and_label(Role::Button, "Operator 1, carrier");
        harness.get_by_role_and_label(Role::Slider, "Attack 1");
        harness
            .get_by_role_and_label(Role::Button, "Operator 2, modulator")
            .click_accesskit();
        harness.run_steps(3);
        harness.get_by_role_and_label(Role::Slider, "Attack 2");
        assert!(harness.state().1.is_empty());
    }

    #[test]
    fn native_selectors_can_use_another_selectors_label_suffix() {
        let layout = komponist_plugin_api::native_layout::NativeLayout::parse(
            br#"{
              "default_locale":"en","locales":["en"],
              "required_capabilities":["cell-selections"],
              "pages":[{"key":"main","labels":{"en":"Main"},"columns":2,"cells":[
                {"widget":"selector","col":0,"row":0,"cols":1,"rows":1,"half":"top",
                 "selector":{"key":"osc","labels":{"en":"First"},"options":[{"en":"A"},{"en":"B"}]}},
                {"widget":"selector","col":1,"row":0,"cols":1,"rows":1,"half":"top",
                 "selector":{"key":"osc_label","labels":{"en":"Second"},"options":[{"en":"A"},{"en":"B"}]}},
                {"widget":"knob","col":0,"row":1,"cols":1,"rows":1,"follows":"osc",
                 "variants":[{"param_id":41},{"param_id":42}]},
                {"widget":"knob","col":1,"row":1,"cols":1,"rows":1,"follows":"osc_label",
                 "variants":[{"param_id":43},{"param_id":44}]}
              ]}]
            }"#,
        )
        .unwrap();
        let mut h = harness();
        let card = &mut h.state_mut().0;
        card.layout = model::native_card_layout(&layout, Lang::En);
        card.native_layout = Some(std::sync::Arc::new(layout));
        card.params = [
            (41, "First A"),
            (42, "First B"),
            (43, "Second A"),
            (44, "Second B"),
        ]
        .into_iter()
        .map(|(id, name)| param(id, name, ParamKind::lin(0.0, 1.0), 0.5, 0.5))
        .collect();
        h.run_steps(3);

        for label in ["Second: B", "First: B"] {
            h.get_by_role_and_label(Role::RadioButton, label).click();
            h.run_steps(3);
        }
        h.get_by_role_and_label(Role::Slider, "First B");
        h.get_by_role_and_label(Role::Slider, "Second B");
        assert!(h.state().1.is_empty());
    }

    #[test]
    fn a_native_control_edits_the_parameter_of_another_parameters_value() {
        // Hexa's pitch knob (#459): ratio or semitones by the pitch mode 7, nothing in mode 2.
        let layout = komponist_plugin_api::native_layout::NativeLayout::parse(
            br#"{
              "default_locale":"en","locales":["en"],
              "required_capabilities":["conditional-controls"],
              "pages":[{"key":"main","labels":{"en":"Main"},"columns":3,"cells":[
                {"widget":"segment","col":0,"row":0,"cols":3,"rows":1,"half":"top","param_id":7,
                 "choices":[{"value":0,"labels":{"en":"Ratio"}},{"value":1,"labels":{"en":"Semi"}},
                            {"value":2,"labels":{"en":"None"}}]},
                {"widget":"knob","col":0,"row":1,"cols":1,"rows":1,
                 "value_variants":[{"param_id":7,"variants":[{"param_id":40},{"param_id":41},null]}]}
              ]}]
            }"#,
        )
        .unwrap();
        let mut card = card();
        card.layout = model::native_card_layout(&layout, Lang::En);
        card.native_layout = Some(std::sync::Arc::new(layout));
        let mode = ParamKind::Enum(vec!["Ratio".into(), "Semi".into(), "None".into()]);
        card.params = vec![
            param(7, "Mode", mode, 0.0, 0.0),
            param(40, "Ratio 2", ParamKind::lin(0.0, 1.0), 0.5, 0.5),
            param(41, "Semi 2", ParamKind::lin(0.0, 1.0), 0.5, 0.5),
        ];
        let mut h = localized_graph_harness(card, egui::vec2(300.0, 240.0), Lang::En);
        let enabled = |h: &egui_kittest::Harness<'_, (Card, Vec<Action>)>, name| {
            !h.get_by_role_and_label(Role::Slider, name)
                .accesskit_node()
                .is_disabled()
        };
        assert!(enabled(&h, "Ratio 2"));
        assert!(h.query_by_role_and_label(Role::Slider, "Semi 2").is_none());
        h.state_mut().0.params[0].value = 1.0;
        h.run_steps(3);
        assert!(enabled(&h, "Semi 2"));
        assert!(h.query_by_role_and_label(Role::Slider, "Ratio 2").is_none());
        h.get_by_role_and_label(Role::Slider, "Semi 2")
            .increment_accesskit();
        h.run_steps(3);
        assert_eq!(
            set_params(&h).iter().map(|(id, _)| *id).collect::<Vec<_>>(),
            [41]
        );
        // A value without a parameter: the knob stays, dimmed, named after the first binding,
        // with the empty value.
        h.state_mut().0.params[0].value = 2.0;
        h.run_steps(3);
        assert!(!enabled(&h, "Ratio 2"));
        assert_eq!(
            h.get_by_role_and_label(Role::Slider, "Ratio 2").value(),
            Some(Lang::En.devices_unused_value().to_owned())
        );
        h.check_accessibility();
    }

    /// #471: a cell's card labels name its control on the card, also while it is unused; the
    /// parameter's full name is the control's accessible description.
    #[test]
    fn card_labels_name_the_control_and_the_full_name_describes_it() {
        let layout = komponist_plugin_api::native_layout::NativeLayout::parse(
            br#"{
              "default_locale":"en","locales":["en"],
              "required_capabilities":["conditional-controls"],
              "pages":[{"key":"main","labels":{"en":"Main"},"columns":3,"cells":[
                {"widget":"knob","col":0,"row":1,"cols":1,"rows":1,"card_labels":{"en":"Pitch"},
                 "value_variants":[{"param_id":7,"variants":[{"param_id":40},{"param_id":41},null]}]}
              ]}]
            }"#,
        )
        .unwrap();
        let mut card = card();
        card.layout = model::native_card_layout(&layout, Lang::En);
        card.native_layout = Some(std::sync::Arc::new(layout));
        let mode = ParamKind::Enum(vec!["Ratio".into(), "Semi".into(), "None".into()]);
        card.params = vec![
            param(7, "Mode", mode, 0.0, 0.0),
            param(40, "Ratio 2", ParamKind::lin(0.0, 1.0), 0.5, 0.5),
            param(41, "Semi 2", ParamKind::lin(0.0, 1.0), 0.5, 0.5),
        ];
        let mut h = localized_graph_harness(card, egui::vec2(300.0, 240.0), Lang::En);
        let described = |h: &egui_kittest::Harness<'_, (Card, Vec<Action>)>| {
            let knob = h.get_by_role_and_label(Role::Slider, "Pitch");
            (
                knob.accesskit_node().is_disabled(),
                knob.accesskit_node().description(),
            )
        };
        assert_eq!(described(&h), (false, Some("Ratio 2".into())));
        h.state_mut().0.params[0].value = 1.0;
        h.run_steps(3);
        assert_eq!(described(&h), (false, Some("Semi 2".into())));
        // Unused: dimmed, still named by the card label and described by the first binding.
        h.state_mut().0.params[0].value = 2.0;
        h.run_steps(3);
        assert_eq!(described(&h), (true, Some("Ratio 2".into())));
        h.check_accessibility();
    }

    #[test]
    fn value_bindings_start_at_the_minimum_of_their_parameter() {
        // An integer 1 … 3 picks the first binding at 1 and none at 3.
        let layout = komponist_plugin_api::native_layout::NativeLayout::parse(
            br#"{
              "default_locale":"en","locales":["en"],
              "required_capabilities":["conditional-controls"],
              "pages":[{"key":"main","labels":{"en":"Main"},"columns":3,"cells":[
                {"widget":"knob","col":0,"row":1,"cols":1,"rows":1,
                 "value_variants":[{"param_id":7,"variants":[{"param_id":40},{"param_id":41},null]}]}
              ]}]
            }"#,
        )
        .unwrap();
        let mut card = card();
        card.layout = model::native_card_layout(&layout, Lang::En);
        card.native_layout = Some(std::sync::Arc::new(layout));
        card.params = vec![
            param(7, "Mode", ParamKind::Int { min: 1, max: 3 }, 1.0, 1.0),
            param(40, "First", ParamKind::lin(0.0, 1.0), 0.5, 0.5),
            param(41, "Second", ParamKind::lin(0.0, 1.0), 0.5, 0.5),
        ];
        let mut h = localized_graph_harness(card, egui::vec2(300.0, 240.0), Lang::En);
        let disabled = |h: &egui_kittest::Harness<'_, (Card, Vec<Action>)>, name| {
            h.get_by_role_and_label(Role::Slider, name)
                .accesskit_node()
                .is_disabled()
        };
        assert!(!disabled(&h, "First"));
        h.state_mut().0.params[0].value = 2.0;
        h.run_steps(3);
        assert!(!disabled(&h, "Second"));
        h.state_mut().0.params[0].value = 3.0;
        h.run_steps(3);
        assert!(disabled(&h, "First"));
    }

    #[test]
    fn unused_switches_segments_and_faders_stay_named_and_dimmed() {
        // Under the mode 2, none of the three controls has a parameter.
        let layout = komponist_plugin_api::native_layout::NativeLayout::parse(
            br#"{
              "default_locale":"en","locales":["en"],
              "required_capabilities":["conditional-controls"],
              "pages":[{"key":"main","labels":{"en":"Main"},"columns":3,"cells":[
                {"widget":"segment","col":0,"row":0,"cols":3,"rows":1,"half":"top","param_id":7,
                 "choices":[{"value":0,"labels":{"en":"A"}},{"value":1,"labels":{"en":"B"}},
                            {"value":2,"labels":{"en":"None"}}]},
                {"widget":"segment","col":0,"row":1,"cols":1,"rows":1,"half":"top",
                 "value_variants":[{"param_id":7,"variants":[
                   {"param_id":40,"choices":[{"value":0,"labels":{"en":"Up"}},{"value":1,"labels":{"en":"Down"}}]},
                   {"param_id":41,"choices":[{"value":0,"labels":{"en":"Up"}},{"value":1,"labels":{"en":"Down"}}]},
                   null]}]},
                {"widget":"toggle_button","col":1,"row":1,"cols":1,"rows":1,"half":"top",
                 "value_variants":[{"param_id":7,"variants":[{"param_id":42},{"param_id":43},null]}]},
                {"widget":"mini_fader","col":2,"row":1,"cols":1,"rows":2,
                 "value_variants":[{"param_id":7,"variants":[{"param_id":44},{"param_id":45},null]}]}
              ]}]
            }"#,
        )
        .unwrap();
        let mut card = card();
        card.layout = model::native_card_layout(&layout, Lang::En);
        card.native_layout = Some(std::sync::Arc::new(layout));
        let mode = ParamKind::Enum(vec!["A".into(), "B".into(), "None".into()]);
        let direction = || ParamKind::Enum(vec!["Up".into(), "Down".into()]);
        card.params = vec![
            param(7, "Mode", mode, 0.0, 2.0),
            param(40, "Dir A", direction(), 0.0, 1.0),
            param(41, "Dir B", direction(), 0.0, 1.0),
            param(42, "Sync A", ParamKind::Bool, 0.0, 1.0),
            param(43, "Sync B", ParamKind::Bool, 0.0, 1.0),
            param(44, "Level A", ParamKind::lin(0.0, 1.0), 0.5, 0.5),
            param(45, "Level B", ParamKind::lin(0.0, 1.0), 0.5, 0.5),
        ];
        let mut h = localized_graph_harness(card, egui::vec2(300.0, 240.0), Lang::En);
        let empty = Lang::En.devices_unused_value();
        // Each keeps its role, is named after its first binding and shows the empty value.
        h.get_by_role_and_label(Role::RadioGroup, "Dir A");
        let unused_segment = format!("Dir A: {empty}");
        let segment = h.get_by_role_and_label(Role::RadioButton, &unused_segment);
        assert!(segment.accesskit_node().is_disabled());
        assert_eq!(segment.accesskit_node().is_selected(), Some(false));
        let switch = h.get_by_role_and_label(Role::Button, "Sync A");
        assert!(switch.accesskit_node().is_disabled());
        assert_eq!(
            switch.accesskit_node().toggled(),
            Some(egui::accesskit::Toggled::False),
        );
        assert_eq!(switch.accesskit_node().is_selected(), None);
        let fader = h.get_by_role_and_label(Role::Slider, "Level A");
        assert!(fader.accesskit_node().is_disabled());
        assert_eq!(fader.value(), Some(empty.to_owned()));
        h.check_accessibility();
        assert!(h.state().1.is_empty());
        // Under the mode B they edit the second bindings.
        h.state_mut().0.params[0].value = 1.0;
        h.run_steps(3);
        assert!(
            !h.get_by_role_and_label(Role::RadioButton, "Dir B: Down")
                .accesskit_node()
                .is_disabled()
        );
        h.get_by_role_and_label(Role::Button, "Sync B");
        h.get_by_role_and_label(Role::Slider, "Level B");
    }

    #[test]
    fn every_widget_kind_draws_and_has_a_name() {
        let h = harness();
        h.check_accessibility();
        h.get_by_role_and_label(Role::SpinButton, "Stimmen");
        h.get_by_role_and_label(Role::RadioButton, "Typ: Gl.");
        h.get_by_role_and_label(Role::Button, "Loop");
        h.get_by_role_and_label(Role::ComboBox, "Kit");
        // The mini fader and the large knob both edit "Level".
        assert_eq!(
            h.get_all_by_role_and_label(Role::Slider, "Level").count(),
            2
        );
    }

    #[test]
    fn authored_graph_and_canvas_use_the_layout_locale() {
        use komponist_plugin_api::device_canvas::DisplayList;
        use komponist_plugin_api::native_layout::NativeLayout;
        use std::sync::Arc;

        let layout = Arc::new(
            NativeLayout::parse(include_bytes!(
                "../../../../../docs/device-extensions/example.json"
            ))
            .unwrap(),
        );
        let display = Arc::new(
            DisplayList::decode(
                br#"{
            "frames":[{"key":"scope","shapes":[
                {"kind":"path","points":[[0,1],[1,0]],"stroke":{"role":"ink"}}
            ]}]
        }"#,
            )
            .unwrap(),
        );
        for (lang, graph, canvas) in [
            (Lang::De, "Hüllkurve", "Signalanzeige"),
            (Lang::En, "Envelope", "Signal display"),
        ] {
            let mut card = card();
            card.layout = model::native_card_layout(&layout, lang);
            card.native_layout = Some(Arc::clone(&layout));
            card.display = Some(Arc::clone(&display));
            let mut h = komponist_ui::snapshot::builder(1.0)
                .with_size(egui::vec2(760.0, 240.0))
                .build_ui_state(
                    move |ui, (card, out): &mut (Card, Vec<Action>)| {
                        komponist_ui::set_lang(ui.ctx(), lang);
                        let palette = TrackPalette::new(150);
                        let page = card.current_page().unwrap();
                        for cell in &page.cells {
                            let rect = cell_rect(cell).translate(ui.min_rect().min.to_vec2());
                            draw_test_cell(ui, out, card, &palette, cell, rect);
                        }
                    },
                    (card, Vec::new()),
                );
            h.run();
            h.get_by_role_and_label(Role::Group, graph);
            let painted_text = |label: &str| {
                h.output().shapes.iter().any(|shape| {
                    matches!(&shape.shape, egui::Shape::Text(text) if text.galley.text() == label)
                })
            };
            assert!(painted_text("Equalizer"));
            assert!(!painted_text("EQUALIZER"));
            assert!(!painted_text(graph));
            h.state_mut().0.page = 1;
            h.run();
            h.get_by_role_and_label(Role::Group, canvas);
            assert!(set_params(&h).is_empty());
        }
    }

    /// A mechanism drawn into the documented instrument page's canvas (#585): a hammer that
    /// turns with the `strikes` channel, a concave bar, a pickup with hover feedback, a drag
    /// target and a select target.
    fn mechanism() -> komponist_plugin_api::device_canvas::DisplayList {
        use komponist_plugin_api::device_canvas::{
            Action as Target, Alignment, Axis, Condition, DisplayList, Frame, INK, Live, Paint,
            Rotate, Scale, Shape, Style, Text, TextStyle, Transform, Value,
        };
        let fill = |role: &str| Style::fill(Paint::role(role));
        let outlined = |role: &str| Style {
            stroke: Some(Paint::role("line.2")),
            ..fill(role)
        };
        let rectangle = |min, max, radius, style| Shape::Rectangle {
            min,
            max,
            radius,
            style,
        };
        let group = |when, children| Shape::Group {
            transform: Transform::default(),
            clip: None,
            opacity: Value::Fixed(1.0),
            when,
            children,
        };
        let button = |id: &str, min: [f32; 2], action| Shape::Target {
            id: id.into(),
            points: vec![
                min,
                [min[0] + 56.0, min[1]],
                [min[0] + 56.0, min[1] + 20.0],
                [min[0], min[1] + 20.0],
            ],
            label: id.into(),
            action,
        };
        let swing = Live {
            live: "strikes".into(),
            since: vec![[0.0, 0.0], [40.0, 1.0], [160.0, 0.0]],
            map: Some([-20.0, 0.0]),
        };
        let pickup = [
            [300.0, 128.0],
            [368.0, 128.0],
            [368.0, 148.0],
            [300.0, 148.0],
        ];
        // A dashed pin that the damper channel shortens from its foot, and a wave clipped to
        // its window.
        let pin = Shape::Group {
            transform: Transform {
                scale: Some(Scale {
                    pivot: [224.0, 171.0],
                    x: 1.0.into(),
                    y: Value::Live(Live {
                        live: "damper".into(),
                        since: Vec::new(),
                        map: Some([1.0, 0.5]),
                    }),
                }),
                ..Transform::default()
            },
            clip: None,
            opacity: Value::Fixed(1.0),
            when: None,
            children: vec![Shape::Path {
                points: vec![[224.0, 171.0], [224.0, 110.0]],
                closed: false,
                style: Style {
                    dash: Some([2.0, 2.0]),
                    ..Style::stroke(Paint::role("text.3"), 1.0)
                },
            }],
        };
        let wave = Shape::Group {
            transform: Transform::default(),
            clip: Some([[200.0, 150.0], [280.0, 190.0]]),
            opacity: Value::Fixed(1.0),
            when: None,
            children: vec![Shape::Path {
                points: (0..=60)
                    .map(|i| {
                        let x = 160.0 + 3.0 * i as f32;
                        [x, 170.0 + 12.0 * (x / 12.0).sin()]
                    })
                    .collect(),
                closed: false,
                style: Style::stroke(Paint::role(INK), 1.5),
            }],
        };
        let shapes = vec![
            rectangle([0.0, 0.0], [476.0, 200.0], 4.0, fill("surface.2")),
            pin,
            wave,
            group(
                Some(Condition::Hovered {
                    target: "upright".into(),
                }),
                vec![rectangle([8.0, 8.0], [64.0, 28.0], 2.0, fill("surface.4"))],
            ),
            Shape::Text {
                at: [36.0, 18.0],
                text: Text::Label("upright".into()),
                alignment: Alignment::Center,
                style: TextStyle::Small,
                paint: Paint::role("text.1"),
            },
            button(
                "upright",
                [8.0, 8.0],
                Target::Set {
                    param_id: 1,
                    value: 1.0,
                },
            ),
            Shape::Text {
                at: [406.0, 18.0],
                text: Text::Label("strike".into()),
                alignment: Alignment::Center,
                style: TextStyle::Small,
                paint: Paint::role("text.1"),
            },
            button("strike", [378.0, 8.0], Target::Audition { key: 60 }),
            Shape::Group {
                transform: Transform {
                    scale: None,
                    rotate: Some(Rotate {
                        pivot: [150.0, 120.0],
                        degrees: Value::Live(swing),
                    }),
                    translate: None,
                },
                clip: None,
                opacity: Value::Fixed(1.0),
                when: None,
                children: vec![
                    rectangle([60.0, 117.0], [150.0, 123.0], 2.0, fill("text.3")),
                    Shape::Ellipse {
                        center: [60.0, 120.0],
                        radius: [14.0, 14.0],
                        style: Style {
                            fill: Some(Paint::role(INK)),
                            stroke: Some(Paint::role("text.1")),
                            width: 1.0,
                            dash: None,
                        },
                    },
                ],
            },
            Shape::Text {
                at: [60.0, 92.0],
                text: Text::Label("hammer".into()),
                alignment: Alignment::Center,
                style: TextStyle::Label,
                paint: Paint::role("text.2"),
            },
            Shape::Path {
                points: vec![
                    [200.0, 60.0],
                    [420.0, 60.0],
                    [420.0, 72.0],
                    [214.0, 72.0],
                    [214.0, 100.0],
                    [200.0, 100.0],
                ],
                closed: true,
                style: outlined("surface.4"),
            },
            group(
                Some(Condition::Selected {
                    selector: "part".into(),
                    option: 1,
                }),
                vec![rectangle(
                    [200.0, 60.0],
                    [420.0, 72.0],
                    0.0,
                    Style::fill(Paint::role(INK).opacity(0.6)),
                )],
            ),
            group(
                Some(Condition::Any(vec![
                    Condition::Hovered {
                        target: "pickup".into(),
                    },
                    Condition::Dragged {
                        target: "pickup".into(),
                    },
                ])),
                vec![rectangle(
                    [296.0, 124.0],
                    [372.0, 152.0],
                    3.0,
                    Style::stroke(Paint::role(INK), 1.5),
                )],
            ),
            rectangle([300.0, 132.0], [368.0, 144.0], 2.0, outlined("surface.4")),
            Shape::Text {
                at: [334.0, 166.0],
                text: Text::Value("0.50".into()),
                alignment: Alignment::Center,
                style: TextStyle::ValueXs,
                paint: Paint::role("text.1"),
            },
            Shape::Target {
                id: "pickup".into(),
                points: pickup.to_vec(),
                label: "pickup".into(),
                action: Target::Drag {
                    x: Some(Axis {
                        param_id: 4,
                        per_unit: 0.01,
                    }),
                    y: Some(Axis {
                        param_id: 2,
                        per_unit: 0.01,
                    }),
                },
            },
            // A target in a group clipped to a corner it lies outside of: never shown.
            Shape::Group {
                transform: Transform::default(),
                clip: Some([[0.0, 0.0], [10.0, 10.0]]),
                opacity: Value::Fixed(1.0),
                when: None,
                children: vec![Shape::Target {
                    id: "clipped".into(),
                    points: vec![
                        [400.0, 170.0],
                        [470.0, 170.0],
                        [470.0, 195.0],
                        [400.0, 195.0],
                    ],
                    label: "hammer".into(),
                    action: Target::Select {
                        selector: "part".into(),
                        option: 0,
                    },
                }],
            },
            Shape::Target {
                id: "bar".into(),
                points: vec![[200.0, 56.0], [424.0, 56.0], [424.0, 76.0], [200.0, 76.0]],
                label: "show-bar".into(),
                action: Target::Select {
                    selector: "part".into(),
                    option: 1,
                },
            },
        ];
        let list = DisplayList {
            frames: vec![Frame {
                key: "mechanism".into(),
                shapes,
            }],
            fm_topologies: Vec::new(),
        };
        DisplayList::decode(&list.encode().expect("a valid mechanism")).unwrap()
    }

    /// The documented instrument page (#585) of a card whose device drew [`mechanism`].
    fn instrument_harness(lang: Lang) -> egui_kittest::Harness<'static, (Card, Vec<Action>)> {
        instrument_harness_with(
            lang,
            include_bytes!("../../../../../docs/device-extensions/canvas-example.json"),
        )
    }

    fn instrument_harness_with(
        lang: Lang,
        source: &[u8],
    ) -> egui_kittest::Harness<'static, (Card, Vec<Action>)> {
        use komponist_plugin_api::native_layout::NativeLayout;
        use komponist_plugin_api::signal_taps::LiveValues;
        use std::sync::Arc;

        let layout = Arc::new(NativeLayout::parse(source).unwrap());
        let mut card = card();
        card.layout = model::native_card_layout(&layout, lang);
        card.native_layout = Some(layout);
        card.display = Some(Arc::new(mechanism()));
        card.canvas_live = [("mechanism".to_owned(), LiveValues::default())].into();
        card.params = vec![
            param(
                1,
                "Model",
                ParamKind::Enum(vec!["Tine".into(), "Upright".into()]),
                0.0,
                0.0,
            ),
            param(2, "Hardness", ParamKind::lin(0.0, 1.0), 0.5, 0.5),
            param(3, "Felt", ParamKind::lin(0.0, 1.0), 0.3, 0.3),
            param(4, "Position", ParamKind::lin(0.0, 1.0), 0.5, 0.5),
        ];
        // Steps of a frame at 60 Hz, so two clicks can make a double click.
        let mut h = komponist_ui::snapshot::builder(1.0)
            .with_step_dt(1.0 / 60.0)
            .with_size(egui::vec2(500.0, 230.0))
            .build_ui_state(
                move |ui, (card, out): &mut (Card, Vec<Action>)| {
                    komponist_ui::set_lang(ui.ctx(), lang);
                    // The card's body, which the slider list draws on.
                    ui.painter().rect_filled(
                        ui.max_rect(),
                        0.0,
                        komponist_tokens::egui_support::color32(komponist_tokens::color::SURFACE_2),
                    );
                    let palette = TrackPalette::new(150);
                    let page = card.current_page().unwrap().clone();
                    for cell in &page.cells {
                        let rect = cell_rect(cell).translate(ui.min_rect().min.to_vec2());
                        draw_test_cell(ui, out, card, &palette, cell, rect);
                    }
                },
                (card, Vec::new()),
            );
        h.run();
        h
    }

    #[test]
    fn a_device_canvas_draws_its_shapes_and_edits_through_its_targets() {
        let mut results = egui_kittest::SnapshotResults::new();
        for (lang, pickup, bar, part, strings, hardness, suffix) in [
            (
                Lang::De,
                "Position des Tonabnehmers",
                "Stab zeigen",
                "Teil: Stab",
                "Teil: Saiten",
                "Härte",
                "",
            ),
            (
                Lang::En,
                "Pickup position",
                "Show the bar",
                "Part: Bar",
                "Part: Strings",
                "Hardness",
                "-en",
            ),
        ] {
            let mut h = instrument_harness(lang);
            h.get_by_role_and_label(Role::Slider, hardness);
            h.get_by_role_and_label(Role::RadioButton, part);
            // Felt shows only while the model is the upright.
            assert!(h.query_by_role_and_label(Role::Slider, "Felt").is_none());
            let target = h.get_by_role_and_label(Role::Slider, pickup);
            assert_eq!(target.value().as_deref(), Some("0.50"));
            h.snapshot_options(
                format!("device-canvas-1x{suffix}"),
                &egui_kittest::SnapshotOptions::new(),
            );

            // The model button sets the model; the strike button plays a note.
            let (upright, strike) = match lang {
                Lang::De => ("Klavier", "Anschlagen"),
                _ => ("Upright", "Strike"),
            };
            h.get_by_role_and_label(Role::RadioButton, upright).click();
            h.get_by_role_and_label(Role::Button, strike).click();
            h.run();
            assert_eq!(set_params(&h), vec![(1, 1.0)]);
            assert!(h.state().1.iter().any(|a| matches!(
                a,
                Action::Plugin(PluginAction::AuditionNote { key: 60, .. })
            )));
            h.state_mut().1.clear();

            // A drag on the pickup moves its parameter as one gesture.
            let at = h
                .get_by_role_and_label(Role::Slider, pickup)
                .rect()
                .center();
            let resting = h.output().shapes.len();
            h.hover_at(at);
            h.run();
            assert_eq!(
                h.output().shapes.len(),
                resting + 1,
                "the hovered pickup draws its outline"
            );
            h.event(egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            });
            h.step();
            for i in 1..=5 {
                h.hover_at(at + egui::vec2(4.0 * i as f32, 0.0));
                h.step();
            }
            h.event(egui::Event::PointerButton {
                pos: at + egui::vec2(20.0, 0.0),
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            });
            h.run_steps(3);
            let actions = &h.state().1;
            let begins = actions
                .iter()
                .filter(|a| {
                    matches!(
                        a,
                        Action::Plugin(PluginAction::BeginParamGesture { id: 4, .. })
                    )
                })
                .count();
            let ends = actions
                .iter()
                .filter(|a| matches!(a, Action::Edit(EditAction::EndGesture)))
                .count();
            assert_eq!((begins, ends), (1, 1), "{actions:?}");
            let moved = set_params(&h)
                .into_iter()
                .rfind(|(id, _)| *id == 4)
                .map(|(_, value)| value);
            assert!(moved.is_some_and(|value| value > 0.5), "{actions:?}");

            // Under the upright the part selector names the strings and Felt shows.
            h.state_mut().0.params[0].value = 1.0;
            h.run();
            h.get_by_role_and_label(Role::RadioButton, strings);
            h.get_by_role_and_label(Role::Slider, "Felt");

            // A click on the bar selects its part: the slider list shows the pickup section.
            h.state_mut().1.clear();
            h.get_by_role_and_label(Role::RadioButton, bar).click();
            h.run();
            h.get_by_role_and_label(Role::Slider, "Position");
            assert!(h.query_by_role_and_label(Role::Slider, hardness).is_none());
            assert!(set_params(&h).is_empty());
            h.snapshot_options(
                format!("device-canvas-bar-1x{suffix}"),
                &egui_kittest::SnapshotOptions::new(),
            );
            results.extend_harness(&mut h);
        }
        results.unwrap();
    }

    #[test]
    fn a_vertical_drag_reports_the_vertical_parameter_and_clipped_targets_stay_hidden() {
        let mut h = instrument_harness(Lang::En);
        // The clipped target is neither on screen nor in the AccessKit tree.
        assert!(
            h.query_by_role_and_label(Role::RadioButton, "Hammer")
                .is_none()
        );
        let at = h
            .get_by_role_and_label(Role::Slider, "Pickup position")
            .rect()
            .center();
        h.hover_at(at);
        h.run();
        let press = |h: &mut egui_kittest::Harness<'_, (Card, Vec<Action>)>, pos, pressed| {
            h.event(egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            });
            h.step();
        };
        press(&mut h, at, true);
        for i in 1..=5 {
            h.hover_at(at + egui::vec2(0.0, 4.0 * i as f32));
            h.step();
        }
        press(&mut h, at + egui::vec2(0.0, 20.0), false);
        h.run_steps(3);
        let ids: std::collections::BTreeSet<u32> =
            set_params(&h).into_iter().map(|(id, _)| id).collect();
        assert_eq!(ids, [2].into(), "only the vertical axis moved");
        let touched: Vec<String> = h
            .state()
            .1
            .iter()
            .filter_map(|action| match action {
                Action::Ui(UiAction::TouchParam { param, .. }) => Some(param.as_str().to_owned()),
                _ => None,
            })
            .collect();
        assert!(!touched.is_empty());
        assert!(touched.iter().all(|param| param == "p2"), "{touched:?}");
    }

    #[test]
    fn a_slider_resets_on_a_double_click_and_takes_a_typed_value() {
        let mut h = instrument_harness(Lang::De);
        h.state_mut().0.params[1].value = 0.9;
        h.run();
        let slider = h.get_by_role_and_label(Role::Slider, "Härte").rect();
        let spot = egui::pos2(slider.left() + 6.0, slider.center().y);
        for _ in 0..30 {
            h.step();
        }
        h.event(egui::Event::PointerMoved(spot));
        for pressed in [true, false, true, false] {
            h.event(egui::Event::PointerButton {
                pos: spot,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            });
            h.step();
        }
        h.run();
        assert_eq!(
            set_params(&h).last(),
            Some(&(2, 0.5)),
            "back to the default"
        );

        // "Wert eingeben" from the context menu opens a field over the value.
        h.state_mut().1.clear();
        h.event(egui::Event::PointerButton {
            pos: spot,
            button: egui::PointerButton::Secondary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        });
        h.event(egui::Event::PointerButton {
            pos: spot,
            button: egui::PointerButton::Secondary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        });
        h.run();
        h.get_by_role_and_label(Role::MenuItem, Lang::De.devices_enter_value())
            .click();
        h.run();
        let field = h.get_by_label("Härte Eingabe");
        field.type_text("0,25");
        h.run();
        h.key_press(egui::Key::Enter);
        h.run();
        let typed: Vec<String> = h
            .state()
            .1
            .iter()
            .filter_map(|action| match action {
                Action::Plugin(PluginAction::SetParamText { id: 2, text, .. }) => {
                    Some(text.clone())
                }
                _ => None,
            })
            .collect();
        assert_eq!(typed, ["0,25"]);
    }

    #[test]
    fn a_slider_list_draws_its_own_selector_as_tabs() {
        // The documented page with the part selector moved into the slider list.
        let mut value: serde_json::Value = serde_json::from_slice(include_bytes!(
            "../../../../../docs/device-extensions/canvas-example.json"
        ))
        .unwrap();
        let cells = value["pages"][0]["cells"].as_array_mut().unwrap();
        let selector = cells.remove(0)["selector"].take();
        cells[1]["selector"] = selector;
        cells[1].as_object_mut().unwrap().remove("follows");
        let mut h = instrument_harness_with(Lang::En, &serde_json::to_vec(&value).unwrap());
        assert!(
            h.query_by_role_and_label(Role::RadioButton, "Part: Bar")
                .is_none()
        );
        let tab = h.get_by_role_and_label(Role::Tab, "Bar");
        assert_eq!(tab.accesskit_node().is_selected(), Some(false));
        h.get_by_role_and_label(Role::Slider, "Hardness");
        tab.click();
        h.run();
        h.get_by_role_and_label(Role::Slider, "Position");
        assert!(
            h.query_by_role_and_label(Role::Slider, "Hardness")
                .is_none()
        );
        // The canvas's conditions follow the same selection: the bar shows selected.
        assert_eq!(
            h.get_by_role_and_label(Role::RadioButton, "Show the bar")
                .accesskit_node()
                .toggled(),
            Some(egui::accesskit::Toggled::True)
        );
        // The model's labels follow it as in a selector cell.
        h.state_mut().0.params[0].value = 1.0;
        h.run();
        h.get_by_role_and_label(Role::Tab, "Strings");
        assert!(set_params(&h).is_empty());
    }

    /// The device-data example's page (#424) with the device's values.
    fn device_data_harness(lang: Lang) -> egui_kittest::Harness<'static, (Card, Vec<Action>)> {
        use komponist_plugin_api::device_data::{Array, Snapshot};
        use komponist_plugin_api::native_layout::NativeLayout;
        use std::sync::Arc;

        let layout = Arc::new(
            NativeLayout::parse(include_bytes!(
                "../../../../../docs/device-extensions/device-data-example.json"
            ))
            .unwrap(),
        );
        let mut card = card();
        card.layout = model::native_card_layout(&layout, lang);
        card.data = Some(Snapshot {
            revision: 7,
            arrays: layout
                .device_data()
                .iter()
                .map(|array| Array {
                    editable: true,
                    values: vec![array.default; usize::from(array.len)],
                })
                .collect(),
        });
        card.native_layout = Some(layout);
        // No parameters behind the graphs' slots: the full lanes, no loop or release.
        card.params.clear();
        let mut h = komponist_ui::snapshot::builder(1.0)
            .with_size(egui::vec2(620.0, 300.0))
            .build_ui_state(
                move |ui, (card, out): &mut (Card, Vec<Action>)| {
                    komponist_ui::set_lang(ui.ctx(), lang);
                    let palette = TrackPalette::new(150);
                    let page = card.current_page().unwrap();
                    for cell in &page.cells {
                        let rect = cell_rect(cell).translate(ui.min_rect().min.to_vec2());
                        draw_test_cell(ui, out, card, &palette, cell, rect);
                    }
                },
                (card, Vec::new()),
            );
        h.run();
        h
    }

    #[test]
    fn an_action_menu_runs_the_chosen_action_of_the_selected_list() {
        use komponist_plugin_api::device_data::Edit;

        let mut results = egui_kittest::SnapshotResults::new();
        for (lang, name, choose, lane, entry, suffix) in [
            (Lang::De, "Vorlage", "Auswählen …", "Spur: B", "Dur", ""),
            (Lang::En, "Template", "Choose…", "Lane: B", "Major", "-en"),
        ] {
            let mut h = device_data_harness(lang);
            let menu = h.get_by_role_and_label(Role::ComboBox, name);
            assert_eq!(menu.value().as_deref(), Some(choose));
            h.snapshot_options(
                format!("device-action-menu-1x{suffix}"),
                &egui_kittest::SnapshotOptions::new(),
            );
            // The second lane's list: its menu shows the arpeggio template.
            h.get_by_role_and_label(Role::RadioButton, lane).click();
            h.run();
            h.get_by_role_and_label(Role::ComboBox, name).click();
            h.run();
            h.snapshot_options(
                format!("device-action-menu-open-1x{suffix}"),
                &egui_kittest::SnapshotOptions::new(),
            );
            h.get_by_role_and_label(Role::ListBoxOption, entry).click();
            h.run();
            let sent: Vec<_> = h
                .state()
                .1
                .iter()
                .filter_map(|action| match action {
                    Action::Plugin(PluginAction::EditDeviceData { request, label, .. }) => {
                        Some((request.revision, request.edit.clone(), label.clone()))
                    }
                    _ => None,
                })
                .collect();
            assert_eq!(
                sent,
                [(7, Edit::Action { id: 20 }, format!("{name}: {entry}"))]
            );
            results.extend_harness(&mut h);
        }
        results.unwrap();
    }

    /// The device-data edits the harness sent: revision, edit and undo label.
    fn device_edits(
        h: &egui_kittest::Harness<'_, (Card, Vec<Action>)>,
    ) -> Vec<(u64, komponist_plugin_api::device_data::Edit, String)> {
        h.state()
            .1
            .iter()
            .filter_map(|action| match action {
                Action::Plugin(PluginAction::EditDeviceData { request, label, .. }) => {
                    Some((request.revision, request.edit.clone(), label.clone()))
                }
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_step_stroke_and_a_graph_template_become_device_edits() {
        use egui::{Event, Modifiers, PointerButton, Pos2};
        use komponist_plugin_api::device_data::Edit;

        let mut h = device_data_harness(Lang::De);
        let mut columns: Vec<egui::Rect> = h
            .get_all_by_role(Role::Slider)
            .filter(|n| {
                n.accesskit_node()
                    .label()
                    .is_some_and(|l| l.starts_with("Schritt "))
            })
            .map(|n| n.rect())
            .collect();
        columns.sort_by(|a, b| a.left().total_cmp(&b.left()));
        assert_eq!(columns.len(), 16);
        // Lane A stacks 0 … 15: the centre of step `i` at the height of value `v`.
        let at = |i: usize, v: f32| {
            let c = columns[i];
            Pos2::new(c.center().x, c.bottom() - v * c.height() / 15.0)
        };
        let press = |h: &mut egui_kittest::Harness<'_, (Card, Vec<Action>)>,
                     pos: Pos2,
                     button: PointerButton,
                     pressed: bool| {
            h.event(Event::PointerMoved(pos));
            h.event(Event::PointerButton {
                pos,
                button,
                pressed,
                modifiers: Modifiers::NONE,
            });
            h.step();
        };
        press(&mut h, at(2, 4.0), PointerButton::Primary, true);
        h.event(Event::PointerMoved(at(5, 10.0)));
        h.step();
        press(&mut h, at(5, 10.0), PointerButton::Primary, false);
        h.run();
        assert_eq!(
            device_edits(&h),
            [(
                7,
                Edit::Write {
                    array: 0,
                    offset: 2,
                    values: vec![4, 6, 8, 10],
                },
                crate::undo_label::device_data(crate::undo_label::DataOp::Draw, "Spur A"),
            )]
        );
        // The device answers with the drawn values.
        {
            let data = h.state_mut().0.data.as_mut().unwrap();
            data.revision = 8;
            data.arrays[0].values[2..6].copy_from_slice(&[4, 6, 8, 10]);
        }
        h.state_mut().1.clear();
        h.run();
        // „Vorlage ▸ Zupfen“ in the graph's context menu: the action menu's action and label.
        for pressed in [true, false] {
            press(&mut h, at(8, 3.0), PointerButton::Secondary, pressed);
        }
        h.run_steps(8);
        h.get_by_role_and_label(Role::MenuItem, "Vorlage").click();
        h.run_steps(8);
        h.get_by_role_and_label(Role::MenuItem, "Zupfen").click();
        h.run_steps(8);
        assert_eq!(
            device_edits(&h),
            [(8, Edit::Action { id: 1 }, "Vorlage: Zupfen".to_owned())]
        );
    }

    #[test]
    fn an_action_menu_without_device_data_is_disabled() {
        let mut h = device_data_harness(Lang::De);
        h.state_mut().0.data = None;
        h.run();
        let menu = h.get_by_role_and_label(Role::ComboBox, "Vorlage");
        assert!(menu.accesskit_node().is_disabled());
    }

    #[test]
    fn a_native_pad_bank_selects_and_auditions_its_authored_notes() {
        use komponist_plugin_api::device_assets::Slot;
        use komponist_plugin_api::native_layout::{CAP_PAD_BANK, NativeLayout};
        use serde_json::json;
        use std::path::{Path, PathBuf};
        use std::sync::Arc;

        #[derive(Debug)]
        struct Dropped(PathBuf);

        impl egui::DroppedFile for Dropped {
            fn path(&self) -> &Path {
                &self.0
            }

            fn bytes(&self) -> Result<Vec<u8>, String> {
                panic!("dropping a pad file should pass only its path")
            }
        }

        let page = |index: u8, names, slot| {
            json!({"key": format!("pad-{index}"), "labels": names, "columns": 6, "cells": [
                {"widget": "pad_grid", "col": 0, "row": 0, "cols": 2, "rows": 1},
                {"widget": "graph", "col": 2, "row": 0, "cols": 4, "rows": 1, "graph": {
                    "kind": "waveform", "name": names, "asset_slot": slot,
                    "description": {"de": "Wellenform", "en": "Waveform"}
                }}
            ]})
        };
        let document = json!({
            "default_locale": "en", "locales": ["en", "de"],
            "required_capabilities": [CAP_PAD_BANK],
            "pad_bank": {"pads": [{"note": 36, "asset_slot": 7}, {"note": 43, "asset_slot": 12}]},
            "pages": [
                page(1, json!({"de": "Links", "en": "Left"}), 7),
                page(2, json!({"de": "Rechts", "en": "Right"}), 12),
            ]
        });
        let layout =
            Arc::new(NativeLayout::parse(&serde_json::to_vec(&document).unwrap()).unwrap());
        for (lang, first, second, empty) in [
            (Lang::De, "Links", "Rechts", "kein Sample"),
            (Lang::En, "Left", "Right", "no sample"),
        ] {
            let mut card = card();
            card.layout = model::native_card_layout(&layout, lang);
            card.native_layout = Some(Arc::clone(&layout));
            card.asset_names.insert(7, "Kick".into());
            card.asset_slots.push((
                Slot {
                    id: 12,
                    role: "sample".into(),
                    label: second.into(),
                    kind: AssetKind::AudioSample,
                    status: AssetStatus::Empty,
                },
                false,
            ));
            let device = card.device;
            let mut h = komponist_ui::snapshot::builder(1.0)
                .with_size(egui::vec2(440.0, 240.0))
                .build_ui_state(
                    move |ui, (card, out): &mut (Card, Vec<Action>)| {
                        komponist_ui::set_lang(ui.ctx(), lang);
                        card.page = pad_bank_page(ui.ctx(), card.device, card.pad_bank().unwrap());
                        let palette = TrackPalette::new(150);
                        let origin = ui.min_rect().min;
                        for cell in &card.current_page().unwrap().cells {
                            let rect = cell_rect(cell).translate(origin.to_vec2());
                            draw_test_cell(ui, out, card, &palette, cell, rect);
                        }
                    },
                    (card, Vec::new()),
                );
            h.run();
            h.get_by_role_and_label(Role::Button, "Pad Kick");
            h.get_by_role_and_label(Role::Group, &format!("{first} · Kick"));
            let button = format!("Pad {second}");
            h.get_by_role_and_label(Role::Button, &button).click();
            h.run();
            assert_eq!(h.state().0.page, 1);
            h.get_by_role_and_label(Role::Group, &format!("{second} · {empty}"));
            assert!(matches!(
                h.state().1.as_slice(),
                [Action::Plugin(PluginAction::AuditionNote { device: id, key: 43 })] if *id == device
            ));

            let target = h
                .get_by_role_and_label(Role::Button, &button)
                .rect()
                .center();
            h.state_mut().1.clear();
            h.hover_at(target);
            h.step();
            let path = PathBuf::from("Snare.wav");
            h.input_mut()
                .dropped_files
                .push(Arc::new(Dropped(path.clone())));
            h.run();
            assert!(matches!(
                h.state().1.as_slice(),
                [Action::Plugin(PluginAction::SetPluginAsset { device: id, slot: 12, path: Some(file) })]
                    if *id == device && file == &path
            ));
        }
    }

    #[test]
    fn authored_gain_reduction_meters_use_independent_accessible_holds() {
        use crate::meters::DeviceLevels;
        use komponist_plugin_api::native_layout::NativeLayout;
        use std::sync::Arc;

        let layout = Arc::new(
            NativeLayout::parse(
                br#"{
            "default_locale":"en","locales":["en"],
            "pages":[{"key":"main","labels":{"en":"Main"},"columns":2,"cells":[
                {"widget":"meter_gr","row":0,"col":0,"rows":3,"cols":1,"reduction_tap":"first"},
                {"widget":"meter_gr","row":0,"col":1,"rows":3,"cols":1,"reduction_tap":"second"}
            ]}]
        }"#,
            )
            .unwrap(),
        );
        for lang in [Lang::De, Lang::En] {
            let mut card = card();
            card.layout = model::native_card_layout(&layout, lang);
            card.native_layout = Some(Arc::clone(&layout));
            card.native_meter_levels = [
                (
                    0,
                    DeviceLevels {
                        bars: [0.0, 0.25, 0.0],
                        reduction_db: 6.0,
                    },
                ),
                (
                    1,
                    DeviceLevels {
                        bars: [0.0, 0.50, 0.0],
                        reduction_db: 12.0,
                    },
                ),
            ]
            .into();
            let mut h = komponist_ui::snapshot::builder(1.0)
                .with_size(egui::vec2(260.0, 240.0))
                .build_ui_state(
                    move |ui, (card, out): &mut (Card, Vec<Action>)| {
                        komponist_ui::set_lang(ui.ctx(), lang);
                        let palette = TrackPalette::new(150);
                        for cell in &card.current_page().unwrap().cells {
                            let rect = cell_rect(cell).translate(ui.min_rect().min.to_vec2());
                            draw_test_cell(ui, out, card, &palette, cell, rect);
                        }
                    },
                    (card, Vec::new()),
                );
            h.run();
            let first = lang.ui_meter_gr_value("−6.0");
            let second = lang.ui_meter_gr_value("−12.0");
            {
                let mut nodes = h.get_all_by_role_and_label(Role::Meter, lang.ui_meter_gr_name());
                let first_node = nodes.next().unwrap();
                let second_node = nodes.next().unwrap();
                assert!(nodes.next().is_none());
                assert_eq!(first_node.accesskit_node().value(), Some(first));
                assert_eq!(second_node.accesskit_node().value(), Some(second.clone()));
                assert_eq!(
                    first_node.accesskit_node().description().as_deref(),
                    Some(lang.ui_meter_gr_hint())
                );
                first_node.click_accesskit();
            }
            h.state_mut().0.native_meter_levels.clear();
            h.run();
            h.run();
            let mut nodes = h.get_all_by_role_and_label(Role::Meter, lang.ui_meter_gr_name());
            assert_eq!(
                nodes.next().unwrap().accesskit_node().value(),
                Some(lang.ui_meter_gr_value("0.0"))
            );
            assert_eq!(nodes.next().unwrap().accesskit_node().value(), Some(second));
            assert!(h.state().1.is_empty());
        }
    }

    #[test]
    fn a_click_sends_the_parameter_to_the_device() {
        let mut h = harness();
        h.get_by_role_and_label(Role::RadioButton, "Typ: Gl.")
            .click();
        h.run();
        assert_eq!(set_params(&h), vec![(2, 2.0)]);
        h.get_by_role_and_label(Role::Button, "Loop").click();
        h.run();
        assert_eq!(set_params(&h).last(), Some(&(3, 1.0)));
    }

    #[test]
    fn number_entry_uses_the_displayed_units() {
        let layout = komponist_plugin_api::native_layout::NativeLayout::parse(
            br#"{
            "default_locale":"en","locales":["en"],
            "pages":[{"key":"main","labels":{"en":"Main"},"columns":4,"cells":[
                {"widget":"number","row":0,"col":0,"rows":1,"cols":1,"half":"top","param_id":1}
            ]}]
        }"#,
        )
        .unwrap();
        let layout = std::sync::Arc::new(layout);
        for (display, input, expected) in [
            ("50 %", "25", 0.25),
            ("50%", "75%", 0.75),
            ("0.500", "0.25", 0.25),
        ] {
            let mut h = harness();
            let card = &mut h.state_mut().0;
            card.native_layout = Some(layout.clone());
            let p = &mut card.params[0];
            p.info.kind = ParamKind::lin(0.0, 1.0);
            p.info.unit = Unit::Percent;
            p.value = 0.5;
            p.text = display.into();
            h.run();
            h.get_by_role_and_label(Role::SpinButton, "Stimmen").click();
            h.run();
            h.key_press(egui::Key::Enter);
            h.run();
            h.event(egui::Event::Text(input.into()));
            h.run();
            h.key_press(egui::Key::Enter);
            h.run();
            assert_eq!(set_params(&h), vec![(1, expected)], "{display}");
        }
    }

    /// A card with an EQ graph of two bands (band 2 off) and an envelope graph.
    fn graph_card() -> Card {
        let mut card = card();
        let mut params = Vec::new();
        let mut eq = GraphBinding::new(GraphConfig::Eq { bands: 2 }).titled("");
        for n in 1..=2u32 {
            let base = 100 + n * 10;
            let on = if n == 1 { 1.0 } else { 0.0 };
            params.push(param(base, "an", ParamKind::Bool, 1.0, on));
            params.push(param(
                base + 1,
                "Frequenz",
                ParamKind::scaled(20.0, 20000.0, Scale::Log),
                1000.0,
                1000.0,
            ));
            params.push(param(
                base + 2,
                "Gain",
                ParamKind::lin(-24.0, 24.0),
                0.0,
                0.0,
            ));
            params.push(param(
                base + 3,
                "Q",
                ParamKind::scaled(0.1, 18.0, Scale::Log),
                1.0,
                1.0,
            ));
            params.push(param(
                base + 4,
                "Typ",
                ParamKind::Enum(vec![
                    "LC".into(),
                    "LS".into(),
                    "Gl.".into(),
                    "HS".into(),
                    "HC".into(),
                ]),
                2.0,
                2.0,
            ));
            for (what, w) in [("on", 0), ("freq", 1), ("gain", 2), ("q", 3), ("type", 4)] {
                eq = eq.bind(format!("b{n}_{what}"), format!("p{}", base + w));
            }
        }
        let mut env = GraphBinding::new(GraphConfig::Envelope).titled("Op {env_op} · Amplitude");
        for (i, (slot, name, max)) in [
            ("attack", "Attack", 10.0),
            ("decay", "Decay", 10.0),
            ("release", "Release", 20.0),
        ]
        .into_iter()
        .enumerate()
        {
            let wire = 200 + i as u32;
            params.push(param(
                wire,
                name,
                ParamKind::scaled(0.001, max, Scale::Log),
                0.1,
                0.1,
            ));
            env = env.bind(slot, format!("p{wire}"));
        }
        params.push(param(210, "Sustain", ParamKind::lin(0.0, 1.0), 0.5, 0.5));
        env = env.bind("sustain", "p210");
        card.params = params;
        card.layout = DeviceLayout::single(Page {
            name: String::new(),
            cols: 7,
            cells: vec![
                Cell::graph(0, 0, 4, 2, eq.selecting("band")),
                Cell::graph(0, 2, 4, 1, env),
            ],
            dividers: Vec::new(),
        });
        card
    }

    fn graph_harness(card: Card) -> egui_kittest::Harness<'static, (Card, Vec<Action>)> {
        graph_harness_sized(card, egui::vec2(460.0, 280.0))
    }

    fn graph_harness_sized(
        card: Card,
        size: egui::Vec2,
    ) -> egui_kittest::Harness<'static, (Card, Vec<Action>)> {
        localized_graph_harness(card, size, Lang::De)
    }

    fn localized_graph_harness(
        card: Card,
        size: egui::Vec2,
        lang: Lang,
    ) -> egui_kittest::Harness<'static, (Card, Vec<Action>)> {
        let mut h = komponist_ui::snapshot::builder(1.0)
            .with_size(size)
            // Two clicks must fall within egui's double-click time.
            .with_step_dt(1.0 / 60.0)
            .build_ui_state(
                move |ui, (card, out): &mut (Card, Vec<Action>)| {
                    komponist_ui::set_lang(ui.ctx(), lang);
                    let palette = TrackPalette::new(150);
                    let page = card.current_page().unwrap().clone();
                    let origin = ui.min_rect().min;
                    // The device body's ground.
                    px::fill(
                        ui.painter(),
                        Rect::from_min_size(origin, ui.available_size()),
                        0.0,
                        color32(color::SURFACE_2),
                    );
                    for cell in &page.cells {
                        let rect = cell_rect(cell).translate(origin.to_vec2());
                        draw_test_cell(ui, out, card, &palette, cell, rect);
                    }
                },
                (card, Vec::new()),
            );
        h.run();
        h
    }

    #[test]
    fn an_authored_xy_panel_keeps_physical_axes_and_normalized_actions() {
        use komponist_plugin_api::native_layout::NativeLayout;
        use komponist_plugin_api::params::ParamInfo as WireInfo;
        use serde_json::json;
        use std::sync::Arc;

        let label =
            |get: fn(Lang) -> &'static str| json!({"de": get(Lang::De), "en": get(Lang::En)});
        let native = Arc::new(NativeLayout::parse(&serde_json::to_vec(&json!({
            "default_locale": "en", "locales": ["en", "de"],
            "required_capabilities": ["parameter-display"],
            "parameter_display": {
                "42": {"min": 1, "max": 2000, "default": 375, "scale": "logarithmic", "unit": "milliseconds"},
                "43": {"min": 0, "max": 0.95, "default": 0.42, "scale": "linear", "unit": "percent"}
            },
            "pages": [{"key": "main", "labels": {"en": "Main"}, "columns": 4, "cells": [
                {"widget": "graph", "col": 0, "row": 0, "cols": 2, "rows": 2, "graph": {
                    "kind": "xy", "hide_title": true, "name": label(Lang::ui_graph_xy),
                    "description": label(Lang::param_feedback), "slots": {"x": 42, "y": 43}
                }},
                {"widget": "knob", "col": 2, "row": 0, "cols": 1, "rows": 1,
                 "param_id": 42, "labels": label(Lang::param_time)},
                {"widget": "knob", "col": 3, "row": 0, "cols": 1, "rows": 1,
                 "param_id": 43, "labels": label(Lang::param_feedback)}
            ]}]
        })).unwrap()).unwrap());

        for lang in Lang::ALL {
            let mut authored = card();
            authored.layout = model::native_card_layout(&native, lang);
            authored.native_layout = Some(Arc::clone(&native));
            let wires = [42, 43].map(|id| WireInfo {
                id,
                name: "Wire label".into(),
                module: String::new(),
                min: 0.0,
                max: 1.0,
                default: if id == 42 {
                    375.0_f64.ln() / 2000.0_f64.ln()
                } else {
                    0.42 / 0.95
                },
                step_count: 0,
                flags: komponist_plugin_api::params::param_flags::AUTOMATABLE,
            });
            native.validate_params(&wires).unwrap();
            authored.params = wires
                .iter()
                .map(|wire| model::native_param(lang, &native, wire, None))
                .collect();
            let time = &authored.params[0];
            assert_eq!(time.info.id, ParamId::plugin(42));
            assert!((time.info.to_plain(0.5) - 2000.0_f64.sqrt()).abs() < 1e-9);
            assert_eq!(time.text_at(time.value), "375 ms");
            assert_eq!(
                authored.params[1].text,
                format!("42{}", lang.value_percent())
            );

            let mut harness = localized_graph_harness(authored, egui::vec2(310.0, 240.0), lang);
            let axis = format!("{} {}", lang.ui_graph_xy(), lang.param_time());
            harness.get_by_role_and_label(Role::Group, lang.ui_graph_xy());
            let slider = harness.get_by_role_and_label(Role::Slider, &axis);
            assert_eq!(slider.value().as_deref(), Some("375 ms"));
            slider.increment_accesskit();
            harness.run();
            assert!(!set_params(&harness).is_empty());
        }
    }

    #[test]
    fn a_graph_cell_draws_its_configuration_and_names_every_handle() {
        let h = graph_harness(graph_card());
        h.check_accessibility();
        h.get_by_role_and_label(Role::Group, "Parametrischer EQ");
        h.get_by_role_and_label(Role::Slider, "Band 1 Frequenz");
        h.get_by_role_and_label(Role::Slider, "Band 1 Gain");
        // Band 2 is off: no handle. The envelope resolved `{env_op}` into its title.
        assert!(
            h.query_by_role_and_label(Role::Slider, "Band 2 Frequenz")
                .is_none()
        );
        h.get_by_role_and_label(Role::Group, "Op 1 · Amplitude");
        h.get_by_role_and_label(Role::Slider, "Decay Zeit");
    }

    #[test]
    fn a_graph_sends_plain_values_and_the_selected_band_sets_the_context() {
        let mut h = graph_harness(graph_card());
        h.get_by_role_and_label(Role::Slider, "Band 1 Frequenz")
            .increment_accesskit();
        h.run();
        let freq = h
            .state()
            .1
            .iter()
            .find_map(|a| match a {
                Action::Plugin(PluginAction::SetParam { id: 111, value, .. }) => Some(*value),
                _ => None,
            })
            .expect("frequency of band 1 set");
        assert!(freq > 1000.0 && freq <= 20000.0, "{freq}");
        // The envelope's attack is edited in normalised space and sent as seconds.
        h.state_mut().1.clear();
        h.get_by_role_and_label(Role::Slider, "Attack Zeit")
            .increment_accesskit();
        h.run();
        let attack = h
            .state()
            .1
            .iter()
            .find_map(|a| match a {
                Action::Plugin(PluginAction::SetParam { id: 200, value, .. }) => Some(*value),
                _ => None,
            })
            .expect("attack set");
        assert!(attack > 0.1 && attack < 10.0, "{attack}");
    }

    #[test]
    fn dragging_a_graph_handle_is_bracketed_into_one_gesture() {
        let mut h = graph_harness(graph_card());
        let handle = h
            .get_by_role_and_label(Role::Slider, "Band 1 Frequenz")
            .rect()
            .center();
        h.hover_at(handle);
        h.step();
        for pressed in [true, false] {
            if !pressed {
                for i in 1..=6 {
                    h.hover_at(handle + egui::vec2(6.0 * i as f32, 0.0));
                    h.step();
                }
            }
            h.event(egui::Event::PointerButton {
                pos: if pressed {
                    handle
                } else {
                    handle + egui::vec2(36.0, 0.0)
                },
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            });
            h.step();
        }
        h.run_steps(3);
        let actions = &h.state().1;
        let begins = actions
            .iter()
            .filter(|a| matches!(a, Action::Plugin(PluginAction::BeginParamGesture { .. })))
            .count();
        let ends = actions
            .iter()
            .filter(|a| matches!(a, Action::Edit(EditAction::EndGesture)))
            .count();
        let sets = actions
            .iter()
            .filter(|a| matches!(a, Action::Plugin(PluginAction::SetParam { .. })))
            .count();
        assert!(sets >= 2, "the handle moved: {actions:?}");
        assert_eq!((begins, ends), (1, 1), "{actions:?}");
        let first = actions
            .iter()
            .position(|a| matches!(a, Action::Plugin(PluginAction::BeginParamGesture { .. })))
            .unwrap();
        let first_set = actions
            .iter()
            .position(|a| matches!(a, Action::Plugin(PluginAction::SetParam { .. })))
            .unwrap();
        assert!(
            first < first_set,
            "the gesture opens before the first value"
        );
    }

    #[test]
    fn a_double_click_on_the_eq_turns_on_the_next_band() {
        let mut h = graph_harness(graph_card());
        let area = h
            .get_by_role_and_label(Role::Group, "Parametrischer EQ")
            .rect();
        let spot = area.center() + egui::vec2(0.0, 30.0);
        for _ in 0..30 {
            h.step();
        }
        h.event(egui::Event::PointerMoved(spot));
        for _ in 0..2 {
            for pressed in [true, false] {
                h.event(egui::Event::PointerButton {
                    pos: spot,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                });
                h.step();
            }
        }
        h.run();
        let set: Vec<(u32, f64)> = h
            .state()
            .1
            .iter()
            .filter_map(|a| match a {
                Action::Plugin(PluginAction::SetParam { id, value, .. }) => Some((*id, *value)),
                _ => None,
            })
            .collect();
        // Band 2 (wires 120 … 124): on, at the clicked frequency and below 0 dB.
        assert!(set.contains(&(120, 1.0)), "{set:?}");
        let freq = set.iter().find(|(id, _)| *id == 121).expect("frequency").1;
        assert!(freq > 20.0 && freq < 20000.0);
        let gain = set.iter().find(|(id, _)| *id == 122).expect("gain").1;
        assert!(gain < 0.0, "{gain}");
    }

    #[test]
    fn a_template_cell_follows_the_context_a_view_sets() {
        let mut card = card();
        card.layout = DeviceLayout::single(Page {
            name: String::new(),
            cols: 4,
            cells: vec![Cell::span(
                0,
                0,
                1,
                1,
                WidgetKind::Knob,
                CellParam::Template("p{sel}".into()),
            )],
            dividers: Vec::new(),
        });
        let mut h = graph_harness(card);
        // The default selection is 1: parameter p1 („Stimmen“).
        h.get_by_role_and_label(Role::Slider, "Stimmen");
        h.state_mut().1.clear();
        assert!(set_context(&h.ctx, DeviceId(7), SEL, 5));
        h.run();
        h.get_by_role_and_label(Role::Slider, "Level");
    }

    /// A card whose body holds one graph of every configuration, each bound to parameters of the
    /// ranges `devices.json` gives them.
    fn all_graphs_card(bypass: bool) -> Card {
        let mut card = card();
        card.bypass = bypass;
        let mut params = Vec::new();
        let mut wire = 300u32;
        let mut add = |name: &str, kind: ParamKind, default: f64, value: f64| {
            wire += 1;
            params.push(param(wire, name, kind, default, value));
            format!("p{wire}")
        };
        let log = |min, max| ParamKind::scaled(min, max, Scale::Log);
        let filter = GraphBinding::new(GraphConfig::Filter)
            .titled("Filter · TP 24")
            .bind("cutoff", add("Cutoff", log(20.0, 20000.0), 900.0, 900.0))
            .bind(
                "resonance",
                add("Resonanz", ParamKind::lin(0.0, 1.0), 0.45, 0.45),
            )
            .bind(
                "type",
                add(
                    "Typ",
                    ParamKind::Enum(vec![
                        "Aus".into(),
                        "TP".into(),
                        "BP".into(),
                        "HP".into(),
                        "Notch".into(),
                    ]),
                    1.0,
                    1.0,
                ),
            )
            .bind(
                "slope",
                add(
                    "Flanke",
                    ParamKind::Enum(vec!["12 dB".into(), "24 dB".into()]),
                    1.0,
                    1.0,
                ),
            );
        let transfer = GraphBinding::new(GraphConfig::Transfer)
            .bind(
                "threshold",
                add("Threshold", ParamKind::lin(-60.0, 0.0), -18.0, -18.0),
            )
            .bind("ratio", add("Ratio", log(1.0, 20.0), 4.0, 4.0))
            .bind(
                "knee",
                add(
                    "Knie",
                    ParamKind::Enum(vec!["hart".into(), "weich".into()]),
                    1.0,
                    1.0,
                ),
            );
        let waveform = GraphBinding::new(GraphConfig::Waveform)
            .titled("Kick · kick_dry_04.wav")
            .bind("start", add("Start", ParamKind::lin(0.0, 500.0), 0.0, 20.0))
            .bind("end", add("Ende", ParamKind::lin(0.0, 500.0), 450.0, 450.0));
        let xy = GraphBinding::new(GraphConfig::Xy)
            .bind("x", add("Zeit", log(1.0, 2000.0), 375.0, 375.0))
            .bind("y", add("Feedback", ParamKind::lin(0.0, 1.1), 0.42, 0.42));
        let lfo = GraphBinding::new(GraphConfig::Lfo { points: 2 })
            .titled("LFO 1 · Form")
            .bind("x1", add("X1", ParamKind::lin(0.0, 1.0), 0.0, 0.3))
            .bind("y1", add("Y1", ParamKind::lin(-1.0, 1.0), 0.0, 0.8))
            .bind("x2", add("X2", ParamKind::lin(0.0, 1.0), 0.0, 0.7))
            .bind("y2", add("Y2", ParamKind::lin(-1.0, 1.0), 0.0, -0.5));
        card.params = params;
        card.layout = DeviceLayout::single(Page {
            name: String::new(),
            cols: 12,
            cells: vec![
                Cell::graph(0, 0, 4, 1, filter),
                Cell::graph(4, 0, 2, 1, transfer),
                Cell::graph(6, 0, 4, 1, waveform),
                Cell::graph(0, 1, 2, 1, xy),
                Cell::graph(2, 1, 4, 1, lfo),
            ],
            dividers: Vec::new(),
        });
        card
    }

    #[test]
    fn every_graph_configuration_draws_from_its_parameters() {
        let h = graph_harness_sized(all_graphs_card(false), egui::vec2(780.0, 160.0));
        h.check_accessibility();
        for name in [
            "Filter · TP 24",
            "Kennlinie",
            "Kick · kick_dry_04.wav",
            "XY-Feld",
            "LFO 1 · Form",
        ] {
            h.get_by_role_and_label(Role::Group, name);
        }
        h.get_by_role_and_label(Role::Slider, "Filter Cutoff");
        h.get_by_role_and_label(Role::Slider, "Filter Resonanz");
        h.get_by_role_and_label(Role::Slider, "Knie Threshold");
        h.get_by_role_and_label(Role::Slider, "Knie Ratio");
        h.get_by_role_and_label(Role::Slider, "Sample-Start Position");
        h.get_by_role_and_label(Role::Slider, "Sample-Ende Position");
        h.get_by_role_and_label(Role::Slider, "XY-Feld Zeit");
        h.get_by_role_and_label(Role::Slider, "XY-Feld Feedback");
        h.get_by_role_and_label(Role::Slider, "Punkt 2 Phase");
        h.get_by_role_and_label(Role::Slider, "Punkt 2 Wert");
    }

    fn authored_asset_waveform_card(fractional: bool) -> Card {
        use komponist_plugin_api::device_assets::{AssetKind, AssetStatus, Slot};
        use komponist_plugin_api::native_layout::{CAP_SOURCE_FRACTION_TRIM, NativeLayout};
        use std::sync::Arc;

        let mut layout: serde_json::Value = serde_json::from_slice(
            br#"{
            "default_locale":"de","locales":["de","en"],
            "pages":[{"key":"sample","labels":{"de":"Sample"},"columns":4,"cells":[
              {"widget":"graph","row":0,"col":0,"rows":2,"cols":4,"graph":{
                "kind":"waveform","name":{"de":"Sample-Quelle","en":"Sample source"},
                "description":{"de":"Verkn\u00fcpfte Audiodatei.","en":"Linked audio file."},
                "asset_slot":5,"slots":{"end":42}
              }}
            ]}]
        }"#,
        )
        .unwrap();
        if fractional {
            layout["pages"][0]["cells"][0]["graph"]["trim_unit"] = "source_fraction".into();
            layout["required_capabilities"] = serde_json::json!([CAP_SOURCE_FRACTION_TRIM]);
        }
        let layout = Arc::new(NativeLayout::parse(&serde_json::to_vec(&layout).unwrap()).unwrap());
        let mut card = card();
        card.layout = model::native_card_layout(&layout, Lang::De);
        card.native_layout = Some(layout);
        let max = if fractional { 1.0 } else { 500.0 };
        let mut end = param(42, "Ende", ParamKind::lin(0.0, max), max, max);
        end.info.id = ParamId::plugin(42);
        card.params = vec![end];
        card.asset_slots = vec![(
            Slot {
                id: 5,
                role: "sample".into(),
                label: "Sample".into(),
                kind: AssetKind::AudioSample,
                status: AssetStatus::Ready,
            },
            true,
        )];
        card
    }

    #[test]
    fn authored_slice_controls_name_the_notes_and_request_transient_detection() {
        use komponist_plugin_api::native_layout::{CAP_SOURCE_FRACTION_TRIM, NativeLayout};
        use komponist_plugin_api::waveform_markers::{Edit, Request, SliceOptions, Snapshot};
        use serde_json::json;
        use std::sync::Arc;

        let native = json!({
            "default_locale":"de", "locales":["de"],
            "required_capabilities": [CAP_SOURCE_FRACTION_TRIM],
            "pages": [{"key":"sample", "labels":{"de":"Sample"}, "columns": 14, "cells": [
                {"widget":"graph", "row":0, "col":0, "rows":2, "cols":10, "graph":{
                    "kind":"waveform", "name":{"de":"Wellenform"}, "description":{"de":"Sample"},
                    "asset_slot":5, "slots":{"start":41, "end":42}, "audition_note":43,
                    "trim_unit":"source_fraction", "waveform_toolbar":true, "waveform_markers":true,
                    "waveform_slice_controls":[44,45,46],
                }},
                {"widget":"number","row":2,"col":0,"rows":1,"cols":1,"half":"top","param_id":41},
                {"widget":"number","row":2,"col":2,"rows":1,"cols":2,"half":"top","param_id":45},
                {"widget":"number","row":2,"col":4,"rows":1,"cols":2,"half":"top","param_id":46},
                {"widget":"toggle_button","row":0,"col":10,"rows":1,"cols":2,"half":"bottom","param_id":44},
            ]}]
        });
        let layout = Arc::new(NativeLayout::parse(&serde_json::to_vec(&native).unwrap()).unwrap());
        let mut card = authored_asset_waveform_card(true);
        card.layout = model::native_card_layout(&layout, Lang::De);
        card.native_layout = Some(layout);
        for (id, name, value) in [
            (41, "Anfang", 0.0_f64),
            (43, "Grundton", 60.0),
            (44, "Sampler-Richtung", 0.0),
            (45, "Sampler-Fade 1", 0.0),
            (46, "Sampler-Fade 2", 0.0),
        ] {
            let mut p = param(id, name, ParamKind::lin(0.0, value.max(1.0)), 0.0, value);
            p.info.id = ParamId::plugin(id);
            card.params.push(p);
        }
        card.asset_waveforms.insert(
            5,
            asset_waveform::Waveform {
                duration: 1.0,
                file: komponist_audiofile::FileId {
                    path: "source.wav".into(),
                    len: 0,
                    mtime_ns: None,
                },
                peaks: None,
            },
        );
        card.graph_signals.insert(
            (0, 0),
            model::GraphSignals {
                markers: Some(Snapshot {
                    revision: 7,
                    editable: true,
                    positions: vec![0.25, 0.5],
                    slice_options: Some(vec![SliceOptions::default(); 3]),
                    default_options: Some(SliceOptions {
                        reverse: Some(false),
                        fade_in_ms: Some(25.0),
                        fade_out_ms: Some(125.0),
                        ..Default::default()
                    }),
                    preparation: None,
                }),
                ..Default::default()
            },
        );

        let mut harness = graph_harness_sized(card, egui::vec2(900.0, 240.0));
        let lang = Lang::De;
        let marker = format!(
            "{} {}",
            komponist_model::format::note_name(61),
            lang.ui_graph_position()
        );
        harness.get_by_role_and_label(Role::Slider, marker.as_str());
        harness.get_by_role_and_label(Role::Button, lang.devices_sampler_fit());
        harness
            .get_by_role_and_label(Role::Button, lang.devices_sampler_detect())
            .click();
        harness.run();
        let requests = harness
            .state()
            .1
            .iter()
            .filter_map(|action| match action {
                Action::Plugin(PluginAction::EditWaveformMarkers { slot, request, .. }) => {
                    Some((*slot, *request))
                }
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(
            requests,
            [(
                5,
                Request {
                    revision: 7,
                    operation: Edit::DetectSlices
                }
            )]
        );
    }

    #[test]
    fn pressing_an_authored_waveform_uses_its_midi_note_binding() {
        let mut card = authored_asset_waveform_card(false);
        let layout = std::sync::Arc::get_mut(card.native_layout.as_mut().unwrap()).unwrap();
        layout.pages[0].cells[0]
            .graph
            .as_mut()
            .unwrap()
            .audition_note = Some(43);
        card.params.push(param(
            43,
            "Grundton",
            ParamKind::Int { min: 0, max: 127 },
            60.0,
            64.0,
        ));
        card.asset_waveforms.insert(
            5,
            asset_waveform::Waveform {
                duration: 0.25,
                file: komponist_audiofile::FileId {
                    path: "source.wav".into(),
                    len: 0,
                    mtime_ns: None,
                },
                peaks: None,
            },
        );
        let mut h = graph_harness(card);
        let pos = h
            .get_by_role_and_label(Role::Group, "Sample-Quelle")
            .rect()
            .center();
        h.hover_at(pos);
        h.step();
        h.event(egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        });
        h.run();
        assert!(h.state().1.iter().any(|action| matches!(
            action,
            Action::Plugin(PluginAction::PreviewWaveform {
                slot: 5,
                key: 64,
                slice_time: None,
                ..
            })
        )));
    }

    #[test]
    fn an_authored_waveform_names_only_visible_markers() {
        let mut card = authored_asset_waveform_card(false);
        card.asset_waveforms.insert(
            5,
            asset_waveform::Waveform {
                duration: 0.25,
                file: komponist_audiofile::FileId {
                    path: "source.wav".into(),
                    len: 0,
                    mtime_ns: None,
                },
                peaks: None,
            },
        );
        card.graph_signals.insert(
            (0, 0),
            model::GraphSignals {
                markers: Some(komponist_plugin_api::waveform_markers::Snapshot {
                    revision: 4,
                    editable: true,
                    positions: vec![0.125, 0.5],
                    slice_options: None,
                    default_options: None,
                    preparation: None,
                }),
                ..Default::default()
            },
        );
        let mut h = graph_harness(card);
        h.get_by_role_and_label(Role::Slider, "Schnitt 1 Position")
            .decrement_accesskit();
        h.run();
        assert!(
            h.query_by_role_and_label(Role::Slider, "Schnitt 2 Position")
                .is_none()
        );
        assert!(h.state().1.iter().any(|action| matches!(
            action,
            Action::Plugin(PluginAction::EditWaveformMarkers {
                slot: 5,
                request: komponist_plugin_api::waveform_markers::Request {
                    revision: 4,
                    operation: komponist_plugin_api::waveform_markers::Edit::Move { index: 0, seconds },
                },
                ..
            }) if *seconds > 0.0 && *seconds < 0.125
        )));
    }

    #[test]
    fn asset_waveform_reads_its_link_and_edits_the_plugin_range() {
        use super::super::viewport::Viewport;
        use komponist_model::plugin_assets::AssetLink;
        use komponist_model::{Device, DeviceRole, PluginFormat, PluginRef};
        use komponist_plugin_api::device_assets::AssetKind;
        use std::path::Path;
        use std::time::{Duration, Instant};

        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("source.wav");
        let mut wav = hound::WavWriter::create(
            &path,
            hound::WavSpec {
                channels: 2,
                sample_rate: 8_000,
                bits_per_sample: 16,
                sample_format: hound::SampleFormat::Int,
            },
        )
        .unwrap();
        for i in 0..2_000 {
            wav.write_sample(0_i16).unwrap();
            wav.write_sample(if i < 1_000 { 24_000_i16 } else { 0 })
                .unwrap();
        }
        wav.finalize().unwrap();
        let mut card = authored_asset_waveform_card(false);
        card.asset_slots[0].0.kind = AssetKind::File;
        let mut device = Device {
            id: card.device,
            role: DeviceRole::Instrument,
            plugin: PluginRef {
                format: PluginFormat::Clap,
                id: "example.test.waveform".into(),
                name: "Example waveform".into(),
                vendor: String::new(),
                version: String::new(),
                module: Box::default(),
            },
            bypass: false,
            // Simulate a moved project with a stale absolute path.
            asset_links: [(
                5,
                AssetLink {
                    abs: folder.path().join("old").join("source.wav"),
                    rel: Path::new("source.wav").to_owned(),
                    display_name: None,
                },
            )]
            .into(),
            state: None,
            parameter_bases: Default::default(),
            sidechain: None,
            preset: None,
        };
        let egui = egui::Context::default();
        let mut cache = super::super::asset_waveform::Cache::default();
        let dir = Some(folder.path());
        assert!(cache.for_card(&egui, &card, &device, dir).is_empty());
        card.asset_slots[0].0.kind = AssetKind::AudioSample;
        let deadline = Instant::now() + Duration::from_secs(5);
        card.asset_waveforms = loop {
            let sources = cache.for_card(&egui, &card, &device, dir);
            if sources.get(&5).is_some_and(|source| source.peaks.is_some()) {
                break sources;
            }
            assert!(Instant::now() < deadline, "waveform peak worker timed out");
            std::thread::sleep(Duration::from_millis(5));
        };
        let source = &card.asset_waveforms[&5];
        assert_eq!(source.duration, 0.25);
        let amplitudes = source.amplitudes(&Viewport::fit(0.25), 100);
        assert!(amplitudes[..40].iter().all(|&peak| peak > 0.7));
        assert!(amplitudes[60..].iter().all(|&peak| peak == 0.0));
        let silent = Viewport {
            start: 0.15,
            end: 0.25,
        };
        assert!(
            source
                .amplitudes(&silent, 100)
                .iter()
                .all(|&peak| peak == 0.0)
        );

        let mut h = graph_harness(card);
        h.get_by_role_and_label(Role::Group, "Sample-Quelle");
        h.get_by_role_and_label(Role::Slider, "Sample-Ende Position")
            .decrement_accesskit();
        h.run();
        let (_, end) = set_params(&h)
            .into_iter()
            .find(|(id, _)| *id == 42)
            .unwrap();
        assert!((0.0..250.0).contains(&end), "{end}");

        device.asset_links.clear();
        assert!(cache.for_card(&egui, &h.state().0, &device, dir).is_empty());
    }

    #[test]
    fn fractional_waveform_trim_sends_the_same_fraction_for_different_durations() {
        for duration in [0.25, 2.5] {
            let mut card = authored_asset_waveform_card(true);
            card.asset_waveforms.insert(
                5,
                asset_waveform::Waveform {
                    duration,
                    file: komponist_audiofile::FileId {
                        path: "source.wav".into(),
                        len: 0,
                        mtime_ns: None,
                    },
                    peaks: None,
                },
            );
            let mut h = graph_harness(card);
            h.get_by_role_and_label(Role::Slider, "Sample-Ende Position")
                .decrement_accesskit();
            h.run();
            let (_, end) = set_params(&h)
                .into_iter()
                .find(|(id, _)| *id == 42)
                .unwrap();
            assert!((end - 0.99).abs() < 1e-6, "{duration}s: {end}");
        }
    }

    #[test]
    fn clap_values_and_displayed_values_convert_both_ways() {
        use komponist_plugin_api::native_layout::{CAP_PARAMETER_DISPLAY, NativeLayout};
        use komponist_plugin_api::params::ParamInfo as WireInfo;
        use serde_json::json;
        use std::sync::Arc;

        // A level shown from −60 to +6 dB, a frequency on a log scale and a stepped count, each
        // with CLAP values from 0 to 1 or step indices.
        let native = json!({
            "default_locale": "de", "locales": ["de"],
            "required_capabilities": [CAP_PARAMETER_DISPLAY],
            "parameter_display": {
                "1": {"min": -60, "max": 6, "default": 0, "scale": "linear", "unit": "decibels"},
                "2": {"min": 20, "max": 20000, "default": 1000, "scale": "logarithmic",
                      "unit": "hertz"},
                "3": {"min": 1, "max": 9, "default": 1, "scale": "linear", "unit": "none",
                      "steps": 4}
            },
            "pages": [{"key": "main", "labels": {"de": "Main"}, "columns": 4, "cells": [
                {"widget": "knob", "row": 0, "col": 0, "rows": 1, "cols": 1, "param_id": 1},
                {"widget": "knob", "row": 0, "col": 1, "rows": 1, "cols": 1, "param_id": 2},
                {"widget": "number", "row": 0, "col": 2, "rows": 1, "cols": 1, "half": "top",
                 "param_id": 3}
            ]}]
        });
        let layout = Arc::new(NativeLayout::parse(&serde_json::to_vec(&native).unwrap()).unwrap());
        let mut card = card();
        card.params = [(1, 0, 0.0), (2, 0, 0.0), (3, 4, 0.0)]
            .map(|(id, step_count, flags)| {
                model::native_param(
                    Lang::De,
                    &layout,
                    &WireInfo {
                        id,
                        name: format!("p{id}"),
                        module: String::new(),
                        min: 0.0,
                        max: if step_count > 0 { 4.0 } else { 1.0 },
                        default: 0.0,
                        step_count,
                        flags: if step_count > 0 {
                            komponist_plugin_api::params::param_flags::STEPPED
                        } else {
                            flags as u32
                        },
                    },
                    None,
                )
            })
            .to_vec();
        card.native_layout = Some(layout);
        for (index, wires) in [
            (0, [0.0, 0.5, 1.0]),
            (1, [0.0, 0.25, 1.0]),
            (2, [0.0, 2.0, 4.0]),
        ] {
            let p = &card.params[index];
            for wire in wires {
                let shown = card.value_at_wire(p, wire);
                assert!(
                    (card.wire_value(p, shown) - wire).abs() < 1e-9,
                    "{}: {wire} → {shown}",
                    p.info.id
                );
            }
        }
        // The canvas's CLAP value 0.5 is −27 dB on the card, not 0.5 dB.
        assert!((card.value_at_wire(&card.params[0], 0.5) + 27.0).abs() < 1e-9);
        assert_eq!(card.value_at_wire(&card.params[2], 2.0), 5.0);
    }

    #[test]
    fn fractional_waveform_trim_uses_the_wire_fraction_with_parameter_display() {
        use komponist_plugin_api::native_layout::{
            CAP_PARAMETER_DISPLAY, CAP_SOURCE_FRACTION_TRIM, NativeLayout,
        };
        use komponist_plugin_api::params::ParamInfo as WireInfo;
        use serde_json::json;
        use std::sync::Arc;

        let native = json!({
            "default_locale": "de", "locales": ["de", "en"],
            "required_capabilities": [CAP_SOURCE_FRACTION_TRIM, CAP_PARAMETER_DISPLAY],
            "parameter_display": {
                "41": {"min": 0, "max": 100, "default": 25, "scale": "linear", "unit": "percent"}
            },
            "pages": [{"key": "sample", "labels": {"de": "Sample"}, "columns": 4, "cells": [
                {"widget": "graph", "row": 0, "col": 0, "rows": 2, "cols": 4, "graph": {
                    "kind": "waveform", "name": {"de": "Sample-Quelle"},
                    "description": {"de": "Verknüpfte Audiodatei."}, "asset_slot": 5,
                    "trim_unit": "source_fraction", "slots": {"start": 41, "end": 42}
                }},
                {"widget": "number", "row": 2, "col": 0, "rows": 1, "cols": 2,
                 "half": "top", "param_id": 41}
            ]}]
        });
        let layout = Arc::new(NativeLayout::parse(&serde_json::to_vec(&native).unwrap()).unwrap());
        let mut card = authored_asset_waveform_card(true);
        card.layout = model::native_card_layout(&layout, Lang::De);
        card.params.push(model::native_param(
            Lang::De,
            &layout,
            &WireInfo {
                id: 41,
                name: "Anfang".into(),
                module: String::new(),
                min: 0.0,
                max: 1.0,
                default: 0.25,
                step_count: 0,
                flags: 0,
            },
            None,
        ));
        card.native_layout = Some(layout);
        card.asset_waveforms.insert(
            5,
            asset_waveform::Waveform {
                duration: 10.0,
                file: komponist_audiofile::FileId {
                    path: "source.wav".into(),
                    len: 0,
                    mtime_ns: None,
                },
                peaks: None,
            },
        );

        let mut h = graph_harness_sized(card, egui::vec2(330.0, 205.0));
        for (role, name, milliseconds) in [
            (Role::Slider, "Sample-Start Position", 4000.0),
            (Role::SpinButton, "Anfang", 6000.0),
        ] {
            let control = h.get_by_role_and_label(role, name);
            assert_eq!(control.value().as_deref(), Some("2500 ms"));
            control.set_value_accesskit(milliseconds);
            h.run();
            let (id, value) = *set_params(&h).last().unwrap();
            assert_eq!(id, 41);
            assert!((value - milliseconds / 10_000.0).abs() < 1e-6, "{value}");
        }
        assert_eq!(set_params(&h).len(), 2);
    }

    #[test]
    fn dropping_a_file_on_an_asset_waveform_targets_only_its_audio_slot() {
        use std::path::{Path, PathBuf};
        use std::sync::Arc;

        #[derive(Debug)]
        struct Dropped(PathBuf);
        impl egui::DroppedFile for Dropped {
            fn path(&self) -> &Path {
                &self.0
            }

            fn bytes(&self) -> Result<Vec<u8>, String> {
                panic!("dropping a waveform file should pass only its path")
            }
        }

        let card = authored_asset_waveform_card(false);
        let device = card.device;
        let mut h = graph_harness(card);
        let path = PathBuf::from("source.wav");
        let target = h.get_by_role_and_label(Role::Group, "Sample-Quelle").rect();
        h.hover_at(target.max + egui::vec2(20.0, 20.0));
        h.step();
        h.input_mut()
            .dropped_files
            .push(Arc::new(Dropped(path.clone())));
        h.step();
        assert!(h.state().1.is_empty());

        h.hover_at(target.center());
        h.step();
        h.input_mut()
            .dropped_files
            .push(Arc::new(Dropped(path.clone())));
        h.run();
        assert!(matches!(
            h.state().1.as_slice(),
            [Action::Plugin(PluginAction::SetPluginAsset {
                device: id, slot: 5, path: Some(file)
            })] if *id == device && file == &path
        ));
    }

    #[test]
    fn asset_waveform_zoom_pan_and_fit_leave_the_parameter_alone() {
        let mut card = authored_asset_waveform_card(false);
        card.asset_waveforms.insert(
            5,
            asset_waveform::Waveform {
                duration: 0.25,
                file: komponist_audiofile::FileId {
                    path: "source.wav".into(),
                    len: 0,
                    mtime_ns: None,
                },
                peaks: None,
            },
        );
        let mut h = graph_harness(card);
        let plot = h.get_by_role_and_label(Role::Group, "Sample-Quelle").rect();
        let end_label = "Sample-Ende Position";
        h.get_by_role_and_label(Role::Slider, end_label);
        h.hover_at(plot.center());
        h.event(egui::Event::Zoom(2.0));
        h.run_steps(3);
        assert!(h.query_by_role_and_label(Role::Slider, end_label).is_none());

        h.event(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(-1_000.0, 0.0),
            modifiers: egui::Modifiers::NONE,
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Unknown,
        });
        h.run_steps(30);
        h.get_by_role_and_label(Role::Slider, end_label);
        h.event(egui::Event::Zoom(2.0));
        h.run_steps(3);
        assert!(h.query_by_role_and_label(Role::Slider, end_label).is_none());

        for _ in 0..2 {
            for pressed in [true, false] {
                h.event(egui::Event::PointerButton {
                    pos: plot.center(),
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                });
                h.step();
            }
        }
        h.run_steps(3);
        h.get_by_role_and_label(Role::Slider, end_label);
        assert!(set_params(&h).is_empty());
    }

    #[test]
    fn a_dragged_waveform_edge_sends_milliseconds() {
        let card = all_graphs_card(false);
        let wire = card
            .params
            .iter()
            .find(|p| p.info.name == "Ende")
            .expect("end param")
            .wire;
        let mut h = graph_harness_sized(card, egui::vec2(780.0, 160.0));
        h.get_by_role_and_label(Role::Slider, "Sample-Ende Position")
            .decrement_accesskit();
        h.run();
        let end = h
            .state()
            .1
            .iter()
            .find_map(|a| match a {
                Action::Plugin(PluginAction::SetParam { id, value, .. }) if *id == wire => {
                    Some(*value)
                }
                _ => None,
            })
            .expect("end set");
        assert!(end < 450.0 && end > 20.0, "{end}");
    }

    #[test]
    fn graph_cells_snapshot() {
        let mut results = egui_kittest::SnapshotResults::new();
        for (name, bypass) in [
            ("device-graph-cells-1x", false),
            ("device-graph-cells-bypass-1x", true),
        ] {
            let mut h = graph_harness_sized(all_graphs_card(bypass), egui::vec2(780.0, 170.0));
            h.snapshot_options(name, &egui_kittest::SnapshotOptions::new());
            results.extend_harness(&mut h);
        }
        results.unwrap();
    }
    /// A spectrum like music: a sawtooth at 220 Hz at -14 dB over a quiet noise floor, analyzed the
    /// way the app does (tap, window, FFT, ballistics) at `rate`.
    fn test_spectrum(rate: f32) -> std::sync::Arc<[f32]> {
        let tap = komponist_processor::SampleTap::new(16_384);
        tap.set_rate(rate);
        let mut analyzer = SpectrumAnalyzer::new();
        analyzer.update(0.0, &tap);
        let mut seed = 12_345_u32;
        let signal: Vec<f32> = (0..8192)
            .map(|i| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let noise = (seed >> 8) as f32 / (1 << 24) as f32 - 0.5;
                let phase = (220.0 * i as f32 / rate).fract();
                0.2 * (2.0 * phase - 1.0) + 0.004 * noise
            })
            .collect();
        tap.push(&signal);
        analyzer.update(0.05, &tap);
        std::sync::Arc::clone(analyzer.values())
    }

    fn with_spectrum(rate: f32, bypass: bool) -> Card {
        let mut card = graph_card();
        card.bypass = bypass;
        card.analysis = Some(Analysis {
            rate,
            spectrum: test_spectrum(rate),
        });
        card
    }

    #[test]
    fn the_eq_graph_shows_the_live_spectrum_behind_its_curve() {
        let mut results = egui_kittest::SnapshotResults::new();
        let mut h = graph_harness(with_spectrum(48_000.0, false));
        h.snapshot_options(
            "device-eq-spectrum-1x",
            &egui_kittest::SnapshotOptions::new(),
        );
        results.extend_harness(&mut h);
        results.unwrap();
    }

    #[test]
    fn bypass_and_an_empty_spectrum_show_no_data() {
        let image = |card: Card| graph_harness(card).render().unwrap();
        let mut none = graph_card();
        none.analysis = Some(Analysis {
            rate: 48_000.0,
            spectrum: std::sync::Arc::default(),
        });
        let plain = image(none);
        assert!(
            image(with_spectrum(48_000.0, false)) != plain,
            "the spectrum is drawn"
        );
        let mut bypassed = graph_card();
        bypassed.bypass = true;
        let bypassed_plain = image(bypassed);
        assert!(
            image(with_spectrum(48_000.0, true)) == bypassed_plain,
            "bypass hides the data"
        );
    }
    // --- The compressor card (WP-93) ----------------------------------------------------------

    /// The card of the shipped `presse` as the host reports it (native layout and parameters), the
    /// parameters at `set` (by author key, plain values) over the defaults, and the live data
    /// `dynamics`.
    fn presse_card(set: &[(&str, f64)], dynamics: Option<crate::gain_trace::Dynamics>) -> Card {
        use komponist_session::device_host::{
            DevicePresentationHost as _, ParameterHost as _, PluginCatalogHost as _,
            ProcessorHost as _,
        };
        use std::time::{Duration, Instant};

        let mut host = komponist_session::device_host::PluginHost::headless_fixture();
        let plugin = host
            .catalog()
            .entries()
            .iter()
            .find(|entry| {
                entry.plugin.id == "org.klang-studio.komponist.presse"
                    && komponist_plugins::requires_bundled(&entry.plugin)
            })
            .expect("build the bundles with scripts/build-test-plugins.sh")
            .plugin
            .clone();
        let device = komponist_model::Device {
            id: komponist_model::DeviceId(1),
            role: komponist_model::DeviceRole::Effect,
            plugin,
            bypass: false,
            parameter_bases: Default::default(),
            asset_links: Default::default(),
            state: None,
            sidechain: None,
            preset: None,
        };
        let _ = host.create_processor(
            &device,
            komponist_plugins::ProcessorSetup {
                sample_rate: 48_000.0,
                max_block: 256,
            },
        );
        let wait = |host: &mut komponist_session::device_host::PluginHost,
                    what: &str,
                    mut done: Box<
            dyn FnMut(&komponist_session::device_host::PluginHost) -> bool,
        >| {
            let deadline = Instant::now() + Duration::from_secs(30);
            while !done(host) {
                host.poll();
                assert!(Instant::now() < deadline, "no {what}");
                std::thread::sleep(Duration::from_millis(5));
            }
        };
        wait(
            &mut host,
            "native layout of the Presse",
            Box::new(|host| {
                host.status(device.id) == komponist_plugins::DeviceStatus::Ok
                    && host.native_layout(device.id).is_some()
                    && host.params(device.id).is_some()
            }),
        );
        let layout = host.native_layout(device.id).unwrap().clone();
        let ids = layout.author_ids().unwrap();
        for (key, plain) in set {
            let id = ids[*key];
            let value = match layout.parameter_display(id) {
                None => *plain,
                Some(display) => {
                    let (min, max) = display.range();
                    match display.steps {
                        Some(steps) => (((plain - min) / (max - min)) * f64::from(steps)).round(),
                        None => komponist_model::params::to_normalized(
                            display.scale.model_scale(),
                            min,
                            max,
                            *plain,
                        ),
                    }
                }
            };
            assert!(host.set_param(device.id, id, value));
            wait(
                &mut host,
                "parameter edit",
                Box::new(move |host| {
                    host.param_base(device.id, id)
                        .is_some_and(|base| (base - value).abs() < 1e-6)
                }),
            );
        }
        let mut card = crate::views::devices::model::card(Lang::De, &device, &host, &[]);
        card.dynamics = dynamics;
        card
    }

    /// Four seconds of a loud passage in the middle: input level bumps and a reduction that dips.
    fn some_dynamics(level_db: Option<f32>) -> crate::gain_trace::Dynamics {
        let n = crate::gain_trace::POINTS;
        let input: Vec<f32> = (0..n)
            .map(|i| 0.05 + 0.3 * ((i as f32 * 0.37).sin().abs()))
            .collect();
        let reduction: Vec<f32> = (0..n)
            .map(|i| {
                let t = i as f32 / n as f32;
                -(12.0 * (t * 6.0).sin().powi(2) * t).min(18.0)
            })
            .collect();
        crate::gain_trace::Dynamics {
            level_db,
            input: input.into(),
            reduction: reduction.into(),
        }
    }

    fn presse_harness(card: Card) -> egui_kittest::Harness<'static, (Card, Vec<Action>)> {
        // The device body: 8 columns, 3 rows (`device_width(8)` × `frame::BODY_H`).
        graph_harness_sized(card, egui::vec2(492.0, 212.0))
    }

    #[test]
    fn the_compressor_card_has_both_graphs_and_a_makeup_that_auto_makeup_dims() {
        let h = presse_harness(presse_card(&[], Some(some_dynamics(Some(-9.0)))));
        h.check_accessibility();
        h.get_by_role_and_label(Role::Group, "Kennlinie");
        h.get_by_role_and_label(Role::Group, "Reduktion \u{b7} 4 s");
        for name in [
            "Threshold",
            "Ratio",
            "Knie",
            "Attack",
            "Release",
            "Makeup",
            "Mix",
            "Link",
            "SC-HP",
        ] {
            h.get_by_role_and_label(Role::Slider, name);
        }
        for name in ["Lookahead", "Auto-Rel.", "Auto-Mkp.", "SC h\u{f6}ren"] {
            h.get_by_role_and_label(Role::Button, name);
        }
        assert!(
            !h.get_by_role_and_label(Role::Slider, "Makeup")
                .accesskit_node()
                .is_disabled(),
            "manual makeup is live"
        );
        let auto = presse_harness(presse_card(&[("auto_makeup", 1.0)], None));
        assert!(
            auto.get_by_role_and_label(Role::Slider, "Makeup")
                .accesskit_node()
                .is_disabled(),
            "makeup is dimmed under auto-makeup"
        );
        assert!(
            !auto
                .get_by_role_and_label(Role::Slider, "Threshold")
                .accesskit_node()
                .is_disabled()
        );
    }

    #[test]
    fn live_data_changes_both_compressor_graphs_and_a_bypassed_card_shows_none() {
        let image = |card: Card| presse_harness(card).render().unwrap();
        let idle = image(presse_card(&[], None));
        let playing = image(presse_card(&[], Some(some_dynamics(Some(-9.0)))));
        assert!(
            playing != idle,
            "level point, readouts and history are drawn"
        );
        let no_level = image(presse_card(&[], Some(some_dynamics(None))));
        assert!(no_level != playing, "the level point is the live part");
        // The level changes the readouts and the point, so a different level is a different picture.
        let louder = image(presse_card(&[], Some(some_dynamics(Some(-3.0)))));
        assert!(louder != playing);
    }

    #[test]
    fn the_compressor_card_snapshot() {
        let mut results = egui_kittest::SnapshotResults::new();
        let mut h = presse_harness(presse_card(
            &[("detector", 1.0), ("auto_makeup", 1.0), ("sc_hpf", 80.0)],
            Some(some_dynamics(Some(-9.0))),
        ));
        h.snapshot_options("device-presse-1x", &egui_kittest::SnapshotOptions::new());
        results.extend_harness(&mut h);
        results.unwrap();
    }

    #[test]
    fn waves_are_icons_by_choice_index() {
        let choices: Vec<String> = ["A", "B", "C", "D", "E", "F"]
            .into_iter()
            .map(str::to_owned)
            .collect();
        let param = |key: &str| Param {
            wire: 0,
            text: String::new(),
            info: ParamInfo::new(key, key, ParamKind::Enum(choices.clone()), 0.0),
            value: 0.0,
        };
        for key in ["osc_a_wave", "osc_b_wave", "lfo1_shape", "lfo2_shape"] {
            let p = param(key);
            let waves: Vec<bool> = (0..6).map(|i| wave_of(&p, i).is_some()).collect();
            assert_eq!(waves[..4], [true; 4], "{key}");
            assert!(!waves[4], "choice 5 is not a wave");
        }
        assert!(wave_of(&param("filter_type"), 0).is_none());
    }
}
