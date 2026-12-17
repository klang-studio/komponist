//! The format-independent face of a hosted plugin (ARCHITECTURE §8.2).
//!
//! CLAP and VST3 both split a plugin instance by thread: main-thread calls (lifecycle, parameters,
//! state, GUI) and audio-thread calls (process). The bridge has the same two threads, so the
//! contract has two halves:
//!
//! - [`HostedPlugin`] stays on the bridge's main thread (not `Send`).
//! - [`HostedProcessor`] is created by [`HostedPlugin::activate`], moves to the bridge's RT thread
//!   (`Send`), and goes back to the main thread for [`HostedPlugin::deactivate`].
//!
//! The halves map directly onto clack-host (`PluginInstance` ↔ `StartedPluginAudioProcessor`) and
//! onto VST3 (`IEditController` + `IComponent` on main, `IAudioProcessor` on audio). An adapter onto
//! truce-rack, whose `Plugin`/`PluginCore` is one `&mut self` object, has to split that object (a
//! shared instance behind a lock the RT half only `try_lock`s, or an upstream change); this is one
//! of the questions of spike WP-15.
//!
//! Per-block data reuses the shared-memory types of `komponist-bridge-protocol` ([`WireEvent`],
//! [`WireTransport`]), so the bridge passes what it read from the rings without conversion and the
//! format layers decode with [`WireEvent::decode`]. Audio is always stereo in and out, plus an
//! optional stereo sidechain in (#6); the format layer adapts mono or multi-channel ports
//! (WP-26/WP-32).

use komponist_bridge_protocol::{GuiSize, NoteName, PluginDescriptor, RenderMode};
use komponist_bridge_protocol::{WireEvent, WireTransport};
use komponist_plugin_contract::params::ParamInfo;
#[cfg(unix)]
use std::os::fd::RawFd;

#[cfg(unix)]
use crate::host::FdEvents;
use crate::host::TimerId;

/// Why a hosting operation failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostingError {
    /// The bundle could not be opened or has no such plugin.
    Load(String),
    /// The plugin refused activation or start of processing.
    Activate(String),
    /// State save or load failed.
    State(String),
    /// GUI creation, attach or resize failed, or the plugin has no embeddable GUI.
    Gui(String),
    /// The call needs an active (or an inactive) plugin.
    WrongState(&'static str),
    /// The plugin or format does not support this.
    Unsupported(&'static str),
    /// The host loop could not register a timer or fd.
    HostLoop(String),
}

impl core::fmt::Display for HostingError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            HostingError::Load(m) => write!(f, "load failed: {m}"),
            HostingError::Activate(m) => write!(f, "activation failed: {m}"),
            HostingError::State(m) => write!(f, "state failed: {m}"),
            HostingError::Gui(m) => write!(f, "GUI failed: {m}"),
            HostingError::WrongState(m) => write!(f, "wrong state: {m}"),
            HostingError::Unsupported(m) => write!(f, "unsupported: {m}"),
            HostingError::HostLoop(m) => write!(f, "host loop: {m}"),
        }
    }
}

impl std::error::Error for HostingError {}

/// Failure to apply a preset, with the condition of the previous plugin state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClapPresetApplyError {
    /// The previous state was left intact or restored.
    StatePreserved(HostingError),
    /// The load failed and the instance may contain partially applied state.
    RollbackFailed {
        error: HostingError,
        rollback: HostingError,
    },
}

impl core::fmt::Display for ClapPresetApplyError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::StatePreserved(error) => error.fmt(f),
            Self::RollbackFailed { error, rollback } => {
                write!(
                    f,
                    "{error}; restoring the previous state failed: {rollback}"
                )
            }
        }
    }
}

impl std::error::Error for ClapPresetApplyError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::StatePreserved(error) | Self::RollbackFailed { error, .. } => Some(error),
        }
    }
}

