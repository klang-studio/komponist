use std::collections::{BTreeMap, BTreeSet};
use std::ffi::c_void;
use std::io::{Cursor, Read};
use std::ptr;

use clap_sys::audio_buffer::clap_audio_buffer;
use clap_sys::events::{
    CLAP_CORE_EVENT_SPACE_ID, CLAP_EVENT_DONT_RECORD, CLAP_EVENT_NOTE_OFF, CLAP_EVENT_NOTE_ON,
    CLAP_EVENT_PARAM_VALUE, clap_event_header, clap_event_note, clap_event_param_value,
    clap_input_events, clap_output_events,
};
use clap_sys::ext::params::{CLAP_EXT_PARAMS, clap_plugin_params};
use clap_sys::ext::state::{CLAP_EXT_STATE, clap_plugin_state};
use clap_sys::plugin::clap_plugin;
use clap_sys::process::{CLAP_PROCESS_ERROR, clap_process};
use clap_sys::stream::{clap_istream, clap_ostream};
use komponist_device_sdk::display::{DisplayList, EXTENSION_ID as DISPLAY_ID, FmFrame};
use komponist_device_sdk::{NativeClapLayout, compile, signal_taps};
use komponist_hexa::device;
use nice_plug::wrapper::clap::Wrapper;

use super::layout_contract::Instance;
use super::*;

#[global_allocator]
static ALLOC: assert_no_alloc::AllocDisabler = assert_no_alloc::AllocDisabler;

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

/// The compiled layout, author IDs included, stays below the contract's size limit, which must not
/// grow again for Hexa (owner, #462, #463): shared value tables keep the matrix's menus small.
#[test]
fn the_layout_with_its_author_ids_stays_below_the_size_limit() {
    use komponist_device_sdk::MAX_LAYOUT_BYTES;
    let instance = Instance::new::<HexaPlugin>();
    // SAFETY: This instance and its layout queries are confined to this thread.
    let bytes = unsafe { compile::<HexaPlugin>(instance.0, &HexaPlugin::panel()).unwrap() };
    let native: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    // The SDK drops the optional author IDs from a layout that would not fit with them.
    assert!(
        native.get("author_ids").is_some(),
        "the author IDs did not fit"
    );
    println!("Hexa's native layout: {} bytes", bytes.len());
    assert!(
        bytes.len() < MAX_LAYOUT_BYTES as usize,
        "{} bytes, the limit is {MAX_LAYOUT_BYTES}",
        bytes.len()
    );
}

#[test]
fn native_editor_preserves_wire_ids_and_links_the_envelope_dropdown_to_the_operators() {
    let instance = Instance::new::<HexaPlugin>();
    // SAFETY: This instance and its layout queries are confined to this thread.
    let bytes = unsafe { compile::<HexaPlugin>(instance.0, &HexaPlugin::panel()).unwrap() };
    let native: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    let pages = native["pages"].as_array().unwrap();
    assert_eq!(pages.len(), 5);
    assert_eq!(pages[0]["labels"]["de"], "Operatoren");
    assert_eq!(pages[1]["labels"]["de"], "Klang");
    assert_eq!(pages[2]["labels"]["en"], "Envelopes");
    assert_eq!(pages[3]["labels"]["de"], "Matrix");
    assert_eq!(pages[4]["labels"]["de"], "Effekte");
    assert_eq!(pages[4]["labels"]["en"], "Effects");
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
    assert!(filter.get("title_params").is_none());
}

