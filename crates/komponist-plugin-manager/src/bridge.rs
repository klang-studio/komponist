//! One bridge process as the plugin manager sees it (ARCHITECTURE §8.1).
//!
//! [`Bridge::spawn`] starts `komponist-plugin-bridge --instance --control-fd N` with the bridge end of a
//! fresh control socket, tied to the app so that it ends with it (`komponist_bridge_protocol::spawn_tied`,
//! #218), watches it through a pidfd, sends the memfd (Windows: `--instance` with the
//! control pipe as the child's stdin, a process handle, the section and its events duplicated into
//! the bridge) and queues the start-up
//! messages: `Load`, `SetState` (if there is a state), `Activate`. The state goes in before the
//! activation, so the plugin starts processing with it (the bridge's own tests use this order too).
//!
//! All messages to the bridge go through a writer thread: a bridge busy in a long plugin call does
//! not read its socket, and a large state would otherwise block the UI thread in `send` until it
//! does. Messages from the bridge are read on the UI thread in [`Bridge::poll`].
//!
//! Status (`DeviceStatus`): `Loading` until the first `Activated`, then `Ok`. A failed `Load` or
//! `Activate`, a fatal error, an exited process or a missed watchdog `Pong` make it `Crashed`; the
//! bridge is then killed and the processor falls back for good.
//!
//! A stored state the plugin refuses (`SetState` fails while loading) does not: the device runs
//! with what the plugin has (its defaults), gets a state warning, and the stored blob is kept. No
//! snapshot is taken (none reported, none for saving) until the user changes something on the
//! device: a parameter set through the manager, a GUI edit during processing, or "state dirty"
//! from the running plugin. A reload tries the stored blob again.
//!
//! Watchdog: a `Ping` every [`Timing::ping_interval`], answered within [`Timing::pong_timeout`].
//! Paused while the bridge loads (until `Activated`) and while an `OpenGui` is outstanding, since
//! the bridge answers only between two plugin calls; such a phase may last at most
//! [`Timing::long_call_timeout`].

mod param_ledger;

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::ffi::OsString;
use std::io;
#[cfg(unix)]
use std::os::fd::{AsFd, AsRawFd, BorrowedFd};
#[cfg(unix)]
use std::os::unix::process::CommandExt;
#[cfg(windows)]
use std::os::windows::io::AsHandle;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Weak, mpsc};
use std::time::{Duration, Instant};

use komponist_plugin_contract::clap_presets::{ClapPresetSource, PresetLoad, PresetReport};
use std::num::NonZeroU32;

use komponist_bridge_protocol::control::{
    AppliedClapPreset, PROTOCOL_VERSION, ReportedPresetValues, StateRestoreError, socket_pair,
};
use komponist_bridge_protocol::{
    AppChannel, BridgeClient, BridgeMsg, ChannelError, ControlMsg, ErrorContext, GuiTarget,
    LogLevel, NoteName, PluginFormat, ProcessExit, ProcessWatcher, RenderMode, ShmRegion,
};
use komponist_model::project::SavedPluginState;
use komponist_model::{DeviceId, DeviceRole};
use komponist_plugin_contract::device_assets::{
    MAX_BINDINGS_BYTES, OfflineRequest, Snapshot, edit_state,
};
use komponist_plugin_contract::device_data;
use komponist_plugin_contract::params::{ParamInfo, ParamValue};
use komponist_plugin_contract::waveform_markers::{self, EditResult, EditStatus};

use crate::captured_edit::{CaptureParameters, CaptureScope, CapturedEditResult};
use crate::device_data::DataCache;
use crate::external::{ExternalProcessor, RUN_ACTIVE, RUN_DEAD, RUN_LOADING, Shared};
use crate::manager::{DeviceStatus, FailReason, PluginError, PluginManagerEvent, ProcessorSetup};
use crate::waveform_markers::MarkerCache;

use self::param_ledger::{ParamLedger, RecordedEdit};

/// Watchdog and shutdown timing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Timing {
    /// Time between two `Ping`s.
    pub ping_interval: Duration,
    /// How long a `Pong` may take while the bridge is not inside a long plugin call.
    pub pong_timeout: Duration,
    /// How long loading (until `Activated`) or opening the GUI may take.
    pub long_call_timeout: Duration,
    /// Debounce of state snapshots after "state dirty" or a parameter change.
    pub snapshot_debounce: Duration,
    /// How long a device stays `Loading` after its bridge reported it active (also after a
    /// re-activation), see [`crate::WARM_UP`].
    pub warm_up: Duration,
}

impl Default for Timing {
    fn default() -> Timing {
        Timing {
            ping_interval: Duration::from_secs(1),
            // Generous: the machine may be loaded (spike WP-15 saw ms-long stalls, WP-31 seconds
            // for a cold GUI open), and a missed Pong kills the plugin.
            pong_timeout: Duration::from_secs(5),
            // A cold Surge XT loads in up to 7 s (WP-31); sample libraries take longer.
            long_call_timeout: Duration::from_secs(60),
            snapshot_debounce: Duration::from_secs(1),
            warm_up: crate::WARM_UP,
        }
    }
}

/// How far a bridge got.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    /// Waiting for `Hello`.
    Hello,
    /// `Load`, `SetState`, `Activate` sent; waiting for `Activated`.
    Loading,
    /// Active.
    Running,
    /// Crashed or killed; the process may still need reaping.
    Failed,
    /// `Shutdown` sent (device released); killed if it does not exit in time.
    Stopping,
}

/// Why a state was requested.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StatePurpose {
    /// Reported as `PluginManagerEvent::StateSnapshot`.
    Event,
    /// Collected by `snapshot_states` (no event).
    Collect,
}

#[derive(Debug)]
struct StateRequest {
    request: u32,
    purpose: StatePurpose,
    checked: bool,
    superseded: bool,
}

/// A state blob that arrived for a `Collect` request.
pub(crate) type Collected = (u32, SavedPluginState);

/// Starts `exe args… --instance` with the bridge end of a fresh control channel and watches it:
/// on Unix the end is an inherited fd named by `--control-fd`; on Windows it is the child's stdin
/// (komponist-bridge-protocol `socket_pair`), so no handle goes on the command line and std's spawn lock keeps
/// it out of every other child.
fn spawn_process(
    exe: &Path,
    args: &[OsString],
) -> Result<(AppChannel, ProcessWatcher), PluginError> {
    #[cfg(unix)]
    let (channel, bridge_end) = socket_pair().map_err(|e| PluginError::Ipc(e.to_string()))?;
    #[cfg(unix)]
    let mut command = {
        let raw = bridge_end.as_raw_fd();
        let mut command = Command::new(exe);
        command
            .args(args)
            .arg("--instance")
            .arg("--control-fd")
            .arg(raw.to_string())
            .stdin(Stdio::null());
        // SAFETY: runs between fork and exec and makes one async-signal-safe syscall on an fd
        // that stays open in the parent until `spawn` returned.
        unsafe {
            command.pre_exec(move || {
                // Let the bridge end of the socket survive exec.
                let fd = BorrowedFd::borrow_raw(raw);
                rustix::io::fcntl_setfd(fd, rustix::io::FdFlags::empty())?;
                Ok(())
            });
        }
        command
    };
    #[cfg(windows)]
    let (channel, mut command) = {
        let (channel, bridge_end) = socket_pair().map_err(|e| PluginError::Ipc(e.to_string()))?;
        let mut command = Command::new(exe);
        command
            .args(args)
            .arg("--instance")
            .stdin(Stdio::from(bridge_end));
        (channel, command)
    };
    // Tied to the app: the bridge ends with it even while stuck in a plugin call (#218).
    let mut child = komponist_bridge_protocol::spawn_tied(&mut command)
        .map_err(|e| PluginError::Spawn(format!("{}: {e}", exe.display())))?;
    let watcher = match ProcessWatcher::new(child.id()) {
        Ok(watcher) => watcher,
        Err(e) => {
            let _ = child.kill();
            let _ = child.wait();
            return Err(PluginError::Spawn(format!("process watcher: {e}")));
        }
    };
    // The watcher reaps the child. Our copy of the bridge end must go (on Windows the `Command`
    // holds it), or a dead bridge would never close the channel.
    drop(child);
    drop(command);
    #[cfg(unix)]
    drop(bridge_end);
    Ok((channel, watcher))
}

#[derive(Debug)]
struct PresetCapture {
    request: u32,
    deadline: Instant,
    deferred: bool,
}

#[derive(Debug)]
struct StateRestore {
    request: u32,
    /// Newer user edits already applied optimistically to the manager's cache.
    later_edits: BTreeSet<u32>,
    /// The latest plugin-side load superseded only if the document restore changes the plugin.
    report: Option<ClapPresetSource>,
    preset_values: Option<ReportedPresetValues>,
}

#[derive(Debug)]
struct PendingAssetEdit {
    request: u64,
    deadline: Instant,
    state: crate::device_assets::AssetEditState,
    prepared: Option<edit_state::PreparedChange>,
    superseded: bool,
}

const ASSET_EDIT_TIMEOUT: Duration = Duration::from_secs(2);

/// What a captured edit changes, with the request as the view sent it and as the provider gets
/// it (with the provider's revision).
#[derive(Debug)]
enum CaptureTarget {
    Markers {
        slot: u32,
        view: waveform_markers::Request,
        provider: waveform_markers::Request,
    },
    Data {
        view: device_data::Request,
        provider: device_data::Request,
    },
}

impl CaptureTarget {
    fn scope(&self) -> CaptureScope {
        match self {
            Self::Markers { slot, .. } => CaptureScope::Markers(*slot),
            Self::Data { .. } => CaptureScope::DeviceData,
        }
    }
}

#[derive(Debug)]
struct MarkerEdit {
    target: CaptureTarget,
    params: CaptureParameters,
    deadline: Instant,
    attempt: MarkerAttempt,
    superseded: bool,
}

#[derive(Debug)]
enum MarkerAttempt {
    InFlight(u32),
    RetryAt(Instant),
}

const MARKER_EDIT_TIMEOUT: Duration = Duration::from_secs(1);
const MARKER_EDIT_RETRY_DELAY: Duration = Duration::from_millis(16);

