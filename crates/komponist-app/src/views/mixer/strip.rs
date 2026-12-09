//! One channel strip: painted top to bottom ([`Rows`]), with the WP-20/21 widgets (knob,
//! toggles, fader, meter, level value) on their places, the insert slots and the reserved sends.

use egui::{
    Align, Layout, Modifiers, Pos2, Rect, Response, Role, Sense, Ui, UiBuilder, WidgetInfo, pos2,
    vec2,
};
use komponist_i18n::Lang;
use komponist_model::automation::AutomationTarget;
use komponist_model::edits::{ChannelProp, TrackProp};
use komponist_model::format::{fmt_db, fmt_pan};
use komponist_model::{ChannelRef, DeviceId, PluginRef};
use komponist_tokens::egui_support::color32;
use komponist_tokens::{color, radius, size, track, typography};
use komponist_ui::state::{self, State};
use komponist_ui::widgets::context_menu::{ContextMenu, Entry};
use komponist_ui::widgets::fader::{DbValue, Fader};
use komponist_ui::widgets::knob::Knob;
use komponist_ui::widgets::meter::{Meter, MeterState};
use komponist_ui::widgets::rename_field::{RenameField, RenameOutcome, RenameState};
use komponist_ui::widgets::toggle::{ToggleEvent, ToggleKind, TrackToggle};
use komponist_ui::widgets::tooltip::Tip;
use komponist_ui::widgets::value_menu;
use komponist_ui::widgets::{self as w, metrics as wm};
use komponist_ui::{fonts, px};

use super::Rename;
use super::metrics::{self as m, Tier};
use super::model::{Insert, SlotState, Strip, move_target_in, slot_at};
use crate::actions::{
    Action, DropTarget, EditAction, PluginAction, SelectMode, SelectionChange, UiAction,
};
use crate::meters::Meters;
use crate::platform::Platform;
use crate::views::devices::add_menu;
use crate::views::devices::model::{Placement, place_plugin};
use crate::views::late;
use crate::views::routing::widgets as routing_widgets;
use crate::views::routing::{self, OutputDrop, TrackDrag, metrics as rm};
use crate::views::track_macros::{Control, channel_control};
use crate::views::{ViewCtx, elided_galley, group_bounds};

/// The drag payload of an insert slot being reordered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SlotDrag {
    /// The device.
    pub device: DeviceId,
    /// Its channel.
    pub channel: ChannelRef,
    /// Its index in the chain.
    pub from: usize,
}

/// Where the parts of a strip lie (the `isMixer` markup, top to bottom).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rows {
    /// The colour bar.
    pub bar: Rect,
    /// The name row with its padding (`accent.surface` when selected).
    pub name: Rect,
    /// The instrument line.
    pub line: Rect,
    /// "Inserts", if shown.
    pub inserts_label: Option<Rect>,
    /// The insert box.
    pub inserts: Rect,
    /// "Sends" and the two reserved rows, if shown.
    pub sends: Option<(Rect, Rect)>,
    /// The pan knob (28 × 28 right of the pan value; Ø 20 at the right end of the values row in
    /// the lean strip).
    pub knob: Rect,
    /// The pan value next to the knob (empty in the lean strip).
    pub pan_value: Rect,
    /// The toggles row.
    pub toggles: Rect,
    /// The fader area (fader and meter).
    pub fader: Rect,
    /// The values row (level left; peak right, or the pan knob in the lean strip).
    pub values: Rect,
    /// The output button above the values row (a project with buses, full strip).
    pub output: Option<Rect>,
}

impl Rows {
    /// The rows of a strip at `rect` in `tier`.
    pub fn new(rect: Rect, tier: Tier) -> Rows {
        use typography::{LABEL, UI, VALUE_M, VALUE_S};
        let (l, r) = (rect.left(), rect.right());
        let inner =
            |top: f32, h: f32| Rect::from_x_y_ranges(l + m::PAD_X..=r - m::PAD_X, top..=top + h);
        let full = |top: f32, h: f32| Rect::from_x_y_ranges(l..=r, top..=top + h);
        let bar = full(rect.top(), m::COLOR_BAR);
        let name = full(bar.bottom(), m::NAME_TOP + UI.line_height + m::NAME_BOTTOM);
        if tier.lean {
            return Rows::lean(rect, bar, name);
        }
        let line = inner(
            name.bottom() + m::INSTRUMENT_TOP,
            typography::UI_XS.line_height,
        );
        let mut y = line.bottom() + m::INSERTS_LABEL_TOP;
        let inserts_label = tier.inserts_label.then(|| {
            let r = inner(y, LABEL.line_height);
            y = r.bottom() + m::LABEL_BOTTOM;
            r
        });
        let inserts = inner(y, tier.inserts_height());
        y = inserts.bottom();
        let sends = tier.sends.then(|| {
            let label = inner(y + m::SENDS_LABEL_TOP, LABEL.line_height);
            let rows = inner(
                label.bottom() + m::LABEL_BOTTOM,
                m::rows_height(tier.send_rows.max(m::SEND_ROWS)),
            );
            y = rows.bottom();
            (label, rows)
        });
        // The pan value stands right of the knob, the pair spans the inner width.
        let knob = Rect::from_min_size(
            pos2(l + m::PAD_X, y + m::PAN_TOP),
            vec2(size::KNOB, size::KNOB),
        );
        let pan_value = Rect::from_x_y_ranges(
            knob.right() + m::PAN_GAP..=r - m::PAD_X,
            knob.center().y - VALUE_S.line_height / 2.0
                ..=knob.center().y + VALUE_S.line_height / 2.0,
        );
        let toggles = full(knob.bottom() + m::PAN_BOTTOM, m::TOGGLE[1]);
        let values_h = m::VALUES_TOP + VALUE_M.line_height + m::VALUES_BOTTOM;
        let values = inner(
            rect.bottom() - values_h + m::VALUES_TOP,
            VALUE_M.line_height,
        );
        let fader_top = toggles.bottom() + m::TOGGLES_BOTTOM;
        let output = tier
            .output
            .then(|| inner(rect.bottom() - values_h - m::SLOT_HEIGHT, m::SLOT_HEIGHT));
        let out_h = if tier.output { m::OUTPUT_ROW } else { 0.0 };
        let fader_bottom = (rect.bottom() - values_h - out_h).max(fader_top);
        let fader = full(fader_top, fader_bottom - fader_top);
        Rows {
            bar,
            name,
            line,
            inserts_label,
            inserts,
            sends,
            knob,
            pan_value,
            toggles,
            fader,
            values,
            output,
        }
    }

