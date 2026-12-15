use komponist_native_clap_sdk::{NativeClapLayout, compile};
use nice_plug::wrapper::clap::Wrapper;
use std::collections::BTreeSet;

use super::layout_contract::Instance;
use super::*;

#[test]
fn layout_keeps_author_ids_for_the_live_parameter_inventory() {
    let first = Instance::new::<FortePlugin>();
    let second = Instance::new::<FortePlugin>();
    // SAFETY: Both instances belong to this thread and remain initialized throughout the check.
    unsafe {
        let panel = FortePlugin::panel();
        let bytes = compile::<FortePlugin>(first.0, &panel).unwrap();
        assert_eq!(bytes, compile::<FortePlugin>(second.0, &panel).unwrap());
        let layout: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        let ids = layout["author_ids"]
            .as_object()
            .unwrap()
            .values()
            .map(|id| id.as_u64().unwrap() as u32)
            .collect::<BTreeSet<_>>();
        let expected = Forte::SPEC
            .params()
            .iter()
            .map(|info| {
                Wrapper::<FortePlugin>::custom_extension_param_id(first.0, info.id.as_str())
                    .unwrap()
            })
            .collect::<BTreeSet<_>>();
        assert_eq!(expected.len(), Forte::SPEC.params().len());
        assert_eq!(ids, expected);
        let author_ids = layout["author_ids"].as_object().unwrap();
        assert_eq!(author_ids.len(), Forte::SPEC.params().len());
        for info in Forte::SPEC.params() {
            assert_eq!(
                author_ids[info.id.as_str()],
                Wrapper::<FortePlugin>::custom_extension_param_id(first.0, info.id.as_str())
                    .unwrap()
            );
        }
    }
}
