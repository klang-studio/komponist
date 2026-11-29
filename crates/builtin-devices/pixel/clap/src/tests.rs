use std::collections::BTreeSet;
use std::ffi::{CString, c_void};
use std::io::{Cursor, Read};
use std::ptr;

use clap_sys::audio_buffer::clap_audio_buffer;
use clap_sys::events::{
    CLAP_CORE_EVENT_SPACE_ID, CLAP_EVENT_NOTE_OFF, CLAP_EVENT_NOTE_ON, clap_event_header,
    clap_event_note, clap_input_events,
};
use clap_sys::ext::preset_load::{CLAP_EXT_PRESET_LOAD, clap_plugin_preset_load};
use clap_sys::ext::state::{CLAP_EXT_STATE, clap_plugin_state};
use clap_sys::factory::preset_discovery::CLAP_PRESET_DISCOVERY_LOCATION_PLUGIN;
use clap_sys::plugin::clap_plugin;
use clap_sys::process::{CLAP_PROCESS_ERROR, clap_process};
use clap_sys::stream::{clap_istream, clap_ostream};
use komponist_native_clap_sdk::compile;
use komponist_pixel::{Lane, templates};
use nice_plug::wrapper::clap::Wrapper;

use super::layout_contract::Instance;
use super::*;

#[test]
fn layout_keeps_author_ids_for_the_live_parameter_inventory() {
    let first = Instance::new::<PixelPlugin>();
    let second = Instance::new::<PixelPlugin>();
    let spec = PixelDevice::SPEC;
    // SAFETY: Both instances belong to this thread and remain initialized throughout the check.
    unsafe {
        let panel = PixelPlugin::panel();
        let bytes = compile::<PixelPlugin>(first.0, &panel).unwrap();
        assert_eq!(bytes, compile::<PixelPlugin>(second.0, &panel).unwrap());
        let layout: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        let author_ids = layout["author_ids"].as_object().unwrap();
        assert_eq!(author_ids.len(), spec.params().len());
        let ids = author_ids
            .values()
            .map(|id| id.as_u64().unwrap() as u32)
            .collect::<BTreeSet<_>>();
        let expected = spec
            .params()
            .iter()
            .map(|info| {
                Wrapper::<PixelPlugin>::custom_extension_param_id(first.0, info.id.as_str())
                    .unwrap()
            })
            .collect::<BTreeSet<_>>();
        assert_eq!(ids, expected);
    }
}

#[test]
fn the_native_layout_has_three_pages_and_a_sequence_switch() {
    let layout = super::layout_contract::read_layout::<PixelPlugin>();
    let ids = &layout["author_ids"];
    let pages = layout["pages"].as_array().unwrap();
    assert_eq!(pages.len(), 3);
    assert_eq!(pages[0]["labels"]["de"], "Klang");
    assert_eq!(pages[1]["labels"]["en"], "Sequences");
    assert_eq!(pages[2]["labels"]["de"], "Spiel");
    assert_eq!(layout["metadata"]["names"]["de"], "Pixel");
    // The sequence page's templated cells have one variant per lane, in lane order.
    let length = pages[1]["cells"]
        .as_array()
        .unwrap()
        .iter()
        .find(|cell| cell["variants"][0]["param_id"] == ids["vol_len"])
        .expect("a length cell switched by the sequence");
    for (i, lane) in Lane::ALL.into_iter().enumerate() {
        assert_eq!(
            length["variants"][i]["param_id"],
            ids[format!("{}_len", lane.key()).as_str()]
        );
    }
}

unsafe extern "C" fn read_state(
    stream: *const clap_istream,
    buffer: *mut c_void,
    count: u64,
) -> i64 {
    // SAFETY: The CLAP call borrows the cursor and supplies writable storage for count bytes.
    unsafe {
        let cursor = &mut *(*stream).ctx.cast::<Cursor<&[u8]>>();
        let bytes = std::slice::from_raw_parts_mut(buffer.cast::<u8>(), count as usize);
        cursor.read(bytes).map_or(-1, |read| read as i64)
    }
}

unsafe extern "C" fn write_state(
    stream: *const clap_ostream,
    buffer: *const c_void,
    count: u64,
) -> i64 {
    // SAFETY: The CLAP call borrows the result vector and supplies readable storage for count
    // bytes.
    unsafe {
        let output = &mut *(*stream).ctx.cast::<Vec<u8>>();
        output.extend_from_slice(std::slice::from_raw_parts(
            buffer.cast::<u8>(),
            count as usize,
        ));
        count as i64
    }
}

