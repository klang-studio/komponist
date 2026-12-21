//! The device card's shared header and state, followed by its device-specific controls.
//! Bundled devices keep their 56 × 64 grid, while external plugin knobs reflow with dock height.

use std::sync::Arc;

use egui::epaint::ColorMode;
use egui::{
    Align, Color32, Galley, Layout, Rect, Response, Role, Sense, Shape, Ui, UiBuilder, WidgetInfo,
    pos2, vec2,
};
use komponist_i18n::Lang;
use komponist_model::Track;
use komponist_plugin_contract::native_layout::PadBank;
use komponist_plugin_contract::signal_taps::PadActivity;
use komponist_tokens::egui_support::color32;
use komponist_tokens::typography;
use komponist_tokens::{Icon, Srgba, TrackPalette, color, device, radius, size};
use komponist_ui::widgets::button::Button;
use komponist_ui::widgets::context_menu::{ContextMenu, Entry};
use komponist_ui::widgets::device::cell_rect;
use komponist_ui::widgets::tooltip::Tip;
use komponist_ui::widgets::{self as w, metrics as wm};
use komponist_ui::{focus, fonts, px, state};

use super::metrics;
use super::model::{self, Card, CardState, failure_texts};
use super::sidechain;
use crate::actions::{Action, EditAction, PluginAction, UiAction};
use crate::views::late;
use crate::views::{ViewCtx, elided_galley, group_bounds};

/// The frame's context menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Menu {
    Open,
    Bypass,
    Reload,
    Collapse,
    Duplicate,
    Remove,
    SaveUserPreset,
    LoadUserPreset,
    ApplyPreset(usize),
    PickAsset(u32),
    ClearAsset(u32),
}

/// What the chain needs to know about the frame it draws.
pub(super) struct Placed<'a> {
    /// The track the device belongs to.
    pub track: &'a Track,
    /// Its index in the chain.
    pub index: usize,
    /// Selected in the chain.
    pub selected: bool,
}

/// Draws `card` into the dock-height `rect` and handles its controls; returns the head's
/// response (click selects, double-click collapses, drag reorders: the caller's part).
pub(super) fn show(
    ui: &mut Ui,
    ctx: &mut ViewCtx<'_>,
    card: &Card,
    rect: Rect,
    at: &Placed<'_>,
) -> Response {
    let t = ctx.lang;
    let mut cu = ui.new_child(
        UiBuilder::new()
            .max_rect(rect)
            .id_salt(("komponist_device_card", card.device.0))
            .accessibility_role(Role::Group)
            .accessibility_label(t.devices_card(&card.name)),
    );
    cu.set_clip_rect(rect.intersect(ui.clip_rect()));
    group_bounds(&cu, rect);
    cu.spacing_mut().item_spacing = vec2(0.0, 0.0);
    px::fill(cu.painter(), rect, radius::M, color32(color::SURFACE_2));
    let response = if card.collapsed {
        collapsed(&mut cu, ctx, card, rect, at)
    } else {
        expanded(&mut cu, ctx, card, rect, at)
    };
    if at.selected {
        // Use the chain clip for the outline outside the card.
        state::paint_select_ring(ui.painter(), rect, radius::M);
    }
    response
}

/// A compact strip with power and an expand control.
fn collapsed(
    cu: &mut Ui,
    ctx: &mut ViewCtx<'_>,
    card: &Card,
    rect: Rect,
    at: &Placed<'_>,
) -> Response {
    let t = ctx.lang;
    let ppp = cu.pixels_per_point();
    let id = cu.scope_id().with("head");
    let label = t.devices_expand_name(&card.name);
    let response = cu.interact(rect, id, Sense::click_and_drag());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, &label));
    if card.macro_mapping {
        response.clone().on_hover_text(t.macros_expand_to_map());
    }
    let [pw, ph] = device::frame::POWER;
    let power = Rect::from_min_size(
        pos2(
            px::snap(rect.center().x - pw / 2.0, ppp),
            rect.top() + metrics::COLLAPSED_TOP,
        ),
        vec2(pw, ph),
    );
    power_switch(cu, ctx, card, power);
    let icon = Rect::from_center_size(
        pos2(
            rect.center().x,
            power.bottom() + metrics::COLLAPSED_GAP + size::ICON / 2.0,
        ),
        egui::Vec2::splat(size::ICON),
    );
    komponist_ui::icons::paint(cu, icon, Icon::ChevronRight, color32(color::TEXT_2));
    Tip::new(&label).attach(&response);
    menu(ctx, card, &response, None, at);
    response
}