    /// Name, toggles, the fader down to the values row; the parts left out are
    /// empty rects at the name's foot.
    fn lean(rect: Rect, bar: Rect, name: Rect) -> Rows {
        use typography::VALUE_M;
        let l = rect.left();
        let r = rect.right();
        let d = size::KNOB_SMALL;
        let nothing = Rect::from_min_size(
            pos2(l + m::PAD_X, name.bottom()),
            vec2(rect.width() - 2.0 * m::PAD_X, 0.0),
        );
        let toggles = Rect::from_x_y_ranges(
            l..=r,
            name.bottom() + m::INSERTS_LABEL_TOP
                ..=name.bottom() + m::INSERTS_LABEL_TOP + m::TOGGLE[1],
        );
        let values_h = m::VALUES_TOP + VALUE_M.line_height + m::VALUES_BOTTOM;
        let values = Rect::from_x_y_ranges(
            l + m::PAD_X..=r - m::PAD_X,
            rect.bottom() - values_h + m::VALUES_TOP
                ..=rect.bottom() - values_h + m::VALUES_TOP + VALUE_M.line_height,
        );
        // The knob (Ø 20) is centred on the values row (16 px) and reaches into the paddings above
        // and below it, so it costs the fader no height.
        let knob =
            Rect::from_center_size(pos2(r - m::PAD_X - d / 2.0, values.center().y), vec2(d, d));
        let fader_top = toggles.bottom() + m::TOGGLES_BOTTOM;
        let fader_bottom = (rect.bottom() - values_h).max(fader_top);
        Rows {
            bar,
            name,
            line: nothing,
            inserts_label: None,
            inserts: nothing,
            sends: None,
            knob,
            pan_value: nothing,
            toggles,
            fader: Rect::from_x_y_ranges(l..=r, fader_top..=fader_bottom),
            values,
            output: None,
        }
    }
}

/// Runs `add` in a child of `ui` filling `rect`, laid out left to right from its top-left corner,
/// with a stable id.
fn place<R>(
    ui: &mut Ui,
    rect: Rect,
    salt: impl std::hash::Hash + std::fmt::Debug,
    add: impl FnOnce(&mut Ui) -> R,
) -> R {
    let mut child = ui.new_child(
        UiBuilder::new()
            .max_rect(rect)
            .id_salt(salt)
            .layout(Layout::left_to_right(Align::Min)),
    );
    add(&mut child)
}

/// Paints `text` in `font` left-aligned at `x` (or centred when `x` is `None`) in `rect`, cut
/// with "…" to the rect; returns the text's rect.
fn text(
    ui: &Ui,
    rect: Rect,
    text: &str,
    font: egui::FontId,
    line_height: f32,
    color: egui::Color32,
    centred: bool,
) -> Rect {
    let g = elided_galley(ui, text, font, line_height, rect.width());
    let ppp = ui.pixels_per_point();
    let pos = if centred {
        w::text_pos_centered(rect, &g, ppp)
    } else {
        w::text_pos(rect, &g, rect.left(), ppp)
    };
    let r = Rect::from_min_size(pos, g.size());
    ui.painter().galley(pos, g, color);
    r
}

/// A 1 px dashed border inside `rect` (`1px dashed`).
pub(crate) fn dashed_rect(ui: &Ui, rect: Rect, color: egui::Color32) {
    let ppp = ui.pixels_per_point();
    let r = px::snap_rect(rect, ppp);
    let lw = px::line_width(ppp);
    let stroke = egui::Stroke::new(lw, color);
    let half = lw / 2.0;
    let (l, t, rr, b) = (
        r.left() + half,
        r.top() + half,
        r.right() - half,
        r.bottom() - half,
    );
    let [dash, gap] = m::DASH;
    for side in [
        [pos2(l, t), pos2(rr, t)],
        [pos2(rr, t), pos2(rr, b)],
        [pos2(rr, b), pos2(l, b)],
        [pos2(l, b), pos2(l, t)],
    ] {
        ui.painter()
            .extend(egui::Shape::dashed_line(&side, stroke, dash, gap));
    }
}

/// The property a toggle switches on a track.
pub(super) fn toggle_prop(kind: ToggleKind, value: bool) -> TrackProp {
    match kind {
        ToggleKind::Mute => TrackProp::Channel(ChannelProp::Mute(value)),
        ToggleKind::Solo => TrackProp::Channel(ChannelProp::Solo(value)),
        ToggleKind::Arm => TrackProp::Arm(value),
        ToggleKind::Monitor => TrackProp::Monitor(value),
    }
}

/// The edit setting `prop` on the strip's channel.
fn channel_edit(s: &Strip, prop: ChannelProp) -> Action {
    Action::Edit(match s.channel {
        ChannelRef::Track(t) => EditAction::SetTrackProp {
            tracks: vec![t],
            prop: TrackProp::Channel(prop),
        },
        ChannelRef::Master => EditAction::SetMasterProp(prop),
    })
}

/// The selection mode of a click with `mods`: Strg toggles, Shift extends, else replace.
fn click_mode(mods: Modifiers) -> SelectMode {
    if mods.command || mods.ctrl {
        SelectMode::Toggle
    } else if mods.shift {
        SelectMode::Extend
    } else {
        SelectMode::Replace
    }
}

/// Selects the strip's track ("Kanalzug Klick"); a plain click also clears the clip selection,
/// so the inspector shows the track (as a header click does).
fn select(ctx: &mut ViewCtx<'_>, s: &Strip, mods: Modifiers) {
    let Some(track) = s.track() else {
        ctx.send(Action::Ui(UiAction::Select(SelectionChange::Master)));
        return;
    };
    let mode = click_mode(mods);
    if mode == SelectMode::Replace {
        ctx.send(Action::Ui(UiAction::Select(SelectionChange::Clips {
            clips: Vec::new(),
            mode: SelectMode::Replace,
        })));
    }
    ctx.send(Action::Ui(UiAction::Select(SelectionChange::Tracks {
        tracks: vec![track],
        mode,
    })));
}

/// The "Busse" label over the bus strips, in `text.4` like the other section labels.
pub(super) fn bus_label(ui: &mut Ui, lang: Lang, rect: Rect) {
    let g = w::styled_galley(ui, lang.routing_buses(), &typography::LABEL);
    let pos = w::text_pos(rect, &g, rect.left() + m::PAD_X, ui.pixels_per_point());
    ui.painter().galley(pos, g, color32(color::TEXT_4));
    let r = ui.interact(
        rect,
        ui.scope_id().with("komponist_mixer_bus_label"),
        Sense::hover(),
    );
    r.widget_info(|| WidgetInfo::labeled(Role::Label, true, lang.routing_buses()));
}

