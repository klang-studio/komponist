//! Device data through the bridge with `kp-test-data` (#424): a stroke and an action are one
//! undo step each, undo and redo hand the device its captured states, an edit marks a loaded
//! preset as changed („*“) in the same step, and the values survive save and reopen. The step
//! graph of the card (#425) sends its strokes and context-menu templates the same way.
//!
//! Skipped with a note when the fixture is missing (`scripts/build-test-plugins.sh`).

use crate::common::ui::{self, run_until, run_until_ui};
use crate::common::*;

use egui::accesskit::Role;
use egui::{Modifiers, PointerButton, Pos2};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable as _};

use komponist_app::actions::{SelectMode, SelectionChange};
use komponist_app::ui_state::DockTab;
use komponist_app::undo_label::{self, DataOp};
use komponist_app::{Action, App, EditAction, PluginAction, UiAction};
use komponist_model::clap_preset::{ClapPresetLocation, ClapPresetSource, DevicePreset};
use komponist_model::edits::{self, NewTrack};
use komponist_model::{DeviceId, PluginFormat, Project};
use komponist_plugin_contract::device_data::{Edit, Request, Snapshot};
use komponist_plugin_manager::{CapturedEditResult, DeviceStatus, PluginManagerEvent};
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

/// #477: a bridged plugin that sets two parameters from `process` when the host sets a third
/// (kp-test-data's `Couple`). With both lanes in Touch and playback running, the value flagged
/// `CLAP_EVENT_DONT_RECORD` reaches the host's state and its lane stays empty; the value without
/// the flag punches in and is recorded, as a plugin GUI edit is.
#[test]
fn a_bridged_value_flagged_dont_record_reaches_the_host_but_not_its_lane() {
    use komponist_app::TransportAction;
    use komponist_app::views::automation::Action as Automation;
    use komponist_engine::TransportState;
    use komponist_model::ChannelRef;
    use komponist_model::automation::{AutomationMode, AutomationOwner, AutomationTarget};
    use komponist_model::params::ParamId;

    const COUPLE: u32 = 30;
    const COUPLED: u32 = 31;
    const COUPLED_RECORDED: u32 = 32;
    let dir = tempfile::tempdir().unwrap();
    let Some((project, device, host)) = data_project(dir.path()) else {
        return;
    };
    let mut app = app_with(project, host);
    running(&mut app, device);
    let (ChannelRef::Track(track), _, _) = app.project().find_device(device).unwrap() else {
        unreachable!("the instrument is on a track")
    };
    let owner = AutomationOwner::Track(track);
    let target = |id| AutomationTarget::Param {
        device,
        param: ParamId::plugin(id),
    };
    for id in [COUPLED, COUPLED_RECORDED] {
        app.dispatch(Action::Automation(Automation::ShowTarget {
            owner,
            replace: None,
            target: target(id),
            label: String::new(),
        }));
        let lane = app
            .project()
            .track(track)
            .unwrap()
            .automation
            .lane(&target(id));
        app.dispatch(Action::Automation(Automation::Mode(
            owner,
            lane.unwrap().id,
            AutomationMode::Touch,
        )));
    }
    let points = |app: &App, id| {
        let automation = &app.project().track(track).unwrap().automation;
        automation
            .lane(&target(id))
            .unwrap()
            .points
            .as_slice()
            .to_vec()
    };

    app.dispatch(Action::Transport(TransportAction::TogglePlay));
    // The bridge receives this fixture's edit on its control socket. Wait for the engine to
    // start playback with both Touch lanes before the bridge can produce the coupled events.
    step_until(&mut app, "playback with both Touch lanes", |app| {
        app.transport() == TransportState::Playing
            && app.engine().program().is_some_and(|program| {
                [COUPLED, COUPLED_RECORDED].into_iter().all(|id| {
                    program.automation_mode(owner, &target(id)) == Some(AutomationMode::Touch)
                })
            })
    });
    app.dispatch(Action::Plugin(PluginAction::SetParam {
        device,
        id: COUPLE,
        value: 7.0,
    }));
    step_until(&mut app, "both coupled values in the host", |app| {
        let host = app.engine().host();
        [COUPLED, COUPLED_RECORDED]
            .iter()
            .all(|&id| host.param_value(device, id).is_some_and(|p| p.value == 7.0))
    });
    // The unrecorded value is a plain change of the base; the recorded one is the lane's while
    // it writes.
    assert_eq!(app.engine().host().param_base(device, COUPLED), Some(7.0));
    // Half a bar at the fixture project's default tempo gives the implicit touch one second
    // of processed playback, independent of how fast the null audio thread is scheduled.
    let touch_end = app.engine().playhead().0 + BAR / 2;
    step_until(&mut app, "the end of the implicit touch", |app| {
        app.engine().playhead().0 >= touch_end
    });
    app.dispatch(Action::Transport(TransportAction::Stop));
    // The stop reaches the engine thread and ends the pass; then the recorded value is in.
    step_until(&mut app, "the recorded control value", |app| {
        points(app, COUPLED_RECORDED)
            .iter()
            .any(|point| (point.value - 7.0 / 15.0).abs() < 1e-6)
    });
    assert!(
        points(&app, COUPLED).is_empty(),
        "{:?}",
        points(&app, COUPLED)
    );
}

