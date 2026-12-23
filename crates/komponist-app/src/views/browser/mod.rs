//! The browser (WP-44) provides search and the plugin, preset and file lists.
//!
//! | Input | What happens |
//! |---|---|
//! | Strg F (app shortcut) | the search field takes the keyboard focus |
//! | typing | filters at once (`SetBrowserQuery`); the first hit is marked |
//! | ↑ ↓ | marks the previous / next row (in the field, or with the browser focused) |
//! | Enter, double-click | adds the marked plugin ([`model::activate`]): instrument → new track, effect → selected track; preset → matching device or a new instance; take → opens its clip; folder → opens / closes |
//! | Esc in the field | clears the text, a second Esc leaves the field |
//! | click | marks the row; on a folder: opens / closes it; on the star: favourite on / off |
//! | drag a plugin | an egui drag-and-drop payload of type [`PluginRef`]; the arrangement, the mixer and the device chain take it |
//!
//! The rows come from [`model::rows`]; their view state (segment, search text, marked row, closed
//! folders, favourites) lives in [`crate::ui_state::BrowserView`].

mod files;
pub mod metrics;
pub mod model;
pub(crate) mod preview;

use egui::{
    Area, Id, Key, Modifiers, Order, Rect, Response, Role, Sense, Ui, UiBuilder, WidgetInfo, pos2,
    vec2,
};
use komponist_model::PluginRef;
use komponist_plugin_manager::{ScanReport, SkippedBundleKind};
use komponist_tokens::egui_support::color32;
use komponist_tokens::typography;
use komponist_tokens::{Icon, TrackPalette, color, radius};
use komponist_ui::icons::{self, Caret};
use komponist_ui::widgets::button::Button;
use komponist_ui::widgets::tabs::{Item, Segmented};
use komponist_ui::widgets::{self as w, metrics as wm};
use komponist_ui::{focus, fonts, px, state, tooltip};

use self::model::{Input, Row, RowKind};
use crate::actions::{Action, SettingsAction, UiAction};
use crate::midi_files::MidiDrag;
use crate::ui_state::BrowserSegment;
use crate::views::{View, ViewCtx, elided_galley, group_bounds};

const SEGMENTS: [BrowserSegment; 4] = [
    BrowserSegment::All,
    BrowserSegment::Instruments,
    BrowserSegment::Effects,
    BrowserSegment::Presets,
];

/// The browser view. Its view state is [`crate::ui_state::BrowserView`]; here are only the text
/// being edited and bookkeeping.
#[derive(Debug, Default)]
pub struct Browser {
    files: files::Files,
    /// The search field's text (the view state's query follows it through `SetBrowserQuery`).
    query: String,
    /// The default-closed folders went into the view state.
    known_folders: std::collections::BTreeSet<String>,
    /// The segment of the last frame (a new segment drops the mark).
    last_segment: Option<BrowserSegment>,
    /// The mark moved by key: scroll it into view.
    scroll_to_mark: bool,
}

/// A discovered preset being dragged from the Browser into the arrangement.
#[derive(Clone, Debug)]
pub(crate) struct PresetDrag {
    pub plugin: PluginRef,
    pub source: komponist_model::clap_preset::ClapPresetSource,
    name: String,
    device_name: String,
}

/// The id of the search field (focus requests, tests).
pub fn search_id() -> Id {
    Id::unique("komponist_browser_search")
}

impl Browser {
    /// A browser with an empty search.
    pub fn new() -> Browser {
        Browser::default()
    }
}

/// The rects of the panel body.
struct Layout {
    search: Rect,
    star: Option<Rect>,
    footer: Rect,
    preview: Option<Rect>,
    segments: Option<Rect>,
    list: Rect,
}

impl View for Browser {
    fn show(&mut self, ui: &mut Ui, ctx: &mut ViewCtx<'_>) {
        let segment = ctx.ui.browser.segment;
        if segment != BrowserSegment::Files {
            for key in model::default_collapsed(ctx.engine.host().catalog()) {
                if self.known_folders.insert(key.clone()) {
                    ctx.ui.browser.collapsed.insert(key);
                }
            }
        }
        if self.last_segment.is_some_and(|s| s != segment) {
            ctx.ui.browser.highlighted = None;
        }
        self.last_segment = Some(segment);
        let search_focused = ui.memory(|m| m.has_focus(search_id()));
        // The field's own edits arrive in the view state before the next frame, so a difference
        // here is a change from elsewhere (cleared by the app, a test).
        if self.query != ctx.ui.browser.query {
            self.query = ctx.ui.browser.query.clone();
        }

        let layout = layout(ui, segment != BrowserSegment::Files);
        let catalog = ctx.engine.host().catalog();
        let mut project_rows = model::rows_filtered(
            ctx.lang,
            &Input {
                catalog,
                favorites: &ctx.ui.browser.favorites,
                segment,
                query: &self.query,
                collapsed: &ctx.ui.browser.collapsed,
                project: ctx.project,
                exports: ctx.exports,
            },
            ctx.ui.browser.favorites_only,
            ctx.project_dir,
        );
        let separate_files = segment == BrowserSegment::Files;
        let search_files = segment == BrowserSegment::All
            && !ctx.ui.browser.favorites_only
            && !self.query.trim().is_empty();
        let filesystem_rows = (separate_files || search_files).then(|| {
            let workspace = if separate_files {
                &ctx.ui.browser
            } else {
                &ctx.ui.inactive_browser
            };
            let directory = workspace
                .directory
                .clone()
                .or_else(|| ctx.project_dir.map(std::path::Path::to_path_buf))
                .or_else(crate::dirs::home_dir)
                .unwrap_or_else(crate::dirs::filesystem_root);
            self.files.rows(ui.ctx(), directory, ctx.lang, &self.query)
        });
        if search_files && let Some(files) = &filesystem_rows {
            let found_paths: std::collections::BTreeSet<_> = project_rows
                .iter()
                .filter_map(|row| match &row.kind {
                    RowKind::AudioFile { path, .. } => Some(path),
                    _ => None,
                })
                .collect();
            let hits: Vec<_> = files
                .iter()
                .filter(|row| match &row.kind {
                    RowKind::AudioFile { path, .. } => !found_paths.contains(path),
                    RowKind::MidiFile(_) => true,
                    _ => false,
                })
                .cloned()
                .collect();
            if !hits.is_empty() {
                let name = ctx.lang.browser_segment_files();
                if !project_rows
                    .iter()
                    .any(|row| row.kind == RowKind::Section && row.name == name)
                {
                    project_rows.push(Row::new(RowKind::Section, name, "", 0));
                }
                project_rows.extend(hits);
            }
        }
        if !separate_files && !ctx.ui.browser.favorites_only && self.query.trim().is_empty() {
            scan_rows(ui, ctx, &mut project_rows);
        }
        let rows = BrowserRows {
            filesystem: if separate_files {
                filesystem_rows.as_deref().unwrap_or_default()
            } else {
                &[]
            },
            project: &project_rows,
        };
        self.keys(ui, ctx, &rows, search_focused);
        self.search_field(ui, ctx, layout.search);
        if let Some(rect) = layout.star {
            star_filter(ui, ctx, rect);
        }
        target_footer(ui, ctx, layout.footer);
        if let Some(rect) = layout.preview {
            preview::footer(ui, ctx, rect);
        }
        if let Some(rect) = layout.segments {
            segments(ui, ctx, rect);
        }
        self.list(ui, ctx, layout.list, &rows);
        drag_ghost(ui.ctx(), ctx.engine.host().catalog());
    }
}

