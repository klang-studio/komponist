//! Undoable device parameters and plugin states (owner decision 2026-11-15).
//!
//! Every change of a device's state is a tracked edit of the document, so Strg Z reverts a knob,
//! a sample link or a plugin's own edit like anything else:
//!
//! - **hexa and the internal devices** (EQ, Delay, Hall, Limiter, presse, volt, Arpeggiator,
//!   Tonleiter, Sampler): `PluginAction::SetParam` writes the value into the device state and
//!   sends it to the running processor as `Command::SetParam`. The processor already has the
//!   value, so the app does not run [`EngineSync::sync_device_states`] for it: the change goes
//!   through the engine's fast path, which also defers the recompile to the gesture's end. Undo,
//!   redo, a cancelled gesture, presets and pastes do follow the document that way, again as
//!   `SetParam`s of the values that differ, so a sounding hexa note goes on (#19); only a hexa
//!   change no card parameter reaches (most presets) gives hexa a fresh processor.
//! - **Gestures:** the view brackets a drag or a burst of wheel notches in
//!   `PluginAction::BeginParamGesture` … `Edit(EndGesture)`
//!   ([`crate::views::gesture::gesture_actions`]), so it is one undo step named after the parameter
//!   („Cutoff ändern“); a click, a key step, a text entry, a reset or a dropdown choice is a
//!   step of its own. Esc cancels the gesture and the device goes back to the value it had
//!   ([`App::cancel_gesture`]). A sample load is one step as well, however many values it resets.
//! - **Bridged plugins:** the card's `SetParam` goes over the control socket
//!   ([`komponist_session::device_host::ParameterHost::set_param`]); the document learns the new state from the
//!   plugin's *snapshot*, which arrives debounced after the turn (or at once, when the gesture
//!   ends: [`App::end_gesture`] asks for it). The same snapshots carry the edits made in the
//!   plugin's own GUI. They are tracked ([`App::store_snapshot`]) and **coalesced**: snapshots of
//!   one device that follow each other within [`COALESCE`] amend one undo step, labelled after
//!   the last card parameter turned („Cutoff ändern“) or „<Plugin>: Zustand ändern“; turns inside
//!   a card gesture name it after the gesture („Chip ändern“ for a choice that sets four more
//!   parameters). A card gesture that starts before the snapshot of earlier card edits arrived
//!   first puts their values into the preceding step as host-owned bases, so the next snapshot,
//!   which holds both, cannot merge them into one step (#496). A snapshot
//!   during a card gesture of the same device joins the gesture's step; one that arrives during
//!   another gesture (a fader drag, a recording) waits for its end. A snapshot equal to the stored
//!   state is skipped, so closing a GUI without edits leaves the document clean.
//! - **Baseline:** a bridged device that comes up without a state in the document is asked for
//!   one ([`App::device_up`]); the answer is kept aside, not stored. Undoing the first edit goes
//!   back to "no state", and the plugin then gets the baseline; a snapshot equal to it is not an
//!   edit.
//! - **Echo of an undo:** undo, redo or a preset hands a bridged plugin its state (`SetState`),
//!   and a plugin may answer with a snapshot whose bytes differ though nothing changed. Snapshots
//!   of that device within [`ECHO_QUIET`] after such a hand-over are stored outside the history,
//!   in the current root only ([`App::store_root_state`]): the other undo and redo steps keep
//!   their own states (#86). A real edit that fast is not undoable.
//!
//! - **Loaded preset:** the device keeps the preset it last loaded through CLAP preset-load
//!   ([`komponist_model::Device::preset`]). A load the host requested enters the document with its
//!   state as one step; a load the plugin reports itself waits for the plugin's next snapshot and
//!   enters with it as one step (after an unrelated gesture, like other snapshots). The preset a plugin reports while it starts is no step: a device
//!   without a recorded preset takes it in the current root only; a recorded one stays. The first parameter edit after a load (card, text entry, the
//!   plugin's GUI) marks the preset as modified at once: inside the device's own gesture, or as the
//!   edit's step, which the plugin's snapshot of the edit then amends like after a gesture; during
//!   an unrelated gesture the mark waits for its end with the edit's state. Undo takes the mark
//!   back with the edit.
//!
//! Still outside the history: transport settings, the baseline of a bridged device taken for the
//! file (root only, like the echo), and sample paths rewritten for the file being saved, which
//! every step gets from its own state (`crate::project_assets`, `Document::rewrite_untracked`).

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;
use std::time::{Duration, Instant};

use komponist_engine::Command;
use komponist_model::automation::AutomationTarget;
use komponist_model::edits;
use komponist_model::macros::MAX_MAPPINGS;
use komponist_model::project::SavedPluginState;
use komponist_model::{DeviceId, DevicePreset, Project, TrackId};
use komponist_plugin_contract::clap_presets::ClapPresetSource;

use crate::app::App;
use crate::undo_label;

/// Snapshots of a device that arrive within this time of the last one amend its undo step.
pub const COALESCE: Duration = Duration::from_secs(1);

// A lost plugin reply must not leave a project operation waiting indefinitely.
const PARAM_TEXT_TIMEOUT: Duration = Duration::from_secs(2);

/// Snapshots of a bridged device within this time after the document handed it a state are the
/// plugin's echo and stay out of the history.
pub const ECHO_QUIET: Duration = Duration::from_secs(2);

/// Added to the window after a card gesture: the bridge's debounced snapshot of its last turns.
const SNAPSHOT_SLACK: Duration = Duration::from_millis(500);

/// A card parameter turned this long ago still names the snapshot step that follows it.
const TURN_LABEL: Duration = Duration::from_secs(5);

