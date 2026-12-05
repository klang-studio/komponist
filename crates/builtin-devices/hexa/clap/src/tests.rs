use std::collections::BTreeSet;
use std::ffi::c_void;
use std::io::{Cursor, Read};
use std::ptr;

use clap_sys::audio_buffer::clap_audio_buffer;
use clap_sys::events::{
    CLAP_CORE_EVENT_SPACE_ID, CLAP_EVENT_NOTE_OFF, CLAP_EVENT_NOTE_ON, CLAP_EVENT_PARAM_VALUE,
    clap_event_header, clap_event_note, clap_event_param_value, clap_input_events,
};
use clap_sys::ext::params::{CLAP_EXT_PARAMS, clap_plugin_params};
use clap_sys::ext::state::{CLAP_EXT_STATE, clap_plugin_state};
use clap_sys::plugin::clap_plugin;
use clap_sys::process::{CLAP_PROCESS_ERROR, clap_process};
use clap_sys::stream::{clap_istream, clap_ostream};
use komponist_native_clap_sdk::display::{DisplayList, EXTENSION_ID as DISPLAY_ID, FmFrame};
use komponist_native_clap_sdk::{NativeClapLayout, compile};
use nice_plug::wrapper::clap::Wrapper;

use super::layout_contract::Instance;
use super::*;

#[test]
fn layout_keeps_author_ids_for_the_live_parameter_inventory() {
    let first = Instance::new::<HexaPlugin>();
    let second = Instance::new::<HexaPlugin>();
    // SAFETY: Both instances belong to this thread and remain initialized throughout the check.
    unsafe {
        let panel = HexaPlugin::panel();
        let bytes = compile::<HexaPlugin>(first.0, &panel).unwrap();
        assert_eq!(bytes, compile::<HexaPlugin>(second.0, &panel).unwrap());
        let layout: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        let ids = layout["author_ids"]
            .as_object()
            .unwrap()
            .values()
            .map(|id| id.as_u64().unwrap() as u32)
            .collect::<BTreeSet<_>>();
        let expected = infos(Lang::En)
            .iter()
            .map(|info| {
                Wrapper::<HexaPlugin>::custom_extension_param_id(first.0, info.id.as_str()).unwrap()
            })
            .collect::<BTreeSet<_>>();
        assert_eq!(expected.len(), infos(Lang::En).len());
        assert_eq!(ids, expected);
        for info in infos(Lang::En) {
            assert_eq!(
                layout["author_ids"][info.id.as_str()],
                Wrapper::<HexaPlugin>::custom_extension_param_id(first.0, info.id.as_str())
                    .unwrap()
            );
        }
    }
}

