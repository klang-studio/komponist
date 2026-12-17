//! Test instrument for komponist's sample-less pad banks (#577): see the README. Plain `clap-sys`,
//! one plugin per factory. The parameters are atomics both threads read; audio-thread state lives
//! in `Audio`.

use std::cell::UnsafeCell;
use std::ffi::{CStr, c_char, c_void};
use std::ptr;
use std::sync::atomic::{AtomicU64, Ordering};

use clap_sys::entry::clap_plugin_entry;
use clap_sys::events::{
    CLAP_CORE_EVENT_SPACE_ID, CLAP_EVENT_NOTE_ON, CLAP_EVENT_PARAM_VALUE, clap_event_note,
    clap_event_param_value, clap_input_events, clap_output_events,
};
use clap_sys::ext::audio_ports::{
    CLAP_AUDIO_PORT_IS_MAIN, CLAP_EXT_AUDIO_PORTS, CLAP_PORT_STEREO, clap_audio_port_info,
    clap_plugin_audio_ports,
};
use clap_sys::ext::note_ports::{
    CLAP_EXT_NOTE_PORTS, CLAP_NOTE_DIALECT_CLAP, clap_note_port_info, clap_plugin_note_ports,
};
use clap_sys::ext::params::{
    CLAP_EXT_PARAMS, CLAP_PARAM_IS_AUTOMATABLE, CLAP_PARAM_IS_STEPPED, clap_param_info,
    clap_plugin_params,
};
use clap_sys::ext::state::{CLAP_EXT_STATE, clap_plugin_state};
use clap_sys::factory::plugin_factory::{CLAP_PLUGIN_FACTORY_ID, clap_plugin_factory};
use clap_sys::host::clap_host;
use clap_sys::id::{CLAP_INVALID_ID, clap_id};
use clap_sys::plugin::{clap_plugin, clap_plugin_descriptor};
use clap_sys::process::{CLAP_PROCESS_CONTINUE, clap_process, clap_process_status};
use clap_sys::stream::{clap_istream, clap_ostream};
use clap_sys::version::CLAP_VERSION;
use komponist_plugin_contract::native_layout::MAX_PADS;
use komponist_plugin_contract::signal_taps::{
    self, Descriptor, MAX_PAD_ACTIVITY_FRAME, PAD_ACTIVITY, PadActivity,
};

/// The plugin's CLAP ID.
pub const ID: &CStr = c"org.klang-studio.komponist.test-pads";

/// `(id, name, min, max, default, flags)` of every parameter.
pub const PARAMS: [(u32, &CStr, f64, f64, f64, u32); 4] = [
    (1, c"Volume", 0.0, 1.0, 0.8, CLAP_PARAM_IS_AUTOMATABLE),
    (2, c"Kick Level", 0.0, 1.0, 0.7, CLAP_PARAM_IS_AUTOMATABLE),
    (3, c"Snare Level", 0.0, 1.0, 0.6, CLAP_PARAM_IS_AUTOMATABLE),
    (
        4,
        c"Follow",
        0.0,
        1.0,
        1.0,
        CLAP_PARAM_IS_AUTOMATABLE | CLAP_PARAM_IS_STEPPED,
    ),
];
/// The toggle that lets incoming notes select their pad's tab.
pub const FOLLOW: u32 = 4;
/// Every note the instrument plays with its pad: the kick on 36; the snare on 38, its rimshot on
/// 40 and its cross-stick on 37. Other notes are ignored.
pub const NOTES: [(u8, usize); 4] = [(36, 0), (38, 1), (40, 1), (37, 1)];
/// The number of pads.
pub const PADS: usize = 2;
/// How long a pad sounds after a strike; its activity position runs from 0 to 1 over it.
pub const RING_SECONDS: f64 = 0.4;

const STATE_MAGIC: &[u8; 4] = b"KPTP";
const TAP: Descriptor = Descriptor::new("pads", PAD_ACTIVITY, 1, 2 * MAX_PAD_ACTIVITY_FRAME as u32);

