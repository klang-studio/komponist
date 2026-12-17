//! The views the shell hosts, and the seam where WP-40 … WP-44 plug them in.
//!
//! The shell (WP-30) owns the frame: it lays out the panels, draws the panel headers (with the
//! focus accent line), the dock's tab strip, the empty states, and decides which view shows. A
//! view fills a rect it is given and reports what the user did as [`Action`]s through
//! [`ViewCtx::send`]; it never changes the document. It may change its own view state in
//! [`crate::ui_state::UiState`] (scroll, zoom while dragging) directly.
//!
//! | Slot | Shown in | Owner |
//! |---|---|---|
//! | [`Views::arrangement`] | centre, above the dock | WP-40 (`views/arrangement/`) |
//! | [`Views::piano_roll`] | dock, editor tab, MIDI clip | WP-41 (`views/piano_roll/`) |
//! | [`Views::step_seq`] | dock, editor tab, step clip | WP-42 (`views/step_seq/`) |
//! | [`Views::mixer`] | dock, mixer tab | WP-43 (`views/mixer/`) |
//! | [`Views::inspector`] | right panel | WP-43 (`views/inspector/`) |
//! | [`Views::browser`] | left panel | WP-44 (`views/browser/`) |
//! | [`Views::devices`] | dock, "Geräte" tab | WP-44 (`views/devices/`) |
//!
//! Each slot holds its view's own type implementing [`View`], created in [`Views::new`].

pub mod arrangement;
pub mod audio_editor;
pub mod audio_inputs;
pub mod automation;
pub mod browser;
mod clip_sections;
pub mod devices;
pub(crate) mod gesture;
pub mod grid;
pub mod inspector;
pub mod late;
pub mod mixer;
pub mod piano_roll;
pub mod routing;
pub mod step_seq;
pub mod track_macros;
mod waveform_lookup;

use std::sync::Arc;

use egui::text::{LayoutJob, TextFormat, TextWrapping};
use egui::{Color32, FontId, Galley, Rect, Ui};
use komponist_i18n::Lang;
use komponist_model::{PluginFormat, Project};
use komponist_tokens::egui_support::color32;
use komponist_tokens::{color, typography};
use komponist_ui::{fonts, px, widgets};

use crate::actions::Action;
use crate::keymap::Keymap;
use crate::meters::Meters;
use crate::ui_state::UiState;
use komponist_session::engine_sync::EngineSync;
use komponist_session::recording::midi::Recording;

pub(super) fn parameter_value_texts(lang: Lang) -> komponist_model::params::ValueTexts {
    komponist_model::params::ValueTexts {
        on: lang.value_on(),
        off: lang.value_off(),
        percent: lang.value_percent(),
    }
}

/// What a view gets for one frame.
pub struct ViewCtx<'a> {
    /// The project (read-only; changes go through [`Action::Edit`]).
    pub project: &'a Arc<Project>,
    /// Base folder for the project's linked audio files (absent for an unsaved project).
    pub project_dir: Option<&'a std::path::Path>,
    /// Shared, injectable device inventory provider. Input choosers enumerate on a worker.
    pub audio_devices: Option<Arc<dyn crate::audio_settings::AudioDevices>>,
    /// The view state; a view may change its own scroll and zoom fields directly.
    pub ui: &'a mut UiState,
    /// Engine telemetry (playhead, transport state), device status, track meters.
    pub engine: &'a EngineSync,
    /// Meter ballistics of the master and the tracks (updated once per frame by the shell).
    pub meters: &'a mut Meters,
    /// The shortcut table, for the shortcut column of menus and tooltips.
    pub keymap: &'a Keymap,
    /// Whether this view's area has the keyboard focus (the shell draws the accent line).
    pub focused: bool,
    /// Available tools space in the dock row, between its tabs and outer actions.
    pub dock_tools: Option<egui::Rect>,
    /// One-shot requests from the dispatcher to views.
    pub requests: Requests,
    /// The take being recorded (WP-51): the arrangement and the piano roll draw it.
    pub recording: Option<&'a Recording>,
    /// Automation points and lane states of the current write pass.
    pub(crate) automation_capture:
        Option<&'a komponist_session::recording::automation::AutomationCapture>,
    /// Live audio capture overlay, separate from the MIDI recording overlay.
    pub audio_recording: Option<&'a komponist_session::recording::audio::AudioRecording>,
    /// Folder behind the provisional-recordings notice, if any.
    pub provisional_recordings: Option<&'a std::path::Path>,
    /// This session's WAV exports of the project, oldest first (WP-53b): the browser lists them
    /// under Projekt › Exporte.
    pub exports: &'a [std::path::PathBuf],
    pub(crate) file_preview: Option<&'a browser::preview::Preview>,
    /// MIDI keys held live right now, by the computer keyboard and on the MIDI inputs (engine
    /// telemetry, `Telemetry::held_input_keys`): the piano roll's keyboard lights them like the
    /// prototype's `app.held`.
    pub held_notes: Vec<u8>,
    /// The language of the UI: views read their texts as `ctx.lang.xxx()` (`docs/I18N.md`).
    pub lang: Lang,
    actions: &'a mut Vec<Action>,
}