impl StateRestore {
    fn new(request: u32) -> Self {
        Self {
            request,
            later_edits: BTreeSet::new(),
            report: None,
            preset_values: None,
        }
    }
}

/// How long one [`Bridge::read_messages`] may wait for the rest of a message that has begun to
/// arrive (#216). A large state streams through a socket buffer of about 256 KiB: read only what
/// is queued at each poll (every 100 ms when the app is idle), a state of tens of MiB would take
/// seconds and hold the bridge's main thread in `send` past its `Pong` timeout. Within this
/// budget it moves at socket speed; a bridge stalled mid-message costs one budget per poll until
/// the watchdog kills it.
const READ_BUDGET: Duration = Duration::from_millis(10);

/// One bridge process and everything the manager knows about its plugin.
#[derive(Debug)]
pub(crate) struct Bridge {
    device: DeviceId,
    format: PluginFormat,
    channel: Arc<AppChannel>,
    writer: Option<mpsc::Sender<ControlMsg>>,
    watcher: ProcessWatcher,
    shared: Arc<Shared>,
    phase: Phase,
    status: DeviceStatus,
    exited: bool,
    timing: Timing,
    /// When the current long phase (loading, `OpenGui`) started.
    long_call_since: Option<Instant>,
    /// `OpenGui` requests without answer.
    gui_requests: usize,
    next_seq: u32,
    /// The watchdog `Ping` waiting for its `Pong`, and since when it counts.
    ping_waiting: Option<(u32, Instant)>,
    /// The last [`Bridge::read_messages`] stopped before it had read everything the bridge sent
    /// (a message half in, or its budget or message cap ran out): a `Pong` may be queued behind.
    behind: bool,
    /// When bytes last arrived while the reader was behind (or caught up with that backlog):
    /// the bridge's liveness while a `Pong` waits behind a message spanning several polls.
    stream_progress: Option<Instant>,
    last_ping: Instant,
    /// A `Ping` sent after a re-activation: its `Pong` means the bridge runs with the new setup.
    sync_ping: Option<u32>,
    /// Active, but `Loading` until then (warm-up after `Activated` or a re-activation).
    ready_at: Option<Instant>,
    stop_deadline: Option<Instant>,
    /// `GetState` requests without answer, in send order.
    state_requests: VecDeque<StateRequest>,
    state_restores: VecDeque<StateRestore>,
    /// The request of a preset load and the discovered source it loads (`None`: user state).
    pending_clap_preset: Option<(u32, Option<ClapPresetSource>)>,
    pending_preset_capture: Option<PresetCapture>,
    /// A preset changed audio while a newer document restore was queued.
    superseded_preset_applied: bool,
    // The most recent matched reply, including partial restore failures reported as UI updates.
    snapshot_due: Option<Instant>,
    /// The latest state: the last snapshot, or the state the bridge was started with.
    pub last_state: Option<SavedPluginState>,
    param_ledger: ParamLedger,
    pub(crate) assets: crate::device_assets::DeviceAssets,
    asset_slots_waiting: Option<u32>,
    pending_asset_edit: Option<PendingAssetEdit>,
    asset_bindings_waiting: Option<u32>,
    asset_offline_waiting: Option<(u32, Option<OfflineRequest>)>,
    pub(crate) markers: MarkerCache,
    marker_read: Option<(u32, u32)>,
    pub(crate) data: DataCache,
    data_read: Option<u32>,
    marker_edit: Option<MarkerEdit>,
    pub(crate) display: Option<Arc<komponist_plugin_contract::device_canvas::DisplayList>>,
    display_request: Option<u32>,
    /// The revision of `display`.
    display_revision: Option<u64>,
    /// A view asked for the display since the last poll (`request_display`): only shown
    /// canvases are polled.
    pub(crate) display_wanted: std::sync::atomic::AtomicBool,
    pub native_layout: Option<Arc<komponist_plugin_contract::native_layout::NativeLayout>>,
    bundle: PathBuf,
    macro_snapshots: Vec<Weak<[u8]>>,
    pub note_names: Vec<NoteName>,
    pub has_gui: bool,
    /// The plugin has a sidechain input (#6): from the catalog until `Loaded` says so itself.
    pub sidechain: bool,
    pub latency: u32,
    sample_rate: f32,
    gui_open: bool,
    gui_closing: bool,
    last_rt_outcome: Option<(bool, bool)>,
    /// Why the stored state could not be loaded (see the module docs).
    pub state_warning: Option<String>,
    /// The stored state failed to load and the user changed nothing yet: no snapshots, so the
    /// document keeps the blob.
    keep_stored_state: bool,
}

fn restore_message(request: u32, state: &SavedPluginState) -> ControlMsg {
    let bytes = state.bytes.to_vec();
    if state.parameter_bases.is_empty() {
        ControlMsg::SetState {
            request,
            state: bytes,
        }
    } else {
        ControlMsg::SetClapState {
            request,
            state: bytes,
            parameter_bases: state.parameter_bases.clone(),
        }
    }
}

/// A started bridge and the processor for the engine.
pub(crate) struct Started {
    pub bridge: Bridge,
    pub processor: ExternalProcessor,
}

/// What `spawn` needs.
pub(crate) struct SpawnSetup<'a> {
    /// The launcher: executable and its leading arguments (`PluginManagerConfig`).
    pub exe: &'a Path,
    pub args: &'a [OsString],
    pub device: DeviceId,
    pub role: DeviceRole,
    pub format: PluginFormat,
    pub bundle: &'a Path,
    pub catalog_bundle: &'a Path,
    pub plugin_id: &'a str,
    pub state: Option<SavedPluginState>,
    pub setup: ProcessorSetup,
    pub timing: Timing,
    /// The catalog says the plugin has a sidechain input.
    pub sidechain: bool,
}

impl Bridge {
    /// Starts a bridge and queues its start-up messages; returns at once.
    pub(crate) fn spawn(s: SpawnSetup<'_>) -> Result<Started, PluginError> {
        if s.bundle.to_str().is_none() {
            return Err(PluginError::Spawn(format!(
                "bundle path {} is not valid UTF-8",
                s.bundle.to_string_lossy()
            )));
        }
        let (channel, watcher) = spawn_process(s.exe, s.args)?;

        let kill = |watcher: &ProcessWatcher| {
            let _ = watcher.kill();
        };
        let region = match ShmRegion::create() {
            Ok(region) => Arc::new(region),
            Err(e) => {
                kill(&watcher);
                return Err(PluginError::Ipc(e.to_string()));
            }
        };
        // The socket is empty, so this frame never blocks; the bridge takes it after `Hello`.
        #[cfg(unix)]
        let sent = channel.send_fd(region.fd());
        // Windows: the section and its events, duplicated into the bridge through its process
        // handle (the watcher's).
        #[cfg(windows)]
        let sent = channel.send_region(&region, watcher.as_handle());
        if let Err(e) = sent {
            kill(&watcher);
            return Err(PluginError::Ipc(e.to_string()));
        }
        let channel = Arc::new(channel);
        let writer = start_writer(channel.clone());
        let _ = writer.send(ControlMsg::Load {
            format: s.format,
            bundle: s.catalog_bundle.to_path_buf(),
            plugin_id: s.plugin_id.to_owned(),
        });
        let mut state_restores = VecDeque::new();
        if let Some(state) = &s.state {
            let request = 0;
            state_restores.push_back(StateRestore::new(request));
            let _ = writer.send(restore_message(request, state));
        }
        let _ = writer.send(activate(s.setup));

        let shared = Arc::new(Shared::new());
        let processor = ExternalProcessor::new(
            BridgeClient::new(region.clone()),
            shared.clone(),
            s.role,
            s.setup,
        );
        let now = Instant::now();
        let bridge = Bridge {
            device: s.device,
            format: s.format,
            channel,
            writer: Some(writer),
            watcher,
            shared,
            phase: Phase::Hello,
            status: DeviceStatus::Loading,
            exited: false,
            timing: s.timing,
            long_call_since: Some(now),
            gui_requests: 0,
            next_seq: 0,
            ping_waiting: None,
            behind: false,
            stream_progress: None,
            last_ping: now,
            sync_ping: None,
            ready_at: None,
            stop_deadline: None,
            state_requests: VecDeque::new(),
            state_restores,
            pending_clap_preset: None,
            pending_preset_capture: None,
            superseded_preset_applied: false,
            snapshot_due: None,
            last_state: s.state,
            param_ledger: ParamLedger::new(s.format),
            assets: crate::device_assets::DeviceAssets::new(),
            asset_slots_waiting: None,
            pending_asset_edit: None,
            asset_bindings_waiting: None,
            asset_offline_waiting: None,
            markers: MarkerCache::default(),
            marker_read: None,
            data: DataCache::default(),
            data_read: None,
            marker_edit: None,
            display: None,
            display_request: None,
            display_revision: None,
            display_wanted: std::sync::atomic::AtomicBool::new(false),
            native_layout: None,
            bundle: s.catalog_bundle.to_path_buf(),
            macro_snapshots: Vec::new(),
            note_names: Vec::new(),
            has_gui: false,
            sidechain: s.sidechain,
            sample_rate: s.setup.sample_rate,
            latency: 0,
            gui_open: false,
            gui_closing: false,
            last_rt_outcome: None,
            state_warning: None,
            keep_stored_state: false,
        };
        Ok(Started { bridge, processor })
    }

    /// Blocks of this bridge that missed their deadline or found it busy.
    pub(crate) fn late_blocks(&self) -> u64 {
        self.shared.late_blocks.load(Ordering::Relaxed)
    }

    /// Process id of the bridge.
    pub(crate) fn pid(&self) -> u32 {
        self.watcher.pid()
    }

    /// The device status. A re-activation the processor asked for (`Processor::activate` with a
    /// new rate, on another thread) counts as `Loading` at once, before the next poll takes it.
    pub(crate) fn status(&self) -> DeviceStatus {
        if self.phase == Phase::Running && self.shared.reactivating.load(Ordering::Acquire) {
            DeviceStatus::Loading
        } else {
            self.status.clone()
        }
    }

    /// Whether the bridge runs (loaded and active).
    pub(crate) fn is_running(&self) -> bool {
        self.phase == Phase::Running
    }