/// Draws strip `s` at `rect` (clipped to `clip`) and handles its controls. Returns the toggle
/// events of a track strip; the mixer applies them (drag across strips needs all strips).
pub(super) fn show(
    ui: &mut Ui,
    ctx: &mut ViewCtx<'_>,
    s: &Strip,
    rect: Rect,
    clip: Rect,
    tier: Tier,
    rename: &mut Option<Rename>,
) -> Vec<(ToggleKind, ToggleEvent)> {
    let key = match s.channel {
        ChannelRef::Track(t) => t.0,
        ChannelRef::Master => u64::MAX,
    };
    let mut ui = ui.new_child(
        UiBuilder::new()
            .max_rect(rect)
            .id_salt(("komponist_mixer_strip", key))
            .accessibility_role(Role::Group)
            .accessibility_label(if s.is_bus() {
                ctx.lang.routing_bus_strip(&s.name)
            } else {
                ctx.lang.mixer_strip(&s.name)
            }),
    );
    let ui = &mut ui;
    ui.set_clip_rect(rect.intersect(clip));
    group_bounds(ui, rect);
    let selected = s.selected;
    ui.ctx()
        .accesskit_node_builder(ui.unique_id(), |n| n.set_selected(selected));
    let mods = ui.input(|i| i.modifiers);
    let mut rows = Rows::new(rect, tier);
    let audio_track = s
        .track()
        .and_then(|track| ctx.project.track(track))
        .filter(|track| track.is_audio())
        .cloned();
    let input = if audio_track.is_some() && !tier.lean {
        let dy = size::CONTROL + komponist_tokens::space::SPACE_1;
        let input = Rect::from_min_size(
            pos2(
                rows.line.left(),
                rows.line.bottom() + komponist_tokens::space::SPACE_1,
            ),
            vec2(rows.line.width(), size::CONTROL),
        );
        let shift = vec2(0.0, dy);
        rows.inserts_label = rows.inserts_label.map(|r| r.translate(shift));
        rows.inserts = rows.inserts.translate(shift);
        rows.sends = rows
            .sends
            .map(|(a, b)| (a.translate(shift), b.translate(shift)));
        rows.knob = rows.knob.translate(shift);
        rows.pan_value = rows.pan_value.translate(shift);
        rows.toggles = rows.toggles.translate(shift);
        rows.fader.min.y = (rows.fader.top() + dy).min(rows.fader.bottom());
        Some(input)
    } else {
        None
    };

    // The strip itself: a click selects the track.
    let bg = ui.interact(rect, ui.scope_id().with("strip"), Sense::CLICK);
    if bg.clicked() {
        select(ctx, s, mods);
    }
    paint_frame(ui, s, &rows, rect);
    name_and_line(ui, ctx, s, &rows, mods, tier, rename);
    if let (Some(input), Some(track)) = (input, audio_track.as_ref()) {
        let project = std::sync::Arc::clone(ctx.project);
        crate::views::audio_inputs::input_button(ui, ctx, &project, track, input);
    }
    if let Some(label) = rows.inserts_label {
        let g = w::styled_galley(ui, ctx.lang.mixer_inserts(), &typography::LABEL);
        let pos = w::text_pos(label, &g, label.left(), ui.pixels_per_point());
        ui.painter()
            .galley(pos, g, fonts::style_color(&typography::LABEL));
        let r = ui.interact(label, ui.scope_id().with("inserts_label"), Sense::hover());
        r.widget_info(|| WidgetInfo::labeled(Role::Label, true, ctx.lang.mixer_inserts()));
    }
    inserts(ui, ctx, s, rows.inserts, tier);
    if s.is_bus() {
        bus_drop(ui, ctx, s, rect);
    }
    if let Some((label, sends)) = rows.sends {
        sends_area(ui, ctx, s, label, sends, tier);
    }
    if let (Some(out), Some(track)) = (rows.output, s.track().and_then(|t| ctx.project.track(t))) {
        let track = std::sync::Arc::clone(track);
        routing_widgets::output_button(ui, ctx, &track, out, "strip");
    }
    pan(ui, ctx, s, &rows, tier);
    let events = toggles(ui, ctx, s, rows.toggles);
    fader_and_meter(ui, ctx, s, rows.fader, mods);
    values(ui, ctx, s, rows.values, mods, tier);
    events
}

/// Background and track-colour bar.
fn paint_frame(ui: &Ui, s: &Strip, rows: &Rows, rect: Rect) {
    let painter = ui.painter();
    let ground = if s.is_master() || (s.is_bus() && !s.selected) {
        color::SURFACE_2
    } else if s.selected {
        color::CANVAS_STRIP_SELECTED
    } else {
        color::SURFACE_1
    };
    px::fill(painter, rect, 0.0, color32(ground));
    let bar = match s.hue {
        Some(h) if s.dim => komponist_tokens::track::dim_color(h),
        Some(h) => komponist_tokens::track::base_color(h),
        None => color::TEXT_2,
    };
    px::fill(painter, rows.bar, 0.0, color32(bar));
}

/// Name (a button that selects the track) and the instrument line.
fn name_and_line(
    ui: &mut Ui,
    ctx: &mut ViewCtx<'_>,
    s: &Strip,
    rows: &Rows,
    mods: Modifiers,
    tier: Tier,
    rename: &mut Option<Rename>,
) {
    let style = typography::UI;
    // The lean (dock) strip's routing chip stands at the right end of the name row.
    let chip = tier
        .lean
        .then(|| s.routing.as_ref().and_then(|r| r.chip.as_ref()))
        .flatten();
    let chip_rect = chip.map(|_| {
        Rect::from_min_size(
            pos2(
                rows.name.right() - m::PAD_X - rm::CHIP[0],
                rows.name.top() + m::NAME_TOP + style.line_height / 2.0 - rm::CHIP[1] / 2.0,
            ),
            vec2(rm::CHIP[0], rm::CHIP[1]),
        )
    });
    let text_right = chip_rect.map_or(rows.name.right() - m::PAD_X, |c| c.left() - m::PAD_X);
    let text_x = if tier.lean {
        rows.name.left() + m::PAD_X..=text_right
    } else {
        rows.line.x_range().into()
    };
    let line_rect = Rect::from_x_y_ranges(
        text_x,
        rows.name.top() + m::NAME_TOP..=rows.name.top() + m::NAME_TOP + style.line_height,
    );
    let fill = s
        .hue
        .map_or(color::SURFACE_4, |hue| track::mixer_name_color(hue, s.dim));
    px::fill(
        ui.painter(),
        line_rect.expand2(vec2(radius::S, 0.0)),
        radius::S,
        color32(fill),
    );
    let ink = if s.dim {
        color::TEXT_2
    } else {
        color::TEXT_WHITE
    };
    text(
        ui,
        line_rect,
        &s.name,
        w::font_at(&style, wm::SEMIBOLD),
        style.line_height,
        color32(ink),
        false,
    );
    let sense = if s.is_master() {
        Sense::CLICK
    } else {
        Sense::click_and_drag()
    };
    let r = ui.interact(rows.name, ui.scope_id().with("name"), sense);
    if s.is_master() {
        let selected = s.selected;
        r.widget_info(|| WidgetInfo::selected(Role::Button, true, selected, &s.name));
        if r.clicked() {
            select(ctx, s, mods);
        }
    } else {
        let selected = s.selected;
        r.widget_info(|| WidgetInfo::selected(Role::Button, true, selected, &s.name));
        if r.clicked() {
            select(ctx, s, mods);
        }
        if let Some(track) = s.track() {
            name_rename(ui, ctx, s, track, &r, line_rect, rename);
            // Dragged onto a bus strip it sets the track's output (`bus_drop`).
            let tracks = if selected {
                ctx.project
                    .tracks
                    .iter()
                    .map(|t| t.id)
                    .filter(|t| ctx.ui.selection.tracks.contains(t))
                    .collect()
            } else {
                vec![track]
            };
            r.dnd_set_drag_payload(TrackDrag { tracks });
        }
    }
    if let (Some(chip), Some(rect), Some(track)) = (
        chip,
        chip_rect,
        s.track().and_then(|t| ctx.project.track(t)).cloned(),
    ) {
        routing_widgets::routing_chip(ui, ctx, &track, rect, chip);
    }
    // The lean strip has no instrument line (owner decision 2026-11-14): the name's tooltip and
    // its AccessKit description carry it.
    if tier.lean && !s.line.is_empty() {
        Tip::new(&s.line).attach(&r);
        let line = s.line.clone();
        ui.ctx()
            .accesskit_node_builder(r.id, |n| n.set_description(line));
    }
    let small = typography::UI_XS;
    if !s.line.is_empty() && !tier.lean {
        text(
            ui,
            rows.line,
            &s.line,
            fonts::font_id(&small),
            small.line_height,
            color32(color::TEXT_3),
            false,
        );
        let r = ui.interact(rows.line, ui.scope_id().with("line"), Sense::hover());
        r.widget_info(|| WidgetInfo::labeled(Role::Label, true, &s.line));
    }
}

