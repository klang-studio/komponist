//! Control-plane state for an opted-in direct CLAP device.

use std::collections::{BTreeMap, BTreeSet};
use std::num::NonZeroU32;
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

use komponist_bridge_protocol::control::MAX_STATE_PARAMETER_BASES;
use komponist_bridge_protocol::{NoteName, RenderMode, WireEvent, WireEventKind};
use komponist_model::project::SavedPluginState;
use komponist_model::{DeviceId, DeviceRole};
use komponist_plugin_contract::clap_presets::{PresetLoad, PresetReport};
use komponist_plugin_contract::device_data;
use komponist_plugin_contract::native_layout::NativeLayout;
use komponist_plugin_contract::params::param_flags;
use komponist_plugin_contract::params::{ParamInfo, ParamValue};
use komponist_plugin_contract::waveform_markers::{EditResult, EditStatus, Request};
use komponist_plugin_host::ClapPresetApplyError;
use komponist_plugin_host::host_loop::notification_bits;
use komponist_plugin_host::{HostedPlugin, HostingError};

use crate::bundled_devices::VerifiedClap;
use crate::direct::DirectClap;
use crate::direct_session::{DirectEngine, DirectSession};
use crate::manager::{DeviceStatus, FailReason, PluginManagerEvent, ProcessorSetup};

use crate::captured_edit::{CaptureParameters, CaptureScope, CapturedEditResult};
use crate::device_data::DataCache;
use crate::waveform_markers::MarkerCache;

const MARKER_EDIT_TIMEOUT: Duration = Duration::from_secs(1);

/// What a pending captured edit changes.
enum CaptureTarget {
    Markers { slot: u32, request: Request },
    Data(device_data::Request),
}

impl CaptureTarget {
    fn scope(&self) -> CaptureScope {
        match self {
            Self::Markers { slot, .. } => CaptureScope::Markers(*slot),
            Self::Data(_) => CaptureScope::DeviceData,
        }
    }
}

struct PendingMarkerEdit {
    target: CaptureTarget,
    params: CaptureParameters,
    deadline: Instant,
}

pub(crate) struct DirectDevice {
    pub(crate) assets: crate::device_assets::DeviceAssets,
    session: DirectSession,
    pub(crate) params: Vec<ParamInfo>,
    pub(crate) markers: MarkerCache,
    pub(crate) data: DataCache,
    pub(crate) layout: Option<Arc<NativeLayout>>,
    pub(crate) values: BTreeMap<u32, ParamValue>,
    pending_param_text: BTreeMap<u32, (u64, String)>,
    pending_value_text: BTreeMap<u32, f64>,
    pub(crate) base: BTreeMap<u32, f64>,
    last_state: Option<SavedPluginState>,
    pub(crate) state_warning: Option<String>,
    pub(crate) note_names: Vec<NoteName>,
    pub(crate) sidechain: bool,
    pub(crate) latency: u32,
    pub(crate) status: DeviceStatus,
    pending_writes: BTreeMap<u32, f64>,
    /// Persistent edits that still need to reach the plugin before a snapshot can replace state.
    unconfirmed_writes: BTreeSet<u32>,
    /// The latest durable host edit still awaiting a snapshot, keyed by parameter.
    edit_serials: BTreeMap<u32, NonZeroU32>,
    /// Parameters the plugin reported while their host edit in `edit_serials` was unconfirmed:
    /// the capture that confirms the edit takes the plugin's value (#478).
    reported_during_edit: BTreeSet<u32>,
    pending_restore: Option<SavedPluginState>,
    pending_marker_edit: Option<PendingMarkerEdit>,
    /// An applied device-data edit may have set the device's own parameters (a template that
    /// sets a lane's length, #421): the next inventory read takes the device's values as the
    /// bases of the parameters the host does not drive.
    adopt_values: bool,
    pending_preset: Option<(PresetLoad, Instant)>,
    /// Edits made after the request must reach the replacement control epoch.
    after_preset_writes: BTreeMap<u32, (f64, NonZeroU32)>,
    capture_preset: bool,
    pub(crate) display: Option<Arc<komponist_plugin_contract::device_canvas::DisplayList>>,
    /// The revision of `display`.
    display_revision: Option<u64>,
    /// A view asked for the display since the last poll (`request_display`): only shown
    /// canvases are polled.
    pub(crate) display_wanted: std::sync::atomic::AtomicBool,
    macro_params: BTreeMap<u32, f64>,
    /// A direct lane retains the host base. An automated macro retains its saved output.
    automated_params: BTreeMap<u32, Option<f64>>,
    released_automation: BTreeSet<u32>,
    snapshot_due: Option<Instant>,
    macro_snapshot: Option<Weak<[u8]>>,
    user_edit: bool,
    /// A load the plugin reported whose values have not become the bases yet.
    reported_load: Option<u64>,
    debounce: Duration,
}

impl std::fmt::Debug for DirectDevice {
    fn fmt(&self, fmt: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        fmt.debug_struct("DirectDevice")
            .field("status", &self.status)
            .finish_non_exhaustive()
    }
}

struct Inventory {
    params: Vec<ParamInfo>,
    values: BTreeMap<u32, ParamValue>,
    layout: Option<Arc<NativeLayout>>,
    note_names: Vec<NoteName>,
}

enum MetadataUpdate {
    Inventory(Inventory),
    NoteNames(Vec<NoteName>),
}

impl Inventory {
    fn read(plugin: &mut dyn HostedPlugin) -> Self {
        let params = plugin.params();
        let values = params
            .iter()
            .filter_map(|param| {
                let id = param.id;
                let value = plugin.param_value(id)?;
                Some((
                    id,
                    ParamValue {
                        id,
                        value,
                        text: plugin.param_text(id, value).unwrap_or_default(),
                    },
                ))
            })
            .collect();
        Self {
            params,
            values,
            layout: plugin
                .komponist()
                .and_then(|komponist| komponist.native_layout())
                .map(|(_, layout)| Arc::new(layout.clone())),
            note_names: plugin.note_names(),
        }
    }
}

