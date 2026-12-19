use std::collections::BTreeSet;

use komponist_device_adapter::assert_choice_bindings;
use nice_plug::wrapper::clap::Wrapper;

use super::layout_contract::{Instance, read_layout};
use super::{Wind, WindPlugin};

#[test]
fn the_layout_uses_unique_stable_clap_ids_and_exposes_the_parts() {
    use komponist_device_sdk::{NativeClapLayout, compile};
    super::layout_contract::assert_localized_bindings::<WindPlugin>(54);
    let check = Instance::new::<WindPlugin>();
    // SAFETY: the live instance and panel belong to this plugin.
    unsafe { compile::<WindPlugin>(check.0, &WindPlugin::panel()) }.unwrap();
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
        assert_eq!(group["page"], page);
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