/// What the app remembers to group device changes into undo steps (module docs).
#[derive(Debug)]
pub(crate) struct ParamUndo {
    /// How long snapshots of one device amend one step ([`COALESCE`]; tests shorten it).
    window: Duration,
    next_text_edit: u64,
    text_edits: HashMap<(DeviceId, u32), PendingTextEdit>,
    /// The device of the open parameter gesture, and the parameter it opened for.
    gesture_device: Option<DeviceId>,
    /// The tag of the open gesture, if its control gave one.
    gesture_token: Option<crate::actions::GestureToken>,
    /// The undo label of the open parameter gesture: it names the snapshot step of a bridged
    /// device's turns inside it, however many parameters the gesture set (#496).
    gesture_label: Option<String>,
    /// Bridged devices a parameter was turned on inside the open gesture.
    gesture_bridged: BTreeSet<DeviceId>,
    /// Bridges that receive macro-driven parameter values during this gesture.
    macro_gesture: BTreeSet<DeviceId>,
    /// Recently closed macro gestures to which a verified macro snapshot can still be attached.
    macro_steps: HashMap<DeviceId, (u64, Instant)>,
    /// The label and time of the last card parameter turned on a bridged device.
    turned: HashMap<DeviceId, (String, Instant)>,
    /// The undo step the last snapshot of a device made, and when it was last amended.
    steps: HashMap<DeviceId, (u64, Instant)>,
    /// Bridged devices whose card gesture ended before any snapshot made its step: the step the
    /// next snapshot makes counts as amended at this time at the earliest, so the plugin's
    /// debounced snapshot of the same turns still joins it ([`SNAPSHOT_SLACK`]).
    tails: HashMap<DeviceId, Instant>,
    /// Until when snapshots of a device are the echo of a state the document handed it.
    echo: HashMap<DeviceId, Instant>,
    /// Device edits that cannot yet enter another gesture's undo step.
    deferred: Vec<DeferredPluginEdit>,
    live_edit_revision: u64,
    live_device_edits: HashMap<DeviceId, u64>,
    /// Bridged devices whose first snapshot is asked for as a baseline (their document state is
    /// still `None`).
    awaiting: BTreeSet<DeviceId>,
    /// What a bridged device held before its state entered the document: undoing back to "no
    /// state" hands the plugin this.
    pub(crate) baseline: HashMap<DeviceId, SavedPluginState>,
    /// The undo label of the device-data edit in flight per device (#424).
    pub(crate) data_labels: HashMap<DeviceId, String>,
}

/// A deferred live-device transaction. A reported load starts a new transaction and receives
/// its matching snapshot. An ordinary transaction accumulates edits since its latest snapshot.
#[derive(Clone, Debug)]
pub struct DeferredPluginEdit {
    device: DeviceId,
    state: Option<SavedPluginState>,
    preset: Option<ClapPresetSource>,
    label: Option<String>,
    bases: BTreeMap<u32, f64>,
    baseline: Option<SavedPluginState>,
}

impl DeferredPluginEdit {
    #[cfg(test)]
    pub(crate) fn snapshot(device: DeviceId, state: SavedPluginState) -> Self {
        Self {
            device,
            state: Some(state),
            preset: None,
            label: None,
            bases: BTreeMap::new(),
            baseline: None,
        }
    }

    fn ordinary(device: DeviceId) -> Self {
        Self {
            device,
            state: None,
            preset: None,
            label: None,
            bases: BTreeMap::new(),
            baseline: None,
        }
    }

    pub(crate) fn reported(device: DeviceId, source: ClapPresetSource) -> Self {
        Self {
            preset: Some(source),
            ..Self::ordinary(device)
        }
    }

    pub(crate) fn device(&self) -> DeviceId {
        self.device
    }

    fn pending(&self) -> bool {
        self.preset.is_some() && self.state.is_none()
    }

    pub(crate) fn set_snapshot(&mut self, state: &SavedPluginState) {
        self.state = Some(state.clone());
        self.bases
            .retain(|id, value| state.parameter_bases.get(id) != Some(&*value));
        self.baseline = None;
    }

    fn parameter(
        &mut self,
        label: &str,
        (id, value): (u32, f64),
        baseline: Option<&SavedPluginState>,
    ) {
        self.label.get_or_insert_with(|| label.to_owned());
        self.bases.insert(id, value);
        if self.state.is_none() && self.baseline.is_none() {
            self.baseline = baseline.cloned();
        }
    }

    /// The recovery debounce follows the identity of opaque bytes, just like the live document.
    pub(crate) fn same_update(&self, other: &Self) -> bool {
        let same_state =
            |left: &Option<SavedPluginState>, right: &Option<SavedPluginState>| match (left, right)
            {
                (Some(a), Some(b)) => {
                    Arc::ptr_eq(&a.bytes, &b.bytes) && a.parameter_bases == b.parameter_bases
                }
                (None, None) => true,
                _ => false,
            };
        self.device == other.device
            && same_state(&self.state, &other.state)
            && same_state(&self.baseline, &other.baseline)
            && self.preset == other.preset
            && self.label == other.label
            && self.bases == other.bases
    }

    fn apply(&self, project: &Project) -> Option<Project> {
        let (_, _, device) = project.find_device(self.device)?;
        let state = if self.bases.is_empty() {
            self.state.clone()
        } else {
            self.state
                .clone()
                .or_else(|| device.saved_state())
                .or_else(|| self.baseline.clone())
                .map(|mut state| {
                    state.parameter_bases.extend(&self.bases);
                    state
                })
        };
        let mut changed = state
            .filter(|state| !device.has_saved_state(state))
            .and_then(|state| edits::set_saved_plugin_state(project, self.device, &state).ok());
        let preset = if let Some(source) = &self.preset {
            Some(DevicePreset::loaded(source.clone()))
        } else if self.label.is_some() {
            device.preset.clone().map(|mut preset| {
                preset.modified = true;
                preset
            })
        } else {
            None
        };
        if let Some(preset) = preset.filter(|preset| device.preset.as_ref() != Some(preset))
            && let Ok(next) = edits::set_device_preset(
                changed.as_ref().unwrap_or(project),
                self.device,
                Some(preset),
            )
        {
            changed = Some(next);
        }
        changed
    }
}

/// Projected device changes for Save and crash recovery. A device waiting for a preset's bytes
/// keeps the last confirmed state and selection until they can advance together.
pub(crate) fn replay_deferred_plugins(
    project: &Project,
    deferred: &[DeferredPluginEdit],
) -> Option<Project> {
    let mut updated = None;
    let mut waiting = BTreeSet::new();
    for edit in deferred {
        if edit.pending() {
            waiting.insert(edit.device);
        } else if !waiting.contains(&edit.device)
            && let Some(next) = edit.apply(updated.as_ref().unwrap_or(project))
        {
            updated = Some(next);
        }
    }
    updated
}

#[derive(Debug, Clone, Copy)]
struct PendingTextEdit {
    request: u64,
    fallback: Option<f64>,
    deadline: Instant,
}

