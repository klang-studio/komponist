//! The layout C shell and its responsive sidebar, centre view and dock.

use std::f32::consts::FRAC_PI_2;
use std::time::Instant;

use egui::epaint::Mesh;
use egui::{
    Align, CursorIcon, Id, Layout, Rect, Role, Sense, Ui, UiBuilder, WidgetInfo, pos2, vec2,
};
use komponist_tokens::egui_support::color32;
use komponist_tokens::{Icon, color, radius, size, space, typography};
use komponist_ui::px;
use komponist_ui::widgets as w;
use komponist_ui::widgets::button::Button;
use komponist_ui::widgets::tooltip::Tip;

use crate::actions::{Action, UiAction};
use crate::app::App;
use crate::layout::{self, Edge, SizeClass};
use crate::metrics::layout as m;
use crate::panels::{dock, statusbar, transport};
use crate::ui_state::{DockTab, FocusArea, Panel, Screen, SidebarArea};
use crate::views::{View, ViewCtx, centered_text};

/// Covers the corners of panels whose children paint into a rectangular clip.
fn paint_panel_corners(painter: &egui::Painter, rect: Rect) {
    let rect = px::snap_rect(rect, painter.pixels_per_point());
    let radius = radius::L.min(rect.width().min(rect.height()) / 2.0);
    if radius <= 0.0 {
        return;
    }
    let ink = color32(color::GAP);
    let mut mesh = Mesh::default();
    // One segment per point of radius keeps the edge smooth at high pixel densities.
    let segments = radius.ceil() as u32;
    for (corner, direction) in [
        (rect.left_top(), vec2(1.0, 1.0)),
        (rect.right_top(), vec2(-1.0, 1.0)),
        (rect.left_bottom(), vec2(1.0, -1.0)),
        (rect.right_bottom(), vec2(-1.0, -1.0)),
    ] {
        let start = mesh.vertices.len() as u32;
        mesh.colored_vertex(corner, ink);
        for index in 0..=segments {
            let angle = FRAC_PI_2 * index as f32 / segments as f32;
            let (sin, cos) = angle.sin_cos();
            mesh.colored_vertex(
                corner + radius * vec2(direction.x * (1.0 - cos), direction.y * (1.0 - sin)),
                ink,
            );
        }
        for index in 1..=segments {
            mesh.add_triangle(start, start + index, start + index + 1);
        }
    }
    painter.add(egui::Shape::mesh(mesh));
}

/// The sidebar that overlays the centre of a compact window: the left sidebar, or the inspector
/// with its level tabs.
fn overlay_rect(compact: bool, l: &layout::Layout) -> Option<Rect> {
    if !compact {
        return None;
    }
    l.sidebar
        .map(|(_, rect)| rect)
        .or_else(|| l.inspector.map(|fields| fields.union(l.levels)))
}

/// Which view fills the dock body.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DockBody {
    PianoRoll,
    Waveform,
    StepSeq,
    NoClip,
    Devices,
    NoTrack,
    Mixer,
}

