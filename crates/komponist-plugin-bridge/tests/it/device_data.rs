//! Device data (#424) through the real bridge with `kp-test-data`: the snapshot, a write, a
//! stale, an invalid and an unavailable edit, an action that also sets a parameter, the two
//! captured states (the undo step) and their restore, inactive and while processing.
//!
//! Skipped with a note when the fixture is missing (`scripts/build-test-plugins.sh`).

use crate::common;

use common::*;
use komponist_bridge_protocol::{BridgeMsg, ControlMsg};
use komponist_plugin_contract::device_data::{Edit, EditResult, EditStatus, Request, Snapshot};
use komponist_plugin_contract::native_layout::NativeLayout;

const DATA: &str = "org.klang-studio.komponist.test-data";
const A_LEN: u32 = 2;

fn snapshot(bridge: &mut Bridge, request: u32) -> Snapshot {
    bridge.send(ControlMsg::GetDeviceData(request));
    let bytes = bridge.expect("DeviceData", |m| match m {
        BridgeMsg::DeviceData(answer, bytes) if *answer == request => Some(bytes.clone()),
        _ => None,
    });
    Snapshot::decode(&bytes.expect("a snapshot")).expect("a valid snapshot")
}

fn edit(bridge: &mut Bridge, request: u32, edit: &Request) -> (EditResult, Snapshot) {
    let mut bytes = vec![0; komponist_plugin_contract::device_data::MAX_EDIT_BYTES];
    let len = edit.encode(&mut bytes).expect("a bounded request");
    bridge.send(ControlMsg::EditDeviceData {
        request,
        edit: bytes[..len].to_vec(),
        expected: Vec::new(),
    });
    bridge.expect("DeviceDataEdited", |m| match m {
        BridgeMsg::DeviceDataEdited(answer, result, bytes) if *answer == request => Some((
            result.clone(),
            Snapshot::decode(bytes.as_deref().expect("the snapshot after the edit"))
                .expect("a valid snapshot"),
        )),
        _ => None,
    })
}

fn write(revision: u64, array: u8, offset: u16, values: Vec<i16>) -> Request {
    Request {
        revision,
        edit: Edit::Write {
            array,
            offset,
            values,
        },
    }
}

fn applied(result: EditResult) -> (Vec<u8>, Vec<u8>) {
    match result {
        EditResult::Applied {
            previous_state,
            state,
        } => (previous_state, state),
        other => panic!("expected an applied edit, got {other:?}"),
    }
}

fn round_trip(bridge: &mut Bridge) {
    let first = snapshot(bridge, 1);
    let lengths: Vec<_> = first.arrays.iter().map(|a| a.values.len()).collect();
    assert_eq!(lengths, [16, 16, 8]);
    assert!(first.arrays[0].editable && !first.arrays[2].editable);

    // A write is applied, captured on both sides and answered with the new values.
    let (result, after) = edit(bridge, 2, &write(first.revision, 0, 2, vec![7, 8]));
    let (previous, state) = applied(result);
    assert_ne!(previous, state);
    assert_eq!(after.arrays[0].values[2..4], [7, 8]);
    assert_ne!(after.revision, first.revision);

    // The revision the user saw is gone, a value outside the domain is invalid, the grid is
    // read-only while its toggle is off.
    let (result, _) = edit(bridge, 3, &write(first.revision, 0, 0, vec![1]));
    assert_eq!(result, EditResult::Rejected(EditStatus::Stale));
    let (result, _) = edit(bridge, 4, &write(after.revision, 0, 0, vec![16]));
    assert_eq!(result, EditResult::Rejected(EditStatus::Invalid));
    let (result, _) = edit(bridge, 5, &write(after.revision, 2, 0, vec![1]));
    assert_eq!(result, EditResult::Rejected(EditStatus::Unavailable));
    let action = |id| Request {
        revision: after.revision,
        edit: Edit::Action { id },
    };
    let (result, _) = edit(bridge, 6, &action(3));
    assert_eq!(
        result,
        EditResult::Rejected(EditStatus::Invalid),
        "no such action"
    );

    // An action may set the device's own parameter; the captured state holds it.
    let (result, shortened) = edit(bridge, 7, &action(2));
    let (before_action, after_action) = applied(result);
    assert_eq!(shortened.arrays[0].values[..4], [15, 10, 5, 0]);
    assert_eq!(
        before_action, state,
        "the step before the action is the write's"
    );

    // Undo hands the device its earlier state; the values and the length come back.
    bridge.send(ControlMsg::SetState {
        request: 40,
        state: before_action.clone(),
    });
    let values = bridge.expect_restore(40).unwrap();
    let len = values.iter().find(|value| value.id == A_LEN).unwrap();
    assert_eq!(len.value, 16.0);
    let undone = snapshot(bridge, 8);
    assert_eq!(undone.arrays[0].values[2..4], [7, 8]);
    // Redo.
    bridge.send(ControlMsg::SetState {
        request: 41,
        state: after_action,
    });
    let values = bridge.expect_restore(41).unwrap();
    let len = values.iter().find(|value| value.id == A_LEN).unwrap();
    assert_eq!(len.value, 4.0);
    assert_eq!(snapshot(bridge, 9).arrays[0].values[..4], [15, 10, 5, 0]);
}

#[test]
fn device_data_round_trips_through_the_bridge() {
    let Some(bundle) = fixture("kp-test-data") else {
        return;
    };
    let mut bridge = Bridge::spawn();
    let info = bridge.load(&bundle, DATA);
    let layout = NativeLayout::parse(info.native_layout.as_deref().expect("a native layout"))
        .expect("a valid layout");
    assert_eq!(layout.device_data().len(), 3);
    round_trip(&mut bridge);
    assert_eq!(bridge.shutdown(), EXIT_OK);
}

#[test]
fn device_data_edits_pause_processing_while_active() {
    let Some(bundle) = fixture("kp-test-data") else {
        return;
    };
    let mut bridge = Bridge::spawn();
    bridge.load(&bundle, DATA);
    bridge.activate();
    bridge.block(&[note_on(0, 60)]);
    round_trip(&mut bridge);
    // The audio thread kept working after the captured edits.
    bridge.block(&[note_off(0, 60)]);
    assert_eq!(bridge.shutdown(), EXIT_OK);
}