/// Audio configuration for [`HostedPlugin::activate`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ActivateConfig {
    /// Sample rate in Hz.
    pub sample_rate: f64,
    /// Smallest block the host will send (1).
    pub min_frames: u32,
    /// Largest block the host will send (≤ `komponist_bridge_protocol::shm::MAX_BLOCK`).
    pub max_frames: u32,
}

/// What [`HostedPlugin::gui_open`] reports.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct GuiInfo {
    /// Initial size: physical pixels (X11) or points (Cocoa).
    pub size: GuiSize,
    /// Whether the GUI accepts host resizes.
    pub resizable: bool,
}

/// Whether this build embeds plugin GUIs: on Linux into an X11 child of the app's frame window
/// (WP-50), on macOS into an `NSView` of the bridge's own frame window (#52; CLAP `cocoa`, VST3
/// `kPlatformTypeNSView`), on Windows into a child `HWND` of the bridge's own frame window (port
/// W6; [`GuiParent::Win32`], CLAP `win32`, VST3 `kPlatformTypeHWND`). Where it is false, no plugin
/// reports a GUI, whatever it offers, and `gui_open` fails.
pub const GUI_EMBEDDING: bool = cfg!(any(target_os = "linux", target_os = "macos", windows));

/// Where [`HostedPlugin::gui_open`] attaches the plugin's GUI.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum GuiParent {
    /// Linux: the X11 window `xid` (the app frame's child window), at UI `scale` (egui
    /// `pixels_per_point`; CLAP `set_scale`, VST3 `setContentScaleFactor`).
    X11 {
        /// X11 window id.
        xid: u64,
        /// UI scale factor.
        scale: f64,
    },
    /// macOS: an `NSView*` of the bridge's frame window. Cocoa sizes in points and the backing
    /// scale follows the screen, so no scale is passed: CLAP `set_scale` would make JUCE plugins
    /// double their size in points, and VST3 `setContentScaleFactor` is refused (spike #42 Q1).
    Cocoa(*mut std::ffi::c_void),
    /// Windows: an `HWND` of the bridge's frame window (W6), at UI `scale` (the window's DPI scale;
    /// CLAP `set_scale`, VST3 `setContentScaleFactor`). Win32 sizes are physical pixels, and plugins
    /// there expect the host to pass the scale (unlike Cocoa).
    Win32 {
        /// The parent `HWND`.
        hwnd: *mut std::ffi::c_void,
        /// UI scale factor.
        scale: f64,
    },
}

/// Main-thread half of one loaded plugin instance. Lives on the bridge's main thread from
/// [`crate::load`] until drop (drop = deactivate if needed, destroy, unload).
///
/// All methods run on the bridge main thread. They may allocate and block briefly; they must not
/// wait for the RT thread.
pub trait HostedPlugin {
    /// What was loaded.
    fn descriptor(&self) -> &PluginDescriptor;

    /// Whether the plugin offers a GUI this build embeds: on Linux one that embeds into X11 (CLAP
    /// `gui` with `x11` embedded, VST3 `IPlugView` with `kPlatformTypeX11EmbedWindowID`), on macOS
    /// into Cocoa (CLAP `cocoa` embedded, VST3 `kPlatformTypeNSView`). Always false where
    /// [`GUI_EMBEDDING`] is.
    fn has_gui(&self) -> bool;

    /// Activates for `config` and returns the audio-thread half, not yet processing. Fails if
    /// already active. The plugin's latency may change here ([`HostedPlugin::latency`]).
    fn activate(
        &mut self,
        config: ActivateConfig,
    ) -> Result<Box<dyn HostedProcessor>, HostingError>;

    /// Deactivates, consuming the processor the RT thread handed back (after
    /// [`HostedProcessor::stop_processing`]).
    fn deactivate(&mut self, processor: Box<dyn HostedProcessor>);

    /// Whether the plugin is active (a processor exists).
    fn is_active(&self) -> bool;