/// The search field and segments sit above the scrollable browser list.
fn layout(ui: &Ui, has_segments: bool) -> Layout {
    let r = ui.max_rect();
    let pad = metrics::TOP_PAD;
    let search = Rect::from_min_size(
        pos2(r.left() + pad, r.top() + pad),
        vec2(
            r.width()
                - 2.0 * pad
                - if has_segments {
                    metrics::SEARCH_HEIGHT + pad
                } else {
                    0.0
                },
            metrics::SEARCH_HEIGHT,
        ),
    );
    let star = has_segments.then(|| {
        Rect::from_min_size(
            pos2(search.right() + pad, search.top()),
            vec2(metrics::SEARCH_HEIGHT, metrics::SEARCH_HEIGHT),
        )
    });
    let footer = Rect::from_min_max(
        pos2(r.left(), (r.bottom() - metrics::FOOTER_HEIGHT).max(r.top())),
        r.right_bottom(),
    );
    let preview = (!has_segments).then(|| {
        Rect::from_min_max(
            pos2(
                r.left(),
                (footer.top() - metrics::PREVIEW_HEIGHT).max(r.top()),
            ),
            pos2(r.right(), footer.top()),
        )
    });
    let segments = has_segments.then(|| {
        Rect::from_min_size(
            pos2(search.left(), search.bottom() + pad),
            vec2(r.width() - 2.0 * pad, komponist_tokens::size::CONTROL),
        )
    });
    let list = Rect::from_min_max(
        pos2(
            r.left() + metrics::LIST_PAD_X,
            segments.map_or(search.bottom(), |rect| rect.bottom()) + pad,
        ),
        pos2(
            r.right() - metrics::LIST_PAD_X,
            preview.unwrap_or(footer).top(),
        ),
    );
    Layout {
        search,
        star,
        footer,
        preview,
        segments,
        list,
    }
}

fn scan_rows(ui: &Ui, ctx: &ViewCtx<'_>, rows: &mut Vec<Row>) {
    let host = ctx.engine.host();
    let segment = ctx.ui.browser.segment;
    let lang = ctx.lang;
    if host.is_scanning() && segment != BrowserSegment::Presets {
        let progress = host.scan_progress();
        let text = progress.map_or_else(
            || lang.browser_scanning().to_owned(),
            |progress| lang.browser_scan_progress(progress.completed, progress.total),
        );
        let external = rows.iter().position(|row| {
            matches!(&row.kind,
            RowKind::Plugin { plugin, .. } if !komponist_plugin_manager::requires_bundled(plugin))
        });
        let area = if segment == BrowserSegment::Effects {
            "effects"
        } else {
            "instruments"
        };
        let open_area = area_start(rows, area)
            .filter(|&start| matches!(rows[start].kind, RowKind::Folder { expanded: true, .. }));
        let (index, level) = if let Some(index) = external {
            (index, rows[index].level)
        } else if let Some(start) = open_area {
            (area_end(rows, start), 1)
        } else {
            (area_start(rows, "presets").unwrap_or(rows.len()), 0)
        };
        rows.insert(
            index,
            Row::new(RowKind::ScanProgress(progress), text, "", level),
        );
        ui.ctx().request_repaint_after(metrics::SCAN_REPAINT);
    }
    if let Some(report) = host.last_scan() {
        let groups = [
            (
                "instruments",
                Some(komponist_bridge_protocol::PluginKind::Instrument),
            ),
            (
                "effects",
                Some(komponist_bridge_protocol::PluginKind::Effect),
            ),
            (
                "midi-effects",
                Some(komponist_bridge_protocol::PluginKind::MidiEffect),
            ),
            ("unclassified", None),
        ];
        for (area, kind) in groups {
            let show = match area {
                "instruments" => {
                    matches!(segment, BrowserSegment::All | BrowserSegment::Instruments)
                }
                "effects" => matches!(segment, BrowserSegment::All | BrowserSegment::Effects),
                _ => segment == BrowserSegment::All,
            };
            if show {
                append_failures(ctx, rows, report, area, kind);
            }
        }
    }
}

