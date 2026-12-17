//! Persistent and live parameter values of a bridged plug-in.
//!
//! The ledger knows which values a capture must verify or correct. Transport ordering,
//! restore requests and the resulting manager events belong to the bridge.

use std::collections::{BTreeMap, BTreeSet};
use std::num::NonZeroU32;
use std::sync::Arc;

use komponist_bridge_protocol::PluginFormat;
use komponist_bridge_protocol::control::ReportedPresetValues;
use komponist_model::project::SavedPluginState;
use komponist_plugin_contract::native_layout::NativeLayout;
use komponist_plugin_contract::params::{ParamInfo, ParamValue};

use crate::captured_edit::{CaptureParameters, CaptureScope};

#[derive(Debug)]
pub(super) struct ParamLedger {
    format: PluginFormat,
    params: Vec<ParamInfo>,
    values: BTreeMap<u32, ParamValue>,
    base_values: BTreeMap<u32, f64>,
    automated_params: BTreeMap<u32, Option<f64>>,
    temporary_params: BTreeSet<u32>,
    pending_params: BTreeSet<u32>,
    pending_param_serials: BTreeMap<u32, NonZeroU32>,
    /// Macro outputs expected at the processor. The editor can show a preview meantime.
    macro_params: BTreeMap<u32, f64>,
    /// Last macro values that became the ordinary parameter base on unmapping.
    released_macro_params: BTreeSet<u32>,
    macro_changed: bool,
    /// An explicit plugin state change is independent of the verified macro outputs.
    plugin_state_dirty: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum RecordedEdit {
    Ignored,
    Preview { invalidate: bool },
    Persistent { invalidate: bool },
}

pub(super) struct SnapshotUpdate {
    pub(super) state: SavedPluginState,
    pub(super) macro_snapshot: bool,
    pub(super) bases_changed: bool,
}

impl ParamLedger {
    pub(super) fn new(format: PluginFormat) -> Self {
        Self {
            format,
            params: Vec::new(),
            values: BTreeMap::new(),
            base_values: BTreeMap::new(),
            automated_params: BTreeMap::new(),
            temporary_params: BTreeSet::new(),
            pending_params: BTreeSet::new(),
            pending_param_serials: BTreeMap::new(),
            macro_params: BTreeMap::new(),
            released_macro_params: BTreeSet::new(),
            macro_changed: false,
            plugin_state_dirty: false,
        }
    }

    pub(super) fn load(&mut self, params: Vec<ParamInfo>, values: Vec<ParamValue>) {
        self.params = params;
        self.base_values = values.iter().map(|value| (value.id, value.value)).collect();
        self.values = values.into_iter().map(|value| (value.id, value)).collect();
    }

    pub(super) fn params(&self) -> &[ParamInfo] {
        &self.params
    }

    pub(super) fn param(&self, id: u32) -> Option<&ParamInfo> {
        self.params.iter().find(|param| param.id == id)
    }

    pub(super) fn value(&self, id: u32) -> Option<&ParamValue> {
        self.values.get(&id)
    }

    pub(super) fn base_value(&self, id: u32) -> Option<f64> {
        self.base_values.get(&id).copied()
    }

    pub(super) fn replace_params(&mut self, params: Vec<ParamInfo>) {
        let ids: BTreeSet<_> = params.iter().map(|param| param.id).collect();
        self.temporary_params.retain(|id| ids.contains(id));
        self.pending_params.retain(|id| ids.contains(id));
        self.pending_param_serials.retain(|id, _| ids.contains(id));
        self.macro_params.retain(|id, _| ids.contains(id));
        self.released_macro_params.retain(|id| ids.contains(id));
        self.automated_params.retain(|id, _| ids.contains(id));
        self.base_values.retain(|id, _| ids.contains(id));
        self.values.retain(|id, _| ids.contains(id));
        self.params = params;
    }

    pub(super) fn report_values(&mut self, values: Vec<ParamValue>) {
        for value in values {
            if !self.params.iter().any(|param| param.id == value.id) {
                continue;
            }
            self.base_values.entry(value.id).or_insert(value.value);
            self.values.insert(value.id, value);
        }
    }

