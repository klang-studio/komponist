//! Parameter groups with part presets (#579) with `kp-test-parts`: the card header of a group's
//! page names the part its values come from, its menu loads a factory part as one undo step that
//! touches only the group, and a part saved in one instance loads in another instance and project.
//!
//! Skipped with a note when the fixture is missing (`scripts/build-test-plugins.sh`).

use crate::common::ui::{click_at, harness};
use crate::common::*;

use std::path::{Path, PathBuf};

use egui::accesskit::Role;
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use egui_kittest::{Harness, SnapshotResults};

use komponist_app::actions::{EditAction, SelectMode, SelectionChange};
use komponist_app::settings::Settings;
use komponist_app::ui_state::DockTab;
use komponist_app::{Action, App, PluginAction, UiAction};
use komponist_audio::{HostKind, StreamConfig};
use komponist_i18n::Lang;
use komponist_model::edits::{self, NewTrack};
use komponist_model::{DeviceId, Document, PluginFormat, Project};
use komponist_plugin_manager::DeviceStatus;
use komponist_session::device_host::PluginCatalogHost as _;
use komponist_session::engine_sync::{EngineSync, MidiSetup};

const PARTS: &str = "org.klang-studio.komponist.test-parts";
/// The fixture's parameters: volume (Kit), the kick group's and the snare group's.
const VOLUME: u32 = 1;
const KICK: [u32; 2] = [2, 3];
const SNARE: [u32; 2] = [4, 5];

/// The fixture in `project` (a new track), its card in the dock, the user's settings (and parts)
/// at `settings`: `None` without the fixture.
fn parts_app(
    dir: &Path,
    lang: Lang,
    settings: Option<PathBuf>,
    project: &str,
) -> Option<(App, DeviceId)> {
    let dirs = clap_fixture_dirs("parts-clap", "kp-test-parts.clap")?;
    let host = scan_fixture_host(dir, &dirs);
    let plugin = host
        .catalog()
        .entries()
        .iter()
        .find(|entry| entry.plugin.format == PluginFormat::Clap && entry.plugin.id == PARTS)
        .expect("kp-test-parts in the fixture scan")
        .plugin
        .clone();
    let (project, track) = edits::add_track(
        &Project::new(project),
        NewTrack {
            name: Some("Drums".into()),
            hue: None,
            instrument: Some(plugin),
            index: None,
            arm_exclusive: false,
        },
    )
    .unwrap();
    let device = project.track(track)?.channel.instrument()?.1.id;
    let config = StreamConfig {
        host: HostKind::Null,
        buffer_frames: NULL_BUFFER,
        ..StreamConfig::default()
    };
    let (engine, started) = EngineSync::new(&config, MidiSetup::None, Box::new(host));
    started.expect("null backend");
    let mut app = App::new(
        Document::new(project),
        engine,
        Settings::default(),
        settings,
    )
    .with_lang(lang);
    app.dispatch(Action::Ui(UiAction::Select(SelectionChange::Tracks {
        tracks: vec![track],
        mode: SelectMode::Replace,
    })));
    app.dispatch(Action::Ui(UiAction::SetDockTab(DockTab::Devices)));
    step_until(&mut app, "the running fixture with its groups", |app| {
        let host = app.engine().host();
        host.status(device) == DeviceStatus::Ok
            && host
                .native_layout(device)
                .is_some_and(|layout| layout.param_groups().len() == 2)
    });
    Some((app, device))
}

fn value(app: &App, device: DeviceId, id: u32) -> f64 {
    app.engine()
        .host()
        .param_value(device, id)
        .map_or(f64::NAN, |value| value.value)
}

fn values(app: &App, device: DeviceId, ids: &[u32]) -> Vec<f64> {
    ids.iter().map(|&id| value(app, device, id)).collect()
}

/// Steps until the fixture reports `expected` for `ids`.
#[track_caller]
fn wait_values(h: &mut Harness<'_, App>, device: DeviceId, ids: &[u32], expected: &[f64]) {
    let deadline = Deadline::after(PATIENCE);
    while values(h.state(), device, ids) != expected {
        assert!(
            !deadline.passed(),
            "values {:?}, expected {expected:?}",
            values(h.state(), device, ids)
        );
        h.step();
        std::thread::sleep(POLL);
    }
    h.run_steps(3);
}

fn click_label(h: &mut Harness<'_, App>, role: Role, name: &str) {
    let at = h
        .get_all_by_role_and_label(role, name)
        .next()
        .unwrap_or_else(|| panic!("{role:?} {name}"))
        .rect()
        .center();
    click_at(h, at);
    h.run_steps(3);
}

/// Shows the page of the group named `group` (its tab in the page switch).
fn show_page(h: &mut Harness<'_, App>, group: &str) {
    click_label(h, Role::RadioButton, group);
}

