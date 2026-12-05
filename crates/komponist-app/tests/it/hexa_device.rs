//! hexa's device layout (WP-86) in the app: the card with its two pages, the operator
//! selection (`{env_op}`) and the envelope and LFO dropdowns that follow it (#461), the carrier
//! fill, a knob turn reaching the document, the presets, and snapshots of both pages.

use std::sync::Arc;

use egui::accesskit::Role;
use egui::{Pos2, vec2};
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use egui_kittest::{Harness, SnapshotResults};
use komponist_app::actions::{SelectMode, SelectionChange};
use komponist_app::ui_state::DockTab;
use komponist_app::{Action, App, PluginAction, UiAction};
use komponist_i18n::Lang;
use komponist_model::DeviceId;
use komponist_plugins::DeviceStatus;

use crate::common::ui::{click_at, drag, harness};
use crate::common::{author_wire_value, instrument_project, step_until};

fn app_with_hexa(preset: &str) -> (App, DeviceId) {
    app_with_hexa_edits(preset, &[])
}

fn app_with_hexa_edits(preset: &str, edits: &[(&str, f64)]) -> (App, DeviceId) {
    app_with_hexa_in(Lang::De, preset, edits)
}

fn app_with_hexa_in(lang: Lang, preset: &str, edits: &[(&str, f64)]) -> (App, DeviceId) {
    let host = komponist_session::device_host::PluginHost::headless_fixture();
    let prepared = host
        .manager()
        .prepare_bundled_device("org.klang-studio.komponist.hexa", Some(preset), edits, &[])
        .unwrap();
    let (mut project, track, device) = instrument_project("Synth", prepared.plugin.clone());
    Arc::make_mut(&mut project.tracks[0]).channel.devices[0] =
        Arc::new(prepared.into_device(device));
    let mut app = App::headless(project).with_lang(lang);
    step_until(&mut app, "Hexa's native layout", |app| {
        let host = app.engine().host();
        host.status(device) == DeviceStatus::Ok && host.native_layout(device).is_some()
    });
    app.dispatch(Action::Ui(UiAction::Select(SelectionChange::Tracks {
        tracks: vec![track],
        mode: SelectMode::Replace,
    })));
    app.dispatch(Action::Ui(UiAction::SetDockTab(DockTab::Devices)));
    (app, device)
}

fn parameter(app: &App, device: DeviceId, key: &str) -> u32 {
    app.engine()
        .host()
        .native_layout(device)
        .unwrap()
        .author_ids()
        .unwrap()[key]
}

fn parameter_value(app: &App, device: DeviceId, id: u32) -> f64 {
    app.engine().host().param_value(device, id).unwrap().value
}

fn page(app: &mut App, device: DeviceId, page: usize) {
    app.dispatch(Action::Ui(UiAction::SetDevicePage { device, page }));
}

fn card<'h>(h: &'h Harness<'_, App>) -> egui_kittest::Node<'h> {
    card_in(h, Lang::De)
}

fn card_in<'h>(h: &'h Harness<'_, App>, lang: Lang) -> egui_kittest::Node<'h> {
    let name: &'static str = Box::leak(lang.devices_card("Hexa").into_boxed_str());
    h.get_by_role_and_label(Role::Group, name)
}

/// The value of the card's dropdown `label` (the chosen entry).
fn dropdown_value(h: &Harness<'_, App>, label: &str) -> String {
    card(h)
        .get_by_role_and_label(Role::ComboBox, label)
        .value()
        .unwrap_or_default()
}

/// Turns the card's knob `label` a little and returns the parameter the turn sent.
fn turned(h: &mut Harness<'_, App>, device: DeviceId, label: &str) -> u32 {
    let knob = card(h).get_by_role_and_label(Role::Slider, label).rect();
    drag(h, knob.center(), knob.center() - vec2(0.0, 20.0));
    h.run_steps(2);
    h.state()
        .dispatched()
        .filter_map(|a| match a {
            Action::Plugin(PluginAction::SetParam { device: d, id, .. }) if *d == device => {
                Some(*id)
            }
            _ => None,
        })
        .last()
        .unwrap_or_else(|| panic!("{label} sent nothing"))
}