fn state_extension(instance: &Instance) -> &clap_plugin_state {
    // SAFETY: The table is non-null and is bound by the instance lifetime.
    unsafe {
        let extension = ((*instance.0).get_extension.unwrap())(instance.0, CLAP_EXT_STATE.as_ptr());
        assert!(!extension.is_null());
        &*extension.cast()
    }
}

fn save(instance: &Instance) -> serde_json::Value {
    let mut saved = Vec::<u8>::new();
    let stream = clap_ostream {
        ctx: (&mut saved as *mut Vec<u8>).cast(),
        write: Some(write_state),
    };
    // SAFETY: The initialized plugin and stream are exclusive to this thread.
    assert!(unsafe { (state_extension(instance).save.unwrap())(instance.0, &stream) });
    pinned_clap_state::decode(&saved).expect("an uncompressed wrapper state")
}

fn load(instance: &Instance, state: &[u8]) {
    let mut cursor = Cursor::new(state);
    let stream = clap_istream {
        ctx: (&mut cursor as *mut Cursor<&[u8]>).cast(),
        read: Some(read_state),
    };
    // SAFETY: The initialized plugin and stream are exclusive to this thread.
    assert!(unsafe { (state_extension(instance).load.unwrap())(instance.0, &stream) });
}

fn load_preset(instance: &Instance, name: &str) {
    let key = CString::new(name).unwrap();
    // SAFETY: The initialized plugin is exclusive to this thread; the strings outlive the call.
    unsafe {
        let table =
            ((*instance.0).get_extension.unwrap())(instance.0, CLAP_EXT_PRESET_LOAD.as_ptr())
                .cast::<clap_plugin_preset_load>();
        assert!(!table.is_null());
        assert!(((*table).from_location.unwrap())(
            instance.0,
            CLAP_PRESET_DISCOVERY_LOCATION_PLUGIN,
            ptr::null(),
            key.as_ptr(),
        ));
    }
}

/// The data in a saved state's persisted fields.
fn saved_data(state: &serde_json::Value) -> Data {
    let field = |key: &str| {
        serde_json::from_str::<serde_json::Value>(state["fields"][key].as_str().unwrap()).unwrap()
    };
    Data::from_json(Some(&field(WAVE_KEY)), Some(&field(SEQ_KEY)))
}

#[test]
fn a_fresh_instance_holds_init_with_its_data() {
    let instance = Instance::new::<PixelPlugin>();
    let state = save(&instance);
    assert_eq!(saved_data(&state), Data::default());
    let init = pinned_clap_state::decode(&PixelPlugin::state("Init").unwrap()).unwrap();
    assert_eq!(state["fields"], init["fields"]);
    for (key, value) in init["params"].as_object().unwrap() {
        let held = &state["params"][key];
        let close = match (held.as_object(), value.as_object()) {
            (Some(a), Some(b)) => a.iter().all(|(kind, v)| {
                b.get(kind).is_some_and(|w| {
                    v == w || (v.as_f64().unwrap_or(0.0) - w.as_f64().unwrap_or(1.0)).abs() < 1e-6
                })
            }),
            _ => held == value,
        };
        assert!(close, "{key}: {held} vs {value}");
    }
}

#[test]
fn states_and_presets_carry_the_wave_and_the_steps() {
    let instance = Instance::new::<PixelPlugin>();
    // A factory preset through standard `clap.preset-load`: its own data, not the old one.
    load_preset(&instance, "Kick");
    let kick = LIST.iter().position(|p| p.name == "Kick").unwrap();
    assert_eq!(saved_data(&save(&instance)), preset_data(kick).unwrap());
    // A saved state round-trips its data, steps past the lengths included.
    let mut data = Data::default();
    data.set_wave(&templates::ORGAN);
    data.set_sequence(Lane::Arp, templates::MAJOR_7.values);
    data.seq[Lane::Pw.index()][63] = 3;
    let mut state = save(&instance);
    for (key, text) in data_fields(&data) {
        state["fields"][key] = serde_json::Value::String(text);
    }
    load(&instance, &pinned_clap_state::encode_document(&state));
    let saved = save(&instance);
    assert_eq!(saved_data(&saved), data);
    assert_eq!(saved["params"], state["params"]);
    // A state without the fields means the defaults.
    let mut bare = saved.clone();
    bare["fields"] = serde_json::json!({});
    load(&instance, &pinned_clap_state::encode_document(&bare));
    assert_eq!(saved_data(&save(&instance)), Data::default());
}

