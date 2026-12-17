//! Test instrument for komponist's device-data path (#424): see the README. Plain `clap-sys`,
//! one plugin per factory. Main-thread state lives in `Main`, audio-thread state in `Audio`; the
//! parameters are atomics both read.

use std::cell::UnsafeCell;
use std::ffi::{CStr, c_char, c_void};
use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};

use clap_sys::entry::clap_plugin_entry;
use clap_sys::events::{
    CLAP_CORE_EVENT_SPACE_ID, CLAP_EVENT_DONT_RECORD, CLAP_EVENT_NOTE_OFF, CLAP_EVENT_NOTE_ON,
    CLAP_EVENT_PARAM_VALUE, clap_event_header, clap_event_note, clap_event_param_value,
    clap_input_events, clap_output_events,
};
use clap_sys::ext::audio_ports::{
    CLAP_AUDIO_PORT_IS_MAIN, CLAP_EXT_AUDIO_PORTS, CLAP_PORT_STEREO, clap_audio_port_info,
    clap_plugin_audio_ports,
};
use clap_sys::ext::note_ports::{
    CLAP_EXT_NOTE_PORTS, CLAP_NOTE_DIALECT_CLAP, clap_note_port_info, clap_plugin_note_ports,
};
use clap_sys::ext::params::{
    CLAP_EXT_PARAMS, CLAP_PARAM_IS_AUTOMATABLE, CLAP_PARAM_IS_STEPPED, clap_host_params,
    clap_param_info, clap_plugin_params,
};
use clap_sys::ext::state::{CLAP_EXT_STATE, clap_host_state, clap_plugin_state};
use clap_sys::factory::plugin_factory::{CLAP_PLUGIN_FACTORY_ID, clap_plugin_factory};
use clap_sys::host::clap_host;
use clap_sys::id::{CLAP_INVALID_ID, clap_id};
use clap_sys::plugin::{clap_plugin, clap_plugin_descriptor};
use clap_sys::process::{CLAP_PROCESS_CONTINUE, clap_process, clap_process_status};
use clap_sys::stream::{clap_istream, clap_ostream};
use clap_sys::version::CLAP_VERSION;
use komponist_plugin_contract::device_data::{self, Array, Edit, EditStatus, Request, Snapshot};
use komponist_plugin_contract::signal_taps::{self, Descriptor, MAX_STEP_FRAME, StepPositions};

/// The plugin's CLAP ID.
pub const ID: &CStr = c"org.klang-studio.komponist.test-data";

/// `(id, name, min, max, default)` of every parameter.
pub const PARAMS: [(u32, &CStr, f64, f64, f64); 14] = [
    (1, c"A On", 0.0, 1.0, 1.0),
    (2, c"A Length", 1.0, 16.0, 16.0),
    (3, c"A Loop Start", 0.0, 15.0, 0.0),
    (4, c"A Loop End", 0.0, 15.0, 15.0),
    (5, c"A Release", 0.0, 15.0, 15.0),
    (11, c"B On", 0.0, 1.0, 1.0),
    (12, c"B Length", 1.0, 16.0, 16.0),
    (13, c"B Loop Start", 0.0, 15.0, 0.0),
    (14, c"B Loop End", 0.0, 15.0, 15.0),
    (15, c"B Release", 0.0, 15.0, 15.0),
    (20, c"Grid Edit", 0.0, 1.0, 0.0),
    (30, c"Couple", 0.0, 15.0, 0.0),
    (31, c"Coupled", 0.0, 15.0, 0.0),
    (32, c"Coupled Recorded", 0.0, 15.0, 0.0),
];
/// A host value of this parameter also sets [`COUPLED`] and [`COUPLED_RECORDED`] (#477).
pub const COUPLE: u32 = 30;
/// Follows [`COUPLE`], reported flagged `CLAP_EVENT_DONT_RECORD` like a coupled parameter.
pub const COUPLED: u32 = 31;
/// Follows [`COUPLE`], reported without the flag, the way an edit in a plugin GUI would be.
pub const COUPLED_RECORDED: u32 = 32;
/// Lane A's length parameter, which action 2 sets.
pub const A_LEN: u32 = 2;
/// Lane B's length parameter.
pub const B_LEN: u32 = 12;
/// The toggle that makes the grid drawable.
pub const GRID_EDIT: u32 = 20;
/// `(length, min, max, default)` of `lane.a`, `lane.b` and `grid`, as the layout declares them.
pub const ARRAYS: [(usize, i16, i16, i16); 3] = [(16, 0, 15, 0), (16, -8, 7, 0), (8, 0, 7, 4)];
/// The actions: ramp lane A, shorten lane A (sets `A_LEN` to 4), zero lane B.
pub const ACTIONS: [u32; 3] = [1, 2, 10];