/// The matrix page (#460): the FM routing grid on the left five columns, a row per modulator, a
/// column per target and OUT, its rows selecting the shared operator selector.
#[test]
fn the_matrix_routes_the_operators_in_a_grid() {
    let instance = Instance::new::<HexaPlugin>();
    // SAFETY: This instance and its layout queries are confined to this thread.
    let bytes = unsafe { compile::<HexaPlugin>(instance.0, &HexaPlugin::panel()).unwrap() };
    let native: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    let id = |key: &str| native["author_ids"][key].clone();
    let page = &native["pages"][3];
    let [cell, _] = &page["cells"].as_array().unwrap()[..] else {
        panic!("two cells on the matrix page");
    };
    assert_eq!(
        (&cell["widget"], &cell["col"], &cell["cols"], &cell["rows"]),
        (&"param_grid".into(), &0.into(), &5.into(), &3.into())
    );
    let grid = &cell["param_grid"];
    assert_eq!(grid["labels"]["de"], "FM-Routing · Algorithmus {0}");
    assert_eq!(grid["labels"]["en"], "FM routing · Algorithm {0}");
    assert_eq!(grid["title_param"], id("algorithm"));
    assert_eq!(grid["selects"], "env_op");
    // „Op 2“ reads the same in German: given once.
    assert_eq!(grid["row_labels"][1], serde_json::json!({"en": "Op 2"}));
    let columns = grid["columns"].as_array().unwrap();
    assert_eq!(columns.len(), 7);
    assert_eq!(columns[0]["labels"]["en"], "→1");
    assert_eq!(columns[0]["names"]["en"], "Op 1");
    assert_eq!(columns[6]["labels"]["en"], "OUT");
    let kinds = grid["kinds"].as_array().unwrap();
    assert_eq!(kinds[0]["names"]["en"], "{row} → {column}");
    assert_eq!(kinds[1]["names"]["en"], "Feedback {row}");
    assert_eq!(kinds[1]["marks"]["en"], "FB");
    assert_eq!(kinds[1]["tone"], "neutral");
    assert_eq!(kinds[2]["names"]["de"], "{row} hörbar");
    assert_eq!(kinds[2]["names"]["en"], "{row} audible");
    let cells = grid["cells"].as_array().unwrap();
    assert_eq!(cells.len(), 6);
    assert_eq!(
        cells[1],
        serde_json::json!([
            [id("op2_to1"), 0],
            [id("op2_feedback"), 1],
            [id("op2_to3"), 0],
            [id("op2_to4"), 0],
            [id("op2_to5"), 0],
            [id("op2_to6"), 0],
            [id("op2_output"), 2],
        ])
    );
    // The rows select the operators' shared selector.
    let shared = native["pages"][0]["cells"][0]["selector"].clone();
    assert_eq!(
        (&shared["key"], &shared["shared"]),
        (&"env_op".into(), &true.into())
    );
}

