//! The app side of plugin hosting: bridge lifecycle, device status, parameters, state snapshots and
//! GUI message routing (ARCHITECTURE §8.1, §8.4, §8.6).
//!
//! One bridge process per external device. `create_processor` starts it and returns an
//! [`ExternalProcessor`](crate::ExternalProcessor) at once; loading continues in the background
//! (status `Loading`, the processor passes audio through or stays silent meanwhile). The manager
//! watches every bridge's pidfd: a dead bridge turns the device `Crashed` (red edge, the track keeps
//! running); "Neu laden" ([`PluginManager::reload`]) starts a new bridge with the last known state.
//!
//! State snapshots are taken on save ([`PluginManager::snapshot_for_save`]), on GUI close and,
//! debounced, after "state dirty"; they arrive as [`PluginManagerEvent::StateSnapshot`] and the app
//! stores them with `edits::set_device_state` as tracked, coalesced undo steps (`komponist-app`'s
//! `param_undo`).
//!
//! The manager loads the manifest-verified CLAP bundles into the app process.
//!
//! Start order per bridge: memfd, `Load`, `SetState` (if there is a state), `Activate`, so the
//! plugin starts processing with its state. Messages to a bridge go through a writer thread of its
//! own; a bridge busy in a long plugin call (a cold Surge XT loads for seconds) never blocks the UI
//! thread. Watchdog: a `Ping` every second, the `Pong` due within 5 s; paused while the bridge
//! loads or opens its GUI, which may take up to a minute. A bridge that misses it is
//! `Crashed(Unresponsive)` and killed.
//!
//! Thread: UI thread only, non-blocking except where noted.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use komponist_ipc::shm::MAX_BLOCK;
use komponist_ipc::{ControlMsg, GuiSize, GuiTarget, LogLevel, NoteName, RenderMode};
use komponist_model::project::SavedPluginState;
use komponist_model::{Device, DeviceId, DeviceRole, PluginRef, Project, TrackId};
use komponist_plugin_api::clap_presets::{ClapPreset, ClapPresetSource, PresetLoad};
use komponist_plugin_api::device_assets::{
    Bindings, OfflineRequest, OfflineStatus, Snapshot, edit_state,
};
use komponist_plugin_api::device_data;
use komponist_plugin_api::frame::{FrameChord, FrameKeyEvent, FrameRect, HeaderEvent, HeaderModel};
use komponist_plugin_api::params::{ParamInfo, ParamValue};
use komponist_plugin_api::waveform_markers::{self, EditStatus};
use komponist_processor::Processor;
#[cfg(unix)]
use rustix::event::{PollFd, PollFlags, Timespec};

use crate::bridge::{Bridge, Collected, SpawnSetup, StatePurpose, Timing, kill_and_reap};
use crate::bundled_clap::{BundleVerificationError, BundledClap, VerifiedClap};
use crate::captured_edit::{CaptureScope, CapturedEditResult};
use crate::catalog::{
    Catalog, PluginDirs, PluginLocation, SCAN_CACHE_FILE, SCAN_TIMEOUT, ScanCache, ScanReport,
    requires_bundled,
};
use crate::device_assets::{AssetEditPreparation, AssetEditState, DeviceAssets};
use crate::direct_device::DirectDevice;
use crate::scan::{ScanJob, ScanSetup};

/// How long a released bridge may take for `Shutdown` before it is killed.
pub const SHUTDOWN_GRACE: Duration = Duration::from_secs(2);

/// Runtime status of a device (not part of the document).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum DeviceStatus {
    /// Bridge starting or plugin loading ("Lädt"): audio passes through (effect) or is silent
    /// (instrument). Also while a running bridge re-activates for another sample rate (export,
    /// device change; fallback audio meanwhile), and for [`crate::WARM_UP`] after the bridge
    /// reported the plugin active (audio already flows; some plugins, e.g. klopfer, still load
    /// in the background). An export waits for `Ok`.
    Loading,
    /// Running.
    Ok,
    /// The bridge died or the plugin failed ("Abgestürzt", "Neu laden").
    Crashed(FailReason),
    /// The plugin is not installed ("Fehlt", S06): placeholder, state kept.
    Missing,
}

/// Why a device is `Crashed`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum FailReason {
    /// The bridge process exited (`signal` set when killed, e.g. SIGSEGV = 11).
    Exited {
        /// Exit code, if it exited normally.
        code: Option<i32>,
        /// Terminating signal, if killed.
        signal: Option<i32>,
    },
    /// Load or activation failed, or the bridge could not start; the message. (A stored state
    /// that fails to load does not fail the device: see [`PluginManager::state_warning`].)
    LoadFailed(String),
    /// The bridge stopped answering control messages within the timeout.
    Unresponsive,
}

/// State blobs captured from running plugin bridges.
pub type DeviceSnapshots = Vec<(DeviceId, SavedPluginState)>;

/// The outcome of collecting current external plug-in states for a project save.
#[derive(Debug, Default, PartialEq)]
pub struct SaveSnapshots {
    /// Fresh states that can be used even when another bridge did not answer.
    pub captured: DeviceSnapshots,
    /// Expected snapshots that were unavailable. The file can retain the document's state.
    pub unavailable: Vec<DeviceId>,
    /// Known persistent edits with no valid snapshot. These must block the save.
    pub blocked: Vec<DeviceId>,
}

/// Something the app has to react to, returned by [`PluginManager::poll`].
#[derive(Debug, Clone, PartialEq)]
pub enum PluginManagerEvent {
    /// A device's status changed (redraw cards, headers, insert slots).
    StatusChanged {
        /// The device.
        device: DeviceId,
        /// New status.
        status: DeviceStatus,
    },
    /// A bridge's realtime scheduling or audio work-interval outcome changed.
    RtPriorityChanged {
        device: DeviceId,
        granted: bool,
        priority: u32,
        detail: String,
        work_interval_error: Option<i32>,
    },
    /// The plugin refused a restore of document state.
    StateRestoreFailed {
        device: DeviceId,
        message: String,
        /// The host kept the stored state and suppressed snapshots until the next edit.
        retained: bool,
    },
    /// A fresh instance's state before it begins processing or reporting preset loads.
    StartupState {
        device: DeviceId,
        state: SavedPluginState,
    },
    /// A fresh state blob; store it in the document (untracked).
    StateSnapshot {
        /// The device.
        device: DeviceId,
        /// The state.
        state: SavedPluginState,
    },
    /// The outcome of one accepted waveform marker edit request.
    WaveformMarkersEdited {
        device: DeviceId,
        slot: u32,
        result: CapturedEditResult,
    },
    /// The outcome of one accepted device-data edit request (#424). An applied edit is one undo
    /// step with both captured states.
    DeviceDataEdited {
        device: DeviceId,
        result: CapturedEditResult,
    },
    /// A bridge completed a detached state preparation for one user file edit.
    AssetEditPrepared {
        device: DeviceId,
        request: u64,
        result: Result<Option<SavedPluginState>, edit_state::Rejected>,
    },
    /// A preset the host requested has been applied and captured in project state format.
    ClapPresetLoaded {
        device: DeviceId,
        /// The discovered preset that was loaded; `None` for user preset state.
        source: Option<ClapPresetSource>,
        previous_state: Arc<[u8]>,
        state: Arc<[u8]>,
    },
    /// The plugin loaded a preset on its own and reported it through CLAP preset-load. Its
    /// new state follows as a [`PluginManagerEvent::StateSnapshot`].
    ClapPresetReported {
        device: DeviceId,
        source: ClapPresetSource,
        /// Reported while the host activated the instance: the preset it starts in, not a
        /// change.
        startup: bool,
    },
    /// Opaque user preset data from the active CLAP instance.
    ClapPresetCaptured {
        device: DeviceId,
        result: Result<Vec<u8>, String>,
    },
    /// The active plugin could not apply or capture the preset.
    ClapPresetFailed { device: DeviceId, message: String },
    /// A plugin has applied a requested state restore to its processor.
    StateApplied {
        /// The restored device.
        device: DeviceId,
    },
    /// The parameter list changed (rebuild the generic view).
    ParamsChanged {
        /// The device.
        device: DeviceId,
    },
    /// Parameter values changed (plugin GUI edits); new values are in
    /// [`PluginManager::param_value`].
    ParamValuesChanged {
        /// The device.
        device: DeviceId,
    },
    /// The result of converting a user-entered parameter value.
    ParamTextParsed {
        device: DeviceId,
        request: u64,
        id: u32,
        value: Option<f64>,
    },

    /// The latency changed: recompile the program (delay compensation).
    LatencyChanged {
        /// The device.
        device: DeviceId,
        /// Frames.
        latency: u32,
    },
    /// The note names changed (step rows may follow them).
    NoteNamesChanged {
        /// The device.
        device: DeviceId,
    },
    /// The plugin GUI asks for a size: resize the frame window, then call
    /// [`PluginManager::set_gui_size`].
    GuiSizeRequest {
        /// The device.
        device: DeviceId,
        /// Requested size in physical pixels.
        size: GuiSize,
    },
    /// The plugin GUI opened inside the frame.
    GuiOpened {
        /// The device.
        device: DeviceId,
        /// Initial size in physical pixels.
        size: GuiSize,
        /// Whether the frame may resize it.
        resizable: bool,
    },
    /// The plugin GUI closed (by the plugin or after `close_gui`): close the frame window.
    GuiClosed {
        /// The device.
        device: DeviceId,
        /// Where the bridge's own frame was (macOS); `None` on Linux.
        rect: Option<FrameRect>,
    },
    /// The user clicked in the header of the bridge's own frame (macOS, #52).
    FrameHeaderAction {
        /// The device.
        device: DeviceId,
        /// What the user did.
        event: HeaderEvent,
    },
    /// The bridge's own frame took a key from the focused plugin for komponist (macOS).
    FrameShortcut {
        /// The device.
        device: DeviceId,
        /// The chord.
        chord: FrameChord,
    },
    /// A key event while the header of the bridge's own frame has the focus (macOS).
    FrameKey {
        /// The device.
        device: DeviceId,
        /// The key event.
        key: FrameKeyEvent,
    },
    /// The bridge's own frame moved or changed its size (macOS).
    FrameMoved {
        /// The device.
        device: DeviceId,
        /// Where it is now.
        rect: FrameRect,
    },
    /// The close button of the bridge's own frame (macOS): close it like ×.
    FrameCloseRequested {
        /// The device.
        device: DeviceId,
    },
    /// The window number of the bridge's own frame (macOS), for ordering frames.
    FrameWindow {
        /// The device.
        device: DeviceId,
        /// Window server id.
        number: i64,
    },
    /// A background scan finished; the catalog is updated.
    ScanFinished(ScanReport),
    /// The installed bundle inventory is missing or incomplete.
    BundledDevicesUnavailable,
    /// A log line from a bridge or plugin.
    Log {
        /// The device, if the line came from a bridge.
        device: Option<DeviceId>,
        /// Severity.
        level: LogLevel,
        /// Text.
        message: String,
    },
}

