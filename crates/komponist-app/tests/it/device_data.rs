//! Device data through the bridge with `kp-test-data` (#424): a stroke and an action are one
//! undo step each, undo and redo hand the device its captured states, an edit marks a loaded
//! preset as changed („*“) in the same step, and the values survive save and reopen.
//!
//! Skipped with a note when the fixture is missing (`scripts/build-test-plugins.sh`).

use crate::common::*;

use komponist_app::undo_label::{self, DataOp};
use komponist_app::{Action, App, EditAction, PluginAction};
use komponist_model::clap_preset::{ClapPresetLocation, ClapPresetSource, DevicePreset};
use komponist_model::edits::{self, NewTrack};
use komponist_model::{DeviceId, PluginFormat, Project};
use komponist_plugin_api::device_data::{Edit, Request, Snapshot};
use komponist_plugins::{CapturedEditResult, DeviceStatus, PluginManagerEvent};
use komponist_session::device_host::PluginCatalogHost as _;

const DATA: &str = "org.klang-studio.komponist.test-data";
const A_LEN: u32 = 2;

fn data_project(
    dir: &std::path::Path,
) -> Option<(
    Project,
    DeviceId,
    komponist_session::device_host::PluginHost,
)> {
    let dirs = clap_fixture_dirs("clap", "kp-test-data.clap")?;
    let host = scan_fixture_host(dir, &dirs);
    let plugin = host
        .catalog()
        .entries()
        .iter()
        .find(|entry| entry.plugin.format == PluginFormat::Clap && entry.plugin.id == DATA)
        .expect("kp-test-data in the fixture scan")
        .plugin
        .clone();
    let (project, track) = edits::add_track(
        &Project::new("Device data"),
        NewTrack {
            name: None,
            hue: None,
            instrument: Some(plugin),
            index: None,
            arm_exclusive: false,
        },
    )
    .unwrap();
    let device = project.track(track)?.channel.instrument()?.1.id;
    Some((project, device, host))
}

fn running(app: &mut App, device: DeviceId) {
    step_until(app, "the running fixture with its layout", |app| {
        let host = app.engine().host();
        host.status(device) == DeviceStatus::Ok && host.native_layout(device).is_some()
    });
}

fn request_data(app: &mut App, device: DeviceId) {
    app.dispatch(Action::Plugin(PluginAction::RequestDeviceData { device }));
}

