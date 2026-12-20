//! The device contract: the wire table, the spec, the card, the note map and the recordings.

use super::*;

#[test]
fn every_parameter_has_a_unique_slot_in_its_objects_block() {
    let mut seen = BTreeMap::new();
    let bindings = &engine_parameters().bindings;
    assert_eq!(bindings.len(), SPEC.params().len());
    for (wire, binding) in bindings.iter().enumerate() {
        let (obj, slot) = (binding.object, binding.slot);
        assert!(slot < BLOCK, "wire {wire}: slot {slot}");
        let concept = obj.block_start() + slot;
        if let Some(other) = seen.insert(concept, wire) {
            panic!("wires {other} and {wire} share concept number {concept}");
        }
        let id = SPEC.params()[wire].id.as_str().to_owned();
        let prefix_ok = match obj {
            Obj::Tom1 => id.starts_with("tom1_") || id == "toms_model",
            Obj::Snare => id.starts_with("snare_") || id.starts_with("clap_"),
            o => id.starts_with(&format!("{}_", o.prefix())),
        };
        assert!(prefix_ok, "{id} sits in the block of {obj:?}");
        // Slots 0–3 are model, tuning, pan, level; 4–19 acoustic; 20–33 analog; 34–47 FM.
        if id.contains("analog") {
            assert!((20..34).contains(&slot), "{id}: analog slot {slot}");
        } else if id.contains("_fm_") {
            assert!((34..48).contains(&slot), "{id}: FM slot {slot}");
        } else if obj != Obj::Kit && slot >= 4 {
            assert!((4..20).contains(&slot), "{id}: acoustic slot {slot}");
        }
    }
}

/// A few parameters of every part and of the kit with their core index, concept slot and concept
/// number, written out by hand: `wire_ids_follow_the_table` derives its expectation from the
/// table it checks, this one catches a reordered table or a moved slot. A deliberate change
/// updates both lists here.
#[test]
fn sample_parameters_keep_their_core_index_and_concept_slot() {
    const EXPECTED: [(&str, usize, Obj, usize, usize); 28] = [
        ("kick_model", 0, Obj::Kick, 0, 0),
        ("kick_size", 4, Obj::Kick, 4, 4),
        ("kick_analog_tone", 19, Obj::Kick, 25, 25),
        ("kick_fm_ratio", 20, Obj::Kick, 34, 34),
        ("kick_fm_time", 25, Obj::Kick, 39, 39),
        ("snare_model", 26, Obj::Snare, 0, 48),
        ("snare_wires", 37, Obj::Snare, 11, 59),
        ("clap_hands", 41, Obj::Snare, 15, 63),
        ("clap_analog_decay", 51, Obj::Snare, 27, 75),
        ("snare_fm_ratio", 52, Obj::Snare, 34, 82),
        ("toms_model", 57, Obj::Tom1, 0, 96),
        ("tom1_tune", 58, Obj::Tom1, 1, 97),
        ("tom3_analog_noise", 103, Obj::Tom3, 23, 215),
        ("tom3_fm_ratio", 104, Obj::Tom3, 34, 226),
        ("hats_model", 109, Obj::Hats, 0, 240),
        ("hats_opening", 113, Obj::Hats, 4, 244),
        ("hats_analog_open", 123, Obj::Hats, 24, 264),
        ("hats_fm_ratio", 124, Obj::Hats, 34, 274),
        ("ride_model", 130, Obj::Ride, 0, 288),
        ("ride_bell", 134, Obj::Ride, 4, 292),
        ("ride_analog_decay", 141, Obj::Ride, 23, 311),
        ("ride_fm_ratio", 142, Obj::Ride, 34, 322),
        ("crash_model", 147, Obj::Crash, 0, 336),
        ("crash_attack", 153, Obj::Crash, 6, 342),
        ("crash_fm_ratio", 158, Obj::Crash, 34, 370),
        ("kit_tune", 163, Obj::Kit, 0, 384),
        ("kit_resonance", 170, Obj::Kit, 7, 391),
        ("kit_volume", 171, Obj::Kit, 8, 392),
    ];
    let bindings = &engine_parameters().bindings;
    assert_eq!(SPEC.params().len(), 172, "parameter count");
    for (id, index, obj, slot, concept) in EXPECTED {
        assert_eq!(
            SPEC.wire(&ParamId::new(id)).map(|i| i as usize),
            Some(index),
            "core index of {id}"
        );
        let binding = bindings[index];
        assert_eq!(
            (binding.object, binding.slot),
            (obj, slot),
            "concept slot of {id}"
        );
        assert_eq!(obj.block_start() + slot, concept, "concept number of {id}");
    }
}