/// The matrix page (#462): the route list on the right seven columns, its source and target
/// parameters referring to the two shared value tables.
#[test]
fn the_matrix_lists_the_routes_over_shared_value_tables() {
    let instance = Instance::new::<HexaPlugin>();
    // SAFETY: This instance and its layout queries are confined to this thread.
    let bytes = unsafe { compile::<HexaPlugin>(instance.0, &HexaPlugin::panel()).unwrap() };
    let native: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    let id = |key: &str| native["author_ids"][key].clone();
    let page = &native["pages"][3];
    assert_eq!(page["columns"], 12);
    let [_, list] = &page["cells"].as_array().unwrap()[..] else {
        panic!("two cells on the matrix page");
    };
    assert_eq!(
        (&list["widget"], &list["col"], &list["cols"], &list["rows"]),
        (&"param_list".into(), &5.into(), &7.into(), &3.into())
    );
    let list = &list["param_list"];
    assert_eq!(list["labels"]["de"], "Modulation");
    assert_eq!(list["row_labels"]["en"], "Route {n}");
    assert_eq!(list["row_text"]["de"], "{0}[ über {1}] → {2}, {3}");
    assert_eq!(list["visible_rows"], 8);
    let columns = list["columns"].as_array().unwrap();
    let titles: Vec<_> = columns.iter().map(|c| c["labels"]["de"].clone()).collect();
    assert_eq!(titles, ["Quelle", "Via", "Ziel", "Tiefe"]);
    assert_eq!(columns[3]["kind"], "bipolar");
    assert_eq!(columns[3]["unit_from"], 2);
    let rows = list["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 32);
    assert_eq!(
        rows[2],
        serde_json::json!([
            id("mod3_src"),
            id("mod3_via"),
            id("mod3_dst"),
            id("mod3_amt")
        ])
    );
    let tables = &native["parameter_value_tables"];
    let table_of = |key: &str| tables[id(key).to_string()].clone();
    assert_eq!(table_of("mod32_dst"), "targets");
    assert_eq!(table_of("mod1_src"), "sources");
    assert_eq!(table_of("mod7_via"), "sources");
    assert_eq!(tables.as_object().unwrap().len(), 3 * 32);
    let targets = &native["value_tables"]["targets"];
    let entries = targets["entries"].as_array().unwrap();
    assert_eq!(entries.len(), device::TARGET_COUNT);
    assert_eq!(entries[0]["menu_labels"]["de"], "— (keine)");
    // „Op 2 · Level“ comes from the group's prefix and the menu text: 1 none, 4 global targets,
    // 17 per operator.
    let level = &entries[1 + 4 + 17];
    assert!(level.get("labels").is_none());
    assert_eq!(level["menu_labels"]["en"], "Level");
    let group = level["group"].as_u64().unwrap() as usize;
    assert_eq!(targets["groups"][group]["labels"]["en"], "Op 2");
    assert_eq!(targets["groups"][group]["prefix"]["en"], "Op 2 · ");
    // Tune: a depth in semitones.
    let tune = &entries[2];
    assert_eq!(tune["labels"]["en"], "Tune");
    let unit = &targets["units"][tune["unit"].as_u64().unwrap() as usize];
    assert_eq!(
        (&unit["max"], &unit["unit"]),
        (&48.0.into(), &"semitones".into())
    );
    let sources = &native["value_tables"]["sources"];
    assert_eq!(
        sources["entries"].as_array().unwrap().len(),
        device::SOURCE_COUNT
    );
    // A text that reads the same in German is left to the default locale.
    assert_eq!(
        sources["groups"][0]["labels"],
        serde_json::json!({"en": "LFO 1–8"})
    );
    assert_eq!(sources["groups"][1]["labels"]["en"], "Envelope 1–8");
    // The depth is the share of the target's largest depth, symmetric around zero.
    let depth = &native["parameter_display"][id("mod1_amt").to_string()];
    assert_eq!(
        (&depth["min"], &depth["max"]),
        (&(-1.0).into(), &1.0.into())
    );
}

/// The Effekte page (#463): every effect parameter once, each effect's position field named after
/// the effect, the controls below it without the effect's name.
#[test]
fn the_effects_page_has_every_effect_parameter_under_its_short_name() {
    let instance = Instance::new::<HexaPlugin>();
    // SAFETY: This instance and its layout queries are confined to this thread.
    let bytes = unsafe { compile::<HexaPlugin>(instance.0, &HexaPlugin::panel()).unwrap() };
    let native: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    let ids = native["author_ids"].as_object().unwrap();
    let key_of = |param: &serde_json::Value| {
        ids.iter()
            .find(|(_, id)| *id == param)
            .map(|(key, _)| key.clone())
            .unwrap()
    };
    let cells = native["pages"][4]["cells"].as_array().unwrap();
    let on_page: BTreeMap<String, (&str, &str, &str)> = cells
        .iter()
        .map(|cell| {
            let card = cell.get("card_labels").unwrap_or(&cell["labels"]);
            (
                key_of(&cell["param_id"]),
                (
                    cell["widget"].as_str().unwrap(),
                    text(card, "de"),
                    text(card, "en"),
                ),
            )
        })
        .collect();
    assert_eq!(on_page.len(), cells.len(), "a parameter twice on the page");
    let expected: BTreeSet<_> = device::params()
        .iter()
        .filter(|p| matches!(p.field, device::Field::Fx(_)))
        .map(|p| p.info.id.as_str().to_owned())
        .collect();
    assert_eq!(on_page.keys().cloned().collect::<BTreeSet<_>>(), expected);
    for (key, widget, de, en) in [
        ("fx1_pos", "number", "Distortion", "Distortion"),
        ("fx5_pos", "number", "Delay", "Delay"),
        ("fx6_pos", "number", "Hall", "Reverb"),
        ("fx_level", "number", "FX-Pegel", "FX Level"),
        ("dist_type", "dropdown", "Typ", "Type"),
        ("delay_mode", "dropdown", "Modus", "Mode"),
        ("eq_low_freq", "number", "Low Freq", "Low Freq"),
        ("chorus_mix", "knob", "Mix", "Mix"),
        ("chorus_delay", "knob", "Delay", "Delay"),
        ("reverb_time", "knob", "Zeit", "Time"),
        ("reverb_pre_delay", "knob", "Pre-Delay", "Pre-Delay"),
    ] {
        assert_eq!(on_page[key], (widget, de, en), "{key}");
    }
}

/// A compiled label in `locale`, falling back to the layout's default locale `en`.
fn text<'a>(labels: &'a serde_json::Value, locale: &str) -> &'a str {
    labels
        .get(locale)
        .or_else(|| labels.get("en"))
        .and_then(serde_json::Value::as_str)
        .unwrap_or_else(|| panic!("no label in {labels}"))
}