impl Default for ParamUndo {
    fn default() -> Self {
        ParamUndo {
            window: COALESCE,
            next_text_edit: 0,
            text_edits: HashMap::new(),
            gesture_device: None,
            gesture_token: None,
            gesture_label: None,
            gesture_bridged: BTreeSet::new(),
            macro_gesture: BTreeSet::new(),
            macro_steps: HashMap::new(),
            turned: HashMap::new(),
            steps: HashMap::new(),
            tails: HashMap::new(),
            echo: HashMap::new(),
            deferred: Vec::new(),
            live_edit_revision: 0,
            live_device_edits: HashMap::new(),
            awaiting: BTreeSet::new(),
            baseline: HashMap::new(),
            data_labels: HashMap::new(),
        }
    }
}

impl ParamUndo {
    pub(crate) fn deferred_edits(&self) -> &[DeferredPluginEdit] {
        &self.deferred
    }

    pub(crate) fn live_edit_revision(&self) -> u64 {
        self.live_edit_revision
    }

    pub(crate) fn devices_edited_after(
        &self,
        revision: u64,
    ) -> impl Iterator<Item = DeviceId> + '_ {
        self.live_device_edits
            .iter()
            .filter_map(move |(&device, &edit)| (edit > revision).then_some(device))
    }

    pub(crate) fn has_pending_text(&self) -> bool {
        !self.text_edits.is_empty()
    }

    pub(crate) fn cancel_text_edits(&mut self, device: DeviceId) {
        self.text_edits.retain(|(owner, _), _| *owner != device);
    }

    pub(crate) fn cancel_text_edit(&mut self, device: DeviceId, id: u32) {
        self.text_edits.remove(&(device, id));
    }

    /// A new document: device ids restart, nothing carries over.
    pub(crate) fn forget(&mut self) {
        *self = ParamUndo {
            window: self.window,
            next_text_edit: self.next_text_edit,
            ..ParamUndo::default()
        };
    }

    fn defer_edit(&mut self, device: DeviceId) -> &mut DeferredPluginEdit {
        let existing = self
            .deferred
            .iter()
            .rposition(|edit| edit.device == device)
            .filter(|&index| self.deferred[index].preset.is_none());
        let edit = existing.map_or_else(
            || DeferredPluginEdit::ordinary(device),
            |index| self.deferred.remove(index),
        );
        self.deferred.push(edit);
        self.deferred.last_mut().expect("appended")
    }

    fn has_pending_report(&self, device: DeviceId) -> bool {
        self.deferred
            .iter()
            .any(|edit| edit.device == device && edit.pending())
    }

    fn discard_pending_report(&mut self, device: DeviceId) {
        let mut superseded = false;
        self.deferred.retain(|edit| {
            if edit.device != device {
                return true;
            }
            superseded |= edit.pending();
            !superseded
        });
    }

    fn forget_device(&mut self, device: DeviceId) {
        self.cancel_text_edits(device);
        if self.gesture_device == Some(device) {
            self.gesture_device = None;
            self.gesture_token = None;
            self.gesture_label = None;
        }
        self.gesture_bridged.remove(&device);
        self.macro_gesture.remove(&device);
        self.macro_steps.remove(&device);
        self.turned.remove(&device);
        self.steps.remove(&device);
        self.tails.remove(&device);
        self.echo.remove(&device);
        self.deferred.retain(|edit| edit.device != device);
        self.live_device_edits.remove(&device);
        self.awaiting.remove(&device);
        self.baseline.remove(&device);
    }
}

/// Whether `device` has a loaded preset that no parameter edit has modified yet.
fn has_unmodified_preset(project: &Project, device: DeviceId) -> bool {
    project
        .find_device(device)
        .and_then(|(_, _, d)| d.preset.as_ref())
        .is_some_and(|preset| !preset.modified)
}

impl App {
    /// Sets how long snapshots of one device amend one undo step (default [`COALESCE`]).
    pub fn set_snapshot_window(&mut self, window: Duration) {
        self.param_undo.window = window;
    }

    /// `PluginAction::BeginParamGesture`: opens the gesture named after the parameter.
    pub(crate) fn begin_param_gesture(&mut self, device: DeviceId, id: u32) {
        let label = self.param_label(device, id);
        self.begin_labelled_param_gesture(device, label);
    }

    /// `PluginAction::LoadPart`: sets `values` of `device` as one gesture, one undo step named
    /// after the part („Teil laden: Snare, Funk“).
    pub(crate) fn load_part(
        &mut self,
        device: DeviceId,
        part: &str,
        name: &str,
        values: &[(u32, f64)],
    ) {
        if values.is_empty() || self.project().find_device(device).is_none() {
            return;
        }
        self.begin_labelled_param_gesture(device, undo_label::load_part(part, name));
        for &(id, value) in values {
            self.param_undo.cancel_text_edit(device, id);
            self.set_param(device, id, value);
        }
        self.end_gesture();
    }

    /// Opens a gesture over parameters of `device` with the undo label `label`.
    fn begin_labelled_param_gesture(&mut self, device: DeviceId, label: String) {
        self.end_gesture();
        self.checkpoint_pending_param_edits(device);
        self.session.document_mut().begin_gesture(label.clone());
        self.param_undo.gesture_device = Some(device);
        self.param_undo.gesture_token = None;
        self.param_undo.gesture_label = Some(label);
    }

    /// The next gesture must start from the values already sent to the plugin, even if its
    /// state snapshot still describes earlier values. Keep the bytes opaque and checkpoint
    /// the outstanding values as host-owned bases in the preceding undo step.
    fn checkpoint_pending_param_edits(&mut self, device: DeviceId) {
        let pending = self.pending_param_bases(device);
        if pending.is_empty() || self.param_undo.has_pending_report(device) {
            return;
        }
        let Some(mut state) = self
            .project()
            .find_device(device)
            .and_then(|(_, _, target)| target.saved_state())
            .or_else(|| self.param_undo.baseline.get(&device).cloned())
        else {
            return;
        };
        state.parameter_bases.extend(pending);
        self.param_undo.awaiting.remove(&device);
        self.param_undo.echo.remove(&device);
        self.param_undo
            .deferred
            .retain(|edit| edit.device != device);
        self.apply_unreported_snapshot(device, &state);
    }