    /// Whether the process is gone and nothing is left to do.
    pub(crate) fn is_finished(&self) -> bool {
        self.exited && matches!(self.phase, Phase::Failed | Phase::Stopping)
    }

    /// The control socket, for `poll()`.
    #[cfg(unix)]
    pub(crate) fn socket(&self) -> BorrowedFd<'_> {
        self.channel.as_fd()
    }

    /// Queues a message for the bridge (dropped if the bridge is gone).
    pub(crate) fn send(&self, msg: ControlMsg) {
        if !matches!(self.phase, Phase::Failed | Phase::Stopping)
            && let Some(writer) = &self.writer
        {
            let _ = writer.send(msg);
        }
    }

    pub(crate) fn prepare_asset_edit(
        &mut self,
        request: u64,
        edits: edit_state::Edits,
        state: crate::device_assets::AssetEditState,
    ) -> bool {
        if self.pending_asset_edit.is_some() || !self.can_prepare_asset_edit() {
            return false;
        }
        let Ok(source) = state
            .source
            .as_deref()
            .map(|bytes| edit_state::State::try_from(bytes.to_vec()))
            .transpose()
        else {
            return false;
        };
        self.send(ControlMsg::PrepareDeviceAssetEdit {
            request,
            edits,
            state: source,
        });
        self.pending_asset_edit = Some(PendingAssetEdit {
            request,
            deadline: Instant::now() + ASSET_EDIT_TIMEOUT,
            state,
            prepared: None,
            superseded: false,
        });
        true
    }

    pub(crate) fn can_prepare_asset_edit(&self) -> bool {
        self.running()
            && !self.param_ledger.plugin_state_dirty()
            && self.state_restores.is_empty()
            && !self.is_editing_waveform_markers()
            && !self.is_loading_clap_preset()
    }

    pub(crate) fn cancel_asset_edit(&mut self) -> Option<u64> {
        self.pending_asset_edit.take().map(|edit| edit.request)
    }

    pub(crate) fn supersede_asset_edit(&mut self) {
        if let Some(edit) = &mut self.pending_asset_edit {
            edit.superseded = true;
        }
    }

    fn finish_asset_edit(&mut self, now: Instant, events: &mut Vec<PluginManagerEvent>) {
        let available = self.can_prepare_asset_edit();
        if let Some(edit) = &self.pending_asset_edit
            && (edit.prepared.is_some() || edit.superseded || !available || now >= edit.deadline)
        {
            let edit = self
                .pending_asset_edit
                .take()
                .expect("completed asset edit");
            let result = if edit.superseded || !available || now >= edit.deadline {
                Err(edit_state::Rejected)
            } else {
                edit.state.finish(edit.prepared.expect("asset edit result"))
            };
            events.push(PluginManagerEvent::AssetEditPrepared {
                device: self.device,
                request: edit.request,
                result,
            });
        }
    }

    pub(crate) fn poll_assets(&mut self) {
        if !self.running() || !self.state_restores.is_empty() {
            return;
        }
        if self.asset_bindings_waiting.is_none()
            && let Some(bindings) = self.assets.take_bindings()
        {
            // queue_bindings validates the entries and bounds their number before coalescing.
            let mut bytes = vec![0; MAX_BINDINGS_BYTES];
            let len = bindings
                .encode(&mut bytes)
                .expect("bounded file-slot bindings");
            bytes.truncate(len);
            let request = self.seq();
            self.asset_bindings_waiting = Some(request);
            self.send(ControlMsg::SetDeviceAssets(request, bytes));
        }
        if self.asset_slots_waiting.is_none() && self.assets.slots_due() {
            let request = self.seq();
            self.asset_slots_waiting = Some(request);
            self.send(ControlMsg::GetDeviceAssets(request));
        }
        if self.asset_offline_waiting.is_none()
            && let Some(work) = self.assets.offline_due()
        {
            let request = self.seq();
            self.asset_offline_waiting = Some((request, work));
            self.send(ControlMsg::PrepareDeviceOffline(request, work));
        }
    }

    pub(crate) fn invalidate_waveform_markers(&mut self) {
        if let Some(edit) = &mut self.marker_edit {
            edit.superseded = true;
        }
        if let Some((_, slot)) = self.marker_read.take() {
            self.markers.request(slot);
        }
        if self.data_read.take().is_some() {
            self.data.request();
        }
        self.markers.invalidate();
        self.data.invalidate();
    }

    /// Reads the device data when a view asked for it and it may have changed.
    pub(crate) fn poll_device_data(&mut self) {
        if self.status() == DeviceStatus::Ok
            && self.state_restores.is_empty()
            && !self.capturing_state_with_parameter_bases()
            && self.marker_edit.is_none()
            && self.data_read.is_none()
            && self
                .native_layout
                .as_ref()
                .is_some_and(|layout| layout.uses_device_data())
            && self.data.due()
        {
            let request = self.seq();
            self.data_read = Some(request);
            self.send(ControlMsg::GetDeviceData(request));
        }
    }

    fn report_device_data(&mut self, bytes: Option<&[u8]>) {
        self.data.report(
            bytes.and_then(device_data::Snapshot::decode),
            self.native_layout.as_deref(),
        );
    }

    pub(crate) fn poll_waveform_markers(&mut self) {
        if self.status() == DeviceStatus::Ok
            && self.state_restores.is_empty()
            && !self.capturing_state_with_parameter_bases()
            && self.asset_bindings_waiting.is_none()
            && !self.assets.bindings_pending()
            && self.marker_edit.is_none()
            && self.marker_read.is_none()
            && let Some(slot) = self.markers.poll()
        {
            let request = self.seq();
            self.marker_read = Some((request, slot));
            self.send(ControlMsg::GetWaveformMarkers(request, slot));
        }
    }

    pub(crate) fn is_editing_waveform_markers(&self) -> bool {
        self.marker_edit.is_some()
    }

    pub(crate) fn edit_waveform_markers(
        &mut self,
        slot: u32,
        edit: waveform_markers::Request,
    ) -> Result<(), EditStatus> {
        if self.is_editing_waveform_markers() || !self.can_edit_waveform_markers() {
            return Err(EditStatus::Unavailable);
        }
        let provider = self.markers.checked_edit(slot, edit)?;
        self.start_capture(CaptureTarget::Markers {
            slot,
            view: edit,
            provider,
        })
    }

    /// Starts one captured device-data edit; its result arrives as
    /// [`PluginManagerEvent::DeviceDataEdited`].
    pub(crate) fn edit_device_data(
        &mut self,
        edit: device_data::Request,
    ) -> Result<(), EditStatus> {
        if self.is_editing_waveform_markers() || !self.can_edit_waveform_markers() {
            return Err(EditStatus::Unavailable);
        }
        let provider = self
            .data
            .checked_edit(edit.clone(), self.native_layout.as_deref())?;
        self.start_capture(CaptureTarget::Data {
            view: edit,
            provider,
        })
    }

    fn start_capture(&mut self, target: CaptureTarget) -> Result<(), EditStatus> {
        let params = self
            .capture_parameters(target.scope(), &[])
            .ok_or(EditStatus::Unavailable)?;
        self.invalidate_state_requests();
        let now = Instant::now();
        self.send_marker_edit(MarkerEdit {
            target,
            params,
            deadline: now + MARKER_EDIT_TIMEOUT,
            attempt: MarkerAttempt::RetryAt(now),
            superseded: false,
        });
        Ok(())
    }

    fn can_edit_waveform_markers(&self) -> bool {
        self.running()
            && self.status() == DeviceStatus::Ok
            && !self.keep_stored_state
            && self.state_restores.is_empty()
            && !self.capturing_state_with_parameter_bases()
            && self.pending_preset_capture.is_none()
            && self.asset_bindings_waiting.is_none()
            && !self.assets.bindings_pending()
            && !self.param_ledger.has_pending_base_edits()
    }

    fn capture_parameters(&self, scope: CaptureScope, prior: &[u32]) -> Option<CaptureParameters> {
        self.param_ledger
            .capture_parameters(scope, self.native_layout.as_deref(), prior)
    }

    fn send_marker_edit(&mut self, mut edit: MarkerEdit) {
        let request = self.seq();
        self.long_call_since.get_or_insert_with(Instant::now);
        let expected = edit.params.expected.clone();
        self.send(match &edit.target {
            CaptureTarget::Markers { slot, provider, .. } => {
                let mut bytes = [0; waveform_markers::MAX_EDIT_BYTES];
                let len = provider
                    .encode(&mut bytes)
                    .expect("validated waveform marker edit");
                ControlMsg::EditWaveformMarkers {
                    request,
                    slot: *slot,
                    edit: bytes[..len].to_vec(),
                    expected,
                }
            }
            CaptureTarget::Data { provider, .. } => {
                let mut bytes = [0; device_data::MAX_EDIT_BYTES];
                let len = provider
                    .encode(&mut bytes)
                    .expect("validated device-data edit");
                ControlMsg::EditDeviceData {
                    request,
                    edit: bytes[..len].to_vec(),
                    expected,
                }
            }
        });
        edit.attempt = MarkerAttempt::InFlight(request);
        self.marker_edit = Some(edit);
    }

    fn check_marker_retry(&self, edit: &MarkerEdit, now: Instant) -> Result<(), EditStatus> {
        if edit.superseded {
            return Err(EditStatus::Stale);
        }
        if now >= edit.deadline
            || !self.can_edit_waveform_markers()
            || self.capture_parameters(edit.target.scope(), &[]).as_ref() != Some(&edit.params)
        {
            return Err(EditStatus::Unavailable);
        }
        let current = match &edit.target {
            CaptureTarget::Markers {
                slot,
                view,
                provider,
            } => self.markers.checked_edit(*slot, *view)? == *provider,
            CaptureTarget::Data { view, provider } => {
                self.data
                    .checked_edit(view.clone(), self.native_layout.as_deref())?
                    == *provider
            }
        };
        if !current {
            return Err(EditStatus::Stale);
        }
        Ok(())
    }

    fn poll_marker_retry(&mut self, now: Instant, events: &mut Vec<PluginManagerEvent>) {
        if !self
            .marker_edit
            .as_ref()
            .is_some_and(|edit| matches!(edit.attempt, MarkerAttempt::RetryAt(at) if now >= at))
        {
            return;
        }
        let edit = self
            .marker_edit
            .take()
            .expect("scheduled waveform marker retry");
        match self.check_marker_retry(&edit, now) {
            Ok(()) => self.send_marker_edit(edit),
            Err(status) => self.report_marker_edit(edit, EditResult::Rejected(status), events),
        }
    }

    fn finish_waveform_marker_edit(
        &mut self,
        request: u32,
        result: EditResult,
        events: &mut Vec<PluginManagerEvent>,
    ) {
        if !self.marker_edit.as_ref().is_some_and(
            |edit| matches!(edit.attempt, MarkerAttempt::InFlight(seq) if seq == request),
        ) {
            return;
        }
        let mut edit = self
            .marker_edit
            .take()
            .expect("matched waveform marker edit");
        let now = Instant::now();
        if self.gui_requests > 0 {
            self.long_call_since = Some(now);
        } else {
            self.long_call_since = None;
            if let Some((_, since)) = &mut self.ping_waiting {
                *since = now;
            }
        }
        if matches!(result, EditResult::Rejected(EditStatus::Unavailable))
            && self.check_marker_retry(&edit, now).is_ok()
        {
            // A rejected edit has no side effects. Let audio deliver the preceding parameter
            // values before replaying the same request with a fresh reply sequence.
            edit.attempt =
                MarkerAttempt::RetryAt((now + MARKER_EDIT_RETRY_DELAY).min(edit.deadline));
            self.marker_edit = Some(edit);
            return;
        }
        self.report_marker_edit(edit, result, events);
    }

    fn report_marker_edit(
        &mut self,
        edit: MarkerEdit,
        result: EditResult,
        events: &mut Vec<PluginManagerEvent>,
    ) {
        if !matches!(
            result,
            EditResult::Rejected(EditStatus::Invalid | EditStatus::Unchanged)
        ) && let CaptureTarget::Markers { slot, .. } = edit.target
        {
            self.markers.refresh(slot);
        }
        let device = self.device;
        let latest = (!edit.superseded && matches!(result, EditResult::Applied { .. }))
            .then(|| self.capture_parameters(edit.target.scope(), &edit.params.persisted_ids()));
        let (result, bases) = match latest {
            Some(Some(latest)) => (result, latest.bases().clone()),
            Some(None) => (
                EditResult::Failed {
                    message:
                        "could not determine persistent parameter values after a captured edit"
                            .into(),
                    rollback_failed: true,
                },
                BTreeMap::new(),
            ),
            None => (result, BTreeMap::new()),
        };
        let result = if let EditResult::Failed {
            message,
            rollback_failed: true,
        } = result
        {
            self.fail(FailReason::LoadFailed(message.clone()), events);
            CapturedEditResult::Failed(message)
        } else if edit.superseded {
            CapturedEditResult::Rejected(EditStatus::Stale)
        } else {
            let mut last_state = None;
            let result = CapturedEditResult::from_wire(result, &bases, &mut last_state);
            if let Some(state) = last_state {
                self.last_state = Some(state);
            }
            result
        };
        events.push(capture_event(device, &edit.target, result));
    }

    pub(crate) fn poll_display(&mut self) {
        // Only a canvas someone looks at is polled: its view asks for it every frame.
        if self
            .display_wanted
            .swap(false, std::sync::atomic::Ordering::Relaxed)
            && self.running()
            && self.state_restores.is_empty()
            && self.display_request.is_none()
            && self
                .native_layout
                .as_ref()
                .is_some_and(|layout| layout.has_canvas())
        {
            let request = self.seq();
            self.display_request = Some(request);
            self.send(ControlMsg::GetDeviceDisplay {
                request,
                drawn: self.display_revision,
            });
        }
    }

    fn reject_display(&mut self, revision: u64) {
        eprintln!("{}", crate::DISPLAY_REJECTED);
        self.display_revision = Some(revision);
        self.display = None;
    }

    /// Switches realtime/offline processing. The bridge deactivates and re-activates the plugin
    /// for it, so a running device is `Loading` (fallback audio) until the bridge confirms, like a
    /// re-activation for another rate.
    pub(crate) fn signal_tap(&self, key: &str) -> Option<&crate::signal_taps::SignalTap> {
        self.shared.signal_taps.get()?.get(key)
    }

    pub(crate) fn set_render_mode(
        &mut self,
        mode: RenderMode,
        events: &mut Vec<PluginManagerEvent>,
    ) {
        self.send(ControlMsg::SetRenderMode(mode));
        if self.phase == Phase::Running {
            self.shared.reactivating.store(true, Ordering::Release);
            let seq = self.seq();
            self.sync_ping = Some(seq);
            self.send(ControlMsg::Ping { seq });
            self.ready_at = None;
            self.set_status(DeviceStatus::Loading, events);
        }
    }

    fn seq(&mut self) -> u32 {
        self.next_seq = self.next_seq.wrapping_add(1);
        self.next_seq
    }

    /// Sends `GetState`; the answer is matched to `purpose`. Returns the request number.
    pub(crate) fn request_state(
        &mut self,
        purpose: StatePurpose,
        deadline: Option<Instant>,
    ) -> Option<u32> {
        if self.phase != Phase::Running || self.keep_stored_state {
            return None;
        }
        if !self.state_restores.is_empty() || self.is_editing_waveform_markers() {
            if purpose == StatePurpose::Event {
                self.snapshot_due = Some(Instant::now());
            }
            return None;
        }
        let checked = self.param_ledger.snapshot_needs_verification();
        let request = self.seq();
        let message = if checked {
            let expected = self.param_ledger.snapshot_expected()?;
            ControlMsg::GetStateChecked {
                request,
                expected,
                budget_ms: deadline.map_or(0, |deadline| {
                    // At least 1: 0 means no deadline.
                    let left = deadline.saturating_duration_since(Instant::now());
                    u32::try_from(left.as_millis()).unwrap_or(u32::MAX).max(1)
                }),
            }
        } else {
            ControlMsg::GetState { request }
        };
        self.state_requests.push_back(StateRequest {
            request,
            purpose,
            checked,
            superseded: false,
        });
        self.send(message);
        Some(request)
    }

    /// A running device normally owes a fresh snapshot. An opaque plug-in state's temporary
    /// override may delay it. Failed restores preserve the original stored bytes.
    pub(crate) fn expects_snapshot_for_save(&self) -> bool {
        self.is_running() && !self.keep_stored_state && self.param_ledger.allows_snapshot_for_save()
    }

    pub(crate) fn needs_snapshot_for_save(&self) -> bool {
        self.is_running()
            && (self.is_editing_waveform_markers() || self.param_ledger.has_pending_base_edits())
    }

    /// Whether this request still awaits a state reply or a state error.
    pub(crate) fn state_request_pending(&self, request: u32) -> bool {
        self.state_requests
            .iter()
            .any(|pending| pending.request == request)
    }

    pub(crate) fn report_late_snapshot_as_event(&mut self, request: u32) {
        if let Some(pending) = self
            .state_requests
            .iter_mut()
            .find(|pending| pending.request == request)
        {
            pending.purpose = StatePurpose::Event;
        }
    }

    pub(crate) fn snapshot_capture_pending(&self) -> bool {
        !self.keep_stored_state
            && (self.snapshot_due.is_some()
                || self
                    .state_requests
                    .iter()
                    .any(|pending| !pending.superseded))
    }

    /// Let the pending snapshot record restored bases before accepting a marker edit.
    /// Submitting the marker would supersede the capture and could give the same gain
    /// change a second undo step when the marker returns its own preceding state.
    fn capturing_state_with_parameter_bases(&self) -> bool {
        self.last_state
            .as_ref()
            .is_some_and(|state| !state.parameter_bases.is_empty())
            && self.snapshot_capture_pending()
    }

    pub(crate) fn schedule_retiring_snapshot(&mut self) {
        if !self.snapshot_capture_pending() {
            self.snapshot_soon();
        }
    }

    fn take_state_request(&mut self, request: u32) -> Option<StateRequest> {
        let index = self
            .state_requests
            .iter()
            .position(|pending| pending.request == request)?;
        self.state_requests.drain(..=index).next_back()
    }

    fn invalidate_state_requests(&mut self) {
        for pending in &mut self.state_requests {
            pending.superseded = true;
        }
    }

    /// Schedules a debounced `StateSnapshot`.
    pub(crate) fn snapshot_soon(&mut self) {
        if self.snapshot_due.is_none() {
            self.snapshot_due = Some(Instant::now() + self.timing.snapshot_debounce);
        }
    }

    /// The user changed something on the device: from now on its snapshots replace a stored
    /// state that failed to load.
    fn user_changed(&mut self) {
        self.supersede_asset_edit();
        self.keep_stored_state = false;
        self.state_warning = None;
    }

    /// Sends `SetParam` and keeps the value (its text follows with the bridge's echo).
    pub(crate) fn set_param_edit(&mut self, id: u32, value: f64, serial: NonZeroU32) {
        if self.phase != Phase::Running {
            return;
        }
        self.send(ControlMsg::SetParamEdit { id, value, serial });
        self.edited_param_on_render(id, value, serial);
    }

    /// Updates the live cache without retaining a temporary value as a document edit.
    pub(crate) fn preview_param(&mut self, id: u32, value: f64) {
        if self.param_ledger.preview_param(id, value) {
            self.invalidate_state_requests();
        }
    }

    pub(crate) fn set_automated_params(&mut self, params: BTreeMap<u32, Option<f64>>) {
        if self.param_ledger.set_automated_params(params) {
            self.invalidate_state_requests();
        }
    }

    pub(crate) fn set_macro_params(&mut self, values: BTreeMap<u32, f64>) {
        if let Some(released) = self
            .param_ledger
            .set_macro_params(values, self.phase == Phase::Running)
        {
            for id in released {
                self.remember_param_edit(id);
                self.user_changed();
                self.snapshot_soon();
            }
            self.invalidate_state_requests();
        }
    }

    pub(crate) fn is_macro_snapshot(&self, state: &Arc<[u8]>) -> bool {
        let state = Arc::downgrade(state);
        self.macro_snapshots
            .iter()
            .any(|snapshot| snapshot.ptr_eq(&state))
    }

    pub(crate) fn is_loading_clap_preset(&self) -> bool {
        self.pending_clap_preset.is_some()
    }

    pub(crate) fn is_running_from(&self, bundle: &Path) -> bool {
        self.is_running() && self.bundle == bundle
    }

    pub(crate) fn has_clap_presets_from(&self, bundle: &Path) -> bool {
        self.status() == DeviceStatus::Ok
            && self.format == PluginFormat::Clap
            && self.bundle == bundle
    }

    pub(crate) fn load_clap_preset(&mut self, preset: PresetLoad) -> bool {
        if !self.running()
            || !self.state_restores.is_empty()
            || self.is_editing_waveform_markers()
            || self.is_capturing_clap_preset()
        {
            return false;
        }
        self.invalidate_state_requests();
        self.invalidate_waveform_markers();
        self.assets.begin_restore();
        self.asset_offline_waiting = None;
        let request = self.seq();
        let source = match &preset {
            PresetLoad::Discovered(preset) => Some(preset.source.clone()),
            PresetLoad::UserState(_) => None,
        };
        self.pending_clap_preset = Some((request, source));
        self.state_restores.push_back(StateRestore::new(request));
        self.long_call_since.get_or_insert_with(Instant::now);
        self.send(ControlMsg::LoadClapPreset(request, preset));
        true
    }

    pub(crate) fn supports_user_presets(&self) -> bool {
        self.running() && self.format == PluginFormat::Clap
    }

    pub(crate) fn is_capturing_clap_preset(&self) -> bool {
        self.pending_preset_capture.is_some()
    }

    pub(crate) fn capture_clap_preset(&mut self) -> bool {
        if !self.supports_user_presets()
            || self.pending_preset_capture.is_some()
            || self.is_editing_waveform_markers()
            || !self.state_restores.is_empty()
        {
            return false;
        }
        let request = self.seq();
        self.pending_preset_capture = Some(PresetCapture {
            request,
            deadline: Instant::now() + self.timing.long_call_timeout,
            deferred: false,
        });
        self.long_call_since.get_or_insert_with(Instant::now);
        self.send(ControlMsg::CaptureClapPreset(request));
        true
    }

    /// Queues a document restore for a live or starting bridge.
    /// The plugin's parameter values follow with the bridge's echo.
    pub(crate) fn set_state(&mut self, state: &SavedPluginState) -> bool {
        self.request_restore(state).is_some()
    }

    /// Queue a restore and return the sequence used by the bridge's reply.
    pub(crate) fn request_restore(&mut self, state: &SavedPluginState) -> Option<u32> {
        if matches!(self.phase, Phase::Failed | Phase::Stopping) {
            return None;
        }
        // Startup commands already precede this restore on the same writer.
        self.user_changed();
        self.invalidate_waveform_markers();
        self.last_state = Some(state.clone());
        self.param_ledger.clear_pending_edits();
        self.invalidate_state_requests();
        self.assets.begin_restore();
        // A reply sent before this restore cannot describe the restored state.
        self.asset_offline_waiting = None;
        let request = self.seq();
        self.state_restores.push_back(StateRestore::new(request));
        self.send(restore_message(request, state));
        Some(request)
    }

    pub(crate) fn requires_control_param_edit(&self) -> bool {
        // Keep persistent edits in the same ordered stream as marker edits and their
        // restores. The render transport can retry a value after a restore.
        !self.state_restores.is_empty()
            || self
                .native_layout
                .as_deref()
                .is_some_and(crate::captured_edit::has_captured_edits)
    }

    /// Sends `OpenGui`; the watchdog waits while it is outstanding.
    pub(crate) fn open_gui(&mut self, target: GuiTarget) -> Result<(), PluginError> {
        if !self.has_gui {
            return Err(PluginError::NoGui);
        }
        if self.phase != Phase::Running {
            return Err(PluginError::Ipc("the plugin is not running".into()));
        }
        self.gui_requests += 1;
        self.long_call_since.get_or_insert_with(Instant::now);
        self.send(ControlMsg::OpenGui(target));
        Ok(())
    }

    /// Sends `CloseGui`; the `GuiClosed` answer triggers a state snapshot.
    pub(crate) fn close_gui(&mut self) {
        self.gui_closing = true;
        self.send(ControlMsg::CloseGui);
    }

    /// Releases the device: `Shutdown`, killed after `grace` if still alive.
    pub(crate) fn stop(&mut self, grace: Duration) {
        self.shared.run.store(RUN_DEAD, Ordering::Release);
        if matches!(self.phase, Phase::Failed | Phase::Stopping) {
            return;
        }
        if let Some(writer) = &self.writer {
            let _ = writer.send(ControlMsg::Shutdown);
        }
        self.phase = Phase::Stopping;
        self.stop_deadline = Some(Instant::now() + grace);
        // The writer thread ends after `Shutdown` (or when the socket closes).
        self.writer = None;
    }

    /// SIGKILL (no-op once the process is gone). Final: later messages of the bridge are ignored.
    pub(crate) fn kill(&mut self) {
        self.shared.run.store(RUN_DEAD, Ordering::Release);
        let _ = self.watcher.kill();
        self.writer = None;
        if self.phase != Phase::Stopping {
            self.phase = Phase::Failed;
        }
    }

    /// Blocks up to `timeout` for the process to exit (shutdown).
    pub(crate) fn wait_exit(&mut self, timeout: Duration) -> bool {
        self.exited
            || self
                .wait_exit_status(timeout)
                .is_ok_and(|exit| exit.is_some())
    }

    pub(crate) fn wait_exit_status(
        &mut self,
        timeout: Duration,
    ) -> io::Result<Option<ProcessExit>> {
        let exit = self.watcher.wait_exit(Some(timeout))?;
        self.exited |= exit.is_some();
        Ok(exit)
    }

    /// The device failed: status `Crashed`, processor fallback, process killed.
    fn fail(&mut self, reason: FailReason, events: &mut Vec<PluginManagerEvent>) {
        if matches!(self.phase, Phase::Failed | Phase::Stopping) {
            return;
        }
        self.kill();
        self.gui_open = false;
        self.native_layout = None;
        self.gui_requests = 0;
        self.state_requests.clear();
        self.state_restores.clear();
        if let Some(request) = self.cancel_asset_edit() {
            events.push(PluginManagerEvent::AssetEditPrepared {
                device: self.device,
                request,
                result: Err(edit_state::Rejected),
            });
        }
        self.invalidate_waveform_markers();
        if let Some(edit) = self.marker_edit.take() {
            events.push(capture_event(
                self.device,
                &edit.target,
                CapturedEditResult::Failed(format!("Plugin became unavailable: {reason:?}")),
            ));
        }
        if self.pending_clap_preset.take().is_some() {
            events.push(PluginManagerEvent::ClapPresetFailed {
                device: self.device,
                message: format!("plugin became unavailable: {reason:?}"),
            });
        }
        if self.pending_preset_capture.is_some() {
            self.finish_preset_capture(
                Err(format!("plugin became unavailable: {reason:?}")),
                events,
            );
        }
        self.snapshot_due = None;
        self.set_status(DeviceStatus::Crashed(reason), events);
    }

    fn update_native_layout(
        &mut self,
        bytes: Option<Vec<u8>>,
        events: &mut Vec<PluginManagerEvent>,
    ) {
        self.native_layout = bytes.and_then(|bytes| {
            let layout = komponist_plugin_contract::native_layout::NativeLayout::parse(&bytes)
                .and_then(|layout| {
                    layout.validate_params(self.param_ledger.params())?;
                    Ok(layout)
                });
            match layout {
                Ok(layout) => Some(Arc::new(layout)),
                Err(error) => {
                    events.push(PluginManagerEvent::Log {
                        device: Some(self.device),
                        level: LogLevel::Warning,
                        message: error.to_string(),
                    });
                    None
                }
            }
        });
    }

    fn set_status(&mut self, status: DeviceStatus, events: &mut Vec<PluginManagerEvent>) {
        if self.status != status {
            self.status = status.clone();
            events.push(PluginManagerEvent::StatusChanged {
                device: self.device,
                status,
            });
        }
    }

    /// Takes a re-activation the processor asked for (`Processor::activate` with a new rate). The
    /// device is `Loading` until the bridge confirms it and the warm-up passed.
    fn take_reactivation(&mut self, events: &mut Vec<PluginManagerEvent>) {
        let request = match self.shared.reactivate.try_lock() {
            Ok(mut guard) => guard.take(),
            Err(_) => None,
        };
        let Some(setup) = request else {
            return;
        };
        if matches!(self.phase, Phase::Failed | Phase::Stopping) {
            return;
        }
        // In order after whatever is queued: the bridge ends up active with the new setup, and
        // the `Pong` after it says so.
        self.sample_rate = setup.sample_rate;
        if let Some(taps) = self.shared.signal_taps.get() {
            taps.set_rate(setup.sample_rate);
        }
        self.send(ControlMsg::Deactivate);
        self.send(activate(setup));
        let seq = self.seq();
        self.sync_ping = Some(seq);
        self.send(ControlMsg::Ping { seq });
        self.ready_at = None;
        self.set_status(DeviceStatus::Loading, events);
    }

    /// Ends the warm-up: `Ok` once it passed (and no re-activation runs).
    fn check_ready(&mut self, now: Instant, events: &mut Vec<PluginManagerEvent>) {
        if let Some(at) = self.ready_at
            && self.phase == Phase::Running
            && self.state_restores.is_empty()
            && !self.shared.reactivating.load(Ordering::Acquire)
        {
            self.shared.run.store(RUN_ACTIVE, Ordering::Release);
            if now >= at {
                self.ready_at = None;
                self.set_status(DeviceStatus::Ok, events);
            }
        }
    }

    /// Non-blocking: reads control messages, checks the process and the
    /// watchdog. `collected` receives answers to `Collect` state requests.
    pub(crate) fn poll(
        &mut self,
        events: &mut Vec<PluginManagerEvent>,
        collected: &mut Vec<Collected>,
    ) {
        self.read_messages(events, collected);
        self.check_process(events);
        if self.exited {
            return;
        }
        self.take_reactivation(events);
        let now = Instant::now();
        self.check_ready(now, events);
        self.poll_marker_retry(now, events);
        self.poll_preset_capture(now, events);
        self.finish_asset_edit(now, events);
        if let Some(deadline) = self.stop_deadline
            && now >= deadline
        {
            let _ = self.watcher.kill();
            self.stop_deadline = None;
        }
        if self.phase == Phase::Running
            && self.state_restores.is_empty()
            && !self.is_editing_waveform_markers()
            && !self.is_loading_clap_preset()
            && let Some(due) = self.snapshot_due
            && now >= due
        {
            self.snapshot_due = None;
            self.request_state(StatePurpose::Event, None);
        }
        self.watchdog(now, events);
    }

    /// Reads every queued control message (bounded per call). Never waits for a message that
    /// has not begun to arrive; one that has is read on while its bytes keep coming, for at most
    /// [`READ_BUDGET`] per call, so a bridge that stalls in the middle of a message cannot hold
    /// up the UI thread or the watchdog after this (#216). While a message spans several calls,
    /// its arriving bytes count as the bridge's liveness (see `still_sending`).
    pub(crate) fn read_messages(
        &mut self,
        events: &mut Vec<PluginManagerEvent>,
        collected: &mut Vec<Collected>,
    ) {
        let was_behind = self.behind;
        self.behind = self.read_for_budget(events, collected);
        if self.behind || was_behind {
            self.stream_progress = self.channel.last_received();
        }
    }

    /// Reads messages for at most [`READ_BUDGET`]; whether it stopped before the stream was
    /// drained (see `behind`).
    fn read_for_budget(
        &mut self,
        events: &mut Vec<PluginManagerEvent>,
        collected: &mut Vec<Collected>,
    ) -> bool {
        let deadline = Instant::now() + READ_BUDGET;
        for _ in 0..256 {
            match self.channel.try_recv_until(deadline) {
                Ok(Some(msg)) => self.handle(msg, events, collected),
                // Without a half-read message and with budget left, the socket was empty.
                Ok(None) => return self.channel.is_receiving() || Instant::now() >= deadline,
                // The process is about to be reported as exited (or was killed).
                Err(ChannelError::Closed) => return false,
                Err(e) => {
                    events.push(PluginManagerEvent::Log {
                        device: Some(self.device),
                        level: LogLevel::Error,
                        message: format!("control channel: {e}"),
                    });
                    if !matches!(e, ChannelError::Codec(_)) {
                        return false;
                    }
                }
            }
        }
        // The message cap ended the loop.
        true
    }

    fn accept_snapshot_reply(
        &mut self,
        request: u32,
        bytes: Vec<u8>,
        verified: Vec<(u32, f64)>,
        events: &mut Vec<PluginManagerEvent>,
        collected: &mut Vec<Collected>,
    ) {
        let pending = self.take_state_request(request);
        if pending.as_ref().is_some_and(|pending| pending.superseded) {
            self.snapshot_soon();
            return;
        }
        let checked = pending.as_ref().is_some_and(|pending| pending.checked);
        let Some(update) = self.param_ledger.accept_snapshot(bytes, verified, checked) else {
            self.snapshot_soon();
            return;
        };
        let device = self.device;
        if update.bases_changed {
            events.push(PluginManagerEvent::ParamsChanged { device });
            events.push(PluginManagerEvent::ParamValuesChanged { device });
        }
        let state = update.state;
        if update.macro_snapshot {
            self.macro_snapshots
                .retain(|snapshot| snapshot.strong_count() != 0);
            self.macro_snapshots.push(Arc::downgrade(&state.bytes));
        }
        self.last_state = Some(state.clone());
        match pending.map(|request| request.purpose) {
            Some(StatePurpose::Collect) => collected.push((request, state)),
            Some(StatePurpose::Event) | None => {
                events.push(PluginManagerEvent::StateSnapshot { device, state });
            }
        }
    }

    fn handle(
        &mut self,
        msg: BridgeMsg,
        events: &mut Vec<PluginManagerEvent>,
        collected: &mut Vec<Collected>,
    ) {
        if matches!(self.phase, Phase::Failed | Phase::Stopping) {
            // Killed or shut down: nothing it says matters any more.
            return;
        }
        let device = self.device;
        match msg {
            BridgeMsg::Hello { protocol, .. } => {
                if protocol != PROTOCOL_VERSION {
                    let message =
                        format!("bridge protocol {protocol}, expected {PROTOCOL_VERSION}");
                    return self.fail(FailReason::LoadFailed(message), events);
                }
                if self.phase == Phase::Hello {
                    self.phase = Phase::Loading;
                }
            }
            BridgeMsg::Loaded(info) => {
                let info = *info;
                self.param_ledger.load(info.params, info.values);
                self.update_native_layout(info.native_layout, events);
                self.note_names = info.note_names;
                self.has_gui = info.has_gui;
                self.sidechain = info.descriptor.sidechain;
                events.push(PluginManagerEvent::ParamsChanged { device });
                events.push(PluginManagerEvent::ParamValuesChanged { device });
                if !self.note_names.is_empty() {
                    events.push(PluginManagerEvent::NoteNamesChanged { device });
                }
                self.update_latency(info.latency, events);
            }
            BridgeMsg::StartupState(state) => {
                if matches!(self.phase, Phase::Hello | Phase::Loading)
                    && self.document_restore_index().is_none()
                {
                    events.push(PluginManagerEvent::StartupState {
                        device,
                        state: Arc::<[u8]>::from(state).into(),
                    });
                }
            }
            BridgeMsg::Activated { latency } => {
                self.update_latency(latency, events);
                if matches!(self.phase, Phase::Hello | Phase::Loading) {
                    self.phase = Phase::Running;
                    self.long_call_since = (self.gui_requests > 0).then(Instant::now);
                    self.last_ping = Instant::now();
                    // Audio can run once the startup restores reply. Status follows after warm-up.
                    self.ready_at = Some(Instant::now() + self.timing.warm_up);
                    self.check_ready(Instant::now(), events);
                }
            }
            BridgeMsg::State {
                request,
                state,
                verified,
            } => self.accept_snapshot_reply(request, state, verified, events, collected),
            BridgeMsg::StateDeferred { request } => {
                let waiting_for_parameter_bases = self.capturing_state_with_parameter_bases();
                if let Some(capture) = &mut self.pending_preset_capture
                    && capture.request == request
                {
                    capture.deferred = true;
                } else if self.take_state_request(request).is_some() {
                    if waiting_for_parameter_bases {
                        self.snapshot_due = Some(Instant::now() + MARKER_EDIT_RETRY_DELAY);
                    } else {
                        self.snapshot_soon();
                    }
                }
            }
            BridgeMsg::Params {
                params,
                native_layout,
            } => {
                self.param_ledger.replace_params(params);
                self.update_native_layout(native_layout, events);
                events.push(PluginManagerEvent::ParamsChanged { device });
            }
            BridgeMsg::ParamTextParsed { request, id, value } => {
                if let Some(param) = self.param_ledger.param(id) {
                    let value = value.filter(|value| (param.min..=param.max).contains(value));
                    events.push(PluginManagerEvent::ParamTextParsed {
                        device,
                        request,
                        id,
                        value,
                    });
                }
            }
            BridgeMsg::ParamValues(values) => {
                self.param_ledger.report_values(values);
                events.push(PluginManagerEvent::ParamValuesChanged { device });
            }
            BridgeMsg::PresetValues(values) => self.accept_preset_values(values, events),
            BridgeMsg::PluginParamEdits(edits) => {
                if self.phase == Phase::Running {
                    for (id, value) in edits {
                        if self.param_ledger.plugin_edit_allowed(id, value) {
                            // In order with the host's control edits: the newer value.
                            self.record_param_edit(id, value, None);
                        }
                    }
                }
            }
            BridgeMsg::ClapPresetCaptured(request, result) => {
                if self
                    .pending_preset_capture
                    .as_ref()
                    .is_some_and(|capture| capture.request == request)
                {
                    self.finish_preset_capture(result, events);
                }
            }
            BridgeMsg::ClapPresetApplied(request, result) => {
                self.finish_clap_preset(request, result, events);
            }
            BridgeMsg::StateApplied { request, result } => {
                self.finish_restore(request, result, events);
            }
            BridgeMsg::GuiOpened { size, resizable } => {
                self.gui_answered();
                self.gui_open = true;
                events.push(PluginManagerEvent::GuiOpened {
                    device,
                    size,
                    resizable,
                });
            }
            BridgeMsg::GuiSizeRequest(size) => {
                events.push(PluginManagerEvent::GuiSizeRequest { device, size });
            }
            BridgeMsg::GuiClosed { rect } => {
                let snapshot = self.gui_open || self.gui_closing;
                self.gui_open = false;
                self.gui_closing = false;
                events.push(PluginManagerEvent::GuiClosed { device, rect });
                if snapshot {
                    self.request_state(StatePurpose::Event, None);
                }
            }
            BridgeMsg::HeaderAction(event) => {
                events.push(PluginManagerEvent::FrameHeaderAction { device, event });
            }
            BridgeMsg::Shortcut { chord, .. } => {
                events.push(PluginManagerEvent::FrameShortcut { device, chord });
            }
            BridgeMsg::HeaderKey(key) => events.push(PluginManagerEvent::FrameKey { device, key }),
            BridgeMsg::FrameMoved(rect) => {
                events.push(PluginManagerEvent::FrameMoved { device, rect });
            }
            BridgeMsg::CloseRequested => {
                events.push(PluginManagerEvent::FrameCloseRequested { device });
            }
            BridgeMsg::FrameWindow(number) => {
                events.push(PluginManagerEvent::FrameWindow { device, number });
            }
            BridgeMsg::LatencyChanged(latency) => self.update_latency(latency, events),
            BridgeMsg::RestartRequested => {}
            BridgeMsg::PresetReported(report) => {
                if matches!(self.phase, Phase::Loading | Phase::Running) {
                    match report {
                        PresetReport::Loaded {
                            source, startup, ..
                        } => {
                            self.accept_preset_report(source, startup, events);
                        }
                        PresetReport::Failed { message, .. } => {
                            events.push(PluginManagerEvent::ClapPresetFailed { device, message });
                        }
                    }
                }
            }
            BridgeMsg::StateDirty => {
                // While loading, "dirty" comes from the plugin itself, not from the user.
                if self.phase == Phase::Running {
                    self.user_changed();
                    self.param_ledger.mark_plugin_state_dirty();
                    self.invalidate_state_requests();
                }
                self.data.mark_dirty();
                self.snapshot_soon();
            }
            BridgeMsg::NoteNames(names) => {
                self.note_names = names;
                events.push(PluginManagerEvent::NoteNamesChanged { device });
            }
            BridgeMsg::Log { level, message } => {
                events.push(PluginManagerEvent::Log {
                    device: Some(device),
                    level,
                    message,
                });
            }
            BridgeMsg::Error {
                context,
                message,
                fatal,
            } => self.handle_error(context, message, fatal, events),
            BridgeMsg::DeviceAssets {
                request,
                snapshot,
                file_slots,
                offline,
                edit_state,
            } => {
                if self.asset_slots_waiting == Some(request) {
                    self.asset_slots_waiting = None;
                    self.assets.report_slots(
                        snapshot.as_deref().and_then(Snapshot::decode),
                        file_slots,
                        offline,
                        edit_state,
                    );
                }
            }
            BridgeMsg::DeviceAssetEditPrepared(request, result) => {
                if let Some(edit) = &mut self.pending_asset_edit
                    && edit.request == request
                {
                    edit.prepared = Some(result);
                }
            }
            BridgeMsg::DeviceAssetsApplied(request, accepted) => {
                if self.asset_bindings_waiting == Some(request) {
                    self.asset_bindings_waiting = None;
                    self.assets.report_bindings(accepted);
                    if !accepted {
                        events.push(crate::device_assets::binding_rejected(device));
                    }
                }
            }
            BridgeMsg::DeviceOfflineStatus(request, status) => {
                if let Some((expected, work)) = self.asset_offline_waiting
                    && expected == request
                {
                    self.asset_offline_waiting = None;
                    self.assets.report_offline(work, status);
                }
            }
            BridgeMsg::SignalTaps(inventory) => {
                if let Some(taps) =
                    crate::signal_taps::SignalTaps::new(&inventory, self.sample_rate)
                {
                    let _ = self.shared.signal_taps.set(taps);
                }
            }
            BridgeMsg::WaveformMarkers(request, bytes) => {
                if let Some((expected, slot)) = self.marker_read
                    && request == expected
                {
                    self.marker_read = None;
                    self.markers.report(
                        slot,
                        bytes
                            .as_deref()
                            .and_then(waveform_markers::Snapshot::decode),
                    );
                }
            }
            BridgeMsg::WaveformMarkersEdited(request, result) => {
                self.finish_waveform_marker_edit(request, result, events);
            }
            BridgeMsg::DeviceData(request, bytes) => {
                if self.data_read == Some(request) {
                    self.data_read = None;
                    self.report_device_data(bytes.as_deref());
                }
            }
            BridgeMsg::DeviceDataEdited(request, result, bytes) => {
                let matched = self.marker_edit.as_ref().is_some_and(|edit| {
                    !edit.superseded
                        && matches!(edit.target, CaptureTarget::Data { .. })
                        && matches!(edit.attempt, MarkerAttempt::InFlight(seq) if seq == request)
                });
                if matched {
                    // The reply carries the values right after the edit.
                    self.report_device_data(bytes.as_deref());
                }
                self.finish_waveform_marker_edit(request, result, events);
            }
            BridgeMsg::DeviceDisplay { request, reply } => {
                if self.display_request == Some(request) {
                    self.display_request = None;
                    use komponist_bridge_protocol::control::DisplayReply;
                    match reply {
                        DisplayReply::Absent => {
                            self.display_revision = None;
                            self.display = None;
                        }
                        DisplayReply::Unchanged => {}
                        DisplayReply::Updated { revision, list } => {
                            match komponist_plugin_contract::device_canvas::DisplayList::decode(
                                &list,
                            ) {
                                Some(list) => {
                                    self.display_revision = Some(revision);
                                    self.display = Some(Arc::new(list));
                                }
                                None => self.reject_display(revision),
                            }
                        }
                        DisplayReply::Rejected { revision } => self.reject_display(revision),
                        DisplayReply::Unavailable => self.display_revision = None,
                    }
                }
            }
            BridgeMsg::Pong { seq } => {
                if self.ping_waiting.is_some_and(|(s, _)| s == seq) {
                    self.ping_waiting = None;
                }
                if self.sync_ping == Some(seq) {
                    self.sync_ping = None;
                    if self.phase == Phase::Running {
                        self.shared.reactivating.store(false, Ordering::Release);
                        self.ready_at = Some(Instant::now() + self.timing.warm_up);
                        self.check_ready(Instant::now(), events);
                    }
                }
            }
            BridgeMsg::RtPriority {
                granted,
                priority,
                detail,
                work_interval_error,
            } => {
                let outcome = (granted, work_interval_error.is_none());
                if self.last_rt_outcome.replace(outcome) != Some(outcome) {
                    events.push(PluginManagerEvent::RtPriorityChanged {
                        device,
                        granted,
                        priority,
                        detail,
                        work_interval_error,
                    });
                }
            }
        }
    }

    fn handle_error(
        &mut self,
        context: ErrorContext,
        message: String,
        fatal: bool,
        events: &mut Vec<PluginManagerEvent>,
    ) {
        let loading = matches!(self.phase, Phase::Hello | Phase::Loading);
        let fails = fatal
            || context == ErrorContext::Activate
            || (loading && context == ErrorContext::Load);
        if fails {
            return self.fail(FailReason::LoadFailed(message), events);
        }
        match context {
            ErrorContext::State => {
                // A `GetState` failed (answers come in order).
                self.state_requests.pop_front();
            }
            ErrorContext::Gui if self.gui_requests > 0 => {
                self.gui_answered();
                events.push(PluginManagerEvent::GuiClosed {
                    device: self.device,
                    rect: None,
                });
            }
            _ => {}
        }
        events.push(PluginManagerEvent::Log {
            device: Some(self.device),
            level: LogLevel::Error,
            message,
        });
    }

    fn poll_preset_capture(&mut self, now: Instant, events: &mut Vec<PluginManagerEvent>) {
        let Some(capture) = self
            .pending_preset_capture
            .as_mut()
            .filter(|capture| capture.deferred)
        else {
            return;
        };
        if now >= capture.deadline || !self.state_restores.is_empty() {
            self.finish_preset_capture(
                Err(
                    "preset capture was interrupted before parameter edits reached the plugin"
                        .into(),
                ),
                events,
            );
            return;
        }
        capture.deferred = false;
        let request = capture.request;
        self.send(ControlMsg::CaptureClapPreset(request));
    }

    fn finish_preset_capture(
        &mut self,
        result: Result<Vec<u8>, String>,
        events: &mut Vec<PluginManagerEvent>,
    ) {
        self.pending_preset_capture = None;
        self.clear_completed_long_call();
        events.push(PluginManagerEvent::ClapPresetCaptured {
            device: self.device,
            result,
        });
    }

    fn finish_clap_preset(
        &mut self,
        request: u32,
        result: Result<AppliedClapPreset, String>,
        events: &mut Vec<PluginManagerEvent>,
    ) {
        let Some((_, source)) = self
            .pending_clap_preset
            .take_if(|(pending, _)| *pending == request)
        else {
            return;
        };
        self.clear_completed_long_call();
        let device = self.device;
        match result {
            Ok(applied) => {
                // A document restore can arrive while the preset is loading. Its result will
                // replace the live values, and the preset must never overwrite that document.
                let superseded = self
                    .state_restores
                    .back()
                    .is_some_and(|r| r.request != request);
                if !superseded {
                    let later_edits = &self
                        .state_restores
                        .front()
                        .expect("pending preset")
                        .later_edits;
                    self.param_ledger.retain_pending_edits(later_edits);
                    self.user_changed();
                    let state: Arc<[u8]> = applied.state.into();
                    self.last_state = Some(state.clone().into());
                    events.push(PluginManagerEvent::ClapPresetLoaded {
                        device,
                        source,
                        previous_state: applied.previous_state.into(),
                        state,
                    });
                }
                self.finish_restore(request, Ok(applied.values), events);
                self.superseded_preset_applied = superseded;
            }
            Err(message) => {
                self.state_restores
                    .retain(|restore| restore.request != request);
                if self.state_restores.is_empty() {
                    self.assets.finish_restore();
                }
                events.push(PluginManagerEvent::ClapPresetFailed { device, message });
            }
        }
    }

    fn document_restore_index(&self) -> Option<usize> {
        self.state_restores.iter().position(|restore| {
            self.pending_clap_preset
                .as_ref()
                .map(|(request, _)| *request)
                != Some(restore.request)
        })
    }

    fn accept_preset_report(
        &mut self,
        source: ClapPresetSource,
        startup: bool,
        events: &mut Vec<PluginManagerEvent>,
    ) {
        if !startup {
            if let Some(index) = self.document_restore_index() {
                let restore = &mut self.state_restores[index];
                restore.report = Some(source);
                restore.preset_values = None;
                return;
            }
            self.user_changed();
            self.param_ledger.mark_plugin_state_dirty();
            self.invalidate_state_requests();
            self.snapshot_soon();
        }
        events.push(PluginManagerEvent::ClapPresetReported {
            device: self.device,
            source,
            startup,
        });
    }

    fn accept_preset_values(
        &mut self,
        reported: ReportedPresetValues,
        events: &mut Vec<PluginManagerEvent>,
    ) {
        if let Some(index) = self.document_restore_index() {
            self.state_restores[index].preset_values = Some(reported);
            return;
        }
        self.param_ledger.accept_preset_values(reported);
        events.push(PluginManagerEvent::ParamsChanged {
            device: self.device,
        });
        events.push(PluginManagerEvent::ParamValuesChanged {
            device: self.device,
        });
    }

    fn finish_restore(
        &mut self,
        request: u32,
        result: Result<Vec<ParamValue>, StateRestoreError>,
        events: &mut Vec<PluginManagerEvent>,
    ) {
        let Some(index) = self
            .state_restores
            .iter()
            .position(|restore| restore.request == request)
        else {
            return;
        };
        let restore = self.state_restores.remove(index).expect("matched restore");
        if self.state_restores.is_empty() {
            // A failed CLAP state load may still have changed runtime state.
            self.assets.finish_restore();
        }
        let device = self.device;
        let (values, error) = match result {
            Ok(values) => (values, None),
            Err(error) => (error.changed_values, Some(error.message)),
        };
        let changed = error.is_none() || !values.is_empty();
        if changed {
            self.param_ledger
                .restore_values(values, &restore.later_edits);
            // The compiler obtains the plugin's restored base by recompiling the program.
            events.push(PluginManagerEvent::ParamsChanged { device });
            events.push(PluginManagerEvent::ParamValuesChanged { device });
            events.push(PluginManagerEvent::StateApplied { device });
        }
        let mismatched_preset = std::mem::take(&mut self.superseded_preset_applied);
        if let Some(message) = error {
            if self.state_restores.is_empty()
                && restore.later_edits.is_empty()
                && self.capturing_state_with_parameter_bases()
            {
                // There is no successfully restored state to snapshot.
                self.snapshot_due = None;
            }
            if mismatched_preset {
                self.fail(
                    FailReason::LoadFailed(format!(
                        "the document restore after a preset load failed: {message}"
                    )),
                    events,
                );
                return;
            }
            let retained = self.shared.run.load(Ordering::Acquire) == RUN_LOADING
                && self.state_restores.is_empty()
                && restore.later_edits.is_empty();
            if retained {
                self.keep_stored_state = true;
                self.state_warning = Some(message.clone());
            }
            events.push(PluginManagerEvent::StateRestoreFailed {
                device,
                message,
                retained,
            });
        }
        if !changed && let Some(source) = restore.report {
            if let Some(index) = self.document_restore_index() {
                let next = &mut self.state_restores[index];
                if next.report.is_none() {
                    next.report = Some(source);
                    next.preset_values = restore.preset_values;
                }
            } else {
                self.accept_preset_report(source, false, events);
                if let Some(values) = restore.preset_values {
                    self.accept_preset_values(values, events);
                }
            }
        }
    }

    fn gui_answered(&mut self) {
        self.gui_requests = self.gui_requests.saturating_sub(1);
        self.clear_completed_long_call();
    }

    fn clear_completed_long_call(&mut self) {
        let marker_in_flight = self
            .marker_edit
            .as_ref()
            .is_some_and(|edit| matches!(edit.attempt, MarkerAttempt::InFlight(_)));
        if self.gui_requests == 0
            && !marker_in_flight
            && self.pending_clap_preset.is_none()
            && self.pending_preset_capture.is_none()
            && self.phase == Phase::Running
        {
            self.long_call_since = None;
            // The watchdog starts over after a long call.
            if let Some((_, since)) = &mut self.ping_waiting {
                *since = Instant::now();
            }
        }
    }

    fn update_latency(&mut self, latency: u32, events: &mut Vec<PluginManagerEvent>) {
        if latency != self.latency {
            self.latency = latency;
            events.push(PluginManagerEvent::LatencyChanged {
                device: self.device,
                latency,
            });
        }
    }

    /// Updates the cached value and schedules a snapshot for an edit the plugin reported from a
    /// render block (its GUI, a coupled control, the values of a preset it loaded).
    pub(crate) fn edited_param(&mut self, id: u32, value: f64) {
        if self.phase == Phase::Running && self.param_ledger.awaits_host_edit(id) {
            // The report travels through the engine, not the control socket, so it can come
            // from a block before a host edit of the same control that the plugin has not been
            // confirmed to receive, for example one queued behind a document restore (#478).
            // Taking it as the newer value would make the checked snapshot wait for a value
            // the plugin no longer holds. Keep expecting the host's edit: the capture that
            // confirms its delivery verifies the plugin's value, including a later change the
            // plugin made itself, and that value becomes the base.
            self.user_changed();
            self.invalidate_state_requests();
            self.snapshot_soon();
            return;
        }
        self.record_param_edit(id, value, None);
    }

    pub(crate) fn edited_param_on_render(&mut self, id: u32, value: f64, serial: NonZeroU32) {
        self.record_param_edit(id, value, Some(serial));
    }

    fn record_param_edit(&mut self, id: u32, value: f64, serial: Option<NonZeroU32>) {
        if self.phase != Phase::Running {
            return;
        }
        match self.param_ledger.record_edit(id, value, serial) {
            RecordedEdit::Ignored | RecordedEdit::Preview { invalidate: false } => {}
            RecordedEdit::Preview { invalidate: true } => self.invalidate_state_requests(),
            RecordedEdit::Persistent { invalidate } => {
                self.remember_param_edit(id);
                if invalidate {
                    self.invalidate_state_requests();
                }
                self.user_changed();
                self.snapshot_soon();
            }
        }
    }

    fn remember_param_edit(&mut self, id: u32) {
        for restore in &mut self.state_restores {
            restore.later_edits.insert(id);
        }
    }

    pub(crate) fn params(&self) -> &[ParamInfo] {
        self.param_ledger.params()
    }

    pub(crate) fn param_value(&self, id: u32) -> Option<&ParamValue> {
        self.param_ledger.value(id)
    }

    pub(crate) fn param_base_value(&self, id: u32) -> Option<f64> {
        self.param_ledger.base_value(id)
    }

    pub(crate) fn running(&self) -> bool {
        self.phase == Phase::Running
    }

    fn check_process(&mut self, events: &mut Vec<PluginManagerEvent>) {
        if self.exited {
            return;
        }
        let exit = match self.watcher.try_exit() {
            Ok(Some(exit)) => exit,
            Ok(None) => return,
            Err(e) => {
                // Not expected for our own child; treat it as gone.
                self.exited = true;
                return self.fail(FailReason::LoadFailed(format!("pidfd: {e}")), events);
            }
        };
        self.exited = true;
        self.shared.run.store(RUN_DEAD, Ordering::Release);
        // Messages the bridge sent before it died (a fatal error, its last logs).
        let mut late = Vec::new();
        self.read_messages(events, &mut late);
        self.fail(
            FailReason::Exited {
                code: exit.code,
                signal: exit.signal,
            },
            events,
        );
    }

    /// Whether a late `Pong` may only be stuck behind data the bridge is still sending (#216): a
    /// message that spans several polls (each reads for [`READ_BUDGET`]) holds the `Pong` back
    /// until it is in, so `pong_timeout` counts from its last bytes rather than from the `Ping`.
    /// A bridge frozen in the middle of a message sends nothing more, so it is found
    /// unresponsive one `pong_timeout` after its last byte.
    fn still_sending(&self, now: Instant) -> bool {
        self.stream_progress
            .is_some_and(|at| now.saturating_duration_since(at) <= self.timing.pong_timeout)
    }

    fn watchdog(&mut self, now: Instant, events: &mut Vec<PluginManagerEvent>) {
        if matches!(self.phase, Phase::Failed | Phase::Stopping) {
            return;
        }
        if let Some(since) = self.long_call_since {
            if now.duration_since(since) > self.timing.long_call_timeout {
                self.fail(FailReason::Unresponsive, events);
            }
            return;
        }
        match self.ping_waiting {
            Some((_, since))
                if now.duration_since(since) > self.timing.pong_timeout
                    && !self.still_sending(now) =>
            {
                self.fail(FailReason::Unresponsive, events);
            }
            Some(_) => {}
            None if now.duration_since(self.last_ping) >= self.timing.ping_interval => {
                let seq = self.seq();
                self.ping_waiting = Some((seq, now));
                self.last_ping = now;
                self.send(ControlMsg::Ping { seq });
            }
            None => {}
        }
    }
}

