//! The Inspector shows one K4b level of the shared selection. It keeps existing
//! field controls and gives each level its own scroll and section state.

mod audio;
mod audio_recording;
mod audio_takes;
mod channel;
mod clip;
mod head;
pub(crate) mod levels;
mod macros;
pub mod metrics;
pub mod model;
mod param;
mod project;
mod routing;
mod track;

use std::sync::Arc;

use egui::{
    Align, Layout, Rangef, Rect, Response, Role, Sense, Ui, UiBuilder, WidgetInfo, pos2, vec2,
};
use komponist_i18n::Lang;
use komponist_model::DeviceId;
use komponist_tokens::egui_support::color32;
use komponist_tokens::{Srgba, color, radius, size, typography};
use komponist_ui::state::State;
use komponist_ui::widgets::number_field;
use komponist_ui::widgets::rename_field::{RenameField, RenameOutcome, RenameState};
use komponist_ui::widgets::{self as w, metrics as wm};
use komponist_ui::{fonts, px};

use self::levels::Levels;
use self::metrics as m;
use crate::ui_state::{InspectorLevel, InspectorRename};
use crate::views::late::LateTracker;
use crate::views::{View, ViewCtx, elided_galley, group_bounds};

/// What is being renamed in the inspector.
#[derive(Debug, Clone, PartialEq, Eq)]
enum RenameTarget {
    /// A clip's name.
    Clip(komponist_model::ClipId),
    /// A track's name.
    Track(komponist_model::TrackId),
}

/// A name being edited (double-click on a section's name).
#[derive(Debug, Clone, PartialEq, Eq)]
struct Rename {
    target: RenameTarget,
    edit: RenameState,
}

/// The inspector view.
#[derive(Debug, Default)]
pub struct Inspector {
    /// Vertical scroll and measured section height per level.
    scroll: std::collections::HashMap<InspectorLevel, (f32, f32)>,
    rename: Option<Rename>,
    /// Per device: the late-block count last seen and when it last grew (egui time).
    late: LateTracker,
    audio_takes: audio_takes::State,
    audio_source: crate::views::audio_editor::source::Source,
}

impl Inspector {
    /// The view.
    pub fn new() -> Inspector {
        Inspector::default()
    }
}

impl View for Inspector {
    fn show(&mut self, ui: &mut Ui, ctx: &mut ViewCtx<'_>) {
        let project = Arc::clone(ctx.project);
        let body = ui.max_rect();
        let levels = Levels::new(&project, ctx.ui, ctx.recording, ctx.audio_recording);
        let level = levels.active(&ctx.ui.inspector);
        let header = head::Subject::new(&project, &levels, level, ctx.lang);
        if self
            .rename
            .as_ref()
            .is_some_and(|rename| header.rename.as_ref() != Some(&rename.target))
        {
            self.rename = None;
        }
        if let Some(request) = ctx.ui.inspector.rename_request.take() {
            let target = match request {
                InspectorRename::Clip(id) => RenameTarget::Clip(id),
                InspectorRename::Track(id) => RenameTarget::Track(id),
            };
            if header.rename.as_ref() == Some(&target) {
                self.start_rename(target, &header.name);
            }
        }

        let x = body.x_range();
        let mut y = body.top();
        head::show(self, ui, ctx, &header, x, &mut y);
        let available = (body.bottom() - y).max(0.0);
        let (scroll, height) = self.scroll.get(&level).copied().unwrap_or_default();
        let max_scroll = (height - available).max(0.0);
        let mut scroll = scroll.clamp(0.0, max_scroll);
        let sections = Rect::from_min_max(pos2(body.left(), y), body.max);
        if max_scroll > 0.0
            && ui.rect_contains_pointer(sections)
            && !number_field::wheel_over_control(ui.ctx())
        {
            let d = ui.input(|i| i.smooth_scroll_delta.y);
            if d != 0.0 {
                scroll = (scroll - d).clamp(0.0, max_scroll);
                ui.input_mut(|i| i.smooth_scroll_delta = egui::Vec2::ZERO);
            }
        }
        let mut child = ui.new_child(UiBuilder::new().id_salt(level).max_rect(sections));
        child.set_clip_rect(ui.clip_rect().intersect(sections));
        let ui = &mut child;
        let top = y - scroll;
        y = top;
        if level == InspectorLevel::Project {
            project::section(ui, ctx, &project, x, &mut y);
        } else if header.has_objects() {
            head::objects(ui, ctx, &header, x, &mut y);
        } else if level == InspectorLevel::Notes {
            head::notes(ui, ctx, &levels, x, &mut y);
        } else if level == InspectorLevel::Clip {
            if let Some((track, _)) = levels.recording {
                if track.is_audio() {
                    audio_recording::show(ui, ctx, &project, x, &mut y, track.id);
                } else {
                    clip::recording_section(ui, ctx, &project, x, &mut y, track.id);
                }
            } else if let [(_, clip)] = levels.clips.as_slice() {
                clip::section(self, ui, ctx, &project, x, &mut y, clip.id);
                audio::file_section(
                    ui,
                    ctx,
                    &project,
                    x,
                    &mut y,
                    clip.id,
                    &mut self.audio_source,
                );
            } else {
                clip::shared(ui, ctx, &project, x, &mut y, &levels.clips);
            }
        } else if let Some(track) = levels
            .tracks
            .iter()
            .copied()
            .find(|track| levels::track_level(track) == level)
        {
            track::section(ui, ctx, &project, x, &mut y, track);
            track::devices_section(self, ui, ctx, &project, x, &mut y, track);
            macros::section(ui, ctx, x, &mut y, track);
            if let Some(touched) = param::touched(ctx, track.id) {
                param::section(ui, ctx, x, &mut y, &touched);
            }
            if !(ctx.ui.layout.dock_open
                && ctx.ui.layout.dock_tab == crate::ui_state::DockTab::Mixer)
            {
                channel::section(ui, ctx, x, &mut y, track);
            }
            routing::section(ui, ctx, &project, x, &mut y, track);
        }
        self.scroll.insert(level, (scroll, y - top));
        let live: Vec<DeviceId> = project
            .tracks
            .iter()
            .flat_map(|t| t.channel.devices.iter().map(|d| d.id))
            .collect();
        self.late.retain(&live);
    }
}