const STATE_MAGIC: &[u8; 4] = b"KPTD";
const TAP: Descriptor = Descriptor::new(
    "steps",
    signal_taps::STEP_POSITIONS,
    1,
    4 * MAX_STEP_FRAME as u32,
);

/// The native layout (`org.klang-studio.komponist.device-layout`).
pub const LAYOUT: &str = r#"{
  "default_locale": "en", "locales": ["en", "de"],
  "required_capabilities": ["device-data", "cell-selections"],
  "device_data": [
    {"key": "lane.a", "len": 16, "min": 0, "max": 15, "default": 0, "style": "stack"},
    {"key": "lane.b", "len": 16, "min": -8, "max": 7, "default": 0, "style": "bipolar"},
    {"key": "grid", "len": 8, "min": 0, "max": 7, "default": 4}
  ],
  "metadata": {"names": {"en": "Test Data", "de": "Testdaten"}},
  "pages": [{"key": "steps", "labels": {"en": "Steps", "de": "Schritte"}, "columns": 10, "cells": [
    {"widget": "graph", "col": 0, "row": 0, "cols": 8, "rows": 3, "half": "top", "follows": "lane",
     "graph": {"kind": "steps", "name": {"en": "Steps", "de": "Schritte"},
               "description": {"en": "Step values of the lane", "de": "Schrittwerte der Spur"},
               "signal_taps": {"playheads": "steps"}, "actions": "template",
               "variants": [
                 {"name": {"en": "Lane A", "de": "Spur A"},
                  "slots": {"on": 1, "len": 2, "loop_start": 3, "loop_end": 4, "release": 5},
                  "data": {"values": "lane.a"}},
                 {"name": {"en": "Lane B", "de": "Spur B"},
                  "slots": {"on": 11, "len": 12, "loop_start": 13, "loop_end": 14, "release": 15},
                  "data": {"values": "lane.b"}}]}},
    {"widget": "selector", "col": 0, "row": 2, "cols": 8, "rows": 1, "half": "bottom",
     "selector": {"key": "lane", "labels": {"en": "Lane", "de": "Spur"},
                  "options": [{"en": "A"}, {"en": "B"}]}},
    {"widget": "graph", "col": 8, "row": 0, "cols": 2, "rows": 1,
     "graph": {"kind": "sample_grid", "name": {"en": "Grid", "de": "Raster"},
               "description": {"en": "One period", "de": "Eine Periode"}, "data": {"values": "grid"}}},
    {"widget": "toggle_button", "col": 8, "row": 1, "cols": 2, "rows": 1, "half": "top",
     "param_id": 20, "labels": {"en": "Draw", "de": "Zeichnen"}},
    {"widget": "action_menu", "col": 8, "row": 2, "cols": 2, "rows": 1, "half": "bottom",
     "key": "template", "follows": "lane", "labels": {"en": "Template", "de": "Vorlage"},
     "actions": [[{"id": 1, "labels": {"en": "Ramp", "de": "Rampe"}},
                  {"id": 2, "labels": {"en": "Short", "de": "Kurz"}}],
                 [{"id": 10, "labels": {"en": "Zero", "de": "Null"}}]]}
  ]}]
}"#;

/// Main-thread state: the arrays and their revision.
struct Main {
    arrays: [Vec<i16>; 3],
    revision: u64,
}

/// Audio-thread state.
struct Audio {
    held: u32,
    step: u32,
    mask: u32,
    frame: [f32; MAX_STEP_FRAME],
    frame_written: bool,
}

struct Plugin {
    clap: clap_plugin,
    host: *const clap_host,
    params: [AtomicU64; PARAMS.len()],
    /// Parameters an action or [`COUPLE`] changed, to report to the host as output events.
    changed: AtomicU32,
    active: AtomicBool,
    main: UnsafeCell<Main>,
    audio: UnsafeCell<Audio>,
}

fn param_index(id: u32) -> Option<usize> {
    PARAMS.iter().position(|p| p.0 == id)
}

impl Plugin {
    /// # Safety
    /// `plugin` is a live instance this library created.
    unsafe fn get<'a>(plugin: *const clap_plugin) -> &'a Plugin {
        // SAFETY: `plugin_data` points to the boxed `Plugin` that owns this `clap_plugin`.
        unsafe { &*((*plugin).plugin_data as *const Plugin) }
    }

    fn value(&self, id: u32) -> f64 {
        param_index(id).map_or(0.0, |i| {
            f64::from_bits(self.params[i].load(Ordering::Relaxed))
        })
    }