#[test]
fn engine_defaults_match_the_published_parameters() {
    let engine = Engine::new(RATE);
    for (binding, param) in engine_parameters().bindings.iter().zip(SPEC.params()) {
        assert_eq!(
            engine.values(binding.object as usize)[binding.slot],
            param.default as f32,
            "default of {}",
            param.id.as_str()
        );
    }
}

#[test]
fn wire_ids_follow_the_table() {
    let wires: Vec<(String, usize)> = SPEC
        .params()
        .iter()
        .enumerate()
        .map(|(w, p)| (p.id.as_str().to_owned(), w))
        .collect();
    let pairs: Vec<(&str, usize)> = wires.iter().map(|(k, w)| (k.as_str(), *w)).collect();
    komponist_device_core::testing::assert_wire_ids(&SPEC, &pairs);
    assert_eq!(SPEC.params()[0].id.as_str(), "kick_model");
}

/// The device contract of `assert_spec_contract`, with the toms' switch in the context and
/// without the page limit: Kessel has a kit page and six pad tabs, which the native pad bank
/// allows (pages = pads + overview) but the generic layout check caps at five.
#[test]
fn the_spec_meets_the_device_contract() {
    let known = |p: &ParamId| SPEC.wire(p).is_some();
    for lang in [Lang::De, Lang::En] {
        for tom in ["1", "2", "3"] {
            let context = ParamContext::new().with(TOM_VIEW, tom);
            let errors: Vec<_> = validate(SPEC.layout_in(lang), &context, &known)
                .into_iter()
                .filter(|e| !matches!(e, LayoutError::TooManyPages(7)))
                .collect();
            assert!(errors.is_empty(), "{lang:?} tom {tom}: {errors:?}");
        }
    }
    let params = SPEC.params();
    for (n, p) in params.iter().enumerate() {
        assert!(params[..n].iter().all(|q| q.id != p.id), "{} twice", p.id);
        let (min, max) = p.range();
        assert!((min..=max).contains(&p.default), "{}", p.id);
        assert_eq!(p.snap(p.default), p.default, "{}", p.id);
        assert!(
            !p.name.is_empty() && !p.format(p.default).is_empty(),
            "{}",
            p.id
        );
        assert!(p.automatable, "{} is not automatable", p.id);
    }
    let defaults = SPEC.defaults();
    let state = SPEC.encode_state(&defaults);
    assert_eq!(SPEC.decode_state(Some(&state)).unwrap(), defaults);
    let json: serde_json::Value = serde_json::from_slice(&state).unwrap();
    for p in params {
        assert!(json["params"][p.id.as_str()].is_number(), "{}", p.id);
    }
    for (index, preset) in SPEC.presets().iter().enumerate() {
        let values = SPEC.preset_values(index).unwrap();
        let state = SPEC.preset_state(None, index).unwrap();
        assert_eq!(
            SPEC.decode_state(Some(&state)).unwrap(),
            values,
            "{}",
            preset.name
        );
        assert_eq!(SPEC.loaded_preset(Some(&state)), Some((index, false)));
        for model in [
            "kick_model",
            "snare_model",
            "toms_model",
            "hats_model",
            "ride_model",
            "crash_model",
        ] {
            assert!(
                preset.changes.iter().any(|(k, _)| *k == model),
                "{} does not set {model}",
                preset.name
            );
        }
    }
}

