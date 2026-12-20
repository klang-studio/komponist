use std::collections::BTreeSet;

use komponist_device_adapter::assert_choice_bindings;
use nice_plug::wrapper::clap::Wrapper;

use super::layout_contract::{Instance, read_layout};
use super::{Quartett, QuartettPlugin};

#[test]
fn the_layout_uses_unique_stable_clap_ids_and_exposes_the_parts() {
    use komponist_device_sdk::{NativeClapLayout, compile};
    let check = Instance::new::<QuartettPlugin>();
    // SAFETY: the live instance and panel belong to this plugin.
    unsafe { compile::<QuartettPlugin>(check.0, &QuartettPlugin::panel()) }.unwrap();
    let layout = read_layout::<QuartettPlugin>();
    let ids = layout["author_ids"].as_object().unwrap();
    let instance = Instance::new::<QuartettPlugin>();
    let mut seen = BTreeSet::new();
    for param in komponist_quartett::SPEC.params() {
        let id = param.id.as_str();
        // SAFETY: Instance is initialized on this thread and outlives the read.
        let wire = unsafe { Wrapper::<QuartettPlugin>::custom_extension_param_id(instance.0, id) }
            .expect("published parameter");
        assert_eq!(ids[id], wire);
        assert!(seen.insert(wire), "duplicate wire {wire}");
    }
    assert_eq!(ids.len(), seen.len());
    assert_eq!(layout["param_groups"].as_array().unwrap().len(), 3);
    assert!(
        layout["group_presets"]
            .as_array()
            .is_some_and(|presets| !presets.is_empty())
    );
}

#[test]
fn all_clap_categorical_choices_match_the_device_spec() {
    assert_choice_bindings::<Quartett>();
}

#[test]
fn silent_switches_publish_standard_clap_names() {
    use clap_sys::ext::note_name::*;
    let instance = Instance::new::<QuartettPlugin>();
    // SAFETY: Instance owns the initialized plugin for the entire query.
    unsafe {
        let plugin = instance.0;
        let ptr = ((*plugin).get_extension.unwrap())(plugin, CLAP_EXT_NOTE_NAME.as_ptr());
        assert!(!ptr.is_null());
        let ext = &*ptr.cast::<clap_plugin_note_name>();
        assert_eq!(ext.count.unwrap()(plugin), 7);
        use komponist_device_sdk::note_names::{EXTENSION_ID, NoteKind, NoteMetadata};
        let table = ((*plugin).get_extension.unwrap())(plugin, EXTENSION_ID.as_ptr());
        let meta = table.cast::<NoteMetadata>().as_ref().unwrap();
        let mut translation = [0; 256];
        let mut name = std::mem::MaybeUninit::uninit();
        for i in 0..7 {
            assert!(ext.get.unwrap()(plugin, i, name.as_mut_ptr()));
            let entry = name.assume_init();
            assert_eq!(entry.key, 12 + i as i16);
            assert_eq!(entry.channel, -1);
            assert_ne!(entry.name[0], 0);
            assert_eq!(
                (meta.get)(plugin.cast(), i, &mut translation),
                NoteKind::KeySwitch as u32
            );
            assert_ne!(translation[0], 0);
            if i == 5 {
                assert_eq!(
                    std::ffi::CStr::from_bytes_until_nul(&translation).unwrap(),
                    c"Flageolett"
                );
            }
        }
        assert_eq!(
            std::ffi::CStr::from_bytes_until_nul(&translation).unwrap(),
            c"Endlos"
        );
        assert!(!ext.get.unwrap()(plugin, 7, name.as_mut_ptr()));
    }
}