/// Rename in place (double-click on the name, "Umbenennen" in the name's context menu, F2) of a
/// track or bus strip: the text field over the name while `rename` is `track`'s.
fn name_rename(
    ui: &mut Ui,
    ctx: &mut ViewCtx<'_>,
    s: &Strip,
    track: komponist_model::TrackId,
    name: &Response,
    rect: Rect,
    rename: &mut Option<Rename>,
) {
    let t = ctx.lang;
    if name.double_clicked() {
        *rename = Some(Rename {
            track,
            edit: RenameState::new(&s.name),
        });
    }
    let mut entries = vec![Entry::action(t.routing_rename(), false)];
    if s.is_bus() {
        entries.push(Entry::action(t.routing_record_bus(), true));
    }
    let menu = if s.is_bus() {
        t.routing_kind_bus()
    } else {
        t.arrangement_track_menu()
    };
    if let Some(record) = ContextMenu::new(menu, &entries).show_on(name) {
        if record {
            ctx.send(Action::Edit(EditAction::RecordBus(track)));
            return;
        }
        *rename = Some(Rename {
            track,
            edit: RenameState::new(&s.name),
        });
    }
    if rename.as_ref().is_some_and(|r| r.track == track) {
        rename_field(ui, ctx, s, track, rect, rename);
    }
}

/// The text field of a strip being renamed: over the name, `surface.0` with an accent ring; Enter
/// (or a click elsewhere) applies the trimmed name unless it is empty or unchanged, Esc discards
/// (the same rules and the same edit as the header's and the inspector's field).
fn rename_field(
    ui: &mut Ui,
    ctx: &mut ViewCtx<'_>,
    s: &Strip,
    track: komponist_model::TrackId,
    rect: Rect,
    rename: &mut Option<Rename>,
) {
    let Some(state) = rename.as_mut() else {
        return;
    };
    let id = ui.scope_id().with("rename");
    let font = w::font_at(&typography::UI, wm::SEMIBOLD);
    let label = ctx.lang.arrangement_rename();
    // `cancel_unfocused`: the mixer was not shown for a while, the field lost its focus unseen.
    let outcome = RenameField::new(&mut state.edit, id, label, &s.name, font)
        .cancel_unfocused()
        .show(ui, rect);
    match outcome {
        RenameOutcome::Editing => {}
        RenameOutcome::Commit(name) => {
            ctx.send(Action::Edit(EditAction::SetTrackProp {
                tracks: vec![track],
                prop: TrackProp::Name(name),
            }));
            *rename = None;
        }
        RenameOutcome::Cancel => *rename = None,
    }
}

/// The insert slots, "+", drag to reorder and drops from the browser.
fn inserts(ui: &mut Ui, ctx: &mut ViewCtx<'_>, s: &Strip, area: Rect, tier: Tier) {
    let rows = tier.insert_rows;
    let mut spans = Vec::with_capacity(s.inserts.len());
    let alt = ui.input(|i| i.modifiers.alt);
    for (i, insert) in s.inserts.iter().enumerate() {
        let top = area.top() + i as f32 * (m::SLOT_HEIGHT + m::SLOT_GAP);
        let slot = Rect::from_min_size(pos2(area.left(), top), vec2(area.width(), m::SLOT_HEIGHT));
        if i >= rows || slot.bottom() > area.bottom() + 0.5 {
            break;
        }
        spans.push((slot.top(), slot.bottom()));
        let response = slot_widget(ui, s, insert, slot);
        if response.clicked() {
            if alt {
                ctx.send(Action::Edit(EditAction::SetDeviceBypass {
                    device: insert.device,
                    bypass: !insert.bypass,
                }));
            } else if insert.internal {
                ctx.send(Action::Ui(UiAction::RevealDevice(insert.device)));
            } else {
                ctx.send(Action::Plugin(PluginAction::OpenWindow(insert.device)));
            }
        }
        if !insert.instrument {
            response.dnd_set_drag_payload(SlotDrag {
                device: insert.device,
                channel: s.channel,
                from: i,
            });
        }
    }
    let n = s.inserts.len();
    let plus_top = area.top() + n as f32 * (m::SLOT_HEIGHT + m::SLOT_GAP);
    let plus = Rect::from_min_size(
        pos2(area.left(), plus_top),
        vec2(area.width(), m::SLOT_HEIGHT),
    );
    if n < rows && plus.bottom() <= area.bottom() + 0.5 {
        add_slot(ui, ctx, s, plus);
    }
    drop_over(ui, ctx, s, area, &spans);
}

/// One insert slot: `surface.3` for the instrument (semibold), `surface.2` for effects, the
/// plugin name in Sans 10 ([`typography::UI_XS`]); bypassed, loading and dim in `text.3`, crashed and missing in
/// `state.error`.
fn slot_widget(ui: &mut Ui, s: &Strip, insert: &Insert, rect: Rect) -> Response {
    let sense = if insert.instrument {
        Sense::click()
    } else {
        Sense::click_and_drag()
    };
    let response = ui.interact(rect, ui.scope_id().with(("slot", insert.device.0)), sense);
    let st = State::of(ui, &response);
    let base = if insert.instrument { 3 } else { 2 };
    px::fill(ui.painter(), rect, radius::S, state::surface_for(base, st));
    let ink = match insert.state {
        SlotState::Crashed
        | SlotState::LoadFailed
        | SlotState::Unresponsive
        | SlotState::Missing => color::STATE_WARNING,
        SlotState::Loading => color::TEXT_3,
        SlotState::Ok if insert.late.is_some() => color::METER_LOUD,
        SlotState::Ok if insert.bypass || s.dim => color::TEXT_3,
        SlotState::Ok => color::TEXT_1,
    };
    let marked;
    let text_name = if ink == color::STATE_WARNING {
        marked = w::problem::marked(&insert.name);
        marked.as_str()
    } else {
        &insert.name
    };
    let style = typography::UI_XS;
    let font = if insert.instrument {
        w::font_at(&style, wm::SEMIBOLD)
    } else {
        fonts::font_id(&style)
    };
    text(
        ui,
        rect.shrink2(vec2(m::SLOT_PAD_X, 0.0)),
        text_name,
        font,
        style.line_height,
        color32(ink),
        false,
    );
    if st.focused {
        komponist_ui::focus::paint_ring(ui.painter(), rect, radius::S);
    }
    let t = komponist_ui::lang(ui.ctx());
    let name = t.mixer_insert(&insert.name);
    let bypass = insert.bypass;
    response.widget_info(|| {
        let mut info = WidgetInfo::labeled(Role::Button, true, &name);
        info.current_text_value = match insert.late {
            Some(_) => Some(t.late_label().to_owned()),
            None => bypass.then(|| t.mixer_slot_bypass().to_owned()),
        };
        info
    });
    let late_text = insert.late.map(|n| t.late_blocks(n));
    Tip::new(&insert.name)
        .detail(late_text.as_deref().unwrap_or(insert.detail(t)))
        .attach(&response);
    if insert.late.is_some() {
        late::repaint_when_expired(ui.ctx());
    }
    if response.hovered() || response.dragged() {
        ui.ctx().set_cursor_icon(if response.dragged() {
            egui::CursorIcon::Grabbing
        } else {
            egui::CursorIcon::PointingHand
        });
    }
    response
}