/// A device whose plugin is not installed (S06 dialog: "Spur Arp · Instrument", plugin id).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct MissingPlugin {
    /// The track, `None` for the master chain.
    pub track: Option<TrackId>,
    /// The device.
    pub device: DeviceId,
    /// Instrument or effect.
    pub role: DeviceRole,
    /// Position in the chain (0 = instrument; "Effekt 4" = index 4).
    pub index: usize,
    /// What is missing (name, format, id).
    pub plugin: PluginRef,
}

/// Why a plugin manager call failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PluginError {
    /// The plugin is not in the catalog (device status becomes `Missing`). Boxed to keep the error
    /// small (clippy `result_large_err`).
    NotInstalled(Box<PluginRef>),
    /// The plugin is built in and runs in process; the app creates its processor.
    /// No bridge for this device.
    UnknownDevice(DeviceId),
    /// The bridge process could not be started.
    Spawn(String),
    /// Shared memory or control socket failure.
    Ipc(String),
    /// The plugin has no GUI.
    NoGui,
}

impl core::fmt::Display for PluginError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            PluginError::NotInstalled(p) => write!(f, "plugin {} ({}) not installed", p.name, p.id),
            PluginError::UnknownDevice(d) => write!(f, "no bridge for device {}", d.0),
            PluginError::Spawn(m) => write!(f, "bridge start failed: {m}"),
            PluginError::Ipc(m) => write!(f, "bridge communication failed: {m}"),
            PluginError::NoGui => write!(f, "plugin has no GUI"),
        }
    }
}

impl std::error::Error for PluginError {}

/// First argument that makes the `komponist` executable run as a plugin bridge (WP-94).
pub const BRIDGE_FLAG: &str = "--bridge";

/// Fixed setup of the plugin manager.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PluginManagerConfig {
    /// The bridge launcher: this executable runs the bridge (the app's own executable by default,
    /// or the `komponist-bridge` binary) …
    pub bridge_exe: PathBuf,
    /// … with these leading arguments (`--bridge` for the app's executable). The bridge's own
    /// arguments (`--instance …`, `--scan <bundle>`) follow.
    pub bridge_args: Vec<OsString>,
    /// Path of the scan cache (`~/.cache/komponist/plugins.json`, on macOS
    /// `~/Library/Caches/komponist/plugins.json`).
    pub cache_file: PathBuf,
    /// Scan processes running at once.
    pub parallel_scans: usize,
}

impl PluginManagerConfig {
    /// The default setup of the app: the bridge is the running executable itself with `--bridge`
    /// (WP-94: nothing next to it can be missing or stale), the scan cache in `cache_dir` (the
    /// app's cache folder, which it resolves per OS), and half the CPU cores (1 ..= 8) for scans.
    /// When the running executable cannot be determined, `bridge_exe` is empty and every start of
    /// a bridge fails with a clear [`PluginError::Spawn`].
    pub fn defaults(cache_dir: &Path) -> PluginManagerConfig {
        let exe = std::env::current_exe().unwrap_or_default();
        let cores = std::thread::available_parallelism().map_or(2, |n| n.get());
        PluginManagerConfig {
            bridge_exe: exe,
            bridge_args: vec![OsString::from(BRIDGE_FLAG)],
            cache_file: cache_dir.join(SCAN_CACHE_FILE),
            parallel_scans: (cores / 2).clamp(1, 8),
        }
    }
}

/// How a processor is prepared.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ProcessorSetup {
    /// The engine's sample rate in Hz.
    pub sample_rate: f32,
    /// The engine's `max_block`.
    pub max_block: usize,
}

/// Owner of all bridges and the catalog. UI thread.
///
/// Dropping the manager kills every bridge (SIGKILL, then one short wait for all of them) and
/// cancels a running scan; [`PluginManager::shutdown`] is the graceful way. Bridges also end with
/// the app process when it dies without either (#218, `komponist_ipc::spawn_tied`).
#[derive(Debug)]
pub struct PluginManager {
    config: PluginManagerConfig,
    catalog: Catalog,
    cache: ScanCache,
    scan: Option<ScanJob>,
    last_scan: Option<ScanReport>,
    /// One bridge per external device.
    bridges: BTreeMap<DeviceId, Bridge>,
    next_param_edit: NonZeroU32,
    private_clap_dir: Option<PathBuf>,
    bundled_clap: Option<Arc<BundledClap>>,
    project_dir: Option<PathBuf>,
    /// CLAP IDs of running instances that were loaded from the manifest-verified package.
    verified_bundles: BTreeMap<DeviceId, String>,
    direct: BTreeMap<DeviceId, DirectDevice>,
    retiring_direct: Vec<DirectDevice>,
    /// Status of devices without a bridge: `Missing`, or `Crashed` when the bridge could not start.
    statuses: BTreeMap<DeviceId, DeviceStatus>,
    /// Released or replaced bridges, until their process is gone.
    retiring: Vec<Bridge>,
    /// Events that happened outside `poll` (returned by the next `poll`).
    pending: Vec<PluginManagerEvent>,
    render_mode: RenderMode,
    timing: Timing,
}

impl Drop for PluginManager {
    /// Kills every bridge with one short wait for all of them (#218: never one wait per bridge).
    fn drop(&mut self) {
        kill_and_reap(self.bridges.values_mut().chain(&mut self.retiring));
    }
}

impl PluginManager {
    /// Opens the installed bundled inventory and the cached external plugin catalog.
    pub fn new(config: PluginManagerConfig) -> PluginManager {
        Self::with_catalog(config, true)
    }

    /// An isolated test manager using its scan cache without the installed bundle inventory.
    #[doc(hidden)]
    pub fn without_bundled_clap(config: PluginManagerConfig) -> Self {
        Self::with_catalog(config, false)
    }

    /// Scan an authenticated inventory shared by the headless fixtures.
    #[doc(hidden)]
    pub fn for_test_inventory(config: PluginManagerConfig, bundled_clap: Arc<BundledClap>) -> Self {
        let mut manager = Self::from_inventory(
            config,
            true,
            Some(bundled_clap.directory().to_owned()),
            Some(bundled_clap),
            Vec::new(),
        );
        let ready = manager.bundled_clap.as_ref().is_some_and(|bundled| {
            bundled.bundle_entries().all(|(path, id)| {
                manager
                    .cache
                    .lookup(path, crate::scan::bundle_mtime(path))
                    .is_some_and(|entry| {
                        entry.preset_discovery_complete
                            && entry.descriptors.iter().any(|descriptor| {
                                descriptor.format == komponist_ipc::PluginFormat::Clap
                                    && descriptor.bundle == path
                                    && descriptor.id == id
                            })
                    })
            })
        });
        if !ready {
            manager.start_bundled_scan();
        }
        manager
    }

    fn with_catalog(config: PluginManagerConfig, enable_bundles: bool) -> PluginManager {
        let mut pending = Vec::new();
        let mut report = |error: BundleVerificationError| {
            pending.push(PluginManagerEvent::Log {
                device: None,
                level: LogLevel::Warning,
                message: error.to_string(),
            })
        };
        let private_clap_dir = BundledClap::installed_directory().unwrap_or_else(|error| {
            report(error);
            None
        });
        let bundled_clap = if enable_bundles {
            config.cache_file.parent().and_then(|path| {
                BundledClap::discover(path).unwrap_or_else(|error| {
                    report(error);
                    None
                })
            })
        } else {
            None
        };
        Self::from_inventory(
            config,
            enable_bundles,
            private_clap_dir,
            bundled_clap.map(Arc::new),
            pending,
        )
    }

    fn from_inventory(
        config: PluginManagerConfig,
        bundles_expected: bool,
        private_clap_dir: Option<PathBuf>,
        bundled_clap: Option<Arc<BundledClap>>,
        mut pending: Vec<PluginManagerEvent>,
    ) -> PluginManager {
        if bundles_expected
            && bundled_clap.as_ref().is_none_or(|inventory| {
                inventory
                    .bundle_entries()
                    .any(|(path, _)| !inventory.has_required_files(path))
            })
        {
            pending.push(PluginManagerEvent::BundledDevicesUnavailable);
        }
        let cache = ScanCache::load(&config.cache_file);
        let mut manager = PluginManager {
            config,
            catalog: Catalog::default(),
            cache,
            scan: None,
            last_scan: None,
            bridges: BTreeMap::new(),
            next_param_edit: NonZeroU32::MIN,
            private_clap_dir,
            bundled_clap,
            project_dir: None,
            verified_bundles: BTreeMap::new(),
            direct: BTreeMap::new(),
            retiring_direct: Vec::new(),
            statuses: BTreeMap::new(),
            retiring: Vec::new(),
            pending,
            render_mode: RenderMode::Realtime,
            timing: Timing::default(),
        };
        manager.refresh_catalog();
        manager
    }

    fn refresh_catalog(&mut self) {
        let mut descriptors = self.cache.descriptors();
        let available_bundles: BTreeSet<_> = self
            .bundled_clap
            .iter()
            .flat_map(|inventory| {
                inventory
                    .bundle_entries()
                    .filter(|(path, _)| inventory.has_required_files(path))
            })
            .collect();
        let shipped = |descriptor: &komponist_ipc::PluginDescriptor| {
            descriptor.format == komponist_ipc::PluginFormat::Clap
                && available_bundles
                    .contains(&(descriptor.bundle.as_path(), descriptor.id.as_str()))
        };
        descriptors.retain(|descriptor| {
            descriptor.bundle.exists()
                && (!self
                    .private_clap_dir
                    .as_ref()
                    .is_some_and(|path| descriptor.bundle.starts_with(path))
                    || shipped(descriptor))
        });
        for descriptor in &mut descriptors {
            if shipped(descriptor)
                && descriptor.kind == komponist_ipc::PluginKind::Other
                && descriptor
                    .features
                    .iter()
                    .any(|feature| feature == "note-effect")
            {
                descriptor.kind = komponist_ipc::PluginKind::MidiEffect;
            }
        }
        // Verification still runs at load time; scanner metadata grants no trust.
        self.catalog
            .set_scanned_with_bundled(&descriptors, shipped, |descriptor| {
                self.cache.clap_presets_for(descriptor)
            });
    }

    /// A processor removed from the engine must be handed back to its main-thread CLAP session.
    pub fn has_retiring_direct(&self) -> bool {
        !self.retiring_direct.is_empty()
    }

    /// Prepare default or factory-preset state from a verified installed CLAP without a scan.
    pub fn prepare_bundled_device(
        &self,
        plugin_id: &str,
        preset: Option<&str>,
        edits: &[(&str, f64)],
        targets: &[&str],
    ) -> Result<crate::bundled_initial_state::InitialDevice, String> {
        let inventory = self.bundled_clap.as_ref().ok_or_else(|| {
            "the demo requires the packaged CLAP inventory; run scripts/run.sh --demo".to_owned()
        })?;
        crate::bundled_initial_state::prepare(inventory, plugin_id, preset, edits, targets, None)
            .map_err(|error| format!("{plugin_id}: {error}"))
    }

