//! Drop targets, the track insert line and the empty project actions.

use egui::{Id, Painter, Rect, Role, Sense, Ui, WidgetInfo, pos2, vec2};
use komponist_i18n::Lang;
use komponist_model::{Project, TrackId};
use komponist_tokens::egui_support::color32;
use komponist_tokens::{color, radius, space, typography};
use komponist_ui::state::State;
use komponist_ui::widgets::button::{self, Appearance, Kind};
use komponist_ui::widgets::metrics as wm;
use komponist_ui::{focus, fonts, px, widgets as w};

use super::geometry::Geometry;
use super::{Arrangement, Drag, metrics};
use crate::actions::{Action, DropTarget, EditAction, ProjectAction};
use crate::views::ViewCtx;

impl Arrangement {
    /// The 2 px insert line while headers are dragged.
    pub(super) fn overlays(
        &mut self,
        ui: &mut Ui,
        ctx: &mut ViewCtx<'_>,
        project: &Project,
        g: &Geometry,
    ) {
        match &self.drag {
            Some(Drag::Reorder {
                slot: Some(slot), ..
            }) => insert_line(ui.painter(), g, g.slot_y(*slot)),
            Some(Drag::Reorder {
                tracks,
                onto: Some(bus),
                ..
            }) => self.paint_output_drop(ui, ctx.lang, project, g, tracks, *bus),
            _ => {}
        }
    }

    /// Headers dragged onto a group or effect bus: the accent frame around its header (the look
    /// of a plugin drop target), or, when the output would close a loop, no frame and the reason
    /// at the pointer.
    fn paint_output_drop(
        &self,
        ui: &Ui,
        lang: Lang,
        project: &Project,
        g: &Geometry,
        tracks: &[TrackId],
        bus: TrackId,
    ) {
        let Some(i) = g.rows.iter().position(|r| r.track == bus) else {
            return;
        };
        match crate::views::routing::output_drop(lang, project, tracks, bus) {
            crate::views::routing::OutputDrop::Set => {
                let painter = ui
                    .painter()
                    .with_clip_rect(ui.clip_rect().intersect(g.row_clip(i)));
                px::inner_border(&painter, g.header(i), color32(color::ACCENT));
            }
            crate::views::routing::OutputDrop::Unchanged => {}
            crate::views::routing::OutputDrop::Refused(reason) => {
                if let Some(p) = ui.input(|i| i.pointer.hover_pos()) {
                    let r = Rect::from_x_y_ranges(egui::Rangef::point(p.x), g.rows[i].y);
                    komponist_ui::tooltip::show_value(
                        ui.ctx(),
                        Id::unique("komponist_arrangement_output_refused"),
                        r,
                        komponist_ui::tooltip::Placement::Above,
                        &reason,
                    );
                }
            }
        }
    }

    /// S10: "Leeres Projekt" and the "MIDI-Spur hinzufügen" and "Projekt öffnen" actions.
    pub(super) fn empty_hint(&mut self, ui: &mut Ui, ctx: &mut ViewCtx<'_>, g: &Geometry) {
        let area = Rect::from_x_y_ranges(g.lane_x, g.flow.y_range());
        let ppp = ui.pixels_per_point();
        let width = metrics::EMPTY_HINT_WIDTH.min(area.width() - 2.0 * space::SPACE_4);
        if width <= 0.0 {
            return;
        }
        let t = ctx.lang;
        let title = w::styled_galley(ui, t.arrangement_empty_title(), &typography::TITLE);
        let gap = metrics::EMPTY_HINT_GAP + metrics::EMPTY_BUTTONS_TOP;
        let total = title.size().y + gap + metrics::EMPTY_BUTTON_HEIGHT;
        let x = px::snap(area.center().x - width / 2.0, ppp);
        let mut y = px::snap(area.center().y - total / 2.0, ppp);

        let title_rect = Rect::from_min_size(pos2(x, y), title.size());
        ui.painter()
            .galley(title_rect.min, title, color32(color::TEXT_1));
        label_node(ui, title_rect, t.arrangement_empty_title());
        y = px::snap(title_rect.bottom() + gap, ppp);
        let shortcut = ctx
            .keymap
            .label_for(&Action::Edit(EditAction::NewMidiTrack), ctx.lang);
        let add = hint_button(
            ui,
            pos2(x, y),
            t.arrangement_add_midi_track(),
            shortcut.as_deref(),
            Kind::Primary,
        );
        if add.clicked() {
            ctx.send(Action::Edit(EditAction::NewMidiTrack));
        }
        let open = hint_button(
            ui,
            pos2(add.rect.right() + metrics::EMPTY_BUTTON_GAP, y),
            t.arrangement_open_project(),
            None,
            Kind::Secondary,
        );
        if open.clicked() {
            ctx.send(Action::Project(ProjectAction::Open));
        }
    }
}