    /// Sets realtime or offline processing. Only while inactive (`WrongState` otherwise); applies
    /// from the next activation (CLAP `render.set`, VST3 `ProcessSetup::processMode`).
    fn set_render_mode(&mut self, mode: RenderMode) -> Result<(), HostingError>;

    /// The parameter list (may be long; call on load and after `ParamsChanged`).
    fn params(&self) -> Vec<ParamInfo>;

    /// Current plain value of parameter `id` (main-thread view; CLAP `params.get_value`, VST3
    /// controller).
    fn param_value(&self, id: u32) -> Option<f64>;

    /// The plugin's text for `value` of parameter `id` ("80 Hz").
    fn param_text(&self, id: u32, value: f64) -> Option<String>;

    /// Parse a user-entered value on the plugin's main thread, where the format supports it.
    fn parse_param_text(&self, _id: u32, _text: &str) -> Option<f64> {
        None
    }

    /// A parameter change from the app (generic view). Updates the main-thread side (VST3
    /// controller `setParamNormalized`; nothing for CLAP). The bridge additionally delivers the value
    /// to the audio side: as a `ParamValue` event in the next block while processing, else through
    /// [`HostedPlugin::flush_params`].
    fn set_param(&mut self, id: u32, value: f64);

    /// Only while not processing: hands `input` events (parameter values) to the plugin and collects
    /// the parameter events it emits into `output` (CLAP `params.flush`; VST3 applies them to the
    /// processor and controller directly). Offsets are ignored.
    fn flush_params(&mut self, input: &[WireEvent], output: &mut Vec<WireEvent>);

    /// The plugin state as one blob (CLAP `state.save`; VST3 component + controller states with a
    /// small header, format defined by WP-32).
    fn save_state(&mut self) -> Result<Vec<u8>, HostingError>;

    /// Restores a blob from [`HostedPlugin::save_state`] (possibly from an earlier session).
    fn load_state(&mut self, state: &[u8]) -> Result<(), HostingError>;

    /// Loads a discovered preset and captures it in ordinary project-state format. The error
    /// distinguishes a preserved previous state from an instance whose rollback failed.
    fn apply_clap_preset(
        &mut self,
        preset: &komponist_plugin_contract::clap_presets::PresetLoad,
    ) -> Result<(Vec<u8>, Vec<u8>), ClapPresetApplyError> {
        use komponist_plugin_contract::clap_presets::PresetLoad;
        let before = self
            .save_state()
            .map_err(ClapPresetApplyError::StatePreserved)?;
        let applied = match preset {
            PresetLoad::Discovered(preset) => match self.clap_presets() {
                Some(presets) => presets.load(preset),
                None => Err(HostingError::Unsupported("CLAP preset loading")),
            },
            PresetLoad::UserState(state) => self.load_preset_state(state),
        };
        match applied.and_then(|()| self.save_state()) {
            Ok(after) => Ok((before, after)),
            Err(error) => match self.load_state(&before) {
                Ok(()) => Err(ClapPresetApplyError::StatePreserved(error)),
                Err(rollback) => Err(ClapPresetApplyError::RollbackFailed { error, rollback }),
            },
        }
    }

    /// Captures a user preset. Formats with context-specific state can override the project state.
    fn save_preset_state(&mut self) -> Result<Vec<u8>, HostingError> {
        self.save_state()
    }

    /// Restores a user preset from the format-specific opaque state.
    fn load_preset_state(&mut self, state: &[u8]) -> Result<(), HostingError> {
        self.load_state(state)
    }

    /// Latency in frames at the active sample rate (0 when inactive or unknown).
    fn latency(&self) -> u32;

    /// Note names (CLAP note-name; empty if unsupported).
    fn note_names(&self) -> Vec<NoteName>;

    /// Creates the GUI embedded into `parent` and shows it. A [`GuiParent`] of the other OS fails
    /// with `HostingError::Gui`.
    fn gui_open(&mut self, parent: GuiParent) -> Result<GuiInfo, HostingError>;