/// The "+" slot: a dashed `line.1` frame; opens the add menu ([`add_menu`]) below it for the
/// strip's chain (audio effects only on the master).
fn add_slot(ui: &mut Ui, ctx: &mut ViewCtx<'_>, s: &Strip, rect: Rect) {
    let response = ui.interact(rect, ui.scope_id().with("add"), Sense::click());
    let st = State::of(ui, &response);
    if st.hovered || st.pressed {
        px::fill(ui.painter(), rect, radius::S, state::surface_for(1, st));
    }
    dashed_rect(ui, rect, color32(color::LINE_1));
    let style = typography::SMALL;
    text(
        ui,
        rect,
        "+",
        fonts::font_id(&style),
        style.line_height,
        state::text_for(color::TEXT_3, st),
        true,
    );
    if st.focused {
        komponist_ui::focus::paint_ring(ui.painter(), rect, radius::S);
    }
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, ctx.lang.mixer_add_effect()));
    Tip::new(ctx.lang.mixer_add_effect())
        .detail(ctx.lang.mixer_add_effect_detail())
        .attach(&response);
    add_menu::show(ui, ctx, &response, s.channel, add_menu::Anchor::Below);
}

/// A slot of this strip or a browser plugin dragged over the strip: the 2 px accent line at the
/// insert position (a ring around the instrument for an instrument), the action on release.
fn drop_over(ui: &mut Ui, ctx: &mut ViewCtx<'_>, s: &Strip, area: Rect, spans: &[(f32, f32)]) {
    let dnd = ui.ctx().clone();
    let Some(pos) = ui.input(|i| i.pointer.hover_pos()) else {
        return;
    };
    let strip = ui.max_rect();
    if !strip.contains(pos) || !ui.clip_rect().contains(pos) {
        return;
    }
    let released = ui.input(|i| i.pointer.any_released());
    let first = s.first_effect_slot();
    let slot = if area.contains(pos) {
        slot_at(spans, pos.y)
    } else {
        s.inserts.len()
    };
    let line_at = |ui: &Ui, slot: usize| {
        let y = match spans.get(slot) {
            Some((top, _)) => top - m::SLOT_GAP / 2.0,
            None => spans
                .last()
                .map_or(area.top(), |(_, bottom)| bottom + m::SLOT_GAP / 2.0),
        };
        let line = Rect::from_x_y_ranges(
            area.x_range(),
            y - m::INSERT_LINE / 2.0..=y + m::INSERT_LINE / 2.0,
        );
        px::fill(ui.painter(), line, 0.0, color32(color::ACCENT));
    };
    if let Some(drag) = egui::DragAndDrop::payload::<SlotDrag>(&dnd) {
        if drag.channel != s.channel || !area.contains(pos) {
            return;
        }
        // A MIDI effect stays in front of the instrument, any other effect behind it.
        let (lo, hi) = if s.inserts.get(drag.from).is_some_and(|i| i.midi) {
            (0, s.midi_effect_count())
        } else {
            (first, usize::MAX)
        };
        let Some(to) = move_target_in(drag.from, slot, lo, hi) else {
            return;
        };
        line_at(ui, slot.clamp(lo, hi.max(lo)));
        if released {
            egui::DragAndDrop::clear_payload(&dnd);
            ctx.send(Action::Edit(EditAction::MoveDevice {
                device: drag.device,
                to_index: to,
            }));
        }
        return;
    }
    let Some(plugin) = egui::DragAndDrop::payload::<PluginRef>(&dnd) else {
        return;
    };
    let Some(role) = ctx.engine.host().role(&plugin) else {
        return;
    };
    let midi = s.midi_effect_count();
    let Some(place) = place_plugin(role, s.is_master(), slot, first, midi) else {
        return;
    };
    match place {
        Placement::Instrument(at) => match spans.get(at) {
            Some((top, bottom)) => {
                let r = Rect::from_x_y_ranges(area.x_range(), *top..=*bottom);
                state::paint_select_ring(ui.painter(), r, radius::S);
            }
            None => line_at(ui, at),
        },
        Placement::Line(at) => line_at(ui, at),
    }
    let index = place.index();
    if released {
        egui::DragAndDrop::clear_payload(&dnd);
        ctx.send(Action::Plugin(PluginAction::Add {
            plugin: PluginRef::clone(&plugin),
            target: DropTarget::Chain {
                channel: s.channel,
                index,
            },
        }));
    }
}

/// A track header dragged over a bus strip (owner, 2026-11-15): the accent ring around the strip,
/// and on release the dragged tracks output to the bus (one undo step). A drop that would close a
/// loop is refused: no ring, the reason at the pointer, and on release in the status bar.
fn bus_drop(ui: &mut Ui, ctx: &mut ViewCtx<'_>, s: &Strip, rect: Rect) {
    let dnd = ui.ctx().clone();
    let (Some(bus), Some(drag)) = (s.track(), egui::DragAndDrop::payload::<TrackDrag>(&dnd)) else {
        return;
    };
    let Some(pos) = ui.input(|i| i.pointer.hover_pos()) else {
        return;
    };
    if !rect.contains(pos) || !ui.clip_rect().contains(pos) {
        return;
    }
    let released = ui.input(|i| i.pointer.any_released());
    match routing::output_drop(ctx.lang, ctx.project, &drag.tracks, bus) {
        OutputDrop::Set => {
            px::inner_border(ui.painter(), rect, color32(color::ACCENT));
            if released {
                egui::DragAndDrop::clear_payload(&dnd);
                ctx.send(Action::Edit(EditAction::SetOutput {
                    tracks: drag.tracks.clone(),
                    output: komponist_model::TrackOutput::Bus(bus),
                }));
            }
        }
        OutputDrop::Unchanged => {}
        OutputDrop::Refused(reason) => {
            let at = Rect::from_x_y_ranges(egui::Rangef::point(pos.x), rect.y_range());
            komponist_ui::tooltip::show_value(
                &dnd,
                egui::Id::unique(("komponist_mixer_output_refused", bus.0)),
                at,
                komponist_ui::tooltip::Placement::Above,
                &reason,
            );
            if released {
                egui::DragAndDrop::clear_payload(&dnd);
                ctx.send(Action::Ui(UiAction::ShowStatus {
                    text: reason,
                    kind: crate::ui_state::StatusKind::Info,
                }));
            }
        }
    }
}