    pub(super) fn awaits_host_edit(&self, id: u32) -> bool {
        self.snapshots_preserve_bases()
            && self.pending_param_serials.contains_key(&id)
            && !self.macro_params.contains_key(&id)
    }

    pub(super) fn plugin_edit_allowed(&self, id: u32, value: f64) -> bool {
        self.snapshots_preserve_bases()
            && value.is_finite()
            && !self.automated_params.contains_key(&id)
    }

    pub(super) fn plugin_state_dirty(&self) -> bool {
        self.plugin_state_dirty
    }

    pub(super) fn mark_plugin_state_dirty(&mut self) {
        self.plugin_state_dirty = true;
    }

    pub(super) fn has_pending_base_edits(&self) -> bool {
        !self.pending_params.is_empty() || !self.released_macro_params.is_empty()
    }

    pub(super) fn allows_snapshot_for_save(&self) -> bool {
        self.snapshots_preserve_bases() || self.temporary_params.is_empty()
    }

    pub(super) fn capture_parameters(
        &self,
        scope: CaptureScope,
        layout: Option<&NativeLayout>,
        prior: &[u32],
    ) -> Option<CaptureParameters> {
        CaptureParameters::new(
            scope,
            &self.base_values,
            &self.automated_params,
            &self.macro_params,
            &self.params,
            layout,
            self.temporary_params.iter().chain(prior).copied(),
        )
    }

    pub(super) fn snapshot_needs_verification(&self) -> bool {
        !self.automated_params.is_empty()
            || !self.temporary_params.is_empty()
            || !self.pending_params.is_empty()
            || !self.macro_params.is_empty()
            || !self.released_macro_params.is_empty()
    }

    fn snapshots_preserve_bases(&self) -> bool {
        self.format == PluginFormat::Clap
    }

    pub(super) fn snapshot_expected(&self) -> Option<Vec<(u32, f64, bool)>> {
        if self.snapshots_preserve_bases() {
            // Automation and macro outputs are written into the saved state from the host's
            // persistent values. Independent user edits still need delivery verification.
            return self
                .pending_params
                .union(&self.released_macro_params)
                .filter(|id| {
                    self.pending_params.contains(id)
                        || (!self.macro_params.contains_key(id)
                            && !self.automated_params.contains_key(id)
                            && !self.temporary_params.contains(id))
                })
                .map(|&id| Some((id, *self.base_values.get(&id)?, true)))
                .collect();
        }
        let ids: BTreeSet<_> = self
            .temporary_params
            .iter()
            .chain(&self.pending_params)
            .chain(self.macro_params.keys())
            .chain(&self.released_macro_params)
            .copied()
            .collect();
        ids.into_iter()
            .map(|id| {
                let value = self
                    .macro_params
                    .get(&id)
                    .or_else(|| self.base_values.get(&id))?;
                Some((id, *value, !self.temporary_params.contains(&id)))
            })
            .collect()
    }

    /// Reinsert persistent values for controls whose live values may differ during automation.
    fn snapshot_with_param_bases(
        &self,
        state: Vec<u8>,
        base_changes: &BTreeMap<u32, f64>,
    ) -> Option<SavedPluginState> {
        if !self.snapshots_preserve_bases() {
            return Some(Arc::<[u8]>::from(state).into());
        }
        let ids = self
            .automated_params
            .keys()
            .chain(self.macro_params.keys())
            .chain(&self.temporary_params);
        let mut corrections = BTreeMap::new();
        for &id in ids {
            let base = base_changes
                .get(&id)
                .copied()
                .or_else(|| self.base_value(id));
            let value = match self.automated_params.get(&id) {
                Some(value) => value.or(base),
                None => self.macro_params.get(&id).copied().or(base),
            }?;
            corrections.insert(id, value);
        }
        if corrections.is_empty() {
            return Some(Arc::<[u8]>::from(state).into());
        }
        if corrections.len() > komponist_bridge_protocol::control::MAX_STATE_PARAMETER_BASES {
            return None;
        }
        Some(SavedPluginState {
            bytes: state.into(),
            parameter_bases: corrections,
        })
    }