impl App {
    /// Draws the whole window (module docs) and queues what the user does.
    pub(crate) fn draw_shell(&mut self, ui: &mut Ui) {
        let screen = ui.max_rect();
        if self.ui.screen == Screen::Start {
            px::fill(ui.painter(), screen, 0.0, color32(color::SURFACE_0));
            self.draw_start(ui, screen);
            self.draw_dialogs(&ui.ctx().clone());
            return;
        }
        px::fill(ui.painter(), screen, 0.0, color32(color::GAP));
        let mut l = layout::compute(screen, &self.ui.layout);
        let compact = self.shell.size_class == SizeClass::Compact;
        let ctx = ui.ctx().clone();
        let dragging =
            compact && self.ui.layout.overlay.is_some() && egui::DragAndDrop::has_any_payload(&ctx);
        if let Some(rect) = overlay_rect(compact, &l) {
            let outside = ctx.input(|i| {
                i.pointer.any_pressed()
                    && i.pointer
                        .press_origin()
                        .is_some_and(|p| !rect.contains(p) && !l.rail.contains(p))
            });
            if outside
                && self.ui.dialog.is_none()
                && self.dialogs.overlay.is_none()
                && w::floating::current(&ctx).is_none()
            {
                self.close_sidebar_overlay();
                l = layout::compute(screen, &self.ui.layout);
            }
        }
        self.focus_on_press(ui, &l);

        let provisional_recordings = self
            .provisional_recordings_folder()
            .map(std::path::Path::to_path_buf);
        let menu = self.menu_snapshot();
        let (undo, redo) = (self.undo_text(), self.redo_text());
        let model = transport::TransportModel {
            provisional_recordings: provisional_recordings.as_deref(),
            project: self.session.document().project(),
            dirty: self.session.document().is_dirty(),
            undo: undo.as_deref(),
            redo: redo.as_deref(),
            mixer: self.ui.layout.mixer_view,
            state: self.session.engine().transport(),
            playhead: self.session.engine().playhead(),
            cpu: self.session.engine().stats().cpu_load(),
            audio: self.session.engine().audio_state(),
            keymap: &self.keymap,
            lang: self.lang,
            master_display: self.settings.master_display,
            menu: &menu,
        };
        transport::show(ui, l.transport, &model, &mut self.meters, &mut self.queue);

        self.rail(ui, l.rail);
        if !compact && let Some((area, rect)) = l.sidebar {
            self.side_panel(ui, rect, area);
        }
        if !(compact && l.inspector.is_some()) {
            self.level_tabs(ui, l.levels, l.inspector.is_some());
            if let Some(rect) = l.inspector {
                self.inspector_panel(ui, rect);
            }
        }
        let draw_dock = !self.ui.layout.mixer_view || self.ui.layout.mixer_overlay;
        if let Some(rect) = l.arrangement {
            if self.ui.layout.mixer_view {
                let clip = if draw_dock {
                    Rect::from_min_max(rect.min, pos2(rect.right(), l.dock.top() - m::GAP))
                } else {
                    rect
                };
                self.main_mixer(ui, rect, clip);
            } else {
                self.arrangement(ui, rect);
            }
        }
        if draw_dock {
            self.dock(ui, l.dock);
        }
        for panel in [l.arrangement, draw_dock.then_some(l.dock)]
            .into_iter()
            .flatten()
        {
            paint_panel_corners(ui.painter(), panel);
        }

        if let Some(rect) = overlay_rect(compact, &l) {
            egui::Area::new(Id::unique("sidebar-overlay"))
                .fixed_pos(rect.min)
                .default_size(rect.size())
                .order(egui::Order::Foreground)
                .constrain(false)
                .interactable(!dragging)
                .show(&ctx, |ui| {
                    ui.set_min_size(rect.size());
                    if dragging {
                        ui.set_opacity(m::OVERLAY_DRAG_OPACITY);
                    }
                    if let Some((area, rect)) = l.sidebar {
                        self.side_panel(ui, rect, area);
                    } else if let Some(fields) = l.inspector {
                        self.level_tabs(ui, l.levels, true);
                        self.inspector_panel(ui, fields);
                    }
                });
        }
        if dragging && ui.input(|input| input.pointer.any_released()) {
            self.close_sidebar_overlay();
        }

        let status = statusbar::model(self, Instant::now());
        if let Some(action) = statusbar::show(ui, l.status, &status, &mut self.messages, self.lang)
        {
            self.dispatch(action);
        }

        for edge in &l.edges {
            self.edge(ui, edge, screen);
        }
        self.draw_export(&ui.ctx().clone());
        self.draw_dialogs(&ui.ctx().clone());
    }

    /// A press inside a panel focuses its area (not while a dialog is open).
    fn focus_on_press(&mut self, ui: &Ui, l: &layout::Layout) {
        if self.ui.dialog.is_some() || self.dialogs.overlay.is_some() {
            return;
        }
        let press = ui.input(|i| {
            i.pointer
                .any_pressed()
                .then(|| i.pointer.press_origin())
                .flatten()
        });
        let Some(pos) = press else {
            return;
        };
        let area = if l.transport.contains(pos) {
            Some(FocusArea::Transport)
        } else if l.sidebar.is_some_and(|(_, rect)| rect.contains(pos)) {
            Some(FocusArea::Browser)
        } else if l.inspector.is_some_and(|rect| rect.contains(pos)) {
            Some(FocusArea::Inspector)
        } else if l.dock.contains(pos)
            && if self.ui.layout.mixer_view {
                self.ui.layout.mixer_overlay
            } else {
                self.ui.layout.dock_open
            }
        {
            Some(self.dock_area())
        } else if l.arrangement.is_some_and(|r| r.contains(pos)) {
            Some(if self.ui.layout.mixer_view {
                FocusArea::Mixer
            } else {
                FocusArea::Arrangement
            })
        } else {
            None
        };
        if let Some(area) = area
            && area != self.ui.focus
        {
            self.dispatch(Action::Ui(UiAction::Focus(area)));
        }
    }