/// "Sends" (a bus: "Eingänge") in `text.4`, then the send rows (WP-103, routing proposal 02-mixer-voll,
/// send variant B): one compact row per send, then the dashed "+" row. A bus has one info row
/// ("2 Spuren", "3 Sends") instead; it has no sends (owner decision 11 A). The list scrolls with
/// the wheel when it has more rows than the strips show.
fn sends_area(ui: &mut Ui, ctx: &mut ViewCtx<'_>, s: &Strip, label: Rect, rows: Rect, tier: Tier) {
    let title = if s.is_bus() {
        ctx.lang.routing_inputs()
    } else {
        ctx.lang.routing_sends()
    };
    let g = w::styled_galley(ui, title, &typography::LABEL);
    let pos = w::text_pos(label, &g, label.left(), ui.pixels_per_point());
    ui.painter().galley(pos, g, color32(color::TEXT_4));
    let area = label.union(rows);
    let r = ui.interact(area, ui.scope_id().with("sends"), Sense::hover());
    r.widget_info(|| WidgetInfo::labeled(Role::Label, true, title));
    let Some(r) = s.routing.as_ref() else {
        return;
    };
    let row_at = |i: usize| {
        let top = rows.top() + i as f32 * (rm::ROW_HEIGHT + rm::ROW_GAP);
        Rect::from_min_size(pos2(rows.left(), top), vec2(rows.width(), rm::ROW_HEIGHT))
    };
    if let Some(inputs) = &r.inputs {
        // A bus: what feeds it, as text in a quiet row.
        let rect = row_at(0);
        px::fill(ui.painter(), rect, radius::S, color32(color::SURFACE_2));
        let style = typography::UI_XS;
        text(
            ui,
            rect.shrink2(vec2(m::SLOT_PAD_X, 0.0)),
            inputs,
            fonts::font_id(&style),
            style.line_height,
            color32(color::TEXT_2),
            false,
        );
        let info = ui.interact(rect, ui.scope_id().with("inputs"), Sense::hover());
        info.widget_info(|| WidgetInfo::labeled(Role::Label, true, inputs));
        return;
    }
    let Some(track) = s.track().and_then(|t| ctx.project.track(t)).cloned() else {
        return;
    };
    // The list: the sends, then the "+" row; scrolled by whole rows.
    let items = r.sends.len() + 1;
    let visible = tier
        .send_rows
        .max(m::SEND_ROWS)
        .min(items.max(m::SEND_ROWS));
    let scroll_id = ui.scope_id().with("send_scroll");
    let mut first: usize = ui.data(|d| d.get_temp(scroll_id)).unwrap_or(0);
    let max_first = items.saturating_sub(visible);
    if ui.rect_contains_pointer(rows) && max_first > 0 {
        let delta = ui.input(|i| i.smooth_scroll_delta.y);
        if delta != 0.0 {
            first = if delta < 0.0 {
                (first + 1).min(max_first)
            } else {
                first.saturating_sub(1)
            };
            ui.input_mut(|i| i.smooth_scroll_delta = egui::Vec2::ZERO);
        }
    }
    first = first.min(max_first);
    ui.data_mut(|d| d.insert_temp(scroll_id, first));
    for slot in 0..visible {
        let item = first + slot;
        let rect = row_at(slot);
        if let Some(info) = r.sends.get(item) {
            routing_widgets::send_row(ui, ctx, info, rect, routing_widgets::RowKind::Compact);
        } else if item == r.sends.len() {
            routing_widgets::add_send_row(ui, ctx, &track, rect, false);
        }
    }
}

fn automation_value(
    ctx: &ViewCtx<'_>,
    strip: &Strip,
    target: &komponist_model::automation::AutomationTarget,
) -> Option<f32> {
    ctx.automation_value(strip.channel.into(), target)
}

fn automation_dot(ui: &Ui, at: egui::Pos2, s: &Strip) {
    let ink = s.hue.map_or(color::TEXT_2, |hue| {
        komponist_tokens::TrackPalette::new(hue).base
    });
    ui.painter().circle_filled(
        at,
        komponist_tokens::widget::knob::automation_dot::SIZE / 2.0,
        color32(ink),
    );
}

/// The pan knob ("Ziehen relativ, Shift fein, Doppelklick oder Alt-Klick Standard, Enter oder
/// Rechtsklick Texteingabe") and its value.
fn pan(ui: &mut Ui, ctx: &mut ViewCtx<'_>, s: &Strip, rows: &Rows, tier: Tier) {
    let target = AutomationTarget::Pan;
    let control = Control::new(ctx, s.channel.into(), target.clone());
    let mapped = control.as_ref().and_then(Control::value);
    let automated = mapped
        .is_none()
        .then(|| automation_value(ctx, s, &target))
        .flatten();
    let current = mapped
        .or(automated)
        .map_or(s.pan, |value| value * 2.0 - 1.0);
    let mut pan = current;
    if let Some(control) = &control {
        control.paint_ground(ui, rows.knob);
    }
    let name = ctx.lang.mixer_pan(&s.name);
    let response = place(ui, rows.knob, "pan", |ui| {
        let knob = Knob::pan(&mut pan, &name)
            .modulation(control.as_ref().and_then(Control::modulation))
            .redirect(control.as_ref().is_some_and(Control::redirects));
        ui.add(if tier.lean { knob.small() } else { knob })
    });
    if !channel_control(ui, ctx, control.as_ref(), &response, "undo-pan", || {
        channel_edit(s, ChannelProp::Pan(pan))
    }) {
        pan = current;
    }
    if let Some(control) = &control {
        if let Some(action) = control.value_menu(
            ctx.lang,
            &response,
            || fmt_pan(pan),
            || channel_edit(s, ChannelProp::Pan(0.0)),
        ) {
            ctx.send(action);
        }
    } else if value_menu::show(&response, || fmt_pan(pan)) {
        pan = 0.0;
        ctx.send(channel_edit(s, ChannelProp::Pan(pan)));
    }
    if automated.is_some() {
        automation_dot(ui, rows.knob.left_top(), s);
    }
    if tier.lean {
        return;
    }
    let style = typography::VALUE_S;
    text(
        ui,
        rows.pan_value,
        &fmt_pan(pan),
        fonts::font_id(&style),
        style.line_height,
        color32(color::TEXT_2),
        true,
    );
}