/// Head and body of an expanded frame.
fn expanded(
    cu: &mut Ui,
    ctx: &mut ViewCtx<'_>,
    card: &Card,
    rect: Rect,
    at: &Placed<'_>,
) -> Response {
    let t = ctx.lang;
    let ppp = cu.pixels_per_point();
    let head = Rect::from_min_size(rect.min, vec2(rect.width(), device::frame::HEAD_H));
    px::hline(
        cu.painter(),
        head.x_range(),
        head.bottom() - px::line_width(ppp),
        color32(color::SURFACE_1),
    );
    let id = cu.scope_id().with("head");
    let head_response = cu.interact(head, id, Sense::click_and_drag());
    let palette = TrackPalette::new(at.track.hue.0);
    let body = Rect::from_min_max(pos2(rect.left(), head.bottom()), rect.max);
    let mut cells = body;
    if matches!(card.state, CardState::Ok)
        && let Some(reason) = &card.warning
    {
        let y = message(
            cu,
            card,
            body,
            t.devices_state_warning(),
            None,
            color::STATE_WARNING,
        );
        let tip_rect = Rect::from_min_max(body.min, pos2(body.right(), y));
        let r = cu.interact(tip_rect, cu.scope_id().with("warning"), Sense::hover());
        Tip::new(t.devices_state_warning())
            .detail(reason)
            .attach(&r);
        cells.min.y = y.max(body.top());
    }
    let anchor = if matches!(card.state, CardState::Ok) && card.part.is_some() {
        card.current_page().and_then(|page| {
            page.cells.iter().find_map(|cell| {
                let rect = cell_rect(cell).translate(cells.min.to_vec2());
                (rect.bottom() <= body.bottom())
                    .then(|| super::canvas::part_menu_anchor(cu, card, cell, rect))
                    .flatten()
            })
        })
    } else {
        None
    };
    let menu_button = head_controls(cu, ctx, card, &palette, head, anchor.is_some());
    menu(ctx, card, &head_response, Some(menu_button), at);
    asset_drop(cu, ctx, card, head);

    match &card.state {
        CardState::Ok => {
            let mut draw = |cu: &mut Ui| {
                cells_body(cu, ctx, card, at, body, cells);
                if let (Some(bounds), Some(part)) = (anchor, &card.part) {
                    cu.scope_builder(
                        UiBuilder::new()
                            .id_salt("canvas-part-menu")
                            .max_rect(bounds)
                            .layout(Layout::left_to_right(Align::Center)),
                        |ui| super::parts::button(ui, ctx.actions, card, part),
                    );
                }
            };
            if card.bypass {
                bypassed(cu, draw);
            } else {
                draw(cu);
            }
        }
        CardState::Loading => {
            let y = message(
                cu,
                card,
                body,
                t.devices_loading(),
                Some(t.devices_loading_text()),
                color::TEXT_1,
            );
            let bar = Rect::from_min_size(
                pos2(body.left() + metrics::MESSAGE_PAD, y),
                vec2(
                    body.width() - 2.0 * metrics::MESSAGE_PAD,
                    metrics::PROGRESS_HEIGHT,
                ),
            );
            let pill = metrics::PROGRESS_HEIGHT / 2.0;
            px::fill(cu.painter(), bar, pill, color32(color::SURFACE_3));
            let fill = Rect::from_min_size(
                bar.min,
                vec2(bar.width() * metrics::PROGRESS_FILL, bar.height()),
            );
            px::fill(cu.painter(), fill, pill, color32(color::ACCENT));
            let r = cu.interact(bar, cu.scope_id().with("progress"), Sense::hover());
            r.widget_info(|| {
                WidgetInfo::labeled(Role::ProgressIndicator, true, t.devices_loading())
            });
        }
        CardState::Crashed(reason) => {
            let (title, text) = failure_texts(t, reason);
            let y = message(cu, card, body, title, Some(&text), color::STATE_WARNING);
            let at = Rect::from_min_size(
                pos2(body.left() + metrics::MESSAGE_PAD, y),
                vec2(body.width(), size::CONTROL),
            );
            let mut row = cu.new_child(
                UiBuilder::new()
                    .max_rect(at)
                    .layout(Layout::left_to_right(Align::Center)),
            );
            if row.add(Button::new(t.devices_reload())).clicked() {
                ctx.send(Action::Plugin(PluginAction::Reload(card.device)));
            }
        }
        CardState::Missing => {
            message(
                cu,
                card,
                body,
                t.devices_missing(),
                Some(t.devices_missing_text()),
                color::STATE_WARNING,
            );
        }
    }
    if card.macro_mappings > 0 && matches!(card.state, CardState::Missing | CardState::Crashed(_)) {
        let row = Rect::from_min_max(
            pos2(
                body.left() + metrics::MESSAGE_PAD,
                body.bottom() - size::CONTROL,
            ),
            pos2(body.right() - metrics::MESSAGE_PAD, body.bottom()),
        );
        let label = t.macros_kept(card.macro_mappings);
        crate::views::track_macros::text(
            cu,
            row,
            &label,
            &typography::SMALL,
            color32(color::STATE_WARNING),
        );
        let response = cu.interact(
            row,
            cu.scope_id().with("macro-mappings-kept"),
            Sense::hover(),
        );
        response.widget_info(|| WidgetInfo::labeled(Role::Label, true, &label));
    }
    head_response
}

/// Runs `add` and then desaturates and halves what it drew (`filter:saturate(0.15);
/// opacity:0.5`). The controls inside stay operable.
fn bypassed(cu: &mut Ui, add: impl FnOnce(&mut Ui)) {
    let layer = cu.layer_id();
    let first = cu.ctx().graphics_mut(|g| g.entry(layer).next_idx());
    cu.scope(|cu| {
        cu.multiply_opacity(metrics::BYPASS_OPACITY);
        add(cu);
    });
    cu.ctx().graphics_mut(|g| {
        let list = g.entry(layer);
        let end = list.next_idx();
        for i in first.0..end.0 {
            list.mutate_shape(egui::layers::ShapeIdx(i), |s| {
                desaturate(&mut s.shape, metrics::BYPASS_SATURATION);
            });
        }
    });
}