/// A label node for painted text.
fn label_node(ui: &Ui, rect: Rect, text: &str) {
    let response = ui.interact(
        rect,
        Id::unique(("komponist_arrangement_label", text)),
        Sense::hover(),
    );
    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, text));
}

/// A button of the S10 hint (`height:28px; padding:0 12px; font-size:12px`, primary semibold
/// with the shortcut in Mono 10 medium after a 10 px gap; secondary medium), in the colours of
/// the design system's button (`button::look`).
fn hint_button(
    ui: &mut Ui,
    at: egui::Pos2,
    label: &str,
    shortcut: Option<&str>,
    kind: Kind,
) -> egui::Response {
    let ppp = ui.pixels_per_point();
    let style = typography::UI;
    let font = match kind {
        Kind::Primary => w::font_at(&style, wm::SEMIBOLD),
        Kind::Secondary => fonts::emphasis_font_id(&style),
    };
    let text = w::galley(ui, label, font, style.line_height);
    let inner = text.size().x.ceil();
    let rect = Rect::from_min_size(
        at,
        vec2(
            inner + 2.0 * metrics::EMPTY_BUTTON_PADDING_X,
            metrics::EMPTY_BUTTON_HEIGHT,
        ),
    );
    let response = ui.interact(
        rect,
        Id::unique(("komponist_arrangement_hint", label)),
        Sense::click(),
    );
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));
    let st = State::of(ui, &response);
    let look = button::look(
        Appearance {
            kind,
            ..Appearance::default()
        },
        st,
    );
    let painter = ui.painter();
    if let Some(fill) = look.fill {
        px::fill(painter, rect, radius::M, fill);
    }
    let x = rect.left() + metrics::EMPTY_BUTTON_PADDING_X;
    let pos = w::text_pos(rect, &text, x, ppp);
    painter.galley(pos, text, look.text);
    if let Some(shortcut) = shortcut {
        w::tooltip::Tip::new(label)
            .shortcut(shortcut)
            .attach(&response);
    }
    if look.focus_ring {
        focus::paint_ring(painter, rect, radius::M);
    }
    response
}

/// A 2 px accent line across headers and lanes, centred on `y` (`ix.header` "Einfügelinie").
fn insert_line(painter: &Painter, g: &Geometry, y: f32) {
    let h = metrics::INSERT_LINE;
    let r = Rect::from_min_max(
        pos2(g.flow.left(), y - h / 2.0),
        pos2(g.flow.right(), y + h / 2.0),
    )
    .intersect(g.flow);
    if r.is_positive() {
        px::fill(painter, r, 0.0, color32(color::ACCENT));
    }
}

/// Shows where a dragged plugin would go: an accent frame around the track's header and lane,
/// or the insert line below the last track for a new track.
pub(super) fn paint_drop_target(ui: &Ui, g: &Geometry, target: &DropTarget) {
    let painter = ui.painter();
    match target {
        DropTarget::Track(id) => {
            if let Some(i) = g.rows.iter().position(|row| row.track == *id) {
                let rect = Rect::from_x_y_ranges(g.tracks.x_range(), g.rows[i].y);
                let clip = painter.with_clip_rect(painter.clip_rect().intersect(g.row_clip(i)));
                px::inner_border(&clip, rect, color32(color::ACCENT));
            }
        }
        DropTarget::NewTrack { .. } => insert_line(painter, g, g.rows_end),
        DropTarget::Chain { .. } => {}
    }
}