/// Load the opaque bytes, then the host-owned parameter bases through CLAP parameters. An
/// inactive instance takes the bases at once; an active one returns them for the audio thread.
fn load_saved_state(
    plugin: &mut dyn HostedPlugin,
    state: &SavedPluginState,
    active: bool,
) -> Result<BTreeMap<u32, f64>, HostingError> {
    if state.parameter_bases.len() > MAX_STATE_PARAMETER_BASES
        || state
            .parameter_bases
            .values()
            .any(|value| !value.is_finite())
    {
        return Err(HostingError::State("invalid host parameter state".into()));
    }
    plugin.load_state(&state.bytes)?;
    if state.parameter_bases.is_empty() {
        return Ok(BTreeMap::new());
    }
    let excluded = param_flags::HIDDEN | param_flags::READ_ONLY | param_flags::BYPASS;
    let bases: BTreeMap<_, _> = plugin
        .params()
        .iter()
        .filter_map(|info| {
            let value = *state.parameter_bases.get(&info.id)?;
            (info.flags & excluded == 0
                && info.min.is_finite()
                && info.max.is_finite()
                && info.min <= info.max)
                .then(|| (info.id, value.clamp(info.min, info.max)))
        })
        .collect();
    if active {
        return Ok(bases);
    }
    let input: Vec<_> = bases
        .iter()
        .map(|(&id, &value)| WireEvent::new(0, WireEventKind::ParamValue { id, value }))
        .collect();
    plugin.flush_params(&input, &mut Vec::new());
    Ok(BTreeMap::new())
}

impl DirectDevice {
    pub(crate) fn is_running_from(&self, path: &std::path::Path) -> bool {
        !matches!(self.status, DeviceStatus::Crashed(_)) && self.session.is_from_bundle(path)
    }

    pub(crate) fn has_clap_presets_from(&self, path: &std::path::Path) -> bool {
        self.status == DeviceStatus::Ok && self.session.is_from_bundle(path)
    }

    pub(crate) fn signal_tap(&self, key: &str) -> Option<&crate::signal_taps::SignalTap> {
        self.session.signal_tap(key)
    }

    pub(crate) fn start(
        proof: VerifiedClap,
        role: DeviceRole,
        setup: ProcessorSetup,
        state: Option<SavedPluginState>,
        debounce: Duration,
    ) -> Result<(Self, DirectEngine, Option<SavedPluginState>), HostingError> {
        let mut host = DirectClap::load(proof)?;
        let (warning, inventory, sidechain) = host
            .try_control(|plugin| {
                let warning = state.as_ref().and_then(|state| {
                    load_saved_state(plugin, state, false)
                        .err()
                        .map(|error| error.to_string())
                });
                (
                    warning,
                    Inventory::read(plugin),
                    plugin.descriptor().sidechain,
                )
            })
            .ok_or(HostingError::WrongState("inactive CLAP instance is busy"))?;
        let (mut session, engine) = DirectSession::start(host, setup, role)?;
        // The engine does not own the processor yet, so this precedes processing and the
        // first poll's main-thread callbacks.
        let baseline = if state.is_none() {
            session
                .try_control(|plugin| plugin.save_state().ok())
                .flatten()
                .map(|state| Arc::<[u8]>::from(state).into())
        } else {
            None
        };
        let mut device = Self {
            latency: session.latency(),
            session,
            params: Vec::new(),
            assets: crate::device_assets::DeviceAssets::new(),
            markers: MarkerCache::default(),
            data: DataCache::default(),
            layout: None,
            values: BTreeMap::new(),
            pending_param_text: BTreeMap::new(),
            pending_value_text: BTreeMap::new(),
            base: BTreeMap::new(),
            last_state: state,
            state_warning: warning,
            note_names: Vec::new(),
            sidechain,
            status: DeviceStatus::Ok,
            pending_writes: BTreeMap::new(),
            unconfirmed_writes: BTreeSet::new(),
            edit_serials: BTreeMap::new(),
            reported_during_edit: BTreeSet::new(),
            pending_restore: None,
            pending_marker_edit: None,
            adopt_values: false,
            pending_preset: None,
            after_preset_writes: BTreeMap::new(),
            capture_preset: false,
            display: None,
            display_revision: None,
            display_wanted: std::sync::atomic::AtomicBool::new(false),
            macro_params: BTreeMap::new(),
            automated_params: BTreeMap::new(),
            released_automation: BTreeSet::new(),
            snapshot_due: None,
            macro_snapshot: None,
            user_edit: false,
            reported_load: None,
            debounce,
        };
        device.accept_inventory(inventory, true);
        Ok((device, engine, baseline))
    }

    fn accept_inventory(&mut self, inventory: Inventory, restored: bool) {
        let mut next_base = BTreeMap::new();
        for (&id, value) in &inventory.values {
            let plain = if restored {
                self.pending_writes.get(&id).copied().unwrap_or(value.value)
            } else if self.adopt_values
                && !self.automated_params.contains_key(&id)
                && !self.macro_params.contains_key(&id)
                && !self.unconfirmed_writes.contains(&id)
                && !self.pending_writes.contains_key(&id)
            {
                value.value
            } else {
                self.base.get(&id).copied().unwrap_or(value.value)
            };
            next_base.insert(id, plain);
        }
        self.pending_writes
            .retain(|id, _| next_base.contains_key(id));
        self.unconfirmed_writes
            .retain(|id| next_base.contains_key(id));
        self.edit_serials.retain(|id, _| next_base.contains_key(id));
        self.base = next_base;
        self.adopt_values = false;
        self.values = inventory.values;
        self.params = inventory.params;
        self.layout = inventory.layout;
        self.note_names = inventory.note_names;
    }

    pub(crate) fn report_metadata(id: DeviceId, events: &mut Vec<PluginManagerEvent>) {
        events.push(PluginManagerEvent::ParamsChanged { device: id });
        events.push(PluginManagerEvent::NoteNamesChanged { device: id });
    }

    pub(crate) fn report_warning(&self, id: DeviceId, events: &mut Vec<PluginManagerEvent>) {
        if let Some(reason) = &self.state_warning {
            events.push(PluginManagerEvent::StateRestoreFailed {
                device: id,
                message: reason.clone(),
                retained: true,
            });
        }
    }

    pub(crate) fn poll_waveform_markers(&mut self) {
        if self.status == DeviceStatus::Ok
            && self.pending_restore.is_none()
            && !self.capturing_state_with_parameter_bases()
            && self.pending_preset.is_none()
            && self.pending_marker_edit.is_none()
            && let Some(slot) = self.markers.poll()
        {
            self.markers
                .report(slot, self.session.waveform_markers(slot));
        }
    }

    fn fail_after_rollback(
        &mut self,
        device: DeviceId,
        message: &str,
        events: &mut Vec<PluginManagerEvent>,
    ) {
        self.session.stop_after_failed_restore();
        self.fail_preset_capture(device, message, events);
        self.status = DeviceStatus::Crashed(FailReason::LoadFailed(message.into()));
        events.push(PluginManagerEvent::StatusChanged {
            device,
            status: self.status.clone(),
        });
    }