// ------------------------------------------------------------------------------------------------
// Layout

/// The content column of a section and the y below its last part.
#[derive(Debug, Clone, Copy)]
struct Col {
    left: f32,
    right: f32,
    y: f32,
    first: bool,
}

impl Col {
    /// The next part, `height` high, [`m::GAP`] below the previous one.
    fn take(&mut self, height: f32) -> Rect {
        if !self.first {
            self.y += m::GAP;
        }
        self.first = false;
        let r = Rect::from_x_y_ranges(self.left..=self.right, self.y..=self.y + height);
        self.y += height;
        r
    }

    fn width(&self) -> f32 {
        self.right - self.left
    }
}

/// The meta text of a section title row.
#[derive(Debug, Clone, Copy)]
enum Meta<'a> {
    /// Nothing.
    None,
    /// Information in `text.3` ("MIDI", "3 / 6").
    Text(&'a str),
    /// An action in `text.2` ("+ Effekt", "im Mixer zeigen").
    Action(&'a str),
}

/// One section at `*y` across `x`: a group named `title` with its title row, `content` below,
/// the padding and the 1 px `surface.0` line; moves `*y` below it and returns the meta action.
fn frame(
    ui: &mut Ui,
    x: Rangef,
    y: &mut f32,
    title: &str,
    meta: Meta<'_>,
    content: impl FnOnce(&mut Ui, &mut Col),
) -> Option<Response> {
    let top = *y;
    let clip = ui.clip_rect();
    let mut child = ui.new_child(
        UiBuilder::new()
            .max_rect(Rect::from_x_y_ranges(
                x,
                top..=top + clip.height().max(1.0) * 4.0,
            ))
            .id_salt(("komponist_inspector", title))
            .accessibility_role(Role::Group)
            .accessibility_label(title),
    );
    child.set_clip_rect(clip);
    let mut col = Col {
        left: x.min + m::PAD_X,
        right: x.max - m::PAD_X,
        y: top + m::PAD_Y,
        first: true,
    };
    let row = col.take(typography::LABEL.line_height);
    let ppp = child.pixels_per_point();
    let g = w::styled_galley(&child, title, &typography::LABEL);
    let fold = child.scope_id().with("fold");
    let mut expanded = child.data(|data| data.get_temp(fold)).unwrap_or(true);
    let caret_width = m::HEAD_ICON + m::NAME_GAP;
    let fold_width = (g.size().x + caret_width).min(row.width());
    let fold_rect = Rect::from_min_size(row.min, vec2(fold_width, row.height()));
    let response = child.interact(fold_rect, fold, Sense::click());
    if response.clicked() {
        expanded = !expanded;
        child.data_mut(|data| data.insert_temp(fold, expanded));
    }
    let lang = komponist_ui::lang(child.ctx());
    let name = lang.inspector_fold(title);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, &name));
    w::accesskit(&response, |node| node.set_expanded(expanded));
    if komponist_ui::focus::ring_visible(&response) {
        komponist_ui::focus::paint_ring(child.painter(), fold_rect, radius::S);
    }
    let mark = Rect::from_center_size(
        pos2(row.left() + m::HEAD_ICON / 2.0, row.center().y),
        vec2(wm::CARET[0], wm::CARET[1]),
    );
    let caret = if expanded {
        komponist_ui::icons::Caret::Down
    } else {
        komponist_ui::icons::Caret::Right
    };
    komponist_ui::icons::paint_caret(child.painter(), mark, caret, color32(color::TEXT_3));
    let pos = w::text_pos(row, &g, row.left() + caret_width, ppp);
    child
        .painter()
        .galley(pos, g, fonts::style_color(&typography::LABEL));
    let meta_response = meta_text(&mut child, row, meta);
    if expanded {
        content(&mut child, &mut col);
    }
    let bottom = col.y + m::PAD_Y;
    let lw = px::line_width(ppp);
    px::hline(child.painter(), x, bottom, color32(color::SURFACE_0));
    let rect = Rect::from_x_y_ranges(x, top..=bottom + lw);
    group_bounds(&child, rect);
    *y = bottom + lw;
    meta_response
}