    /// Associates a macro's bridged targets with the open gesture, so their verified snapshots
    /// can amend the gesture rather than making separate undo steps.
    pub fn note_macro_gesture(&mut self, track: TrackId, index: u8) {
        if !self.session.document().in_gesture() {
            return;
        }
        let Some(track) = self.session.document().project().track(track) else {
            return;
        };
        let Some(mac) = track.macros.0.get(usize::from(index)) else {
            return;
        };
        self.param_undo
            .macro_gesture
            .extend(mac.mappings.iter().take(MAX_MAPPINGS).filter_map(
                |mapping| match mapping.target {
                    AutomationTarget::Param { device, .. }
                        if self.session.engine().host().params(device).is_some() =>
                    {
                        Some(device)
                    }
                    _ => None,
                },
            ));
    }

    /// `Edit(EndGesture)`: pushes the gesture's undo step. After a gesture that turned a bridged
    /// plugin's parameter the plugin's state is asked for at once, so the step has it when the
    /// pointer is released.
    /// `EditAction::TagGesture`: names the gesture just begun, if one is open.
    pub(crate) fn tag_gesture(&mut self, token: crate::actions::GestureToken) {
        if self.session.document().in_gesture() {
            self.param_undo.gesture_token = Some(token);
        }
    }

    /// `EditAction::EndTaggedGesture`: ends the open gesture only if it is the one tagged
    /// `token`. A late end (a control that stopped being drawn mid-drag) must not close the
    /// gesture of another control, or of the same parameter, that began since.
    pub(crate) fn end_tagged_gesture(&mut self, token: crate::actions::GestureToken) {
        if self.param_undo.gesture_token == Some(token) {
            self.end_gesture();
        }
    }

    pub(crate) fn end_gesture(&mut self) {
        self.release_automation_controls();
        let top = self.session.document().top_step();
        self.session.document_mut().end_gesture();
        self.param_undo.gesture_device = None;
        self.param_undo.gesture_token = None;
        self.param_undo.gesture_label = None;
        let pushed = self.session.document().top_step() != top;
        let now = Instant::now();
        for device in std::mem::take(&mut self.param_undo.macro_gesture) {
            if let Some(step) = self.session.document().top_step().filter(|_| pushed) {
                self.param_undo.macro_steps.insert(device, (step, now));
                self.session.engine_mut().host_mut().request_state(device);
            }
        }
        for device in std::mem::take(&mut self.param_undo.gesture_bridged) {
            self.session.engine_mut().host_mut().request_state(device);
            match self.session.document().top_step() {
                // The snapshot that came during the drag made the step; the last one amends it.
                Some(step) if pushed => {
                    // The plugin's own debounce (1 s after the last turn) may still fire after
                    // the immediate answer: the window starts a little later.
                    self.param_undo
                        .steps
                        .insert(device, (step, now + SNAPSHOT_SLACK));
                    self.param_undo.tails.remove(&device);
                }
                // No snapshot came during the drag: the immediate answer will make the step, and
                // the debounced one follows about the debounce after the last turn. Without the
                // slack its window would start at the immediate answer and leave the debounced
                // snapshot only the answer's own latency to arrive in (a second step on a busy
                // machine, seen on the Windows CI runner).
                _ => {
                    self.param_undo.steps.remove(&device);
                    self.param_undo.tails.insert(device, now + SNAPSHOT_SLACK);
                }
            }
        }
        self.flush_deferred();
    }

    /// `Edit(CancelGesture)` (Esc during a drag): the document goes back to the start of the
    /// gesture and so do the devices: the engine follows the document, a bridged plugin gets the
    /// document's state.
    pub(crate) fn cancel_gesture(&mut self) {
        self.release_automation_controls();
        let before = Arc::clone(self.session.document().project());
        self.ui.track_macros.range_drag_epoch =
            self.ui.track_macros.range_drag_epoch.wrapping_add(1);
        self.session.document_mut().cancel_gesture();
        self.param_undo.gesture_device = None;
        self.param_undo.gesture_token = None;
        self.param_undo.gesture_label = None;
        self.param_undo.macro_gesture.clear();
        self.follow_device_states(&before);
        let now = Instant::now();
        for device in std::mem::take(&mut self.param_undo.gesture_bridged) {
            self.forget_param_edits(device);
            let state = self
                .project()
                .find_device(device)
                .and_then(|(_, _, d)| d.saved_state())
                .or_else(|| self.param_undo.baseline.get(&device).cloned());
            if let Some(state) = state
                && self
                    .session
                    .engine_mut()
                    .host_mut()
                    .restore_saved_state(device, &state)
            {
                self.param_undo.echo.insert(device, now + ECHO_QUIET);
                if !state.parameter_bases.is_empty() {
                    self.session.engine_mut().host_mut().request_state(device);
                }
            }
        }
        self.flush_deferred();
    }

    pub(crate) fn deferred_plugin_edits(&self) -> &[DeferredPluginEdit] {
        self.param_undo.deferred_edits()
    }

    /// Stores complete live-device transactions once the unrelated gesture closes.
    pub(crate) fn flush_deferred(&mut self) {
        if self.session.document().in_gesture() {
            return;
        }
        let mut waiting = BTreeSet::new();
        for edit in std::mem::take(&mut self.param_undo.deferred) {
            let device = edit.device;
            if edit.pending() {
                waiting.insert(device);
            }
            if waiting.contains(&device) {
                self.param_undo.deferred.push(edit);
            } else if edit.preset.is_some() {
                self.record_reported_load(&edit);
            } else if let Some(label) = edit.label.as_deref() {
                self.record_parameter_edit(&edit, label);
            } else if let Some(state) = &edit.state {
                self.apply_unreported_snapshot(device, state);
                self.reconcile_stored_snapshot(device, state);
            }
        }
    }

    pub(crate) fn set_param_text(
        &mut self,
        device: DeviceId,
        id: u32,
        text: String,
        fallback: Option<f64>,
    ) {
        self.param_undo.cancel_text_edit(device, id);
        self.param_undo.next_text_edit = self.param_undo.next_text_edit.wrapping_add(1);
        let request = self.param_undo.next_text_edit;
        if self
            .session
            .engine_mut()
            .host_mut()
            .request_param_text(device, request, id, text)
        {
            self.param_undo.text_edits.insert(
                (device, id),
                PendingTextEdit {
                    request,
                    fallback,
                    deadline: Instant::now() + PARAM_TEXT_TIMEOUT,
                },
            );
        } else if let Some(value) = fallback {
            self.dispatch(crate::actions::Action::Plugin(
                crate::actions::PluginAction::SetParam { device, id, value },
            ));
        } else {
            self.reject_param_text();
        }
    }