fn area_start(rows: &[Row], area: &str) -> Option<usize> {
    rows.iter()
        .position(|row| matches!(&row.kind, RowKind::Folder { key, .. } if key == area))
}

fn area_end(rows: &[Row], start: usize) -> usize {
    rows.iter()
        .enumerate()
        .skip(start + 1)
        .find(|(_, row)| row.level == 0)
        .map_or(rows.len(), |(index, _)| index)
}

fn append_failures(
    ctx: &ViewCtx<'_>,
    rows: &mut Vec<Row>,
    report: &ScanReport,
    area: &str,
    kind: Option<komponist_bridge_protocol::PluginKind>,
) {
    use komponist_bridge_protocol::PluginKind;
    let failures: Vec<_> = report
        .skipped
        .iter()
        .filter(|failure| {
            failure
                .plugin_kind
                .filter(|kind| *kind != PluginKind::Other)
                == kind
        })
        .collect();
    if failures.is_empty() {
        return;
    }
    let start = area_start(rows, area);
    if start.is_some_and(|start| {
        matches!(
            rows[start].kind,
            RowKind::Folder {
                expanded: false,
                ..
            }
        )
    }) {
        return;
    }
    let index = start.map_or(rows.len(), |start| area_end(rows, start));
    let level = u8::from(start.is_some());
    let key = model::folder_key("not-loaded", area);
    let lang = ctx.lang;
    let expanded = !ctx.ui.browser.collapsed.contains(&key);
    let mut group = vec![Row::new(
        RowKind::Folder { key, expanded },
        lang.browser_not_loaded(),
        failures.len().to_string(),
        level,
    )];
    if expanded {
        group.extend(failures.into_iter().map(|failure| {
            let name = failure
                .path
                .file_stem()
                .unwrap_or(failure.path.as_os_str())
                .to_string_lossy();
            let reason = match failure.kind {
                SkippedBundleKind::Crash => lang.browser_failed_crash(),
                SkippedBundleKind::MissingBuild => lang.browser_failed_build(),
                SkippedBundleKind::Unsupported => lang.browser_failed_format(),
                SkippedBundleKind::Other => lang.browser_failed_other(),
            };
            let mut row = Row::new(
                RowKind::ScanFailure(failure.path.clone()),
                name,
                reason,
                level + 1,
            );
            row.description = Some(failure.reason.clone());
            row
        }));
    }
    rows.splice(index..index, group);
}

fn star_filter(ui: &mut Ui, ctx: &mut ViewCtx<'_>, rect: Rect) {
    let on = ctx.ui.browser.favorites_only;
    let icon = if on { Icon::StarFilled } else { Icon::Star };
    if ui
        .put(
            rect,
            Button::icon(icon, ctx.lang.browser_star_filter()).on(on),
        )
        .clicked()
    {
        ctx.ui.browser.favorites_only = !on;
        ctx.ui.browser.highlighted = None;
    }
}

fn target_footer(ui: &mut Ui, ctx: &ViewCtx<'_>, rect: Rect) {
    if !ui.is_rect_visible(rect) {
        return;
    }
    let mut child = ui.new_child(
        UiBuilder::new()
            .id_salt("komponist_browser_target")
            .max_rect(rect.shrink2(vec2(metrics::TOP_PAD, 0.0)))
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    child.set_clip_rect(child.max_rect().intersect(ui.clip_rect()));
    px::hline(
        ui.painter(),
        rect.x_range(),
        rect.top(),
        color32(color::LINE_1),
    );
    let target = model::selected_track(ctx.project, &ctx.ui.selection.tracks)
        .and_then(|id| ctx.project.track(id));
    if let Some(track) = target {
        child.label(
            fonts::rich_text(ctx.lang.browser_target(), &typography::SMALL)
                .color(color32(color::TEXT_3)),
        );
        let (swatch, _) = child.allocate_exact_size(
            vec2(metrics::TARGET_SWATCH, metrics::TARGET_SWATCH),
            Sense::hover(),
        );
        px::fill(
            child.painter(),
            swatch,
            radius::S,
            color32(TrackPalette::new(track.hue.0).base),
        );
        let style = typography::SMALL;
        let galley = elided_galley(
            &child,
            &track.name,
            fonts::font_id(&style),
            style.line_height,
            child.available_width(),
        );
        let response = child.label(galley);
        response.widget_info(|| WidgetInfo::labeled(Role::Label, true, &track.name));
    } else {
        child.label(
            fonts::rich_text(ctx.lang.browser_no_target(), &typography::SMALL)
                .color(color32(color::TEXT_3)),
        );
    }
}

fn search_status(ui: &mut Ui, ctx: &mut ViewCtx<'_>, rows: &[Row], query: &str) {
    let count = rows
        .iter()
        .filter(|row| row.selectable() || row.tag == model::EXPORT_TAG)
        .count();
    let lang = ctx.lang;
    let active = ctx.ui.browser.favorites_only;
    let restricted = ctx.ui.browser.segment != BrowserSegment::All;
    if !query.trim().is_empty() {
        let label = lang.browser_hits(count, query.trim());
        let response =
            ui.label(fonts::rich_text(&label, &typography::SMALL).color(color32(color::TEXT_3)));
        response.widget_info(|| WidgetInfo::labeled(Role::Heading, true, &label));
    }
    if count != 0 || !(active || restricted) {
        return;
    }
    let reason = match (active, restricted) {
        (true, true) => lang.browser_no_results_both(),
        (true, false) => lang.browser_no_results_star(),
        _ => lang.browser_no_results_segment(),
    };
    ui.label(fonts::rich_text(reason, &typography::SMALL).color(color32(color::TEXT_3)));
    if ui
        .add(Button::new(lang.browser_search_all()).compact().quiet())
        .clicked()
    {
        ctx.ui.browser.favorites_only = false;
        ctx.ui.browser.highlighted = None;
        ctx.send(Action::Ui(UiAction::SetBrowserSegment(BrowserSegment::All)));
    }
}

/// The filesystem snapshot is shared across frames. Project rows follow it without copying it.
struct BrowserRows<'a> {
    filesystem: &'a [Row],
    project: &'a [Row],
}