    /// [`Self::prepare_bundled_device`] with an authored file and its waveform markers.
    pub fn prepare_bundled_device_with_markers(
        &self,
        plugin_id: &str,
        edits: &[(&str, f64)],
        markers: crate::bundled_initial_state::InitialMarkers<'_>,
    ) -> Result<crate::bundled_initial_state::InitialDevice, String> {
        let inventory = self.bundled_clap.as_ref().ok_or_else(|| {
            "the demo requires the packaged CLAP inventory; run scripts/run.sh --demo".to_owned()
        })?;
        crate::bundled_initial_state::prepare(inventory, plugin_id, None, edits, &[], Some(markers))
            .map_err(|error| format!("{plugin_id}: {error}"))
    }

    /// The catalog.
    pub fn catalog(&self) -> &Catalog {
        &self.catalog
    }

    /// Starts a background scan of `dirs` (bundles unchanged since the cache are not rescanned);
    /// ends with [`PluginManagerEvent::ScanFinished`]. A running scan is restarted.
    pub fn start_scan(&mut self, dirs: &PluginDirs) {
        self.start_scan_in(dirs, None);
    }

    /// Discovers the installed bundle inventory while keeping the external scan cache intact.
    pub fn start_bundled_scan(&mut self) {
        if let Some(bundled) = &self.bundled_clap {
            let root = bundled.directory().to_owned();
            self.start_scan_in(
                &PluginDirs {
                    clap: Vec::new(),
                    vst3: Vec::new(),
                },
                Some(root),
            );
        }
    }

    fn start_scan_in(&mut self, dirs: &PluginDirs, bundled_only: Option<PathBuf>) {
        // Dropping a running job cancels it and kills its scan processes.
        self.scan = None;
        let mut dirs = dirs.clone();
        if let Some(bundled) = &self.bundled_clap {
            dirs.clap.retain(|path| path != bundled.directory());
            dirs.clap.insert(0, bundled.directory().to_owned());
        } else if let Some(private) = &self.private_clap_dir {
            dirs.clap.retain(|path| path != private);
        }
        self.scan = Some(ScanJob::start(ScanSetup {
            bridge_exe: self.config.bridge_exe.clone(),
            bridge_args: self.config.bridge_args.clone(),
            dirs,
            cache: self.cache.clone(),
            cache_file: self.config.cache_file.clone(),
            bundled_only,
            parallel: self.config.parallel_scans,
            timeout: SCAN_TIMEOUT,
        }));
    }

    /// Whether a scan runs.
    pub fn is_scanning(&self) -> bool {
        self.scan.is_some()
    }

    /// Whether the first scan is still cataloging an installed packaged plugin.
    pub fn awaiting_packaged_plugin(&self, id: &str) -> bool {
        self.last_scan.is_none()
            && self.is_scanning()
            && self.catalog.packaged(id).is_none()
            && self.bundled_clap.as_ref().is_some_and(|inventory| {
                inventory
                    .bundle_entries()
                    .any(|(path, listed_id)| listed_id == id && inventory.has_required_files(path))
            })
    }

    /// The last finished scan.
    pub fn last_scan(&self) -> Option<&ScanReport> {
        self.last_scan.as_ref()
    }

    /// A failed probe cannot confirm that an already-running instance's bundle was removed.
    pub fn device_probe_failed(&self, device: DeviceId) -> bool {
        self.last_scan.as_ref().is_some_and(|scan| {
            scan.skipped.iter().any(|skip| {
                let bundle = &skip.path;
                (self
                    .bridges
                    .get(&device)
                    .is_some_and(|bridge| bridge.is_running_from(bundle))
                    || self
                        .direct
                        .get(&device)
                        .is_some_and(|direct| direct.is_running_from(bundle)))
                    && !matches!(bundle.try_exists(), Ok(false))
            })
        })
    }

    /// Devices of `project` with neither a catalog entry nor a live instance (S06 dialog).
    pub fn missing_plugins(&self, project: &Project) -> Vec<MissingPlugin> {
        let chains = project
            .tracks
            .iter()
            .map(|t| (Some(t.id), &t.channel.devices))
            .chain(std::iter::once((None, &project.master.devices)));
        let mut missing = Vec::new();
        for (track, devices) in chains {
            for (index, device) in devices.iter().enumerate() {
                if self.catalog.resolve(&device.plugin).is_none()
                    && !((self.bridges.contains_key(&device.id)
                        || self.direct.contains_key(&device.id))
                        && matches!(
                            self.status(device.id),
                            DeviceStatus::Ok | DeviceStatus::Loading
                        ))
                {
                    missing.push(MissingPlugin {
                        track,
                        device: device.id,
                        role: device.role,
                        index,
                        plugin: device.plugin.clone(),
                    });
                }
            }
        }
        missing
    }

    /// Starts a bridge for `device` and returns its processor (already activated for `setup`) for
    /// `Command::InsertProcessor`. Loading continues in the background with the device's stored
    /// state; status `Loading` until the bridge is active. Errors: `NotInstalled` (status `Missing`),
    /// `Spawn` / `Ipc` if the device could not start.
    pub fn create_processor(
        &mut self,
        device: &Device,
        setup: ProcessorSetup,
    ) -> Result<Box<dyn Processor>, PluginError> {
        self.start(device, setup, device.saved_state())
    }

    /// "Neu laden": kills the old bridge if still alive and starts a new one with the last known
    /// state (the latest snapshot, else `device.state`). The returned processor replaces the old one
    /// in the same slot (`InsertProcessor`).
    pub fn reload(
        &mut self,
        device: &Device,
        setup: ProcessorSetup,
    ) -> Result<Box<dyn Processor>, PluginError> {
        let state = self
            .bridges
            .get(&device.id)
            .and_then(|b| b.last_state.clone())
            .or_else(|| {
                self.direct
                    .get(&device.id)
                    .and_then(DirectDevice::state_for_reload)
            })
            .or_else(|| device.saved_state());
        if self.bridges.contains_key(&device.id) {
            // A bridge reload retires the old process even if start rejects the setup.
            self.retire(device.id, false);
        }
        self.start(device, setup, state)
    }

    /// Resolves `device`, starts its bridge with `state` and records the status.
    fn start(
        &mut self,
        device: &Device,
        setup: ProcessorSetup,
        state: Option<SavedPluginState>,
    ) -> Result<Box<dyn Processor>, PluginError> {
        let Some(entry) = self.catalog.resolve(&device.plugin) else {
            self.retire(device.id, false);
            self.set_status(device.id, DeviceStatus::Missing);
            return Err(PluginError::NotInstalled(Box::new(device.plugin.clone())));
        };
        let PluginLocation::Bundle {
            format,
            path,
            plugin_id,
        } = &entry.location;
        let (format, bundle, plugin_id) = (*format, path.clone(), plugin_id.clone());
        let sidechain = entry.sidechain;
        if !(setup.sample_rate.is_finite() && setup.sample_rate > 0.0)
            || !(1..=MAX_BLOCK).contains(&setup.max_block)
        {
            return Err(PluginError::Ipc(format!(
                "invalid processor setup {setup:?}"
            )));
        }
        // A project device has one instance. A local instance keeps its control half alive until
        // the engine returns the audio half; external bridge retirement remains asynchronous.
        self.retire(device.id, false);
        if self.requires_bundle_verification(&device.plugin, &bundle) {
            let verified = self.verify_catalog_bundle(&bundle, &plugin_id);
            let proof = match verified {
                Ok(proof) => proof,
                Err(error) => {
                    self.set_status(
                        device.id,
                        DeviceStatus::Crashed(FailReason::LoadFailed(error.to_string())),
                    );
                    return Err(error);
                }
            };
            let verified_id = proof.plugin_id().to_owned();
            return match DirectDevice::start(
                proof,
                device.role,
                setup,
                state,
                self.timing.snapshot_debounce,
            ) {
                Ok((mut instance, processor, baseline)) => {
                    self.statuses.remove(&device.id);
                    instance.report_warning(device.id, &mut self.pending);
                    DirectDevice::report_metadata(device.id, &mut self.pending);
                    if let Some(state) = baseline {
                        self.pending.push(PluginManagerEvent::StartupState {
                            device: device.id,
                            state,
                        });
                    }
                    self.pending.push(PluginManagerEvent::StatusChanged {
                        device: device.id,
                        status: DeviceStatus::Ok,
                    });
                    instance.set_render_mode(device.id, self.render_mode, &mut self.pending);
                    self.direct.insert(device.id, instance);
                    self.sync_asset_links(device.id, &BTreeMap::new(), &device.asset_links);
                    self.verified_bundles.insert(device.id, verified_id);
                    Ok(Box::new(processor))
                }
                Err(error) => {
                    let error = PluginError::Ipc(error.to_string());
                    self.set_status(
                        device.id,
                        DeviceStatus::Crashed(FailReason::LoadFailed(error.to_string())),
                    );
                    Err(error)
                }
            };
        }
        let started = Bridge::spawn(SpawnSetup {
            exe: &self.config.bridge_exe,
            args: &self.config.bridge_args,
            device: device.id,
            role: device.role,
            format,
            bundle: bundle.as_path(),
            catalog_bundle: &bundle,
            plugin_id: &plugin_id,
            state,
            setup,
            timing: self.timing,
            sidechain,
        });
        match started {
            Ok(started) => {
                if self.render_mode != RenderMode::Realtime {
                    started
                        .bridge
                        .send(ControlMsg::SetRenderMode(self.render_mode));
                }
                self.statuses.remove(&device.id);
                self.bridges.insert(device.id, started.bridge);
                self.sync_asset_links(device.id, &BTreeMap::new(), &device.asset_links);
                self.pending.push(PluginManagerEvent::StatusChanged {
                    device: device.id,
                    status: DeviceStatus::Loading,
                });
                Ok(Box::new(started.processor))
            }
            Err(error) => {
                self.set_status(
                    device.id,
                    DeviceStatus::Crashed(FailReason::LoadFailed(error.to_string())),
                );
                Err(error)
            }
        }
    }

    /// Records the status of a device without bridge and reports a change.
    fn set_status(&mut self, device: DeviceId, status: DeviceStatus) {
        if self.statuses.get(&device) != Some(&status) {
            self.statuses.insert(device, status.clone());
            self.pending
                .push(PluginManagerEvent::StatusChanged { device, status });
        }
    }

    fn discard_queued_snapshots(&mut self, device: DeviceId) {
        // Reload and Undo can replace the plugin while keeping its DeviceId. A blocked save
        // can leave queued state from the retiring instance under that same ID.
        self.pending.retain(|event| {
            !matches!(event,
                PluginManagerEvent::StateSnapshot { device: old, .. }
                    | PluginManagerEvent::StartupState { device: old, .. }
                    | PluginManagerEvent::WaveformMarkersEdited { device: old, .. }
                    | PluginManagerEvent::DeviceDataEdited { device: old, .. }
                | PluginManagerEvent::ClapPresetLoaded { device: old, .. }
                | PluginManagerEvent::ClapPresetReported { device: old, .. }
                | PluginManagerEvent::ClapPresetFailed { device: old, .. }
                | PluginManagerEvent::ClapPresetCaptured { device: old, .. }
                | PluginManagerEvent::AssetEditPrepared { device: old, .. }
                if *old == device
            )
        });
    }