/// The menu entries `(role, name)` top to bottom while the part menu is open, headings included.
fn menu(h: &Harness<'_, App>) -> Vec<(Role, String)> {
    let mut entries: Vec<_> = h
        .get_all_by_role(Role::Heading)
        .chain(h.get_all_by_role(Role::MenuItem))
        .chain(h.get_all_by_role(Role::MenuItemCheckBox))
        .map(|node| {
            let top = node.rect().top();
            let node = node.accesskit_node();
            (top, node.role(), node.label().unwrap_or_default())
        })
        .collect();
    entries.sort_by(|a, b| a.0.total_cmp(&b.0));
    entries
        .into_iter()
        .map(|(_, role, name)| (role, name))
        .collect()
}

fn click_entry(h: &mut Harness<'_, App>, name: &str) {
    let at = h
        .get_all_by_role(Role::MenuItemCheckBox)
        .chain(h.get_all_by_role(Role::MenuItem))
        .find(|node| node.accesskit_node().label().as_deref() == Some(name))
        .unwrap_or_else(|| panic!("menu entry {name}"))
        .rect()
        .center();
    click_at(h, at);
    h.run_steps(3);
}

/// Sets each `(id, value)` of `device` as a gesture of its own, as a knob would.
fn edit(h: &mut Harness<'_, App>, device: DeviceId, values: &[(u32, f64)]) {
    for &(id, value) in values {
        let app = h.state_mut();
        app.dispatch(Action::Plugin(PluginAction::BeginParamGesture {
            device,
            id,
        }));
        app.dispatch(Action::Plugin(PluginAction::SetParam { device, id, value }));
        app.dispatch(Action::Edit(EditAction::EndGesture));
    }
}

/// How many steps the document can undo (undoes and redoes them all).
fn depth(h: &mut Harness<'_, App>) -> usize {
    let app = h.state_mut();
    let mut n = 0;
    while app.doc().undo_label().is_some() {
        app.dispatch(Action::Edit(EditAction::Undo));
        n += 1;
    }
    for _ in 0..n {
        app.dispatch(Action::Edit(EditAction::Redo));
    }
    h.run_steps(3);
    n
}

#[test]
fn a_factory_part_loads_only_its_group_in_one_undo_step_and_survives_the_state() {
    let dir = scratch("part-presets-load");
    let Some((app, device)) = parts_app(&dir, Lang::En, None, "Parts") else {
        return;
    };
    let mut h = harness(app);
    // The Kit page offers no group.
    assert!(
        h.query_by_label_contains("Load part").is_none(),
        "no part menu on the Kit page"
    );
    show_page(&mut h, "Snare");
    // Every parameter at its default: the snare comes from „Studio“.
    let button = h.get_by_role_and_label(Role::Button, "Load part: Snare, Studio");
    assert_eq!(
        button.accesskit_node().description().as_deref(),
        Some("Load part: Snare")
    );
    click_label(&mut h, Role::Button, "Load part: Snare, Studio");
    assert_eq!(
        menu(&h),
        [
            (Role::Heading, "Factory".to_owned()),
            (Role::MenuItemCheckBox, "Studio".to_owned()),
            (Role::MenuItemCheckBox, "Funk".to_owned()),
            (Role::MenuItem, "Save Part…".to_owned()),
        ]
    );
    let kit = values(h.state(), device, &[VOLUME, KICK[0], KICK[1]]);
    click_entry(&mut h, "Funk");
    wait_values(&mut h, device, &SNARE, &[0.75, 1.0]);
    // Only the snare changed, as one undo step named after the part.
    assert_eq!(values(h.state(), device, &[VOLUME, KICK[0], KICK[1]]), kit);
    assert!(
        h.query_by_role_and_label(Role::Button, "Load part: Snare, Funk")
            .is_some()
    );
    step_until(h.state_mut(), "the part's undo step", |app| {
        app.doc().undo_label().is_some()
    });
    assert_eq!(
        h.state().doc().undo_label(),
        Some(komponist_app::undo_label::load_part("Snare", "Funk").as_str())
    );
    assert_eq!(depth(&mut h), 1);

    // An edit marks the part as changed.
    edit(&mut h, device, &[(SNARE[1], 0.5)]);
    wait_values(&mut h, device, &SNARE, &[0.75, 0.5]);
    assert!(
        h.query_by_role_and_label(Role::Button, "Load part: Snare, Funk *")
            .is_some()
    );

    // The project keeps the values: a new app on its state loads them.
    let state = super::bundled_synth_ui::capture_document_state(
        h.state_mut(),
        device,
        "the part in the project's state",
    );
    assert!(!state.bytes.is_empty());
    let project = Project::clone(h.state().project());
    drop(h);
    let dirs = clap_fixture_dirs("parts-clap", "kp-test-parts.clap").unwrap();
    let mut reopened = app_with(project, scan_fixture_host(&dir.join("again"), &dirs));
    step_until(&mut reopened, "the reopened part", |app| {
        values(app, device, &SNARE) == [0.75, 0.5] && values(app, device, &KICK) == [0.5, 0.5]
    });
}

