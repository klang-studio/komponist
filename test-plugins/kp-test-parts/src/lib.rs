//! Test instrument for komponist's parameter groups and part presets (#579): see the README.
//! Plain `clap-sys`, one plugin per factory. The parameters are atomics both threads read.

use std::ffi::{CStr, c_char, c_void};
use std::ptr;
use std::sync::atomic::{AtomicU64, Ordering};

use clap_sys::entry::clap_plugin_entry;
use clap_sys::events::{
    CLAP_CORE_EVENT_SPACE_ID, CLAP_EVENT_PARAM_VALUE, clap_event_param_value, clap_input_events,
    clap_output_events,
};
use clap_sys::ext::audio_ports::{
    CLAP_AUDIO_PORT_IS_MAIN, CLAP_EXT_AUDIO_PORTS, CLAP_PORT_STEREO, clap_audio_port_info,
    clap_plugin_audio_ports,
};
use clap_sys::ext::note_name::{CLAP_EXT_NOTE_NAME, clap_note_name, clap_plugin_note_name};
use clap_sys::ext::note_ports::{
    CLAP_EXT_NOTE_PORTS, CLAP_NOTE_DIALECT_CLAP, clap_note_port_info, clap_plugin_note_ports,
};
use clap_sys::ext::params::{
    CLAP_EXT_PARAMS, CLAP_PARAM_IS_AUTOMATABLE, clap_param_info, clap_plugin_params,
};
use clap_sys::ext::state::{CLAP_EXT_STATE, clap_plugin_state};
use clap_sys::factory::plugin_factory::{CLAP_PLUGIN_FACTORY_ID, clap_plugin_factory};
use clap_sys::host::clap_host;
use clap_sys::id::{CLAP_INVALID_ID, clap_id};
use clap_sys::plugin::{clap_plugin, clap_plugin_descriptor};
use clap_sys::process::{CLAP_PROCESS_CONTINUE, clap_process, clap_process_status};
use clap_sys::stream::{clap_istream, clap_ostream};
use clap_sys::version::CLAP_VERSION;
use komponist_plugin_contract::note_names::{self, NoteKind, NoteMetadata, Translation};

/// The plugin's CLAP ID.
pub const ID: &CStr = c"org.klang-studio.komponist.test-parts";

const AUTOMATABLE: u32 = CLAP_PARAM_IS_AUTOMATABLE;

/// `(id, name, min, max, default, flags)` of every parameter.
pub const PARAMS: [(u32, &CStr, f64, f64, f64, u32); 5] = [
    (1, c"Volume", 0.0, 1.0, 0.8, AUTOMATABLE),
    (2, c"Kick Tune", 0.0, 1.0, 0.5, AUTOMATABLE),
    (3, c"Kick Decay", 0.0, 1.0, 0.5, AUTOMATABLE),
    (4, c"Snare Tune", 0.0, 1.0, 0.5, AUTOMATABLE),
    (5, c"Snare Snappy", 0.0, 1.0, 0.6, AUTOMATABLE),
];
/// The parameters of the `kick` group …
pub const KICK: [u32; 2] = [2, 3];
/// … and of the `snare` group.
pub const SNARE: [u32; 2] = [4, 5];

const STATE_MAGIC: &[u8; 4] = b"KPTG";

/// The native layout (`org.klang-studio.komponist.device-layout`): a Kit page, then a page per
/// group that offers the group's part menu; „Studio“ and „Funk“ are the factory parts.
pub const LAYOUT: &str = r#"{
  "default_locale": "en", "locales": ["en", "de"],
  "required_capabilities": ["param-groups"],
  "metadata": {"names": {"en": "Test Parts", "de": "Testteile"}},
  "pages": [
    {"key": "kit", "labels": {"en": "Kit", "de": "Kit"}, "columns": 4, "cells": [
      {"widget": "knob", "col": 0, "row": 0, "cols": 1, "rows": 1, "param_id": 1,
       "labels": {"en": "Volume", "de": "Lautstärke"}}]},
    {"key": "kick", "labels": {"en": "Kick", "de": "Bassdrum"}, "columns": 4, "cells": [
      {"widget": "knob", "col": 0, "row": 0, "cols": 1, "rows": 1, "param_id": 2,
       "labels": {"en": "Tune", "de": "Stimmung"}},
      {"widget": "knob", "col": 1, "row": 0, "cols": 1, "rows": 1, "param_id": 3,
       "labels": {"en": "Decay", "de": "Abklingen"}}]},
    {"key": "snare", "labels": {"en": "Snare", "de": "Snare"}, "columns": 4, "cells": [
      {"widget": "knob", "col": 0, "row": 0, "cols": 1, "rows": 1, "param_id": 4,
       "labels": {"en": "Tune", "de": "Stimmung"}},
      {"widget": "knob", "col": 1, "row": 0, "cols": 1, "rows": 1, "param_id": 5,
       "labels": {"en": "Snappy", "de": "Teppich"}}]}
  ],
  "param_groups": [
    {"key": "kick", "name": {"en": "Kick", "de": "Bassdrum"}, "params": [2, 3], "page": 1},
    {"key": "snare", "name": {"en": "Snare", "de": "Snare"}, "params": [4, 5], "page": 2}
  ],
  "group_presets": [
    {"group": "kick", "name": {"en": "Studio"}},
    {"group": "kick", "name": {"en": "Funk"},
     "values": [{"param_id": 2, "value": 0.25}, {"param_id": 3, "value": 0.4}]},
    {"group": "snare", "name": {"en": "Studio"}},
    {"group": "snare", "name": {"en": "Funk"},
     "values": [{"param_id": 4, "value": 0.75}, {"param_id": 5, "value": 1.0}]}
  ]
}"#;