    /// Takes the bridge of `device` out: `Shutdown` with a grace period if `graceful`, else
    /// SIGKILL. Its process is reaped by later polls.
    fn retire(&mut self, device: DeviceId, graceful: bool) {
        let capture_interrupted = self
            .direct
            .get(&device)
            .is_some_and(DirectDevice::is_capturing_clap_preset)
            || self
                .bridges
                .get(&device)
                .is_some_and(Bridge::is_capturing_clap_preset)
            || self.pending.iter().any(|event| {
                matches!(event,
                PluginManagerEvent::ClapPresetCaptured { device: id, .. } if *id == device)
            });
        let asset_edit = self
            .bridges
            .get_mut(&device)
            .and_then(Bridge::cancel_asset_edit);
        self.discard_queued_snapshots(device);
        if let Some(request) = asset_edit {
            self.pending.push(PluginManagerEvent::AssetEditPrepared {
                device,
                request,
                result: Err(edit_state::Rejected),
            });
        }
        if capture_interrupted {
            self.pending.push(PluginManagerEvent::ClapPresetCaptured {
                device,
                result: Err(
                    "the plugin instance was replaced or removed during preset capture".into(),
                ),
            });
        }
        self.verified_bundles.remove(&device);
        if let Some(mut direct) = self.direct.remove(&device) {
            let _ = direct.invalidate_waveform_markers();
            self.retiring_direct.push(direct);
        }
        if let Some(mut bridge) = self.bridges.remove(&device) {
            if graceful {
                bridge.stop(SHUTDOWN_GRACE);
            } else {
                bridge.kill();
            }
            self.retiring.push(bridge);
        }
    }

    /// The device left the project: shuts its bridge down (after the engine removed the processor;
    /// the processor tolerates a dead bridge either way).
    pub fn release(&mut self, device: DeviceId) {
        self.retire(device, true);
        self.statuses.remove(&device);
    }

    /// The CLAP ID of an active instance loaded from the manifest-verified package. Project
    /// references and ordinary scanned plug-ins cannot set this identity.
    pub fn verified_bundle(&self, device: DeviceId) -> Option<&str> {
        let id = self.verified_bundles.get(&device)?;
        (self.status(device) == DeviceStatus::Ok).then_some(id.as_str())
    }

    /// Status of a device; defaults to `Ok` before it has a managed instance.
    pub fn status(&self, device: DeviceId) -> DeviceStatus {
        if let Some(direct) = self.direct.get(&device) {
            return direct.status.clone();
        }
        match self.bridges.get(&device) {
            Some(bridge) => bridge.status(),
            None => self
                .statuses
                .get(&device)
                .cloned()
                .unwrap_or(DeviceStatus::Ok),
        }
    }

    /// Call every UI frame: reads control messages and plugin output events, checks pidfds and scan
    /// workers, and returns what happened. Never blocks.
    pub fn poll(&mut self) -> Vec<PluginManagerEvent> {
        let mut events = std::mem::take(&mut self.pending);
        for (&id, direct) in &mut self.direct {
            direct.poll(id, &mut events);
            direct.poll_assets(id, &mut events);
            direct.poll_display();
            direct.poll_waveform_markers();
            direct.poll_device_data();
        }
        self.retiring_direct.retain_mut(|direct| !direct.retired());
        let mut collected = Vec::new();
        for (&device, bridge) in &mut self.bridges {
            bridge.poll(&mut events, &mut collected);
            bridge.poll_assets();
            bridge.poll_display();
            bridge.poll_waveform_markers();
            bridge.poll_device_data();
            // Answers to a `snapshot_states` that gave up waiting still belong in the document.
            for (_, state) in collected.drain(..) {
                events.push(PluginManagerEvent::StateSnapshot { device, state });
            }
        }
        let mut ignored = Vec::new();
        for bridge in &mut self.retiring {
            bridge.poll(&mut ignored, &mut collected);
            ignored.clear();
            collected.clear();
        }
        self.retiring.retain(|b| !b.is_finished());
        match self.scan.as_mut().map(ScanJob::try_finish) {
            Some(Ok(outcome)) => {
                self.scan = None;
                self.cache = outcome.cache;
                self.refresh_catalog();
                if let Some(error) = outcome.cache_error {
                    events.push(PluginManagerEvent::Log {
                        device: None,
                        level: LogLevel::Warning,
                        message: format!("plugin scan cache not written: {error}"),
                    });
                }
                self.last_scan = Some(outcome.report.clone());
                events.push(PluginManagerEvent::ScanFinished(outcome.report));
            }
            Some(Err(std::sync::mpsc::TryRecvError::Disconnected)) => {
                self.scan = None;
                events.push(PluginManagerEvent::Log {
                    device: None,
                    level: LogLevel::Warning,
                    message: "plugin scan ended without a result".into(),
                });
            }
            _ => {}
        }
        // A changed parameter can change the device data (the wave follows the shape).
        for event in &events {
            if let PluginManagerEvent::ParamValuesChanged { device } = event {
                if let Some(direct) = self.direct.get_mut(device) {
                    direct.data.mark_dirty();
                } else if let Some(bridge) = self.bridges.get_mut(device) {
                    bridge.data.mark_dirty();
                }
            }
        }
        events
    }

    /// The parameter list of a device's plugin (generic parameter grid).
    pub fn params(&self, device: DeviceId) -> Option<&[ParamInfo]> {
        self.direct
            .get(&device)
            .map(|direct| direct.params.as_slice())
            .or_else(|| self.bridges.get(&device).map(|b| b.params.as_slice()))
    }

    /// The last validated display list for a live device.
    pub fn device_display(
        &self,
        device: DeviceId,
    ) -> Option<&Arc<komponist_plugin_api::device_canvas::DisplayList>> {
        if let Some(direct) = self.direct.get(&device) {
            return direct.display.as_ref();
        }
        self.bridges.get(&device)?.display.as_ref()
    }

    /// The validated native layout for a running bridge.
    pub fn native_layout(
        &self,
        device: DeviceId,
    ) -> Option<&Arc<komponist_plugin_api::native_layout::NativeLayout>> {
        if let Some(direct) = self.direct.get(&device) {
            return direct.layout.as_ref();
        }
        self.bridges.get(&device)?.native_layout.as_ref()
    }

    /// Schedule a marker snapshot for this slot. A visible view can request on every frame;
    /// each plugin is polled at a bounded rate.
    pub fn request_waveform_markers(&mut self, device: DeviceId, slot: u32) {
        if let Some(direct) = self.direct.get_mut(&device) {
            direct.markers.request(slot);
        } else if let Some(bridge) = self.bridges.get_mut(&device) {
            bridge.markers.request(slot);
        }
    }

    /// A named signal stream available from the running device's declared inventory.
    pub fn signal_tap(
        &self,
        device: DeviceId,
        key: &str,
    ) -> Option<&crate::signal_taps::SignalTap> {
        if let Some(direct) = self.direct.get(&device) {
            return direct.signal_tap(key);
        }
        self.bridges.get(&device)?.signal_tap(key)
    }

    pub fn set_asset_bindings(&mut self, device: DeviceId, bindings: &Bindings) -> bool {
        if let Some(direct) = self.direct.get_mut(&device) {
            let accepted = direct.assets.queue_bindings(bindings);
            if accepted && let Some(scope) = direct.invalidate_waveform_markers() {
                self.pending.push(canceled_capture(device, scope));
            }
            return accepted;
        }
        let Some(bridge) = self.bridges.get_mut(&device) else {
            return false;
        };
        let accepted = bridge.assets.queue_bindings(bindings);
        if accepted {
            bridge.invalidate_waveform_markers();
            bridge.supersede_asset_edit();
        }
        accepted
    }

    pub fn supports_asset_edit_state(&self, device: DeviceId) -> bool {
        self.device_assets(device)
            .is_some_and(|assets| assets.supports_edit_state && assets.snapshot.is_some())
    }

    pub fn cancel_asset_edit(&mut self, device: DeviceId) {
        if let Some(bridge) = self.bridges.get_mut(&device) {
            bridge.cancel_asset_edit();
        }
    }

    pub fn prepare_asset_edit(
        &mut self,
        device: &Device,
        changes: &[crate::AssetEdit],
        request: u64,
    ) -> Result<AssetEditPreparation, DeviceId> {
        let id = device.id;
        if !self.supports_asset_edit_state(id) {
            return Ok(AssetEditPreparation::Ready(None));
        }
        if request == 0
            || device
                .state
                .as_deref()
                .is_some_and(|state| !edit_state::valid_state(state))
        {
            return Err(id);
        }
        // A pending snapshot, preset or restore only delays the edit: the caller retries with the
        // device's refreshed state.
        if self
            .pending_live_state_commits()
            .any(|pending| pending == id)
            || self.direct.get(&id).is_some_and(|direct| {
                direct.is_editing_waveform_markers()
                    || direct.is_loading_clap_preset()
                    || direct.needs_snapshot()
            })
            || self.bridges.get(&id).is_some_and(|bridge| {
                bridge.is_editing_waveform_markers()
                    || !bridge.can_prepare_asset_edit()
                    || bridge.needs_snapshot_for_save()
            })
        {
            return Ok(AssetEditPreparation::Busy);
        }
        let edits = edit_state::Edits {
            slots: changes.iter().map(crate::AssetEdit::as_wire_edit).collect(),
        };
        let source = device.state.clone();
        let parameter_bases = device.parameter_bases.clone();
        if source
            .as_deref()
            .is_some_and(|state| !edit_state::valid_state(state))
            || parameter_bases.len() > komponist_ipc::control::MAX_STATE_PARAMETER_BASES
        {
            return Err(id);
        }
        let state = AssetEditState {
            source,
            parameter_bases,
        };
        if let Some(direct) = self.direct.get(&id) {
            let prepared = direct.prepare_asset_edit_state(&edits, state.source.as_deref());
            return state
                .finish(prepared)
                .map(AssetEditPreparation::Ready)
                .map_err(|edit_state::Rejected| id);
        }
        let Some(bridge) = self.bridges.get_mut(&id) else {
            return Err(id);
        };
        if bridge.prepare_asset_edit(request, edits, state) {
            Ok(AssetEditPreparation::Pending)
        } else {
            // Another preparation is still in flight.
            Ok(AssetEditPreparation::Busy)
        }
    }

    pub fn asset_slots(&self, device: DeviceId) -> Option<&Snapshot> {
        self.device_assets(device)?.snapshot.as_ref()
    }

    pub fn sync_asset_links(
        &mut self,
        device: DeviceId,
        before: &BTreeMap<u32, komponist_model::plugin_assets::AssetLink>,
        after: &BTreeMap<u32, komponist_model::plugin_assets::AssetLink>,
    ) {
        match crate::device_assets::project_bindings(before, after, self.project_dir.as_deref()) {
            Ok(None) => {}
            Ok(Some(bindings)) if self.set_asset_bindings(device, &bindings) => {}
            _ => self
                .pending
                .push(crate::device_assets::binding_rejected(device)),
        }
    }

    /// Whether the live CLAP asset inventory and preparation capability are still unknown.
    pub fn asset_inventory_pending(&self, device: DeviceId) -> bool {
        self.device_assets(device)
            .is_some_and(DeviceAssets::inventory_pending)
    }