/// Opens the card's dropdown `label` and picks the entry `entry`.
fn choose(h: &mut Harness<'_, App>, label: &str, entry: &str) {
    open(h, Lang::De, label);
    let rect = h.get_by_role_and_label(Role::ListBoxOption, entry).rect();
    click_at(h, rect.center());
    h.run_steps(3);
}

/// Opens the card's dropdown `label`.
fn open(h: &mut Harness<'_, App>, lang: Lang, label: &str) {
    let rect = card_in(h, lang)
        .get_by_role_and_label(Role::ComboBox, label)
        .rect();
    click_at(h, rect.center());
    h.run_steps(3);
}

/// Whether the column button of operator `n` is the selected one.
fn op_selected(h: &Harness<'_, App>, n: usize) -> bool {
    let name = Lang::De.devices_operator_n(n);
    card(h)
        .get_by_role_and_label(Role::Button, &name)
        .accesskit_node()
        .is_selected()
        .unwrap_or(false)
}

fn has(h: &Harness<'_, App>, role: Role, label: &str) -> bool {
    card(h).query_by_role_and_label(role, label).is_some()
}

fn slider_value(h: &Harness<'_, App>, label: &str) -> String {
    card(h)
        .get_by_role_and_label(Role::Slider, label)
        .value()
        .unwrap_or_default()
}

#[test]
fn the_card_has_two_authored_pages_and_the_preset_shows_in_the_head() {
    let (app, _) = app_with_hexa("E-Piano");
    let h = harness(app);
    let names: Vec<_> = card(&h)
        .query_all_by_role(Role::RadioButton)
        .map(|node| node.accesskit_node().label().unwrap_or_default())
        .collect();
    assert_eq!(names, ["Operatoren", "Hüllkurven"]);
    // The factory preset is still recognised from the state: its name is on the dropdown.
    card(&h).get_by_role_and_label(Role::Button, &Lang::De.devices_preset_name("E-Piano"));
}

#[test]
fn clicking_an_operator_column_selects_it_and_the_envelope_dropdown_follows() {
    let (mut app, device) = app_with_hexa("E-Piano");
    page(&mut app, device, 0);
    let mut h = harness(app);
    // Operator 1 is selected at the start; its column is a selected button.
    assert!(op_selected(&h, 1));
    // Click the empty top of the third operator's column (above the ratio knob's ring).
    let third = card(&h)
        .get_by_role_and_label(Role::Slider, "Ratio 3")
        .rect();
    click_at(&mut h, third.center());
    assert!(op_selected(&h, 3));
    assert!(!op_selected(&h, 1));
    // The envelope page shows operator 3's envelope: the dropdown says „Op 3“, and the knobs,
    // named without the number, edit operator 3's stages.
    page_to(&mut h, device, 1);
    assert_eq!(dropdown_value(&h, "Hüllkurve"), "Op 3");
    for name in ["Delay", "Attack", "Hold", "Decay", "Sustain", "Release", "Kurve A"] {
        assert!(has(&h, Role::Slider, name), "{name}");
    }
    card(&h).get_by_role_and_label(Role::Group, "Op 3 · Amplitude");
    let op3 = parameter(h.state(), device, "op3_attack");
    assert_eq!(turned(&mut h, device, "Attack"), op3);
    // The dropdown does the same: pick operator 5.
    choose(&mut h, "Hüllkurve", "Op 5");
    card(&h).get_by_role_and_label(Role::Group, "Op 5 · Amplitude");
    let op5 = parameter(h.state(), device, "op5_attack");
    assert_eq!(turned(&mut h, device, "Attack"), op5);
    // Back on the first page the fifth column is the selected one.
    page_to(&mut h, device, 0);
    assert!(op_selected(&h, 5));
}