/// The native layout (`org.klang-studio.komponist.device-layout`): a Kit overview page, then one
/// page per pad, selected from tabs in the card header.
pub const LAYOUT: &str = r#"{
  "default_locale": "en", "locales": ["en", "de"],
  "required_capabilities": ["pad-bank"],
  "metadata": {"names": {"en": "Test Pads", "de": "Testpads"}},
  "pad_bank": {
    "presentation": "tabs", "overview": true, "activity_tap": "pads", "follow_param": 4,
    "pads": [
      {"note": 36, "name": {"en": "Kick", "de": "Bassdrum"}},
      {"note": 38, "name": {"en": "Snare", "de": "Snare"},
       "articulations": [
         {"note": 40, "name": {"en": "Rimshot", "de": "Rimshot"}, "default_row": true},
         {"note": 37, "name": {"en": "Cross-stick", "de": "Rimclick"}}]}
    ]
  },
  "pages": [
    {"key": "kit", "labels": {"en": "Kit", "de": "Kit"}, "columns": 6, "cells": [
      {"widget": "knob", "col": 0, "row": 0, "cols": 1, "rows": 1, "param_id": 1,
       "labels": {"en": "Volume", "de": "Lautstärke"}},
      {"widget": "toggle_button", "col": 0, "row": 2, "cols": 2, "rows": 1, "half": "bottom",
       "param_id": 4, "labels": {"en": "Follow input", "de": "Eingang folgen"}}]},
    {"key": "kick", "labels": {"en": "Kick", "de": "Bassdrum"}, "columns": 6, "cells": [
      {"widget": "knob", "col": 0, "row": 0, "cols": 1, "rows": 1, "param_id": 2,
       "labels": {"en": "Level", "de": "Pegel"}},
      {"widget": "toggle_button", "col": 0, "row": 2, "cols": 2, "rows": 1, "half": "bottom",
       "param_id": 4, "labels": {"en": "Follow input", "de": "Eingang folgen"}}]},
    {"key": "snare", "labels": {"en": "Snare", "de": "Snare"}, "columns": 6, "cells": [
      {"widget": "knob", "col": 0, "row": 0, "cols": 1, "rows": 1, "param_id": 3,
       "labels": {"en": "Level", "de": "Pegel"}},
      {"widget": "toggle_button", "col": 0, "row": 2, "cols": 2, "rows": 1, "half": "bottom",
       "param_id": 4, "labels": {"en": "Follow input", "de": "Eingang folgen"}}]}
  ]
}"#;

/// Audio-thread state.
struct Audio {
    rate: f64,
    /// Samples since each pad's last strike, while it rings.
    age: [Option<u64>; PADS],
    hit: u32,
    last_pad: usize,
    mask: u32,
    frame: [f32; MAX_PAD_ACTIVITY_FRAME],
    frame_written: bool,
}

struct Plugin {
    clap: clap_plugin,
    params: [AtomicU64; PARAMS.len()],
    audio: UnsafeCell<Audio>,
}

fn param_index(id: u32) -> Option<usize> {
    PARAMS.iter().position(|p| p.0 == id)
}