    /// Reads the device data when a view asked for it and it may have changed.
    pub(crate) fn poll_device_data(&mut self) {
        if self.status == DeviceStatus::Ok
            && self.pending_restore.is_none()
            && self.pending_preset.is_none()
            && self.pending_marker_edit.is_none()
            && self
                .layout
                .as_ref()
                .is_some_and(|layout| layout.uses_device_data())
            && self.data.due()
        {
            let snapshot = self.session.device_data();
            self.data.report(snapshot, self.layout.as_deref());
        }
    }

    pub(crate) fn edit_waveform_markers(
        &mut self,
        device: DeviceId,
        slot: u32,
        request: Request,
        events: &mut Vec<PluginManagerEvent>,
    ) -> Result<(), EditStatus> {
        if self.is_editing_waveform_markers() || !self.can_edit_waveform_markers() {
            return Err(EditStatus::Unavailable);
        }
        self.markers.checked_edit(slot, request)?;
        self.start_capture(device, CaptureTarget::Markers { slot, request }, events)
    }

    /// Starts one captured device-data edit; its result arrives as
    /// [`PluginManagerEvent::DeviceDataEdited`].
    pub(crate) fn edit_device_data(
        &mut self,
        device: DeviceId,
        request: device_data::Request,
        events: &mut Vec<PluginManagerEvent>,
    ) -> Result<(), EditStatus> {
        if self.is_editing_waveform_markers() || !self.can_edit_waveform_markers() {
            return Err(EditStatus::Unavailable);
        }
        self.data
            .checked_edit(request.clone(), self.layout.as_deref())?;
        self.start_capture(device, CaptureTarget::Data(request), events)
    }

    fn start_capture(
        &mut self,
        device: DeviceId,
        target: CaptureTarget,
        events: &mut Vec<PluginManagerEvent>,
    ) -> Result<(), EditStatus> {
        let params = self
            .capture_parameters(target.scope())
            .ok_or(EditStatus::Unavailable)?;
        self.pending_marker_edit = Some(PendingMarkerEdit {
            target,
            params,
            deadline: Instant::now() + MARKER_EDIT_TIMEOUT,
        });
        self.poll_marker_edit(device, events);
        Ok(())
    }

    pub(crate) fn is_editing_waveform_markers(&self) -> bool {
        self.pending_marker_edit.is_some()
    }

    /// Cancels a pending captured edit and forgets the markers and data, which a restore or a
    /// preset replaces. Returns what the canceled edit targeted.
    pub(crate) fn invalidate_waveform_markers(&mut self) -> Option<CaptureScope> {
        let canceled = self
            .pending_marker_edit
            .take()
            .map(|edit| edit.target.scope());
        self.markers.invalidate();
        self.data.invalidate();
        canceled
    }

    fn can_edit_waveform_markers(&self) -> bool {
        self.can_snapshot()
            && self.pending_preset.is_none()
            && self.pending_restore.is_none()
            && !self.capturing_state_with_parameter_bases()
            && !self.assets.bindings_pending()
            && self.pending_writes.is_empty()
            && self.unconfirmed_writes.is_empty()
    }

    fn capture_parameters(&self, scope: CaptureScope) -> Option<CaptureParameters> {
        CaptureParameters::new(
            scope,
            &self.base,
            &self.automated_params,
            &self.macro_params,
            &self.params,
            self.layout.as_deref(),
            [],
        )
    }

    fn try_marker_edit(&mut self, edit: &PendingMarkerEdit) -> Option<EditResult> {
        if Instant::now() >= edit.deadline
            || !self.can_edit_waveform_markers()
            || self.capture_parameters(edit.target.scope()).as_ref() != Some(&edit.params)
        {
            return Some(EditResult::Rejected(EditStatus::Unavailable));
        }
        let expected = &edit.params.expected;
        match &edit.target {
            CaptureTarget::Markers { slot, request } => {
                let request = match self.markers.checked_edit(*slot, *request) {
                    Ok(request) => request,
                    Err(status) => return Some(EditResult::Rejected(status)),
                };
                self.session.try_control(|plugin| {
                    komponist_plugin_host::edit_waveform_marker_state(
                        plugin, *slot, request, expected,
                    )
                })
            }
            CaptureTarget::Data(request) => {
                let request = match self
                    .data
                    .checked_edit(request.clone(), self.layout.as_deref())
                {
                    Ok(request) => request,
                    Err(status) => return Some(EditResult::Rejected(status)),
                };
                self.session.try_control(|plugin| {
                    komponist_plugin_host::edit_device_data_state(plugin, &request, expected)
                })
            }
        }
    }

    fn poll_marker_edit(&mut self, device: DeviceId, events: &mut Vec<PluginManagerEvent>) {
        let Some(edit) = self.pending_marker_edit.take() else {
            return;
        };
        let Some(result) = self.try_marker_edit(&edit) else {
            // The audio processor won the control guard. Keep the original revision and
            // expected values for one attempt on the next host poll.
            self.pending_marker_edit = Some(edit);
            return;
        };
        if let EditResult::Failed {
            message,
            rollback_failed: true,
        } = &result
        {
            self.fail_after_rollback(device, message, events);
        }
        if !matches!(
            result,
            EditResult::Rejected(EditStatus::Invalid | EditStatus::Unchanged)
        ) {
            match edit.target {
                CaptureTarget::Markers { slot, .. } => self.markers.refresh(slot),
                CaptureTarget::Data(_) => {
                    // The reply carries the values: read them right away, also without a view.
                    let snapshot = self.session.device_data();
                    self.data.report(snapshot, self.layout.as_deref());
                }
            }
        }
        if matches!(result, EditResult::Applied { .. }) {
            self.user_edit = false;
            self.snapshot_due = None;
            self.adopt_values |= matches!(edit.target, CaptureTarget::Data(_));
        }
        let mut last_state = None;
        let result = CapturedEditResult::from_wire(result, edit.params.bases(), &mut last_state);
        if let Some(state) = last_state {
            self.last_state = Some(state);
        }
        events.push(match edit.target {
            CaptureTarget::Markers { slot, .. } => PluginManagerEvent::WaveformMarkersEdited {
                device,
                slot,
                result,
            },
            CaptureTarget::Data(_) => PluginManagerEvent::DeviceDataEdited { device, result },
        });
    }

    pub(crate) fn preview_waveform(&self, slot: u32, time: Option<f64>) {
        self.session.preview_waveform(slot, time);
    }