/// #471: every control on the card is named by its parameter's full name in both languages, as
/// the inspector, automation and undo show it; the short texts of the filter, the Hüllkurven
/// and the Effekte pages are card labels of their cells.
#[test]
fn controls_carry_the_full_parameter_names_and_short_card_labels() {
    let instance = Instance::new::<HexaPlugin>();
    // SAFETY: This instance and its layout queries are confined to this thread.
    let bytes = unsafe { compile::<HexaPlugin>(instance.0, &HexaPlugin::panel()).unwrap() };
    let native: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    let ids = native["author_ids"].as_object().unwrap();
    let key_of = |param: &serde_json::Value| {
        ids.iter()
            .find(|(_, id)| *id == param)
            .map(|(key, _)| key.as_str())
            .unwrap()
    };
    let name = |lang: Lang, key: &str| {
        infos(lang)
            .iter()
            .find(|info| info.id.as_str() == key)
            .unwrap()
            .name
            .clone()
    };
    let mut named = 0;
    let mut cards = BTreeMap::new();
    for page in native["pages"].as_array().unwrap() {
        for cell in page["cells"].as_array().unwrap() {
            let bindings = std::iter::once(cell)
                .filter(|cell| cell.get("param_id").is_some())
                .chain(cell["variants"].as_array().into_iter().flatten())
                .chain(
                    cell["value_variants"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .flat_map(|entry| entry["variants"].as_array().unwrap()),
                )
                .filter(|binding| !binding.is_null());
            for binding in bindings {
                let key = key_of(&binding["param_id"]);
                for (lang, code) in [(Lang::De, "de"), (Lang::En, "en")] {
                    assert_eq!(text(&binding["labels"], code), name(lang, key), "{key}");
                }
                named += 1;
                if let Some(card) = cell.get("card_labels") {
                    cards.insert(key.to_owned(), (text(card, "de"), text(card, "en")));
                }
            }
        }
    }
    assert!(named > 300, "{named} bindings");
    for (key, de, en) in [
        ("filter_resonance", "Resonanz", "Resonance"),
        ("filter_type", "Typ", "Type"),
        ("env3_attack", "Attack", "Attack"),
        ("op2_attack", "Attack", "Attack"),
        ("lfo4_rate", "LFO-Rate", "LFO Rate"),
        ("reverb_time", "Zeit", "Time"),
    ] {
        assert_eq!(cards[key], (de, en), "{key}");
    }
    // A parameter whose card shows its full name has no card labels.
    assert!(!cards.contains_key("fx_level"));
    assert_eq!(name(Lang::De, "filter_resonance"), "Filter Resonanz");
    assert_eq!(name(Lang::En, "env3_attack"), "Attack Mod 3");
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
    render_notes_tapped(plugin, None).0
}

/// [`render_notes`] with the spectrum tap of `taps` begun before the block and read after it
/// (process, begin and read inside `assert_no_alloc`): the output and the tapped samples.
fn render_notes_tapped(
    plugin: *const clap_plugin,
    taps: Option<&signal_taps::Extension>,
) -> ([[f32; FRAMES]; 2], Vec<f32>) {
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
        let mut tapped = [f32::NAN; signal_taps::MAX_BLOCK_SAMPLES];
        let count = assert_no_alloc::assert_no_alloc(|| {
            if let Some(taps) = taps {
                taps.begin.unwrap()(plugin.cast(), 1);
            }
            assert_ne!(
                ((*plugin).process.unwrap())(plugin, &block),
                CLAP_PROCESS_ERROR
            );
            taps.map_or(0, |taps| {
                taps.read.unwrap()(plugin.cast(), 0, tapped.as_mut_ptr(), tapped.len() as u32)
            })
        });
        ((*plugin).stop_processing.unwrap())(plugin);
        ((*plugin).deactivate.unwrap())(plugin);
        (output, tapped[..count as usize].to_vec())
    }
}