impl Drop for Bridge {
    /// Never leaves a bridge behind, and never waits for it (#218): SIGKILL; the watcher reaps the
    /// process when it is dropped, or hands it to komponist-bridge-protocol's reaper if it has not exited yet.
    /// [`kill_and_reap`] waits a moment for several bridges at once first.
    fn drop(&mut self) {
        self.shared.run.store(RUN_DEAD, Ordering::Release);
        self.writer = None;
        if !self.exited {
            let _ = self.watcher.kill();
        }
    }
}

/// How long [`kill_and_reap`] waits for killed bridges to exit, all together.
pub(crate) const REAP_WAIT: Duration = Duration::from_millis(500);

/// Kills `bridges` and waits up to [`REAP_WAIT`] in total, not per bridge, for them to exit
/// (#218): closing a project or the app with many bridges costs one wait, not one each. A bridge
/// that has not exited by then (a process in uninterruptible sleep) is reaped later, by
/// komponist-bridge-protocol's reaper once the bridge is dropped.
pub(crate) fn kill_and_reap<'a>(bridges: impl IntoIterator<Item = &'a mut Bridge>) {
    let mut bridges: Vec<&mut Bridge> = bridges.into_iter().collect();
    for bridge in &mut bridges {
        bridge.kill();
    }
    let deadline = Instant::now() + REAP_WAIT;
    for bridge in bridges {
        let left = deadline.saturating_duration_since(Instant::now());
        bridge.wait_exit(left);
    }
}

