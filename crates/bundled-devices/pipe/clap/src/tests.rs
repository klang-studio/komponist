use std::collections::BTreeSet;

use komponist_device_adapter::assert_choice_bindings;
use komponist_device_sdk::{NativeClapLayout, compile};
use nice_plug::wrapper::clap::Wrapper;

use super::layout_contract::{Instance, read_layout};
use super::{Pipe, PipePlugin};

#[test]
fn the_layout_uses_unique_stable_clap_ids_and_exposes_the_parts() {
    let instance = Instance::new::<PipePlugin>();
    // SAFETY: Instance is initialized on this thread and outlives the read.
    unsafe { compile::<PipePlugin>(instance.0, &PipePlugin::panel()) }.unwrap();
    let layout = read_layout::<PipePlugin>();
    let ids = layout["author_ids"].as_object().unwrap();
    let mut seen = BTreeSet::new();
    for param in komponist_pipe::SPEC.params() {
        let id = param.id.as_str();
        // SAFETY: Instance is initialized on this thread and outlives the read.
        let wire = unsafe { Wrapper::<PipePlugin>::custom_extension_param_id(instance.0, id) }
            .expect("published parameter");
        assert_eq!(ids[id], wire);
        assert!(seen.insert(wire), "duplicate wire {wire}");
    }
    assert_eq!(ids.len(), seen.len());
    assert_eq!(layout["param_groups"].as_array().unwrap().len(), 7);
    assert!(
        layout["group_presets"]
            .as_array()
            .is_some_and(|presets| !presets.is_empty())
    );
}

#[test]
fn all_clap_categorical_choices_match_the_device_spec() {
    assert_choice_bindings::<Pipe>();
}
