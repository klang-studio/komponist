use komponist_device_sdk::{NativeClapLayout, compile};

use super::layout_contract::Instance;
use super::*;

#[test]
fn the_panel_compiles() {
    let instance = Instance::new::<KesselPlugin>();
    // SAFETY: The instance belongs to this thread and stays initialized during the call.
    let result = unsafe { compile::<KesselPlugin>(instance.0, &KesselPlugin::panel()) };
    if let Err(error) = result {
        panic!("{error:?}");
    }
}

#[test]
fn choice_bindings_match_the_model() {
    komponist_device_adapter::assert_choice_bindings::<Kessel>();
}

#[test]
fn every_parameter_has_a_stable_bilingual_binding() {
    super::layout_contract::assert_localized_bindings::<KesselPlugin>(Kessel::SPEC.params().len());
}

/// The CLAP IDs `Parameters::wire_id` computes for Kessel's parameters are the ones the wrapper
/// exports, so a display list (#582) can name every parameter.
#[test]
fn the_computed_wire_ids_match_the_exported_ones() {
    use nice_plug::wrapper::clap::Wrapper;

    let params = komponist_device_adapter::Parameters::new(Kessel::SPEC, Kessel::choice);
    let instance = Instance::new::<KesselPlugin>();
    for info in Kessel::SPEC.params() {
        let id = info.id.as_str();
        // SAFETY: The instance is live and was created by this wrapper type.
        let exported =
            unsafe { Wrapper::<KesselPlugin>::custom_extension_param_id(instance.0, id) };
        assert!(exported.is_some(), "the wrapper exports {id}");
        assert_eq!(params.wire_id(id), exported, "parameter {id}");
    }
}

/// The CLAP IDs of a few parameters of every part and of the kit, written out by hand (the 31-bit
/// hash of the string id that the device adapter exports): the host stores automation by these,
/// so a change to the hash or to a string id shows here.
#[test]
fn sample_parameters_keep_their_clap_ids() {
    use nice_plug::wrapper::clap::Wrapper;

    const EXPECTED: [(&str, u32); 21] = [
        ("kick_model", 1_533_234_160),
        ("kick_size", 1_158_011_482),
        ("kick_analog_tone", 261_533_416),
        ("snare_model", 1_369_747_843),
        ("snare_wires", 1_378_817_768),
        ("clap_hands", 777_335_101),
        ("clap_analog_decay", 928_892_466),
        ("toms_model", 563_116_747),
        ("tom1_tune", 414_886_680),
        ("tom3_analog_noise", 475_831_657),
        ("hats_model", 1_770_607_970),
        ("hats_opening", 404_555_089),
        ("hats_analog_open", 265_689_010),
        ("ride_model", 870_395_170),
        ("ride_bell", 2_105_950_186),
        ("ride_analog_decay", 631_686_034),
        ("crash_model", 1_527_982_225),
        ("crash_attack", 1_931_832_800),
        ("kit_tune", 1_760_522_177),
        ("kit_resonance", 15_011_365),
        ("kit_volume", 1_843_857_571),
    ];
    let params = komponist_device_adapter::Parameters::new(Kessel::SPEC, Kessel::choice);
    let instance = Instance::new::<KesselPlugin>();
    for (id, clap_id) in EXPECTED {
        // SAFETY: The instance is live and was created by this wrapper type.
        let exported =
            unsafe { Wrapper::<KesselPlugin>::custom_extension_param_id(instance.0, id) };
        assert_eq!(exported, Some(clap_id), "exported CLAP ID of {id}");
        assert_eq!(
            params.wire_id(id),
            Some(clap_id),
            "computed CLAP ID of {id}"
        );
    }
}

#[test]
fn the_state_round_trips() {
    super::midi_contract::assert_state_round_trip::<KesselPlugin>("kick_beater");
}