#[test]
fn a_saved_part_loads_in_another_instance_and_project() {
    let dir = scratch("part-presets-saved");
    let settings = dir.join("config").join("settings.json");
    let Some((app, device)) = parts_app(&dir.join("a"), Lang::De, Some(settings.clone()), "A")
    else {
        return;
    };
    let mut h = harness(app);
    show_page(&mut h, "Snare");
    edit(&mut h, device, &[(SNARE[0], 0.3), (SNARE[1], 0.9)]);
    wait_values(&mut h, device, &SNARE, &[0.3, 0.9]);
    // The defaults matched „Studio“: changed since.
    click_label(&mut h, Role::Button, "Teil laden: Snare, Studio *");
    click_entry(&mut h, "Teil sichern …");
    h.get_by_role_and_label(Role::TextInput, "Name des Teils")
        .type_text("Proberaum");
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    step_until(h.state_mut(), "the part file", |app| !app.saving_parts());
    h.run_steps(3);
    assert_eq!(
        h.state()
            .ui()
            .status
            .as_ref()
            .map(|status| status.text.as_str()),
        Some("Teil gesichert.")
    );
    let file = settings
        .parent()
        .unwrap()
        .join("parts")
        .join(PARTS)
        .join("snare")
        .join("Proberaum.kppart");
    let part: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&file).expect("the part file")).unwrap();
    assert_eq!(
        part,
        serde_json::json!({"plugin_id": PARTS, "group": "snare", "name": "Proberaum",
                           "values": {"4": 0.3, "5": 0.9}})
    );
    // The saved part names the values now.
    assert!(
        h.query_by_role_and_label(Role::Button, "Teil laden: Snare, Proberaum")
            .is_some()
    );
    drop(h);

    // Another project with another instance reads the part from the settings folder.
    let Some((app, other)) = parts_app(&dir.join("b"), Lang::De, Some(settings), "B") else {
        return;
    };
    let mut h = harness(app);
    show_page(&mut h, "Snare");
    click_label(&mut h, Role::Button, "Teil laden: Snare, Studio");
    assert_eq!(
        menu(&h),
        [
            (Role::Heading, "Mitgeliefert".to_owned()),
            (Role::MenuItemCheckBox, "Studio".to_owned()),
            (Role::MenuItemCheckBox, "Funk".to_owned()),
            (Role::Heading, "Eigene".to_owned()),
            (Role::MenuItemCheckBox, "Proberaum".to_owned()),
            (Role::MenuItem, "Teil sichern …".to_owned()),
        ]
    );
    let kick = values(h.state(), other, &KICK);
    click_entry(&mut h, "Proberaum");
    wait_values(&mut h, other, &SNARE, &[0.3, 0.9]);
    assert_eq!(values(h.state(), other, &KICK), kick);
    step_until(h.state_mut(), "the part's undo step", |app| {
        app.doc().undo_label().is_some()
    });
    assert_eq!(
        h.state().doc().undo_label(),
        Some(komponist_app::undo_label::load_part("Snare", "Proberaum").as_str())
    );
}

#[test]
fn the_part_menu_in_both_languages() {
    let mut results = SnapshotResults::new();
    for (lang, group, studio, snapshot) in [
        (Lang::De, "Snare", "Teil laden: Snare, Studio", "part-menu"),
        (
            Lang::En,
            "Snare",
            "Load part: Snare, Studio",
            "part-menu-en",
        ),
    ] {
        let dir = scratch(snapshot);
        let Some((mut app, _)) = parts_app(&dir, lang, None, "Parts") else {
            return;
        };
        app.engine_mut().hold_engine().expect("engine held");
        let mut h = harness(app);
        show_page(&mut h, group);
        click_label(&mut h, Role::Button, studio);
        assert!(!menu(&h).is_empty(), "{lang:?}");
        // The bridge's realtime notice depends on the machine: no status bar, no CPU meter.
        h.state_mut().ui_mut().status = None;
        h.step();
        let screen = h.ctx.content_rect();
        h.mask(egui::Rect::from_min_max(
            egui::pos2(
                screen.left(),
                screen.bottom() - komponist_tokens::size::STATUSBAR,
            ),
            screen.max,
        ));
        let cpu = h
            .get_by_role_and_label(Role::Status, h.state().lang().transport_cpu())
            .rect();
        h.mask(cpu.expand(2.0));
        h.snapshot(snapshot);
        results.extend_harness(&mut h);
    }
}