/// Every parameter is on the card exactly once: as a cell, as one side of a cell that follows
/// the model switch, or (for the toms) through the tom switch.
#[test]
fn every_parameter_is_on_the_card_once() {
    let mut shown: BTreeMap<String, usize> = BTreeMap::new();
    let mut add = |id: String| *shown.entry(id).or_default() += 1;
    for page in &SPEC.layout().pages {
        for cell in &page.cells {
            let expand = |t: &str| -> Vec<String> {
                if t.contains(&format!("{{{TOM_VIEW}}}")) {
                    (1..=3)
                        .map(|n| t.replace(&format!("{{{TOM_VIEW}}}"), &n.to_string()))
                        .collect()
                } else {
                    vec![t.to_owned()]
                }
            };
            match &cell.param {
                CellParam::Id(id) => add(id.as_str().to_owned()),
                CellParam::Template(t) => expand(t).into_iter().for_each(&mut add),
                CellParam::PerValue { ids, .. } => {
                    let ids: std::collections::BTreeSet<_> = ids.iter().flatten().collect();
                    for id in ids {
                        expand(id).into_iter().for_each(&mut add);
                    }
                }
                _ => {}
            }
        }
    }
    for p in SPEC.params() {
        assert_eq!(shown.get(p.id.as_str()), Some(&1), "{}", p.id);
    }
    assert_eq!(shown.len(), SPEC.params().len(), "unknown ids on the card");
}

#[test]
fn every_note_of_the_map_sounds_in_all_models_and_others_do_not() {
    let models = ["kick", "snare", "toms", "hats", "ride", "crash"];
    for model in [0.0, 1.0, 2.0] {
        let set: Vec<(String, f64)> = std::iter::once(("kit_room".to_owned(), 0.0))
            .chain(models.iter().map(|m| (format!("{m}_model"), model)))
            .collect();
        let set: Vec<(&str, f64)> = set.iter().map(|(k, v)| (k.as_str(), *v)).collect();
        for key in 0..128u8 {
            if let Some(art) = crate::engine::art_of(key) {
                let mut e = engine_with(RATE, &set);
                let y = strike(&mut e, art, 100, 9600);
                assert!(
                    rms(&y) > 1e-4,
                    "model {model}: key {key} ({art:?}) is silent"
                );
            }
        }
    }
    let mut d = dsp();
    d.activate(RATE);
    for key in (0..128u8).filter(|k| crate::engine::art_of(*k).is_none()) {
        d.note_on(key, 100);
    }
    let mut out = [vec![0.0; 4800], vec![0.0; 4800]];
    let [l, r] = &mut out;
    d.process([&[], &[]], [l, r]);
    assert!(out[0].iter().all(|v| *v == 0.0), "an unmapped note sounded");
}

#[test]
fn the_recordings_load_once_for_every_instance() {
    let instances: Vec<_> = (0..3)
        .map(|_| {
            let mut d = dsp();
            d.activate(RATE);
            d
        })
        .collect();
    assert_eq!(instances.len(), 3);
    assert!(crate::sampler::store().is_ok());
    assert_eq!(crate::sampler::loads(), 1);
}

/// Every part that plays the recordings sounds through its close signal alone in the acoustic
/// model: room, resonance and overheads off, so a silent store cannot hide behind them (F01).
#[test]
fn every_recorded_part_sounds_on_its_own_in_the_acoustic_model() {
    let dry = [
        ("kit_room", 0.0),
        ("kit_resonance", 0.0),
        ("kit_overheads", -24.0),
        ("snare_model", 0.0),
        ("toms_model", 0.0),
        ("hats_model", 0.0),
        ("ride_model", 0.0),
        ("crash_model", 0.0),
    ];
    assert!(crate::sampler::store().is_ok());
    let parts = [
        Art::Closed,
        Art::Open,
        Art::Pedal,
        Art::Bow,
        Art::Bell,
        Art::Crash,
        Art::Tom(0),
        Art::Tom(1),
        Art::Tom(2),
        Art::Clap,
    ];
    for art in parts {
        let mut e = engine_with(RATE, &dry);
        let y = strike(&mut e, art, 100, 9600);
        assert!(rms(&y) > 1e-4, "{art:?} is silent: {}", rms(&y));
    }
}