    /// Every frame: asks the device for its display revision and redraws on a new one, so a
    /// drag on a canvas target shows in the next frame.
    pub(crate) fn poll_display(&mut self) {
        // Only a canvas someone looks at is polled: its view asks for it every frame.
        if self
            .display_wanted
            .swap(false, std::sync::atomic::Ordering::Relaxed)
            && self.pending_restore.is_none()
            && self.status == DeviceStatus::Ok
            && self
                .layout
                .as_ref()
                .is_some_and(|layout| layout.has_canvas())
        {
            use komponist_plugin_contract::device_canvas::DisplayPoll;
            match self.session.device_display(self.display_revision) {
                Some(DisplayPoll::Unchanged) => {}
                Some(DisplayPoll::Updated { revision, list }) => {
                    self.display_revision = Some(revision);
                    self.display = Some(Arc::new(list));
                }
                Some(DisplayPoll::Rejected { revision }) => {
                    eprintln!("{}", crate::DISPLAY_REJECTED);
                    self.display_revision = Some(revision);
                    self.display = None;
                }
                // Keep what is drawn and ask again on the next poll.
                Some(DisplayPoll::Unavailable) => self.display_revision = None,
                None => {
                    self.display_revision = None;
                    self.display = None;
                }
            }
        }
    }

    pub(crate) fn prepare_asset_edit_state(
        &self,
        edits: &komponist_plugin_contract::device_assets::edit_state::Edits,
        state: Option<&[u8]>,
    ) -> komponist_plugin_contract::device_assets::edit_state::PreparedChange {
        self.session.prepare_asset_edit_state(edits, state)
    }

    pub(crate) fn poll_assets(&mut self, id: DeviceId, events: &mut Vec<PluginManagerEvent>) {
        if self.pending_restore.is_some()
            || self.pending_preset.is_some()
            || matches!(self.status, DeviceStatus::Crashed(_))
        {
            return;
        }
        if let Some(bindings) = self.assets.take_bindings() {
            let accepted = self.session.set_asset_bindings(&bindings);
            self.assets.report_bindings(accepted);
            if !accepted {
                events.push(crate::device_assets::binding_rejected(id));
            }
        }
        if self.assets.slots_due() {
            let (slots, file_slots, offline, edit_state) = self.session.asset_slots();
            self.assets
                .report_slots(slots, file_slots, offline, edit_state);
        }
        if let Some(request) = self.assets.offline_due() {
            let status = self.session.prepare_offline(request);
            self.assets.report_offline(request, status);
        }
    }

    pub(crate) fn queue_param_text(&mut self, request: u64, id: u32, text: String) {
        self.pending_param_text.insert(id, (request, text));
    }

    pub(crate) fn poll(&mut self, id: DeviceId, events: &mut Vec<PluginManagerEvent>) {
        self.service(id, events);
        if self.status == DeviceStatus::Ok
            && self.pending_restore.is_none()
            && !self.pending_param_text.is_empty()
            && let Some(parsed) = self.session.try_control(|plugin| {
                self.pending_param_text
                    .iter()
                    .map(|(&param_id, (request, text))| {
                        (*request, param_id, plugin.parse_param_text(param_id, text))
                    })
                    .collect::<Vec<_>>()
            })
        {
            self.pending_param_text.clear();
            for (request, param_id, value) in parsed {
                let value = self
                    .params
                    .iter()
                    .find(|param| param.id == param_id)
                    .and_then(|param| {
                        value.filter(|value| (param.min..=param.max).contains(value))
                    });
                events.push(PluginManagerEvent::ParamTextParsed {
                    device: id,
                    request,
                    id: param_id,
                    value,
                });
            }
        }
        if self.status == DeviceStatus::Ok
            && self.pending_restore.is_none()
            && !self.pending_value_text.is_empty()
            && let Some(texts) = self.session.try_control(|plugin| {
                self.pending_value_text
                    .iter()
                    .map(|(&id, &value)| (id, value, plugin.param_text(id, value)))
                    .collect::<Vec<_>>()
            })
        {
            self.pending_value_text.clear();
            let mut changed = false;
            for (param_id, value, text) in texts {
                if let Some(text) = text
                    && let Some(cached) = self.values.get_mut(&param_id)
                    && cached.value == value
                    && cached.text != text
                {
                    cached.text = text;
                    changed = true;
                }
            }
            if changed {
                events.push(PluginManagerEvent::ParamValuesChanged { device: id });
            }
        }
        self.poll_marker_edit(id, events);
        if self.snapshot_due.is_some_and(|due| Instant::now() >= due)
            && let Some(state) = self.capture()
        {
            events.push(PluginManagerEvent::StateSnapshot { device: id, state });
        }
    }