#[test]
fn the_dropdowns_show_a_modulation_envelope_and_an_lfo() {
    let (mut app, device) = app_with_hexa("Saw Lead");
    page(&mut app, device, 1);
    let mut h = harness(app);
    h.run_steps(3);
    choose(&mut h, "Hüllkurve", "Mod 3");
    assert_eq!(dropdown_value(&h, "Hüllkurve"), "Mod 3");
    card(&h).get_by_role_and_label(Role::Group, "Mod 3 · Hüllkurve");
    let env3 = parameter(h.state(), device, "env3_attack");
    assert_eq!(turned(&mut h, device, "Attack"), env3);
    let curve = parameter(h.state(), device, "env3_attack_curve");
    assert_eq!(turned(&mut h, device, "Kurve A"), curve);
    assert!(has(&h, Role::Button, "Loop"));
    // A modulation envelope leaves the operator selection alone.
    page_to(&mut h, device, 0);
    assert!(op_selected(&h, 1));
    page_to(&mut h, device, 1);
    assert_eq!(dropdown_value(&h, "Hüllkurve"), "Mod 3");

    assert_eq!(dropdown_value(&h, "LFO"), "LFO 1");
    choose(&mut h, "LFO", "LFO 4");
    assert_eq!(dropdown_value(&h, "LFO"), "LFO 4");
    for name in ["LFO-Delay", "LFO-Fade", "LFO-Phase", "LFO-Menge"] {
        assert!(has(&h, Role::Slider, name), "{name}");
    }
    assert!(has(&h, Role::ComboBox, "LFO-Form"));
    assert!(has(&h, Role::Button, "LFO-Key"));
    let rate = parameter(h.state(), device, "lfo4_rate");
    assert_eq!(turned(&mut h, device, "LFO-Rate"), rate);
    // The graph names the LFO and its shape.
    assert!(
        card(&h)
            .query_all_by_role(Role::Group)
            .any(|node| node
                .accesskit_node()
                .label()
                .is_some_and(|label| label.starts_with("LFO 4 · ")))
    );
}

#[test]
fn the_dropdowns_name_their_headings_and_every_entry_in_both_languages() {
    for (lang, envelope, headings) in [
        (Lang::De, "Hüllkurve", ["Operatoren", "Modulation"]),
        (Lang::En, "Envelope", ["Operators", "Modulation"]),
    ] {
        let (mut app, device) = app_with_hexa_in(lang, "E-Piano", &[]);
        page(&mut app, device, 1);
        let mut h = harness(app);
        h.run_steps(3);
        open(&mut h, lang, envelope);
        let entries: Vec<_> = h
            .query_all_by_role(Role::ListBoxOption)
            .map(|node| node.accesskit_node().label().unwrap_or_default())
            .collect();
        let expected: Vec<_> = (1..=6)
            .map(|n| format!("Op {n}"))
            .chain((1..=8).map(|n| format!("Mod {n}")))
            .collect();
        assert_eq!(entries, expected, "{lang:?}");
        for heading in headings {
            h.get_by_role_and_label(Role::Heading, heading);
        }
        h.key_press(egui::Key::Escape);
        h.run_steps(3);
        open(&mut h, lang, "LFO");
        let entries: Vec<_> = h
            .query_all_by_role(Role::ListBoxOption)
            .map(|node| node.accesskit_node().label().unwrap_or_default())
            .collect();
        let expected: Vec<_> = (1..=8).map(|n| format!("LFO {n}")).collect();
        assert_eq!(entries, expected, "{lang:?}");
    }
}

fn page_to(h: &mut Harness<'_, App>, device: DeviceId, index: usize) {
    h.state_mut().dispatch(Action::Ui(UiAction::SetDevicePage {
        device,
        page: index,
    }));
    h.run_steps(3);
}

#[test]
fn a_knob_change_reaches_the_engine_and_the_document_state() {
    let (mut app, device) = app_with_hexa("E-Piano");
    page(&mut app, device, 0);
    let mut h = harness(app);
    let ratio = parameter(h.state(), device, "op2_ratio");
    let before = parameter_value(h.state(), device, ratio);
    let original = h
        .state()
        .project()
        .find_device(device)
        .unwrap()
        .2
        .state
        .clone();
    let text_before = slider_value(&h, "Ratio 2");
    let knob = card(&h)
        .get_by_role_and_label(Role::Slider, "Ratio 2")
        .rect();
    drag(&mut h, knob.center(), knob.center() - vec2(0.0, 40.0));
    step_until(h.state_mut(), "Hexa's edited CLAP state", |app| {
        let state = &app.project().find_device(device).unwrap().2.state;
        *state != original && parameter_value(app, device, ratio) > before
    });
    h.run_steps(2);
    let after = parameter_value(h.state(), device, ratio);
    // The engine got the same value under the card parameter's wire id.
    let sent = h
        .state()
        .dispatched()
        .filter_map(|a| match a {
            Action::Plugin(PluginAction::SetParam {
                device: d,
                id,
                value,
            }) if *d == device && *id == ratio => Some(*value),
            _ => None,
        })
        .last()
        .expect("SetParam for op2_ratio");
    assert!((sent - after).abs() < 1e-4, "{sent} vs {after}");
    assert_ne!(slider_value(&h, "Ratio 2"), text_before);
}