impl BrowserRows<'_> {
    fn get(&self, index: usize) -> Option<&Row> {
        if index < self.filesystem.len() {
            self.filesystem.get(index)
        } else {
            self.project.get(index - self.filesystem.len())
        }
    }

    fn highlight(&self, highlighted: Option<usize>, query: &str) -> Option<usize> {
        if highlighted
            .and_then(|index| self.get(index))
            .is_some_and(Row::selectable)
        {
            return highlighted;
        }
        // Filesystem rows can be selected, but the first activatable search hit belongs to
        // the model rows (for example a take). Browsing files still supports normal selection.
        model::effective_highlight(self.project, None, query)
            .map(|index| self.filesystem.len() + index)
    }

    fn next_selectable(&self, current: Option<usize>, direction: i32) -> Option<usize> {
        let selectable = |index: &usize| self.get(*index).is_some_and(Row::selectable);
        let len = self.filesystem.len() + self.project.len();
        if direction > 0 {
            (current.map_or(0, |index| index + 1)..len).find(selectable)
        } else {
            (0..current.unwrap_or(len)).rfind(selectable)
        }
    }
}

/// The file section header is taller than its path, directory and audio rows.
fn file_row_top(index: usize) -> f32 {
    if index == 0 {
        0.0
    } else {
        metrics::SECTION_HEIGHT + (index - 1) as f32 * metrics::FILE_ROW_HEIGHT
    }
}

/// Half-open range intersecting the viewport, including a partially visible row at either end.
fn visible_file_rows(viewport: Rect, len: usize) -> std::ops::Range<usize> {
    let body_offset = |y: f32| (y - metrics::SECTION_HEIGHT) / metrics::FILE_ROW_HEIGHT;
    let first = if viewport.min.y < metrics::SECTION_HEIGHT {
        0
    } else {
        (body_offset(viewport.min.y).floor() as usize).saturating_add(1)
    };
    let end = if viewport.max.y > 0.0 {
        (body_offset(viewport.max.y).ceil() as usize).saturating_add(1)
    } else {
        0
    };
    first.min(len)..end.min(len)
}