    fn set_value(&self, id: u32, value: f64) {
        if let Some(i) = param_index(id).filter(|_| value.is_finite()) {
            let (_, _, min, max, _) = PARAMS[i];
            self.params[i].store(value.clamp(min, max).to_bits(), Ordering::Relaxed);
        }
    }

    /// # Safety
    /// Main thread only.
    #[allow(clippy::mut_from_ref)]
    unsafe fn main(&self) -> &mut Main {
        // SAFETY: Only main-thread callbacks call this, and never re-entrantly.
        unsafe { &mut *self.main.get() }
    }

    /// # Safety
    /// Audio thread only.
    #[allow(clippy::mut_from_ref)]
    unsafe fn audio(&self) -> &mut Audio {
        // SAFETY: Only audio-thread callbacks call this, and never re-entrantly.
        unsafe { &mut *self.audio.get() }
    }

    fn host_extension<T>(&self, id: &CStr) -> Option<&T> {
        // SAFETY: The host outlives the plugin and answers its own extension IDs.
        unsafe {
            let get = (*self.host).get_extension?;
            get(self.host, id.as_ptr()).cast::<T>().as_ref()
        }
    }

    fn mark_dirty(&self) {
        if let Some(state) = self.host_extension::<clap_host_state>(CLAP_EXT_STATE)
            && let Some(mark) = state.mark_dirty
        {
            // SAFETY: The host's own callback with its own pointer, on the main thread.
            unsafe { mark(self.host) };
        }
    }

    fn request_flush(&self) {
        if let Some(params) = self.host_extension::<clap_host_params>(CLAP_EXT_PARAMS)
            && let Some(flush) = params.request_flush
        {
            // SAFETY: The host's own callback with its own pointer, on the main thread.
            unsafe { flush(self.host) };
        }
    }

    fn snapshot(&self, main: &Main) -> Snapshot {
        let grid_editable = self.value(GRID_EDIT) >= 0.5;
        Snapshot {
            revision: main.revision,
            arrays: main
                .arrays
                .iter()
                .enumerate()
                .map(|(index, values)| Array {
                    editable: index != 2 || grid_editable,
                    values: values.clone(),
                })
                .collect(),
        }
    }

    fn edit(&self, main: &mut Main, request: &Request) -> EditStatus {
        if request.revision != main.revision {
            return EditStatus::Stale;
        }
        let before = main.arrays.clone();
        let mut parameters_changed = false;
        match &request.edit {
            Edit::Write {
                array,
                offset,
                values,
            } => {
                let index = usize::from(*array);
                let Some(&(len, min, max, _)) = ARRAYS.get(index) else {
                    return EditStatus::Invalid;
                };
                let start = usize::from(*offset);
                if values.is_empty()
                    || start + values.len() > len
                    || values.iter().any(|value| !(min..=max).contains(value))
                {
                    return EditStatus::Invalid;
                }
                if index == 2 && self.value(GRID_EDIT) < 0.5 {
                    return EditStatus::Unavailable;
                }
                main.arrays[index][start..start + values.len()].copy_from_slice(values);
            }
            Edit::Action { id: 1 } => {
                main.arrays[0] = (0..16).collect();
            }
            Edit::Action { id: 2 } => {
                main.arrays[0] = [15, 10, 5, 0].into_iter().chain([0; 12]).collect();
                if self.value(A_LEN) != 4.0 {
                    parameters_changed = true;
                    self.set_value(A_LEN, 4.0);
                    self.changed
                        .fetch_or(1 << param_index(A_LEN).unwrap(), Ordering::Relaxed);
                    self.request_flush();
                }
            }
            Edit::Action { id: 10 } => {
                main.arrays[1] = vec![0; 16];
            }
            Edit::Action { .. } => return EditStatus::Invalid,
        }
        if main.arrays == before && !parameters_changed {
            return EditStatus::Unchanged;
        }
        main.revision += 1;
        self.mark_dirty();
        EditStatus::Applied
    }

    fn save(&self, main: &Main) -> Vec<u8> {
        let mut out = STATE_MAGIC.to_vec();
        for (id, ..) in PARAMS {
            out.extend(self.value(id).to_le_bytes());
        }
        for values in &main.arrays {
            for value in values {
                out.extend(value.to_le_bytes());
            }
        }
        out
    }

