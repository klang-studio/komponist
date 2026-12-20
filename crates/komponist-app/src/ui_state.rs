//! View state of the app, per panel (ARCHITECTURE §9.3).
//!
//! Everything here is UI state: not part of the document, not undone, not saved with the project.
//! Selection, focus, zoom, scroll, open panels and dialogs live here. Sizes are design px (= egui
//! points); their defaults and ranges come from `komponist-tokens` (`size.*`), never literals.
//!
//! Thread: UI thread only.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::Instant;

use komponist_model::automation::{Lane, LaneId};
use komponist_model::params::ParamId;
use komponist_model::{
    ClipContent, ClipId, Device, DeviceId, Grid, NoteId, Project, Tick, TickRange, Track, TrackId,
};
use komponist_plugin_manager::MissingPlugin;
use komponist_tokens::size;

use crate::actions::{Action, ExportSettings};
use crate::metrics;
use crate::settings::Favorites;

/// Which panel has keyboard focus. Shortcuts are looked up per area (`Keymap::lookup`); the focused
/// panel shows a 1 px accent line at the top of its header.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum FocusArea {
    /// Transport bar.
    Transport,
    /// Browser panel.
    Browser,
    /// Arrangement (track headers and timeline).
    #[default]
    Arrangement,
    /// Inspector panel.
    Inspector,
    /// Piano roll in the dock's editor tab.
    PianoRoll,
    /// Audio source waveform editor.
    Waveform,
    /// Step sequencer in the dock's editor tab.
    StepSequencer,
    /// Device chain in the dock's "Geräte" tab.
    Devices,
    /// Mixer in the dock's "Mixer" tab.
    Mixer,
    /// A modal dialog (settings, export, missing plugins).
    Dialog,
}

impl FocusArea {
    /// Whether the area is a canvas. Tab toggles arrangement ↔ mixer only from a canvas; elsewhere
    /// Tab moves focus between widgets (ARCHITECTURE §13.1).
    pub fn is_canvas(self) -> bool {
        matches!(
            self,
            FocusArea::Arrangement
                | FocusArea::PianoRoll
                | FocusArea::Waveform
                | FocusArea::StepSequencer
                | FocusArea::Mixer
        )
    }
}

/// The whole view state.
#[derive(Debug, Clone, PartialEq)]
pub struct UiState {
    /// Start screen (S09) or a project.
    pub screen: Screen,
    /// Keyboard focus.
    pub focus: FocusArea,
    /// Panel visibility and sizes (layout 2a with dock).
    pub layout: PanelLayout,
    /// What is selected.
    pub selection: Selection,
    /// Arrangement view.
    pub arrangement: ArrangementView,
    /// Arrangement lanes individually hidden for this editing session.
    pub hidden_automation_lanes: BTreeSet<LaneId>,
    /// The automation canvas under the pointer supplies a status hint for this frame.
    /// Which clip the editor tab shows.
    pub editor: EditorView,
    /// Piano roll view.
    pub piano_roll: PianoRollView,
    /// Source waveform zoom and scroll.
    pub waveform: WaveformView,
    /// Step sequencer view.
    pub step_seq: StepSeqView,
    /// Mixer view.
    pub mixer: MixerView,
    /// Device chain view.
    pub devices: DevicesView,
    /// The user's saved parts of parameter groups (#579), read from the parts folder at start.
    pub user_parts: crate::parts::Library,
    /// Track macro selection and mapping mode.
    pub track_macros: TrackMacrosView,
    /// Browser panel.
    pub browser: BrowserView,
    pub(crate) inactive_browser: BrowserView,
    /// Inspector panel.
    pub inspector: InspectorView,
    /// Start screen (S09).
    pub start: StartView,
    /// The open modal dialog.
    pub dialog: Option<Dialog>,
    /// Open plugin frame windows.
    pub plugin_windows: Vec<PluginWindow>,
    /// Message in the status bar.
    pub status: Option<StatusMessage>,
    /// Computer keyboard MIDI active (ARCHITECTURE §13.2).
    pub keyboard_midi: bool,
}