impl Browser {
    /// ↑ ↓ Enter (and Esc in the field) before the text field sees them.
    fn keys(
        &mut self,
        ui: &mut Ui,
        ctx: &mut ViewCtx<'_>,
        rows: &BrowserRows<'_>,
        search_focused: bool,
    ) {
        let free = ctx.focused && ui.memory(|m| m.focused().is_none());
        let file_focused = ctx.focused
            && ctx.ui.browser.segment == BrowserSegment::Files
            && preview::row_focused(ui.ctx());
        if !search_focused && !free && !file_focused {
            return;
        }
        let (down, up, enter) = ui.input_mut(|i| {
            (
                i.consume_key(Modifiers::NONE, Key::ArrowDown),
                i.consume_key(Modifiers::NONE, Key::ArrowUp),
                i.consume_key(Modifiers::NONE, Key::Enter),
            )
        });
        let current = rows.highlight(ctx.ui.browser.highlighted, &self.query);
        let dir = i32::from(down) - i32::from(up);
        if dir != 0
            && let Some(next) = rows.next_selectable(current, dir)
        {
            ctx.ui.browser.highlighted = Some(next);
            self.scroll_to_mark = true;
        }
        if enter && let Some(row) = current.and_then(|i| rows.get(i)) {
            activate(ctx, row);
        }
        if search_focused && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            if self.query.is_empty() {
                ui.memory_mut(|m| m.surrender_focus(search_id()));
            } else {
                self.query.clear();
                ctx.send(Action::Ui(UiAction::SetBrowserQuery(String::new())));
            }
        }
    }

    /// The search field: `surface.2`, with text or focus `surface.0` and a 1 px accent edge.
    fn search_field(&mut self, ui: &mut Ui, ctx: &mut ViewCtx<'_>, rect: Rect) {
        if ctx.requests.focus_browser_search {
            ui.memory_mut(|m| m.request_focus(search_id()));
        }
        let focused = ui.memory(|m| m.has_focus(search_id()));
        let active = focused || !self.query.is_empty();
        let painter = ui.painter();
        let fill = if active {
            color::SURFACE_0
        } else {
            color::SURFACE_2
        };
        px::fill(painter, rect, radius::M, color32(fill));
        if active {
            px::outline(painter, rect, radius::M, -1.0, color32(color::ACCENT));
        }
        let style = typography::UI;
        let font = fonts::font_id(&style);
        let row_h = ui.fonts_mut(|f| f.row_height(&font));
        let left = rect.left() + metrics::SEARCH_PAD_X;
        let field = Rect::from_min_max(
            pos2(left, rect.center().y - row_h / 2.0),
            pos2(
                rect.right() - metrics::SEARCH_PAD_X,
                rect.center().y + row_h / 2.0,
            ),
        );
        let edit = egui::TextEdit::singleline(&mut self.query)
            .id(search_id())
            .frame(egui::Frame::NONE)
            .margin(egui::Margin::ZERO)
            .font(font)
            .text_color(color32(color::TEXT_1))
            .hint_text(
                fonts::rich_text(ctx.lang.browser_search(), &style).color(color32(color::TEXT_3)),
            )
            .desired_width(field.width())
            // ↑ ↓ and Esc belong to the browser while typing (egui would move or drop the focus).
            .event_filter(egui::EventFilter {
                horizontal_arrows: true,
                vertical_arrows: true,
                escape: true,
                tab: false,
            });
        let response = ui.put(field, edit);
        ui.ctx()
            .accesskit_node_builder(response.id, |n| n.set_label(ctx.lang.browser_search()));
        if let Some(shortcut) = ctx
            .keymap
            .label_for(&Action::Ui(UiAction::FocusBrowserSearch), ctx.lang)
        {
            w::tooltip::Tip::new(ctx.lang.browser_search())
                .shortcut(&shortcut)
                .attach(&response);
        }
        if response.changed() {
            ctx.send(Action::Ui(UiAction::SetBrowserQuery(self.query.clone())));
        }
    }

    /// The filesystem rows are laid out only where they intersect the scroll viewport.
    fn list(&mut self, ui: &mut Ui, ctx: &mut ViewCtx<'_>, rect: Rect, rows: &BrowserRows<'_>) {
        let mut child = ui.new_child(
            UiBuilder::new()
                .max_rect(rect)
                .id_salt("komponist_browser_list")
                .accessibility_role(Role::List)
                .accessibility_label(ctx.lang.browser_list()),
        );
        child.set_clip_rect(rect.intersect(ui.clip_rect()));
        group_bounds(&child, rect);
        let mark = rows.highlight(ctx.ui.browser.highlighted, &self.query);
        let scroll_to_mark = std::mem::take(&mut self.scroll_to_mark);
        egui::ScrollArea::vertical()
            .id_salt(("komponist_browser_scroll", ctx.ui.browser.segment))
            .auto_shrink([false, false])
            .show_viewport(&mut child, |ui, viewport| {
                ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                let width = ui.available_width();
                let file_count = rows.filesystem.len();
                if ctx.ui.browser.segment != BrowserSegment::Files
                    && (!self.query.trim().is_empty() || ctx.ui.browser.favorites_only)
                {
                    search_status(ui, ctx, rows.project, &self.query);
                }
                if scroll_to_mark && let Some(index) = mark.filter(|&index| index < file_count) {
                    // The newly marked row need not have a widget on this frame.
                    let (top, bottom) = (file_row_top(index), file_row_top(index + 1));
                    let min = ui.cursor().min + vec2(0.0, top);
                    ui.scroll_to_rect(Rect::from_min_size(min, vec2(width, bottom - top)), None);
                }

                let mut draw_rows = |ui: &mut Ui, first, visible: &[Row], initial_section: &str| {
                    let mut section = initial_section;
                    for (index, row) in (first..).zip(visible) {
                        if row.kind == RowKind::Section {
                            section = &row.name;
                        }
                        let id = ui.scope_id().with((
                            "komponist_browser_row",
                            section,
                            row.key(),
                            if row.kind == RowKind::Separator {
                                index
                            } else {
                                0
                            },
                        ));
                        let marked = mark == Some(index);
                        let response = row_ui(ui, ctx, id, row, width, marked, &self.query);
                        if marked && scroll_to_mark {
                            if ctx.ui.browser.segment == BrowserSegment::Files
                                && !ui.memory(|m| m.has_focus(search_id()))
                            {
                                response.request_focus();
                                preview::remember_focused_row(&response);
                            }
                            if index >= file_count {
                                response.scroll_to_me(None);
                            }
                        }
                        if response.clicked() && row.selectable() {
                            ctx.ui.browser.highlighted = Some(index);
                        }
                    }
                };
                if let Some(heading) = rows.filesystem.first() {
                    let visible = visible_file_rows(viewport, file_count);
                    ui.add_space(file_row_top(visible.start));
                    draw_rows(
                        ui,
                        visible.start,
                        &rows.filesystem[visible.clone()],
                        &heading.name,
                    );
                    ui.add_space(file_row_top(file_count) - file_row_top(visible.end));
                }
                draw_rows(ui, file_count, rows.project, "");
            });
    }
}

/// The segments "Alle · Instr. · Effekte · Presets", equally wide over the panel (`segs`).
fn segments(ui: &mut Ui, ctx: &mut ViewCtx<'_>, rect: Rect) {
    let items = model::segment_labels(ctx.lang).map(Item::new);
    let mut selected = SEGMENTS
        .iter()
        .position(|s| *s == ctx.ui.browser.segment)
        .unwrap_or(0);
    let mut child = ui.new_child(
        UiBuilder::new()
            .max_rect(rect)
            .id_salt("komponist_browser_segments"),
    );
    let response =
        child.add(Segmented::new(ctx.lang.browser_segments(), &mut selected, &items).equal_width());
    if response.changed() {
        ctx.send(Action::Ui(UiAction::SetBrowserSegment(SEGMENTS[selected])));
    }
}

/// What Enter or a double-click on `row` does; a folder opens or closes.
fn activate(ctx: &mut ViewCtx<'_>, row: &Row) {
    if let RowKind::Directory(path) = &row.kind {
        ctx.ui.browser.directory = Some(path.clone());
        ctx.ui.browser.highlighted = None;
        return;
    }
    if let RowKind::Folder { key, .. } = &row.kind {
        toggle_folder(ctx, key);
        return;
    }
    let track = model::selected_track(ctx.project, &ctx.ui.selection.tracks);
    for action in model::activate(row, ctx.project, track) {
        ctx.send(action);
    }
}

fn toggle_folder(ctx: &mut ViewCtx<'_>, key: &str) {
    let collapsed = &mut ctx.ui.browser.collapsed;
    if !collapsed.remove(key) {
        collapsed.insert(key.to_owned());
    }
}