/// The signal-tap extension of `instance`.
fn signal_taps_of(instance: &Instance) -> &signal_taps::Extension {
    // SAFETY: The plugin returns a static table or null for this ID.
    unsafe {
        ((*instance.0).get_extension.unwrap())(instance.0, signal_taps::EXTENSION_ID.as_ptr())
            .cast::<signal_taps::Extension>()
            .as_ref()
            .expect("Hexa has signal taps")
    }
}

#[test]
fn the_filter_graph_gets_the_spectrum_of_the_voice_filters_while_analyse_is_on() {
    let instance = Instance::new::<HexaPlugin>();
    let taps = signal_taps_of(&instance);
    let mut descriptor = signal_taps::Descriptor::EMPTY;
    // SAFETY: The instance is live and the descriptor writable.
    unsafe {
        assert_eq!(taps.count.unwrap()(instance.0.cast()), 1);
        assert_eq!(taps.info.unwrap()(instance.0.cast(), 0, &mut descriptor), 1);
    }
    assert!(descriptor.valid());
    assert_eq!(
        (descriptor.kind, descriptor.key()),
        (signal_taps::SPECTRUM_SOURCE, Some(state::SPECTRUM_KEY))
    );
    // The filter graph names the stream and switches it with „Analyse“.
    let layout = super::layout_contract::read_layout::<HexaPlugin>();
    let graph = layout["pages"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|page| page["cells"].as_array().unwrap())
        .find(|cell| cell["graph"]["kind"] == "filter")
        .map(|cell| &cell["graph"])
        .unwrap();
    assert_eq!(graph["signal_taps"]["spectrum"], state::SPECTRUM_KEY);
    let ids = &layout["author_ids"];
    for (slot, key) in [
        ("slope", "filter_slope"),
        ("spectrum_enabled", "filter_analyse"),
    ] {
        assert_eq!(graph["slots"][slot], ids[key], "{slot}");
    }

    // A block with a note: the voice filters' output, the whole block, sounding after the note.
    let (output, tapped) = render_notes_tapped(instance.0, Some(taps));
    assert_eq!(tapped.len(), FRAMES);
    assert!(tapped[..NOTE_ON].iter().all(|&x| x == 0.0));
    assert!(tapped[NOTE_ON + 64..].iter().any(|&x| x.abs() > 1e-4));
    assert!(output[0][NOTE_ON + 64..].iter().any(|&x| x.abs() > 1e-4));
    // Without a request nothing is read.
    assert!(render_notes_tapped(instance.0, None).1.is_empty());

    // „Analyse“ off: the device records nothing, as the EQ does.
    let mut patch = default_patch();
    patch.filters[0].analyse = false;
    load_patch(&instance, &patch);
    assert!(render_notes_tapped(instance.0, Some(taps)).1.is_empty());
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
        revision: unsafe extern "C" fn(*const clap_plugin) -> u64,
        draw: unsafe extern "C" fn(*const clap_plugin, *mut u8, u32) -> u32,
    }
    let mut buffer = [0; 1024];
    // SAFETY: The initialized instance owns the extension and the buffer is writable.
    let len = unsafe {
        let table = ((*instance.0).get_extension.unwrap())(instance.0, DISPLAY_ID.as_ptr());
        assert!(!table.is_null());
        let table = &*table.cast::<DisplayTable>();
        // Nothing changes between two questions, so neither does the revision.
        assert_eq!((table.revision)(instance.0), (table.revision)(instance.0));
        (table.draw)(instance.0, buffer.as_mut_ptr(), buffer.len() as u32)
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

#[test]
fn an_effect_moved_by_a_swap_answers_the_next_request() {
    let instance = Instance::new::<HexaPlugin>();
    let patch = default_patch();
    load_patch(&instance, &patch);
    let order = patch.effects.order;
    // CLAP values of integer parameters count steps from the minimum: position 2 is 1.0.
    flush_param(&instance, "fx1_pos", 1.0);
    render_notes(instance.0);
    let swapped = save_patch(&instance).effects.order;
    assert_eq!((swapped[0], swapped[1]), (order[1], order[0]));
    // The second effect sits at position 1 now, and the host was told; asking for position 2
    // moves it back.
    flush_param(&instance, "fx2_pos", 1.0);
    render_notes(instance.0);
    assert_eq!(save_patch(&instance).effects.order, order);
}

/// The CLAP parameter ID of `key`.
fn param_id(instance: &Instance, key: &str) -> u32 {
    // SAFETY: The instance is initialized and confined to this thread.
    unsafe { Wrapper::<HexaPlugin>::custom_extension_param_id(instance.0, key) }.unwrap()
}

fn params_extension(instance: &Instance) -> &clap_plugin_params {
    // SAFETY: The table is non-null and is bound by the instance lifetime.
    unsafe {
        let params = ((*instance.0).get_extension.unwrap())(instance.0, CLAP_EXT_PARAMS.as_ptr());
        assert!(!params.is_null());
        &*params.cast()
    }
}

/// The plain value the host sees for wire `wire`: CLAP carries continuous values normalized and
/// stepped ones as steps from the minimum.
fn host_plain(instance: &Instance, wire: usize) -> f64 {
    let info = &infos(Lang::En)[wire];
    let mut value = f64::NAN;
    // SAFETY: The instance owns the extension; `value` is writable.
    assert!(unsafe {
        (params_extension(instance).get_value.unwrap())(
            instance.0,
            param_id(instance, info.id.as_str()),
            &mut value,
        )
    });
    match info.kind {
        ParamKind::Float { steps: 0, .. } => info.to_plain(value),
        ParamKind::Float {
            min, max, steps, ..
        } => value * (max - min) / f64::from(steps) + min,
        ParamKind::Int { min, .. } => value + f64::from(min),
        _ => value,
    }
}

/// The CLAP value that sets `key` to the plain `value`.
fn clap_value(key: &str, plain: f64) -> f64 {
    let info = infos(Lang::En)
        .iter()
        .find(|info| info.id.as_str() == key)
        .unwrap();
    match info.kind {
        ParamKind::Float { steps: 0, .. } => info.to_normalized(plain),
        ParamKind::Int { min, .. } => plain - f64::from(min),
        _ => plain,
    }
}

/// Every parameter value the host sees matches the saved patch (except `own`, the one the host
/// set itself: `algorithm` 5 reads back as the equal routing 4).
fn assert_host_follows_patch(instance: &Instance, own: &str) {
    let patch = save_patch(instance);
    for (wire, info) in infos(Lang::En).iter().enumerate() {
        if info.id.as_str() == own {
            continue;
        }
        let field = Field::from_wire(wire as u32).unwrap();
        let (expected, host) = (info.snap(field.get(&patch)), host_plain(instance, wire));
        let (min, max) = info.range();
        assert!(
            (expected - host).abs() <= 1e-4 * (max - min),
            "{}: host {host}, patch {expected}",
            info.id
        );
    }
}

unsafe extern "C" fn event_count_in(list: *const clap_input_events) -> u32 {
    // SAFETY: Only used with a pointer to a live slice of parameter events.
    let events: &[clap_event_param_value] = unsafe { *(*list).ctx.cast() };
    events.len() as u32
}

unsafe extern "C" fn param_event_in(
    list: *const clap_input_events,
    index: u32,
) -> *const clap_event_header {
    // SAFETY: As above; the index is below the count.
    let events: &[clap_event_param_value] = unsafe { *(*list).ctx.cast() };
    &events[index as usize].header
}

unsafe extern "C" fn collect_param_value(
    list: *const clap_output_events,
    event: *const clap_event_header,
) -> bool {
    // SAFETY: Only used with a live vector of parameter events and a valid CLAP event.
    unsafe {
        let out = &mut *(*list).ctx.cast::<Vec<clap_event_param_value>>();
        if (*event).type_ != CLAP_EVENT_PARAM_VALUE {
            return true;
        }
        // Stay within the capacity: the callback runs inside `assert_no_alloc`.
        if out.len() == out.capacity() {
            return false;
        }
        out.push(*event.cast::<clap_event_param_value>());
        true
    }
}

/// An activated, processing instance with a host that collects the parameter values the plugin
/// sends.
struct Processing<'a>(&'a Instance);