    /// Asks the GUI to take `size` (physical pixels on X11 and Win32, points on Cocoa); returns the size it
    /// adopted (it may round to its constraints).
    fn gui_set_size(&mut self, size: GuiSize) -> Result<GuiSize, HostingError>;

    /// The open GUI's scale changed (Win32: the frame moved to a monitor with another DPI, port
    /// W6): CLAP `set_scale`, VST3 `setContentScaleFactor`. Returns whether the plugin took it (a
    /// plugin may follow the window's DPI itself). Not for Cocoa, whose GUIs take no scale. The
    /// default does nothing.
    fn gui_set_scale(&mut self, scale: f64) -> bool {
        let _ = scale;
        false
    }

    /// Hides and destroys the GUI. No-op if closed.
    fn gui_close(&mut self);

    /// The plugin asked for a main-thread callback (`HostNotification::MainThreadCallback`); the
    /// bridge calls this soon after on the main thread (CLAP `on_main_thread`).
    fn on_main_thread(&mut self);

    /// A timer registered through [`crate::HostLoop`] fired (CLAP timer-support, VST3 `ITimerHandler`).
    fn on_timer(&mut self, timer: TimerId);

    /// A file descriptor registered through [`crate::HostLoop`] is ready (CLAP posix-fd-support,
    /// VST3 `IEventHandler`). Unix only.
    #[cfg(unix)]
    fn on_fd(&mut self, fd: RawFd, events: FdEvents);

    /// The VST3 edit controller, for the bridge's controller sync (`None` for other formats).
    fn vst3_controller(&mut self) -> Option<&mut dyn Vst3Controller> {
        None
    }

    /// CLAP `preset-load` (`None` for other formats).
    fn clap_presets(&mut self) -> Option<&mut dyn ClapPresets> {
        None
    }

    /// komponist's own CLAP extensions (`komponist-plugin-contract`), for queries (`None` for other
    /// formats). On a CLAP plugin each method says whether the plugin offers that extension.
    fn komponist(&self) -> Option<&dyn KomponistExtensions> {
        None
    }

    /// [`HostedPlugin::komponist`], for calls that change the plugin.
    fn komponist_mut(&mut self) -> Option<&mut dyn KomponistExtensions> {
        None
    }
}

/// A VST3 plugin's edit controller, kept in step with its processor by the bridge
/// ([`HostedPlugin::vst3_controller`]). Main thread.
pub trait Vst3Controller {
    /// Syncs a value that the audio processor already received to the edit controller.
    fn sync_param(&mut self, id: u32, value: f64);

    /// Whether the controller has edits waiting for an active processor. Check while audio
    /// processing is paused so that no edit can be in transit from the queue to the component.
    fn has_unapplied_edits(&self) -> bool;
}

/// CLAP `preset-load` on the host's side ([`HostedPlugin::clap_presets`]). Main thread.
pub trait ClapPresets {
    /// Loads a preset through the provider's opaque CLAP preset source.
    fn load(
        &mut self,
        preset: &komponist_plugin_contract::clap_presets::ClapPreset,
    ) -> Result<(), HostingError>;

    /// Preset loads and failures the plugin reported on its own since the last call, in order
    /// ([`crate::HostNotification::PresetReported`]). Reports made while the host's own
    /// [`ClapPresets::load`] runs belong to that load and are not returned.
    fn take_reports(&mut self) -> Vec<komponist_plugin_contract::clap_presets::PresetReport>;

    /// Advances when this instance reports a successful load on the CLAP host's main thread.
    fn load_epoch(&self) -> std::sync::Arc<std::sync::atomic::AtomicU64>;
}