/// One row (`B()`): its interaction, AccessKit node and painting.
fn row_ui(
    ui: &mut Ui,
    ctx: &mut ViewCtx<'_>,
    id: Id,
    row: &Row,
    width: f32,
    marked: bool,
    query: &str,
) -> Response {
    let height = match row.kind {
        RowKind::Section => metrics::SECTION_HEIGHT,
        RowKind::Separator => metrics::SEPARATOR_HEIGHT,
        _ if ctx.ui.browser.segment == BrowserSegment::Files => metrics::FILE_ROW_HEIGHT,
        _ => metrics::ROW_HEIGHT,
    };
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let sense = match row.kind {
        RowKind::Section | RowKind::Plain | RowKind::Separator | RowKind::ScanProgress(_) => {
            Sense::hover()
        }
        RowKind::Plugin { .. }
        | RowKind::Preset { .. }
        | RowKind::AudioFile { .. }
        | RowKind::MidiFile(_) => Sense::click_and_drag(),
        _ => Sense::click(),
    };
    let audition = ctx.ui.browser.segment == BrowserSegment::Files
        && matches!(row.kind, RowKind::AudioFile { .. });
    let toggle_preview = audition
        && ctx.focused
        && ui.memory(|m| m.has_focus(id))
        && ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Space));
    let response = ui.interact(rect, id, sense);
    if audition {
        if response.clicked() {
            response.request_focus();
        }
        if response.has_focus() {
            preview::remember_focused_row(&response);
        }
        if (toggle_preview || (response.clicked() && !ctx.ui.browser.manual_file_preview))
            && let RowKind::AudioFile { path, file } = &row.kind
        {
            ctx.send(Action::Ui(UiAction::PreviewFile {
                path: path.clone(),
                file: file.clone(),
                toggle: toggle_preview,
            }));
        }
    }
    let indent = f32::from(row.level) * metrics::LEVEL_INDENT;
    let x0 = rect.left() + metrics::ROW_PAD_X + indent;
    let icon_rect = Rect::from_center_size(
        pos2(x0 + metrics::ICON / 2.0, rect.center().y),
        vec2(metrics::ICON, metrics::ICON),
    );

    // Interaction.
    match &row.kind {
        RowKind::Plugin { plugin, .. } => {
            response.dnd_set_drag_payload(plugin.clone());
            if response.double_clicked() {
                activate(ctx, row);
            }
        }
        RowKind::AudioFile { path, file } if response.drag_started() => {
            let source = file
                .as_ref()
                .and_then(|file| file.resolve(ctx.project_dir))
                .unwrap_or_else(|| path.clone());
            response.dnd_set_drag_payload(crate::audio_import::AudioDrag {
                paths: vec![source],
                files: file.iter().cloned().collect(),
                name: row.name.clone(),
                meta: row.tag.clone(),
            });
        }
        RowKind::MidiFile(path) => {
            if response.drag_started() {
                response.dnd_set_drag_payload(MidiDrag {
                    path: path.clone(),
                    name: row.name.clone(),
                });
            }
        }
        RowKind::Directory(_) => {
            if response.double_clicked() {
                activate(ctx, row);
            }
        }
        RowKind::Folder { key, .. } => {
            if response.clicked() {
                toggle_folder(ctx, key);
            }
        }
        RowKind::Preset {
            plugin,
            source,
            device_name,
            ..
        } => {
            response.dnd_set_drag_payload(PresetDrag {
                plugin: plugin.clone(),
                source: source.clone(),
                name: row.name.clone(),
                device_name: device_name.clone(),
            });
            if response.double_clicked() {
                activate(ctx, row);
            }
        }
        RowKind::Take { .. } => {
            if response.double_clicked() {
                activate(ctx, row);
            }
        }
        RowKind::ScanFailure(_) => {
            response.context_menu(|ui| {
                if ui.button(ctx.lang.browser_retry_scan()).clicked() {
                    ctx.send(Action::Settings(SettingsAction::RescanPlugins));
                    ui.close();
                }
            });
        }
        RowKind::AudioFile { .. }
        | RowKind::Section
        | RowKind::Plain
        | RowKind::Separator
        | RowKind::ScanProgress(_) => {}
    }
    let st = state::State::of(ui, &response).with_selected(marked);
    accessibility(&response, row, marked);
    if let Some(description) = &row.description {
        response.clone().on_hover_text(description);
    }

    // The star sits on top of the row.
    let star_action = match &row.kind {
        RowKind::Plugin {
            plugin, favorite, ..
        } => Some((*favorite, SettingsAction::ToggleFavorite(plugin.clone()))),
        RowKind::Preset {
            plugin,
            source,
            favorite,
            ..
        } => Some((
            *favorite,
            SettingsAction::TogglePresetFavorite {
                plugin: plugin.clone(),
                source: source.clone(),
            },
        )),
        _ => None,
    };
    let mut star_visible = response.hovered();
    if let Some((favorite, action)) = star_action {
        let hit = Rect::from_x_y_ranges(
            (icon_rect.left() - metrics::TAG_PAD_X)..=(icon_rect.right() + metrics::TAG_PAD_X),
            rect.y_range(),
        );
        let star = ui.interact(hit, id.with("star"), Sense::click());
        star_visible |= star.hovered() || star.has_focus();
        let name = ctx.lang.browser_star(&row.name);
        star.widget_info(|| WidgetInfo::selected(Role::Button, true, favorite, &name));
        if star.has_focus() {
            focus::paint_ring(ui.painter(), hit, radius::S);
        }
        if star.clicked() {
            ctx.send(Action::Settings(action));
        }
    }

    if ui.is_rect_visible(rect) {
        paint_row(ui, row, rect, icon_rect, st, star_visible, query);
    }
    response
}