/// The pad note `key` plays, if any.
pub fn pad_of_note(key: i16) -> Option<usize> {
    NOTES
        .iter()
        .find(|&&(note, _)| i16::from(note) == key)
        .map(|&(_, pad)| pad)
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

    /// # Safety
    /// Audio thread only.
    #[allow(clippy::mut_from_ref)]
    unsafe fn audio(&self) -> &mut Audio {
        // SAFETY: Only audio-thread callbacks call this, and never re-entrantly.
        unsafe { &mut *self.audio.get() }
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

impl Audio {
    /// The activity frame after a block of `frames` samples: each ringing pad's position from
    /// its strike (0) to its end (1). Allocation-free.
    /// Ages the pads' strikes on every block; writes the activity frame only while the host
    /// requests the tap.
    fn advance(&mut self, frames: u64, requested: bool) {
        let ring = (RING_SECONDS * self.rate) as u64;
        for age in &mut self.age {
            *age = age.map(|a| a + frames).filter(|&a| a < ring);
        }
        if !requested {
            return;
        }
        let positions = self
            .age
            .map(|age| age.map(|a| a as f32 / ring.max(1) as f32));
        PadActivity::write(
            &mut self.frame,
            self.hit,
            self.last_pad,
            positions.into_iter().chain([None; MAX_PADS - PADS]),
        );
        self.frame_written = true;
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

unsafe extern "C" fn activate(plugin: *const clap_plugin, rate: f64, _min: u32, _max: u32) -> bool {
    // SAFETY: A live, inactive instance: the audio thread does not run.
    unsafe { Plugin::get(plugin).audio() }.rate = rate;
    true
}

unsafe extern "C" fn deactivate(_plugin: *const clap_plugin) {}

unsafe extern "C" fn start_processing(_plugin: *const clap_plugin) -> bool {
    true
}

unsafe extern "C" fn stop_processing(_plugin: *const clap_plugin) {}

unsafe extern "C" fn reset(plugin: *const clap_plugin) {
    // SAFETY: A live instance on its audio thread.
    let audio = unsafe { Plugin::get(plugin).audio() };
    audio.age = [None; PADS];
    audio.frame_written = false;
}

/// Applies input events: a mapped note strikes its pad, parameter values set parameters.
unsafe fn handle_events(
    plugin: &Plugin,
    audio: Option<&mut Audio>,
    input: *const clap_input_events,
) {
    let mut audio = audio;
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
            match (*header).type_ {
                CLAP_EVENT_NOTE_ON => {
                    let note = &*(header as *const clap_event_note);
                    if let Some(audio) = audio.as_deref_mut()
                        && let Some(pad) = pad_of_note(note.key)
                    {
                        audio.age[pad] = Some(0);
                        audio.hit = audio.hit.wrapping_add(1);
                        audio.last_pad = pad;
                    }
                }
                CLAP_EVENT_PARAM_VALUE => {
                    let event = &*(header as *const clap_event_param_value);
                    plugin.set_value(event.param_id, event.value);
                }
                _ => {}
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
        handle_events(plugin, Some(audio), process.in_events);
        for port in 0..process.audio_outputs_count as usize {
            let buffer = &*process.audio_outputs.add(port);
            for channel in 0..buffer.channel_count as usize {
                let data = *buffer.data32.add(channel);
                if !data.is_null() {
                    std::slice::from_raw_parts_mut(data, process.frames_count as usize).fill(0.0);
                }
            }
        }
        audio.advance(u64::from(process.frames_count), audio.mask & 1 != 0);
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
    unsafe { handle_events(Plugin::get(plugin), None, input) };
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
        if index != 0 || !audio.frame_written || (capacity as usize) < MAX_PAD_ACTIVITY_FRAME {
            return 0;
        }
        ptr::copy_nonoverlapping(audio.frame.as_ptr(), out, MAX_PAD_ACTIVITY_FRAME);
        MAX_PAD_ACTIVITY_FRAME as u32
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
    if id == CLAP_EXT_PARAMS {
        ptr::from_ref(&PARAMS_EXT).cast()
    } else if id == CLAP_EXT_STATE {
        ptr::from_ref(&STATE_EXT).cast()
    } else if id == CLAP_EXT_NOTE_PORTS {
        ptr::from_ref(&NOTE_PORTS_EXT).cast()
    } else if id == CLAP_EXT_AUDIO_PORTS {
        ptr::from_ref(&AUDIO_PORTS_EXT).cast()
    } else if id == komponist_plugin_contract::native_layout::EXTENSION_ID {
        ptr::from_ref(&LAYOUT_EXT).cast()
    } else if id == signal_taps::EXTENSION_ID {
        ptr::from_ref(&TAPS_EXT).cast()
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
    name: c"kp-test-pads".as_ptr(),
    vendor: c"klang-studio".as_ptr(),
    url: c"".as_ptr(),
    manual_url: c"".as_ptr(),
    support_url: c"".as_ptr(),
    version: c"0.1.0".as_ptr(),
    description: c"Sample-less pad bank test instrument".as_ptr(),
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
        audio: UnsafeCell::new(Audio {
            rate: 48_000.0,
            age: [None; PADS],
            hit: 0,
            last_pad: 0,
            mask: 0,
            frame: [-1.0; MAX_PAD_ACTIVITY_FRAME],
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
    use komponist_plugin_contract::native_layout::{NativeLayout, PadPresentation};

    use super::*;

    #[test]
    fn the_layout_declares_the_notes_the_instrument_plays() {
        let layout = NativeLayout::parse(LAYOUT.as_bytes()).unwrap();
        let bank = layout.pad_bank.as_ref().unwrap();
        assert_eq!(bank.presentation, PadPresentation::Tabs);
        assert!(bank.overview);
        assert_eq!(bank.pads.len(), PADS);
        assert_eq!(bank.follow_param, Some(FOLLOW));
        for (note, pad) in NOTES {
            assert_eq!(bank.pad_of_note(note), Some(pad), "note {note}");
            assert_eq!(pad_of_note(i16::from(note)), Some(pad));
        }
        assert_eq!(pad_of_note(42), None);
    }

    #[test]
    fn a_strike_rings_from_zero_to_one_and_falls_idle() {
        let mut audio = Audio {
            rate: 1000.0,
            age: [None, Some(0)],
            hit: 3,
            last_pad: 1,
            mask: 1,
            frame: [0.0; MAX_PAD_ACTIVITY_FRAME],
            frame_written: false,
        };
        audio.advance(100, true);
        let frame = PadActivity::decode(&audio.frame, PADS).unwrap();
        assert_eq!((frame.hit, frame.last_pad), (3, 1));
        assert_eq!(frame.playheads[..PADS], [None, Some(0.25)]);
        audio.advance(300, true);
        let frame = PadActivity::decode(&audio.frame, PADS).unwrap();
        assert_eq!(frame.playheads[1], None);
    }

    #[test]
    fn a_strike_ages_while_the_tap_is_not_requested() {
        let mut audio = Audio {
            rate: 1000.0,
            age: [None, Some(0)],
            hit: 1,
            last_pad: 1,
            mask: 0,
            frame: [0.0; MAX_PAD_ACTIVITY_FRAME],
            frame_written: false,
        };
        audio.advance(500, false);
        assert!(!audio.frame_written);
        // The host asks for the tap only now: the strike has long expired.
        audio.advance(1, true);
        let frame = PadActivity::decode(&audio.frame, PADS).unwrap();
        assert_eq!(frame.playheads[..PADS], [None, None]);
    }
}