impl UiState {
    /// The initial state: start screen, default panel sizes from the tokens, nothing selected.
    pub fn new() -> UiState {
        UiState {
            screen: Screen::Start,
            focus: FocusArea::default(),
            layout: PanelLayout::default(),
            selection: Selection::default(),
            arrangement: ArrangementView::default(),
            hidden_automation_lanes: BTreeSet::new(),
            editor: EditorView::default(),
            piano_roll: PianoRollView::default(),
            waveform: WaveformView::default(),
            step_seq: StepSeqView::default(),
            mixer: MixerView::default(),
            devices: DevicesView::default(),
            user_parts: Default::default(),
            track_macros: TrackMacrosView::default(),
            browser: BrowserView::default(),
            inactive_browser: BrowserView {
                segment: BrowserSegment::Files,
                ..BrowserView::default()
            },
            inspector: InspectorView::default(),
            start: StartView::default(),
            dialog: None,
            plugin_windows: Vec::new(),
            status: None,
            keyboard_midi: false,
        }
    }

    /// The editor kind the dock's editor tab shows for the open clip in `project`: the step
    /// sequencer for a step clip, else the piano roll (also without a clip).
    pub fn editor_area(&self, project: &Project) -> FocusArea {
        let step = self
            .editor
            .clip
            .and_then(|id| project.find_clip(id))
            .is_some_and(|(_, clip)| matches!(clip.content, ClipContent::Step(_)));
        if step {
            FocusArea::StepSequencer
        } else if self
            .editor
            .clip
            .and_then(|id| project.find_clip(id))
            .is_some_and(|(_, clip)| matches!(clip.content, ClipContent::Audio(_)))
        {
            FocusArea::Waveform
        } else {
            FocusArea::PianoRoll
        }
    }

    /// The focus area of the dock's active tab ([`UiState::editor_area`] for the editor tab).
    pub fn dock_area(&self, project: &Project) -> FocusArea {
        match self.layout.dock_tab {
            DockTab::Editor => self.editor_area(project),
            DockTab::Devices => FocusArea::Devices,
            DockTab::Mixer => FocusArea::Mixer,
        }
    }
}

impl FocusArea {
    /// Whether the area lives in the dock.
    pub fn in_dock(self) -> bool {
        matches!(
            self,
            FocusArea::PianoRoll
                | FocusArea::Waveform
                | FocusArea::StepSequencer
                | FocusArea::Devices
                | FocusArea::Mixer
        )
    }
}

/// Transient track macro interaction state.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TrackMacrosView {
    /// Selected macro slot for each track; defaults to the first slot.
    pub selected: BTreeMap<TrackId, u8>,
    /// The track whose parameters are currently mapping candidates.
    pub mapping: Option<TrackId>,
    /// Bumped when Escape cancels the current drag, before the pointer is released.
    pub(crate) range_drag_epoch: u64,
    /// Explicit card state per track. Unassigned cards start collapsed.
    pub collapsed: BTreeMap<TrackId, bool>,
    /// The macro knob currently hovered or dragged, and whether it is in the inspector.
    pub hovered: Option<(TrackId, u8, bool)>,
    /// A mapping-list target to highlight when the device chain is revealed.
    pub revealed: Option<(TrackId, komponist_model::automation::AutomationTarget)>,
}

impl TrackMacrosView {
    /// A manual choice takes precedence over the current assignments.
    pub fn is_collapsed(&self, track: &Track) -> bool {
        self.collapsed
            .get(&track.id)
            .copied()
            .unwrap_or_else(|| track.macros.0.iter().all(|slot| slot.mappings.is_empty()))
    }

    /// The zero-based selected slot of the track.
    pub fn selected(&self, track: TrackId) -> u8 {
        self.selected.get(&track).copied().unwrap_or_default()
    }
}