/// `c` with its saturation scaled by `amount` (0 grey, 1 unchanged), around the Rec. 709 luma.
fn grey(c: Color32, amount: f32) -> Color32 {
    let [r, g, b, a] = c.to_array();
    let luma = 0.2126 * f32::from(r) + 0.7152 * f32::from(g) + 0.0722 * f32::from(b);
    let mix = |v: u8| {
        (luma + (f32::from(v) - luma) * amount)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    Color32::from_rgba_premultiplied(mix(r), mix(g), mix(b), a)
}

fn desaturate(shape: &mut Shape, amount: f32) {
    match shape {
        Shape::Vec(shapes) => shapes.iter_mut().for_each(|s| desaturate(s, amount)),
        Shape::Circle(c) => {
            c.fill = grey(c.fill, amount);
            c.stroke.color = grey(c.stroke.color, amount);
        }
        Shape::LineSegment { stroke, .. } => stroke.color = grey(stroke.color, amount),
        Shape::Path(p) => {
            p.fill = grey(p.fill, amount);
            if let ColorMode::Solid(c) = &mut p.stroke.color {
                *c = grey(*c, amount);
            }
        }
        Shape::Rect(r) => {
            r.fill = grey(r.fill, amount);
            r.stroke.color = grey(r.stroke.color, amount);
        }
        Shape::Mesh(mesh) => {
            for v in &mut Arc::make_mut(mesh).vertices {
                v.color = grey(v.color, amount);
            }
        }
        _ => {}
    }
}

/// The room the device name keeps in the head before the page switch, the tag and the buttons:
/// all of it, or [`metrics::NAME_MIN_WIDTH`] of a longer one.
fn name_min_width(ui: &Ui, card: &Card) -> f32 {
    let style = typography::UI;
    w::galley(
        ui,
        &card.name,
        w::font_at(&style, wm::SEMIBOLD),
        style.line_height,
    )
    .size()
    .x
    .ceil()
    .min(metrics::NAME_MIN_WIDTH)
}

/// The width the head needs so the name keeps [`name_min_width`] next to its other parts; a
/// narrower frame widens by what it lacks, so a pad bank's tabs never take the name's room.
pub(super) fn head_width(ui: &Ui, card: &Card) -> f32 {
    let t = komponist_ui::lang(ui.ctx());
    let gap = metrics::HEAD_GAP;
    let mut width = metrics::HEAD_PAD_LEFT
        + device::frame::POWER[0]
        + gap
        + name_min_width(ui, card)
        + gap
        + device::frame::MENU_BUTTON[0]
        + metrics::HEAD_PAD_RIGHT;
    if card.bundled && card.presets {
        width += gap + preset_width(ui, &current_preset(t, card));
    }
    if let Some(part) = &card.part {
        width += gap + super::parts::width(ui, t, part);
    }
    if let Some(tag) = tag_text(t, card) {
        width += gap
            + w::styled_galley(ui, tag, &typography::SMALL)
                .size()
                .x
                .ceil();
    }
    if card.has_window_button() {
        width += gap + device::frame::MENU_BUTTON[0];
    }
    if card.has_sidechain {
        width += gap + sidechain::chip_width(ui);
    }
    if let Some(pages) = card.has_page_switch().then(|| page_switch_width(ui, card)) {
        width += gap + pages;
    }
    if let Some(choice) = header_choice(ui, card) {
        width += gap + choice.width();
    }
    width
}

/// The page switch's width: padding, the segments (any lamp, text and `padding:0 7px`), gaps.
fn page_switch_width(ui: &Ui, card: &Card) -> f32 {
    let pages = &card.layout.pages;
    let lamp = lamp_room(card);
    let style = typography::SMALL;
    let segments: f32 = pages
        .iter()
        .map(|p| {
            w::galley(ui, &p.name, fonts::font_id(&style), style.line_height)
                .size()
                .x
                .ceil()
                + lamp
                + 2.0 * komponist_tokens::widget::pages::SEG_PADDING_X
        })
        .sum();
    2.0 * metrics::PAGES_PAD + segments + (pages.len() - 1) as f32 * metrics::PAGES_GAP
}

/// The room a pad tab's lamp takes in front of its name: none outside a tab bank.
fn lamp_room(card: &Card) -> f32 {
    if card.pad_bank().is_some() {
        metrics::PAD_LAMP + metrics::PAD_LAMP_GAP
    } else {
        0.0
    }
}

/// How brightly each page's lamp of pad bank `bank` glows, 0 to 1: a sounding pad from its
/// strike (1) to its end (0, the activity tap's position), the overview page as its brightest pad.
fn tab_lamps(bank: &PadBank, activity: Option<&PadActivity>) -> Vec<f32> {
    let pads: Vec<f32> = (0..bank.pads.len())
        .map(|pad| {
            activity
                .and_then(|activity| activity.playheads.get(pad).copied().flatten())
                .map_or(0.0, |position| 1.0 - position.clamp(0.0, 1.0))
        })
        .collect();
    let overview = bank
        .overview
        .then(|| pads.iter().copied().fold(0.0, f32::max));
    overview.into_iter().chain(pads).collect()
}

/// The on/off square: `state.play` on, `surface.4` with a 1 px `text.3` edge off. A switch for
/// AccessKit; the hit area is [`metrics::POWER_HIT`] wide.
fn power_switch(cu: &mut Ui, ctx: &mut ViewCtx<'_>, card: &Card, square: Rect) {
    let t = ctx.lang;
    let hit = Rect::from_center_size(
        square.center(),
        vec2(metrics::POWER_HIT, metrics::POWER_HIT),
    );
    let id = cu.scope_id().with("power");
    let r = cu.interact(hit, id, Sense::click());
    let on = !card.bypass;
    r.widget_info(|| WidgetInfo::selected(Role::Switch, true, on, t.devices_active()));
    Tip::new(t.devices_bypass()).attach(&r);
    let radius = komponist_tokens::radius::S;
    if on {
        px::fill(cu.painter(), square, radius, color32(color::STATE_PLAY));
    } else {
        px::fill(cu.painter(), square, radius, color32(color::SURFACE_4));
        px::inner_border(cu.painter(), square, color32(color::TEXT_3));
    }
    if focus::ring_visible(&r) {
        focus::paint_ring(cu.painter(), square, radius);
    }
    if r.clicked() {
        ctx.send(Action::Edit(EditAction::SetDeviceBypass {
            device: card.device,
            bypass: on,
        }));
    }
}

/// Power, name, any page segments, and the controls on the right. Returns the menu button.
fn head_controls(
    cu: &mut Ui,
    ctx: &mut ViewCtx<'_>,
    card: &Card,
    palette: &TrackPalette,
    head: Rect,
    canvas_part_menu: bool,
) -> Response {
    let t = ctx.lang;
    let ppp = cu.pixels_per_point();
    let inner = Rect::from_min_max(
        pos2(head.left() + metrics::HEAD_PAD_LEFT, head.top()),
        pos2(head.right() - metrics::HEAD_PAD_RIGHT, head.bottom()),
    );
    let mut row = cu.new_child(
        UiBuilder::new()
            .max_rect(inner)
            .layout(Layout::right_to_left(Align::Center)),
    );
    row.spacing_mut().item_spacing = vec2(metrics::HEAD_GAP, 0.0);

    let more = more_button(&mut row);
    if card.has_window_button() {
        let window = row.add(
            Button::icon(Icon::PluginWindow, t.devices_window())
                .compact()
                .width(device::frame::MENU_BUTTON[0])
                .on(card.open),
        );
        if window.clicked() {
            let action = if card.open {
                PluginAction::CloseWindow(card.device)
            } else {
                PluginAction::OpenWindow(card.device)
            };
            ctx.send(Action::Plugin(action));
        }
    }
    if card.has_sidechain {
        sidechain::chip(&mut row, ctx, card);
    }
    if card.bundled && card.presets {
        preset_button(&mut row, ctx, card);
    }
    if let Some(part) = &card.part
        && !canvas_part_menu
    {
        super::parts::button(&mut row, ctx.actions, card, part);
    }

    let rest = row.available_rect_before_wrap();
    let [pw, ph] = device::frame::POWER;
    let power = Rect::from_min_size(
        pos2(rest.left(), px::snap(head.center().y - ph / 2.0, ppp)),
        vec2(pw, ph),
    );
    power_switch(cu, ctx, card, power);
    let x = power.right() + metrics::HEAD_GAP;
    let pages = card.has_page_switch().then(|| page_switch_width(cu, card));
    let pages_room = pages.map_or(0.0, |p| p + metrics::HEAD_GAP);
    let style = typography::UI;
    let tag =
        tag_text(t, card).map(|label| (label, w::styled_galley(cu, label, &typography::SMALL)));
    let tag_room = tag
        .as_ref()
        .map_or(0.0, |(_, galley)| galley.size().x + metrics::HEAD_GAP);
    // `rest` ends one gap before the buttons; the page switch and the tag bring their own gap.
    // The name keeps its minimum room, which `head_width` widened the frame for.
    let choice = header_choice(cu, card);
    let choice_room = choice
        .as_ref()
        .map_or(0.0, |c| c.width() + metrics::HEAD_GAP);
    let room =
        (rest.right() - x - pages_room - tag_room - choice_room).max(name_min_width(cu, card));
    let name = elided_galley(
        cu,
        &card.name,
        w::font_at(&style, wm::SEMIBOLD),
        style.line_height,
        room,
    );
    let name_rect =
        Rect::from_min_size(pos2(x, head.center().y - name.size().y / 2.0), name.size());
    let response = cu.allocate_rect(name_rect, Sense::hover());
    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, &card.name));
    if name.elided {
        Tip::new(&card.name).attach(&response);
    }
    let ink = if card.bypass {
        color::TEXT_3
    } else {
        color::TEXT_1
    };
    let pos = w::text_pos(name_rect, &name, name_rect.left(), ppp);
    cu.painter().galley(pos, name.clone(), color32(ink));
    let mut left = name_rect.right() + metrics::HEAD_GAP;
    if let Some(width) = pages {
        let switch = Rect::from_min_size(
            pos2(left, head.center().y - device::frame::PAGES_SEGMENT_H / 2.0),
            vec2(width, device::frame::PAGES_SEGMENT_H),
        );
        page_switch(cu, ctx, card, palette, switch);
        left = switch.right() + metrics::HEAD_GAP;
    }
    if let Some(choice) = choice {
        choice.draw(
            cu,
            ctx,
            card,
            palette,
            Rect::from_min_max(
                pos2(left, head.top()),
                pos2(rest.right() - tag_room, head.bottom()),
            ),
        );
        left = rest.right() - tag_room;
    }
    if let Some((label, galley)) = tag {
        format_tag(cu, card, head, left, label, galley);
    }
    more
}