struct Plugin {
    clap: clap_plugin,
    params: [AtomicU64; PARAMS.len()],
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
            let (_, _, min, max, ..) = PARAMS[i];
            self.params[i].store(value.clamp(min, max).to_bits(), Ordering::Relaxed);
        }
    }

    fn save(&self) -> Vec<u8> {
        let mut out = STATE_MAGIC.to_vec();
        for (id, ..) in PARAMS {
            out.extend(self.value(id).to_le_bytes());
        }
        out
    }

    fn load(&self, bytes: &[u8]) -> bool {
        let Some(rest) = bytes.strip_prefix(STATE_MAGIC.as_slice()) else {
            return false;
        };
        if rest.len() != PARAMS.len() * 8 {
            return false;
        }
        let values: Vec<f64> = rest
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
        true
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
    _plugin: *const clap_plugin,
    _rate: f64,
    _min: u32,
    _max: u32,
) -> bool {
    true
}

unsafe extern "C" fn deactivate(_plugin: *const clap_plugin) {}

unsafe extern "C" fn start_processing(_plugin: *const clap_plugin) -> bool {
    true
}

unsafe extern "C" fn stop_processing(_plugin: *const clap_plugin) {}

unsafe extern "C" fn reset(_plugin: *const clap_plugin) {}