unsafe extern "C" fn event_count(_: *const clap_input_events) -> u32 {
    2
}

unsafe extern "C" fn event_at(
    list: *const clap_input_events,
    index: u32,
) -> *const clap_event_header {
    // SAFETY: This callback is only used with a pointer to two live CLAP note events.
    let notes = unsafe { &*(*list).ctx.cast::<[clap_event_note; 2]>() };
    &notes[index as usize].header
}

const FRAMES: usize = 4096;
const NOTE_ON: usize = 37;
const NOTE_OFF: usize = 3001;

fn render_notes(plugin: *const clap_plugin) -> [[f32; FRAMES]; 2] {
    let note = |sample: usize, type_| clap_event_note {
        header: clap_event_header {
            size: std::mem::size_of::<clap_event_note>() as u32,
            time: sample as u32,
            space_id: CLAP_CORE_EVENT_SPACE_ID,
            type_,
            flags: 0,
        },
        note_id: 17,
        port_index: 0,
        channel: 0,
        key: 60,
        velocity: 102.0 / 127.0,
    };
    let mut notes = [
        note(NOTE_ON, CLAP_EVENT_NOTE_ON),
        note(NOTE_OFF, CLAP_EVENT_NOTE_OFF),
    ];
    let events = clap_input_events {
        ctx: (&mut notes as *mut [clap_event_note; 2]).cast(),
        size: Some(event_count),
        get: Some(event_at),
    };
    let mut output = [[f32::NAN; FRAMES]; 2];
    let mut pointers = output.each_mut().map(|samples| samples.as_mut_ptr());
    let mut outputs = clap_audio_buffer {
        data32: pointers.as_mut_ptr(),
        data64: ptr::null_mut(),
        channel_count: 2,
        latency: 0,
        constant_mask: 0,
    };
    let block = clap_process {
        steady_time: 0,
        frames_count: FRAMES as u32,
        transport: ptr::null(),
        audio_inputs: ptr::null(),
        audio_outputs: &mut outputs,
        audio_inputs_count: 0,
        audio_outputs_count: 1,
        in_events: &events,
        out_events: ptr::null(),
    };
    // SAFETY: The initialized plugin and each block's stereo channel/event storage are exclusive.
    unsafe {
        assert!(((*plugin).activate.unwrap())(
            plugin,
            48_000.0,
            1,
            FRAMES as u32
        ));
        assert!(((*plugin).start_processing.unwrap())(plugin));
        assert_ne!(
            ((*plugin).process.unwrap())(plugin, &block),
            CLAP_PROCESS_ERROR
        );
        ((*plugin).stop_processing.unwrap())(plugin);
        ((*plugin).deactivate.unwrap())(plugin);
    }
    output
}

#[test]
fn a_loaded_preset_sounds_like_the_built_in_engine() {
    for name in ["Kick", "Major Arp", "Echo Bell"] {
        let instance = Instance::new::<PixelPlugin>();
        load_preset(&instance, name);
        let actual = render_notes(instance.0);

        let index = LIST.iter().position(|p| p.name == name).unwrap();
        let mut reference = Pixel::with_data(preset_data(index).unwrap());
        let values = PixelDevice::SPEC.preset_values(index).unwrap();
        for (wire, value) in values.into_iter().enumerate() {
            reference.set_param(wire, value);
        }
        reference.activate(48_000.0);
        let mut expected = [[0.0f32; FRAMES]; 2];
        let silence = [0.0; FRAMES];
        let [left, right] = &mut expected;
        reference.process(
            [&silence[..NOTE_ON]; 2],
            [&mut left[..NOTE_ON], &mut right[..NOTE_ON]],
        );
        reference.note_on_with_id(60, 102, Some(17), Some(0));
        reference.process(
            [&silence[NOTE_ON..NOTE_OFF]; 2],
            [&mut left[NOTE_ON..NOTE_OFF], &mut right[NOTE_ON..NOTE_OFF]],
        );
        reference.release_note_gates(Some(60), Some(17), Some(0));
        reference.process(
            [&silence[NOTE_OFF..]; 2],
            [&mut left[NOTE_OFF..], &mut right[NOTE_OFF..]],
        );
        assert!(
            expected.iter().flatten().any(|s| s.abs() > 0.01),
            "{name} plays"
        );
        for (at, (a, e)) in actual
            .iter()
            .flatten()
            .zip(expected.iter().flatten())
            .enumerate()
        {
            assert!((a - e).abs() < 1e-5, "{name}, sample {at}: {a} vs {e}");
        }
    }
}