    pub(crate) fn service(&mut self, id: DeviceId, events: &mut Vec<PluginManagerEvent>) {
        if matches!(self.status, DeviceStatus::Crashed(_)) {
            return;
        }
        let polled = self.session.poll();
        events.extend(
            self.session
                .take_activation_logs()
                .into_iter()
                .map(|(level, message)| PluginManagerEvent::Log {
                    device: Some(id),
                    level,
                    message,
                }),
        );
        let observed = match polled {
            Ok(observed) => observed,
            Err(error) => {
                let message = error.to_string();
                if self.pending_preset.take().is_some() {
                    self.after_preset_writes.clear();
                    events.push(PluginManagerEvent::ClapPresetFailed {
                        device: id,
                        message: message.clone(),
                    });
                }
                self.fail_preset_capture(id, &message, events);
                self.status = DeviceStatus::Crashed(FailReason::LoadFailed(message));
                events.push(PluginManagerEvent::StatusChanged {
                    device: id,
                    status: self.status.clone(),
                });
                return;
            }
        };
        let status = if self.session.is_ready() {
            DeviceStatus::Ok
        } else {
            DeviceStatus::Loading
        };
        if self.status != status {
            self.status = status;
            events.push(PluginManagerEvent::StatusChanged {
                device: id,
                status: self.status.clone(),
            });
        }
        let latency = self.session.latency();
        if latency != self.latency {
            self.latency = latency;
            events.push(PluginManagerEvent::LatencyChanged {
                device: id,
                latency,
            });
        }
        let mut earlier_reports = Vec::new();
        if let Some(state) = self.pending_restore.as_ref()
            && let Some((result, inventory)) = self.session.replace_state(|plugin| {
                earlier_reports = plugin
                    .clap_presets()
                    .map(|presets| presets.take_reports())
                    .unwrap_or_default();
                // The document restore is newer than these reports. A failed plugin load can
                // have changed opaque state and still leaves the document state authoritative.
                earlier_reports.retain(|report| matches!(report, PresetReport::Failed { .. }));
                let result = load_saved_state(plugin, state, true);
                let inventory = Inventory::read(plugin);
                ((result, inventory), true)
            })
        {
            self.last_state = self.pending_restore.take();
            self.assets.finish_restore();
            let bases = match result {
                Ok(bases) => {
                    self.state_warning = None;
                    bases
                }
                Err(error) => {
                    self.state_warning = Some(error.to_string());
                    BTreeMap::new()
                }
            };
            self.report_warning(id, events);
            // The restored bases reach the processor with the next block, like a user edit.
            // Automation and macros drive their targets again after `StateApplied`; their
            // bases stay host-side so a late base cannot overwrite the reasserted value.
            let (driven, queued): (BTreeMap<_, _>, BTreeMap<_, _>) =
                bases.into_iter().partition(|(param, _)| {
                    self.automated_params.contains_key(param)
                        || self.macro_params.contains_key(param)
                });
            self.unconfirmed_writes.extend(queued.keys().copied());
            self.pending_writes.extend(queued);
            self.accept_inventory(inventory, true);
            for (param, value) in driven {
                if let Some(base) = self.base.get_mut(&param) {
                    *base = value;
                }
            }
            for (param, value) in self.pending_writes.clone() {
                self.preview_param(param, value);
            }
            Self::report_metadata(id, events);
            if self.state_warning.is_none() {
                events.push(PluginManagerEvent::StateApplied { device: id });
            }
        }
        self.service_preset(id, events);
        if self.capture_preset
            && self.pending_preset.is_none()
            && self.pending_restore.is_none()
            && self.pending_marker_edit.is_none()
            && self.pending_writes.is_empty()
            && self.unconfirmed_writes.is_empty()
            && let Some(result) = self
                .session
                .try_control(|plugin| plugin.save_preset_state())
        {
            self.capture_preset = false;
            events.push(PluginManagerEvent::ClapPresetCaptured {
                device: id,
                result: result.map_err(|error| error.to_string()),
            });
        }
        if self.pending_restore.is_none() {
            self.pending_writes.retain(|&param, value| {
                !self
                    .session
                    .set_param(param, *value, self.edit_serials.get(&param).copied())
            });
        }
        let metadata = self.session.refresh_metadata(|plugin, pending| {
            if pending & notification_bits::PARAMS_CHANGED != 0 {
                MetadataUpdate::Inventory(Inventory::read(plugin))
            } else {
                MetadataUpdate::NoteNames(plugin.note_names())
            }
        });
        match metadata {
            Some(MetadataUpdate::Inventory(inventory)) => {
                self.accept_inventory(inventory, false);
                Self::report_metadata(id, events);
            }
            Some(MetadataUpdate::NoteNames(note_names)) => {
                self.note_names = note_names;
                events.push(PluginManagerEvent::NoteNamesChanged { device: id });
            }
            None => {}
        }
        if self.pending_restore.is_none() {
            self.refresh_reported_load(id, events);
            self.report_presets(id, events, earlier_reports);
        }
        if observed.has(notification_bits::STATE_DIRTY) {
            self.user_edit = true;
            self.snapshot_due = Some(Instant::now() + self.debounce);
            self.data.mark_dirty();
        }
    }

    /// Preset loads the plugin reported on its own (CLAP preset-load): the selection for the
    /// app and a snapshot of the state the plugin loaded.
    /// Takes the values a load the plugin reported as the new bases, keeping edits sent after it;
    /// retried on the next poll while an engine worker holds the instance.
    fn refresh_reported_load(&mut self, device: DeviceId, events: &mut Vec<PluginManagerEvent>) {
        let Some(load_epoch) = self.reported_load else {
            return;
        };
        if self.pending_restore.is_some() || self.pending_preset.is_some() {
            return;
        }
        let values = self.session.try_read_preset_values(|plugin, delivered| {
            let inventory = Inventory::read(plugin);
            let settled: Vec<_> = self
                .edit_serials
                .iter()
                .filter_map(|(&id, &serial)| {
                    let delivery = delivered.get(&id)?.as_ref()?;
                    let driven = matches!(self.automated_params.get(&id), Some(Some(_)))
                        || self.macro_params.contains_key(&id);
                    let settled = inventory.values.contains_key(&id)
                        && delivery.settles_at(serial, load_epoch, driven);
                    settled.then_some(id)
                })
                .collect();
            (inventory, settled)
        });
        if let Some((inventory, settled)) = values {
            self.reported_load = None;
            for id in settled {
                self.edit_serials.remove(&id);
                self.unconfirmed_writes.remove(&id);
            }
            let previous = std::mem::take(&mut self.base);
            self.accept_inventory(inventory, true);
            for (&id, value) in &mut self.base {
                let driven = matches!(self.automated_params.get(&id), Some(Some(_)))
                    || self.macro_params.contains_key(&id)
                    || self.unconfirmed_writes.contains(&id);
                if driven && let Some(base) = previous.get(&id) {
                    *value = *base;
                }
            }
            Self::report_metadata(device, events);
        }
    }

    fn report_presets(
        &mut self,
        device: DeviceId,
        events: &mut Vec<PluginManagerEvent>,
        earlier: Vec<PresetReport>,
    ) {
        for report in earlier
            .into_iter()
            .chain(self.session.take_preset_reports())
        {
            match report {
                PresetReport::Loaded {
                    source,
                    startup,
                    epoch,
                } => {
                    if !startup {
                        // The plugin replaced its state: a stored state that failed to load no
                        // longer matters, the loaded values are the new bases, and the snapshot
                        // follows.
                        self.state_warning = None;
                        self.reported_load = Some(epoch);
                        self.refresh_reported_load(device, events);
                        self.user_edit = true;
                        self.snapshot_due = Some(Instant::now() + self.debounce);
                        self.data.mark_dirty();
                    }
                    events.push(PluginManagerEvent::ClapPresetReported {
                        device,
                        source,
                        startup,
                    });
                }
                PresetReport::Failed { message, .. } => {
                    events.push(PluginManagerEvent::ClapPresetFailed { device, message });
                }
            }
        }
    }

    fn fail_preset_capture(
        &mut self,
        device: DeviceId,
        message: &str,
        events: &mut Vec<PluginManagerEvent>,
    ) {
        if std::mem::take(&mut self.capture_preset) {
            events.push(PluginManagerEvent::ClapPresetCaptured {
                device,
                result: Err(message.into()),
            });
        }
    }

    pub(crate) fn is_capturing_clap_preset(&self) -> bool {
        self.capture_preset
    }

    pub(crate) fn capture_clap_preset(&mut self) -> bool {
        if self.status != DeviceStatus::Ok
            || self.capture_preset
            || self.pending_preset.is_some()
            || self.pending_restore.is_some()
        {
            return false;
        }
        self.capture_preset = true;
        true
    }

