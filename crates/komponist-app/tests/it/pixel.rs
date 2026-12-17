//! Pixel (#421) in the app: snapshots of its three pages in German and English, the device data
//! of the bundled device in-process (a template is one undo step that also sets the lane's
//! length), the sequence switch, dimmed controls, and the chip character that sets the chip
//! stage's knobs in one step.

use egui::Pos2;
use egui::accesskit::Role;
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use egui_kittest::{Harness, SnapshotResults};
use komponist_app::actions::{DropTarget, SelectMode, SelectionChange};
use komponist_app::ui_state::DockTab;
use komponist_app::{Action, App, EditAction, PluginAction, UiAction};
use komponist_i18n::Lang;
use komponist_model::{DeviceId, Project};
use komponist_plugin_contract::device_data::{Edit, Request, Snapshot};
use komponist_plugin_manager::{CapturedEditResult, PluginManagerEvent};

use crate::common::ui::{click_at, harness};
use crate::common::{
    PATIENCE, assert_authored_plain, author_base, author_parameter, author_wire_value,
    set_authored_param as set, shipped_plugin, step_until, wait_for_layout,
};

const PLUGIN: &str = "org.klang-studio.komponist.pixel";
const CARD: &str = "Pixel";

fn app_with_pixel(lang: Lang) -> Option<(App, DeviceId)> {
    let mut app = App::headless(Project::new("Pixel")).with_lang(lang);
    let Some(plugin) = shipped_plugin(app.engine().host(), PLUGIN) else {
        assert!(
            std::env::var_os("KOMPONIST_REQUIRE_FIXTURES").is_none_or(|value| value != "1"),
            "required bundled fixture {PLUGIN} is missing from the catalog"
        );
        return None;
    };
    app.dispatch(Action::Plugin(PluginAction::Add {
        plugin,
        target: DropTarget::NewTrack { index: None },
    }));
    let track = app.project().tracks[0].id;
    let device = app.project().tracks[0].channel.devices[0].id;
    app.dispatch(Action::Ui(UiAction::Select(SelectionChange::Tracks {
        tracks: vec![track],
        mode: SelectMode::Replace,
    })));
    app.dispatch(Action::Ui(UiAction::SetDockTab(DockTab::Devices)));
    wait_for_layout(&mut app, device);
    Some((app, device))
}