impl Default for PanelLayout {
    fn default() -> Self {
        Self {
            sidebar: Some(SidebarArea::Browser),
            inspector: true,
            overlay: None,
            sizes: [PanelSizes::default(); 3],
            dock_open: true,
            dock_maximized: false,
            dock_tab: DockTab::Editor,
            mixer_view: false,
            mixer_overlay: false,
        }
    }
}

impl Default for ArrangementView {
    /// The prototype's zoom (72 px per bar), scrolled to the start, grid one bar, snap on.
    fn default() -> ArrangementView {
        ArrangementView {
            px_per_bar: metrics::arrangement::PX_PER_BAR,
            header_width: metrics::layout::TRACK_HEADER_WIDTHS[2],
            buses_folded: None,
            pinned_scroll_y: 0.0,
            short_window: false,
            scroll_tick: 0.0,
            scroll_y: 0.0,
            v_zoom: 1.0,
            grid: Grid::Bar,
            snap: true,
            rename_request: None,
            automation_reveal: None,
        }
    }
}

impl Default for PianoRollView {
    /// Pointer tool, 1/16 grid with snap, keys `size.key` high, velocity lane
    /// shown.
    fn default() -> PianoRollView {
        PianoRollView {
            tool: Tool::Pointer,
            grid: Grid::Sixteenth,
            snap: true,
            px_per_bar: metrics::piano_roll::PX_PER_BAR,
            scroll_tick: 0.0,
            key_height: size::key::DEFAULT,
            top_key: metrics::piano_roll::TOP_KEY,
            velocity_lane: true,
            controller_lane: None,
            move_controllers_with_notes: false,
            velocity_height: size::VELOCITY_LANE,
        }
    }
}

impl Default for UiState {
    /// [`UiState::new`].
    fn default() -> UiState {
        UiState::new()
    }
}

/// Top-level screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Screen {
    /// S09: no project open.
    #[default]
    Start,
    /// A project is open (S01 layout).
    Project,
}

/// Collapsible side panels and the dock (Ctrl 1 / 2 / 3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Panel {
    /// Device and preset browser.
    Browser,
    /// Files and project audio.
    Files,
    /// Inspector.
    Inspector,
    /// Editor and devices dock.
    Dock,
}

/// The content selected on the left sidebar's rail (S2). The inspector is the right sidebar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum SidebarArea {
    Browser,
    Files,
}

impl SidebarArea {
    pub fn panel(self) -> Panel {
        match self {
            Self::Browser => Panel::Browser,
            Self::Files => Panel::Files,
        }
    }
}

impl Panel {
    pub fn sidebar_area(self) -> Option<SidebarArea> {
        match self {
            Self::Browser => Some(SidebarArea::Browser),
            Self::Files => Some(SidebarArea::Files),
            Self::Inspector | Self::Dock => None,
        }
    }
}

/// The one sidebar shown as an overlay on a compact window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Overlay {
    /// The left sidebar with this area, sliding in from the left edge.
    Sidebar(SidebarArea),
    /// The inspector with its level tabs, sliding in from the right edge.
    Inspector,
}

/// User-set panel sizes in one window size class.
#[derive(Debug, Clone, Copy, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct PanelSizes {
    pub sidebar: Option<f32>,
    pub inspector: Option<f32>,
    /// The open dock's height, remembered per tab (owner, 2026-12-17, #593).
    pub dock_tabs: DockHeights,
}

/// User-set heights of the open dock, one per tab: editors and the mixer want height, the device
/// chain only its cards' height.
#[derive(Debug, Clone, Copy, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct DockHeights {
    pub editor: Option<f32>,
    pub devices: Option<f32>,
    pub mixer: Option<f32>,
}

impl DockHeights {
    /// The same height for every tab.
    pub fn all(height: f32) -> Self {
        Self {
            editor: Some(height),
            devices: Some(height),
            mixer: Some(height),
        }
    }

    pub fn get(&self, tab: DockTab) -> Option<f32> {
        match tab {
            DockTab::Editor => self.editor,
            DockTab::Devices => self.devices,
            DockTab::Mixer => self.mixer,
        }
    }