    /// Runs `f` with a [`ViewCtx`] for the view of `area`.
    fn with_view<R>(
        &mut self,
        area: FocusArea,
        f: impl FnOnce(&mut crate::views::Views, &mut ViewCtx<'_>) -> R,
    ) -> R {
        let focused = self.ui.focus == area;
        let project_dir = self.project_dir();
        let provisional_recordings = self
            .provisional_recordings_folder()
            .map(std::path::Path::to_path_buf);
        let mut ctx = ViewCtx::new(
            self.session.document().project(),
            &mut self.ui,
            self.session.engine(),
            &mut self.meters,
            &self.keymap,
            &mut self.queue,
        );
        ctx.project_dir = project_dir.as_deref();
        ctx.audio_devices = Some(self.audio_settings.provider());
        ctx.focused = focused;
        ctx.lang = self.lang;
        ctx.requests = self.shell.requests;
        ctx.recording = self.recording.midi();
        let automation = self.recording.automation();
        ctx.automation_capture = automation.active().then_some(automation);
        ctx.audio_recording = self.recording.audio();
        ctx.provisional_recordings = provisional_recordings.as_deref();
        ctx.exports = self.export.done();
        ctx.file_preview = Some(&self.file_preview);
        let midi = self.session.engine().telemetry().held_input_keys();
        ctx.held_notes = self
            .shell
            .held_notes
            .iter()
            .map(|(_, note, _)| *note)
            .filter(|note| midi & 1 << note == 0)
            .chain((0..128u8).filter(|key| midi & 1 << key != 0))
            .collect();
        f(&mut self.views, &mut ctx)
    }

    /// The left sidebar: browser or files under a panel header.
    fn side_panel(&mut self, ui: &mut Ui, rect: Rect, area: SidebarArea) {
        self.select_browser_area(area);
        let title = self.sidebar_name(area);
        let header = Rect::from_min_size(rect.min, vec2(rect.width(), size::PANEL_HEADER));
        px::fill(ui.painter(), header, 0.0, color32(color::SURFACE_2));
        let title_galley = w::styled_galley(ui, title, &typography::LABEL);
        let at = w::text_pos(
            header,
            &title_galley,
            header.left() + space::SPACE_2,
            ui.pixels_per_point(),
        );
        ui.painter()
            .galley(at, title_galley, color32(color::TEXT_2));
        let body = Rect::from_min_max(pos2(rect.left(), header.bottom()), rect.max);
        px::fill(ui.painter(), body, 0.0, color32(color::SURFACE_1));
        let mut body_ui = ui.new_child(
            UiBuilder::new()
                .max_rect(body)
                .id_salt(("sidebar-body", area.panel()))
                .layout(Layout::top_down(Align::Min)),
        );
        body_ui.set_clip_rect(body);
        self.with_view(FocusArea::Browser, |views, ctx| {
            views.browser.show(&mut body_ui, ctx)
        });
    }

    /// The right sidebar's fields, right of its level tabs. The level tabs name the panel, so it
    /// has no header (K4b).
    fn inspector_panel(&mut self, ui: &mut Ui, rect: Rect) {
        px::fill(ui.painter(), rect, 0.0, color32(color::SURFACE_1));
        let mut body_ui = ui.new_child(
            UiBuilder::new()
                .max_rect(rect)
                .id_salt(("sidebar-body", Panel::Inspector))
                .layout(Layout::top_down(Align::Min)),
        );
        body_ui.set_clip_rect(rect);
        self.with_view(FocusArea::Inspector, |views, ctx| {
            views.inspector.show(&mut body_ui, ctx)
        });
    }

    fn sidebar_name(&self, area: SidebarArea) -> &'static str {
        match area {
            SidebarArea::Browser => self.lang.shell_browser(),
            SidebarArea::Files => self.lang.browser_segment_files(),
        }
    }