/// Kit page plus six tabs; pads in tab order with their articulations; the default rows are the
/// ten of concept §3 (kick, snare, rimshot, closed, open, toms 1–3, ride, crash).
#[test]
fn the_pad_bank_is_the_kit_in_tabs() {
    let layout = super::layout_contract::read_layout::<KesselPlugin>();
    let pages = layout["pages"].as_array().unwrap();
    let bank = &layout["pad_bank"];
    let pads = bank["pads"].as_array().unwrap();
    assert_eq!(pages.len(), pads.len() + 1);
    assert_eq!(bank["presentation"], "tabs");
    assert_eq!(bank["overview"], true);
    let mut rows = Vec::new();
    let mut every = Vec::new();
    for pad in pads {
        rows.push(pad["note"].as_u64().unwrap());
        every.push(pad["note"].as_u64().unwrap());
        for art in pad["articulations"].as_array().into_iter().flatten() {
            every.push(art["note"].as_u64().unwrap());
            if art["default_row"] == true {
                rows.push(art["note"].as_u64().unwrap());
            }
        }
    }
    assert_eq!(rows, [36, 38, 40, 42, 46, 48, 45, 43, 51, 49]);
    every.sort_unstable();
    assert_eq!(
        every,
        [36, 37, 38, 39, 40, 42, 43, 44, 45, 46, 48, 49, 51, 53]
    );
    assert_eq!(pads[0]["name"]["de"], "Bassdrum");
    assert_eq!(pads[0]["name"]["en"], "Kick");
    let tom = pads.iter().find(|pad| pad["note"] == 48).unwrap();
    for lang in ["de", "en"] {
        assert_eq!(tom["name"][lang], "Toms");
        assert_eq!(tom["note_name"][lang], "Tom 1");
    }
}

/// One group per part, disjoint, covering every parameter; each factory kit is a preset of every
/// group.
#[test]
fn every_part_is_a_parameter_group_with_the_factory_kits() {
    let groups = param_groups();
    let mut all: Vec<&str> = groups
        .iter()
        .flat_map(|g| g.params.iter().map(ParamId::as_str))
        .collect();
    let count = all.len();
    all.sort_unstable();
    all.dedup();
    assert_eq!(all.len(), count, "groups overlap");
    assert_eq!(
        count,
        Kessel::SPEC.params().len(),
        "a parameter is in no group"
    );
    let layout = super::layout_contract::read_layout::<KesselPlugin>();
    assert_eq!(
        layout["param_groups"].as_array().unwrap().len(),
        PARTS.len()
    );
    let presets = layout["group_presets"].as_array().unwrap();
    let kits: Vec<&str> = Kessel::SPEC.presets().iter().map(|kit| kit.name).collect();
    assert_eq!(presets.len(), groups.len() * kits.len());
    for (group, presets) in groups.iter().zip(presets.chunks_exact(kits.len())) {
        for (preset, name) in presets.iter().zip(&kits) {
            assert_eq!(preset["group"], group.key);
            assert_eq!(preset["name"]["en"], *name);
            let values = preset["values"].as_array().unwrap();
            assert_eq!(values.len(), group.params.len(), "{name} / {}", group.key);
            for (value, id) in values.iter().zip(&group.params) {
                assert_eq!(value["param_id"], layout["author_ids"][id.as_str()]);
            }
        }
    }
}

#[test]
fn the_part_preset_values_match_the_loaded_factory_kit_over_clap() {
    use clap_sys::ext::params::{CLAP_EXT_PARAMS, clap_plugin_params};
    use clap_sys::ext::preset_load::{CLAP_EXT_PRESET_LOAD, clap_plugin_preset_load};
    use clap_sys::factory::preset_discovery::CLAP_PRESET_DISCOVERY_LOCATION_PLUGIN;
    use std::{ffi::CString, ptr};

    let layout = super::layout_contract::read_layout::<KesselPlugin>();
    let presets = layout["group_presets"].as_array().unwrap();
    let instance = Instance::new::<KesselPlugin>();
    let plugin = instance.0;
    // SAFETY: The test owns the initialized plugin on the main thread. The extension queries
    // request the two standard tables, and each argument lives through its callback.
    unsafe {
        let extension = (*plugin).get_extension.unwrap();
        let load = extension(plugin, CLAP_EXT_PRESET_LOAD.as_ptr())
            .cast::<clap_plugin_preset_load>()
            .as_ref()
            .expect("preset load extension")
            .from_location
            .unwrap();
        let get_value = extension(plugin, CLAP_EXT_PARAMS.as_ptr())
            .cast::<clap_plugin_params>()
            .as_ref()
            .expect("params extension")
            .get_value
            .unwrap();

        for kit in Kessel::SPEC.presets() {
            let key = CString::new(kit.name).unwrap();
            assert!(load(
                plugin,
                CLAP_PRESET_DISCOVERY_LOCATION_PLUGIN,
                ptr::null(),
                key.as_ptr()
            ));
            for preset in presets
                .iter()
                .filter(|preset| preset["name"]["en"] == kit.name)
            {
                for value in preset["values"].as_array().unwrap() {
                    let wire = value["param_id"].as_u64().unwrap() as u32;
                    let expected = value["value"].as_f64().unwrap();
                    let mut actual = f64::NAN;
                    assert!(get_value(plugin, wire, &mut actual));
                    // JSON round-tripping can differ by one f64 ULP. The CLAP binding uses f32
                    // for continuous values and integer steps for stepped values.
                    assert_eq!(
                        actual as f32, expected as f32,
                        "{} / {} / CLAP parameter {wire}",
                        kit.name, preset["group"],
                    );
                }
            }
        }
    }
}