impl<'a> Processing<'a> {
    fn start(instance: &'a Instance) -> Self {
        // SAFETY: The initialized plugin is exclusive to this thread.
        unsafe {
            assert!(((*instance.0).activate.unwrap())(
                instance.0,
                48_000.0,
                1,
                FRAMES as u32
            ));
            assert!(((*instance.0).start_processing.unwrap())(instance.0));
        }
        let processing = Self(instance);
        processing.process(&[]);
        processing
    }

    /// Processes one block that sets each `(key, plain)` and returns the values the plugin
    /// reported, by key, with their flags. Allocation-free inside the plugin.
    fn process(&self, set: &[(&str, f64)]) -> Vec<(String, f64, u32)> {
        let instance = self.0;
        let events: Vec<_> = set
            .iter()
            .map(|&(key, plain)| clap_event_param_value {
                header: clap_event_header {
                    size: size_of::<clap_event_param_value>() as u32,
                    time: 0,
                    space_id: CLAP_CORE_EVENT_SPACE_ID,
                    type_: CLAP_EVENT_PARAM_VALUE,
                    flags: 0,
                },
                param_id: param_id(instance, key),
                cookie: ptr::null_mut(),
                note_id: -1,
                port_index: -1,
                channel: -1,
                key: -1,
                value: clap_value(key, plain),
            })
            .collect();
        let events = events.as_slice();
        let input = clap_input_events {
            ctx: ptr::from_ref(&events).cast_mut().cast(),
            size: Some(event_count_in),
            get: Some(param_event_in),
        };
        let mut reported = Vec::<clap_event_param_value>::with_capacity(WIRE_COUNT);
        let output = clap_output_events {
            ctx: ptr::from_mut(&mut reported).cast(),
            try_push: Some(collect_param_value),
        };
        let mut audio = [[0.0f32; FRAMES]; 2];
        let mut pointers = audio.each_mut().map(|samples| samples.as_mut_ptr());
        let mut outputs = clap_audio_buffer {
            data32: pointers.as_mut_ptr(),
            data64: ptr::null_mut(),
            channel_count: 2,
            latency: 0,
            constant_mask: 0,
        };
        let block = clap_process {
            steady_time: -1,
            frames_count: FRAMES as u32,
            transport: ptr::null(),
            audio_inputs: ptr::null(),
            audio_outputs: &mut outputs,
            audio_inputs_count: 0,
            audio_outputs_count: 1,
            in_events: &input,
            out_events: &output,
        };
        let status = assert_no_alloc::assert_no_alloc(|| {
            // SAFETY: The processing plugin and the block's storage are exclusive to this thread.
            unsafe { ((*instance.0).process.unwrap())(instance.0, &block) }
        });
        assert_ne!(status, CLAP_PROCESS_ERROR);
        let keys: BTreeMap<u32, &str> = infos(Lang::En)
            .iter()
            .map(|info| (param_id(instance, info.id.as_str()), info.id.as_str()))
            .collect();
        reported
            .iter()
            .map(|event| {
                (
                    keys[&event.param_id].to_owned(),
                    event.value,
                    event.header.flags,
                )
            })
            .collect()
    }
}