/// The ⋯ button (`20 × 20`, `radius.m`, `text.2`): opens the frame's menu.
fn more_button(row: &mut Ui) -> Response {
    let t = komponist_ui::lang(row.ctx());
    let [mw, mh] = device::frame::MENU_BUTTON;
    let (rect, r) = row.allocate_exact_size(vec2(mw, mh), Sense::click());
    r.widget_info(|| WidgetInfo::labeled(Role::Button, true, t.devices_more()));
    Tip::new(t.devices_more()).attach(&r);
    let hovered = r.hovered() || r.is_pointer_button_down_on();
    if hovered {
        px::fill(
            row.painter(),
            rect,
            metrics::HEAD_RADIUS,
            color32(color::SURFACE_4),
        );
    }
    if focus::ring_visible(&r) {
        focus::paint_ring(row.painter(), rect, metrics::HEAD_RADIUS);
    }
    let ink = if hovered {
        color::TEXT_1
    } else {
        color::TEXT_2
    };
    komponist_ui::icons::paint(
        row,
        rect,
        komponist_tokens::icon::Icon::Ellipsis,
        color32(ink),
    );
    r
}

/// The format tag belongs to external plugins. A late device shows its warning in that place.
fn tag_text(lang: Lang, card: &Card) -> Option<&'static str> {
    if card.late.is_some() {
        Some(lang.late_label())
    } else {
        (!card.bundled).then_some(card.tag)
    }
}

fn format_tag(ui: &mut Ui, card: &Card, head: Rect, left: f32, label: &str, tag: Arc<Galley>) {
    let pos = w::text_pos(head, &tag, left, ui.pixels_per_point());
    let rect = Rect::from_min_size(pos, tag.size());
    let response = ui.allocate_rect(rect, Sense::hover());
    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, label));
    let ink = if let Some(n) = card.late {
        let lang = komponist_ui::lang(ui.ctx());
        Tip::new(label)
            .detail(&lang.late_blocks(n))
            .attach(&response);
        late::repaint_when_expired(ui.ctx());
        color::STATE_WARNING
    } else {
        color::TEXT_3
    };
    ui.painter().galley(pos, tag, color32(ink));
}

fn current_preset(lang: Lang, card: &Card) -> std::borrow::Cow<'_, str> {
    match &card.preset_name {
        Some(name) if card.preset_changed => format!("{name}{}", model::CHANGED).into(),
        Some(name) => name.as_str().into(),
        None => lang.devices_preset().into(),
    }
}

fn preset_width(ui: &Ui, current: &str) -> f32 {
    let style = typography::SMALL;
    let natural = w::galley(ui, current, fonts::font_id(&style), style.line_height)
        .size()
        .x
        .ceil()
        + 2.0 * metrics::PRESET_PAD_X
        + metrics::HEAD_GAP
        + w::metrics::DROPDOWN_CARET[0];
    natural.clamp(
        device::frame::preset_dropdown::MIN_W,
        device::frame::preset_dropdown::MAX_W,
    )
}

