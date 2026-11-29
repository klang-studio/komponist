//! Pixel's device state (Pixel proposal §7): the parameter map of the device core plus `wave` and
//! `seq` ([`crate::data`]). A preset carries its own data, and the modified flag („ *“) compares
//! the data as well as the parameters. One format, no migration (`AGENTS.md` rule 16).

use komponist_device_core::DeviceStateError;
use serde_json::Value;

use crate::SPEC;
use crate::data::{Data, SEQ_KEY, WAVE_KEY};
use crate::presets::preset_data;

/// `state` (a JSON object) with `data` under `wave` and `seq`; other keys stay.
fn put_data(state: Vec<u8>, data: &Data) -> Vec<u8> {
    let Ok(Value::Object(mut object)) = serde_json::from_slice::<Value>(&state) else {
        return state;
    };
    object.insert(WAVE_KEY.into(), data.wave_json());
    object.insert(SEQ_KEY.into(), data.seq_json());
    serde_json::to_vec(&Value::Object(object)).unwrap_or(state)
}

/// The device state of plain `values` (by wire id) and `data`.
pub fn encode_state(values: &[f64], data: &Data) -> Vec<u8> {
    put_data(SPEC.encode_state(values), data)
}

/// The plain values (by wire id) and the data of `state`; no state gives the defaults and „Init“'s
/// data.
pub fn decode_state(state: Option<&[u8]>) -> Result<(Vec<f64>, Data), DeviceStateError> {
    let values = SPEC.decode_state(state)?;
    Ok((values, Data::from_state(state)))
}

/// `state` with `data` instead of its wave and steps, the parameters and other keys kept (an edit
/// in a step editor). `None` for an unreadable state ([`komponist_device_core::Spec::state_error`]).
pub fn with_data(state: Option<&[u8]>, data: &Data) -> Option<Vec<u8>> {
    if SPEC.state_error(state).is_some() {
        return None;
    }
    let base = match state {
        Some(bytes) => bytes.to_vec(),
        None => SPEC.encode_state(&SPEC.defaults()),
    };
    Some(put_data(base, data))
}

/// The device state after loading preset `index` into a device with state `old`: the preset's
/// parameters, name and data; other keys of `old` stay. `None` if there is no such preset.
pub fn preset_state(old: Option<&[u8]>, index: usize) -> Option<Vec<u8>> {
    let state = SPEC.preset_state(old, index)?;
    Some(put_data(state, &preset_data(index)?))
}

/// The preset `state` says it loaded and whether the parameters or the data differ from it now
/// („ *“). `None` for a state without a (known) preset.
pub fn loaded_preset(state: Option<&[u8]>) -> Option<(usize, bool)> {
    let (index, params_differ) = SPEC.loaded_preset(state)?;
    let data_differs = Data::from_state(state) != preset_data(index)?;
    Some((index, params_differ || data_differs))
}