    pub fn get_mut(&mut self, tab: DockTab) -> &mut Option<f32> {
        match tab {
            DockTab::Editor => &mut self.editor,
            DockTab::Devices => &mut self.devices,
            DockTab::Mixer => &mut self.mixer,
        }
    }

    /// Applies `f` to every height that is set.
    pub fn map(self, f: impl Fn(f32) -> Option<f32>) -> Self {
        Self {
            editor: self.editor.and_then(&f),
            devices: self.devices.and_then(&f),
            mixer: self.mixer.and_then(&f),
        }
    }
}

/// Tabs of the dock ("Editor · Geräte · Mixer · +").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum DockTab {
    /// Piano roll or step sequencer for the open clip; titled with the clip name and colour.
    #[default]
    Editor,
    /// Device chain of the selected track.
    Devices,
    /// Mixer.
    Mixer,
}

/// The state of one project window's sidebar, centre and dock.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PanelLayout {
    /// Left sidebar area on windows at least 1200 points wide.
    pub sidebar: Option<SidebarArea>,
    /// Whether the right inspector sidebar is open on windows at least 1200 points wide.
    pub inspector: bool,
    /// Transient overlay on smaller windows.
    pub overlay: Option<Overlay>,
    /// Size overrides in compact, medium and wide windows.
    pub sizes: [PanelSizes; 3],
    pub dock_open: bool,
    pub dock_maximized: bool,
    pub dock_tab: DockTab,
    /// Whether the main centre view shows the mixer.
    pub mixer_view: bool,
    /// Whether the device chain overlays the lower part of the fullscreen mixer.
    pub mixer_overlay: bool,
}

/// The current selection. Track selection is shared by arrangement, mixer and inspector.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Selection {
    /// The master channel is the sole selected object.
    pub master: bool,
    /// Selected tracks.
    pub tracks: BTreeSet<TrackId>,
    /// Anchor of Shift-range selection of tracks.
    pub anchor_track: Option<TrackId>,
    /// Selected clips.
    pub clips: BTreeSet<ClipId>,
    /// Selected notes (of the open clip).
    pub notes: BTreeSet<NoteId>,
    /// Step sequencer cursor.
    pub step: Option<StepCursor>,
    /// Selected devices.
    pub devices: BTreeSet<DeviceId>,
    /// Time range of the selection (span of the selected clips, or a ruler selection); export range
    /// "Auswahl".
    pub time_range: Option<TickRange>,
}

/// Selected row and step in the step sequencer ("STEP n · row").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct StepCursor {
    /// The step clip.
    pub clip: ClipId,
    /// Row.
    pub row: usize,
    /// Step, `None` = row selected only.
    pub step: Option<usize>,
}

/// Arrangement view.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ArrangementView {
    /// Horizontal zoom in design px per bar (prototype `barW`, 24 ..= 160 at 4/4).
    pub px_per_bar: f32,
    /// Track column width of the current window size class.
    pub header_width: f32,
    /// The user's choice for the arrangement's effect buses, when set.
    pub buses_folded: Option<bool>,
    /// Vertical scroll inside the pinned section when its rows exceed the available height.
    pub pinned_scroll_y: f32,
    pub short_window: bool,
    /// Horizontal scroll: tick at the left edge of the timeline.
    pub scroll_tick: f64,
    /// Vertical scroll in design px.
    pub scroll_y: f32,
    /// Vertical zoom factor applied to track heights (Alt + / Alt −), 1.0 = stored heights.
    pub v_zoom: f32,
    /// Snap grid.
    pub grid: Grid,
    /// Snap on (Shift while dragging disables it temporarily).
    pub snap: bool,
    /// A bus made by Strg G or „Send zu neuem Bus“: its header opens in rename mode (taken by the
    /// arrangement when it shows the track). Only set while the arrangement is visible.
    pub rename_request: Option<TrackId>,
    /// Scroll to the lane opened from a parameter control or the chooser.
    pub automation_reveal: Option<(
        komponist_model::automation::AutomationOwner,
        komponist_model::automation::LaneId,
    )>,
}

