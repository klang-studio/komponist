//! Captured plugin-side edits (waveform markers, device data, #424): the parameter values to
//! verify and persist around one edit, and its result with the two captured states.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use komponist_bridge_protocol::control::MAX_STATE_PARAMETER_BASES;
use komponist_model::project::SavedPluginState;
use komponist_plugin_contract::native_layout::NativeLayout;
use komponist_plugin_contract::params::ParamInfo;
use komponist_plugin_contract::params::param_flags;
use komponist_plugin_contract::waveform_markers::{EditResult, EditStatus};

/// The result of one accepted captured edit request (waveform markers, device data).
#[derive(Clone, Debug, PartialEq)]
pub enum CapturedEditResult {
    /// The plugin applied and saved the edit. Both states use the plugin's project state format
    /// and carry the host-owned bases of parameters that automation or macros drive.
    Applied {
        previous_state: SavedPluginState,
        state: SavedPluginState,
    },
    /// The plugin declined the edit, or the target changed before it could be accepted.
    Rejected(EditStatus),
    /// The host could not complete the edit and capture its state.
    Failed(String),
}

impl CapturedEditResult {
    pub(crate) fn from_wire(
        result: EditResult,
        bases: &BTreeMap<u32, f64>,
        last_state: &mut Option<SavedPluginState>,
    ) -> Self {
        match result {
            EditResult::Applied {
                previous_state,
                state,
            } => {
                let saved = |bytes: Vec<u8>| SavedPluginState {
                    bytes: Arc::from(bytes),
                    parameter_bases: bases.clone(),
                };
                let state = saved(state);
                *last_state = Some(state.clone());
                Self::Applied {
                    previous_state: saved(previous_state),
                    state,
                }
            }
            EditResult::Rejected(status) => Self::Rejected(status),
            EditResult::Failed { message, .. } => Self::Failed(message),
        }
    }
}

/// Whether a layout edits waveform markers or device data. Persistent parameter edits of such a
/// device share the ordered control stream with captured edits and state restores, so a value
/// still on the render path cannot land after a restore.
pub(crate) fn has_captured_edits(layout: &NativeLayout) -> bool {
    layout.uses_device_data()
        || layout
            .pages
            .iter()
            .flat_map(|page| &page.cells)
            .any(|cell| {
                cell.graph
                    .as_ref()
                    .is_some_and(|graph| graph.waveform_markers)
            })
}

/// What a captured edit changes: the markers of one asset slot, or the device data.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CaptureScope {
    Markers(u32),
    DeviceData,
}

/// Parameter values to verify and persist around one captured edit. Values that automation or
/// macros drive stay host-owned bases next to the captured state, as for any snapshot.
#[derive(Debug, PartialEq)]
pub(crate) struct CaptureParameters {
    pub(crate) expected: Vec<(u32, f64)>,
    bases: BTreeMap<u32, f64>,
}

impl CaptureParameters {
    pub(crate) fn new(
        scope: CaptureScope,
        base: &BTreeMap<u32, f64>,
        automated: &BTreeMap<u32, Option<f64>>,
        macros: &BTreeMap<u32, f64>,
        inventory: &[ParamInfo],
        layout: Option<&NativeLayout>,
        retain: impl IntoIterator<Item = u32>,
    ) -> Option<Self> {
        let retained: BTreeSet<_> = retain.into_iter().collect();
        if automated.is_empty() && macros.is_empty() && retained.is_empty() {
            return Some(Self {
                expected: base.iter().map(|(&id, &value)| (id, value)).collect(),
                bases: BTreeMap::new(),
            });
        }

        // Driven values need the layout's graphs of the edit to know which controls affect it.
        let layout = layout?;
        let edited_graphs: Vec<_> = layout
            .pages
            .iter()
            .flat_map(|page| &page.cells)
            .filter_map(|cell| cell.graph.as_ref())
            .filter(|graph| match scope {
                CaptureScope::Markers(slot) => {
                    graph.waveform_markers && graph.asset_slot == Some(slot)
                }
                CaptureScope::DeviceData => graph.data_keys().next().is_some(),
            })
            .collect();
        if edited_graphs.is_empty()
            && !(scope == CaptureScope::DeviceData && layout.uses_device_data())
        {
            return None;
        }
        // Trim and discrete mode controls can affect which operations the plugin accepts.
        // Leave those controls in the live comparison with their persistent values.
        let affects_edit = |id| {
            inventory
                .iter()
                .find(|param| param.id == id)
                .is_none_or(|param| param.flags & param_flags::STEPPED != 0)
                || edited_graphs.iter().any(|graph| {
                    graph
                        .slots
                        .values()
                        .chain(
                            graph
                                .variants
                                .iter()
                                .flat_map(|variant| variant.slots.values()),
                        )
                        .any(|&wire| wire == id)
                })
        };
        let mut expected = Vec::with_capacity(base.len());
        let mut bases = BTreeMap::new();
        for (&id, &value) in base {
            let saved = automated
                .get(&id)
                .map(|automated| automated.unwrap_or(value))
                .or_else(|| macros.get(&id).copied())
                .or_else(|| retained.contains(&id).then_some(value));
            if let Some(saved) = saved {
                bases.insert(id, saved);
            }
            if saved.is_none() || affects_edit(id) {
                expected.push((id, saved.unwrap_or(value)));
            }
        }
        (bases.len() <= MAX_STATE_PARAMETER_BASES).then_some(Self { expected, bases })
    }