/// The recessed preset dropdown opens the bundled device's factory presets.
fn preset_button(row: &mut Ui, ctx: &mut ViewCtx<'_>, card: &Card) {
    let t = ctx.lang;
    let current = current_preset(t, card);
    let name = card.preset_name.as_ref().map_or_else(
        || t.devices_preset().to_owned(),
        |_| t.devices_preset_name(current.as_ref()),
    );
    let [caret_width, caret_height] = w::metrics::DROPDOWN_CARET;
    let width = preset_width(row, current.as_ref());
    let style = typography::SMALL;
    let (rect, r) = row.allocate_exact_size(
        vec2(width, device::frame::preset_dropdown::H),
        Sense::click(),
    );
    r.widget_info(|| WidgetInfo::labeled(Role::Button, true, &name));
    let open = ContextMenu::<usize>::is_open(row.ctx(), r.id);
    let fill = if open || r.hovered() {
        color::SURFACE_0
    } else {
        color::WELL
    };
    px::fill(row.painter(), rect, metrics::HEAD_RADIUS, color32(fill));
    if focus::ring_visible(&r) {
        focus::paint_ring(row.painter(), rect, metrics::HEAD_RADIUS);
    }
    let text_room = rect.width() - 2.0 * metrics::PRESET_PAD_X - metrics::HEAD_GAP - caret_width;
    let g = elided_galley(
        row,
        current.as_ref(),
        fonts::font_id(&style),
        style.line_height,
        text_room,
    );
    let pos = w::text_pos(
        rect,
        &g,
        rect.left() + metrics::PRESET_PAD_X,
        row.pixels_per_point(),
    );
    row.painter().galley(pos, g, color32(color::TEXT_1));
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
    if r.clicked() {
        ContextMenu::<usize>::open_at(row.ctx(), r.id, rect.left_bottom() + vec2(0.0, 2.0));
    }
    if open || r.clicked() {
        let Some((_, _, device)) = ctx.project.find_device(card.device) else {
            return;
        };
        let presets = ctx.engine.host().clap_presets(device);
        if let Some(index) = preset_menu(t, &r, presets) {
            ctx.send(Action::Plugin(PluginAction::ApplyClapPreset {
                device: card.device,
                source: presets[index].source.clone(),
            }));
        }
    }
}

fn preset_menu(
    t: Lang,
    response: &Response,
    presets: &[komponist_plugin_contract::clap_presets::ClapPreset],
) -> Option<usize> {
    with_preset_entries(
        t,
        presets,
        |index| index,
        |entries| {
            ContextMenu::new(t.devices_preset(), entries)
                .scrollable()
                .show_on(response)
        },
    )
}

/// The same category and label rules for the bundled dropdown and external plugin menu.
fn with_preset_entries<A: Clone, R>(
    t: Lang,
    presets: &[komponist_plugin_contract::clap_presets::ClapPreset],
    action: impl Fn(usize) -> A,
    show: impl FnOnce(&[Entry<'_, A>]) -> R,
) -> R {
    let categories = komponist_plugin_contract::clap_presets::categories(presets);
    let entries_for = |category| {
        let action = &action;
        presets
            .iter()
            .enumerate()
            .filter(move |(_, preset)| preset.category() == category)
            .map(move |(index, preset)| {
                Entry::action(preset.display_name(t.code()), action(index)).elide_label()
            })
    };
    let groups: Vec<Vec<_>> = categories
        .iter()
        .map(|category| entries_for(Some(*category)).collect())
        .collect();
    let mut entries: Vec<_> = categories
        .iter()
        .zip(&groups)
        .map(|(category, group)| {
            Entry::scrollable_submenu(komponist_i18n::preset_category_text(t, category), group)
        })
        .collect();
    entries.extend(entries_for(None));
    show(&entries)
}

/// A device can keep one enum available across pages, beside the page switch.
struct HeaderChoice<'a> {
    param: &'a model::Param,
    name: &'a str,
    entries: Vec<(usize, &'a str, Arc<Galley>)>,
}

fn header_choice<'a>(ui: &Ui, card: &'a Card) -> Option<HeaderChoice<'a>> {
    let layout = card.native_layout.as_ref()?;
    let spec = layout.header_choice.as_ref()?;
    let param = card.params.iter().find(|p| p.wire == spec.param_id)?;
    let lang = komponist_ui::lang(ui.ctx()).code();
    let name = layout.label(&spec.labels, lang)?;
    let entries = spec
        .order
        .iter()
        .map(|&index| {
            let text = layout.label(&spec.options[index], lang).unwrap_or_default();
            (index, text, w::styled_galley(ui, text, &typography::SMALL))
        })
        .collect();
    Some(HeaderChoice {
        param,
        name,
        entries,
    })
}

impl HeaderChoice<'_> {
    fn width(&self) -> f32 {
        2.0 * metrics::PAGES_PAD
            + self
                .entries
                .iter()
                .map(|(_, _, g)| {
                    g.size().x.ceil() + 2.0 * komponist_tokens::widget::pages::SEG_PADDING_X
                })
                .sum::<f32>()
            + metrics::PAGES_GAP * self.entries.len().saturating_sub(1) as f32
    }
    fn draw(
        self,
        ui: &mut Ui,
        ctx: &mut ViewCtx<'_>,
        card: &Card,
        palette: &TrackPalette,
        room: Rect,
    ) {
        let rect = Rect::from_center_size(
            room.center(),
            vec2(self.width(), device::frame::PAGES_SEGMENT_H),
        );
        let group = ui.new_child(
            UiBuilder::new()
                .max_rect(rect)
                .id_salt(("header_choice", card.device))
                .accessibility_role(Role::RadioGroup)
                .accessibility_label(self.name),
        );
        group_bounds(&group, rect);
        px::fill(
            group.painter(),
            rect,
            metrics::HEAD_RADIUS,
            color32(color::SURFACE_1),
        );
        let mut left = rect.left() + metrics::PAGES_PAD;
        for (index, name, g) in self.entries {
            let width = g.size().x.ceil() + 2.0 * komponist_tokens::widget::pages::SEG_PADDING_X;
            let seg = Rect::from_min_size(
                pos2(left, rect.top() + metrics::PAGES_PAD),
                vec2(width, komponist_tokens::widget::pages::SEG_H),
            );
            let on = card.wire_value(self.param, self.param.value).round() as usize == index;
            let r = group.interact(seg, group.scope_id().with(index), Sense::click());
            r.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, on, name));
            if on || r.hovered() {
                px::fill(
                    group.painter(),
                    seg,
                    metrics::PAGE_SEGMENT_RADIUS,
                    color32(if on {
                        color::SURFACE_4
                    } else {
                        color::SURFACE_3
                    }),
                );
            }
            if focus::ring_visible(&r) {
                focus::paint_ring(group.painter(), seg, metrics::PAGE_SEGMENT_RADIUS);
            }
            let pos = w::text_pos_centered(seg, &g, group.pixels_per_point());
            group.painter().galley(
                pos,
                g,
                color32(if on { palette.base } else { color::TEXT_2 }),
            );
            let change = (r.clicked() && !on).then(|| card.value_at_wire(self.param, index as f64));
            super::cells::choice_touch(&group, ctx.actions, card, self.param, &r, change);
            left = seg.right() + metrics::PAGES_GAP;
        }
    }
}