impl Drop for Processing<'_> {
    fn drop(&mut self) {
        // SAFETY: As in `start`.
        unsafe {
            ((*self.0.0).stop_processing.unwrap())(self.0.0);
            ((*self.0.0).deactivate.unwrap())(self.0.0);
        }
    }
}

/// The keys of the reported values; each one is flagged "don't record".
fn reported_keys(reported: &[(String, f64, u32)]) -> BTreeSet<&str> {
    for (key, _, flags) in reported {
        assert_eq!(
            flags & CLAP_EVENT_DONT_RECORD,
            CLAP_EVENT_DONT_RECORD,
            "{key}"
        );
    }
    reported.iter().map(|(key, ..)| key.as_str()).collect()
}

#[test]
fn an_effect_swap_reports_the_effect_it_displaced() {
    let instance = Instance::new::<HexaPlugin>();
    load_patch(&instance, &default_patch());
    let processing = Processing::start(&instance);
    // Moving the second effect to position 1 sends the first one to position 2.
    let reported = processing.process(&[("fx2_pos", 1.0)]);
    assert_eq!(reported_keys(&reported), BTreeSet::from(["fx1_pos"]));
    assert_eq!(
        reported[0].1, 1.0,
        "position 2 is one step from the minimum"
    );
    assert_host_follows_patch(&instance, "fx2_pos");
    // Nothing is reported twice, and the host's own value is never echoed.
    assert!(processing.process(&[]).is_empty());
}