    pub(crate) fn load_clap_preset(&mut self, preset: PresetLoad) -> bool {
        if self.status != DeviceStatus::Ok
            || self.pending_preset.is_some()
            || self.pending_restore.is_some()
            || self.capture_preset
            || self.is_editing_waveform_markers()
        {
            return false;
        }
        self.markers.invalidate();
        self.assets.begin_restore();
        self.pending_preset = Some((preset, Instant::now() + Duration::from_secs(2)));
        true
    }

    pub(crate) fn is_loading_clap_preset(&self) -> bool {
        self.pending_preset.is_some()
    }

    /// Persistent edits that must take the epoch-ordered control queue instead of the render
    /// path: during a preset load or a restore, and for devices that edit waveform markers
    /// (restored bases reach the processor on that queue too, as in the bridge).
    pub(crate) fn requires_control_param_edit(&self) -> bool {
        self.pending_preset.is_some()
            || self.pending_restore.is_some()
            || self
                .layout
                .as_deref()
                .is_some_and(crate::captured_edit::has_captured_edits)
    }

    fn service_preset(&mut self, device: DeviceId, events: &mut Vec<PluginManagerEvent>) {
        let Some((preset, deadline)) = self.pending_preset.as_ref() else {
            return;
        };
        enum PresetLoadError {
            TimedOut,
            Apply(ClapPresetApplyError),
        }

        let result = if Instant::now() >= *deadline {
            Err(PresetLoadError::TimedOut)
        } else {
            if self.status != DeviceStatus::Ok || !self.pending_writes.is_empty() {
                return;
            }
            let base = &self.base;
            let automated = &self.automated_params;
            let macros = &self.macro_params;
            let unconfirmed = &self.unconfirmed_writes;
            let Some(Some(result)) = self.session.replace_state(|plugin| {
                // Check delivery and capture under the same processing guard.
                if unconfirmed.iter().any(|id| {
                    let expected = automated
                        .get(id)
                        .copied()
                        .flatten()
                        .or_else(|| macros.get(id).copied())
                        .or_else(|| base.get(id).copied());
                    expected.is_some_and(|expected| {
                        !plugin.param_value(*id).is_some_and(|actual| {
                            (actual - expected).abs() <= 1e-6 * expected.abs().max(1.0)
                        })
                    })
                }) {
                    return (None, false);
                }
                let result = plugin.apply_clap_preset(preset);
                let replaced = matches!(
                    &result,
                    Ok(_) | Err(ClapPresetApplyError::RollbackFailed { .. })
                );
                (
                    Some(result.map(|state| (state, Inventory::read(plugin)))),
                    replaced,
                )
            }) else {
                return;
            };
            result.map_err(PresetLoadError::Apply)
        };
        let source = match self.pending_preset.take() {
            Some((PresetLoad::Discovered(preset), _)) => Some(preset.source),
            _ => None,
        };
        self.assets.finish_restore();
        match result {
            Ok(((before, after), inventory)) => {
                let state: Arc<[u8]> = after.into();
                self.last_state = Some(state.clone().into());
                self.state_warning = None;
                self.unconfirmed_writes.clear();
                self.edit_serials.clear();
                self.released_automation.clear();
                self.snapshot_due = None;
                self.user_edit = false;
                self.reported_load = None;
                self.accept_inventory(inventory, true);
                Self::report_metadata(device, events);
                events.push(PluginManagerEvent::ClapPresetLoaded {
                    device,
                    source,
                    previous_state: before.into(),
                    state,
                });
            }
            Err(PresetLoadError::TimedOut) => {
                events.push(PluginManagerEvent::ClapPresetFailed {
                    device,
                    message: "timed out waiting for preceding parameter edits".into(),
                });
            }
            Err(PresetLoadError::Apply(error)) => {
                let message = error.to_string();
                if matches!(error, ClapPresetApplyError::RollbackFailed { .. }) {
                    self.fail_after_rollback(device, &message, events);
                }
                events.push(PluginManagerEvent::ClapPresetFailed { device, message });
            }
        }
        let later_writes = std::mem::take(&mut self.after_preset_writes);
        if !matches!(self.status, DeviceStatus::Crashed(_)) {
            for (id, (value, serial)) in later_writes {
                self.set_param_edit(id, value, serial);
            }
        }
    }

    pub(crate) fn set_render_mode(
        &mut self,
        id: DeviceId,
        mode: RenderMode,
        events: &mut Vec<PluginManagerEvent>,
    ) {
        self.session.set_render_mode(mode);
        if !self.session.is_ready() && self.status == DeviceStatus::Ok {
            self.status = DeviceStatus::Loading;
            events.push(PluginManagerEvent::StatusChanged {
                device: id,
                status: DeviceStatus::Loading,
            });
        }
    }

    pub(crate) fn retired(&mut self) -> bool {
        self.session.retired()
    }

    fn param_edit_value(&self, id: u32, value: f64) -> Option<f64> {
        (value.is_finite() && self.base.contains_key(&id)).then(|| {
            self.params
                .iter()
                .find(|param| param.id == id && param.step_count != 0)
                .map_or(value, |param| crate::params::param_info(param).snap(value))
        })
    }

    pub(crate) fn edited_param(&mut self, id: u32, value: f64) -> bool {
        let Some(value) = self.param_edit_value(id, value) else {
            return false;
        };
        if self.edit_serials.contains_key(&id) && !self.macro_params.contains_key(&id) {
            // The engine hands the report on after the block that produced it, which can precede
            // a host edit of the same control the plugin has not been confirmed to receive
            // (#478). Keep expecting the host's edit; the capture that confirms it takes the
            // plugin's value, the edit's or a later change the plugin made itself.
            self.reported_during_edit.insert(id);
            self.user_edit = true;
            self.snapshot_due = Some(Instant::now() + self.debounce);
            self.data.mark_dirty();
            return true;
        }
        self.record_param_edit(id, value, None);
        true
    }

    pub(crate) fn edited_param_on_render(
        &mut self,
        id: u32,
        value: f64,
        serial: NonZeroU32,
    ) -> bool {
        let Some(value) = self.param_edit_value(id, value) else {
            return false;
        };
        self.record_param_edit(id, value, Some(serial));
        true
    }

    fn record_param_edit(&mut self, id: u32, value: f64, serial: Option<NonZeroU32>) {
        self.preview_param(id, value);
        if !self.macro_params.contains_key(&id) {
            if let Some(serial) = serial {
                self.edit_serials.insert(id, serial);
            } else if self.base.get(&id) != Some(&value) {
                self.edit_serials.remove(&id);
            }
            if self.pending_restore.is_some() {
                self.pending_writes.insert(id, value);
            }
            self.base.insert(id, value);
            self.released_automation.remove(&id);
            self.unconfirmed_writes.insert(id);
            self.state_warning = None;
            self.user_edit = true;
            self.snapshot_due = Some(Instant::now() + self.debounce);
            self.data.mark_dirty();
        }
    }

