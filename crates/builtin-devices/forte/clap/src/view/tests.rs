use std::collections::{BTreeMap, BTreeSet};

use komponist_device_adapter::{DeviceDefinition, Parameters};
use komponist_device_sdk::display::{Display, DisplayList};
use serde_json::Value;

use super::*;

/// Forte's lists with its default patch, the model `model` and the values `set`.
fn lists(model: f32, set: &[(&str, f32)]) -> DisplayList {
    let params = Parameters::new(&komponist_forte::SPEC, crate::Forte::choice);
    let mut values: BTreeMap<String, f32> = komponist_forte::SPEC
        .params()
        .iter()
        .map(|info| (info.id.as_str().to_owned(), info.default as f32))
        .collect();
    values.insert("model".into(), model);
    for &(id, value) in set {
        values.insert(id.into(), value);
    }
    let value = |id: &str| values[id];
    let wire = |id: &str| params.wire_id(id);
    let mut display = Display::default();
    draw(
        &Values {
            value: &value,
            wire: &wire,
        },
        &mut display,
    );
    display.finish()
}

/// Every value of `key` anywhere in `value`.
fn collect<'a>(value: &'a Value, key: &str, out: &mut Vec<&'a Value>) {
    match value {
        Value::Object(map) => {
            for (k, v) in map {
                if k == key {
                    out.push(v);
                }
                collect(v, key, out);
            }
        }
        Value::Array(items) => items.iter().for_each(|item| collect(item, key, out)),
        _ => {}
    }
}

#[test]
fn every_model_draws_within_the_display_limits() {
    for (model, name) in [(0.0, "tine"), (1.0, "reed"), (2.0, "upright")] {
        // The fullest drawing: wood, noise marks and editing overlays.
        let list = lists(model, &[("wood", 1.0), ("noise", 1.0), ("rate", 0.2)]);
        // `encode` refuses a list over the byte, shape and point limits.
        let bytes = list
            .encode()
            .unwrap_or_else(|| panic!("{name}: invalid list"));
        let shapes: Vec<usize> = list
            .frames
            .iter()
            .map(|frame| frame.walk().count())
            .collect();
        // The measurement for decision D5 of the device-canvas proposal.
        eprintln!(
            "forte {name}: {} bytes, shapes per canvas {shapes:?}",
            bytes.len()
        );
        assert_eq!(DisplayList::decode(&bytes), Some(list));
    }
}

#[test]
fn texts_and_live_channels_are_declared_by_the_canvases() {
    let canvases = canvases();
    for model in [0.0, 1.0, 2.0] {
        let list = serde_json::to_value(lists(model, &[])).unwrap();
        for frame in list["frames"].as_array().unwrap() {
            let canvas = canvases
                .values()
                .find(|canvas| canvas.key == frame["key"])
                .unwrap();
            let mut keys = Vec::new();
            collect(frame, "label", &mut keys);
            for key in keys.into_iter().filter_map(Value::as_str) {
                assert!(canvas.labels.contains_key(key), "{key}");
                for locale in ["en", "de"] {
                    assert!(!canvas.labels[key][locale].is_empty());
                }
            }
            let channels = &canvas.live.as_ref().unwrap().channels;
            let mut live = Vec::new();
            collect(frame, "live", &mut live);
            assert!(!live.is_empty());
            for name in live.into_iter().filter_map(Value::as_str) {
                assert!(channels.iter().any(|channel| channel == name), "{name}");
            }
        }
    }
}

#[test]
fn targets_select_parts_set_the_model_and_move_the_pickup() {
    let params = Parameters::new(&komponist_forte::SPEC, crate::Forte::choice);
    let wire = |id: &str| params.wire_id(id).unwrap();
    for (model, handles) in [(0.0, 1), (1.0, 2), (2.0, 0)] {
        let list = serde_json::to_value(lists(model, &[])).unwrap();
        let mechanism = &list["frames"][0];
        let mut actions = Vec::new();
        collect(mechanism, "action", &mut actions);
        let parts: BTreeSet<u64> = actions
            .iter()
            .filter_map(|action| action["select"]["option"].as_u64())
            .collect();
        assert_eq!(parts, (0..4).collect());
        let models: Vec<u64> = actions
            .iter()
            .filter(|action| action["set"]["param_id"] == wire("model"))
            .filter_map(|action| action["set"]["value"].as_f64().map(|v| v as u64))
            .collect();
        assert_eq!(models, [0, 1, 2]);
        assert_eq!(
            actions
                .iter()
                .filter(|action| action["audition"]["key"] == 60)
                .count(),
            1
        );
        let drags: Vec<_> = actions
            .iter()
            .filter(|action| action.get("drag").is_some())
            .collect();
        assert_eq!(drags.len(), handles, "model {model}");
        for drag in drags {
            let axes: BTreeSet<u64> = ["x", "y"]
                .iter()
                .filter_map(|axis| drag["drag"][axis]["param_id"].as_u64())
                .collect();
            assert_eq!(
                axes,
                [wire("distance"), wire("position")].map(u64::from).into()
            );
        }
    }
}

#[test]
fn the_lists_follow_parameters_not_time() {
    // The same patch draws the same list; a parameter change draws another.
    assert_eq!(lists(0.0, &[]), lists(0.0, &[]));
    assert_ne!(lists(0.0, &[]), lists(0.0, &[("hardness", 0.9)]));
    assert_ne!(lists(2.0, &[]), lists(2.0, &[("felt", 0.9)]));
    assert_ne!(lists(0.0, &[]), lists(0.0, &[("depth", 0.9)]));
}

#[test]
fn every_parameter_is_on_the_card() {
    use komponist_model::params::layout::CellParam;
    // The layout's own controls, the slider lists' rows and the canvas's targets.
    let mut shown: BTreeSet<String> = komponist_forte::SPEC
        .layout()
        .pages
        .iter()
        .flat_map(|page| &page.cells)
        .filter_map(|cell| match &cell.param {
            CellParam::Id(id) => Some(id.as_str().to_owned()),
            _ => None,
        })
        .collect();
    for list in slider_lists().values() {
        for row in list
            .sections
            .iter()
            .flatten()
            .flat_map(|section| &section.rows)
        {
            shown.insert(row.param.as_str().to_owned());
        }
    }
    let params = Parameters::new(&komponist_forte::SPEC, crate::Forte::choice);
    let wires: BTreeMap<u32, String> = komponist_forte::SPEC
        .params()
        .iter()
        .map(|info| {
            (
                params.wire_id(info.id.as_str()).unwrap(),
                info.id.as_str().to_owned(),
            )
        })
        .collect();
    for model in [0.0, 1.0, 2.0] {
        let list = serde_json::to_value(lists(model, &[])).unwrap();
        let mut ids = Vec::new();
        collect(&list, "param_id", &mut ids);
        shown.extend(
            ids.iter()
                .filter_map(|id| wires.get(&(id.as_u64()? as u32)).cloned()),
        );
    }
    for info in komponist_forte::SPEC.params() {
        assert!(
            shown.contains(info.id.as_str()),
            "{} is not on the card",
            info.id
        );
    }
}