    fn load(&self, main: &mut Main, bytes: &[u8]) -> bool {
        let arrays_len: usize = ARRAYS.iter().map(|a| a.0 * 2).sum();
        let Some(rest) = bytes.strip_prefix(STATE_MAGIC.as_slice()) else {
            return false;
        };
        if rest.len() != PARAMS.len() * 8 + arrays_len {
            return false;
        }
        let (params, mut arrays) = rest.split_at(PARAMS.len() * 8);
        let mut loaded: [Vec<i16>; 3] = Default::default();
        for (index, &(len, min, max, _)) in ARRAYS.iter().enumerate() {
            let (values, tail) = arrays.split_at(len * 2);
            arrays = tail;
            loaded[index] = values
                .as_chunks::<2>()
                .0
                .iter()
                .map(|b| i16::from_le_bytes(*b))
                .collect();
            if loaded[index].iter().any(|v| !(min..=max).contains(v)) {
                return false;
            }
        }
        let values: Vec<f64> = params
            .as_chunks::<8>()
            .0
            .iter()
            .map(|bytes| f64::from_le_bytes(*bytes))
            .collect();
        if values.iter().any(|value| !value.is_finite()) {
            return false;
        }
        for ((id, ..), value) in PARAMS.iter().zip(values) {
            self.set_value(*id, value);
        }
        main.arrays = loaded;
        main.revision += 1;
        true
    }

    /// Audio thread. The step frame of this block: one voice, playing while a note is held.
    fn write_frame(&self, audio: &mut Audio) {
        let lengths = [
            self.value(A_LEN).round().clamp(1.0, 16.0) as u32,
            self.value(B_LEN).round().clamp(1.0, 16.0) as u32,
            ARRAYS[2].0 as u32,
        ];
        let (held, step) = (audio.held > 0, audio.step);
        StepPositions::write(&mut audio.frame, 1, ARRAYS.len(), |array, _| {
            held.then(|| (step % lengths[array]) as u16)
        });
        audio.frame_written = true;
    }
}

fn write_cstr(out: &mut [c_char], text: &CStr) {
    for (slot, &byte) in out.iter_mut().zip(text.to_bytes_with_nul()) {
        *slot = byte as c_char;
    }
}

// Lifecycle.

unsafe extern "C" fn init(_plugin: *const clap_plugin) -> bool {
    true
}

unsafe extern "C" fn destroy(plugin: *const clap_plugin) {
    // SAFETY: The host destroys each instance once; the box came from `create_plugin`.
    drop(unsafe { Box::from_raw((*plugin).plugin_data as *mut Plugin) });
}

unsafe extern "C" fn activate(
    plugin: *const clap_plugin,
    _rate: f64,
    _min: u32,
    _max: u32,
) -> bool {
    // SAFETY: A live instance.
    unsafe { Plugin::get(plugin) }
        .active
        .store(true, Ordering::Relaxed);
    true
}

unsafe extern "C" fn deactivate(plugin: *const clap_plugin) {
    // SAFETY: A live instance.
    unsafe { Plugin::get(plugin) }
        .active
        .store(false, Ordering::Relaxed);
}

unsafe extern "C" fn start_processing(_plugin: *const clap_plugin) -> bool {
    true
}

unsafe extern "C" fn stop_processing(_plugin: *const clap_plugin) {}

unsafe extern "C" fn reset(plugin: *const clap_plugin) {
    // SAFETY: A live instance on its audio thread.
    let audio = unsafe { Plugin::get(plugin).audio() };
    audio.held = 0;
    audio.step = 0;
    audio.frame_written = false;
}