#[test]
fn native_editor_preserves_wire_ids_and_links_the_envelope_dropdown_to_the_operators() {
    let instance = Instance::new::<HexaPlugin>();
    // SAFETY: This instance and its layout queries are confined to this thread.
    let bytes = unsafe { compile::<HexaPlugin>(instance.0, &HexaPlugin::panel()).unwrap() };
    let native: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    let pages = native["pages"].as_array().unwrap();
    assert_eq!(pages.len(), 3);
    assert_eq!(pages[0]["labels"]["de"], "Operatoren");
    assert_eq!(pages[1]["labels"]["de"], "Klang");
    assert_eq!(pages[2]["labels"]["en"], "Envelopes");
    let selectors = |page: usize| -> Vec<&serde_json::Value> {
        pages[page]["cells"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|cell| cell.get("selector"))
            .collect()
    };
    // The operator columns and the sound page's operator switch share one selection.
    let operators = selectors(0);
    assert_eq!(operators.len(), 1);
    assert_eq!(selectors(1), operators);
    assert_eq!(operators[0]["shared"], true);
    // The envelope dropdown lists the six operators first and follows the operator selection.
    let [envelope, lfo] = selectors(2)[..] else {
        panic!("two dropdowns on the envelope page");
    };
    assert_eq!(envelope["linked"], operators[0]["key"]);
    assert_eq!(envelope["labels"]["de"], "Hüllkurve");
    assert_eq!(envelope["options"].as_array().unwrap().len(), 14);
    assert_eq!(envelope["options"][1]["en"], "Op 2");
    assert_eq!(envelope["options"][8]["de"], "Mod 3");
    assert_eq!(envelope["option_headings"][1]["before"], 6);
    assert_eq!(envelope["option_headings"][0]["labels"]["en"], "Operators");
    assert_eq!(lfo["options"].as_array().unwrap().len(), 8);
    assert!(lfo.get("linked").is_none());
    let dropdowns = pages[2]["cells"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|cell| cell["widget"] == "dropdown_selector")
        .count();
    assert_eq!(dropdowns, 2);
    let canvas = pages[0]["cells"]
        .as_array()
        .unwrap()
        .iter()
        .find_map(|cell| cell.get("canvas"))
        .unwrap();
    assert_eq!(canvas["key"], fm_frame(&instance).key);
    assert_eq!(canvas["fm_topology"]["selector"], operators[0]["key"]);
    assert_eq!(
        canvas["fm_topology"]["carriers"].as_array().unwrap().len(),
        6
    );
    let graph = |index: usize| &pages[2]["cells"][index]["graph"];
    let variants = graph(0)["variants"].as_array().unwrap();
    assert_eq!(variants.len(), 14);
    assert_eq!(
        variants[5]["slots"]["attack"],
        native["author_ids"]["op6_attack"]
    );
    assert_eq!(
        variants[8]["slots"]["attack"],
        native["author_ids"]["env3_attack"]
    );
    assert_eq!(variants[1]["name"]["de"], "Op 2 · Amplitude");
    assert_eq!(variants[8]["name"]["en"], "Mod 3 · Envelope");
    let lfo_variants = graph(3)["variants"].as_array().unwrap();
    assert_eq!(
        lfo_variants[7]["slots"]["fade"],
        native["author_ids"]["lfo8_fade"]
    );
    let id = |key: &str| native["author_ids"][key].clone();
    let cells = |page: usize| pages[page]["cells"].as_array().unwrap().clone();
    // The pitch knob follows the operator's pitch mode: ratio, semitones, frequency (#459).
    let pitch = cells(0)
        .into_iter()
        .find(|cell| cell["value_variants"][0]["param_id"] == id("op2_pitch_mode"))
        .unwrap();
    let variants = &pitch["value_variants"][0]["variants"];
    assert_eq!(variants[0]["param_id"], id("op2_ratio"));
    assert_eq!(variants[1]["param_id"], id("op2_semitones"));
    assert_eq!(variants[2]["param_id"], id("op2_frequency"));
    // On the sound page it also follows the selected operator; the resonance is unused for an
    // oscillator.
    let sound = cells(1);
    let resonance = sound
        .iter()
        .find(|cell| cell["value_variants"][5]["param_id"] == id("op6_type"))
        .unwrap();
    assert_eq!(resonance["follows"], operators[0]["key"]);
    let variants = resonance["value_variants"][5]["variants"]
        .as_array()
        .unwrap();
    assert_eq!(variants.len(), 4);
    assert!(variants[0].is_null());
    assert_eq!(variants[1]["param_id"], id("op6_resonance"));
    let filter = sound.iter().find_map(|cell| cell.get("graph")).unwrap();
    assert_eq!(filter["kind"], "filter");
    assert_eq!(filter["slots"]["cutoff"], id("filter_cutoff"));
    assert_eq!(
        filter["title_params"],
        serde_json::json!([id("filter_type"), id("filter_slope")])
    );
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

const FRAMES: usize = 512;
const NOTE_ON: usize = 37;
const NOTE_OFF: usize = 317;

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
    // SAFETY: The CLAP call borrows the result vector and supplies readable storage for count bytes.
    unsafe {
        let output = &mut *(*stream).ctx.cast::<Vec<u8>>();
        let bytes = std::slice::from_raw_parts(buffer.cast::<u8>(), count as usize);
        output.extend_from_slice(bytes);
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

fn patch_from_saved_state(stream: &[u8]) -> komponist_hexa::Patch {
    let size = u64::from_le_bytes(stream[..8].try_into().unwrap());
    assert_eq!(stream.len() - 8, size as usize);
    let state: serde_json::Value = serde_json::from_slice(&stream[8..]).unwrap();
    let patch: serde_json::Value =
        serde_json::from_str(state["fields"]["hexa-patch-v1"].as_str().unwrap()).unwrap();
    serde_json::from_value(patch["patch"].clone()).unwrap()
}

/// The pinned CLAP state stream of `patch`.
fn clap_state(patch: &komponist_hexa::Patch) -> Vec<u8> {
    komponist_hexa::state::encode_clap_patch(*patch, env!("CARGO_PKG_VERSION"))
}

fn load_patch(instance: &Instance, patch: &komponist_hexa::Patch) {
    let input = clap_state(patch);
    let mut cursor = Cursor::new(input.as_slice());
    let stream = clap_istream {
        ctx: (&mut cursor as *mut Cursor<&[u8]>).cast(),
        read: Some(read_state),
    };
    // SAFETY: The initialized plugin and stream are exclusive to this thread.
    assert!(unsafe { (state_extension(instance).load.unwrap())(instance.0, &stream) });
}

fn fm_frame(instance: &Instance) -> FmFrame {
    #[repr(C)]
    struct DisplayTable {
        draw: unsafe extern "C" fn(*const clap_plugin, *mut u8, u32) -> u32,
    }
    let mut buffer = [0; 1024];
    // SAFETY: The initialized instance owns the extension and the buffer is writable.
    let len = unsafe {
        let table = ((*instance.0).get_extension.unwrap())(instance.0, DISPLAY_ID.as_ptr());
        assert!(!table.is_null());
        ((*table.cast::<DisplayTable>()).draw)(instance.0, buffer.as_mut_ptr(), buffer.len() as u32)
    };
    let display = DisplayList::decode(&buffer[..len as usize]).unwrap();
    assert_eq!(display.fm_topologies.len(), 1);
    display.fm_topologies.into_iter().next().unwrap()
}

#[test]
fn display_reports_the_fixed_or_free_routing_of_the_loaded_patch() {
    let instance = Instance::new::<HexaPlugin>();
    let mut patch = default_patch();
    komponist_hexa::algorithms::apply(&mut patch, 4);
    load_patch(&instance, &patch);
    let fixed = fm_frame(&instance);
    assert_eq!(fixed.algorithm, Some(5));
    assert_eq!(fixed.modulates, [0, 1, 0, 4, 0, 16]);
    assert_eq!(fixed.outputs, 0b010101);
    assert_eq!(fixed.feedback, Some(5));

    // A free routing can contain a cycle and an audible modulator.
    patch.operators[0].depths[1] = 1.0;
    patch.operators[1].feedback = 0.3;
    load_patch(&instance, &patch);
    let free = fm_frame(&instance);
    assert_eq!(free.algorithm, None);
    assert_eq!(free.modulates, [2, 1, 0, 4, 0, 16]);
    assert_eq!(free.outputs, 0b010101);
    assert_eq!(free.feedback, Some(1));
    assert!(free.is_carrier(0));
    assert!(!free.is_carrier(1));

    render_notes(instance.0);
    assert_eq!(fm_frame(&instance), free);
}

unsafe extern "C" fn one_event(_: *const clap_input_events) -> u32 {
    1
}

unsafe extern "C" fn param_event_at(
    list: *const clap_input_events,
    _: u32,
) -> *const clap_event_header {
    // SAFETY: This callback is only used with a pointer to one live parameter event.
    unsafe { &(*(*list).ctx.cast::<clap_event_param_value>()).header }
}

/// Sets parameter `key` to the plain `value` through `params.flush`, without processing.
fn flush_param(instance: &Instance, key: &str, value: f64) {
    // SAFETY: The instance is initialized and confined to this thread.
    let param_id =
        unsafe { Wrapper::<HexaPlugin>::custom_extension_param_id(instance.0, key) }.unwrap();
    let event = clap_event_param_value {
        header: clap_event_header {
            size: size_of::<clap_event_param_value>() as u32,
            time: 0,
            space_id: CLAP_CORE_EVENT_SPACE_ID,
            type_: CLAP_EVENT_PARAM_VALUE,
            flags: 0,
        },
        param_id,
        cookie: ptr::null_mut(),
        note_id: -1,
        port_index: -1,
        channel: -1,
        key: -1,
        value,
    };
    let input = clap_input_events {
        ctx: ptr::from_ref(&event).cast_mut().cast(),
        size: Some(one_event),
        get: Some(param_event_at),
    };
    // SAFETY: The initialized instance owns the extension; the event outlives the call.
    unsafe {
        let params = ((*instance.0).get_extension.unwrap())(instance.0, CLAP_EXT_PARAMS.as_ptr())
            .cast::<clap_plugin_params>();
        assert!(!params.is_null());
        ((*params).flush.unwrap())(instance.0, &input, ptr::null());
    }
}

#[test]
fn display_finds_the_algorithm_a_routing_edit_lands_on() {
    let instance = Instance::new::<HexaPlugin>();
    let mut patch = default_patch();
    komponist_hexa::algorithms::apply(&mut patch, 4);
    patch.operators[0].depths[1] = 1.0;
    load_patch(&instance, &patch);
    assert_eq!(fm_frame(&instance).algorithm, None);
    // Removing the extra route restores algorithm 5 before any audio is processed.
    flush_param(&instance, "op1_to2", 0.0);
    let frame = fm_frame(&instance);
    assert_eq!(frame.algorithm, Some(5));
    assert_eq!(frame.modulates, [0, 1, 0, 4, 0, 16]);
}

#[test]
fn imported_factory_patch_round_trips_and_matches_built_in_audio() {
    let patch = komponist_hexa::preset_patch(1).unwrap();
    let input = clap_state(&patch);
    let mut cursor = Cursor::new(input.as_slice());
    let stream = clap_istream {
        ctx: (&mut cursor as *mut Cursor<&[u8]>).cast(),
        read: Some(read_state),
    };
    let instance = Instance::new::<HexaPlugin>();
    let extension = state_extension(&instance);
    // SAFETY: The initialized plugin and stream are exclusive to this thread.
    assert!(unsafe { (extension.load.unwrap())(instance.0, &stream) });
    let actual = render_notes(instance.0);

    let mut saved = Vec::<u8>::new();
    let stream = clap_ostream {
        ctx: (&mut saved as *mut Vec<u8>).cast(),
        write: Some(write_state),
    };
    // SAFETY: The initialized plugin and stream are exclusive to this thread.
    assert!(unsafe { (extension.save.unwrap())(instance.0, &stream) });
    assert_eq!(patch_from_saved_state(&saved), patch);

    let mut reference = HexaProcessor::new(patch);
    reference.activate(48_000.0, FRAMES).unwrap();
    let events = [
        Event {
            offset: NOTE_ON as u32,
            kind: EventKind::NoteOn {
                key: 60,
                velocity: 102,
                channel: 0,
                note_id: 17,
            },
        },
        Event {
            offset: NOTE_OFF as u32,
            kind: EventKind::NoteOff {
                key: 60,
                channel: 0,
                note_id: 17,
            },
        },
    ];
    let mut expected = [[0.0f32; FRAMES]; 2];
    reference.render_events(
        &events,
        expected.each_mut().map(|channel| channel.as_mut_slice()),
    );
    assert!(expected.iter().flatten().any(|sample| sample.abs() > 0.001));
    for (at, (actual, expected)) in actual
        .iter()
        .flatten()
        .zip(expected.iter().flatten())
        .enumerate()
    {
        assert!(
            (actual - expected).abs() < 1e-6,
            "sample {at}: {actual} vs {expected}"
        );
    }
}

#[test]
fn the_plugin_lists_one_parameter_per_patch_field() {
    let instance = Instance::new::<HexaPlugin>();
    // SAFETY: The initialized instance owns the extension table for its lifetime.
    let count = unsafe {
        let params = ((*instance.0).get_extension.unwrap())(instance.0, CLAP_EXT_PARAMS.as_ptr())
            .cast::<clap_plugin_params>();
        assert!(!params.is_null());
        ((*params).count.unwrap())(instance.0)
    };
    assert_eq!(count as usize, komponist_hexa::device::WIRE_COUNT);
    assert_eq!(infos(Lang::En).len(), komponist_hexa::device::WIRE_COUNT);
}

fn save_patch(instance: &Instance) -> komponist_hexa::Patch {
    let mut saved = Vec::<u8>::new();
    let stream = clap_ostream {
        ctx: (&mut saved as *mut Vec<u8>).cast(),
        write: Some(write_state),
    };
    // SAFETY: The initialized plugin and stream are exclusive to this thread.
    assert!(unsafe { (state_extension(instance).save.unwrap())(instance.0, &stream) });
    patch_from_saved_state(&saved)
}

#[test]
fn state_saves_and_loads_every_field_of_every_factory_preset() {
    let instance = Instance::new::<HexaPlugin>();
    for index in 0..komponist_hexa::state::PRESET_COUNT {
        let patch = komponist_hexa::preset_patch(index).unwrap();
        load_patch(&instance, &patch);
        assert_eq!(save_patch(&instance), patch, "preset {index}");
    }
    // Processing between load and save keeps the patch.
    let patch = komponist_hexa::preset_patch(77).unwrap();
    load_patch(&instance, &patch);
    render_notes(instance.0);
    assert_eq!(save_patch(&instance), patch);
}