    pub(crate) fn persisted_ids(&self) -> Vec<u32> {
        self.bases.keys().copied().collect()
    }

    /// The persistent values to store next to the captured states.
    pub(crate) fn bases(&self) -> &BTreeMap<u32, f64> {
        &self.bases
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marker_edits_keep_driven_values_as_bases_next_to_the_state() {
        let layout = NativeLayout::parse(
            br#"{
                "default_locale":"en", "locales":["en"],
                "author_ids":{"b1_freq":42,"b1_type":7,"b2_gain":9},
                "pages":[{"key":"main","labels":{"en":"Main"},"columns":1,
                          "cells":[{"col":0,"row":0,"cols":1,"rows":1,"widget":"graph",
                                    "graph":{"kind":"waveform","asset_slot":0,
                                             "waveform_markers":true,"slots":{"start":9},
                                             "name":{"en":"Waveform"},"description":{"en":"Range"}}}]}]
            }"#,
        )
        .unwrap();
        let parameter = |id, flags| ParamInfo {
            id,
            name: String::new(),
            module: String::new(),
            min: 0.0,
            max: 1.0,
            default: 0.0,
            step_count: 0,
            flags,
        };
        let inventory = [
            parameter(42, 0),
            parameter(7, param_flags::STEPPED),
            parameter(9, 0),
        ];
        let base = [(42, 0.625), (7, 2.0), (9, 0.75)].into();
        let automated = [(42, None), (7, None)].into();
        let macros = [(9, 0.5)].into();
        let plan = CaptureParameters::new(
            CaptureScope::Markers(0),
            &base,
            &automated,
            &macros,
            &inventory,
            Some(&layout),
            [],
        )
        .unwrap();
        // Stepped and graph-bound controls must match live; the free control is persisted only.
        assert_eq!(plan.expected, [(7, 2.0), (9, 0.5)]);
        assert_eq!(plan.bases(), &[(7, 2.0), (9, 0.5), (42, 0.625)].into());
        // Driven values need the marker graph of the edited slot.
        assert!(
            CaptureParameters::new(
                CaptureScope::Markers(0),
                &base,
                &automated,
                &macros,
                &inventory,
                None,
                []
            )
            .is_none()
        );
        assert!(
            CaptureParameters::new(
                CaptureScope::Markers(1),
                &base,
                &automated,
                &macros,
                &inventory,
                Some(&layout),
                []
            )
            .is_none()
        );
        // A driver can be removed after submission while the instance still holds its value.
        let latest = CaptureParameters::new(
            CaptureScope::Markers(0),
            &[(42, 0.75), (7, 2.0), (9, 0.75)].into(),
            &BTreeMap::new(),
            &BTreeMap::new(),
            &inventory,
            Some(&layout),
            plan.persisted_ids(),
        )
        .unwrap();
        assert_eq!(latest.bases(), &[(7, 2.0), (9, 0.75), (42, 0.75)].into());

        let mut last = None;
        let result = CapturedEditResult::from_wire(
            EditResult::Applied {
                previous_state: vec![1],
                state: vec![2],
            },
            latest.bases(),
            &mut last,
        );
        let CapturedEditResult::Applied {
            previous_state,
            state,
        } = result
        else {
            panic!("an applied edit keeps both states");
        };
        assert_eq!(&*previous_state.bytes, [1]);
        assert_eq!(&*state.bytes, [2]);
        assert_eq!(previous_state.parameter_bases, *latest.bases());
        assert_eq!(last, Some(state));
    }
}