    pub(super) fn accept_snapshot(
        &mut self,
        bytes: Vec<u8>,
        verified: Vec<(u32, f64)>,
        checked: bool,
    ) -> Option<SnapshotUpdate> {
        if (self.snapshot_needs_verification() && !checked)
            || (self.snapshots_preserve_bases()
                && self
                    .pending_params
                    .iter()
                    .any(|id| !verified.iter().any(|(verified_id, _)| id == verified_id)))
        {
            return None;
        }
        // Resolve the bases first, but keep the pending edits until the sidecar is valid.
        let base_changes = if checked {
            self.verified_base_changes(verified)
        } else {
            BTreeMap::new()
        };
        let state = self.snapshot_with_param_bases(bytes, &base_changes)?;
        // A capture during automation can contain different opaque bytes even when
        // the parameter bases and the independent plugin state have not changed.
        let macro_snapshot = (self.macro_changed || !state.parameter_bases.is_empty())
            && !self.plugin_state_dirty
            && self.pending_params.is_empty();
        let bases_changed = !base_changes.is_empty();
        for (id, value) in base_changes {
            self.base_values.insert(id, value);
            self.update_live_param(id, value);
        }
        if checked {
            if !self.snapshots_preserve_bases() {
                self.temporary_params.clear();
            }
            self.clear_pending_edits();
        }
        self.macro_changed = false;
        self.plugin_state_dirty = false;
        Some(SnapshotUpdate {
            state,
            macro_snapshot,
            bases_changed,
        })
    }

    fn verified_base_changes(&self, verified: Vec<(u32, f64)>) -> BTreeMap<u32, f64> {
        let mut changes = BTreeMap::<u32, f64>::new();
        for (id, value) in verified {
            if (self.pending_params.contains(&id) || self.released_macro_params.contains(&id))
                && !self.macro_params.contains_key(&id)
                && let Some(base) = changes.get(&id).copied().or_else(|| self.base_value(id))
                && (base - value).abs() > 1e-6 * base.abs().max(1.0)
            {
                changes.insert(id, value);
            }
        }
        changes
    }

    /// Updates the live cache without retaining a temporary value as a document edit.
    /// Returns whether an in-flight snapshot must be invalidated.
    pub(super) fn preview_param(&mut self, id: u32, value: f64) -> bool {
        if self.param(id).is_none() {
            return false;
        }
        let temporary = if let Some(&expected) = self.macro_params.get(&id) {
            let temporary = (expected - value).abs() > 1e-6 * expected.abs().max(1.0);
            self.macro_changed |= temporary;
            temporary
        } else {
            self.base_values.get(&id) != Some(&value)
        };
        if temporary {
            self.temporary_params.insert(id);
        }
        self.update_live_param(id, value);
        temporary && !self.snapshots_preserve_bases()
    }

    pub(super) fn set_automated_params(&mut self, mut params: BTreeMap<u32, Option<f64>>) -> bool {
        if !self.snapshots_preserve_bases() {
            return false;
        }
        // A compiled program can still refer to a parameter removed by a rescan.
        params.retain(|id, _| self.params.iter().any(|param| param.id == *id));
        if self.automated_params == params {
            return false;
        }
        // A program swap can remove a lane before audio restores the control. Keep
        // correcting any captured transient value until an explicit edit replaces it.
        self.temporary_params.extend(
            self.automated_params
                .keys()
                .filter(|id| !params.contains_key(id))
                .copied(),
        );
        self.automated_params = params;
        true
    }