    /// A queued file update is still being applied or has yet to publish its slot status.
    pub fn render_asset_bindings_pending(&self, device: DeviceId) -> bool {
        self.device_assets(device)
            .is_some_and(DeviceAssets::render_bindings_pending)
    }

    /// Whether the current plugin instance advertises detached render preparation.
    pub fn supports_offline_preparation(&self, device: DeviceId) -> bool {
        self.device_assets(device)
            .is_some_and(|assets| assets.supports_offline)
    }

    pub fn set_offline_preparation(&mut self, device: DeviceId, request: Option<OfflineRequest>) {
        if request.is_none_or(OfflineRequest::valid)
            && let Some(assets) = self.device_assets_mut(device)
        {
            assets.set_offline(request);
        }
    }

    pub fn offline_preparation_status(&self, device: DeviceId) -> Option<OfflineStatus> {
        self.device_assets(device)?.offline_status()
    }

    fn device_assets(&self, device: DeviceId) -> Option<&DeviceAssets> {
        if let Some(direct) = self.direct.get(&device) {
            return Some(&direct.assets);
        }
        self.bridges.get(&device).map(|bridge| &bridge.assets)
    }

    fn device_assets_mut(&mut self, device: DeviceId) -> Option<&mut DeviceAssets> {
        if let Some(direct) = self.direct.get_mut(&device) {
            return Some(&mut direct.assets);
        }
        self.bridges
            .get_mut(&device)
            .map(|bridge| &mut bridge.assets)
    }

    /// The last valid marker snapshot for a running plugin and an asset slot. Its revision is a
    /// host token bound to this slot and instance. An absent snapshot means there are no current
    /// markers available to display.
    pub fn waveform_markers(
        &self,
        device: DeviceId,
        slot: u32,
    ) -> Option<&waveform_markers::Snapshot> {
        if self.status(device) != DeviceStatus::Ok {
            return None;
        }
        if let Some(direct) = self.direct.get(&device) {
            return direct.markers.snapshot(slot);
        }
        self.bridges.get(&device)?.markers.snapshot(slot)
    }

    /// Request one edit against the revision returned by [Self::waveform_markers]. A successful
    /// submission yields [PluginManagerEvent::WaveformMarkersEdited] on the next completed poll.
    pub fn edit_waveform_markers(
        &mut self,
        device: DeviceId,
        slot: u32,
        request: waveform_markers::Request,
    ) -> Result<(), EditStatus> {
        if self.capture_pending(device) {
            return Err(EditStatus::Unavailable);
        }
        if let Some(direct) = self.direct.get_mut(&device) {
            return direct.edit_waveform_markers(device, slot, request, &mut self.pending);
        }
        self.bridges
            .get_mut(&device)
            .ok_or(EditStatus::Unavailable)?
            .edit_waveform_markers(slot, request)
    }

    /// A captured edit's result still waits in the queue for the app.
    fn capture_pending(&self, device: DeviceId) -> bool {
        self.pending.iter().any(|event| {
            matches!(event,
                PluginManagerEvent::WaveformMarkersEdited { device: pending, .. }
                | PluginManagerEvent::DeviceDataEdited { device: pending, .. }
                if *pending == device)
        })
    }

    /// Ask for the device data of a running device (#424). A visible view can request on every
    /// frame; the device is read only when something may have changed its values since.
    pub fn request_device_data(&mut self, device: DeviceId) {
        if let Some(direct) = self.direct.get_mut(&device) {
            direct.data.request();
        } else if let Some(bridge) = self.bridges.get_mut(&device) {
            bridge.data.request();
        }
    }

    /// The last valid device-data snapshot of a running device. Its revision is a host revision
    /// for [`Self::edit_device_data`].
    pub fn device_data(&self, device: DeviceId) -> Option<&device_data::Snapshot> {
        if self.status(device) != DeviceStatus::Ok {
            return None;
        }
        if let Some(direct) = self.direct.get(&device) {
            return direct.data.snapshot();
        }
        self.bridges.get(&device)?.data.snapshot()
    }

    /// Request one device-data edit against the revision returned by [`Self::device_data`]. A
    /// successful submission yields [`PluginManagerEvent::DeviceDataEdited`] on a later poll.
    pub fn edit_device_data(
        &mut self,
        device: DeviceId,
        request: device_data::Request,
    ) -> Result<(), EditStatus> {
        if self.capture_pending(device) {
            return Err(EditStatus::Unavailable);
        }
        if let Some(direct) = self.direct.get_mut(&device) {
            return direct.edit_device_data(device, request, &mut self.pending);
        }
        self.bridges
            .get_mut(&device)
            .ok_or(EditStatus::Unavailable)?
            .edit_device_data(request)
    }

    /// Start or release an authored waveform preview through the live host route.
    pub fn preview_waveform(&self, device: DeviceId, slot: u32, time: Option<f64>) {
        if komponist_plugin_api::waveform_preview::encode_time(time).is_none() {
            return;
        }
        if let Some(direct) = self
            .direct
            .get(&device)
            .filter(|direct| direct.status == DeviceStatus::Ok)
        {
            direct.preview_waveform(slot, time);
        } else if let Some(bridge) = self.bridges.get(&device).filter(|bridge| bridge.running()) {
            bridge.send(ControlMsg::PreviewWaveform { slot, time });
        }
    }

    /// Queue main-thread conversion of one committed CLAP text edit.
    pub fn request_param_text(
        &mut self,
        device: DeviceId,
        request: u64,
        id: u32,
        text: String,
    ) -> bool {
        if text.len() > 256 {
            return false;
        }
        if let Some(direct) = self
            .direct
            .get_mut(&device)
            .filter(|direct| direct.status == DeviceStatus::Ok)
        {
            direct.queue_param_text(request, id, text);
        } else if let Some(bridge) = self
            .bridges
            .get(&device)
            .filter(|bridge| bridge.status() == DeviceStatus::Ok)
        {
            bridge.send(ControlMsg::ParseParamText { request, id, text });
        } else {
            return false;
        }
        true
    }

    /// The last known value and text of parameter `id`.
    pub fn param_value(&self, device: DeviceId, id: u32) -> Option<&ParamValue> {
        if let Some(direct) = self.direct.get(&device) {
            return direct.values.get(&id);
        }
        self.bridges.get(&device)?.values.get(&id)
    }

    /// Value before any automation. The live cache may contain playback values.
    pub fn param_base(&self, device: DeviceId, id: u32) -> Option<f64> {
        if let Some(direct) = self.direct.get(&device) {
            return direct.base.get(&id).copied();
        }
        self.bridges.get(&device)?.base_values.get(&id).copied()
    }

    /// Sets a parameter from the generic view or a device-card knob (sent over the control socket;
    /// the bridge delivers it to the plugin's audio side too).
    pub fn set_param(&mut self, device: DeviceId, id: u32, value: f64) {
        let serial = self.next_param_edit();
        if let Some(direct) = self.direct.get_mut(&device) {
            direct.set_param_edit(id, value, serial);
            self.pending
                .push(PluginManagerEvent::ParamValuesChanged { device });
        } else if let Some(bridge) = self.bridges.get_mut(&device) {
            bridge.set_param_edit(id, value, serial);
        }
    }

    fn next_param_edit(&mut self) -> NonZeroU32 {
        let serial = self.next_param_edit;
        self.next_param_edit =
            NonZeroU32::new(serial.get().wrapping_add(1)).unwrap_or(NonZeroU32::MIN);
        serial
    }

    /// Records a persistent app edit on the render path unless it must share the bridge's
    /// ordered control path with marker operations or a pending state restore.
    pub fn edit_param_through_render(
        &mut self,
        device: DeviceId,
        id: u32,
        value: f64,
    ) -> Option<NonZeroU32> {
        if self
            .bridges
            .get(&device)
            .is_some_and(Bridge::requires_control_param_edit)
            || self
                .direct
                .get(&device)
                .is_some_and(DirectDevice::requires_control_param_edit)
        {
            return None;
        }

        let serial = self.next_param_edit();
        if let Some(direct) = self.direct.get_mut(&device) {
            if !direct.edited_param_on_render(id, value, serial) {
                return None;
            }
        } else {
            let bridge = self
                .bridges
                .get_mut(&device)
                .filter(|bridge| bridge.running())?;
            bridge.edited_param_on_render(id, value, serial);
        }
        self.pending
            .push(PluginManagerEvent::ParamValuesChanged { device });
        Some(serial)
    }

    /// Records an edit already sent to the processor, either from the app or a plugin GUI.
    pub fn edited_param(&mut self, device: DeviceId, id: u32, value: f64) -> bool {
        if let Some(direct) = self.direct.get_mut(&device) {
            let edited = direct.edited_param(id, value);
            if edited {
                self.pending
                    .push(PluginManagerEvent::ParamValuesChanged { device });
            }
            return edited;
        }
        let Some(bridge) = self.bridges.get_mut(&device).filter(|b| b.running()) else {
            return false;
        };
        bridge.edited_param(id, value);
        self.pending
            .push(PluginManagerEvent::ParamValuesChanged { device });
        true
    }

    /// Reflects a plugin GUI's temporary automation value without scheduling a snapshot.
    pub fn preview_param(&mut self, device: DeviceId, id: u32, value: f64) {
        if let Some(direct) = self.direct.get_mut(&device) {
            direct.preview_param(id, value);
            self.pending
                .push(PluginManagerEvent::ParamValuesChanged { device });
            return;
        }
        if let Some(bridge) = self.bridges.get_mut(&device).filter(|b| b.running()) {
            bridge.preview_param(id, value);
            self.pending
                .push(PluginManagerEvent::ParamValuesChanged { device });
        }
    }

    /// The plain output value of every mapped native plugin parameter in the active program.
    pub fn set_macro_params(&mut self, values: &[(DeviceId, u32, f64)]) {
        let mut by_device = BTreeMap::<_, BTreeMap<_, _>>::new();
        for &(device, id, value) in values {
            by_device.entry(device).or_default().insert(id, value);
        }
        for (&device, direct) in &mut self.direct {
            direct.set_macro_params(by_device.remove(&device).unwrap_or_default());
        }
        for (&device, bridge) in &mut self.bridges {
            bridge.set_macro_params(by_device.remove(&device).unwrap_or_default());
        }
    }

    /// Publish the compiled automation targets to plugin snapshot handlers.
    /// A value is present for a mapped parameter. It is the model's macro output.
    pub fn set_automated_params(&mut self, values: &[(DeviceId, u32, Option<f64>)]) {
        let mut by_device = BTreeMap::<DeviceId, BTreeMap<u32, Option<f64>>>::new();
        for &(device, id, base) in values {
            by_device.entry(device).or_default().insert(id, base);
        }
        for (&device, direct) in &mut self.direct {
            direct.set_automated_params(by_device.remove(&device).unwrap_or_default());
        }
        for (&device, bridge) in &mut self.bridges {
            bridge.set_automated_params(by_device.remove(&device).unwrap_or_default());
        }
    }