    /// The same sidebar controls at every window size. The active tab of an open sidebar looks
    /// like the inspector's (owner, 2026-12-10): it takes the panel's background and reaches the
    /// panel, with the accent mark on the outer edge ([`active_tab`]).
    fn rail(&mut self, ui: &mut Ui, rect: Rect) {
        px::fill(ui.painter(), rect, 0.0, color32(color::SURFACE_2));
        let active = self.shell.size_class.sidebar(&self.ui.layout);
        let mut rail = ui.new_child(
            UiBuilder::new()
                .max_rect(rect.shrink(space::SPACE_0_5))
                .id_salt("sidebar-rail")
                .layout(Layout::top_down(Align::Center)),
        );
        rail.spacing_mut().item_spacing.y = space::SPACE_0_5;
        for (area, icon) in [
            (SidebarArea::Browser, Icon::DeviceCards),
            (SidebarArea::Files, Icon::Folder),
        ] {
            let name = self.sidebar_name(area);
            let action = Action::Ui(UiAction::TogglePanel(area.panel()));
            let selected = active == Some(area);
            let background = selected.then(|| rail.painter().add(egui::Shape::Noop));
            let mut button = Button::icon(icon, name).frameless(2);
            if selected {
                button = button.icon_tint(Some(color32(color::TEXT_1)));
            }
            let response = rail.add(button);
            if let Some(background) = background {
                active_tab(&rail, background, response.rect, rect);
            }
            w::accesskit(&response, |node| {
                node.set_expanded(selected);
                node.set_toggled(if selected {
                    egui::accesskit::Toggled::True
                } else {
                    egui::accesskit::Toggled::False
                });
            });
            let shortcut = self.keymap.label_for(&action, self.lang);
            let tip = Tip::new(name);
            if let Some(shortcut) = shortcut.as_deref() {
                tip.shortcut(shortcut).attach(&response);
            } else {
                tip.attach(&response);
            }
            if response.clicked() {
                self.queue.push(action);
            }
        }
    }

    /// The inspector's vertical level tabs (K4b) on the inner side of the right sidebar, as in
    /// Blender's Properties editor. The active tab of an open inspector takes the panel's
    /// background and reaches the panel, so the two read as one.
    fn level_tabs(&mut self, ui: &mut Ui, rect: Rect, open: bool) {
        px::fill(ui.painter(), rect, 0.0, color32(color::SURFACE_2));
        let mut rail = ui.new_child(
            UiBuilder::new()
                .max_rect(rect.shrink(space::SPACE_0_5))
                .id_salt("inspector-levels")
                .layout(Layout::top_down(Align::Center)),
        );
        rail.spacing_mut().item_spacing.y = space::SPACE_0_5;
        let levels = self.inspector_levels();
        let current = levels.active(&self.ui.inspector);
        let available: Vec<_> = levels
            .available()
            .map(|level| (level, levels.appearance(level), level == levels.deepest()))
            .collect();
        let recording = levels.recording.is_some();
        let valid = self
            .ui
            .inspector
            .level
            .is_some_and(|level| levels.has(level));
        if !recording {
            if !valid {
                self.ui.inspector.level = None;
            }
            self.ui.inspector.recording_level = None;
        }
        let shortcut = self.keymap.label_for(
            &Action::Ui(UiAction::TogglePanel(Panel::Inspector)),
            self.lang,
        );
        for (level, (icon, ink), deepest) in available {
            let name = level.name(self.lang);
            let selected = open && level == current;
            let background = selected.then(|| rail.painter().add(egui::Shape::Noop));
            let response = rail.add(Button::icon(icon, &name).frameless(2).icon_tint(ink));
            if let Some(background) = background {
                active_tab(&rail, background, response.rect, rect);
            }
            w::accesskit(&response, |node| {
                node.set_expanded(selected);
                node.set_toggled(if selected {
                    egui::accesskit::Toggled::True
                } else {
                    egui::accesskit::Toggled::False
                });
            });
            let tip = Tip::new(&name);
            if let Some(shortcut) = shortcut.as_deref().filter(|_| deepest) {
                tip.shortcut(shortcut).attach(&response);
            } else {
                tip.attach(&response);
            }
            if response.clicked() {
                self.queue.push(Action::Ui(UiAction::InspectLevel(level)));
            }
        }
    }