/// komponist's own CLAP extensions (`komponist-plugin-contract`) that komponist's devices offer
/// ([`HostedPlugin::komponist`]). Main thread.
pub trait KomponistExtensions {
    /// The immutable native layout descriptor (raw bytes and decoded), read once after plugin
    /// initialization. The bridge checks the parameter bindings again whenever it publishes a
    /// parameter inventory.
    fn native_layout(
        &self,
    ) -> Option<(
        &[u8],
        &komponist_plugin_contract::native_layout::NativeLayout,
    )>;

    /// Immutable inventory of the plugin's named signal streams (empty without the extension).
    fn signal_taps(&self) -> &[komponist_plugin_contract::signal_taps::Descriptor];

    /// Whether the plugin declares file slots.
    fn supports_asset_slots(&self) -> bool;

    /// Current inventory and loading status of the plugin's declared file slots.
    fn asset_slots(&self) -> Option<komponist_plugin_contract::device_assets::Snapshot>;

    /// Binds files to the slots; whether the plugin accepted them.
    fn set_asset_bindings(
        &mut self,
        bindings: &komponist_plugin_contract::device_assets::Bindings,
    ) -> bool;

    /// Whether the plugin offers the pure state transformation for user file edits.
    fn supports_asset_edit_state(&self) -> bool;

    /// The state transformation for a user file edit (rejected without the extension).
    fn prepare_asset_edit_state(
        &self,
        edits: &komponist_plugin_contract::device_assets::edit_state::Edits,
        state: Option<&[u8]>,
    ) -> komponist_plugin_contract::device_assets::edit_state::PreparedChange;

    /// Whether the plugin prepares its assets for offline rendering.
    fn supports_offline_preparation(&self) -> bool;

    /// Starts, polls (`None`) or cancels the offline preparation.
    fn prepare_offline(
        &mut self,
        request: Option<komponist_plugin_contract::device_assets::OfflineRequest>,
    ) -> Option<komponist_plugin_contract::device_assets::OfflineStatus>;

    /// Reads the current waveform markers for an asset slot.
    fn waveform_markers(
        &self,
        slot: u32,
    ) -> Option<komponist_plugin_contract::waveform_markers::Snapshot>;

    /// Sends a revision-checked marker edit.
    fn edit_waveform_markers(
        &mut self,
        slot: u32,
        request: komponist_plugin_contract::waveform_markers::Request,
    ) -> Option<komponist_plugin_contract::waveform_markers::EditStatus>;

    /// Reads the device-data snapshot (#424).
    fn device_data(&self) -> Option<komponist_plugin_contract::device_data::Snapshot>;

    /// Sends a revision-checked device-data edit.
    fn edit_device_data(
        &mut self,
        request: &komponist_plugin_contract::device_data::Request,
    ) -> Option<komponist_plugin_contract::device_data::EditStatus>;

    /// Auditions a source position in an audio asset slot, or releases the active preview.
    fn preview_waveform(&self, slot: u32, time: Option<f64>);

    /// The device's canvases against `drawn`, the revision the host drew last (`None`: the
    /// device draws none).
    fn device_display(
        &self,
        drawn: Option<u64>,
    ) -> Option<komponist_plugin_contract::device_canvas::DisplayPoll>;
}

/// Audio-thread half of an active plugin instance, created by [`HostedPlugin::activate`].
///
/// Methods run on the bridge RT thread and follow the realtime rules (no allocation, locks, IO or
/// blocking), within what the plugin itself does.
pub trait HostedProcessor: Send {
    /// Starts processing (CLAP `start_processing`, VST3 `setProcessing(true)`).
    fn start_processing(&mut self) -> Result<(), HostingError>;

    /// Stops processing; call before handing the processor back for deactivation.
    fn stop_processing(&mut self);