impl ArrangementView {
    pub fn effect_buses_folded(&self) -> bool {
        self.buses_folded.unwrap_or(self.short_window)
    }
}

/// The editor tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct EditorView {
    /// The open clip; the editor kind follows its content (piano roll for MIDI, step sequencer for
    /// steps). `None` = "Kein Clip".
    pub clip: Option<ClipId>,
}

/// Piano roll tools (1 / 2 / 3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Tool {
    /// "Zeiger": select, move, resize; double-click adds or deletes.
    #[default]
    Pointer,
    /// "Stift": click adds a note of one grid step (the design system's rule; the prototype's
    /// `lastLen` is not followed), drag draws its length.
    Pencil,
    /// "Radierer": click or drag deletes.
    Eraser,
}

/// Piano roll view.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PianoRollView {
    /// Active tool (an empty clip preselects the pencil).
    pub tool: Tool,
    /// Grid ("Raster").
    pub grid: Grid,
    /// Snap on.
    pub snap: bool,
    /// Horizontal zoom in design px per bar.
    pub px_per_bar: f32,
    /// Horizontal scroll: clip-local tick at the left edge.
    pub scroll_tick: f64,
    /// Key height in design px (`size.key`: default 12, 4 ..= 24; Alt + / Alt −).
    pub key_height: f32,
    /// MIDI key at the top edge.
    pub top_key: u8,
    /// Velocity lane visible.
    pub velocity_lane: bool,
    /// Controller shown in the lower lane, or velocity when unset.
    pub controller_lane: Option<komponist_model::ControllerKind>,
    /// Carry controller points lying under selected notes during time moves.
    pub move_controllers_with_notes: bool,
    /// Preferred height of the velocity lane in design px.
    pub velocity_height: f32,
}

/// Lane below the step grid.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum StepLane {
    /// "Vel".
    #[default]
    Velocity,
    /// "Wahrsch.".
    Probability,
    /// "Ratch".
    Ratchet,
}

/// Step sequencer view.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct StepSeqView {
    /// Lane tab.
    pub lane: StepLane,
}

/// Mixer view.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct MixerView {
    /// Horizontal scroll in design px.
    pub scroll_x: f32,
    /// Horizontal scroll inside the pinned effect-bus area if it overflows.
    pub bus_scroll_x: f32,
    /// F2: the strip of this track opens its name field (taken by the mixer when it shows the
    /// strip). Only set while the mixer is visible.
    pub rename_request: Option<TrackId>,
}

/// Device chain view.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DevicesView {
    /// Horizontal scroll in design px.
    pub scroll_x: f32,
    /// Vertical scroll in design px (only while the dock is lower than the chain, WP-82).
    pub scroll_y: f32,
    /// Collapsed devices (28 px wide strip, double-click on the head).
    pub collapsed: BTreeSet<DeviceId>,
    /// The page each device shows (default 0).
    pub pages: BTreeMap<DeviceId, usize>,
    /// A scroll the next frame performs: the mixer jump centres the device, ← → and the chain head
    /// bring it into view.
    pub reveal: Option<(DeviceId, Reveal)>,
    /// Ctrl C: the copied devices (Ctrl V inserts them behind the selected device).
    pub clipboard: Vec<CopiedDevice>,
    /// The parameter touched last (WP-89): the inspector's "Parameter" section.
    pub touched: Option<ParamTouch>,
    /// Parameters touched most recently, for the automation chooser.
    pub automation_recent: Vec<ParamTouch>,
}

/// The text Copy puts on the system clipboard so the desktop delivers Strg V (egui-winit sends
/// `Event::Paste` only while the clipboard holds text). A format marker, not UI text: it does not
/// depend on the UI language. Paste does not read the text: any text that arrives pastes the copied devices
/// (so the German and English markers of earlier versions still work).
pub const DEVICES_CLIPBOARD_MARKER: &str = "komponist-devices/1";

