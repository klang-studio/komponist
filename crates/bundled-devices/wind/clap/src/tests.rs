use std::ptr;

use clap_sys::audio_buffer::clap_audio_buffer;
use clap_sys::events::{
    CLAP_CORE_EVENT_SPACE_ID, CLAP_EVENT_NOTE_CHOKE, CLAP_EVENT_NOTE_OFF, CLAP_EVENT_NOTE_ON,
    clap_event_header, clap_event_note, clap_input_events,
};
use clap_sys::plugin::clap_plugin;
use clap_sys::process::{CLAP_PROCESS_ERROR, clap_process};
use std::collections::BTreeSet;

use komponist_device_adapter::assert_choice_bindings;
use nice_plug::wrapper::clap::Wrapper;

use super::layout_contract::{Instance, read_layout};
use super::{Wind, WindPlugin};

#[test]
fn the_layout_uses_unique_stable_clap_ids_and_exposes_the_parts() {
    use komponist_device_sdk::{NativeClapLayout, compile};
    let check = Instance::new::<WindPlugin>();
    // SAFETY: the live instance and panel belong to this plugin.
    unsafe { compile::<WindPlugin>(check.0, &WindPlugin::panel()) }.unwrap();
    super::layout_contract::assert_localized_bindings::<WindPlugin>(58);
    let layout = read_layout::<WindPlugin>();
    let ids = layout["author_ids"].as_object().unwrap();
    let instance = Instance::new::<WindPlugin>();
    let mut seen = BTreeSet::new();
    for param in komponist_wind::SPEC.params() {
        let id = param.id.as_str();
        // SAFETY: Instance is initialized on this thread and outlives the read.
        let wire = unsafe { Wrapper::<WindPlugin>::custom_extension_param_id(instance.0, id) }
            .expect("published parameter");
        assert_eq!(ids[id], wire);
        assert!(seen.insert(wire), "duplicate wire {wire}");
    }
    assert_eq!(ids.len(), seen.len());
    assert_eq!(layout["param_groups"].as_array().unwrap().len(), 3);
    for (page, key) in ["player", "instrument", "room"].into_iter().enumerate() {
        let group = &layout["param_groups"][page];
        assert_eq!(group["key"], key);
        assert_eq!(group["page"], serde_json::json!((page < 2).then_some(page)));
        assert!(
            layout["group_presets"]
                .as_array()
                .unwrap()
                .iter()
                .any(|preset| preset["group"] == key)
        );
    }
    assert!(
        layout["group_presets"]
            .as_array()
            .is_some_and(|presets| !presets.is_empty())
    );
}

#[test]
fn all_clap_categorical_choices_match_the_device_spec() {
    assert_choice_bindings::<Wind>();
}

unsafe extern "C" fn event_count(_: *const clap_input_events) -> u32 {
    4
}

unsafe extern "C" fn event_at(
    list: *const clap_input_events,
    index: u32,
) -> *const clap_event_header {
    // SAFETY: This callback is only used with a pointer to four live CLAP note events.
    let notes = unsafe { &*(*list).ctx.cast::<[clap_event_note; 4]>() };
    &notes[index as usize].header
}

const FRAMES: usize = 4096;
const RETRIGGER: usize = 2400;

fn render_notes(plugin: *const clap_plugin, choke_id: i32, before: bool) -> [[f32; FRAMES]; 2] {
    let note = |sample: usize, type_, note_id, channel| clap_event_note {
        header: clap_event_header {
            size: std::mem::size_of::<clap_event_note>() as u32,
            time: sample as u32,
            space_id: CLAP_CORE_EVENT_SPACE_ID,
            type_,
            flags: 0,
        },
        note_id,
        port_index: 0,
        channel,
        key: 60,
        velocity: 102.0 / 127.0,
    };
    let mut notes = [
        note(0, CLAP_EVENT_NOTE_ON, 12, 2),
        note(2000, CLAP_EVENT_NOTE_OFF, 12, 2),
        note(RETRIGGER, CLAP_EVENT_NOTE_ON, 14, 3),
        note(RETRIGGER, CLAP_EVENT_NOTE_CHOKE, choke_id, 2),
    ];
    if before {
        notes.swap(2, 3);
    }
    let events = clap_input_events {
        ctx: (&mut notes as *mut [clap_event_note; 4]).cast(),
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
fn choking_a_tail_survives_a_same_pitch_retrigger_in_the_adapter() {
    let render = |id, before| {
        let instance = Instance::new::<WindPlugin>();
        render_notes(instance.0, id, before)
    };
    let after = render(12, false);
    let before = render(12, true);
    let unrelated = render(99, false);
    // Both orders must remove the old tail at the same sample.
    assert!(after == before);
    assert!(after[0][RETRIGGER..] != unrelated[0][RETRIGGER..]);
    assert!(after[0][RETRIGGER + 1000..].iter().any(|x| x.abs() > 0.01));
}