    /// Processes one block.
    fn process(&mut self, block: &mut ProcessBlock<'_>) -> ProcessStatus;

    /// Requests a processor reset. CLAP calls `reset` directly. VST3 toggles processing
    /// if it is running and sends note-offs for held notes in the next block.
    fn reset(&mut self);

    /// The VST3 controller routing, for the bridge's controller sync (`None` for other formats).
    fn vst3_controller(&mut self) -> Option<&mut dyn Vst3ControllerRouting> {
        None
    }

    /// The plugin's named signal streams (komponist's `signal-taps` extension; `None` without it).
    fn signal_taps(&mut self) -> Option<&mut dyn SignalTapReader> {
        None
    }
}

/// How a VST3 processor's parameter output reaches the edit controller
/// ([`HostedProcessor::vst3_controller`]). RT thread: no allocation, locks, IO or blocking.
pub trait Vst3ControllerRouting {
    /// Routes controller updates through the host instead of the plugin's own connection. Call
    /// before processing starts (it allocates).
    fn route_through_host(&mut self);

    /// Last DSP output value per parameter, sorted by ID, when routed through the host. GUI echo
    /// events are separate and still travel through the block's output event list.
    fn updates(&self) -> &[(u32, f64)];
}

/// Reads a plugin's named signal streams ([`HostedProcessor::signal_taps`]). RT thread.
pub trait SignalTapReader {
    /// Requests the selected streams for the next render block.
    fn begin(&mut self, mask: u32);

    /// Reads the requested streams into preallocated block storage.
    fn read(&mut self, mask: u32, out: &mut komponist_plugin_contract::signal_taps::BlockTaps);
}

/// Result of [`HostedProcessor::process`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ProcessStatus {
    /// Output written.
    Continue,
    /// Output written; the plugin is silent until new events arrive (CLAP sleep). The bridge still
    /// calls it every block in v0.1.
    Sleep,
    /// The plugin failed this block; the bridge writes the fallback and reports
    /// `BlockStatus::PluginError`.
    Error,
}

/// One block of audio and events for [`HostedProcessor::process`].
#[derive(Debug)]
pub struct ProcessBlock<'a> {
    /// Frames, 1 ..= the activated `max_frames`.
    pub frames: u32,
    /// Stereo input (effects), `frames` samples each.
    pub input: [&'a [f32]; 2],
    /// The device's sidechain input (#6), `frames` samples each, for the plugin's sidechain port
    /// (a CLAP audio input port besides the main one, a VST3 `kAux` input bus); `None`: the port
    /// gets silence. Ignored by plugins without such a port.
    pub sidechain: Option<[&'a [f32]; 2]>,
    /// Stereo output, `frames` samples each; the plugin writes every frame.
    pub output: [&'a mut [f32]; 2],
    /// Input events sorted by offset (< `frames`).
    pub events_in: &'a [WireEvent],
    /// Sink for the plugin's output events (notes, MIDI, parameter values and gestures).
    pub events_out: EventOut<'a>,
    /// Transport at frame 0.
    pub transport: &'a WireTransport,
    /// Running sample counter (CLAP `steady_time`).
    pub steady_time: u64,
}

/// A fixed-capacity sink for output events; never allocates.
#[derive(Debug)]
pub struct EventOut<'a> {
    slots: &'a mut [WireEvent],
    len: usize,
    dropped: u32,
}

impl<'a> EventOut<'a> {
    /// An empty sink backed by `slots` (capacity = `slots.len()`).
    pub fn new(slots: &'a mut [WireEvent]) -> EventOut<'a> {
        EventOut {
            slots,
            len: 0,
            dropped: 0,
        }
    }

    /// Appends an event; returns `false` (and counts it as dropped) when full.
    pub fn push(&mut self, event: WireEvent) -> bool {
        match self.slots.get_mut(self.len) {
            Some(slot) => {
                *slot = event;
                self.len += 1;
                true
            }
            None => {
                self.dropped += 1;
                false
            }
        }
    }

    /// The events pushed so far.
    pub fn as_slice(&self) -> &[WireEvent] {
        &self.slots[..self.len]
    }

    /// Events dropped because the sink was full.
    pub fn dropped(&self) -> u32 {
        self.dropped
    }
}
