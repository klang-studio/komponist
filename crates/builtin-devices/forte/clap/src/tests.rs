use komponist_device_sdk::{NativeClapLayout, compile};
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

/// A fully wildcard CLAP choke reaches Forte through the adapter as a choke: every voice ends at
/// once, not with its release.
#[test]
fn a_global_clap_choke_cuts_every_voice() {
    use komponist_device_adapter::to_device_note;
    use komponist_device_core::dispatch_note;
    use nice_plug::midi::{Channel, Key, NoteEvent, VoiceID};

    for model in [0.0, 2.0] {
        let mut dsp = komponist_forte::dsp();
        dsp.activate(48_000.);
        dsp.set_param(komponist_forte::param::MODEL as usize, model);
        for key in [48, 60, 64] {
            dsp.note_on(key, 110);
        }
        let (mut left, mut right) = ([0.; 256], [0.; 256]);
        dsp.process([&[]; 2], [&mut left, &mut right]);
        assert!(left.iter().any(|x| x.abs() > 1e-3), "model {model} sounds");
        let choke = to_device_note(NoteEvent::Choke {
            timing: 0,
            voice_id: VoiceID::Wildcard,
            channel: Channel::Wildcard,
            key: Key::Wildcard,
        })
        .expect("a choke is a device note");
        dispatch_note(&mut *dsp, choke);
        // The 2 ms choke fades are done within the next blocks.
        for _ in 0..2 {
            dsp.process([&[]; 2], [&mut left, &mut right]);
        }
        let peak = left
            .iter()
            .chain(&right)
            .fold(0.0_f32, |m, x| m.max(x.abs()));
        assert!(
            peak < 1e-4,
            "model {model} still sounds after a global choke: {peak}"
        );
    }
}