    pub(crate) fn inspector_levels(&self) -> crate::views::inspector::levels::Levels<'_> {
        crate::views::inspector::levels::Levels::new(
            self.project(),
            &self.ui,
            self.recording.midi(),
            self.recording.audio(),
        )
    }

    fn main_mixer(&mut self, ui: &mut Ui, rect: Rect, clip: Rect) {
        let mut child = ui.new_child(
            UiBuilder::new()
                .max_rect(rect)
                .id_salt("main-mixer")
                .layout(Layout::top_down(Align::Min)),
        );
        child.set_clip_rect(clip);
        self.with_view(FocusArea::Mixer, |views, ctx| {
            views
                .mixer
                .show(&mut child, ctx, crate::views::mixer::Mode::Fullscreen);
        });
    }

    /// The arrangement, starting with its ruler and the R2 corner tools.
    fn arrangement(&mut self, ui: &mut Ui, body: Rect) {
        self.shell.timeline_width =
            (body.width() - self.shell.size_class.track_header_width()).max(0.0);
        px::fill(ui.painter(), body, 0.0, color32(color::SURFACE_1));
        let mut body_ui = ui.new_child(
            UiBuilder::new()
                .max_rect(body)
                .id_salt("komponist_arrangement_body")
                .layout(Layout::top_down(Align::Min)),
        );
        body_ui.set_clip_rect(body);
        self.with_view(FocusArea::Arrangement, |views, ctx| {
            views.arrangement.show(&mut body_ui, ctx)
        });
    }

    pub(crate) fn live_editor_area(&self) -> Option<FocusArea> {
        crate::views::audio_editor::live::recording_area(
            self.session.document().project(),
            &self.ui,
            self.recording.midi(),
            self.recording.audio(),
        )
    }

    fn dock_body(&self) -> DockBody {
        let p = self.session.document().project();
        match self.ui.layout.dock_tab {
            // While recording, the editor shows the take (S02 "Piano Roll · live").
            DockTab::Editor if self.live_editor_area().is_some() => {
                if self.live_editor_area() == Some(FocusArea::Waveform) {
                    DockBody::Waveform
                } else {
                    DockBody::PianoRoll
                }
            }
            DockTab::Editor => match self.ui.editor_area(p) {
                _ if self.ui.editor.clip.and_then(|c| p.find_clip(c)).is_none() => DockBody::NoClip,
                FocusArea::StepSequencer => DockBody::StepSeq,
                FocusArea::Waveform => DockBody::Waveform,
                _ => DockBody::PianoRoll,
            },
            DockTab::Devices => {
                let selected = self
                    .ui
                    .selection
                    .tracks
                    .iter()
                    .any(|t| p.track(*t).is_some());
                if selected {
                    DockBody::Devices
                } else {
                    DockBody::NoTrack
                }
            }
            DockTab::Mixer => DockBody::Mixer,
        }
    }

    fn dock(&mut self, ui: &mut Ui, rect: Rect) {
        let strip = Rect::from_min_size(
            rect.min,
            vec2(rect.width(), crate::metrics::dock::ROW_HEIGHT),
        );
        px::fill(ui.painter(), rect, 0.0, color32(color::SURFACE_1));
        let mut strip_ui = ui.new_child(
            UiBuilder::new()
                .max_rect(strip)
                .id_salt("komponist_dock_strip"),
        );
        let tools = dock::tab_strip(
            &mut strip_ui,
            strip,
            self.session.document().project(),
            &self.ui,
            self.live_editor_area(),
            &self.keymap,
            self.lang,
            &mut self.queue,
        );
        if !self.ui.layout.dock_open {
            return;
        }

        let kind = self.dock_body();
        let area = self.dock_area();
        // Clip editors occupy the full dock and place their first toolbar in the available
        // part of the shared row. The other views start immediately below the row.
        let body = if matches!(
            kind,
            DockBody::PianoRoll | DockBody::StepSeq | DockBody::Waveform
        ) {
            rect
        } else {
            Rect::from_min_max(pos2(rect.left(), strip.bottom()), rect.max)
        };
        let mut body_ui = ui.new_child(
            UiBuilder::new()
                .max_rect(body)
                .id_salt("komponist_dock_body")
                .layout(Layout::top_down(Align::Min)),
        );
        body_ui.set_clip_rect(body);
        match kind {
            DockBody::NoClip => {
                centered_text(&mut body_ui, body, self.lang.shell_no_clip_open(), None)
            }
            DockBody::NoTrack => {
                centered_text(&mut body_ui, body, self.lang.shell_no_track(), None)
            }
            DockBody::Mixer => self.with_view(area, |views, ctx| {
                views
                    .mixer
                    .show(&mut body_ui, ctx, crate::views::mixer::Mode::Compact);
            }),
            kind => self.with_view(area, |views, ctx| {
                ctx.dock_tools = Some(tools);
                let view: &mut dyn View = match kind {
                    DockBody::StepSeq => &mut *views.step_seq,
                    DockBody::Waveform => &mut *views.waveform,
                    DockBody::Devices => {
                        views.devices.header(ui, ctx);
                        &mut *views.devices
                    }
                    _ => &mut *views.piano_roll,
                };
                view.show(&mut body_ui, ctx);
            }),
        }
    }

    /// A resize edge: drag resizes within the token range, double-click resets.
    fn edge(&mut self, ui: &mut Ui, edge: &Edge, screen: Rect) {
        let name = match edge.panel {
            Panel::Browser | Panel::Files => self.lang.shell_browser_edge(),
            Panel::Inspector => self.lang.shell_inspector_edge(),
            Panel::Dock => self.lang.shell_dock_edge(),
        };
        let id = Id::unique(("komponist_edge", name));
        let response = ui.interact(edge.grab, id, Sense::click_and_drag());
        let cursor = match edge.panel {
            Panel::Dock => CursorIcon::ResizeVertical,
            _ => CursorIcon::ResizeHorizontal,
        };
        if response.hovered() || response.dragged() {
            ui.set_cursor_icon(cursor);
        }
        if response.dragged() {
            self.shell.panel_drag = true;
        }
        let geometry = layout::compute(screen, &self.ui.layout);
        let current = match edge.panel {
            Panel::Dock => geometry.dock.height(),
            Panel::Inspector => screen.right() - geometry.levels.left(),
            Panel::Browser | Panel::Files => geometry
                .sidebar
                .map_or(m::RAIL_WIDTH, |(_, rect)| rect.right() - screen.left()),
        };
        response.widget_info(|| {
            let mut info = WidgetInfo::labeled(Role::Splitter, true, name);
            info.value = Some(f64::from(current));
            info
        });
        if response.double_clicked() {
            self.queue
                .push(Action::Ui(UiAction::ResetPanelSize(edge.panel)));
        } else if response.dragged()
            && let Some(pos) = response.interact_pointer_pos()
        {
            let size = layout::size_at(edge.panel, pos, screen, self.ui.layout.dock_tab);
            if size != current {
                self.queue.push(Action::Ui(UiAction::ResizePanel {
                    panel: edge.panel,
                    size,
                }));
            }
        }
    }
}

/// The active tab of a sidebar's tab column (`column`, panel on its right): the tab behind the
/// button `button` takes the panel's `surface.1` and reaches the column's right edge, so tab and
/// panel read as one; an accent mark stands on the column's outer (left) edge. `background` is a
/// shape slot reserved before the button, so the tab lies under it.
fn active_tab(column: &Ui, background: egui::layers::ShapeIdx, button: Rect, rect: Rect) {
    let tab = Rect::from_min_max(button.min, pos2(rect.right(), button.bottom()));
    let corner = radius::M as u8;
    column.painter().set(
        background,
        egui::Shape::rect_filled(
            px::snap_rect(tab, column.pixels_per_point()),
            egui::CornerRadius {
                nw: corner,
                sw: corner,
                ne: 0,
                se: 0,
            },
            color32(color::SURFACE_1),
        ),
    );
    let marker = Rect::from_min_size(
        pos2(rect.left(), button.center().y - size::ICON / 2.0),
        vec2(m::RAIL_ACTIVE_MARK, size::ICON),
    );
    px::fill(column.painter(), marker, radius::S, color32(color::ACCENT));
}