/// M S R (track) or M (master), 22 × 18, centred.
/// Audio proposal D8A: four 18 px buttons with 2 px gaps inside the 80 px strip.
fn audio_toggles(
    ui: &mut Ui,
    ctx: &mut ViewCtx<'_>,
    s: &Strip,
    track: &komponist_model::Track,
    row: Rect,
) -> Vec<(ToggleKind, ToggleEvent)> {
    let [width, height] = m::AUDIO_TOGGLE;
    let gap = komponist_tokens::space::SPACE_0_5;
    let left = row.center().x - (4.0 * width + 3.0 * gap) / 2.0;
    let mut events = Vec::new();
    for (i, kind) in [ToggleKind::Mute, ToggleKind::Solo, ToggleKind::Arm]
        .into_iter()
        .enumerate()
    {
        let rect = Rect::from_min_size(
            pos2(left + i as f32 * (width + gap), row.top()),
            vec2(width, height),
        );
        let on = match kind {
            ToggleKind::Mute => s.mute,
            ToggleKind::Solo => s.solo,
            ToggleKind::Arm => s.arm,
            ToggleKind::Monitor => false,
        };
        let shown = place(ui, rect, ("audio_toggle", i), |ui| {
            TrackToggle::new(kind, on)
                .implied(kind == ToggleKind::Mute && s.implied)
                .track(&track.name)
                .size(rect.size())
                .show(ui)
        });
        if let Some(event) = shown.event {
            events.push((kind, event));
        }
    }
    let rect = Rect::from_min_size(
        pos2(left + 3.0 * (width + gap), row.top()),
        vec2(width, height),
    );
    crate::views::audio_inputs::monitor_button(ui, ctx, track, rect);
    events
}

fn toggles(
    ui: &mut Ui,
    ctx: &mut ViewCtx<'_>,
    s: &Strip,
    row: Rect,
) -> Vec<(ToggleKind, ToggleEvent)> {
    if let Some(track) = s
        .track()
        .and_then(|id| ctx.project.track(id))
        .filter(|t| t.is_audio())
        .cloned()
    {
        return audio_toggles(ui, ctx, s, &track, row);
    }
    let kinds: &[ToggleKind] = if s.is_master() {
        &[ToggleKind::Mute]
    } else if s.is_bus() {
        &[ToggleKind::Mute, ToggleKind::Solo]
    } else {
        &[ToggleKind::Mute, ToggleKind::Solo, ToggleKind::Arm]
    };
    let [tw, th] = m::TOGGLE;
    // M S, then R apart from them by the group gap (owner decision 2026-11-14).
    let offset = |i: usize| ToggleKind::row_offset(i, tw, m::TOGGLE_GAP);
    let total = offset(kinds.len() - 1) + tw;
    let ppp = ui.pixels_per_point();
    let left = px::snap(row.center().x - total / 2.0, ppp);
    let mut out = Vec::new();
    for (i, &kind) in kinds.iter().enumerate() {
        let r = Rect::from_min_size(pos2(left + offset(i), row.top()), vec2(tw, th));
        let on = match kind {
            ToggleKind::Mute => s.mute,
            ToggleKind::Solo => s.solo,
            ToggleKind::Arm => s.arm,
            ToggleKind::Monitor => false,
        };
        let shown = place(ui, r, ("toggle", kind.letter()), |ui| {
            TrackToggle::new(kind, on)
                .implied(kind == ToggleKind::Mute && s.implied)
                .track(&s.name)
                .size(vec2(tw, th))
                .show(ui)
        });
        if kind == ToggleKind::Solo && s.follows_solo {
            // A bus that only follows a solo: a dashed yellow frame around the S (WP-100 §7).
            dashed_rect(ui, r, color32(color::STATE_SOLO));
            let hint = ui.interact(r, ui.scope_id().with("solo_follows"), Sense::hover());
            let follows = ctx.lang.routing_solo_follows(&s.name);
            hint.widget_info(|| WidgetInfo::labeled(Role::Label, true, &follows));
            Tip::new(ctx.lang.routing_solo_follows_tip()).attach(&hint);
        }
        match (shown.event, s.channel) {
            (Some(ToggleEvent::Set { value, .. }), ChannelRef::Master) => {
                ctx.send(Action::Edit(EditAction::SetMasterProp(ChannelProp::Mute(
                    value,
                ))));
            }
            (Some(event), ChannelRef::Track(_)) => out.push((kind, event)),
            _ => {}
        }
    }
    out
}

/// The fader with its scale, and the meter next to it whose bars span the fader's track.
fn fader_and_meter(ui: &mut Ui, ctx: &mut ViewCtx<'_>, s: &Strip, area: Rect, mods: Modifiers) {
    let ppp = ui.pixels_per_point();
    let thumb = m::FADER.thumb();
    let length = (area.height() - thumb.y).max(1.0);
    let scale = m::scale_fits(length);
    let left = px::snap(area.center().x - m::fader_group_width(scale) / 2.0, ppp);
    let fader_w = komponist_ui::widgets::fader::Layout::desired_size(m::FADER, scale, length).x;
    let fader_rect = Rect::from_min_size(pos2(left, area.top()), vec2(fader_w, area.height()));
    let control = Control::new(ctx, s.channel.into(), AutomationTarget::Volume);
    let mapped = control.as_ref().and_then(Control::value);
    let current = mapped
        .or_else(|| automation_value(ctx, s, &AutomationTarget::Volume))
        .map_or(s.volume_db, |value| {
            komponist_model::params::p_to_db(1.0 - value)
        });
    let mut db = current;
    if let Some(control) = &control {
        control.paint_ground(ui, fader_rect);
    }
    let name = ctx.lang.mixer_volume(&s.name);
    let response = place(ui, fader_rect, "fader", |ui| {
        ui.add(
            Fader::new(&mut db, &name)
                .size(m::FADER)
                .scale(scale)
                .selected(s.selected)
                .track_length(length),
        )
    });
    if !channel_control(ui, ctx, control.as_ref(), &response, "undo-volume", || {
        channel_edit(s, ChannelProp::VolumeDb(db))
    }) {
        db = current;
    }
    if let Some(control) = &control {
        if let Some(action) = control.value_menu(
            ctx.lang,
            &response,
            || fmt_db(db),
            || channel_edit(s, ChannelProp::VolumeDb(0.0)),
        ) {
            ctx.send(action);
        }
    } else if value_menu::show(&response, || fmt_db(db)) {
        ctx.send(channel_edit(s, ChannelProp::VolumeDb(0.0)));
    }

    let meter_left = fader_rect.right() + m::FADER_METER_GAP;
    let top = area.top() + thumb.y / 2.0 - m::METER_LED;
    let bottom = (area.bottom() - thumb.y / 2.0).max(top + 1.0);
    let meter_rect =
        Rect::from_x_y_ranges(meter_left..=meter_left + m::METER.thickness(), top..=bottom);
    let mut silent = MeterState::new();
    let state = match s.track() {
        Some(t) => ctx.meters.track_mut(t).unwrap_or(&mut silent),
        None => &mut ctx.meters.master,
    };
    let response = place(ui, meter_rect, "meter", |ui| {
        ui.add(
            Meter::new(state, Meters::NO_PEAKS, ctx.lang.mixer_meter(&s.name))
                .style(m::METER)
                .length(meter_rect.height()),
        )
    });
    if let Some(track) = s
        .track()
        .and_then(|id| ctx.project.track(id))
        .filter(|track| track.is_audio() && track.arm)
        .cloned()
    {
        let input = Rect::from_x_y_ranges(
            meter_rect.left()
                - crate::views::audio_inputs::metrics::INPUT_BAR
                - komponist_tokens::space::SPACE_0_5
                ..=meter_rect.left() - komponist_tokens::space::SPACE_0_5,
            meter_rect.y_range(),
        );
        crate::views::audio_inputs::input_meter(ui, ctx, &track, input);
    }
    if response.clicked() {
        ctx.send(Action::Ui(UiAction::ResetMeters {
            track: s.track(),
            all: mods.alt,
        }));
    }
}