/// `Activate` for `setup`.
fn activate(setup: ProcessorSetup) -> ControlMsg {
    ControlMsg::Activate {
        sample_rate: f64::from(setup.sample_rate),
        max_block: setup.max_block as u32,
    }
}

/// The thread that sends everything to one bridge, in order. Ends when the sender is dropped or
/// the socket breaks (the bridge died).
fn start_writer(channel: Arc<AppChannel>) -> mpsc::Sender<ControlMsg> {
    let (tx, rx) = mpsc::channel::<ControlMsg>();
    std::thread::Builder::new()
        .name("kp-bridge-tx".into())
        .spawn(move || {
            while let Ok(msg) = rx.recv() {
                let shutdown = msg == ControlMsg::Shutdown;
                if channel.send(&msg).is_err() || shutdown {
                    return;
                }
            }
        })
        .expect("spawn a bridge writer thread");
    tx
}

/// The event that reports a captured edit's result for its target.
fn capture_event(
    device: DeviceId,
    target: &CaptureTarget,
    result: CapturedEditResult,
) -> PluginManagerEvent {
    match target {
        CaptureTarget::Markers { slot, .. } => PluginManagerEvent::WaveformMarkersEdited {
            device,
            slot: *slot,
            result,
        },
        CaptureTarget::Data { .. } => PluginManagerEvent::DeviceDataEdited { device, result },
    }
}