/// The page switch (`h 20`, padding 1, `surface.1`, segments `h 18`, `padding:0 7px`, the page
/// shown `surface.4` / `text.1`, the others `text.2`). A tab bank's pages are its pads (behind
/// any overview page): each segment leads with a lamp (`surface.5`, lit in the track's playing
/// colour while the pad sounds) and selects its pad locally, without writing a parameter.
fn page_switch(
    cu: &mut Ui,
    ctx: &mut ViewCtx<'_>,
    card: &Card,
    palette: &TrackPalette,
    rect: Rect,
) {
    let t = ctx.lang;
    let group = cu.new_child(
        UiBuilder::new()
            .max_rect(rect)
            .id_salt("komponist_device_pages")
            .accessibility_role(Role::RadioGroup)
            .accessibility_label(t.devices_pages()),
    );
    group_bounds(&group, rect);
    px::fill(
        group.painter(),
        rect,
        metrics::HEAD_RADIUS,
        color32(color::SURFACE_1),
    );
    let style = typography::SMALL;
    let mut x = rect.left() + metrics::PAGES_PAD;
    let shown = card.page.min(card.layout.pages.len().saturating_sub(1));
    let lamp = lamp_room(card);
    let lamps = card
        .pad_bank()
        .map(|bank| tab_lamps(bank, card.pad_activity.as_ref()))
        .unwrap_or_default();
    for (i, page) in card.layout.pages.iter().enumerate() {
        let g = w::galley(
            &group,
            &page.name,
            fonts::font_id(&style),
            style.line_height,
        );
        let seg_w = g.size().x.ceil() + lamp + 2.0 * komponist_tokens::widget::pages::SEG_PADDING_X;
        let seg = Rect::from_min_size(
            pos2(x, rect.top() + metrics::PAGES_PAD),
            vec2(seg_w, komponist_tokens::widget::pages::SEG_H),
        );
        let id = group.scope_id().with(("page", i));
        let r = group.interact(seg, id, Sense::click());
        let on = i == shown;
        r.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, on, &page.name));
        if on {
            px::fill(
                group.painter(),
                seg,
                metrics::PAGE_SEGMENT_RADIUS,
                color32(color::SURFACE_4),
            );
        } else if r.hovered() {
            px::fill(
                group.painter(),
                seg,
                metrics::PAGE_SEGMENT_RADIUS,
                color32(color::SURFACE_3),
            );
        }
        if focus::ring_visible(&r) {
            focus::paint_ring(group.painter(), seg, metrics::PAGE_SEGMENT_RADIUS);
        }
        let ink = if on { color::TEXT_1 } else { color::TEXT_2 };
        let text = Rect::from_min_max(pos2(seg.left() + lamp, seg.top()), seg.max);
        let pos = w::text_pos_centered(text, &g, group.pixels_per_point());
        if lamp > 0.0 {
            let glow = lamps.get(i).copied().unwrap_or_default();
            let fill = color32(color::SURFACE_5).lerp_to_gamma(color32(palette.play), glow);
            let center = pos2(
                pos.x - metrics::PAD_LAMP_GAP - metrics::PAD_LAMP / 2.0,
                seg.center().y,
            );
            group
                .painter()
                .circle_filled(center, metrics::PAD_LAMP / 2.0, fill);
        }
        group.painter().galley(pos, g, color32(ink));
        // A pad's tab counts also when it is already open: after a hit chose the pad, the click
        // brings the step cursor to its row.
        let pad = card.pad_bank().and_then(|bank| bank.pad_of_page(i));
        if r.clicked() && (!on || pad.is_some()) {
            match (card.pad_bank(), pad) {
                (Some(_), Some(pad)) => super::choose_pad(group.ctx(), card.device, pad),
                (Some(_), None) => super::show_pad_overview(group.ctx(), card.device),
                (None, _) => ctx.send(Action::Ui(UiAction::SetDevicePage {
                    device: card.device,
                    page: i,
                })),
            }
            group.ctx().request_repaint();
        }
        x = seg.right() + metrics::PAGES_GAP;
    }
}