#[test]
fn an_algorithm_reports_the_routing_it_writes_and_the_derived_feedback() {
    let instance = Instance::new::<HexaPlugin>();
    let mut patch = default_patch();
    komponist_hexa::algorithms::apply(&mut patch, 4);
    load_patch(&instance, &patch);
    let processing = Processing::start(&instance);
    let reported = processing.process(&[("algorithm", 1.0)]);
    let keys = reported_keys(&reported);
    assert!(!keys.contains("algorithm"), "{keys:?}");
    assert!(
        keys.iter().any(|key| key.contains("_to")),
        "the routing moves: {keys:?}"
    );
    assert_host_follows_patch(&instance, "algorithm");
    assert_eq!(
        host_plain(&instance, Field::Global(Global::Algorithm).wire() as usize),
        1.0
    );

    // A routing edit that leaves every algorithm reports the free routing (0).
    let reported = processing.process(&[("op1_to2", 0.5)]);
    assert!(
        reported_keys(&reported).contains("algorithm"),
        "{reported:?}"
    );
    assert_host_follows_patch(&instance, "op1_to2");
    assert_eq!(
        host_plain(&instance, Field::Global(Global::Algorithm).wire() as usize),
        0.0
    );
}

#[test]
fn feedback_edits_report_the_coupled_feedbacks() {
    let instance = Instance::new::<HexaPlugin>();
    let mut patch = default_patch();
    komponist_hexa::algorithms::apply(&mut patch, 4);
    for op in &mut patch.operators {
        op.feedback = 0.0;
    }
    patch.operators[1].feedback = 0.2;
    patch.operators[5].feedback = 0.4;
    load_patch(&instance, &patch);
    let processing = Processing::start(&instance);

    // An operator's feedback moves the derived `feedback`, which shows the strongest one.
    let reported = processing.process(&[("op6_feedback", 0.6)]);
    assert_eq!(reported_keys(&reported), BTreeSet::from(["feedback"]));
    assert_host_follows_patch(&instance, "op6_feedback");

    // The derived `feedback` scales every operator with feedback.
    let reported = processing.process(&[("feedback", 0.3)]);
    assert_eq!(
        reported_keys(&reported),
        BTreeSet::from(["op2_feedback", "op6_feedback"])
    );
    assert_host_follows_patch(&instance, "feedback");
    let saved = save_patch(&instance);
    assert_eq!(saved.operators[5].feedback, 0.3);
    assert!((saved.operators[1].feedback - 0.1).abs() < 1e-6);
}

#[test]
fn coupled_values_survive_save_and_load_exactly() {
    let instance = Instance::new::<HexaPlugin>();
    load_patch(&instance, &default_patch());
    {
        let processing = Processing::start(&instance);
        processing.process(&[("fx3_pos", 1.0)]);
        processing.process(&[("algorithm", 7.0)]);
        processing.process(&[("feedback", 0.45)]);
    }
    let mut saved = Vec::<u8>::new();
    let stream = clap_ostream {
        ctx: (&mut saved as *mut Vec<u8>).cast(),
        write: Some(write_state),
    };
    // SAFETY: The initialized plugin and stream are exclusive to this thread.
    assert!(unsafe { (state_extension(&instance).save.unwrap())(instance.0, &stream) });

    let copy = Instance::new::<HexaPlugin>();
    let mut cursor = Cursor::new(saved.as_slice());
    let stream = clap_istream {
        ctx: (&mut cursor as *mut Cursor<&[u8]>).cast(),
        read: Some(read_state),
    };
    // SAFETY: As above.
    assert!(unsafe { (state_extension(&copy).load.unwrap())(copy.0, &stream) });
    assert_eq!(save_patch(&copy), save_patch(&instance));
    for wire in 0..WIRE_COUNT {
        assert_eq!(
            host_plain(&copy, wire),
            host_plain(&instance, wire),
            "wire {wire}"
        );
    }
    // Processing the loaded copy changes nothing and reports nothing.
    let processing = Processing::start(&copy);
    assert!(processing.process(&[]).is_empty());
    drop(processing);
    assert_eq!(save_patch(&copy), save_patch(&instance));
}