    pub(crate) fn finish_param_text(
        &mut self,
        device: DeviceId,
        id: u32,
        request: u64,
        value: Option<f64>,
    ) {
        let Some(edit) = self
            .param_undo
            .text_edits
            .get(&(device, id))
            .copied()
            .filter(|edit| edit.request == request)
        else {
            return;
        };
        self.param_undo.cancel_text_edit(device, id);
        if let Some(value) = value.or(edit.fallback)
            && self
                .session
                .document()
                .project()
                .find_device(device)
                .is_some()
            && self.session.engine().host().status(device)
                == komponist_plugin_manager::DeviceStatus::Ok
            && self
                .session
                .engine()
                .host()
                .params(device)
                .is_some_and(|params| {
                    params
                        .iter()
                        .any(|param| param.id == id && (param.min..=param.max).contains(&value))
                })
        {
            self.dispatch(crate::actions::Action::Plugin(
                crate::actions::PluginAction::SetParam { device, id, value },
            ));
        } else {
            self.reject_param_text();
        }
    }

    fn reject_param_text(&mut self) {
        // An explicit save or close would otherwise silently lose a value the user entered.
        self.dialogs.after_param_text = None;
        self.set_status(
            self.lang.devices_parameter_text_failed(),
            crate::ui_state::StatusKind::Problem,
        );
    }

    pub(crate) fn expire_param_text(&mut self) {
        let now = Instant::now();
        let expired: Vec<_> = self
            .param_undo
            .text_edits
            .iter()
            .filter(|(_, edit)| edit.deadline <= now)
            .map(|(&(device, id), edit)| (device, id, edit.request))
            .collect();
        for (device, id, request) in expired {
            self.finish_param_text(device, id, request, None);
        }
    }

    /// `PluginAction::SetParam` (module docs).
    pub(crate) fn set_param(&mut self, device: DeviceId, id: u32, value: f64) {
        // Most devices take edits through the engine slot. The control socket orders bridge
        // edits alongside editor transactions and pending state restores.
        let slot = self
            .session
            .engine()
            .program()
            .and_then(|p| p.slots.slot(device));
        if let (Some(slot), Some((owner, target))) =
            (slot, self.device_automation_target(device, id))
            && self.manual_automation(owner, &target, Command::SetParam { slot, id, value })
        {
            return;
        }
        let loaded_base = self.base_at_pending_preset(device, id);
        let bridged = if let Some(slot) = slot
            && let Some(serial) = self
                .session
                .engine_mut()
                .host_mut()
                .edit_param_through_render(device, id, value)
        {
            self.session.engine_mut().send(Command::SetParamEdit {
                slot,
                id,
                value,
                serial,
            });
            true
        } else {
            self.session
                .engine_mut()
                .host_mut()
                .set_param(device, id, value)
        };
        if bridged {
            self.remember_param_edit(device, id);
            let label = self.param_label(device, id);
            self.mark_preset_modified(device, &label, (id, value), loaded_base);
            let own_gesture = self.session.document().in_gesture()
                && self.param_undo.gesture_device == Some(device);
            // A gesture that sets several parameters (a dropdown choice with the settings it
            // carries) is one step named after the gesture, not after its last parameter.
            let turned = match &self.param_undo.gesture_label {
                Some(gesture) if own_gesture => gesture.clone(),
                _ => label,
            };
            self.param_undo
                .turned
                .insert(device, (turned, Instant::now()));
            if own_gesture {
                self.param_undo.gesture_bridged.insert(device);
            }
            return;
        }
        if let Some(slot) = slot {
            self.session
                .engine_mut()
                .send(Command::SetParam { slot, id, value });
        }
    }

    /// The undo label of a change of parameter `id`: „Cutoff ändern“.
    fn param_label(&self, device: DeviceId, id: u32) -> String {
        match self.param_name(device, id) {
            Some(name) => undo_label::param(&name),
            None => undo_label::device_param(&self.device_name(device)),
        }
    }

    /// The parameter's name: its native layout's in the UI language, not a card's shorter label
    /// (#471), else the plugin's own.
    fn param_name(&self, device: DeviceId, id: u32) -> Option<String> {
        let host = self.session.engine().host();
        if let Some(name) = host
            .native_layout(device)
            .and_then(|layout| layout.parameter_name(id, self.lang.code()))
        {
            return Some(name.into_owned());
        }
        host.params(device)?
            .iter()
            .find(|p| p.id == id)
            .map(|p| p.name.clone())
    }

    /// The host's reported parameter base before a later edit reaches the instance.
    pub(crate) fn base_at_pending_preset(&self, device: DeviceId, id: u32) -> Option<f64> {
        if !self.param_undo.has_pending_report(device) {
            return None;
        }
        self.session
            .engine()
            .host()
            .param_base(device, id)
            .filter(|value| value.is_finite())
    }

    /// The first parameter edit after a preset load marks the preset as modified (module docs):
    /// inside the open gesture, or as a step named `label` that the plugin's snapshot of the edit
    /// amends. The plugin is asked for that snapshot at once, as at the end of a gesture.
    pub(crate) fn mark_preset_modified(
        &mut self,
        device: DeviceId,
        label: &str,
        edit: (u32, f64),
        loaded_base: Option<f64>,
    ) {
        if !edit.1.is_finite() {
            return;
        }
        self.param_undo.live_edit_revision += 1;
        self.param_undo
            .live_device_edits
            .insert(device, self.param_undo.live_edit_revision);
        if let Some(value) = loaded_base
            && let Some(pending) = self
                .param_undo
                .deferred
                .iter_mut()
                .find(|entry| entry.device == device && entry.pending())
        {
            // A later edit may already be audible by the time the opaque snapshot arrives.
            // Undo of that edit restores the value the preset supplied for this parameter.
            pending.bases.entry(edit.0).or_insert(value);
        }
        let deferred_preset = self
            .param_undo
            .deferred
            .iter()
            .any(|entry| entry.device == device && entry.preset.is_some());
        let baseline = self.param_undo.baseline.get(&device).cloned();
        if deferred_preset
            || self.session.document().in_gesture()
                && self.param_undo.gesture_device != Some(device)
        {
            if deferred_preset || has_unmodified_preset(self.project(), device) {
                self.param_undo
                    .defer_edit(device)
                    .parameter(label, edit, baseline.as_ref());
            }
            return;
        }
        if has_unmodified_preset(self.project(), device) {
            let mut update = DeferredPluginEdit::ordinary(device);
            update.parameter(label, edit, baseline.as_ref());
            self.record_parameter_edit(&update, label);
        }
    }