    /// A verified snapshot with a macro change and no pending independent parameter edit.
    pub fn is_macro_snapshot(&self, device: DeviceId, state: &Arc<[u8]>) -> bool {
        if let Some(direct) = self.direct.get(&device) {
            return direct.is_macro_snapshot(state);
        }
        self.bridges
            .get(&device)
            .is_some_and(|bridge| bridge.is_macro_snapshot(state))
    }

    /// A current snapshot acknowledges the captured parameter bases. Pointer identity also
    /// excludes a deferred snapshot superseded by a newer restore or capture.
    pub fn is_current_param_snapshot(&self, device: DeviceId, state: &Arc<[u8]>) -> bool {
        if let Some(direct) = self.direct.get(&device) {
            return direct.is_current_param_snapshot(state);
        }
        self.bridges.get(&device).is_some_and(|bridge| {
            bridge
                .last_state
                .as_ref()
                .is_some_and(|last| Arc::ptr_eq(&last.bytes, state))
                && !bridge.needs_snapshot_for_save()
                && !bridge.is_macro_snapshot(state)
        })
    }

    /// Set the project's directory before loading or restoring devices.
    pub fn set_project_dir(&mut self, dir: Option<PathBuf>) {
        self.project_dir = dir;
    }

    /// Restores `state` in the running plugin of `device` (undo or redo changed the device's
    /// state in the document); `false` if the device has no running bridge.
    pub fn set_state(&mut self, device: DeviceId, state: &Arc<[u8]>) -> bool {
        self.restore_saved_state(device, &state.clone().into())
    }

    /// Restores opaque bytes and the host-owned parameter bases as one operation.
    pub fn restore_saved_state(&mut self, device: DeviceId, state: &SavedPluginState) -> bool {
        if let Some(direct) = self.direct.get_mut(&device) {
            if matches!(direct.status, DeviceStatus::Crashed(_)) {
                return false;
            }
            if direct.is_loading_clap_preset() {
                self.pending.push(PluginManagerEvent::ClapPresetFailed {
                    device,
                    message: "a document restore superseded the CLAP preset load".into(),
                });
            }
            if let Some(scope) = direct.set_state(state.clone()) {
                self.pending.push(canceled_capture(device, scope));
            }
        } else if !self
            .bridges
            .get_mut(&device)
            .is_some_and(|bridge| bridge.set_state(state))
        {
            return false;
        }
        self.pending.retain(|event| {
            !matches!(event, PluginManagerEvent::ClapPresetLoaded { device: loaded, .. }
                | PluginManagerEvent::ClapPresetReported { device: loaded, .. }
                | PluginManagerEvent::StateSnapshot { device: loaded, .. } if *loaded == device)
        });
        for event in &mut self.pending {
            if let PluginManagerEvent::WaveformMarkersEdited {
                device: edited,
                result,
                ..
            }
            | PluginManagerEvent::DeviceDataEdited {
                device: edited,
                result,
            } = event
                && *edited == device
                && matches!(result, CapturedEditResult::Applied { .. })
            {
                *result = CapturedEditResult::Rejected(EditStatus::Stale);
            }
        }
        true
    }

    /// Presets discovered for the exact bundle of a running CLAP instance.
    pub fn clap_presets(&self, device: &Device) -> &[ClapPreset] {
        let Some(entry) = self.catalog.resolve(&device.plugin) else {
            return &[];
        };
        let PluginLocation::Bundle { path, .. } = &entry.location;
        if self
            .bridges
            .get(&device.id)
            .is_some_and(|bridge| bridge.has_clap_presets_from(path))
            || self
                .direct
                .get(&device.id)
                .is_some_and(|direct| direct.has_clap_presets_from(path))
        {
            &entry.clap_presets
        } else {
            &[]
        }
    }

    /// Loads a preset still advertised for this instance. The request is asynchronous.
    pub fn load_clap_preset(&mut self, device: &Device, source: &ClapPresetSource) -> bool {
        let Some(preset) = self
            .clap_presets(device)
            .iter()
            .find(|preset| &preset.source == source)
            .cloned()
        else {
            return false;
        };
        self.load_preset(device.id, PresetLoad::Discovered(preset))
    }

    /// Whether the active device accepts CLAP user preset state operations.
    pub fn supports_user_presets(&self, device: DeviceId) -> bool {
        self.direct
            .get(&device)
            .is_some_and(|direct| direct.status == DeviceStatus::Ok)
            || self
                .bridges
                .get(&device)
                .is_some_and(Bridge::supports_user_presets)
    }

    /// Captures the running plugin's user preset data.
    pub fn capture_clap_preset(&mut self, device: DeviceId) -> bool {
        if let Some(direct) = self.direct.get_mut(&device) {
            return direct.capture_clap_preset();
        }
        self.bridges
            .get_mut(&device)
            .is_some_and(Bridge::capture_clap_preset)
    }

    /// Applies user preset data in the CLAP preset context.
    pub fn load_user_preset(&mut self, device: DeviceId, state: Vec<u8>) -> bool {
        self.supports_user_presets(device) && self.load_preset(device, PresetLoad::UserState(state))
    }

    fn load_preset(&mut self, device: DeviceId, preset: PresetLoad) -> bool {
        if let Some(direct) = self.direct.get_mut(&device) {
            return direct.load_clap_preset(preset);
        }
        self.bridges
            .get_mut(&device)
            .is_some_and(|bridge| bridge.load_clap_preset(preset))
    }

    fn requires_bundle_verification(&self, plugin: &PluginRef, path: &Path) -> bool {
        requires_bundled(plugin)
            || self
                .private_clap_dir
                .as_ref()
                .is_some_and(|root| path.starts_with(root))
    }

    fn verify_catalog_bundle(
        &self,
        path: &Path,
        plugin_id: &str,
    ) -> Result<VerifiedClap, PluginError> {
        self.bundled_clap
            .as_ref()
            .ok_or_else(|| PluginError::Ipc("bundled CLAP verification is unavailable".into()))?
            .verify(path, plugin_id)
            .map_err(|error| PluginError::Ipc(error.to_string()))?
            .ok_or_else(|| PluginError::Ipc("bundle is not in the app release inventory".into()))
    }

    /// Prepares the project state for a new instance with a discovered CLAP preset.
    pub fn prepare_clap_preset(
        &self,
        plugin: &PluginRef,
        source: &ClapPresetSource,
    ) -> Option<crate::PresetPreparation> {
        let entry = self.catalog.resolve(plugin)?;
        let PluginLocation::Bundle {
            path,
            format: komponist_ipc::PluginFormat::Clap,
            ..
        } = &entry.location
        else {
            return None;
        };
        let preset = entry
            .clap_presets
            .iter()
            .find(|preset| &preset.source == source)?;
        let verified = if self.requires_bundle_verification(plugin, path) {
            Some(self.verify_catalog_bundle(path, &preset.plugin_id).ok()?)
        } else {
            None
        };
        let path = verified
            .as_ref()
            .map_or(path.as_path(), VerifiedClap::bundle_path);
        crate::PresetPreparation::start(
            self.config.bridge_exe.clone(),
            self.config.bridge_args.clone(),
            path.to_path_buf(),
            preset,
        )
    }

    /// Asks for a state snapshot; it arrives as [`PluginManagerEvent::StateSnapshot`] (not while
    /// the device has a [`Self::state_warning`]).
    pub fn request_state(&mut self, device: DeviceId) {
        if let Some(direct) = self.direct.get_mut(&device) {
            direct.request_state();
            return;
        }
        if let Some(bridge) = self.bridges.get_mut(&device) {
            bridge.request_state(StatePurpose::Event, None);
        }
    }

    /// Best-effort snapshots of running external devices, waiting at most `timeout` in
    /// total. Devices that do not answer in time are left out (their last snapshot stays in the
    /// document), and so are devices with a [`Self::state_warning`]. Sorted by device id; a late
    /// answer arrives later as a `StateSnapshot` event.
    pub fn snapshot_states(&mut self, timeout: Duration) -> DeviceSnapshots {
        self.snapshot_states_if(timeout, |_| true)
    }

    /// Whether a running plugin has edits that are newer than its last safe state.
    pub fn has_pending_state_edits(&self) -> bool {
        self.bridges.values().any(Bridge::needs_snapshot_for_save)
            || self.direct.values().any(DirectDevice::needs_snapshot)
            || self.bridges.values().any(Bridge::is_loading_clap_preset)
            || self.pending_live_state_commits().next().is_some()
    }