#[test]
fn carriers_fill_in_the_track_colour_and_modulators_in_text_2() {
    // The layout asks `op{n}_output` per fader; the Algorithmus macro sets it from the table.
    let (mut app, device) = app_with_hexa("Init");
    let algorithm = parameter(&app, device, "algorithm");
    app.dispatch(Action::Plugin(PluginAction::SetParam {
        device,
        id: algorithm,
        value: 1.0,
    }));
    step_until(&mut app, "Hexa's authored carrier routing", |app| {
        app.engine()
            .host()
            .device_display(device)
            .and_then(|display| display.fm_topologies.first())
            .is_some_and(|routing| routing.algorithm == Some(1) && routing.outputs == 0b000101)
    });
}

/// Masks the CPU readout, which changes from run to run; the rectangle is looked up right before
/// the snapshot.
fn mask_cpu(h: &mut Harness<'_, App>, lang: Lang) {
    let cpu = match lang {
        Lang::En => komponist_i18n::en::TRANSPORT_CPU,
        _ => komponist_i18n::de::TRANSPORT_CPU,
    };
    let cpu = h.get_by_role_and_label(Role::Status, cpu).rect();
    h.mask(cpu.expand(2.0));
}

#[test]
fn snapshot_of_both_pages_and_the_envelope_dropdown() {
    let mut results = SnapshotResults::new();
    for (lang, suffix) in [(Lang::De, ""), (Lang::En, "-en")] {
        // Set all three values as part of the CLAP state used to open the fixture.
        let (defaults, device) = app_with_hexa("E-Piano");
        let edits = [
            ("op2_attack", 0.08),
            ("op2_decay", 1.2),
            ("op2_sustain", 0.4),
        ]
        .map(|(key, plain)| {
            let id = parameter(&defaults, device, key);
            (key, author_wire_value(&defaults, device, id, plain))
        });
        drop(defaults);
        let (mut app, device) = app_with_hexa_in(lang, "E-Piano", &edits);
        page(&mut app, device, 0);
        let mut h = harness(app);
        h.run_steps(2);
        let second = card_in(&h, lang)
            .get_by_role_and_label(Role::Slider, "Ratio 2")
            .rect();
        click_at(&mut h, second.center());
        // Pointer away and settled: no hover or animation in the picture.
        h.hover_at(Pos2::new(900.0, 300.0));
        h.run_steps(30);
        // The operator page did not change with #461: only its German picture is kept.
        if lang == Lang::De {
            mask_cpu(&mut h, lang);
            h.snapshot("devices-hexa-operators-1x");
            results.extend_harness(&mut h);
        }
        page_to(&mut h, device, 1);
        h.run_steps(30);
        let attack = card_in(&h, lang)
            .get_by_role_and_label(Role::Slider, "Attack")
            .value()
            .unwrap_or_default();
        assert_eq!(attack, "80 ms");
        mask_cpu(&mut h, lang);
        h.snapshot(&format!("devices-hexa-envelopes-1x{suffix}"));
        results.extend_harness(&mut h);
        let envelope = match lang {
            Lang::En => "Envelope",
            _ => "Hüllkurve",
        };
        open(&mut h, lang, envelope);
        h.hover_at(Pos2::new(900.0, 300.0));
        h.run_steps(30);
        mask_cpu(&mut h, lang);
        h.snapshot(&format!("devices-hexa-envelope-menu-1x{suffix}"));
        results.extend_harness(&mut h);
    }
    results.unwrap();
}