/// Asks for the data as a visible card does until `done` holds for the snapshot.
fn data(app: &mut App, device: DeviceId, what: &str, done: impl Fn(&Snapshot) -> bool) -> Snapshot {
    let deadline = std::time::Instant::now() + PATIENCE;
    loop {
        request_data(app, device);
        app.step();
        if let Some(snapshot) = app.engine().host().device_data(device)
            && done(snapshot)
        {
            return snapshot.clone();
        }
        assert!(std::time::Instant::now() < deadline, "no {what}");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

/// Sends one edit and waits for its applied result.
fn edit(app: &mut App, device: DeviceId, edit: Edit, label: String) {
    let revision = data(app, device, "a snapshot", |_| true).revision;
    app.dispatch(Action::Plugin(PluginAction::EditDeviceData {
        device,
        request: Request { revision, edit },
        label,
    }));
    let events = step_until(app, "the applied device-data edit", |app| {
        app.device_events().iter().any(|event| {
            matches!(event, PluginManagerEvent::DeviceDataEdited { device: edited, .. } if *edited == device)
        })
    });
    assert!(
        events.iter().any(|event| matches!(
            event,
            PluginManagerEvent::DeviceDataEdited {
                result: CapturedEditResult::Applied { .. },
                ..
            }
        )),
        "{events:?}"
    );
}

fn preset_modified(app: &App, device: DeviceId) -> Option<bool> {
    let (_, _, device) = app.project().find_device(device)?;
    device.preset.as_ref().map(|preset| preset.modified)
}

fn length(app: &App, device: DeviceId) -> f64 {
    app.engine()
        .host()
        .param_value(device, A_LEN)
        .unwrap()
        .value
}

#[test]
fn strokes_and_actions_are_one_undo_step_each_and_survive_reopen() {
    let dir = tempfile::tempdir().unwrap();
    let Some((project, device, host)) = data_project(dir.path()) else {
        return;
    };
    // A preset the device loaded earlier, so the first edit marks it „*“.
    let project = edits::set_device_preset(
        &project,
        device,
        Some(DevicePreset::loaded(ClapPresetSource {
            location: ClapPresetLocation::Plugin,
            load_key: Some(b"init".to_vec()),
        })),
    )
    .unwrap();
    let mut app = app_with(project, host);
    running(&mut app, device);
    let first = data(&mut app, device, "the first snapshot", |_| true);
    assert_eq!(first.arrays[0].values, [0; 16]);
    // The device's own baseline snapshot may make the document state; let it settle.
    for _ in 0..40 {
        app.step();
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let baseline = app.doc().undo_label().map(str::to_owned);
    assert_eq!(preset_modified(&app, device), Some(false));

    // A stroke: one write, one step, „*“ in the same step.
    let draw = undo_label::device_data(DataOp::Draw, "Spur A");
    edit(
        &mut app,
        device,
        Edit::Write {
            array: 0,
            offset: 1,
            values: vec![3, 4, 5],
        },
        draw.clone(),
    );
    data(&mut app, device, "the drawn steps", |s| {
        s.arrays[0].values[1..4] == [3, 4, 5]
    });
    assert_eq!(app.doc().undo_label(), Some(draw.as_str()));
    assert_eq!(app.undo_text().as_deref(), Some("Spur A: Zeichnen"));
    assert_eq!(preset_modified(&app, device), Some(true));

    // An action that also sets the lane's length: one more step.
    let short = undo_label::device_action("Vorlage", "Kurz");
    edit(&mut app, device, Edit::Action { id: 2 }, short.clone());
    data(&mut app, device, "the template", |s| {
        s.arrays[0].values[..4] == [15, 10, 5, 0]
    });
    step_until(&mut app, "the shortened lane", |app| {
        length(app, device) == 4.0
    });
    assert_eq!(app.undo_text().as_deref(), Some("Vorlage: Kurz"));

    // Undo the action: the stroke's values and the full length come back.
    app.dispatch(Action::Edit(EditAction::Undo));
    data(&mut app, device, "the stroke after undo", |s| {
        s.arrays[0].values[..4] == [0, 3, 4, 5]
    });
    step_until(&mut app, "the length after undo", |app| {
        length(app, device) == 16.0
    });
    assert_eq!(app.doc().undo_label(), Some(draw.as_str()));
    // Undo the stroke: the first values and the unchanged preset.
    app.dispatch(Action::Edit(EditAction::Undo));
    data(&mut app, device, "the first values after undo", |s| {
        s.arrays[0].values == [0; 16]
    });
    assert_eq!(app.doc().undo_label().map(str::to_owned), baseline);
    assert_eq!(preset_modified(&app, device), Some(false));
    // Redo both.
    app.dispatch(Action::Edit(EditAction::Redo));
    app.dispatch(Action::Edit(EditAction::Redo));
    let redone = data(&mut app, device, "the template after redo", |s| {
        s.arrays[0].values[..4] == [15, 10, 5, 0]
    });
    assert_eq!(preset_modified(&app, device), Some(true));

    // Save and reopen: the values live in the device state the file holds.
    let file = dir.path().join("data.komponist");
    komponist_session::project_io::save_project(&file, app.project()).unwrap();
    drop(app);
    let project = komponist_session::project_io::load_project(&file).unwrap();
    let dirs = clap_fixture_dirs("clap", "kp-test-data.clap").unwrap();
    let host = scan_fixture_host(dir.path(), &dirs);
    let mut app = app_with(project, host);
    running(&mut app, device);
    let reopened = data(&mut app, device, "the reopened values", |s| {
        s.arrays[0].values[..4] == [15, 10, 5, 0]
    });
    assert_eq!(reopened.arrays, redone.arrays);
    assert_eq!(length(&app, device), 4.0);
    assert_eq!(preset_modified(&app, device), Some(true));
}

#[test]
fn a_stale_edit_changes_nothing_and_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let Some((project, device, host)) = data_project(dir.path()) else {
        return;
    };
    let mut app = app_with(project, host);
    running(&mut app, device);
    let first = data(&mut app, device, "the first snapshot", |_| true);
    let before = app.doc().undo_label().map(str::to_owned);
    app.dispatch(Action::Plugin(PluginAction::EditDeviceData {
        device,
        request: Request {
            revision: first.revision + 1000,
            edit: Edit::Action { id: 1 },
        },
        label: undo_label::device_action("Vorlage", "Rampe"),
    }));
    app.step();
    assert_eq!(app.doc().undo_label().map(str::to_owned), before);
    assert_eq!(
        data(&mut app, device, "unchanged values", |_| true).arrays,
        first.arrays
    );
}