/// Role, name and states of a row: list items (with "expanded" for folders), headings for
/// sections, labels for plain text.
fn accessibility(response: &Response, row: &Row, marked: bool) {
    let name = row.name.clone();
    match &row.kind {
        RowKind::Separator => {}
        RowKind::Section => {
            response.widget_info(|| WidgetInfo::labeled(Role::Heading, true, &name));
        }
        RowKind::ScanProgress(_) => {
            response.widget_info(|| WidgetInfo::labeled(Role::Status, true, &name));
        }
        RowKind::Plain => {
            response.widget_info(|| WidgetInfo::labeled(Role::Label, true, &name));
        }
        kind => {
            response.widget_info(|| WidgetInfo::selected(Role::ListItem, true, marked, &name));
            let expanded = match kind {
                RowKind::Folder { expanded, .. } => Some(*expanded),
                _ => None,
            };
            let tag = row.tag.clone();
            w::accesskit(response, |n| {
                n.set_selected(marked);
                if let Some(e) = expanded {
                    n.set_expanded(e);
                }
                match (
                    tag.is_empty(),
                    row.description.as_deref().or(row.suffix.as_deref()),
                ) {
                    (false, Some(description)) => {
                        n.set_description(format!("{tag}. {description}"));
                    }
                    (true, Some(description)) => n.set_description(description),
                    (false, None) => n.set_description(tag),
                    (true, None) => {}
                }
            });
        }
    }
}

/// Paints a row: background (hover `surface.3`, marked `accent.surface`), icon, name, tag.
fn paint_row(
    ui: &Ui,
    row: &Row,
    rect: Rect,
    icon_rect: Rect,
    st: state::State,
    hovered: bool,
    query: &str,
) {
    let x0 = icon_rect.left();
    let ppp = ui.pixels_per_point();
    let painter = ui.painter();
    if row.kind == RowKind::Separator {
        px::hline(
            painter,
            x0..=rect.right() - metrics::ROW_PAD_X,
            rect.center().y,
            color32(color::LINE_1),
        );
        return;
    }
    if let RowKind::ScanProgress(progress) = row.kind {
        let ink = color32(color::TEXT_3);
        let style = typography::SMALL;
        let width = rect.right() - metrics::ROW_PAD_X - x0;
        let galley = elided_galley(
            ui,
            &row.name,
            fonts::font_id(&style),
            style.line_height,
            width,
        );
        painter.galley(w::text_pos(rect, &galley, x0, ppp), galley, ink);
        let y = rect.bottom() - metrics::TAG_PAD_X;
        px::hline(painter, x0..=x0 + width, y, color32(color::LINE_1));
        if let Some(progress) = progress
            && progress.total > 0
            && progress.completed > 0
        {
            let end = x0 + width * progress.completed as f32 / progress.total as f32;
            px::hline(painter, x0..=end, y, color32(color::ACCENT));
        }
        return;
    }
    if row.selectable() {
        let fill = if st.selected {
            Some(color::ACCENT_SURFACE)
        } else if st.pressed {
            Some(color::SURFACE_4)
        } else if st.hovered {
            Some(color::SURFACE_3)
        } else {
            None
        };
        if let Some(fill) = fill {
            px::fill(painter, rect, radius::S, color32(fill));
        }
        if st.focused {
            focus::paint_ring(painter, rect, radius::S);
        }
    }
    if row.kind == RowKind::Section {
        let g = w::styled_galley(ui, &row.name, &typography::LABEL);
        let y = rect.bottom() - metrics::SECTION_PAD_BOTTOM - g.size().y;
        let pos = pos2(px::snap(x0, ppp), px::snap(y, ppp));
        painter.galley(pos, g, color32(color::TEXT_3));
        return;
    }

    // Icon column (not for plain text, as the prototype's `plain()`).
    let has_icon = row.kind != RowKind::Plain;
    match &row.kind {
        RowKind::Plugin { favorite, .. } | RowKind::Preset { favorite, .. } => {
            if *favorite {
                icons::paint_in(ui, icon_rect, Icon::StarFilled, color32(color::STATE_SOLO));
            } else if hovered || st.focused {
                icons::paint_in(ui, icon_rect, Icon::Star, color32(color::TEXT_4));
            }
        }
        RowKind::Folder { expanded, .. } => {
            let [cw, ch] = wm::CARET;
            let caret = if *expanded { Caret::Down } else { Caret::Right };
            let size = if *expanded {
                vec2(cw, ch)
            } else {
                vec2(ch, cw)
            };
            let r = px::snap_rect(Rect::from_center_size(icon_rect.center(), size), ppp);
            icons::paint_caret(painter, r, caret, color32(color::TEXT_3));
        }
        RowKind::Directory(_) => {
            icons::paint_in(ui, icon_rect, Icon::Folder, color32(color::TEXT_3))
        }
        RowKind::AudioFile { .. } => {
            icons::paint_in(ui, icon_rect, Icon::AudioWaveform, color32(color::TEXT_3))
        }
        RowKind::MidiFile(_) => icons::paint_in(ui, icon_rect, Icon::Piano, color32(color::TEXT_3)),
        _ => {}
    }

    // Tag on the right.
    let mut right = rect.right() - metrics::ROW_PAD_X;
    if !row.tag.is_empty() {
        let g = w::styled_galley(ui, &row.tag, &typography::VALUE_S);
        let boxed = matches!(row.kind, RowKind::Plugin { .. } | RowKind::Folder { .. });
        let pad = if boxed { metrics::TAG_PAD_X } else { 0.0 };
        let tag = Rect::from_min_size(
            pos2(
                right - g.size().x - 2.0 * pad,
                rect.center().y - g.size().y / 2.0 - metrics::TAG_PAD_Y,
            ),
            vec2(
                g.size().x + 2.0 * pad,
                g.size().y + 2.0 * metrics::TAG_PAD_Y,
            ),
        );
        if boxed {
            px::fill(
                painter,
                px::snap_rect(tag, ppp),
                radius::S,
                color32(color::SURFACE_2),
            );
        }
        let pos = w::text_pos_centered(tag, &g, ppp);
        let ink = if matches!(row.kind, RowKind::ScanFailure(_)) {
            color::STATE_WARNING
        } else {
            color::TEXT_3
        };
        painter.galley(pos, g, color32(ink));
        right = tag.left() - metrics::ROW_GAP;
    }

    // Name.
    let name_x = if has_icon {
        x0 + metrics::ICON + metrics::ROW_GAP
    } else {
        x0
    };
    let text = match row.kind {
        RowKind::Folder { ref key, .. } if key.starts_with("not-loaded/") => color::STATE_WARNING,
        RowKind::Preset { .. } | RowKind::Plain => color::TEXT_2,
        _ => color::TEXT_1,
    };
    let galley = row_text(ui, row, query, color32(text), right - name_x);
    painter.galley(
        w::text_pos(rect, &galley, name_x, ppp),
        galley,
        color32(text),
    );
}