/// The level (double-click: text entry, Alt-click: 0 dB, click: clears the clip indicator) and
/// the peak value (click resets peak and clip, Alt-click all strips), red after clipping. The
/// lean strip has the level only.
fn values(ui: &mut Ui, ctx: &mut ViewCtx<'_>, s: &Strip, row: Rect, mods: Modifiers, tier: Tier) {
    let control = Control::new(ctx, s.channel.into(), AutomationTarget::Volume);
    let mapped = control.as_ref().and_then(Control::value);
    let automated = mapped
        .is_none()
        .then(|| automation_value(ctx, s, &AutomationTarget::Volume))
        .flatten();
    let mut db = mapped.or(automated).map_or(s.volume_db, |value| {
        komponist_model::params::p_to_db(1.0 - value)
    });
    let name = ctx.lang.mixer_volume_value(&s.name);
    // The level stands left in the row (S04 `justify-content:space-between`).
    let value = komponist_ui::widgets::fader::VALUE_TEXT;
    let text_w = |t: &str| {
        w::galley(ui, t, fonts::font_id(&value), value.line_height)
            .size()
            .x
    };
    let widest = format!("{}48.0", komponist_model::format::MINUS);
    let box_w = text_w(&widest) + 2.0 * komponist_tokens::space::SPACE_1;
    let level = Rect::from_min_size(row.min, vec2(box_w, row.height()));
    if let Some(control) = &control {
        control.paint_ground(ui, level);
    }
    let response = place(ui, level, "level", |ui| {
        ui.add(DbValue::new(&mut db, &name).width(box_w).align_left(true))
    });
    let mut intercepted = Vec::new();
    let handled = control.as_ref().is_some_and(|control| {
        control.decorate(ui, &response, level, None);
        control.intercept(&response, response.changed(), &mut intercepted)
    });
    for action in intercepted {
        ctx.send(action);
    }
    if response.changed() && !handled {
        ctx.send(channel_edit(s, ChannelProp::VolumeDb(db)));
    } else if response.clicked() && !mods.alt {
        ctx.send(Action::Ui(UiAction::ResetMeters {
            track: s.track(),
            all: false,
        }));
    }

    if automated.is_some() {
        automation_dot(ui, level.left_top(), s);
    }

    // The lean strip shows no peak value (the meter LED carries peak and clip; its click resets
    // them) and puts the pan knob at the end of the row instead.
    if tier.lean {
        return;
    }
    let (peak, clipped) = {
        let state = match s.track() {
            Some(t) => ctx.meters.track(t),
            None => Some(&ctx.meters.master),
        };
        state.map_or((f32::NEG_INFINITY, false), |m| (m.peak_db(), m.clipped()))
    };
    // The design sets both values in Mono 11, which has no token; the peak, the secondary value,
    // takes `value.s` (Mono 10), so "−12.0" and "−19.1" fit side by side in the 68 px row.
    let style = typography::VALUE_S;
    let shown = fmt_db(peak);
    let g = w::galley(ui, &shown, fonts::font_id(&style), style.line_height);
    let ppp = ui.pixels_per_point();
    let pos = w::text_pos(row, &g, row.right() - g.size().x, ppp);
    let r = Rect::from_min_size(pos, g.size());
    let ink = if clipped {
        color::METER_CLIP
    } else {
        color::TEXT_3
    };
    ui.painter().galley(pos, g, color32(ink));
    let response = ui.interact(r, ui.scope_id().with("peak"), Sense::click());
    let label = ctx.lang.mixer_peak(&s.name);
    let value = format!("{shown} dB{}", if clipped { ", Clip" } else { "" });
    response.widget_info(|| {
        let mut info = WidgetInfo::labeled(Role::Button, true, &label);
        info.current_text_value = Some(value.clone());
        info
    });
    Tip::new(ctx.lang.mixer_peak_tip())
        .detail(Platform::current().pick(
            ctx.lang.mixer_peak_detail(),
            ctx.lang.mixer_peak_detail_mac(),
        ))
        .attach(&response);
    if response.clicked() {
        ctx.send(Action::Ui(UiAction::ResetMeters {
            track: s.track(),
            all: mods.alt,
        }));
    }
}

/// The x range each track strip occupies, for drags across the toggles.
pub(super) fn crosses(span: egui::Rangef, from: Pos2, to: Pos2) -> bool {
    let (a, b) = (from.x.min(to.x), from.x.max(to.x));
    span.min <= b && a < span.max
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_follow_the_markup() {
        let rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(80.0, 980.0));
        let r = Rows::new(rect, Tier::FULL);
        assert_eq!(r.bar.height(), 3.0);
        // Name: padding 4 (tightened, owner decision 2026-11-14), line 16, padding 2.
        assert_eq!(r.name.height(), 22.0);
        assert_eq!(r.line.left(), 6.0);
        assert_eq!(r.inserts.height(), m::INSERTS_HEIGHT);
        // Tier::FULL alone has no send area; the view adds it with `routed`.
        assert!(r.sends.is_none());
        assert_eq!(r.knob.size(), vec2(28.0, 28.0));
        assert_eq!(r.knob.center().x, 20.0);
        // The fader takes the rest; the values row ends 6 above the bottom.
        assert_eq!(r.values.bottom(), 974.0);
        assert!(r.fader.height() > 500.0);
        assert_eq!(r.fader.bottom(), r.values.top() - m::VALUES_TOP);
        // The normal dock: no sends.
        let small = Rows::new(
            Rect::from_min_size(pos2(0.0, 0.0), vec2(80.0, 292.0)),
            Tier::for_height(292.0),
        );
        assert!(small.sends.is_none() && small.inserts_label.is_none());
        // The lean strip's pan knob sits at the end of the values row and adds no height.
        assert_eq!(small.knob.size(), vec2(size::KNOB_SMALL, size::KNOB_SMALL));
        assert_eq!(small.knob.center().y, small.values.center().y);
        assert_eq!(small.knob.right(), small.values.right());
        assert!(small.knob.top() >= small.fader.bottom());
        assert!(small.knob.bottom() <= 292.0);
        assert!(small.fader.height() >= m::FADER_AREA_MIN - 0.5);
    }

    #[test]
    fn sweeps_cross_strips() {
        let span = egui::Rangef::new(81.0, 161.0);
        assert!(crosses(span, pos2(20.0, 5.0), pos2(100.0, 5.0)));
        assert!(crosses(span, pos2(200.0, 5.0), pos2(150.0, 5.0)));
        assert!(!crosses(span, pos2(0.0, 5.0), pos2(80.0, 5.0)));
    }
}
