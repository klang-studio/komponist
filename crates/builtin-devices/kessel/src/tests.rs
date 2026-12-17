//! Kessel's tests (concept §7): the device contract, the wire table, the card, real-time safety
//! and the physics of every object.

use std::collections::BTreeMap;

use komponist_device_core::InternalProcessor;
use komponist_device_core::testing::{RATE, assert_processor_does_not_allocate};
use komponist_i18n::Lang;
use komponist_model::params::layout::{CellParam, LayoutError, validate};
use komponist_model::params::{ParamContext, ParamId};

use crate::engine::{Art, Engine};
use crate::layout::TOM_VIEW;
use crate::params::{BLOCK, Obj, routes};
use crate::{SPEC, dsp};

// ---------------------------------------------------------------------------------------------
// Contract

#[test]
fn every_parameter_has_a_unique_slot_in_its_objects_block() {
    let mut seen = BTreeMap::new();
    for (wire, (obj, slot)) in routes().into_iter().enumerate() {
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
        // Slots 0–3 are model, tuning, pan, level; 4–19 acoustic; 20–33 analog.
        if id.contains("analog") {
            assert!((20..34).contains(&slot), "{id}: analog slot {slot}");
        } else if obj != Obj::Kit && slot >= 4 {
            assert!((4..20).contains(&slot), "{id}: acoustic slot {slot}");
        }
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
                    for id in ids.iter().flatten() {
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
fn processing_and_reset_do_not_allocate() {
    assert_processor_does_not_allocate(&SPEC, |values| {
        InternalProcessor::from_dsp(&SPEC, values, dsp())
    });
}

// ---------------------------------------------------------------------------------------------
// Helpers

/// An engine at `rate` with `set` applied (model id, plain value).
pub(crate) fn engine_with(rate: f32, set: &[(&str, f64)]) -> Engine {
    let mut e = Engine::new(rate);
    for (key, value) in set {
        let wire = SPEC
            .wire(&ParamId::new(*key))
            .unwrap_or_else(|| panic!("no {key}")) as usize;
        e.set_param(wire, SPEC.params()[wire].snap(*value));
    }
    e
}

/// Renders `frames` of stereo output, inside `assert_no_alloc`.
pub(crate) fn render(e: &mut Engine, frames: usize) -> [Vec<f32>; 2] {
    let mut l = vec![0.0; frames];
    let mut r = vec![0.0; frames];
    assert_no_alloc::assert_no_alloc(|| {
        let mut at = 0;
        while at < frames {
            let n = (frames - at).min(256);
            e.process([&mut l[at..at + n], &mut r[at..at + n]]);
            at += n;
        }
    });
    [l, r]
}

/// The mono sum.
pub(crate) fn mono(x: &[Vec<f32>; 2]) -> Vec<f32> {
    x[0].iter().zip(&x[1]).map(|(a, b)| 0.5 * (a + b)).collect()
}

pub(crate) fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
}

/// A strike of `art` at MIDI velocity `vel`, then `frames` of output (mono).
pub(crate) fn strike(e: &mut Engine, art: Art, vel: u8, frames: usize) -> Vec<f32> {
    assert_no_alloc::assert_no_alloc(|| e.strike(art, vel));
    mono(&render(e, frames))
}

#[test]
fn every_note_of_the_map_sounds_and_others_do_not() {
    let mut d = dsp();
    d.activate(RATE);
    for key in 0..128u8 {
        // The acoustic cymbals follow with the sample store and the resynthesis player.
        let mut e = engine_with(
            RATE,
            &[
                ("kit_room", 0.0),
                ("hats_model", 1.0),
                ("ride_model", 1.0),
                ("crash_model", 1.0),
            ],
        );
        let art = crate::engine::art_of(key);
        if let Some(art) = art {
            let y = strike(&mut e, art, 100, 9600);
            assert!(rms(&y) > 1e-4, "key {key} ({art:?}) is silent");
        } else {
            d.note_on(key, 100);
        }
    }
    let mut out = [vec![0.0; 4800], vec![0.0; 4800]];
    let [l, r] = &mut out;
    d.process([&[], &[]], [l, r]);
    assert!(out[0].iter().all(|v| *v == 0.0), "an unmapped note sounded");
}