/// The meta text right in the title row; an action is a link.
fn meta_text(ui: &mut Ui, row: Rect, meta: Meta<'_>) -> Option<Response> {
    let (text, ink, action) = match meta {
        Meta::None => return None,
        Meta::Text(t) => (t, color::TEXT_3, false),
        Meta::Action(t) => (t, color::TEXT_2, true),
    };
    let style = typography::VALUE_S;
    let g = w::galley(ui, text, fonts::font_id(&style), style.line_height);
    let ppp = ui.pixels_per_point();
    let pos = w::text_pos(row, &g, row.right() - g.size().x, ppp);
    let r = Rect::from_min_size(pos, g.size());
    let sense = if action {
        Sense::click()
    } else {
        Sense::hover()
    };
    let response = ui.interact(r, ui.scope_id().with(("meta", text)), sense);
    let st = State::of(ui, &response);
    let ink = if action {
        komponist_ui::state::text_for(ink, st)
    } else {
        color32(ink)
    };
    ui.painter().galley(pos, g, ink);
    if action && st.focused {
        komponist_ui::focus::paint_ring(ui.painter(), r, radius::S);
    }
    let role = if action { Role::Link } else { Role::Label };
    response.widget_info(|| WidgetInfo::labeled(role, true, text));
    if action && response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    action.then_some(response)
}

/// Runs `add` in a child of `ui` filling `rect`, laid out left to right from its top-left corner
/// (vertically centred), with a stable id.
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
            .layout(Layout::left_to_right(Align::Center)),
    );
    add(&mut child)
}

/// Paints `text` in `style` (at `weight` if given) left in `rect`, cut with "…".
fn label(
    ui: &Ui,
    rect: Rect,
    text: &str,
    style: &komponist_tokens::typography::TypeStyle,
    weight: Option<u16>,
    ink: Srgba,
) -> Rect {
    let font = match weight {
        Some(wt) => w::font_at(style, wt),
        None => fonts::font_id(style),
    };
    let g = elided_galley(ui, text, font, style.line_height, rect.width());
    let pos = w::text_pos(rect, &g, rect.left(), ui.pixels_per_point());
    let r = Rect::from_min_size(pos, g.size());
    ui.painter().galley(pos, g, color32(ink));
    r
}

/// An AccessKit label over `rect`.
fn access_label(ui: &mut Ui, rect: Rect, salt: impl std::hash::Hash + std::fmt::Debug, text: &str) {
    let r = ui.interact(rect, ui.scope_id().with(salt), Sense::hover());
    r.widget_info(|| WidgetInfo::labeled(Role::Label, true, text));
}