/// Applies input events (notes, parameter values) and reports parameters an action or
/// [`COUPLE`] changed.
unsafe fn handle_events(
    plugin: &Plugin,
    audio: Option<&mut Audio>,
    input: *const clap_input_events,
    output: *const clap_output_events,
) {
    let mut audio = audio;
    // SAFETY: The host's event lists live through this call.
    unsafe {
        if let Some(input) = input.as_ref()
            && let (Some(size), Some(get)) = (input.size, input.get)
        {
            for index in 0..size(input) {
                let header = get(input, index);
                if header.is_null() || (*header).space_id != CLAP_CORE_EVENT_SPACE_ID {
                    continue;
                }
                match (*header).type_ {
                    CLAP_EVENT_NOTE_ON => {
                        if let Some(audio) = audio.as_deref_mut() {
                            audio.held += 1;
                        }
                    }
                    CLAP_EVENT_NOTE_OFF => {
                        let note = &*(header as *const clap_event_note);
                        if let Some(audio) = audio.as_deref_mut() {
                            // A wildcard note-off releases every held note.
                            audio.held = if note.key < 0 {
                                0
                            } else {
                                audio.held.saturating_sub(1)
                            };
                        }
                    }
                    CLAP_EVENT_PARAM_VALUE => {
                        let event = &*(header as *const clap_event_param_value);
                        plugin.set_value(event.param_id, event.value);
                        if event.param_id == COUPLE {
                            for id in [COUPLED, COUPLED_RECORDED] {
                                plugin.set_value(id, event.value);
                                plugin
                                    .changed
                                    .fetch_or(1 << param_index(id).unwrap(), Ordering::Relaxed);
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        let changed = plugin.changed.swap(0, Ordering::Relaxed);
        if let Some(output) = output.as_ref()
            && let Some(push) = output.try_push
        {
            for (index, &(id, ..)) in PARAMS.iter().enumerate() {
                if changed & (1 << index) == 0 {
                    continue;
                }
                let event = clap_event_param_value {
                    header: clap_event_header {
                        size: size_of::<clap_event_param_value>() as u32,
                        time: 0,
                        space_id: CLAP_CORE_EVENT_SPACE_ID,
                        type_: CLAP_EVENT_PARAM_VALUE,
                        flags: if id == COUPLED {
                            CLAP_EVENT_DONT_RECORD
                        } else {
                            0
                        },
                    },
                    param_id: id,
                    cookie: ptr::null_mut(),
                    note_id: -1,
                    port_index: -1,
                    channel: -1,
                    key: -1,
                    value: plugin.value(id),
                };
                if !push(output, &event.header) {
                    // Report it with the next flush or block.
                    plugin.changed.fetch_or(1 << index, Ordering::Relaxed);
                }
            }
        }
    }
}

unsafe extern "C" fn process(
    plugin: *const clap_plugin,
    process: *const clap_process,
) -> clap_process_status {
    // SAFETY: A live instance on its audio thread; the host's process data lives through the call.
    unsafe {
        let plugin = Plugin::get(plugin);
        let process = &*process;
        let audio = plugin.audio();
        handle_events(plugin, Some(audio), process.in_events, process.out_events);
        for port in 0..process.audio_outputs_count as usize {
            let buffer = &*process.audio_outputs.add(port);
            for channel in 0..buffer.channel_count as usize {
                let data = *buffer.data32.add(channel);
                if !data.is_null() {
                    std::slice::from_raw_parts_mut(data, process.frames_count as usize).fill(0.0);
                }
            }
        }
        if audio.held > 0 {
            audio.step = audio.step.wrapping_add(1);
        }
        if audio.mask & 1 != 0 {
            plugin.write_frame(audio);
        }
    }
    CLAP_PROCESS_CONTINUE
}

unsafe extern "C" fn on_main_thread(_plugin: *const clap_plugin) {}

// Extensions.

unsafe extern "C" fn params_count(_plugin: *const clap_plugin) -> u32 {
    PARAMS.len() as u32
}

unsafe extern "C" fn params_info(
    _plugin: *const clap_plugin,
    index: u32,
    info: *mut clap_param_info,
) -> bool {
    let Some(&(id, name, min, max, default)) = PARAMS.get(index as usize) else {
        return false;
    };
    // SAFETY: The host passes writable storage for one info.
    let info = unsafe { &mut *info };
    info.id = id;
    info.flags = CLAP_PARAM_IS_STEPPED | CLAP_PARAM_IS_AUTOMATABLE;
    info.cookie = ptr::null_mut();
    info.name = [0; clap_sys::string_sizes::CLAP_NAME_SIZE];
    write_cstr(&mut info.name, name);
    info.module = [0; clap_sys::string_sizes::CLAP_PATH_SIZE];
    info.min_value = min;
    info.max_value = max;
    info.default_value = default;
    true
}

unsafe extern "C" fn params_value(plugin: *const clap_plugin, id: clap_id, out: *mut f64) -> bool {
    if param_index(id).is_none() {
        return false;
    }
    // SAFETY: A live instance and a writable output.
    unsafe { *out = Plugin::get(plugin).value(id) };
    true
}

unsafe extern "C" fn params_to_text(
    _plugin: *const clap_plugin,
    id: clap_id,
    value: f64,
    out: *mut c_char,
    capacity: u32,
) -> bool {
    if param_index(id).is_none() || capacity == 0 {
        return false;
    }
    let text = format!("{}\0", value.round() as i64);
    let n = text.len().min(capacity as usize);
    // SAFETY: The output holds `capacity` bytes.
    unsafe {
        ptr::copy_nonoverlapping(text.as_ptr().cast(), out, n);
        *out.add(n - 1) = 0;
    }
    true
}

unsafe extern "C" fn params_from_text(
    _plugin: *const clap_plugin,
    id: clap_id,
    text: *const c_char,
    out: *mut f64,
) -> bool {
    // SAFETY: The host passes a NUL-terminated string and a writable output.
    unsafe {
        let Some(value) = CStr::from_ptr(text)
            .to_str()
            .ok()
            .and_then(|t| t.trim().parse::<f64>().ok())
        else {
            return false;
        };
        if param_index(id).is_none() || !value.is_finite() {
            return false;
        }
        *out = value;
    }
    true
}

unsafe extern "C" fn params_flush(
    plugin: *const clap_plugin,
    input: *const clap_input_events,
    output: *const clap_output_events,
) {
    // SAFETY: A live instance; `flush` runs while not processing, so no audio state is touched.
    unsafe { handle_events(Plugin::get(plugin), None, input, output) };
}

static PARAMS_EXT: clap_plugin_params = clap_plugin_params {
    count: Some(params_count),
    get_info: Some(params_info),
    get_value: Some(params_value),
    value_to_text: Some(params_to_text),
    text_to_value: Some(params_from_text),
    flush: Some(params_flush),
};

unsafe extern "C" fn state_save(plugin: *const clap_plugin, stream: *const clap_ostream) -> bool {
    // SAFETY: A live instance on its main thread; the host's stream lives through the call.
    unsafe {
        let plugin = Plugin::get(plugin);
        let bytes = plugin.save(plugin.main());
        let Some(write) = (*stream).write else {
            return false;
        };
        let mut rest = bytes.as_slice();
        while !rest.is_empty() {
            let n = write(stream, rest.as_ptr().cast(), rest.len() as u64);
            if n <= 0 {
                return false;
            }
            rest = &rest[n as usize..];
        }
        true
    }
}

unsafe extern "C" fn state_load(plugin: *const clap_plugin, stream: *const clap_istream) -> bool {
    // SAFETY: A live instance on its main thread; the host's stream lives through the call.
    unsafe {
        let plugin = Plugin::get(plugin);
        let Some(read) = (*stream).read else {
            return false;
        };
        let mut bytes = Vec::new();
        let mut chunk = [0u8; 256];
        loop {
            let n = read(stream, chunk.as_mut_ptr().cast(), chunk.len() as u64);
            if n < 0 || bytes.len() > 4096 {
                return false;
            }
            if n == 0 {
                break;
            }
            bytes.extend_from_slice(&chunk[..n as usize]);
        }
        plugin.load(plugin.main(), &bytes)
    }
}

static STATE_EXT: clap_plugin_state = clap_plugin_state {
    save: Some(state_save),
    load: Some(state_load),
};

unsafe extern "C" fn note_ports_count(_plugin: *const clap_plugin, is_input: bool) -> u32 {
    u32::from(is_input)
}

unsafe extern "C" fn note_ports_get(
    _plugin: *const clap_plugin,
    index: u32,
    is_input: bool,
    info: *mut clap_note_port_info,
) -> bool {
    if !is_input || index != 0 {
        return false;
    }
    // SAFETY: Writable storage for one info.
    let info = unsafe { &mut *info };
    info.id = 0;
    info.supported_dialects = CLAP_NOTE_DIALECT_CLAP;
    info.preferred_dialect = CLAP_NOTE_DIALECT_CLAP;
    info.name = [0; clap_sys::string_sizes::CLAP_NAME_SIZE];
    write_cstr(&mut info.name, c"Notes");
    true
}

static NOTE_PORTS_EXT: clap_plugin_note_ports = clap_plugin_note_ports {
    count: Some(note_ports_count),
    get: Some(note_ports_get),
};

unsafe extern "C" fn audio_ports_count(_plugin: *const clap_plugin, is_input: bool) -> u32 {
    u32::from(!is_input)
}

unsafe extern "C" fn audio_ports_get(
    _plugin: *const clap_plugin,
    index: u32,
    is_input: bool,
    info: *mut clap_audio_port_info,
) -> bool {
    if is_input || index != 0 {
        return false;
    }
    // SAFETY: Writable storage for one info.
    let info = unsafe { &mut *info };
    info.id = 0;
    info.name = [0; clap_sys::string_sizes::CLAP_NAME_SIZE];
    write_cstr(&mut info.name, c"Out");
    info.flags = CLAP_AUDIO_PORT_IS_MAIN;
    info.channel_count = 2;
    info.port_type = CLAP_PORT_STEREO.as_ptr();
    info.in_place_pair = CLAP_INVALID_ID;
    true
}

static AUDIO_PORTS_EXT: clap_plugin_audio_ports = clap_plugin_audio_ports {
    count: Some(audio_ports_count),
    get: Some(audio_ports_get),
};

#[repr(C)]
struct LayoutExtension {
    get_layout: unsafe extern "C" fn(*const clap_plugin, *mut u8, u32, *mut u32) -> u32,
}

unsafe extern "C" fn get_layout(
    _plugin: *const clap_plugin,
    destination: *mut u8,
    capacity: u32,
    required_or_written: *mut u32,
) -> u32 {
    const OK: u32 = 0;
    const BUFFER_TOO_SMALL: u32 = 2;
    const ERROR: u32 = 3;
    if required_or_written.is_null() {
        return ERROR;
    }
    let len = LAYOUT.len() as u32;
    // SAFETY: A writable length; the destination holds `capacity` bytes when larger.
    unsafe {
        required_or_written.write(len);
        if len > capacity {
            return BUFFER_TOO_SMALL;
        }
        if destination.is_null() {
            return ERROR;
        }
        ptr::copy_nonoverlapping(LAYOUT.as_ptr(), destination, LAYOUT.len());
    }
    OK
}

static LAYOUT_EXT: LayoutExtension = LayoutExtension { get_layout };

unsafe extern "C" fn data_snapshot(
    plugin: *const c_void,
    destination: *mut u8,
    capacity: u32,
) -> u32 {
    // SAFETY: A live instance on its main thread; the destination holds `capacity` bytes.
    unsafe {
        let plugin = Plugin::get(plugin.cast());
        let snapshot = plugin.snapshot(plugin.main());
        let out = std::slice::from_raw_parts_mut(destination, capacity as usize);
        snapshot.encode(out).map_or(0, |n| n as u32)
    }
}

unsafe extern "C" fn data_edit(plugin: *const c_void, source: *const u8, length: u32) -> u32 {
    // SAFETY: A live instance on its main thread; the source holds `length` bytes.
    unsafe {
        let plugin = Plugin::get(plugin.cast());
        let bytes = std::slice::from_raw_parts(source, length as usize);
        let Some(request) = Request::decode(bytes) else {
            return EditStatus::Invalid as u32;
        };
        plugin.edit(plugin.main(), &request) as u32
    }
}

static DATA_EXT: device_data::Extension = device_data::Extension {
    snapshot: Some(data_snapshot),
    edit: Some(data_edit),
};

unsafe extern "C" fn taps_count(_plugin: *const c_void) -> u32 {
    1
}

unsafe extern "C" fn taps_info(_plugin: *const c_void, index: u32, out: *mut Descriptor) -> u32 {
    if index != 0 {
        return 0;
    }
    // SAFETY: Writable storage for one descriptor.
    unsafe { out.write(TAP) };
    1
}

unsafe extern "C" fn taps_begin(plugin: *const c_void, mask: u32) {
    // SAFETY: A live instance on its audio thread.
    unsafe {
        let audio = Plugin::get(plugin.cast()).audio();
        audio.mask = mask;
        audio.frame_written = false;
    }
}

unsafe extern "C" fn taps_read(
    plugin: *const c_void,
    index: u32,
    out: *mut f32,
    capacity: u32,
) -> u32 {
    // SAFETY: A live instance on its audio thread; the output holds `capacity` samples.
    unsafe {
        let audio = Plugin::get(plugin.cast()).audio();
        if index != 0 || !audio.frame_written || (capacity as usize) < MAX_STEP_FRAME {
            return 0;
        }
        ptr::copy_nonoverlapping(audio.frame.as_ptr(), out, MAX_STEP_FRAME);
        MAX_STEP_FRAME as u32
    }
}

static TAPS_EXT: signal_taps::Extension = signal_taps::Extension {
    count: Some(taps_count),
    info: Some(taps_info),
    begin: Some(taps_begin),
    read: Some(taps_read),
};

unsafe extern "C" fn get_extension(
    _plugin: *const clap_plugin,
    id: *const c_char,
) -> *const c_void {
    // SAFETY: The host passes a NUL-terminated ID.
    let id = unsafe { CStr::from_ptr(id) };
    let table: *const c_void = if id == CLAP_EXT_PARAMS {
        ptr::from_ref(&PARAMS_EXT).cast()
    } else if id == CLAP_EXT_STATE {
        ptr::from_ref(&STATE_EXT).cast()
    } else if id == CLAP_EXT_NOTE_PORTS {
        ptr::from_ref(&NOTE_PORTS_EXT).cast()
    } else if id == CLAP_EXT_AUDIO_PORTS {
        ptr::from_ref(&AUDIO_PORTS_EXT).cast()
    } else if id == komponist_plugin_contract::native_layout::EXTENSION_ID {
        ptr::from_ref(&LAYOUT_EXT).cast()
    } else if id == device_data::EXTENSION_ID {
        ptr::from_ref(&DATA_EXT).cast()
    } else if id == signal_taps::EXTENSION_ID {
        ptr::from_ref(&TAPS_EXT).cast()
    } else {
        ptr::null()
    };
    table
}

// Factory and entry.

struct Descriptor_(clap_plugin_descriptor);
// SAFETY: The descriptor points only to static, immutable strings.
unsafe impl Sync for Descriptor_ {}

struct Features([*const c_char; 3]);
// SAFETY: Static, immutable C strings.
unsafe impl Sync for Features {}

static FEATURES: Features =
    Features([c"instrument".as_ptr(), c"synthesizer".as_ptr(), ptr::null()]);

static DESCRIPTOR: Descriptor_ = Descriptor_(clap_plugin_descriptor {
    clap_version: CLAP_VERSION,
    id: ID.as_ptr(),
    name: c"kp-test-data".as_ptr(),
    vendor: c"klang-studio".as_ptr(),
    url: c"".as_ptr(),
    manual_url: c"".as_ptr(),
    support_url: c"".as_ptr(),
    version: c"0.1.0".as_ptr(),
    description: c"Device-data test instrument".as_ptr(),
    features: FEATURES.0.as_ptr(),
});

unsafe extern "C" fn factory_count(_factory: *const clap_plugin_factory) -> u32 {
    1
}

unsafe extern "C" fn factory_descriptor(
    _factory: *const clap_plugin_factory,
    index: u32,
) -> *const clap_plugin_descriptor {
    if index == 0 {
        &DESCRIPTOR.0
    } else {
        ptr::null()
    }
}

unsafe extern "C" fn factory_create(
    _factory: *const clap_plugin_factory,
    host: *const clap_host,
    plugin_id: *const c_char,
) -> *const clap_plugin {
    // SAFETY: The host passes a NUL-terminated ID.
    if host.is_null() || unsafe { CStr::from_ptr(plugin_id) } != ID {
        return ptr::null();
    }
    let plugin = Box::new(Plugin {
        clap: clap_plugin {
            desc: &DESCRIPTOR.0,
            plugin_data: ptr::null_mut(),
            init: Some(init),
            destroy: Some(destroy),
            activate: Some(activate),
            deactivate: Some(deactivate),
            start_processing: Some(start_processing),
            stop_processing: Some(stop_processing),
            reset: Some(reset),
            process: Some(process),
            get_extension: Some(get_extension),
            on_main_thread: Some(on_main_thread),
        },
        host,
        params: PARAMS.map(|(.., default)| AtomicU64::new(default.to_bits())),
        changed: AtomicU32::new(0),
        active: AtomicBool::new(false),
        main: UnsafeCell::new(Main {
            arrays: ARRAYS.map(|(len, _, _, default)| vec![default; len]),
            revision: 1,
        }),
        audio: UnsafeCell::new(Audio {
            held: 0,
            step: 0,
            mask: 0,
            frame: [-1.0; MAX_STEP_FRAME],
            frame_written: false,
        }),
    });
    let plugin = Box::into_raw(plugin);
    // SAFETY: The fresh box is ours until `destroy` takes it back.
    unsafe {
        (*plugin).clap.plugin_data = plugin.cast();
        &(*plugin).clap
    }
}

static FACTORY: clap_plugin_factory = clap_plugin_factory {
    get_plugin_count: Some(factory_count),
    get_plugin_descriptor: Some(factory_descriptor),
    create_plugin: Some(factory_create),
};

unsafe extern "C" fn entry_init(_path: *const c_char) -> bool {
    true
}

unsafe extern "C" fn entry_deinit() {}

unsafe extern "C" fn entry_factory(id: *const c_char) -> *const c_void {
    // SAFETY: The host passes a NUL-terminated ID.
    if unsafe { CStr::from_ptr(id) } == CLAP_PLUGIN_FACTORY_ID {
        ptr::from_ref(&FACTORY).cast()
    } else {
        ptr::null()
    }
}

/// The CLAP entry point.
#[unsafe(no_mangle)]
#[allow(non_upper_case_globals)]
pub static clap_entry: clap_plugin_entry = clap_plugin_entry {
    clap_version: CLAP_VERSION,
    init: Some(entry_init),
    deinit: Some(entry_deinit),
    get_factory: Some(entry_factory),
};

#[cfg(test)]
mod tests {
    use komponist_plugin_contract::native_layout::NativeLayout;

    use super::*;

    #[test]
    fn the_layout_parses_and_matches_the_arrays_and_actions() {
        let layout = NativeLayout::parse(LAYOUT.as_bytes()).unwrap();
        let declared: Vec<_> = layout
            .device_data()
            .iter()
            .map(|a| (usize::from(a.len), a.min, a.max, a.default))
            .collect();
        assert_eq!(declared, ARRAYS);
        for id in ACTIONS {
            let request = Request {
                revision: 1,
                edit: Edit::Action { id },
            };
            assert!(request.matches(&layout));
        }
    }
}