    fn record_parameter_edit(&mut self, edit: &DeferredPluginEdit, label: &str) {
        let top = self.session.document().top_step();
        let label = if self.session.document().in_gesture() {
            ""
        } else {
            label
        };
        match self.session.document_mut().apply(label, |project| {
            Ok(edit.apply(project).unwrap_or_else(|| project.clone()))
        }) {
            Ok(_) => {
                if let Some(step) = self
                    .session
                    .document()
                    .top_step()
                    .filter(|step| Some(*step) != top)
                {
                    self.param_undo.echo.remove(&edit.device);
                    let at = Instant::now() + SNAPSHOT_SLACK;
                    self.param_undo.steps.insert(edit.device, (step, at));
                    self.param_undo.tails.remove(&edit.device);
                    if !edit.bases.is_empty() {
                        self.session
                            .engine_mut()
                            .host_mut()
                            .request_state(edit.device);
                    }
                }
            }
            Err(error) => self.record_edit_error(error),
        }
        if let Some(state) = &edit.state {
            self.reconcile_stored_snapshot(edit.device, state);
        }
    }

    fn has_saved_state(&self, device: DeviceId, state: &SavedPluginState) -> bool {
        self.project()
            .find_device(device)
            .is_none_or(|(_, _, d)| d.has_saved_state(state))
    }

    /// Records an opaque edit already applied to the live plugin as a distinct undo step.
    /// `preset` replaces the device's loaded preset in the same step when given.
    fn record_live_state_edit(
        &mut self,
        device: DeviceId,
        previous_state: &SavedPluginState,
        state: &SavedPluginState,
        label: &str,
        preset: Option<Option<DevicePreset>>,
    ) {
        let Some((_, _, target)) = self.project().find_device(device) else {
            return;
        };
        let no_document_state = target.state.is_none();
        let same_preset = preset
            .as_ref()
            .is_none_or(|preset| *preset == target.preset);
        self.param_undo.awaiting.remove(&device);
        self.param_undo.echo.remove(&device);
        self.param_undo.turned.remove(&device);
        self.param_undo.steps.remove(&device);
        self.param_undo.tails.remove(&device);
        if no_document_state {
            self.param_undo
                .baseline
                .entry(device)
                .or_insert_with(|| previous_state.clone());
        }
        if no_document_state && previous_state == state && same_preset {
            return;
        }
        if let Err(error) = self.session.document_mut().apply(label, |project| {
            let project = edits::set_saved_plugin_state(project, device, state)?;
            match &preset {
                Some(preset) => edits::set_device_preset(&project, device, preset.clone()),
                None => Ok(project),
            }
        }) {
            self.record_edit_error(error);
        }
    }

    /// Give the marker operation its exact captured undo state. A preceding plugin-side
    /// change may still be waiting for its snapshot when the marker edit completes.
    pub(crate) fn record_waveform_marker_edit(
        &mut self,
        device: DeviceId,
        previous_state: &SavedPluginState,
        state: &SavedPluginState,
    ) {
        if previous_state == state {
            return;
        }
        if self.session.document().in_gesture() {
            self.end_gesture();
        }
        if self.reconcile_previous_live_state(device, previous_state) {
            self.record_live_state_edit(device, previous_state, state, "undo-sample-slices", None);
            if self.has_saved_state(device, state) {
                self.reconcile_param_edits(device, &state.bytes);
            }
        }
    }

    /// Records one applied device-data edit (#424) as one undo step named after the stroke,
    /// command or action, and marks a loaded preset as changed („*“) in the same step.
    pub(crate) fn record_device_data_edit(
        &mut self,
        device: DeviceId,
        previous_state: &SavedPluginState,
        state: &SavedPluginState,
    ) {
        let label = self.param_undo.data_labels.remove(&device);
        if previous_state == state {
            return;
        }
        let Some((_, _, target)) = self.project().find_device(device) else {
            return;
        };
        let label = label.unwrap_or_else(|| crate::undo_label::plugin_state(&target.plugin.name));
        if self.session.document().in_gesture() {
            self.end_gesture();
        }
        // Read the preset after the gesture flushed any deferred load into the document.
        let Some((_, _, target)) = self.project().find_device(device) else {
            return;
        };
        let preset = target
            .preset
            .as_ref()
            .filter(|preset| !preset.modified)
            .map(|preset| {
                Some(komponist_model::DevicePreset {
                    modified: true,
                    ..preset.clone()
                })
            });
        if self.reconcile_previous_live_state(device, previous_state) {
            self.record_live_state_edit(device, previous_state, state, &label, preset);
            if self.has_saved_state(device, state) {
                self.reconcile_param_edits(device, &state.bytes);
            }
        }
    }

    /// Preserve an earlier plugin edit whose snapshot has yet to reach the document.
    fn reconcile_previous_live_state(
        &mut self,
        device: DeviceId,
        previous_state: &SavedPluginState,
    ) -> bool {
        let Some((_, _, target)) = self.project().find_device(device) else {
            return false;
        };
        let recorded = target.state.as_ref().or_else(|| {
            self.param_undo
                .baseline
                .get(&device)
                .map(|state| &state.bytes)
        });
        if recorded.is_some_and(|recorded| *recorded != previous_state.bytes) {
            let label = undo_label::plugin_state(&self.device_name(device));
            if let Err(error) = self.session.document_mut().apply(label, |project| {
                edits::set_saved_plugin_state(project, device, previous_state)
            }) {
                self.record_edit_error(error);
                return false;
            }
        }
        true
    }

    /// Records a preset already applied to the live plugin as a distinct undo step, together
    /// with the source the host loaded it from (`None`: user preset state, no discovered preset).
    pub(crate) fn record_clap_preset(
        &mut self,
        device: DeviceId,
        source: Option<&ClapPresetSource>,
        previous_state: &Arc<[u8]>,
        state: &Arc<[u8]>,
    ) {
        self.param_undo.discard_pending_report(device);
        if self.session.document().in_gesture() {
            self.end_gesture();
        }
        let previous_state = SavedPluginState::from(Arc::clone(previous_state));
        if self.reconcile_previous_live_state(device, &previous_state) {
            let state = SavedPluginState::from(Arc::clone(state));
            let preset = source.cloned().map(DevicePreset::loaded);
            self.record_live_state_edit(
                device,
                &previous_state,
                &state,
                "undo-load-preset",
                Some(preset),
            );
        }
    }