/// The cells of a two-column field grid with `n` fields: each its key rect and its field rect
/// (`F`: key `type.small` `text.3`, 4 px, field 24 high; columns and rows 8 apart).
fn field_grid(col: &mut Col, n: usize) -> Vec<(Rect, Rect)> {
    let rows = n.div_ceil(2);
    let h = rows as f32 * m::FIELD_HEIGHT + rows.saturating_sub(1) as f32 * m::FIELD_GAP;
    let area = col.take(h);
    let cw = (area.width() - m::FIELD_GAP) / 2.0;
    (0..n)
        .map(|i| {
            let (c, r) = (i % 2, i / 2);
            let x = area.left() + c as f32 * (cw + m::FIELD_GAP);
            let y = area.top() + r as f32 * (m::FIELD_HEIGHT + m::FIELD_GAP);
            let key = Rect::from_min_size(pos2(x, y), vec2(cw, typography::SMALL.line_height));
            let field = Rect::from_min_size(
                pos2(x, key.bottom() + m::FIELD_KEY_GAP),
                vec2(cw, size::CONTROL),
            );
            (key, field)
        })
        .collect()
}

/// Paints a field's key.
fn field_key(ui: &Ui, key: Rect, text: &str) {
    label(ui, key, text, &typography::SMALL, None, color::TEXT_3);
}

/// A field that only shows a value (recording: "Noten 14"; project: "Taktart 4/4"): the number
/// field's look at rest, an AccessKit label "Noten 14". A value too long for the field (the range
/// of a choice parameter, #382) is cut with "…"; the tooltip and the AccessKit label carry all of
/// it.
fn read_only_field(ui: &mut Ui, rect: Rect, key: &str, value: &str, unit: &str) {
    let look = number_field::look(State::REST, false);
    let elided = number_field::paint(ui.painter(), rect, &look, value, unit, 0.0);
    let text = if unit.is_empty() {
        format!("{key} {value}")
    } else {
        format!("{key} {value} {unit}")
    };
    let response = ui.interact(rect, ui.scope_id().with(("field", key)), Sense::hover());
    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, &text));
    if elided {
        response.on_hover_text(value);
    }
}

/// An on/off field ("Loop an"): `accent.surface` when on (`F(…, hl)`), else the number field's
/// look; a click switches it unless `fixed`. AccessKit: a check box named `key`.
fn switch_field(ui: &mut Ui, t: Lang, rect: Rect, key: &str, on: bool, fixed: bool) -> bool {
    let sense = if fixed {
        Sense::hover()
    } else {
        Sense::click()
    };
    let response = ui.interact(rect, ui.scope_id().with(("switch", key)), sense);
    let st = State::of(ui, &response).with_disabled(false);
    let mut look = number_field::look(if fixed { State::REST } else { st }, false);
    if on {
        look.fill = color32(color::ACCENT_SURFACE);
    }
    let text = if on {
        t.inspector_value_on()
    } else {
        t.inspector_value_off()
    };
    number_field::paint(ui.painter(), rect, &look, text, "", 0.0);
    let enabled = !fixed;
    response.widget_info(|| WidgetInfo::selected(Role::CheckBox, enabled, on, key));
    if !fixed && response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    !fixed && response.clicked()
}

impl Inspector {
    /// The text field over a name being renamed: `surface.0` with an accent ring; Enter or a
    /// click elsewhere applies (`commit` gets the trimmed new name), Esc discards.
    fn rename_field(
        &mut self,
        ui: &mut Ui,
        target: &RenameTarget,
        current: &str,
        rect: Rect,
        commit: impl FnOnce(String),
    ) {
        let Some(rename) = self.rename.as_mut().filter(|r| &r.target == target) else {
            return;
        };
        let id = ui.scope_id().with(("rename", format!("{target:?}")));
        let font = fonts::font_id(&typography::TRACK);
        let label = komponist_ui::lang(ui.ctx()).inspector_rename();
        match RenameField::new(&mut rename.edit, id, label, current, font).show(ui, rect) {
            RenameOutcome::Editing => {}
            RenameOutcome::Commit(name) => {
                commit(name);
                self.rename = None;
            }
            RenameOutcome::Cancel => self.rename = None,
        }
    }

    /// Starts renaming `target` (its current name preselected).
    fn start_rename(&mut self, target: RenameTarget, current: &str) {
        self.rename = Some(Rename {
            target,
            edit: RenameState::new(current),
        });
    }

    /// Whether `target` is being renamed.
    fn renaming(&self, target: &RenameTarget) -> bool {
        self.rename.as_ref().is_some_and(|r| &r.target == target)
    }
}

/// The weight of semibold texts (instrument rows).
const SEMIBOLD: u16 = wm::SEMIBOLD;