/// The context menu of the head: Öffnen, Bypass, Neu laden, Einklappen, Duplizieren, Entfernen;
/// opened by a right-click on the head or the ⋯ button (`more`).
fn menu(
    ctx: &mut ViewCtx<'_>,
    card: &Card,
    head: &Response,
    more: Option<Response>,
    at: &Placed<'_>,
) {
    let t = ctx.lang;
    if let Some(button) = &more
        && button.clicked()
    {
        ContextMenu::<Menu>::open_at(
            &head.ctx,
            head.id,
            button.rect.left_bottom() + vec2(0.0, 2.0),
        );
    }
    let mut open = Entry::action(t.devices_open(), Menu::Open);
    if !card.has_window_button() {
        open = open.disabled();
    }
    let mut reload = Entry::action(t.devices_reload(), Menu::Reload);
    if card.state == CardState::Missing {
        reload = reload.disabled();
    }
    let collapse_label = if card.collapsed {
        t.devices_expand()
    } else {
        t.devices_collapse()
    };
    let mut duplicate = Entry::action(t.devices_duplicate(), Menu::Duplicate);
    if card.instrument {
        duplicate = duplicate.disabled();
    }
    let mut entries = vec![
        open,
        Entry::action(t.devices_bypass(), Menu::Bypass).checked(card.bypass),
        reload,
        Entry::separator(),
        Entry::action(collapse_label, Menu::Collapse),
        duplicate,
        Entry::separator(),
        Entry::action(t.devices_remove(), Menu::Remove),
    ];
    let labels: Vec<_> = card
        .asset_slots
        .iter()
        .map(|(slot, _)| {
            use komponist_plugin_contract::device_assets::AssetStatus;
            let status = match &slot.status {
                AssetStatus::Empty => t.plugin_file_empty(),
                AssetStatus::Loading => t.plugin_file_loading(),
                AssetStatus::Ready => t.plugin_file_ready(),
                AssetStatus::Missing => t.plugin_file_missing(),
                AssetStatus::Failed(_) => t.plugin_file_failed(),
            };
            t.plugin_file_slot(&slot.label, status)
        })
        .collect();
    let actions: Vec<_> = card
        .asset_slots
        .iter()
        .map(|(slot, linked)| {
            let clear = Entry::action(t.plugin_file_remove(), Menu::ClearAsset(slot.id));
            [
                Entry::action(t.plugin_file_choose(), Menu::PickAsset(slot.id)),
                if *linked { clear } else { clear.disabled() },
            ]
        })
        .collect();
    let asset_entries: Vec<_> = labels
        .iter()
        .zip(&actions)
        .map(|(label, actions)| Entry::submenu(label, actions))
        .collect();
    if !asset_entries.is_empty() {
        entries.insert(3, Entry::submenu(t.plugin_file_caption(), &asset_entries));
    }
    if card.user_presets {
        entries.insert(
            1,
            Entry::action(t.devices_preset_load_file(), Menu::LoadUserPreset),
        );
        entries.insert(
            2,
            Entry::action(t.devices_preset_save_file(), Menu::SaveUserPreset),
        );
    }
    let device = card.device;
    let presets = if !card.bundled
        && card.presets
        && (ContextMenu::<Menu>::is_open(&head.ctx, head.id) || head.secondary_clicked())
    {
        ctx.project
            .find_device(device)
            .map_or(&[][..], |(_, _, device)| {
                ctx.engine.host().clap_presets(device)
            })
    } else {
        &[]
    };
    let label = (!presets.is_empty()).then(|| {
        card.preset_name.as_ref().map_or_else(
            || t.devices_preset().into(),
            |_| t.devices_preset_name(current_preset(t, card)),
        )
    });
    let selected = with_preset_entries(t, presets, Menu::ApplyPreset, |items| {
        let mut entries = entries;
        if let Some(label) = label.as_deref() {
            entries.insert(1, Entry::scrollable_submenu(label, items).elide_label());
        }
        ContextMenu::new(t.devices_device(), &entries).show_on(head)
    });
    match selected {
        Some(Menu::ApplyPreset(index)) => ctx.send(Action::Plugin(PluginAction::ApplyClapPreset {
            device,
            source: presets[index].source.clone(),
        })),
        Some(Menu::Open) => ctx.send(Action::Plugin(PluginAction::OpenWindow(device))),
        Some(Menu::Bypass) => ctx.send(Action::Edit(EditAction::SetDeviceBypass {
            device,
            bypass: !card.bypass,
        })),
        Some(Menu::Reload) => ctx.send(Action::Plugin(PluginAction::Reload(device))),
        Some(Menu::Collapse) => ctx.send(Action::Ui(UiAction::ToggleDeviceCollapsed {
            device,
            all: false,
        })),
        Some(Menu::Duplicate) => ctx.send(Action::Edit(EditAction::CopyDevice {
            device,
            to: komponist_model::ChannelRef::Track(at.track.id),
            index: at.index + 1,
        })),
        Some(Menu::Remove) => ctx.send(Action::Edit(EditAction::RemoveDevice(device))),
        Some(Menu::SaveUserPreset) => {
            ctx.send(Action::Plugin(PluginAction::SaveUserPreset(device)))
        }
        Some(Menu::LoadUserPreset) => {
            ctx.send(Action::Plugin(PluginAction::LoadUserPreset(device)))
        }
        Some(Menu::PickAsset(slot)) => {
            ctx.send(Action::Plugin(PluginAction::PickPluginAsset {
                device,
                slot,
            }));
        }
        Some(Menu::ClearAsset(slot)) => ctx.send(Action::Plugin(PluginAction::SetPluginAsset {
            device,
            slot,
            path: None,
        })),
        None => {}
    }
}

/// Dropping on the head selects the only slot, or assigns one file to each slot in display order.
fn asset_drop(ui: &Ui, ctx: &mut ViewCtx<'_>, card: &Card, head: Rect) {
    let files = ui.input_mut(|input| {
        if card.asset_slots.is_empty()
            || input.raw.dropped_files.len() != card.asset_slots.len()
            || !input
                .pointer
                .hover_pos()
                .is_some_and(|pos| head.contains(pos))
            || input
                .raw
                .dropped_files
                .iter()
                .any(|file| file.path().as_os_str().is_empty())
        {
            return Vec::new();
        }
        std::mem::take(&mut input.raw.dropped_files)
            .into_iter()
            .map(|file| file.path().to_path_buf())
            .collect::<Vec<_>>()
    });
    if !files.is_empty() {
        ctx.send(Action::Plugin(PluginAction::DropPluginAssets {
            device: card.device,
            files,
        }));
    }
}