    /// The preset a plugin reports while it starts: what it holds, not a change. A device whose
    /// document records no preset (fresh, or saved without one) takes it outside the history and
    /// without making the document dirty, since the plugin restates it on every load: in the root
    /// and in every step where the device holds the same state, so undoing an unrelated edit
    /// keeps it. A recorded preset and its mark stay as saved.
    pub(crate) fn record_start_preset(&mut self, device: DeviceId, source: &ClapPresetSource) {
        let Some((_, _, target)) = self.project().find_device(device) else {
            return;
        };
        if target.preset.is_some() {
            return;
        }
        let held = (target.state.clone(), target.parameter_bases.clone());
        let preset = DevicePreset::loaded(source.clone());
        self.session.document_mut().restate(|project| {
            let (_, _, step) = project.find_device(device)?;
            (step.preset.is_none() && (&step.state, &step.parameter_bases) == (&held.0, &held.1))
                .then(|| edits::set_device_preset(project, device, Some(preset.clone())).ok())
                .flatten()
        });
    }

    /// The plugin loaded a preset on its own and reported it through CLAP preset-load. The
    /// selection waits for the plugin's state of the load, which is asked for at once, and enters
    /// the document with it as one step ([`App::store_snapshot`]); undo before it arrives does not
    /// split selection and sound. A report of the preset that is already loaded and unmodified
    /// changes nothing.
    pub(crate) fn record_reported_preset(&mut self, device: DeviceId, source: &ClapPresetSource) {
        let Some((_, _, target)) = self.project().find_device(device) else {
            return;
        };
        if target.preset.as_ref() == Some(&DevicePreset::loaded(source.clone()))
            && !self
                .param_undo
                .deferred
                .iter()
                .any(|entry| entry.device == device)
        {
            self.param_undo.discard_pending_report(device);
            return;
        }
        self.param_undo.discard_pending_report(device);
        self.param_undo
            .deferred
            .push(DeferredPluginEdit::reported(device, source.clone()));
        self.session.engine_mut().host_mut().request_state(device);
    }

    /// The state that follows a reported load: one step with its selection. A baseline still
    /// asked for when the plugin came up is no longer known to precede the load, so none is
    /// kept; the later snapshots of the plugin's debounce amend the step.
    fn record_reported_load(&mut self, edit: &DeferredPluginEdit) {
        let device = edit.device;
        self.param_undo.awaiting.remove(&device);
        self.param_undo.echo.remove(&device);
        let top = self.session.document().top_step();
        match self
            .session
            .document_mut()
            .apply("undo-load-preset", |project| {
                Ok(edit.apply(project).unwrap_or_else(|| project.clone()))
            }) {
            Ok(_) => {
                if let Some(step) = self
                    .session
                    .document()
                    .top_step()
                    .filter(|step| Some(*step) != top)
                {
                    let at = Instant::now() + SNAPSHOT_SLACK;
                    self.param_undo.steps.insert(device, (step, at));
                    self.param_undo.turned.remove(&device);
                    self.param_undo.tails.remove(&device);
                }
            }
            Err(error) => self.record_edit_error(error),
        }
        if let Some(state) = &edit.state {
            self.reconcile_stored_snapshot(device, state);
        }
    }

    /// A state snapshot of a bridged plugin (its GUI, a card parameter, saving) goes into the
    /// document as a tracked change, coalesced (module docs). A state equal to the stored one is
    /// skipped.
    pub(crate) fn store_snapshot(&mut self, device: DeviceId, state: &SavedPluginState) {
        if let Some(edit) = self
            .param_undo
            .deferred
            .iter_mut()
            .find(|entry| entry.device == device && entry.pending())
        {
            edit.set_snapshot(state);
            self.flush_deferred();
        } else {
            self.apply_unreported_snapshot(device, state);
            self.reconcile_stored_snapshot(device, state);
        }
    }

    fn defer_plugin_snapshot(&mut self, device: DeviceId, state: &SavedPluginState) {
        // A delayed snapshot can carry bytes from before a newer parameter turn. Keep
        // the known bases until the host verifies a capture includes the current edits.
        let current = self
            .session
            .engine()
            .host()
            .is_current_param_snapshot(device, &state.bytes);
        let edit = self.param_undo.defer_edit(device);
        if current {
            edit.bases.clear();
        }
        edit.set_snapshot(state);
    }

    fn reconcile_stored_snapshot(&mut self, device: DeviceId, state: &SavedPluginState) {
        if self.has_saved_state(device, state) {
            self.reconcile_param_edits(device, &state.bytes);
        }
    }

    fn apply_unreported_snapshot(&mut self, device: DeviceId, state: &SavedPluginState) {
        if self.has_saved_state(device, state)
            && !self
                .param_undo
                .deferred
                .iter()
                .any(|edit| edit.device == device)
        {
            return;
        }
        if self.param_undo.awaiting.remove(&device) {
            // The baseline asked for when the plugin came up: not an edit.
            self.param_undo.baseline.insert(device, state.clone());
            return;
        }
        // A device without state in the document that still holds what it came up with is
        // unchanged too (a GUI opened and closed).
        let untouched = self
            .param_undo
            .baseline
            .get(&device)
            .is_some_and(|b| b == state)
            && self
                .project()
                .find_device(device)
                .is_some_and(|(_, _, d)| d.state.is_none());
        if untouched {
            return;
        }
        let now = Instant::now();
        if self.param_undo.echo.get(&device).is_some_and(|&t| now < t) {
            self.store_root_state(device, state);
            return;
        }
        if self
            .session
            .engine()
            .host()
            .is_macro_snapshot(device, &state.bytes)
        {
            self.store_macro_snapshot(device, state, now);
            return;
        }
        let in_gesture = self.session.document().in_gesture();
        if in_gesture && self.param_undo.gesture_device != Some(device) {
            // Not this gesture's change: after it.
            self.defer_plugin_snapshot(device, state);
            return;
        }
        let set = |p: &Project| edits::set_saved_plugin_state(p, device, state);
        if !in_gesture
            && let Some(&(step, at)) = self.param_undo.steps.get(&device)
            && now.duration_since(at) < self.param_undo.window
            && self
                .session
                .document_mut()
                .amend(step, set)
                .unwrap_or(false)
        {
            // The window runs from the later of the amendment and the slack after a gesture
            // (`end_gesture`): the immediate answer must not cut the slack short.
            self.param_undo.steps.insert(device, (step, at.max(now)));
            return;
        }
        let label = match self.param_undo.turned.get(&device) {
            Some((label, at)) if now.duration_since(*at) < TURN_LABEL => label.clone(),
            _ => undo_label::plugin_state(&self.device_name(device)),
        };
        let tail = self.param_undo.tails.remove(&device);
        // An edit that changes nothing pushes no step (#220): the top step is then an earlier,
        // unrelated one, which the next snapshot must not amend.
        let top = self.session.document().top_step();
        if self.session.document_mut().apply(label, set).is_ok()
            && !in_gesture
            && let Some(step) = self
                .session
                .document()
                .top_step()
                .filter(|step| Some(*step) != top)
        {
            let at = tail.map_or(now, |tail| tail.max(now));
            self.param_undo.steps.insert(device, (step, at));
        }
    }