    /// Returns the released base IDs when a snapshot must be invalidated.
    pub(super) fn set_macro_params(
        &mut self,
        values: BTreeMap<u32, f64>,
        running: bool,
    ) -> Option<Vec<u32>> {
        if self.macro_params == values {
            return None;
        }
        let previous = std::mem::replace(&mut self.macro_params, values);
        if self.snapshots_preserve_bases() {
            if previous.keys().eq(self.macro_params.keys())
                && previous.iter().all(|(id, value)| {
                    self.macro_params.get(id) == Some(value)
                        || self.automated_params.get(id).is_some_and(Option::is_some)
                })
            {
                // Live macro motion cannot supersede a snapshot which uses the model's output.
                return None;
            }
            for id in self
                .macro_params
                .keys()
                .filter(|id| !previous.contains_key(id))
            {
                // An explicit new mapping supersedes a manual write to the same target.
                self.pending_params.remove(id);
                self.pending_param_serials.remove(id);
                self.released_macro_params.remove(id);
            }
        }
        let mut released = Vec::new();
        for (id, value) in previous {
            if running
                && !self.macro_params.contains_key(&id)
                && self.base_values.insert(id, value) != Some(value)
            {
                self.released_macro_params.insert(id);
                released.push(id);
            }
        }
        self.macro_changed = true;
        Some(released)
    }

    fn update_live_param(&mut self, id: u32, value: f64) {
        let entry = self.values.entry(id).or_insert_with(|| ParamValue {
            id,
            value,
            text: String::new(),
        });
        if entry.value != value {
            entry.text.clear();
            entry.value = value;
        }
    }

    pub(super) fn record_edit(
        &mut self,
        id: u32,
        value: f64,
        serial: Option<NonZeroU32>,
    ) -> RecordedEdit {
        if self.param(id).is_none() {
            return RecordedEdit::Ignored;
        }
        if self.macro_params.contains_key(&id) {
            return RecordedEdit::Preview {
                invalidate: self.preview_param(id, value),
            };
        }
        // The engine reports a persistent edit only after ownership returns to the user.
        // Keep verification pending while that edit replaces the previous override.
        let replaced_override = self.temporary_params.remove(&id);
        let invalidate =
            serial.is_some() || replaced_override || self.base_values.get(&id) != Some(&value);
        if invalidate {
            self.pending_params.insert(id);
            if let Some(serial) = serial {
                self.pending_param_serials.insert(id, serial);
            } else {
                self.pending_param_serials.remove(&id);
            }
        }
        self.base_values.insert(id, value);
        self.update_live_param(id, value);
        RecordedEdit::Persistent { invalidate }
    }

    pub(super) fn clear_pending_edits(&mut self) {
        self.pending_params.clear();
        self.pending_param_serials.clear();
        self.released_macro_params.clear();
    }

    pub(super) fn retain_pending_edits(&mut self, later_edits: &BTreeSet<u32>) {
        self.pending_params.retain(|id| later_edits.contains(id));
        self.pending_param_serials
            .retain(|id, _| later_edits.contains(id));
        self.released_macro_params
            .retain(|id| later_edits.contains(id));
    }

    pub(super) fn accept_preset_values(&mut self, reported: ReportedPresetValues) {
        for (id, serial) in reported.superseded {
            self.clear_pending_param_edit(id, serial);
        }
        let settled: BTreeMap<_, _> = reported.settled.into_iter().collect();
        // Playback may have changed the values of controls it currently owns. A lane with
        // no current value leaves its control at the reported preset's base.
        for value in reported.values {
            let id = value.id;
            if !self.params.iter().any(|param| param.id == id) {
                continue;
            }
            let driven = matches!(self.automated_params.get(&id), Some(Some(_)))
                || self.macro_params.contains_key(&id);
            if !driven && let Some(&serial) = settled.get(&id) {
                self.clear_pending_param_edit(id, serial);
            }
            if self.pending_params.contains(&id) {
                continue;
            }
            if !driven {
                self.base_values.insert(id, value.value);
            }
            self.values.insert(id, value);
        }
    }

    fn clear_pending_param_edit(&mut self, id: u32, serial: NonZeroU32) {
        if self.pending_param_serials.get(&id) == Some(&serial) {
            self.pending_params.remove(&id);
            self.pending_param_serials.remove(&id);
        }
    }

    pub(super) fn restore_values(&mut self, values: Vec<ParamValue>, later_edits: &BTreeSet<u32>) {
        for value in values {
            if !later_edits.contains(&value.id) {
                self.base_values.insert(value.id, value.value);
                self.values.insert(value.id, value);
            }
        }
    }
}

#[cfg(test)]
mod tests;