    fn pending_live_state_commits(&self) -> impl Iterator<Item = DeviceId> + '_ {
        self.pending.iter().filter_map(|event| match event {
            PluginManagerEvent::WaveformMarkersEdited {
                device,
                result: CapturedEditResult::Applied { .. },
                ..
            }
            | PluginManagerEvent::DeviceDataEdited {
                device,
                result: CapturedEditResult::Applied { .. },
            }
            | PluginManagerEvent::ClapPresetLoaded { device, .. }
            | PluginManagerEvent::ClapPresetReported {
                device,
                startup: false,
                ..
            } => Some(*device),
            _ => None,
        })
    }

    /// Collects current plug-in states under one shared deadline. An unanswered request from an
    /// otherwise running bridge is reported separately from a known unsaved persistent edit.
    pub fn snapshot_for_save(&mut self, timeout: Duration) -> SaveSnapshots {
        self.snapshot_for_save_if(timeout, |_| true)
    }

    fn snapshot_for_save_if(
        &mut self,
        timeout: Duration,
        include: impl Fn(DeviceId) -> bool,
    ) -> SaveSnapshots {
        let deadline = Instant::now() + timeout;
        let mut expected = BTreeSet::new();
        let mut required = BTreeSet::new();
        let mut state_change_pending: BTreeSet<_> = self
            .pending_live_state_commits()
            .filter(|&device| include(device))
            .collect();
        for (&device, bridge) in self.bridges.iter().filter(|&(&device, _)| include(device)) {
            if bridge.is_editing_waveform_markers()
                || bridge.is_loading_clap_preset()
                || state_change_pending.contains(&device)
            {
                state_change_pending.insert(device);
                continue;
            }
            if bridge.expects_snapshot_for_save() {
                expected.insert(device);
            }
            if bridge.needs_snapshot_for_save() {
                required.insert(device);
            }
        }
        for (&device, direct) in self.direct.iter().filter(|&(&device, _)| include(device)) {
            if direct.is_editing_waveform_markers()
                || direct.is_loading_clap_preset()
                || state_change_pending.contains(&device)
            {
                state_change_pending.insert(device);
                continue;
            }
            if direct.can_snapshot() {
                expected.insert(device);
            }
            if direct.needs_snapshot() {
                required.insert(device);
            }
        }
        let mut captured = self.snapshot_states_if(
            deadline.saturating_duration_since(Instant::now()),
            |device| include(device) && !state_change_pending.contains(&device),
        );
        loop {
            for (device, _) in &captured {
                expected.remove(device);
                required.remove(device);
            }
            let now = Instant::now();
            if now >= deadline
                || !required.iter().any(|device| {
                    self.bridges.get(device).is_some_and(Bridge::is_running)
                        || self
                            .direct
                            .get(device)
                            .is_some_and(DirectDevice::needs_snapshot)
                })
            {
                break;
            }
            std::thread::sleep((deadline - now).min(Duration::from_millis(30)));
            captured.extend(self.snapshot_states_if(
                deadline.saturating_duration_since(Instant::now()),
                |device| required.contains(&device),
            ));
        }
        // A capture can service a plugin-side preset load or another state commit. Those
        // events still await the app, so this capture cannot safely replace the document state.
        state_change_pending.extend(
            self.pending_live_state_commits()
                .filter(|&device| include(device)),
        );
        captured.retain(|(device, _)| !state_change_pending.contains(device));
        captured.sort_by_key(|(device, _)| *device);
        required.append(&mut state_change_pending);
        SaveSnapshots {
            captured,
            unavailable: expected.difference(&required).copied().collect(),
            blocked: required.into_iter().collect(),
        }
    }

    /// Captures states of selected devices and reports pending captures under one deadline.
    pub fn snapshot_available_states(
        &mut self,
        devices: &[DeviceId],
        timeout: Duration,
    ) -> SaveSnapshots {
        let mut snapshots = self.snapshot_for_save_if(timeout, |device| devices.contains(&device));
        // A definitive bridge error (e.g. no state extension) only leaves the saved state.
        // In-flight requests and deferred retries can still deliver usable state.
        snapshots.unavailable.retain(|device| {
            self.bridges
                .get(device)
                .is_some_and(Bridge::snapshot_capture_pending)
                || self.direct.contains_key(device)
        });
        snapshots
    }

    /// Ensures a deferred retirement has a nonblocking capture queued.
    pub fn schedule_retiring_snapshot(&mut self, device: DeviceId) {
        if let Some(bridge) = self.bridges.get_mut(&device) {
            bridge.schedule_retiring_snapshot();
        } else if let Some(direct) = self.direct.get_mut(&device) {
            direct.request_state();
        }
    }

    /// Whether the live device can still deliver a more recent capture or commit.
    pub fn retiring_snapshot_pending(&self, device: DeviceId) -> bool {
        self.pending_live_state_commits().any(|id| id == device)
            || self.bridges.get(&device).is_some_and(|bridge| {
                bridge.snapshot_capture_pending()
                    || bridge.needs_snapshot_for_save()
                    || bridge.is_loading_clap_preset()
            })
            || self
                .direct
                .get(&device)
                .is_some_and(DirectDevice::snapshot_capture_pending)
    }

    /// Captures every running bridge on the track to be replaced. Devices without a running
    /// bridge keep their document state. Returns the first bridge that could not be snapshotted.
    pub fn snapshot_selected_states(
        &mut self,
        devices: &[DeviceId],
        timeout: Duration,
    ) -> Result<DeviceSnapshots, DeviceId> {
        let live: Vec<_> = devices
            .iter()
            .copied()
            .filter(|device| {
                self.bridges.get(device).is_some_and(Bridge::is_running)
                    || self
                        .direct
                        .get(device)
                        .is_some_and(DirectDevice::can_snapshot)
            })
            .collect();
        let states = self.snapshot_states_if(timeout, |device| live.contains(&device));
        if let Some(device) = live
            .into_iter()
            .find(|device| !states.iter().any(|(captured, _)| captured == device))
        {
            return Err(device);
        }
        Ok(states)
    }

    fn snapshot_states_if(
        &mut self,
        timeout: Duration,
        include: impl Fn(DeviceId) -> bool,
    ) -> DeviceSnapshots {
        let deadline = Instant::now() + timeout;
        let mut waiting: BTreeMap<DeviceId, u32> = self
            .bridges
            .iter_mut()
            .filter(|&(&device, _)| include(device))
            .filter_map(|(&device, b)| {
                Some((
                    device,
                    b.request_state(StatePurpose::Collect, Some(deadline))?,
                ))
            })
            .collect();
        let mut direct_waiting: BTreeSet<_> = self
            .direct
            .iter()
            .filter(|&(&device, direct)| include(device) && direct.awaits_snapshot())
            .map(|(&device, _)| device)
            .collect();
        let mut states = Vec::new();
        let mut collected: Vec<Collected> = Vec::new();
        while !waiting.is_empty() || !direct_waiting.is_empty() {
            direct_waiting.retain(|device| {
                let Some(direct) = self.direct.get_mut(device) else {
                    return false;
                };
                direct.service(*device, &mut self.pending);
                if let Some(state) = direct.capture() {
                    states.push((*device, state));
                    false
                } else {
                    direct.awaits_snapshot()
                }
            });
            for (&device, bridge) in &mut self.bridges {
                let Some(&request) = waiting.get(&device) else {
                    continue;
                };
                bridge.poll(&mut self.pending, &mut collected);
                for (answer, state) in collected.drain(..) {
                    if answer == request {
                        states.push((device, state));
                        waiting.remove(&device);
                    } else {
                        // An earlier `snapshot_states` gave up on this one.
                        self.pending
                            .push(PluginManagerEvent::StateSnapshot { device, state });
                    }
                }
                if !bridge.is_running() || !bridge.state_request_pending(request) {
                    waiting.remove(&device);
                }
            }
            let now = Instant::now();
            if (waiting.is_empty() && direct_waiting.is_empty()) || now >= deadline {
                break;
            }
            #[cfg(unix)]
            {
                let mut fds: Vec<PollFd<'_>> = waiting
                    .keys()
                    .filter_map(|d| self.bridges.get(d))
                    .map(|b| PollFd::from_borrowed_fd(b.socket(), PollFlags::IN))
                    .collect();
                let wait = (deadline - now).min(Duration::from_millis(50));
                let ts = Timespec {
                    tv_sec: wait.as_secs() as i64,
                    tv_nsec: i64::from(wait.subsec_nanos()),
                };
                let _ = rustix::event::poll(&mut fds, Some(&ts));
            }
            // Windows: a pipe cannot be waited on for "readable"; look again shortly.
            #[cfg(windows)]
            std::thread::sleep((deadline - now).min(Duration::from_millis(1)));
        }
        for (device, request) in waiting {
            if let Some(bridge) = self.bridges.get_mut(&device) {
                // Report a late answer in wire order with any newer device state commits.
                bridge.report_late_snapshot_as_event(request);
            }
        }
        states.sort_by_key(|(device, _)| *device);
        states
    }

    /// Note names of a device's plugin (empty if none or unknown).
    pub fn note_names(&self, device: DeviceId) -> &[NoteName] {
        if let Some(direct) = self.direct.get(&device) {
            return &direct.note_names;
        }
        self.bridges
            .get(&device)
            .map_or(&[][..], |b| b.note_names.as_slice())
    }

    /// Latency of a device in frames (0 if unknown); feeds `compile::CompileEnv::device_latency`.
    pub fn latency(&self, device: DeviceId) -> u32 {
        if let Some(direct) = self.direct.get(&device) {
            return direct.latency;
        }
        self.bridges.get(&device).map_or(0, |b| b.latency)
    }

    /// Blocks of the device's current bridge that missed the callback deadline or found the bridge
    /// still busy with an earlier block (each one got the fallback: passthrough or silence). For a
    /// "late" indicator in the UI; counts from the bridge's start (a reload starts at 0), 0 for
    /// devices without a bridge.
    pub fn late_blocks(&self, device: DeviceId) -> u64 {
        self.bridges.get(&device).map_or(0, Bridge::late_blocks)
    }

    /// Why the device's stored state could not be loaded, while that matters (UI warning
    /// „Zustand konnte nicht geladen werden“ on the device).
    ///
    /// When the plugin refuses the stored state, the device still starts (status `Ok`) with what
    /// the plugin has, usually its defaults. The manager reports a
    /// [`PluginManagerEvent::StateRestoreFailed`] and keeps the stored blob: no
    /// `StateSnapshot`, nothing from [`Self::snapshot_states`] or [`Self::request_state`] for this
    /// device, so the document keeps the blob for a later fix or another machine. The first change
    /// by the user ([`Self::set_param`], an edit in the plugin's GUI, "state dirty" from the
    /// running plugin) ends this: the warning clears and snapshots resume. [`Self::reload`] tries
    /// the stored blob again. `None` for devices without such a problem or without a bridge.
    pub fn state_warning(&self, device: DeviceId) -> Option<&str> {
        if let Some(direct) = self.direct.get(&device) {
            return direct.state_warning.as_deref();
        }
        self.bridges.get(&device)?.state_warning.as_deref()
    }

    /// Whether a device's plugin has its own GUI.
    pub fn has_gui(&self, device: DeviceId) -> bool {
        self.bridges.get(&device).is_some_and(|b| b.has_gui)
    }

    /// Whether a device's plugin has a sidechain input (#6), so its head shows the „SC“ chip:
    /// what the catalog says until the bridge loaded the plugin, then what the plugin says.
    /// `false` for devices without a bridge (missing plugins).
    pub fn has_sidechain(&self, device: DeviceId) -> bool {
        if let Some(direct) = self.direct.get(&device) {
            return direct.sidechain;
        }
        self.bridges.get(&device).is_some_and(|b| b.sidechain)
    }

    /// Opens the plugin GUI in `target`: the frame's X11 child window (Linux) or the bridge's own
    /// frame window (macOS); answered by [`PluginManagerEvent::GuiOpened`].
    pub fn open_gui(&mut self, device: DeviceId, target: GuiTarget) -> Result<(), PluginError> {
        self.bridges
            .get_mut(&device)
            .ok_or(PluginError::UnknownDevice(device))?
            .open_gui(target)
    }

    /// What the header of the bridge's own frame shows, in language `lang` (macOS).
    pub fn set_frame_header(&mut self, device: DeviceId, header: HeaderModel, lang: &str) {
        if let Some(bridge) = self.bridges.get(&device) {
            bridge.send(ControlMsg::HeaderState {
                header,
                lang: lang.to_owned(),
            });
        }
    }

    /// Orders the bridge's own frame to the front without activating it (macOS; the app became
    /// active).
    pub fn raise_frame(&mut self, device: DeviceId) {
        if let Some(bridge) = self.bridges.get(&device) {
            bridge.send(ControlMsg::RaiseFrame);
        }
    }

    /// Brings the bridge's own frame to the front (macOS; the caller yielded its activation to
    /// [`PluginManager::bridge_pid`] first).
    pub fn activate_frame(&mut self, device: DeviceId) {
        if let Some(bridge) = self.bridges.get(&device) {
            bridge.send(ControlMsg::ActivateFrame);
        }
    }

    /// Tells the plugin GUI its new size (after the frame resized).
    pub fn set_gui_size(&mut self, device: DeviceId, size: GuiSize) {
        if let Some(bridge) = self.bridges.get(&device) {
            bridge.send(ControlMsg::SetGuiSize(size));
        }
    }

    /// Closes the plugin GUI (frame closed) and requests a state snapshot.
    pub fn close_gui(&mut self, device: DeviceId) {
        if let Some(bridge) = self.bridges.get_mut(&device) {
            bridge.close_gui();
        }
    }

    /// Switches every bridge to realtime or offline processing (around an export).
    pub fn set_render_mode(&mut self, mode: RenderMode) {
        self.render_mode = mode;
        for (&id, direct) in &mut self.direct {
            direct.set_render_mode(id, mode, &mut self.pending);
        }
        for bridge in self.bridges.values_mut() {
            bridge.set_render_mode(mode, &mut self.pending);
        }
    }

    /// Sets the render mode of a subset of running bridges, leaving the default unchanged.
    pub fn set_selected_render_mode(&mut self, devices: &[DeviceId], mode: RenderMode) {
        for device in devices {
            if let Some(direct) = self.direct.get_mut(device) {
                direct.set_render_mode(*device, mode, &mut self.pending);
            }
            if let Some(bridge) = self.bridges.get_mut(device) {
                bridge.set_render_mode(mode, &mut self.pending);
            }
        }
    }

    /// Shuts all bridges down (app exit): `Shutdown` to each, up to [`SHUTDOWN_GRACE`] in total
    /// for them to exit, then SIGKILL for the rest. Cancels a running scan. Blocking.
    pub fn shutdown(&mut self) {
        self.scan = None;
        self.verified_bundles.clear();
        // App shutdown stops the audio stream before shutting down the plugin host.
        self.retiring_direct
            .extend(std::mem::take(&mut self.direct).into_values());
        self.retiring_direct.retain_mut(|direct| !direct.retired());
        let mut all: Vec<Bridge> = std::mem::take(&mut self.bridges).into_values().collect();
        all.append(&mut self.retiring);
        for bridge in &mut all {
            bridge.stop(SHUTDOWN_GRACE);
        }
        let deadline = Instant::now() + SHUTDOWN_GRACE;
        let mut running = Vec::new();
        for bridge in &mut all {
            let left = deadline.saturating_duration_since(Instant::now());
            if !bridge.wait_exit(left) {
                running.push(bridge);
            }
        }
        // Killed together, with one short wait for all of them.
        kill_and_reap(running);
        drop(all);
        self.statuses.clear();
    }

    /// Test hook: shorter watchdog and debounce times for bridges started from now on.
    #[doc(hidden)]
    pub fn set_watchdog_timing(&mut self, ping_interval: Duration, pong_timeout: Duration) {
        self.timing.ping_interval = ping_interval;
        self.timing.pong_timeout = pong_timeout;
    }

    /// Sets the warm-up of bridges started (or re-activated) from now on (default
    /// [`crate::WARM_UP`]); tests and measurements use zero to see the plugin's own readiness.
    pub fn set_warm_up(&mut self, warm_up: Duration) {
        self.timing.warm_up = warm_up;
    }

    /// Process id of a device's bridge (diagnostics and tests).
    #[doc(hidden)]
    pub fn bridge_pid(&self, device: DeviceId) -> Option<u32> {
        self.bridges.get(&device).map(Bridge::pid)
    }
}