    fn store_macro_snapshot(&mut self, device: DeviceId, state: &SavedPluginState, now: Instant) {
        let set = |p: &Project| edits::set_saved_plugin_state(p, device, state);
        if self.session.document().in_gesture() && self.param_undo.macro_gesture.contains(&device) {
            let _ = self.session.document_mut().apply("", set);
        } else if !self
            .param_undo
            .macro_steps
            .get(&device)
            .is_some_and(|&(step, at)| {
                now.duration_since(at) < self.param_undo.window
                    && self
                        .session
                        .document_mut()
                        .amend(step, set)
                        .unwrap_or(false)
            })
        {
            self.store_root_state(device, state);
        }
    }

    /// Keep the last live edit in the document before its processor is retired.
    pub(crate) fn store_retiring_snapshot(&mut self, device: DeviceId, state: &SavedPluginState) {
        if self.session.document().in_gesture() {
            self.end_gesture();
        }
        // This is the final state, even if the initial baseline request never completed.
        self.param_undo.awaiting.remove(&device);
        self.store_snapshot_for_save(device, state);
    }

    /// A snapshot taken for the file being saved: like [`App::store_snapshot`], but a device
    /// that still holds what it came up with ([`App::device_up`]) gets that state into the
    /// document too (untracked: it is no edit), so the file has it.
    pub(crate) fn store_snapshot_for_save(&mut self, device: DeviceId, state: &SavedPluginState) {
        if self.session.document().in_gesture()
            && !self.param_undo.has_pending_report(device)
            && self
                .param_undo
                .deferred
                .iter()
                .any(|edit| edit.device == device)
        {
            // The fresh capture supersedes the previous ordinary state, while the preceding
            // reported load and its source remain in the same queue.
            self.defer_plugin_snapshot(device, state);
            return;
        }
        let untouched = !self.param_undo.has_pending_report(device)
            && self
                .param_undo
                .baseline
                .get(&device)
                .is_some_and(|b| b == state)
            && self
                .project()
                .find_device(device)
                .is_some_and(|(_, _, d)| d.state.is_none());
        if untouched {
            self.store_root_state(device, state);
        } else {
            self.store_snapshot(device, state);
        }
    }

    /// Stores `state` of `device` outside the history and in the current root only
    /// (`Document::apply_untracked_to_root`): for bytes that restate what the root means, not an
    /// edit (the echo of an undo, a baseline taken for the file). The undo and redo steps keep
    /// their own states (#86).
    pub(crate) fn store_root_state(&mut self, device: DeviceId, state: &SavedPluginState) {
        if self.has_saved_state(device, state) {
            return;
        }
        let _ = self
            .session
            .document_mut()
            .apply_untracked_to_root(|p| edits::set_saved_plugin_state(p, device, state));
    }

    /// Records pre-processing state outside the document for undoing the first live edit.
    pub(crate) fn record_device_baseline(&mut self, device: DeviceId, state: &SavedPluginState) {
        if self
            .project()
            .find_device(device)
            .is_some_and(|(_, _, device)| device.state.is_none())
        {
            self.param_undo.awaiting.remove(&device);
            self.param_undo
                .baseline
                .entry(device)
                .or_insert_with(|| state.clone());
        }
    }

    /// A bridged device came up (`DeviceStatus::Ok`) without a state in the document: asks the
    /// plugin what it holds, so undoing the first edit has something to hand back.
    pub(crate) fn device_up(&mut self, device: DeviceId) {
        let bridged = self
            .project()
            .find_device(device)
            .is_some_and(|(_, _, d)| d.state.is_none());
        if bridged
            && !self.param_undo.baseline.contains_key(&device)
            && self.param_undo.awaiting.insert(device)
        {
            self.session.engine_mut().host_mut().request_state(device);
        }
    }

    /// After a tracked change that replaced device states (`follow_device_states`): the bridged
    /// devices among them got a `SetState` (a device back to "no state" gets its baseline), and
    /// their snapshots in the next moments are its echo.
    pub(crate) fn expect_echo(&mut self, before: &Project, after: &Project) {
        let until = Instant::now() + ECHO_QUIET;
        let devices = after
            .tracks
            .iter()
            .flat_map(|t| t.channel.devices.iter())
            .chain(after.master.devices.iter());
        for device in devices {
            let Some((_, _, old)) = before.find_device(device.id) else {
                continue;
            };
            if old.plugin != device.plugin {
                self.param_undo.forget_device(device.id);
                self.forget_param_edits(device.id);
                self.reset_pad_hit(device.id);
                continue;
            }
            if old.state != device.state || old.parameter_bases != device.parameter_bases {
                // The plugin gets the document's state: a load it reported before no longer holds.
                self.param_undo.discard_pending_report(device.id);
                self.param_undo.steps.remove(&device.id);
                self.param_undo.cancel_text_edits(device.id);
                self.forget_param_edits(device.id);
                if komponist_plugin_manager::requires_bundled(&device.plugin) {
                    self.param_undo.awaiting.remove(&device.id);
                    if device.state.is_none() {
                        self.reset_pad_hit(device.id);
                    }
                }
                if device.state.is_none()
                    && !komponist_plugin_manager::requires_bundled(&device.plugin)
                    && let Some(baseline) = self.param_undo.baseline.get(&device.id).cloned()
                {
                    self.session
                        .engine_mut()
                        .host_mut()
                        .restore_saved_state(device.id, &baseline);
                }
                self.param_undo.echo.insert(device.id, until);
            }
        }
    }
}