/// The columns of the visible step graph's steps („Schritt 3, 0“), left to right.
fn step_columns(h: &Harness<'_, App>) -> Vec<egui::Rect> {
    let mut columns: Vec<egui::Rect> = h
        .get_all_by_role(Role::Slider)
        .filter(|n| {
            n.accesskit_node()
                .label()
                .is_some_and(|l| l.starts_with("Schritt "))
        })
        .map(|n| n.rect())
        .collect();
    columns.sort_by(|a, b| a.left().total_cmp(&b.left()));
    columns
}

/// Asks for the data as the visible card does until `done` holds for lane A's values.
fn lane_a(h: &mut Harness<'_, App>, device: DeviceId, what: &str, done: impl Fn(&[i16]) -> bool) {
    run_until(h, what, |app| {
        app.engine()
            .host()
            .device_data(device)
            .is_some_and(|s| done(&s.arrays[0].values))
    });
    // `run_until` steps only while waiting: ask once more so a later wait sees fresh values.
    h.state_mut()
        .dispatch(Action::Plugin(PluginAction::RequestDeviceData { device }));
}

#[test]
fn the_step_graph_sends_a_stroke_and_a_template_as_one_undo_step_each() {
    let dir = tempfile::tempdir().unwrap();
    let Some((project, device, host)) = data_project(dir.path()) else {
        return;
    };
    let track = project.tracks[0].id;
    let mut app = app_with(project, host);
    app.dispatch(Action::Ui(UiAction::Select(SelectionChange::Tracks {
        tracks: vec![track],
        mode: SelectMode::Replace,
    })));
    app.dispatch(Action::Ui(UiAction::SetDockTab(DockTab::Devices)));
    running(&mut app, device);
    data(&mut app, device, "the first snapshot", |_| true);
    // The device's own baseline snapshot may make the document state; let it settle.
    for _ in 0..40 {
        app.step();
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let baseline = app.doc().undo_label().map(str::to_owned);
    let mut h = ui::harness(app);
    run_until_ui(&mut h, "lane A's step graph", |h| {
        step_columns(h).len() == 16
    });
    let columns = step_columns(&h);
    // Lane A stacks 0 … 15: the centre of step `i` at the height of value `v`.
    let at = |i: usize, v: f32| {
        let c = columns[i];
        Pos2::new(c.center().x, c.bottom() - v * c.height() / 15.0)
    };

    // A stroke from step 3 at 4 to step 6 at 10: one write, one undo step.
    ui::settle(&mut h);
    h.hover_at(at(2, 4.0));
    h.step();
    ui::button(
        &h,
        at(2, 4.0),
        PointerButton::Primary,
        true,
        Modifiers::NONE,
    );
    h.step();
    h.hover_at(at(5, 10.0));
    h.step();
    ui::button(
        &h,
        at(5, 10.0),
        PointerButton::Primary,
        false,
        Modifiers::NONE,
    );
    h.run_steps(2);
    lane_a(&mut h, device, "the drawn steps", |v| {
        v[..7] == [0, 0, 4, 6, 8, 10, 0]
    });
    run_until(&mut h, "the stroke's undo step", |app| {
        app.undo_text().as_deref() == Some("Spur A: Zeichnen")
    });
    assert_eq!(
        h.state().doc().undo_label(),
        Some(undo_label::device_data(DataOp::Draw, "Spur A").as_str())
    );
    // Undo: the first values, and no step of the stroke is left.
    h.state_mut().dispatch(Action::Edit(EditAction::Undo));
    lane_a(&mut h, device, "the first values after undo", |v| {
        v == [0; 16]
    });
    assert_eq!(h.state().doc().undo_label().map(str::to_owned), baseline);

    // „Vorlage ▸ Kurz“ from the graph's context menu: the device's action, one undo step.
    ui::right_click(&mut h, at(8, 3.0));
    h.get_by_role_and_label(Role::MenuItem, "Vorlage").click();
    h.run_steps(2);
    h.get_by_role_and_label(Role::MenuItem, "Kurz").click();
    h.run_steps(2);
    lane_a(&mut h, device, "the template", |v| v[..4] == [15, 10, 5, 0]);
    run_until(&mut h, "the shortened lane", |app| {
        length(app, device) == 4.0
    });
    run_until(&mut h, "the template's undo step", |app| {
        app.undo_text().as_deref() == Some("Vorlage: Kurz")
    });
    h.state_mut().dispatch(Action::Edit(EditAction::Undo));
    lane_a(
        &mut h,
        device,
        "the values after undoing the template",
        |v| v == [0; 16],
    );
    run_until(&mut h, "the length after undo", |app| {
        length(app, device) == 16.0
    });
    assert_eq!(h.state().doc().undo_label().map(str::to_owned), baseline);
}