/// The cells of the current page on the grid, and the dividers between function groups.
fn cells_body(
    cu: &mut Ui,
    ctx: &mut ViewCtx<'_>,
    card: &Card,
    at: &Placed<'_>,
    body: Rect,
    area: Rect,
) {
    let Some(page) = card.current_page() else {
        return;
    };
    let ppp = cu.pixels_per_point();
    let pad = device::grid::PADDING;
    let step = device::grid::CELL[0] + device::grid::GAP;
    let top = area.top();
    for d in &page.dividers {
        let x = body.left() + pad + f32::from(*d + 1) * step - device::grid::GAP / 2.0;
        px::vline(
            cu.painter(),
            px::snap(x, ppp),
            top + pad..=body.bottom() - pad,
            color32(color::LINE_1),
        );
    }
    // The state warning above the cells pushes them down; cells that no longer fit are not drawn
    // (no clipped knobs).
    let palette = TrackPalette::new(at.track.hue.0);
    let origin = pos2(body.left(), area.top());
    if let Some(layout) = &card.native_layout
        && let Some(native_page) = card.native_page()
    {
        let lang = komponist_ui::lang(cu.ctx()).code();
        let row_step = device::grid::CELL[1] + device::grid::GAP;
        for heading in &native_page.headings {
            let Some(text) = layout.label(&heading.labels, lang) else {
                continue;
            };
            let rect = Rect::from_min_size(
                origin
                    + vec2(
                        pad + f32::from(heading.col) * step,
                        pad + f32::from(heading.row) * row_step,
                    ),
                vec2(
                    f32::from(heading.cols) * step - device::grid::GAP,
                    size::CONTROL_COMPACT,
                ),
            );
            if rect.bottom() <= body.bottom() {
                let response = cu.allocate_rect(rect, Sense::hover());
                response.widget_info(|| WidgetInfo::labeled(Role::Label, true, text));
                cu.painter().with_clip_rect(rect).text(
                    rect.left_center(),
                    egui::Align2::LEFT_CENTER,
                    text,
                    fonts::font_id(&typography::SMALL),
                    color32(color::TEXT_2),
                );
            }
        }
    }
    let choice_defaults = super::cells::choice_defaults(&card.layout);
    // Only opt-in dropdowns reserve their whole row and lend their two columns
    // to the preceding knob pair while the driver selects an empty binding.
    let expanded: Vec<_> = card
        .native_page()
        .into_iter()
        .flat_map(|page| &page.cells)
        .filter(|cell| cell.expand_knobs)
        .filter_map(|cell| {
            let entry = cell.value_variants.first()?;
            let driver = card.params.iter().find(|p| p.wire == entry.param_id)?;
            let minimum = card.wire_value(driver, driver.info.range().0);
            entry
                .binding_at(card.wire_value(driver, driver.value), minimum)
                .is_none()
                .then_some((cell.row, cell.col))
        })
        .collect();
    for cell in &page.cells {
        let mut rect = cell_rect(cell).translate(origin.to_vec2());
        if let Some(&(_, end)) = expanded
            .iter()
            .find(|&&(row, end)| row == cell.row && (end - 2..=end).contains(&cell.col))
        {
            if cell.col == end {
                continue;
            }
            if cell.col == end - 1 {
                rect = rect.translate(vec2(step, 0.));
            }
            rect.max.x += step;
        }
        if rect.bottom() <= body.bottom() {
            let mut out = Vec::new();
            super::cells::draw_cell(cu, &mut out, card, &palette, cell, rect, &choice_defaults);
            for action in out {
                ctx.send(action);
            }
        }
    }
}

/// A message block (`msgS`: padding 12, gap 8): title in `type.ui` semibold `title_color`, the
/// text in `type.small` `text.2`. Returns the y where the next part goes.
fn message(
    cu: &mut Ui,
    card: &Card,
    body: Rect,
    title: &str,
    text: Option<&str>,
    title_color: Srgba,
) -> f32 {
    let pad = metrics::MESSAGE_PAD;
    let x = body.left() + pad;
    let width = card.width - 2.0 * pad;
    let mut y = body.top() + pad;
    let style = typography::UI;
    let marked;
    let shown = if title_color == color::STATE_WARNING {
        marked = w::problem::marked(title);
        marked.as_str()
    } else {
        title
    };
    let g = w::galley(
        cu,
        shown,
        w::font_at(&style, wm::SEMIBOLD),
        style.line_height,
    );
    y = place(cu, g, title, x, y, title_color) + metrics::MESSAGE_GAP;
    if let Some(text) = text {
        let small = typography::SMALL;
        let mut job = fonts::layout_job(text, &small, color32(color::TEXT_2));
        job.wrap.max_width = width;
        let g = cu.painter().layout_job(job);
        y = place(cu, g, text, x, y, color::TEXT_2) + metrics::MESSAGE_GAP;
    }
    y
}

/// Paints `g` at (`x`, `y`) as a label named `text`; returns its bottom.
fn place(cu: &mut Ui, g: Arc<Galley>, text: &str, x: f32, y: f32, color: Srgba) -> f32 {
    let ppp = cu.pixels_per_point();
    let pos = pos2(px::snap(x, ppp), px::snap(y, ppp));
    let r = cu.allocate_rect(Rect::from_min_size(pos, g.size()), Sense::hover());
    r.widget_info(|| WidgetInfo::labeled(Role::Label, true, text));
    let bottom = pos.y + g.size().y;
    cu.painter().galley(pos, g, color32(color));
    bottom
}

#[cfg(test)]
mod tests {
    use komponist_plugin_contract::native_layout::{MAX_PADS, Pad, PadPresentation};

    use super::*;

    fn bank(overview: bool) -> PadBank {
        let pad = |note| Pad {
            note,
            asset_slot: None,
            name: Some([("en".to_owned(), format!("Pad {note}"))].into()),
            note_name: None,
            articulations: Vec::new(),
        };
        PadBank {
            pads: vec![pad(36), pad(38), pad(42)],
            presentation: PadPresentation::Tabs,
            overview,
            activity_tap: Some("pads".into()),
            follow_param: None,
        }
    }

    #[test]
    fn a_lamp_glows_from_the_strike_to_the_end_of_its_pad_and_the_overview_with_the_brightest() {
        let mut playheads = [None; MAX_PADS];
        playheads[1] = Some(0.25);
        playheads[2] = Some(0.75);
        let activity = PadActivity {
            hit: 2,
            last_pad: 2,
            playheads,
        };
        assert_eq!(tab_lamps(&bank(false), Some(&activity)), [0.0, 0.75, 0.25]);
        assert_eq!(
            tab_lamps(&bank(true), Some(&activity)),
            [0.75, 0.0, 0.75, 0.25]
        );
        // Without a fresh frame every lamp is dark.
        assert_eq!(tab_lamps(&bank(true), None), [0.0; 4]);
    }
}