/// Feeds a CLAP note event to a Kessel DSP the way the device adapter does: translated by the
/// adapter, dispatched by the device core.
fn send(dsp: &mut dyn komponist_device_core::Dsp, event: NoteEvent<()>) {
    let note = komponist_device_adapter::to_device_note(event).expect("a device note");
    komponist_device_core::dispatch_note(dsp, note);
}

fn note_on(key: u8) -> NoteEvent<()> {
    use nice_plug::midi::{Channel, Key, VoiceID};
    NoteEvent::NoteOn {
        timing: 0,
        channel: Channel::Number(0),
        key: Key::Number(key),
        voice_id: VoiceID::Wildcard,
        velocity: 1.0,
    }
}

/// Renders `frames` (mono sum).
fn run(dsp: &mut dyn komponist_device_core::Dsp, frames: usize) -> Vec<f32> {
    let mut l = vec![0.0; frames];
    let mut r = vec![0.0; frames];
    for (l, r) in l.chunks_mut(256).zip(r.chunks_mut(256)) {
        dsp.process([&[], &[]], [l, r]);
    }
    l.iter().zip(&r).map(|(a, b)| a + b).collect()
}

/// MIDI CC 120 and 123 and a wildcard choke, as CLAP events through the adapter, silence every
/// part and the room within the 10 ms fade (F10).
#[test]
fn all_sound_off_silences_every_part() {
    use nice_plug::midi::{Channel, Key, VoiceID};
    let fade = (0.010 * komponist_device_core::INITIAL_RATE) as usize;
    let stops = [
        NoteEvent::MidiCC {
            timing: 0,
            channel: 0,
            cc: 120,
            value: 0.0,
        },
        NoteEvent::MidiCC {
            timing: 0,
            channel: 9,
            cc: 123,
            value: 0.0,
        },
        NoteEvent::Choke {
            timing: 0,
            channel: Channel::Wildcard,
            key: Key::Wildcard,
            voice_id: VoiceID::Wildcard,
        },
    ];
    for stop in stops {
        let mut dsp = komponist_kessel::dsp();
        dsp.activate(komponist_device_core::INITIAL_RATE);
        for key in [36, 38, 39, 48, 45, 43, 42, 46, 51, 53, 49] {
            send(dsp.as_mut(), note_on(key));
        }
        let before = run(dsp.as_mut(), 2400);
        assert!(before.iter().any(|v| v.abs() > 1e-3), "{stop:?}: silent");
        send(dsp.as_mut(), stop);
        let after = run(dsp.as_mut(), 9600);
        assert!(
            after[fade..].iter().all(|v| *v == 0.0),
            "{stop:?}: still sounding after the fade"
        );
    }
}

/// A CLAP choke of one key, through the adapter, stops that part: the ride alone (room and
/// overheads off, which a targeted choke leaves ringing) falls silent within the 10 ms fade (F10).
#[test]
fn targeted_choke_stops_the_addressed_part() {
    use nice_plug::midi::{Channel, Key, VoiceID};
    let fade = (0.010 * komponist_device_core::INITIAL_RATE) as usize;
    let mut dsp = komponist_kessel::dsp();
    for (id, value) in [("kit_room", 0.0), ("kit_overheads", -24.0)] {
        let index = Kessel::SPEC.wire(&ParamId::new(id)).unwrap() as usize;
        dsp.set_param(index, value);
    }
    dsp.activate(komponist_device_core::INITIAL_RATE);
    send(dsp.as_mut(), note_on(51));
    let before = run(dsp.as_mut(), 2400);
    assert!(before.iter().any(|v| v.abs() > 1e-3));
    send(
        dsp.as_mut(),
        NoteEvent::Choke {
            timing: 0,
            channel: Channel::Number(0),
            key: Key::Number(51),
            voice_id: VoiceID::Wildcard,
        },
    );
    let after = run(dsp.as_mut(), 9600);
    assert!(
        after[fade..].iter().all(|v| *v == 0.0),
        "the ride rings on after its choke"
    );
}