/// One-shot requests from the dispatcher to the views, valid for one frame.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Requests {
    /// Ctrl F: the browser puts the keyboard focus into its search field.
    pub focus_browser_search: bool,
    /// Z with the piano roll focused: fit the open clip into the view.
    pub fit_piano_roll: bool,
    /// Horizontal zoom steps (> 0 zooms in) of the keys plus and minus with the piano roll
    /// focused, around the pointer or the playhead; only the view knows the grid it zooms.
    pub piano_roll_zoom: i32,
}

impl<'a> ViewCtx<'a> {
    /// A context for one view; `actions` collects what it sends.
    pub fn new(
        project: &'a Arc<Project>,
        ui: &'a mut UiState,
        engine: &'a EngineSync,
        meters: &'a mut Meters,
        keymap: &'a Keymap,
        actions: &'a mut Vec<Action>,
    ) -> ViewCtx<'a> {
        ViewCtx {
            project,
            project_dir: None,
            audio_devices: None,
            ui,
            engine,
            meters,
            keymap,
            focused: false,
            dock_tools: None,
            requests: Requests::default(),
            recording: None,
            automation_capture: None,
            audio_recording: None,
            provisional_recordings: None,
            exports: &[],
            file_preview: None,
            held_notes: Vec::new(),
            lang: Lang::default(),
            actions,
        }
    }

    pub(crate) fn automation_value(
        &self,
        owner: komponist_model::automation::AutomationOwner,
        target: &komponist_model::automation::AutomationTarget,
    ) -> Option<f32> {
        self.automation_capture
            .and_then(|capture| capture.current_value(owner, target))
            .or_else(|| automation::automation_controls(self, owner, target))
    }

    /// Reports a user intention; the shell dispatches it after the frame's views ran.
    pub fn send(&mut self, action: Action) {
        self.actions.push(action);
    }
}

/// A view the shell hosts.
pub trait View {
    /// Discards view state that belongs to the previous document.
    fn reset_document(&mut self) {}

    /// The content of the panel header right of the title (the arrangement's grid, snap and
    /// zoom controls; the browser's and inspector's header actions), in `ui` laid out right of
    /// the title. Nothing by default.
    fn header(&mut self, _ui: &mut Ui, _ctx: &mut ViewCtx<'_>) {}

    /// Fills `ui.max_rect()` (the panel below its header). The shell has painted the panel
    /// background.
    fn show(&mut self, ui: &mut Ui, ctx: &mut ViewCtx<'_>);
}

/// Paints `title` (and `detail` below it) centred in `rect`: `title` in `type.ui` medium
/// `text.2`, `detail` in `type.ui` `text.3`, 6 px apart (the dock's empty state).
/// AccessKit reads them as labels.
pub fn centered_text(ui: &mut Ui, rect: Rect, title: &str, detail: Option<&str>) {
    let ppp = ui.pixels_per_point();
    let style = typography::UI;
    let title_g = widgets::galley(
        ui,
        title,
        widgets::font_at(&style, widgets::metrics::MEDIUM),
        style.line_height,
    );
    let detail_g =
        detail.map(|d| widgets::galley(ui, d, fonts::font_id(&style), style.line_height));
    let gap = komponist_tokens::space::SPACE_1_5;
    let height = title_g.size().y + detail_g.as_ref().map_or(0.0, |g| gap + g.size().y);
    let mut y = rect.center().y - height / 2.0;
    let mut place = |ui: &mut Ui, galley: Arc<egui::Galley>, text: &str, color: [u8; 4]| {
        let x = rect.center().x - galley.size().x / 2.0;
        let pos = egui::pos2(px::snap(x, ppp), px::snap(y, ppp));
        let r = Rect::from_min_size(pos, galley.size());
        y += galley.size().y + gap;
        let response = ui.allocate_rect(r, egui::Sense::hover());
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, text));
        ui.painter().galley(pos, galley, color32(color));
    };
    place(ui, title_g, title, color::TEXT_2);
    if let (Some(g), Some(d)) = (detail_g, detail) {
        place(ui, g, d, color::TEXT_3);
    }
}

/// The standard format tag of a CLAP or VST3 plugin.
pub fn format_tag(_lang: Lang, format: PluginFormat) -> &'static str {
    match format {
        PluginFormat::Clap => "CLAP",
        PluginFormat::Vst3 => "VST3",
    }
}