    pub(crate) fn preview_param(&mut self, id: u32, value: f64) {
        if let Some(previous) = self.values.get_mut(&id)
            && previous.value != value
        {
            previous.value = value;
            previous.text.clear();
            if self
                .layout
                .as_ref()
                .and_then(|layout| layout.parameter_display(id))
                .is_some_and(|display| display.plugin_text)
            {
                self.pending_value_text.insert(id, value);
            }
        }
    }

    pub(crate) fn set_param_edit(&mut self, id: u32, requested: f64, serial: NonZeroU32) {
        let Some(value) = self.param_edit_value(id, requested) else {
            return;
        };
        if self.pending_preset.is_some() {
            self.preview_param(id, value);
            self.after_preset_writes.insert(id, (requested, serial));
        } else {
            self.record_param_edit(id, value, Some(serial));
            self.pending_writes.insert(id, value);
        }
    }

    pub(crate) fn set_automated_params(&mut self, params: BTreeMap<u32, Option<f64>>) {
        // SetProgram and the base-value restore arrive on the audio thread asynchronously.
        self.released_automation.extend(
            self.automated_params
                .keys()
                .filter(|id| !params.contains_key(id))
                .copied(),
        );
        self.released_automation
            .retain(|id| !params.contains_key(id));
        self.automated_params = params;
    }

    pub(crate) fn set_macro_params(&mut self, values: BTreeMap<u32, f64>) {
        if self.macro_params == values {
            return;
        }
        let previous = std::mem::replace(&mut self.macro_params, values);
        // A newly mapped parameter takes its persistent value from the macro.
        self.unconfirmed_writes
            .retain(|id| !self.macro_params.contains_key(id));
        self.edit_serials
            .retain(|id, _| self.unconfirmed_writes.contains(id));
        for (id, value) in previous {
            if !self.macro_params.contains_key(&id) && self.base.contains_key(&id) {
                self.base.insert(id, value);
                self.user_edit = true;
            }
        }
        self.snapshot_due = Some(Instant::now() + self.debounce);
    }

    pub(crate) fn is_macro_snapshot(&self, state: &Arc<[u8]>) -> bool {
        self.macro_snapshot
            .as_ref()
            .is_some_and(|value| value.ptr_eq(&Arc::downgrade(state)))
    }

    pub(crate) fn set_state(&mut self, state: SavedPluginState) -> Option<CaptureScope> {
        let canceled = self.invalidate_waveform_markers();
        self.adopt_values = false;
        self.assets.begin_restore();
        self.pending_preset = None;
        self.after_preset_writes.clear();
        self.pending_restore = Some(state);
        self.reported_load = None;
        self.pending_writes.clear();
        self.unconfirmed_writes.clear();
        self.edit_serials.clear();
        self.reported_during_edit.clear();
        self.released_automation.clear();
        self.snapshot_due = None;
        self.user_edit = false;
        canceled
    }

    pub(crate) fn state_for_reload(&self) -> Option<SavedPluginState> {
        self.pending_restore
            .clone()
            .or_else(|| self.last_state.clone())
    }

    pub(crate) fn request_state(&mut self) {
        if self.state_warning.is_none() {
            self.snapshot_due = Some(Instant::now());
        }
    }

    pub(crate) fn snapshot_capture_pending(&self) -> bool {
        self.needs_snapshot() || self.state_warning.is_none() && self.snapshot_due.is_some()
    }

    /// The restored bases must reach the document before a marker edit can supersede capture.
    fn capturing_state_with_parameter_bases(&self) -> bool {
        self.last_state
            .as_ref()
            .is_some_and(|state| !state.parameter_bases.is_empty())
            && self.snapshot_capture_pending()
    }

    pub(crate) fn is_current_param_snapshot(&self, state: &Arc<[u8]>) -> bool {
        !self.needs_snapshot()
            && !self.is_macro_snapshot(state)
            && self
                .last_state
                .as_ref()
                .is_some_and(|last| Arc::ptr_eq(&last.bytes, state))
    }

    pub(crate) fn needs_snapshot(&self) -> bool {
        self.user_edit
            || self.pending_restore.is_some()
            || self.pending_marker_edit.is_some()
            || self.pending_preset.is_some()
    }

    pub(crate) fn awaits_snapshot(&self) -> bool {
        self.can_snapshot()
            || !matches!(self.status, DeviceStatus::Crashed(_)) && self.needs_snapshot()
    }

    pub(crate) fn can_snapshot(&self) -> bool {
        self.state_warning.is_none() && self.status == DeviceStatus::Ok
    }