/// A device and the lane contents captured by Copy.
#[derive(Debug, Clone, PartialEq)]
pub struct CopiedDevice {
    pub device: Device,
    pub lanes: Vec<Arc<Lane>>,
}

/// The parameter of a device the user touched last.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParamTouch {
    /// The device.
    pub device: DeviceId,
    /// The parameter's model id.
    pub param: ParamId,
    /// The pointer holds the control and moves it: the status line shows name and value.
    pub dragging: bool,
    /// The gesture of the control that holds it while `dragging`.
    pub gesture: Option<crate::actions::GestureToken>,
}

/// How a requested scroll places a device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reveal {
    /// In the middle of the chain area (mixer insert click).
    Center,
    /// The least scroll that shows it whole (← →, a new device).
    Visible,
}

impl DevicesView {
    /// The page `device` shows.
    pub fn page(&self, device: DeviceId) -> usize {
        self.pages.get(&device).copied().unwrap_or(0)
    }
}

/// Browser filters ("Alle · Instr. · Effekte · Presets") and the separate Files area.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum BrowserSegment {
    /// All.
    #[default]
    All,
    /// Instruments.
    Instruments,
    /// Effects.
    Effects,
    /// Discovered presets.
    Presets,
    /// Files (project takes and exports).
    Files,
}

/// Browser panel.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BrowserView {
    /// Directory shown by the Files tab; empty follows the project folder.
    pub directory: Option<std::path::PathBuf>,
    /// Segment.
    pub segment: BrowserSegment,
    /// Search text (Ctrl F; typing filters at once, Esc clears).
    pub query: String,
    /// Keyboard-highlighted row in the current list (↑ ↓, Enter adds to the selected track).
    pub highlighted: Option<usize>,
    /// Collapsed folder rows by section and label ("Effekte/EQ und Filter",
    /// `views::browser::model::folder_key`); the browser closes all folders when it first shows.
    pub collapsed: BTreeSet<String>,
    /// The favourites (starred rows), mirrored from [`crate::settings::Settings::favorites`];
    /// changed through `SettingsAction::ToggleFavorite`.
    pub favorites: Favorites,
    /// Show only starred entries.
    pub favorites_only: bool,
    /// Files start in auto-preview mode; the toggle opts out for this project window.
    pub manual_file_preview: bool,
}

/// A level in the Inspector's selection hierarchy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum InspectorLevel {
    Project,
    Track,
    Bus,
    Master,
    Clip,
    Notes,
}

/// Inspector navigation for this project window.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct InspectorView {
    /// An explicitly chosen level, kept while the selection has it.
    pub level: Option<InspectorLevel>,
    /// An explicit choice made while the live take is the default subject.
    pub recording_level: Option<InspectorLevel>,
    /// F2: this name opens its field.
    pub rename_request: Option<InspectorRename>,
}

/// What F2 asks the inspector to rename.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InspectorRename {
    /// The clip's name.
    Clip(ClipId),
    /// The track's name.
    Track(TrackId),
}

/// Start screen (S09).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct StartView {
    /// Filter text of the recent list.
    pub filter: String,
    /// Selected row of the filtered recent list (the last project is preselected).
    pub selected: usize,
    /// The selected project, so a late summary can change the displayed index safely.
    pub selected_path: Option<std::path::PathBuf>,
    /// The copy of a selected row of a recovery copy alone (#227): such rows can share a path.
    pub selected_copy: Option<crate::recovery::Id>,
}

impl StartView {
    pub(crate) fn reset_selection(&mut self) {
        self.selected = 0;
        self.selected_path = None;
        self.selected_copy = None;
    }
}

/// Sections of the settings dialog (S07 navigation).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum SettingsSection {
    /// "Audio".
    #[default]
    Audio,
    /// "MIDI".
    Midi,
    /// "Plugins".
    Plugins,
    /// "Darstellung".
    Display,
    /// "Tastatur".
    Keyboard,
}