/// The catalog label distinguishes a shipped bundle from an external CLAP with the same ID.
pub fn catalog_plugin_tag(lang: Lang, plugin: &komponist_model::PluginRef) -> &'static str {
    if komponist_plugin_manager::requires_bundled(plugin) {
        lang.browser_bundled_device()
    } else {
        format_tag(lang, plugin.format)
    }
}

/// The scanned device name in the UI language, or the name saved in a missing device's reference.
pub fn catalog_plugin_name(
    lang: Lang,
    catalog: &komponist_plugin_manager::Catalog,
    plugin: &komponist_model::PluginRef,
) -> String {
    catalog.resolve(plugin).map_or_else(
        || plugin.name.clone(),
        |entry| entry.display_name(lang.code()).to_owned(),
    )
}

/// The name of track hue `index` (0 ..= 13, the order of `komponist_tokens::track::HUES`) in `lang`.
pub fn hue_name(lang: Lang, index: usize) -> &'static str {
    [
        lang.hue_red(),
        lang.hue_vermilion(),
        lang.hue_orange(),
        lang.hue_yellow(),
        lang.hue_lime(),
        lang.hue_green(),
        lang.hue_emerald(),
        lang.hue_teal(),
        lang.hue_cyan(),
        lang.hue_blue(),
        lang.hue_indigo(),
        lang.hue_violet(),
        lang.hue_magenta(),
        lang.hue_pink(),
    ][index]
}

/// The 14 track colours as swatches with their names in `lang` (the UI crate's
/// [`widgets::context_menu::track_swatches`] carries German names).
pub fn hue_swatches(lang: Lang) -> [widgets::context_menu::Swatch<'static>; 14] {
    let mut swatches = widgets::context_menu::track_swatches();
    for (i, swatch) in swatches.iter_mut().enumerate() {
        swatch.name = hue_name(lang, i);
    }
    swatches
}

/// `text` on one line in `font`, cut with "…" to at most `max_width` (CSS `text-overflow:
/// ellipsis`); colour [`Color32::PLACEHOLDER`] (the painter's colour applies).
pub fn elided_galley(
    ui: &Ui,
    text: &str,
    font: FontId,
    line_height: f32,
    max_width: f32,
) -> Arc<Galley> {
    let mut job = LayoutJob::single_section(
        text.to_owned(),
        TextFormat {
            font_id: font,
            line_height: Some(line_height),
            color: Color32::PLACEHOLDER,
            ..Default::default()
        },
    );
    job.wrap = TextWrapping::truncate_at_width(max_width.max(0.0));
    ui.painter().layout_job(job)
}

/// Gives the AccessKit node of the group `ui` the bounds `rect` (egui leaves a `Ui`'s node without
/// bounds), so tests, the egui MCP server and screen readers can locate it.
pub fn group_bounds(ui: &Ui, rect: Rect) {
    ui.ctx().accesskit_node_builder(ui.unique_id(), |n| {
        n.set_bounds(egui::accesskit::Rect {
            x0: rect.min.x.into(),
            y0: rect.min.y.into(),
            x1: rect.max.x.into(),
            y1: rect.max.y.into(),
        });
    });
}

/// The views of the shell, one slot each (see the module docs).
pub struct Views {
    /// Centre: arrangement (WP-40).
    pub arrangement: Box<dyn View>,
    /// Dock editor tab, MIDI clips (WP-41).
    pub piano_roll: Box<dyn View>,
    /// Dock editor for an audio clip.
    pub waveform: Box<dyn View>,
    /// Dock editor tab, step clips (WP-42).
    pub step_seq: Box<dyn View>,
    /// Dock mixer tab (WP-43).
    pub mixer: mixer::Mixer,
    /// Right panel (WP-43).
    pub inspector: Box<dyn View>,
    /// Left panel (WP-44).
    pub browser: Box<dyn View>,
    /// Dock "Geräte" tab (WP-44).
    pub devices: Box<dyn View>,
}

impl Views {
    /// The views of this build (WP-40 … WP-44).
    pub fn new() -> Views {
        Views {
            arrangement: Box::new(arrangement::Arrangement::new()),
            piano_roll: Box::new(piano_roll::PianoRoll::new()),
            waveform: Box::new(audio_editor::AudioEditor::default()),
            step_seq: Box::new(step_seq::StepSequencer::new()),
            mixer: mixer::Mixer::new(),
            inspector: Box::new(inspector::Inspector::new()),
            browser: Box::new(browser::Browser::new()),
            devices: Box::new(devices::Devices::new()),
        }
    }
}

impl Default for Views {
    fn default() -> Views {
        Views::new()
    }
}