/// Asks for the data as a visible card does until `done` holds for the snapshot.
fn data(app: &mut App, device: DeviceId, what: &str, done: impl Fn(&Snapshot) -> bool) -> Snapshot {
    let deadline = std::time::Instant::now() + PATIENCE;
    loop {
        app.dispatch(Action::Plugin(PluginAction::RequestDeviceData { device }));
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

/// Sends one device-data edit and waits until the device applied it.
fn edit(app: &mut App, device: DeviceId, edit: Edit, label: &str) {
    let revision = data(app, device, "a snapshot", |_| true).revision;
    app.dispatch(Action::Plugin(PluginAction::EditDeviceData {
        device,
        request: Request { revision, edit },
        label: label.into(),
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

/// „Puls-Lead“ on the console chip with a hand-tuned low pass, as on sheet 01, and the volume
/// sequence of sheet 02: 24 steps, loop 11–14, release at 15.
fn sheet_patch(app: &mut App, device: DeviceId) {
    let volume = [
        15, 13, 12, 11, 10, 10, 9, 9, 8, 8, 8, 7, 8, 7, 6, 5, 4, 3, 2, 2, 1, 1, 0, 0,
    ];
    // The stroke first: a captured edit waits for parameter writes the device has not confirmed.
    edit(
        app,
        device,
        Edit::Write {
            array: 0,
            offset: 0,
            values: volume.to_vec(),
        },
        "stroke",
    );
    for (key, value) in [
        ("pulse_width", 1.0),
        ("chip", 1.0),
        ("bits", 4.0),
        ("rate", 16_000.0),
        ("lowpass", 12_000.0),
        ("release", 0.04),
        ("velocity", 0.4),
        ("vol_len", 24.0),
        ("vol_loop_start", 11.0),
        ("vol_loop_end", 14.0),
        ("vol_release", 15.0),
        ("arp_on", 1.0),
        ("vib_depth", 20.0),
        ("vib_delay", 0.25),
        ("vib_fade", 0.12),
        ("voice_mode", 2.0),
    ] {
        set(app, device, key, value);
    }
}

fn page_to(h: &mut Harness<'_, App>, device: DeviceId, page: usize) {
    h.state_mut()
        .dispatch(Action::Ui(UiAction::SetDevicePage { device, page }));
    h.run_steps(3);
}

fn mask_cpu(h: &mut Harness<'_, App>, lang: Lang) {
    let cpu = match lang {
        Lang::En => komponist_i18n::en::TRANSPORT_CPU,
        _ => komponist_i18n::de::TRANSPORT_CPU,
    };
    let cpu = h.get_by_role_and_label(Role::Status, cpu).rect();
    h.mask(cpu.expand(2.0));
}

fn shot(h: &mut Harness<'_, App>, lang: Lang, name: &str, results: &mut SnapshotResults) {
    h.hover_at(Pos2::new(900.0, 300.0));
    h.run_steps(30);
    mask_cpu(h, lang);
    h.snapshot(name);
    results.extend_harness(h);
}

fn card<'h>(h: &'h Harness<'_, App>, lang: Lang) -> egui_kittest::Node<'h> {
    let name: &'static str = Box::leak(lang.devices_card(CARD).into_boxed_str());
    h.get_by_role_and_label(Role::Group, name)
}

#[test]
fn snapshot_of_the_pages_in_both_languages() {
    let mut results = SnapshotResults::new();
    for (lang, suffix) in [(Lang::De, ""), (Lang::En, "-en")] {
        let Some((mut app, device)) = app_with_pixel(lang) else {
            eprintln!("skipping: build Pixel with scripts/build-test-plugins.sh");
            return;
        };
        sheet_patch(&mut app, device);
        let mut h = harness(app);
        shot(
            &mut h,
            lang,
            &format!("pixel-klang-1x{suffix}"),
            &mut results,
        );
        page_to(&mut h, device, 1);
        shot(
            &mut h,
            lang,
            &format!("pixel-sequenzen-1x{suffix}"),
            &mut results,
        );
        page_to(&mut h, device, 2);
        shot(
            &mut h,
            lang,
            &format!("pixel-spiel-1x{suffix}"),
            &mut results,
        );
    }
}

#[test]
fn a_template_is_one_undo_step_that_sets_the_lanes_length() {
    let Some((mut app, device)) = app_with_pixel(Lang::De) else {
        return;
    };
    // The arpeggio's first template, „Dur“: action 100 × (lane 2) + 1 (Pixel's action ids).
    let major = 201;
    edit(&mut app, device, Edit::Action { id: major }, "template");
    let arp = |snapshot: &Snapshot| snapshot.arrays[1].values[..3] == [0, 4, 7];
    data(&mut app, device, "the major triad", arp);
    let len = author_wire_value(&app, device, author_parameter(&app, device, "arp_len"), 3.0);
    step_until(&mut app, "the template's length", |app| {
        (author_base(app, device, "arp_len") - len).abs() < 1e-6
    });
    assert_eq!(app.undo_text().as_deref(), Some("template"));
    app.dispatch(Action::Edit(EditAction::Undo));
    data(&mut app, device, "the lane before the template", |s| {
        !arp(s)
    });
    assert_authored_plain(&app, device, "arp_len", 16.0);
    app.dispatch(Action::Edit(EditAction::Redo));
    data(&mut app, device, "the template again", arp);
    assert_authored_plain(&app, device, "arp_len", 3.0);
}

#[test]
fn the_switch_shows_another_sequence_and_unused_controls_dim() {
    let Some((mut app, device)) = app_with_pixel(Lang::De) else {
        return;
    };
    set(&mut app, device, "shape", 1.0);
    let mut h = harness(app);
    h.run_steps(5);
    // The triangle needs no pulse width, noise mode or wave template.
    let segment = card(&h, Lang::De).get_by_role_and_label(Role::RadioButton, "Pulsbreite: 25 %");
    assert!(segment.accesskit_node().is_disabled());
    let shape = card(&h, Lang::De).get_by_role_and_label(Role::RadioButton, "Form: Dreieck");
    assert!(!shape.accesskit_node().is_disabled());
    card(&h, Lang::De).get_by_role_and_label(Role::Group, "Welle");
    page_to(&mut h, device, 1);
    card(&h, Lang::De).get_by_role_and_label(Role::Group, "Sequenz · Lautst.");
    // The volume sequence has no mode: the dropdown stays in place, dimmed and empty.
    let mode = card(&h, Lang::De).get_by_role_and_label(Role::ComboBox, "Modus");
    assert!(mode.accesskit_node().is_disabled());
    let step = card(&h, Lang::De).get_by_label("Schritt 1, 15");
    assert!(step.accesskit_node().role() != Role::Unknown);
    let arpeggio = card(&h, Lang::De)
        .get_by_role_and_label(Role::RadioButton, "Sequenz: Arpeggio")
        .rect()
        .center();
    click_at(&mut h, arpeggio);
    h.run_steps(5);
    card(&h, Lang::De).get_by_role_and_label(Role::Group, "Sequenz · Arpeggio");
    let mode = card(&h, Lang::De).get_by_role_and_label(Role::ComboBox, "Modus");
    assert!(!mode.accesskit_node().is_disabled());
    let amount = card(&h, Lang::De).get_by_role_and_label(Role::SpinButton, "Menge");
    assert!(
        amount.accesskit_node().is_disabled(),
        "the arpeggio has no amount"
    );
}

#[test]
fn choosing_a_chip_character_sets_the_chip_stage_in_one_step() {
    let Some((app, device)) = app_with_pixel(Lang::De) else {
        return;
    };
    let mut h = harness(app);
    h.run_steps(5);
    // The console's own settings read as the plain character; a knob moved away marks it.
    for (key, value) in [
        ("chip", 1.0),
        ("bits", 4.0),
        ("rate", 16_000.0),
        ("lowpass", 14_000.0),
    ] {
        set(h.state_mut(), device, key, value);
    }
    chip_reads(&mut h, "Konsole");
    set(h.state_mut(), device, "lowpass", 12_000.0);
    chip_reads(&mut h, "Konsole *");
    // Choosing the clean character sets its bits, rate, low pass and smooth with it.
    let chip = card(&h, Lang::De)
        .get_by_role_and_label(Role::ComboBox, "Chip")
        .rect()
        .center();
    click_at(&mut h, chip);
    h.run_steps(3);
    let clean = h.get_by_label("Rein").rect().center();
    click_at(&mut h, clean);
    h.run_steps(3);
    let app = h.state_mut();
    let bits_at = |app: &App, plain: f64| {
        let bits = author_wire_value(app, device, author_parameter(app, device, "bits"), plain);
        (author_base(app, device, "bits") - bits).abs() < 1e-6
    };
    step_until(app, "the clean chip's bits", |app| bits_at(app, 16.0));
    assert_authored_plain(app, device, "chip", 0.0);
    assert_authored_plain(app, device, "lowpass", 20_000.0);
    // One undo takes the character and what it set back.
    app.dispatch(Action::Edit(EditAction::Undo));
    step_until(app, "the console's bits again", |app| bits_at(app, 4.0));
    assert_authored_plain(app, device, "chip", 1.0);
    assert_authored_plain(app, device, "lowpass", 12_000.0);
}

/// #496: the chip choice arrives before the snapshot of the knob turns that preceded it, as in a
/// fast build where the plugin's debounced snapshot (1 s after the last turn) has not fired yet.
/// No frame runs between the turns and the choice, so the host cannot deliver that snapshot in
/// between, whatever the build speed. The one snapshot that follows holds both edits; still the
/// choice is one undo step named after the chip, and its undo keeps the turns.
#[test]
fn a_chip_choice_before_the_snapshot_of_earlier_turns_is_one_step_of_its_own() {
    let Some((mut app, device)) = app_with_pixel(Lang::De) else {
        return;
    };
    // Pixel reports „Init“ when it starts: the first turn marks it as changed in a step.
    step_until(&mut app, "the start preset", |app| {
        app.project()
            .find_device(device)
            .unwrap()
            .2
            .preset
            .is_some()
    });
    let send = |app: &mut App, key: &str, plain: f64| {
        let id = author_parameter(app, device, key);
        let value = author_wire_value(app, device, id, plain);
        app.dispatch(Action::Plugin(PluginAction::SetParam { device, id, value }));
    };
    for (key, value) in [
        ("chip", 1.0),
        ("bits", 4.0),
        ("rate", 16_000.0),
        ("lowpass", 12_000.0),
    ] {
        send(&mut app, key, value);
    }
    // The clean character as the card's dropdown sends it, with what it sets.
    app.dispatch(Action::Plugin(PluginAction::BeginParamGesture {
        device,
        id: author_parameter(&app, device, "chip"),
    }));
    for (key, value) in [
        ("chip", 0.0),
        ("bits", 16.0),
        ("rate", 48_000.0),
        ("lowpass", 20_000.0),
        ("smooth", 1.0),
    ] {
        send(&mut app, key, value);
    }
    app.dispatch(Action::Edit(EditAction::EndGesture));
    super::bundled_synth_ui::capture_document_state(&mut app, device, "the choice in the project");
    assert_authored_plain(&app, device, "bits", 16.0);
    assert_eq!(app.undo_text().as_deref(), Some("Chip ändern"));
    app.dispatch(Action::Edit(EditAction::Undo));
    step_until(&mut app, "the turns before the choice", |app| {
        let bits = author_parameter(app, device, "bits");
        (author_base(app, device, "bits") - author_wire_value(app, device, bits, 4.0)).abs() < 1e-6
    });
    assert_authored_plain(&app, device, "chip", 1.0);
    assert_authored_plain(&app, device, "rate", 16_000.0);
    assert_authored_plain(&app, device, "lowpass", 12_000.0);
}

/// Runs frames until the chip dropdown reads `expected`.
fn chip_reads(h: &mut Harness<'_, App>, expected: &str) {
    let deadline = std::time::Instant::now() + PATIENCE;
    loop {
        h.run_steps(2);
        let value = card(h, Lang::De)
            .get_by_role_and_label(Role::ComboBox, "Chip")
            .value();
        if value.as_deref() == Some(expected) {
            return;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "the chip reads {value:?}, not {expected}"
        );
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

#[test]
fn arrow_keys_change_a_focused_step() {
    let Some((app, device)) = app_with_pixel(Lang::De) else {
        return;
    };
    let mut h = harness(app);
    h.run_steps(5);
    page_to(&mut h, device, 1);
    card(&h, Lang::De).get_by_label("Schritt 1, 15").focus();
    h.run_steps(2);
    h.key_press(egui::Key::ArrowDown);
    h.run_steps(2);
    data(h.state_mut(), device, "the lowered step", |s| {
        s.arrays[0].values[0] == 14
    });
    h.run_steps(5);
    card(&h, Lang::De).get_by_label("Schritt 1, 14");
    // Up again, after the device answered the first edit.
    card(&h, Lang::De).get_by_label("Schritt 1, 14").focus();
    h.run_steps(2);
    h.key_press(egui::Key::ArrowUp);
    h.run_steps(2);
    data(h.state_mut(), device, "the raised step", |s| {
        s.arrays[0].values[0] == 15
    });
}