fn row_text(
    ui: &Ui,
    row: &Row,
    query: &str,
    ink: egui::Color32,
    width: f32,
) -> std::sync::Arc<egui::Galley> {
    use egui::text::{LayoutJob, TextFormat, TextWrapping};
    let mut job = LayoutJob::default();
    let mut append = |text: &str, ink| {
        let format = TextFormat {
            font_id: fonts::font_id(&typography::UI),
            line_height: Some(typography::UI.line_height),
            color: ink,
            ..TextFormat::default()
        };
        let mut remaining = text;
        while let Some(range) = match_range(remaining, query) {
            job.append(&remaining[..range.start], 0.0, format.clone());
            job.append(
                &remaining[range.clone()],
                0.0,
                TextFormat {
                    color: color32(color::ACCENT_INK),
                    background: color32(color::ACCENT_HOVER),
                    ..format.clone()
                },
            );
            remaining = &remaining[range.end..];
        }
        job.append(remaining, 0.0, format);
    };
    append(&row.name, ink);
    if let Some(suffix) = &row.suffix {
        append(&format!("  {suffix}"), color32(color::TEXT_3));
    }
    job.wrap = TextWrapping::truncate_at_width(width.max(0.0));
    ui.painter().layout_job(job)
}

/// Map a case-insensitive match back to UTF-8 boundaries in the displayed text.
fn match_range(text: &str, query: &str) -> Option<std::ops::Range<usize>> {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return None;
    }
    let lower = text.to_lowercase();
    let start = lower.find(&query)?;
    let end = start + query.len();
    let mut folded = 0;
    let mut original_start = None;
    for (index, ch) in text.char_indices() {
        folded += ch.to_lowercase().map(char::len_utf8).sum::<usize>();
        if folded > start {
            original_start.get_or_insert(index);
        }
        if folded >= end {
            return Some(original_start?..index + ch.len_utf8());
        }
    }
    None
}

/// While a plugin is dragged: its name at the pointer, in a tooltip frame.
fn drag_ghost(ctx: &egui::Context, catalog: &komponist_plugin_manager::Catalog) {
    let text = if let Some(plugin) = egui::DragAndDrop::payload::<PluginRef>(ctx) {
        crate::views::catalog_plugin_name(komponist_ui::lang(ctx), catalog, &plugin)
    } else if let Some(preset) = egui::DragAndDrop::payload::<PresetDrag>(ctx) {
        komponist_ui::lang(ctx).browser_drag_preset(&preset.name, &preset.device_name)
    } else if let Some(audio) = egui::DragAndDrop::payload::<crate::audio_import::AudioDrag>(ctx) {
        format!("{} · {}", audio.name, audio.meta)
    } else if let Some(midi) = egui::DragAndDrop::payload::<MidiDrag>(ctx) {
        midi.name.clone()
    } else {
        return;
    };
    let Some(pos) = ctx.pointer_latest_pos() else {
        return;
    };
    let offset = vec2(metrics::GHOST_OFFSET, metrics::GHOST_OFFSET);
    Area::new(Id::unique("komponist_browser_drag_ghost"))
        .order(Order::Tooltip)
        .fixed_pos(pos + offset)
        .interactable(false)
        .show(ctx, |ui| {
            tooltip::frame().show(ui, |ui| {
                ui.label(fonts::rich_text(&text, &tooltip::TEXT).color(color32(color::TEXT_1)));
            });
        });
}

#[cfg(test)]
mod tests {
    use egui_kittest::kittest::{NodeT as _, Queryable as _};

    use super::*;

    #[test]
    fn localized_plugin_description_keeps_the_format_in_accesskit() {
        let plugin = komponist_model::PluginRef {
            format: komponist_model::PluginFormat::Clap,
            id: "example.reverb".into(),
            name: "Reverb".into(),
            vendor: String::new(),
            version: String::new(),
            module: Box::default(),
        };
        for (description, expected) in [
            (Some("Stereo-Reverb"), "CLAP. Stereo-Reverb"),
            (None, "CLAP"),
        ] {
            let mut row = Row::new(
                RowKind::Plugin {
                    plugin: plugin.clone(),
                    kind: komponist_bridge_protocol::PluginKind::Effect,
                    favorite: false,
                },
                "Hall",
                "CLAP",
                0,
            );
            row.description = description.map(str::to_owned);
            let mut h = komponist_ui::snapshot::builder(1.0).build_ui(|ui| {
                let response = ui.allocate_response(vec2(120.0, 24.0), Sense::click());
                accessibility(&response, &row, false);
            });
            h.run();
            assert_eq!(
                h.get_by_role_and_label(Role::ListItem, "Hall")
                    .accesskit_node()
                    .description()
                    .as_deref(),
                Some(expected)
            );
        }
    }
}