/// The event that tells the app a captured edit was superseded before it ran.
fn canceled_capture(device: DeviceId, scope: CaptureScope) -> PluginManagerEvent {
    let result = CapturedEditResult::Rejected(EditStatus::Stale);
    match scope {
        CaptureScope::Markers(slot) => PluginManagerEvent::WaveformMarkersEdited {
            device,
            slot,
            result,
        },
        CaptureScope::DeviceData => PluginManagerEvent::DeviceDataEdited { device, result },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn release_discards_only_the_retired_devices_queued_snapshots() {
        let temp = tempfile::tempdir().unwrap();
        let config = PluginManagerConfig {
            cache_file: temp.path().join("plugins.json"),
            ..PluginManagerConfig::defaults(temp.path())
        };
        let mut manager = PluginManager::without_bundled_clap(config);
        let removed = DeviceId(1);
        let other = DeviceId(2);
        for device in [removed, other] {
            manager.pending.push(PluginManagerEvent::StateSnapshot {
                device,
                state: Arc::<[u8]>::from([1]).into(),
            });
        }

        manager.release(removed);

        assert!(matches!(
            manager.pending.as_slice(),
            [PluginManagerEvent::StateSnapshot { device, .. }] if *device == other
        ));
    }

    #[test]
    fn live_state_commits_block_save_until_delivered_or_retired() {
        let temp = tempfile::tempdir().unwrap();
        let config = PluginManagerConfig {
            cache_file: temp.path().join("plugins.json"),
            ..PluginManagerConfig::defaults(temp.path())
        };
        let mut manager = PluginManager::without_bundled_clap(config);
        let device = DeviceId(1);
        let events = [
            PluginManagerEvent::WaveformMarkersEdited {
                device,
                slot: 0,
                result: CapturedEditResult::Applied {
                    previous_state: Arc::<[u8]>::from([1]).into(),
                    state: Arc::<[u8]>::from([2]).into(),
                },
            },
            PluginManagerEvent::ClapPresetLoaded {
                device,
                source: None,
                previous_state: Arc::from([2]),
                state: Arc::from([3]),
            },
            // A load the plugin reported: the state captured before it must not be saved
            // with its source.
            PluginManagerEvent::ClapPresetReported {
                device,
                source: komponist_plugin_api::clap_presets::ClapPresetSource {
                    location: komponist_plugin_api::clap_presets::ClapPresetLocation::Plugin,
                    load_key: Some(b"B".to_vec()),
                },
                startup: false,
            },
        ];
        for event in events {
            manager.pending.push(event.clone());

            assert!(manager.has_pending_state_edits());
            assert_eq!(manager.snapshot_for_save(Duration::ZERO).blocked, [device]);
            assert_eq!(manager.poll().as_slice(), std::slice::from_ref(&event));
            assert!(!manager.has_pending_state_edits());

            manager.pending.push(event);
            manager.release(device);
            assert!(manager.poll().is_empty());
            assert!(manager.snapshot_for_save(Duration::ZERO).blocked.is_empty());
        }
    }

    #[test]
    fn reload_discards_the_retired_snapshot_even_if_the_replacement_is_missing() {
        let temp = tempfile::tempdir().unwrap();
        let config = PluginManagerConfig {
            cache_file: temp.path().join("plugins.json"),
            ..PluginManagerConfig::defaults(temp.path())
        };
        let mut manager = PluginManager::without_bundled_clap(config);
        let device = Device {
            id: DeviceId(1),
            role: DeviceRole::Effect,
            plugin: PluginRef {
                format: komponist_model::PluginFormat::Clap,
                id: "org.komponist.missing-test-plugin".into(),
                name: "Missing test plugin".into(),
                vendor: String::new(),
                version: String::new(),
                module: Box::default(),
            },
            bypass: false,
            parameter_bases: Default::default(),
            asset_links: Default::default(),
            state: Some(Arc::from([2])),
            sidechain: None,
            preset: None,
        };
        let other = DeviceId(2);
        let other_snapshot = PluginManagerEvent::StateSnapshot {
            device: other,
            state: Arc::<[u8]>::from([3]).into(),
        };
        let metadata = PluginManagerEvent::ParamsChanged { device: device.id };
        manager.pending.extend([
            metadata.clone(),
            PluginManagerEvent::StateSnapshot {
                device: device.id,
                state: Arc::<[u8]>::from([1]).into(),
            },
            other_snapshot.clone(),
        ]);

        let result = manager.reload(
            &device,
            ProcessorSetup {
                sample_rate: 48_000.0,
                max_block: 128,
            },
        );
        assert!(matches!(result, Err(PluginError::NotInstalled(_))));
        assert_eq!(
            manager.poll(),
            vec![
                metadata,
                other_snapshot,
                PluginManagerEvent::StatusChanged {
                    device: device.id,
                    status: DeviceStatus::Missing,
                },
            ]
        );
    }

    #[test]
    fn default_config_runs_the_executable_itself_as_the_bridge() {
        let dir = std::env::temp_dir().join("komponist");
        let config = PluginManagerConfig::defaults(&dir);
        assert_eq!(config.bridge_exe, std::env::current_exe().unwrap());
        assert_eq!(config.bridge_args, [OsString::from("--bridge")]);
        assert_eq!(config.cache_file, dir.join("plugins.json"));
        assert!((1..=8).contains(&config.parallel_scans));
    }

    #[test]
    fn a_new_manager_has_no_devices_before_discovery() {
        let dir = std::env::temp_dir().join(format!("kp-manager-new-{}", std::process::id()));
        let manager = PluginManager::new(PluginManagerConfig {
            bridge_exe: "/nonexistent/komponist-bridge".into(),
            bridge_args: Vec::new(),
            cache_file: dir.join("plugins.json"),
            parallel_scans: 1,
        });
        assert!(manager.catalog().entries().is_empty());
        assert!(!manager.is_scanning());
        assert_eq!(manager.last_scan(), None);
        assert_eq!(manager.status(DeviceId(1)), DeviceStatus::Ok);
        assert_eq!(manager.latency(DeviceId(1)), 0);
        assert!(manager.note_names(DeviceId(1)).is_empty());
        assert!(manager.params(DeviceId(1)).is_none());
        assert!(!manager.has_gui(DeviceId(1)));
    }

    #[test]
    fn a_missing_bridge_binary_is_a_spawn_error_with_status() {
        let dir = std::env::temp_dir().join(format!("kp-manager-spawn-{}", std::process::id()));
        let mut manager = PluginManager::new(PluginManagerConfig {
            bridge_exe: "/nonexistent/komponist-bridge".into(),
            bridge_args: Vec::new(),
            cache_file: dir.join("plugins.json"),
            parallel_scans: 1,
        });
        // A scanned plugin whose bridge cannot start.
        manager
            .catalog
            .set_scanned(&[komponist_ipc::PluginDescriptor {
                localized: None,
                format: komponist_ipc::PluginFormat::Clap,
                id: "x.synth".into(),
                name: "Synth".into(),
                vendor: "Vendor".into(),
                version: "1.0".into(),
                kind: komponist_ipc::PluginKind::Instrument,
                features: Vec::new(),
                bundle: "/nonexistent/Synth.clap".into(),
                sidechain: false,
            }]);
        let klopfer = Device {
            id: DeviceId(5),
            role: DeviceRole::Instrument,
            plugin: manager
                .catalog()
                .entries()
                .iter()
                .next()
                .expect("the scanned plugin")
                .plugin
                .clone(),
            bypass: false,
            parameter_bases: Default::default(),
            asset_links: Default::default(),
            state: None,
            sidechain: None,
            preset: None,
        };
        let setup = ProcessorSetup {
            sample_rate: 48_000.0,
            max_block: 512,
        };
        assert!(matches!(
            manager.create_processor(&klopfer, setup),
            Err(PluginError::Spawn(_))
        ));
        assert!(matches!(
            manager.status(DeviceId(5)),
            DeviceStatus::Crashed(FailReason::LoadFailed(_))
        ));
        let bad = ProcessorSetup {
            sample_rate: 48_000.0,
            max_block: MAX_BLOCK + 1,
        };
        assert!(matches!(
            manager.create_processor(&klopfer, bad),
            Err(PluginError::Ipc(_))
        ));
        let events = manager.poll();
        assert!(events.iter().any(|e| matches!(
            e,
            PluginManagerEvent::StatusChanged {
                device: DeviceId(5),
                status: DeviceStatus::Crashed(_)
            }
        )));
    }
}