/// A modal dialog.
#[derive(Debug, Clone, PartialEq)]
pub enum Dialog {
    /// Portable About dialog.
    About,
    /// S07 settings at a section.
    Settings(SettingsSection),
    /// S08 export.
    Export(ExportDialog),
    /// Progress of replacing a MIDI track with audio.
    Flatten,
    /// S06 missing plugins after opening a project.
    MissingPlugins(Vec<MissingPlugin>),
}

/// State of the export dialog.
#[derive(Debug, Clone, PartialEq)]
pub struct ExportDialog {
    /// Settings being edited (prefilled with the last used ones).
    pub settings: ExportSettings,
    /// Progress while rendering, `None` while configuring.
    pub progress: Option<ExportProgress>,
    /// Where the export is: configuring, waiting for devices, rendering.
    pub stage: ExportStage,
}

/// The stage of the export the dialog shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ExportStage {
    /// Configuring ("Exportieren" not pressed yet).
    #[default]
    Settings,
    /// Waiting until every device of the project runs, or "Ohne sie exportieren".
    Devices,
    /// The worker renders the file.
    Rendering,
}

/// Progress of a running export.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ExportProgress {
    /// Rendered fraction `0.0 ..= 1.0`.
    pub fraction: f32,
    /// Peak level so far in dBFS ("Spitzenpegel").
    pub peak_db: f32,
}

/// What a plugin frame window shows (shared with the bridge, which draws the frame on macOS).
pub use komponist_plugin_contract::frame::PluginView;

/// An open plugin frame window (S05).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PluginWindow {
    /// The device.
    pub device: DeviceId,
    /// What it shows.
    pub view: PluginView,
    /// Size of the plugin area below the 28 px header, physical px (from the plugin).
    pub width: u32,
    /// Height of the plugin area, physical px.
    pub height: u32,
    /// "Oben halten": the frame stays above the main window.
    pub keep_on_top: bool,
    /// Where the frame opens (outer position in points), from the last time this plugin's frame
    /// closed.
    pub pos: Option<(i32, i32)>,
}

impl PluginWindow {
    /// A window for `device` showing `view`, with the plugin's remembered "Oben halten" and
    /// position.
    pub fn new(
        device: DeviceId,
        view: PluginView,
        memory: Option<&crate::settings::FrameMemory>,
    ) -> Self {
        PluginWindow {
            device,
            view,
            width: 0,
            height: 0,
            keep_on_top: memory.is_some_and(|m| m.keep_on_top),
            pos: memory.and_then(|m| m.pos),
        }
    }
}

/// Kind of a status bar message.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StatusKind {
    /// Neutral information.
    Info,
    /// Success (green).
    Success,
    /// Problem (amber).
    Problem,
}

/// A message in the status bar.
#[derive(Debug, Clone, PartialEq)]
pub struct StatusMessage {
    pub(crate) id: usize,
    /// Localized UI text.
    pub text: String,
    /// Kind.
    pub kind: StatusKind,
    /// When it appeared.
    pub since: Instant,
    /// Optional action link ("Im Ordner zeigen") with its label.
    pub link: Option<(String, Box<Action>)>,
}

/// Audio source editor view state; positions are source-local timeline ticks.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WaveformView {
    /// Song position under the pointer in the current waveform, for the status bar.
    pub readout: Option<(ClipId, Tick)>,
    /// Fit the opened clip once the editor's available width is known.
    pub fit_clip: bool,
    /// Horizontal points per bar.
    pub px_per_bar: f32,
    /// Source-local leftmost tick.
    pub scroll_tick: f64,
}
impl Default for WaveformView {
    fn default() -> Self {
        Self {
            readout: None,
            fit_clip: true,
            px_per_bar: crate::views::audio_editor::metrics::PPB_DEFAULT,
            scroll_tick: 0.0,
        }
    }
}