/// Applies input events: parameter values set parameters.
unsafe fn handle_events(plugin: &Plugin, input: *const clap_input_events) {
    // SAFETY: The host's event list lives through this call.
    unsafe {
        let Some(input) = input.as_ref() else {
            return;
        };
        let (Some(size), Some(get)) = (input.size, input.get) else {
            return;
        };
        for index in 0..size(input) {
            let header = get(input, index);
            if header.is_null() || (*header).space_id != CLAP_CORE_EVENT_SPACE_ID {
                continue;
            }
            if (*header).type_ == CLAP_EVENT_PARAM_VALUE {
                let event = &*(header as *const clap_event_param_value);
                plugin.set_value(event.param_id, event.value);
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
        handle_events(plugin, process.in_events);
        for port in 0..process.audio_outputs_count as usize {
            let buffer = &*process.audio_outputs.add(port);
            for channel in 0..buffer.channel_count as usize {
                let data = *buffer.data32.add(channel);
                if !data.is_null() {
                    std::slice::from_raw_parts_mut(data, process.frames_count as usize).fill(0.0);
                }
            }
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
    let Some(&(id, name, min, max, default, flags)) = PARAMS.get(index as usize) else {
        return false;
    };
    // SAFETY: The host passes writable storage for one info.
    let info = unsafe { &mut *info };
    info.id = id;
    info.flags = flags;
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
    let text = format!("{value:.2}\0");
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
    _output: *const clap_output_events,
) {
    // SAFETY: A live instance; `flush` runs while not processing, so no audio state is touched.
    unsafe { handle_events(Plugin::get(plugin), input) };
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
        let bytes = Plugin::get(plugin).save();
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
        let Some(read) = (*stream).read else {
            return false;
        };
        let mut bytes = Vec::new();
        let mut chunk = [0u8; 64];
        loop {
            let n = read(stream, chunk.as_mut_ptr().cast(), chunk.len() as u64);
            if n < 0 || bytes.len() > 1024 {
                return false;
            }
            if n == 0 {
                break;
            }
            bytes.extend_from_slice(&chunk[..n as usize]);
        }
        Plugin::get(plugin).load(&bytes)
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

// CLAP names on port zero. Two silent switches and a regular named note.
const NAMES: [(i16, &CStr); 3] = [(14, c"Palm mute"), (15, c"Pizzicato"), (19, c"Bell")];

unsafe extern "C" fn name_count(_: *const clap_plugin) -> u32 {
    NAMES.len() as u32
}
unsafe extern "C" fn get_name(_: *const clap_plugin, index: u32, out: *mut clap_note_name) -> bool {
    let Some(&(key, name)) = NAMES.get(index as usize) else {
        return false;
    };
    let mut entry = clap_note_name {
        name: [0; clap_sys::string_sizes::CLAP_NAME_SIZE],
        key,
        port: 0,
        channel: -1,
    };
    write_cstr(&mut entry.name, name);
    // SAFETY: CLAP supplies storage for one entry.
    unsafe { out.write(entry) };
    true
}
unsafe extern "C" fn metadata(_: *const c_void, index: u32, out: *mut Translation) -> u32 {
    if index == 0 {
        let text = "Abgedämpft".as_bytes();
        let mut bytes = [0; 256];
        bytes[..text.len()].copy_from_slice(text);
        // SAFETY: the extension caller supplies storage for one translation.
        unsafe { out.write(bytes) };
    }
    if index < 2 {
        NoteKind::KeySwitch as u32
    } else {
        NoteKind::Note as u32
    }
}
static NAMES_EXT: clap_plugin_note_name = clap_plugin_note_name {
    count: Some(name_count),
    get: Some(get_name),
};
static METADATA: NoteMetadata = NoteMetadata { get: metadata };

unsafe extern "C" fn get_extension(
    _plugin: *const clap_plugin,
    id: *const c_char,
) -> *const c_void {
    // SAFETY: The host passes a NUL-terminated ID.
    let id = unsafe { CStr::from_ptr(id) };
    if id == CLAP_EXT_PARAMS {
        ptr::from_ref(&PARAMS_EXT).cast()
    } else if id == CLAP_EXT_STATE {
        ptr::from_ref(&STATE_EXT).cast()
    } else if id == CLAP_EXT_NOTE_NAME {
        ptr::from_ref(&NAMES_EXT).cast()
    } else if id == note_names::EXTENSION_ID {
        ptr::from_ref(&METADATA).cast()
    } else if id == CLAP_EXT_NOTE_PORTS {
        ptr::from_ref(&NOTE_PORTS_EXT).cast()
    } else if id == CLAP_EXT_AUDIO_PORTS {
        ptr::from_ref(&AUDIO_PORTS_EXT).cast()
    } else if id == komponist_plugin_contract::native_layout::EXTENSION_ID {
        ptr::from_ref(&LAYOUT_EXT).cast()
    } else {
        ptr::null()
    }
}

// Factory and entry.

struct Descriptor_(clap_plugin_descriptor);
// SAFETY: The descriptor points only to static, immutable strings.
unsafe impl Sync for Descriptor_ {}

struct Features([*const c_char; 3]);
// SAFETY: Static, immutable C strings.
unsafe impl Sync for Features {}

static FEATURES: Features = Features([c"instrument".as_ptr(), c"drum".as_ptr(), ptr::null()]);

static DESCRIPTOR: Descriptor_ = Descriptor_(clap_plugin_descriptor {
    clap_version: CLAP_VERSION,
    id: ID.as_ptr(),
    name: c"kp-test-parts".as_ptr(),
    vendor: c"klang-studio".as_ptr(),
    url: c"".as_ptr(),
    manual_url: c"".as_ptr(),
    support_url: c"".as_ptr(),
    version: c"0.1.0".as_ptr(),
    description: c"Parameter group and part preset test instrument".as_ptr(),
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
        params: PARAMS.map(|(.., default, _)| AtomicU64::new(default.to_bits())),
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
    fn the_layout_offers_two_groups_with_their_factory_parts() {
        let layout = NativeLayout::parse(LAYOUT.as_bytes()).unwrap();
        let kick = layout.param_group_on_page(1).unwrap();
        let snare = layout.param_group_on_page(2).unwrap();
        assert_eq!(
            (kick.key.as_str(), kick.params.as_slice()),
            ("kick", KICK.as_slice())
        );
        assert_eq!(
            (snare.key.as_str(), snare.params.as_slice()),
            ("snare", SNARE.as_slice())
        );
        assert!(layout.param_group_on_page(0).is_none());
        assert_eq!(layout.group_presets("kick").count(), 2);
        assert_eq!(layout.group_presets("snare").count(), 2);
    }

    #[test]
    fn the_state_round_trips_every_parameter() {
        let plugin = Plugin {
            // SAFETY: Never called; only the parameters are used.
            clap: unsafe { std::mem::zeroed() },
            params: PARAMS.map(|(.., default, _)| AtomicU64::new(default.to_bits())),
        };
        plugin.set_value(4, 0.75);
        plugin.set_value(5, 2.0);
        let bytes = plugin.save();
        plugin.set_value(4, 0.0);
        assert!(plugin.load(&bytes));
        assert_eq!((plugin.value(4), plugin.value(5)), (0.75, 1.0));
        assert!(!plugin.load(b"KPTP"));
    }
}