    pub(crate) fn capture(&mut self) -> Option<SavedPluginState> {
        if !self.can_snapshot()
            || self.reported_load.is_some()
            || self.pending_restore.is_some()
            || self.pending_marker_edit.is_some()
            || self.pending_preset.is_some()
            || !self.pending_writes.is_empty()
        {
            return None;
        }
        let base = &self.base;
        let macros = &self.macro_params;
        let automated = &self.automated_params;
        let unconfirmed = &self.unconfirmed_writes;
        let released = &self.released_automation;
        let edit_serials = &self.edit_serials;
        let reported = &self.reported_during_edit;
        let (state, corrections, adopted) = self
            .session
            .try_read_preset_values(|plugin, delivered| {
                // Matching live values alone do not prove delivery: a same-value edit may
                // still be queued for retry after this capture releases the guard.
                if edit_serials.iter().any(|(id, &serial)| {
                    !delivered
                        .get(id)
                        .copied()
                        .flatten()
                        .is_some_and(|last| last.confirms(serial))
                }) {
                    return None;
                }
                let mut corrections = BTreeMap::new();
                let mut adopted = Vec::new();
                for (&id, &base) in base {
                    let expected = automated
                        .get(&id)
                        .copied()
                        .flatten()
                        .or_else(|| macros.get(&id).copied())
                        .unwrap_or(base);
                    let actual = plugin.param_value(id)?;
                    if !actual.is_finite() || !expected.is_finite() {
                        return None;
                    }
                    if (actual - expected).abs() <= 1e-6 * expected.abs().max(1.0) {
                        continue;
                    }
                    if reported.contains(&id)
                        && edit_serials.contains_key(&id)
                        && !automated.contains_key(&id)
                        && !macros.contains_key(&id)
                    {
                        // The host's edit arrived (checked above), and the plugin changed the
                        // value since and reported it: its value is the new base.
                        adopted.push((id, actual));
                        continue;
                    }
                    // Do not acknowledge a persistent hand edit until the processor received
                    // it. Differences on playback-owned parameters have an authoritative base
                    // that the project stores next to the opaque state.
                    if unconfirmed.contains(&id)
                        || !(automated.contains_key(&id)
                            || macros.contains_key(&id)
                            || released.contains(&id))
                    {
                        return None;
                    }
                    corrections.insert(id, expected);
                }
                if corrections.len() > MAX_STATE_PARAMETER_BASES {
                    return None;
                }
                Some((plugin.save_state().ok()?, corrections, adopted))
            })
            .flatten()?;
        let captured = SavedPluginState {
            bytes: state.into(),
            parameter_bases: corrections,
        };
        for (id, value) in adopted {
            self.base.insert(id, value);
            self.preview_param(id, value);
        }
        self.reported_during_edit.clear();
        self.unconfirmed_writes.clear();
        self.edit_serials.clear();
        self.macro_snapshot = (!self.user_edit && !self.macro_params.is_empty())
            .then(|| Arc::downgrade(&captured.bytes));
        self.user_edit = false;
        self.snapshot_due = None;
        self.last_state = Some(captured.clone());
        Some(captured)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bundled_devices::BundledClap;
    use std::path::Path;

    #[test]
    fn preset_timeout_replays_deferred_parameter_edits() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/test-plugins")
            .join(std::env::consts::OS)
            .join("headless-bundles");
        let digest_file = root.join("manifest.sha256");
        if !digest_file.is_file() {
            assert_ne!(
                std::env::var_os("KOMPONIST_REQUIRE_FIXTURES").as_deref(),
                Some(std::ffi::OsStr::new("1")),
                "required bundled device fixtures are missing"
            );
            eprintln!("build the bundled device fixtures with scripts/build-test-plugins.sh");
            return;
        }
        let cache = tempfile::tempdir().unwrap();
        let digest = std::fs::read_to_string(digest_file).unwrap();
        let bundles =
            BundledClap::open_fixture(&root.join("bundled-devices"), cache.path(), digest.trim())
                .unwrap();
        let (path, id) = bundles
            .bundle_entries()
            .find(|(_, id)| *id == "org.klang-studio.komponist.eq")
            .unwrap();
        let proof = bundles.verify(path, id).unwrap().unwrap();
        let (mut device, _engine, _) = DirectDevice::start(
            proof,
            DeviceRole::Effect,
            ProcessorSetup {
                sample_rate: 48_000.0,
                max_block: 64,
            },
            None,
            Duration::ZERO,
        )
        .unwrap();
        let param = device
            .params
            .iter()
            .find(|param| {
                param.step_count == 0
                    && param.min < param.max
                    && device.base.contains_key(&param.id)
            })
            .unwrap();
        let id = param.id;
        let value = param.min.midpoint(param.max);
        let serial = NonZeroU32::MIN;
        assert!(device.load_clap_preset(PresetLoad::UserState(Vec::new())));
        device.set_param_edit(id, value, serial);
        assert_eq!(device.after_preset_writes.get(&id), Some(&(value, serial)));
        assert!(!device.pending_writes.contains_key(&id));
        // Expire the request deterministically without waiting for the control-path timeout.
        device.pending_preset.as_mut().unwrap().1 = Instant::now();

        let mut events = Vec::new();
        device.service_preset(DeviceId(1), &mut events);
        assert!(matches!(
            events.as_slice(),
            [PluginManagerEvent::ClapPresetFailed { device: DeviceId(1), message }]
                if message == "timed out waiting for preceding parameter edits"
        ));
        assert!(!device.is_loading_clap_preset());
        assert!(device.after_preset_writes.is_empty());
        assert_eq!(device.pending_writes.get(&id), Some(&value));
        assert_eq!(device.base.get(&id), Some(&value));
        assert_eq!(device.edit_serials.get(&id), Some(&serial));
    }

    #[test]
    fn adopted_values_keep_a_users_unconfirmed_edit() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/test-plugins")
            .join(std::env::consts::OS)
            .join("headless-bundles");
        let digest_file = root.join("manifest.sha256");
        if !digest_file.is_file() {
            assert_ne!(
                std::env::var_os("KOMPONIST_REQUIRE_FIXTURES").as_deref(),
                Some(std::ffi::OsStr::new("1")),
                "required bundled device fixtures are missing"
            );
            eprintln!("build the bundled device fixtures with scripts/build-test-plugins.sh");
            return;
        }
        let cache = tempfile::tempdir().unwrap();
        let digest = std::fs::read_to_string(digest_file).unwrap();
        let bundles =
            BundledClap::open_fixture(&root.join("bundled-devices"), cache.path(), digest.trim())
                .unwrap();
        let (path, id) = bundles
            .bundle_entries()
            .find(|(_, id)| *id == "org.klang-studio.komponist.eq")
            .unwrap();
        let proof = bundles.verify(path, id).unwrap().unwrap();
        let (mut device, _engine, _) = DirectDevice::start(
            proof,
            DeviceRole::Effect,
            ProcessorSetup {
                sample_rate: 48_000.0,
                max_block: 64,
            },
            None,
            Duration::ZERO,
        )
        .unwrap();
        let mut continuous = device
            .params
            .iter()
            .filter(|param| param.step_count == 0 && param.min < param.max)
            .map(|param| (param.id, param.min.midpoint(param.max)));
        let (edited, edited_value) = continuous.next().unwrap();
        let (owned, owned_value) = continuous.next().unwrap();
        // A user edit the device has not confirmed yet, then a device-data edit that set the
        // device's own parameters (#421).
        device.set_param_edit(edited, edited_value, NonZeroU32::MIN);
        device.adopt_values = true;
        // The inventory read still has the device's value from before the user's edit.
        let mut values = device.values.clone();
        let stale = device.params.iter().find(|p| p.id == edited).unwrap().min;
        assert_ne!(stale, edited_value);
        values.get_mut(&edited).unwrap().value = stale;
        values.get_mut(&owned).unwrap().value = owned_value;
        let inventory = Inventory {
            params: device.params.clone(),
            values,
            layout: device.layout.clone(),
            note_names: Vec::new(),
        };
        device.accept_inventory(inventory, false);
        assert_eq!(
            device.base.get(&owned),
            Some(&owned_value),
            "the device's own value"
        );
        assert_eq!(
            device.base.get(&edited),
            Some(&edited_value),
            "the user's edit stays"
        );
        assert!(!device.adopt_values);
    }
}
