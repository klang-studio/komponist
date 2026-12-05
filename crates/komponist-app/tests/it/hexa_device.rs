//! hexa's device layout (WP-86, #459) in the app: the card with its four pages, the operator
//! selection (`{env_op}`) and the envelope and LFO dropdowns that follow it (#461), the pitch knob
//! that follows the pitch mode, the carrier fill, a knob turn reaching the document, the presets,
//! the effects with their chain positions (#463), and snapshots of every page in both languages.

use std::sync::Arc;

use egui::accesskit::Role;
use egui::{Pos2, vec2};
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use egui_kittest::{Harness, SnapshotResults};
use komponist_app::actions::{SelectMode, SelectionChange};
use komponist_app::ui_state::DockTab;
use komponist_app::{Action, App, EditAction, PluginAction, UiAction};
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
    // `lang.devices_card("Hexa")`, as a `&'static str` for the query's lifetime.
    let name = match lang {
        Lang::De => "Gerät Hexa",
        _ => "Device Hexa",
    };
    debug_assert_eq!(name, lang.devices_card("Hexa"));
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
fn the_card_has_four_authored_pages_and_the_preset_shows_in_the_head() {
    let (app, _) = app_with_hexa("E-Piano");
    let h = harness(app);
    let names: Vec<_> = card(&h)
        .query_all_by_role(Role::RadioButton)
        .map(|node| node.accesskit_node().label().unwrap_or_default())
        .collect();
    assert_eq!(names, ["Operatoren", "Klang", "Hüllkurven", "Effekte"]);
    // The factory preset is still recognised from the state: its name is on the dropdown.
    card(&h).get_by_role_and_label(Role::Button, &Lang::De.devices_preset_name("E-Piano"));
}

#[test]
fn clicking_an_operator_column_selects_it_and_the_other_pages_follow() {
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
    // The sound page edits operator 3.
    page_to(&mut h, device, 1);
    for name in [
        "Ratio 3",
        "Feedback 3",
        "Fold 3",
        "Pan 3",
        "Break 3",
        "Key Rate 3",
    ] {
        assert!(has(&h, Role::Slider, name), "{name}");
    }
    assert!(!has(&h, Role::Slider, "Fold 1"));
    // The envelope page shows operator 3's envelope: the dropdown says „Op 3“, and the knobs,
    // named without the number, edit operator 3's stages.
    page_to(&mut h, device, 2);
    assert_eq!(dropdown_value(&h, "Hüllkurve"), "Op 3");
    for name in [
        "Delay", "Attack", "Hold", "Decay", "Sustain", "Release", "Kurve A",
    ] {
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
    // The sound page follows and its operator switch moves the others: pick operator 4 there.
    page_to(&mut h, device, 1);
    assert!(has(&h, Role::Slider, "Fold 5"));
    let switch = format!("{}: 4", Lang::De.devices_operator());
    let fourth = card(&h)
        .get_by_role_and_label(Role::RadioButton, &switch)
        .rect();
    click_at(&mut h, fourth.center());
    h.run_steps(3);
    assert!(has(&h, Role::Slider, "Fold 4"));
    page_to(&mut h, device, 2);
    assert_eq!(dropdown_value(&h, "Hüllkurve"), "Op 4");
    // Back on the first page the fourth column is the selected one.
    page_to(&mut h, device, 0);
    assert!(op_selected(&h, 4));
}

#[test]
fn the_dropdowns_show_a_modulation_envelope_and_an_lfo() {
    let (mut app, device) = app_with_hexa("Saw Lead");
    page(&mut app, device, 2);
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
    page_to(&mut h, device, 2);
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
    assert!(card(&h).query_all_by_role(Role::Group).any(|node| {
        node.accesskit_node()
            .label()
            .is_some_and(|label| label.starts_with("LFO 4 · "))
    }));
}

#[test]
fn the_dropdowns_name_their_headings_and_every_entry_in_both_languages() {
    for (lang, envelope, headings) in [
        (Lang::De, "Hüllkurve", ["Operatoren", "Modulation"]),
        (Lang::En, "Envelope", ["Operators", "Modulation"]),
    ] {
        let (mut app, device) = app_with_hexa_in(lang, "E-Piano", &[]);
        page(&mut app, device, 2);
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

/// The index of the Effekte page.
const EFFECTS: usize = 3;

/// The text of the position field of effect `name` („Pos. 5“).
fn position(h: &Harness<'_, App>, name: &str) -> String {
    card(h)
        .get_by_role_and_label(Role::SpinButton, name)
        .value()
        .unwrap_or_default()
}

/// Runs frames until `done` holds; panics after a few seconds with `what`.
fn wait_until(h: &mut Harness<'_, App>, what: &str, done: impl Fn(&Harness<'_, App>) -> bool) {
    let start = std::time::Instant::now();
    while !done(h) {
        assert!(
            start.elapsed() < std::time::Duration::from_secs(10),
            "timed out waiting for {what}"
        );
        h.state_mut().step();
        h.run_steps(1);
    }
}

/// #463 with #467: setting an effect's position swaps it with the effect there. The card shows
/// both new positions, and one undo step puts both back.
#[test]
fn a_position_swap_shows_both_effects_moved_and_undoes_in_one_step() {
    let (mut app, device) = app_with_hexa("E-Piano");
    page(&mut app, device, EFFECTS);
    super::bundled_synth_ui::capture_document_state(&mut app, device, "the opened Hexa");
    let baseline = app.undo_text();
    let mut h = harness(app);
    h.run_steps(3);
    let positions = |h: &Harness<'_, App>| (position(h, "Delay"), position(h, "Hall"));
    assert_eq!(positions(&h), ("Pos. 5".into(), "Pos. 6".into()));
    // One step up on the delay's position field: the delay moves to 6, the reverb to 5.
    let field = card(&h)
        .get_by_role_and_label(Role::SpinButton, "Delay")
        .rect();
    h.hover_at(field.center());
    h.run_steps(2);
    h.key_press(egui::Key::ArrowUp);
    wait_until(&mut h, "the swapped positions", |h| {
        positions(h) == ("Pos. 6".into(), "Pos. 5".into())
    });
    super::bundled_synth_ui::capture_document_state(
        h.state_mut(),
        device,
        "the swap in the project",
    );
    let fx5 = parameter(h.state(), device, "fx5_pos");
    let fx6 = parameter(h.state(), device, "fx6_pos");
    let host_positions = |app: &App| {
        let host = app.engine().host();
        (
            host.param_base(device, fx5).unwrap(),
            host.param_base(device, fx6).unwrap(),
        )
    };
    let swapped = host_positions(h.state());
    assert_ne!(swapped.0, swapped.1);
    // The other effects stayed where they were.
    assert_eq!(position(&h, "Distortion"), "Pos. 1");
    assert_eq!(position(&h, "Chorus"), "Pos. 4");
    // One undo step restores both positions.
    h.state_mut().dispatch(Action::Edit(EditAction::Undo));
    wait_until(&mut h, "both positions undone", |h| {
        positions(h) == ("Pos. 5".into(), "Pos. 6".into())
    });
    assert_eq!(host_positions(h.state()), (swapped.1, swapped.0));
    assert_eq!(h.state().undo_text(), baseline);
}

/// Every control of the effects page is in the AccessKit tree under its name: the effect on its
/// position field, the effect's controls under their short names.
#[test]
fn every_control_of_the_effects_page_is_accessible() {
    for lang in [Lang::De, Lang::En] {
        let (mut app, device) = app_with_hexa_in(lang, "E-Piano", &[]);
        page(&mut app, device, EFFECTS);
        let mut h = harness(app);
        h.run_steps(3);
        let count = |role: Role, name: &str| {
            card_in(&h, lang)
                .query_all_by_role_and_label(role, name)
                .count()
        };
        // Each effect's position field, named after the effect, with its position.
        for (n, effect) in [
            lang.label_hexa_distortion(),
            lang.label_hexa_bitcrusher(),
            lang.label_hexa_eq(),
            lang.label_hexa_chorus(),
            lang.label_hexa_delay(),
            lang.label_hexa_reverb(),
        ]
        .into_iter()
        .enumerate()
        {
            let field = card_in(&h, lang).get_by_role_and_label(Role::SpinButton, effect);
            assert_eq!(
                field.value().unwrap_or_default(),
                lang.value_hexa_position(n as u32 + 1),
                "{effect}"
            );
        }
        for name in [
            lang.param_hexa_fx_level(),
            lang.param_hexa_eq_q(),
            lang.param_hexa_eq_low_freq(),
            lang.param_hexa_eq_high_freq(),
        ] {
            assert_eq!(count(Role::SpinButton, name), 1, "{lang:?} {name}");
        }
        for name in [lang.param_type(), lang.param_mode()] {
            assert_eq!(count(Role::ComboBox, name), 1, "{lang:?} {name}");
        }
        for (name, n) in [
            (lang.param_mix(), 5),
            (lang.param_drive(), 1),
            (lang.param_hexa_tone(), 1),
            (lang.param_hexa_bits(), 1),
            (lang.param_rate(), 2),
            (lang.param_hexa_eq_low(), 1),
            (lang.param_hexa_eq_high(), 1),
            (lang.param_hexa_eq_mid(), 1),
            (lang.param_hexa_eq_mid_freq(), 1),
            (lang.param_hexa_depth(), 1),
            (lang.param_hexa_delay(), 1),
            (lang.param_time(), 2),
            (lang.param_feedback(), 1),
            (lang.param_hexa_damping(), 2),
            (lang.param_pre_delay(), 1),
        ] {
            assert_eq!(count(Role::Slider, name), n, "{lang:?} {name}");
        }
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

#[test]
fn the_pitch_knob_follows_the_pitch_mode_and_the_resonance_the_operator_type() {
    let (mut app, device) = app_with_hexa("E-Piano");
    page(&mut app, device, 0);
    let mut h = harness(app);
    let set = |h: &mut Harness<'_, App>, key: &str, plain: f64| {
        let id = parameter(h.state(), device, key);
        let value = author_wire_value(h.state(), device, id, plain);
        h.state_mut()
            .dispatch(Action::Plugin(PluginAction::SetParam { device, id, value }));
        step_until(h.state_mut(), key, |app| {
            (parameter_value(app, device, id) - value).abs() < 1e-6
        });
        h.run_steps(3);
    };
    assert!(has(&h, Role::Slider, "Ratio 2"));
    set(&mut h, "op2_pitch_mode", 1.0);
    assert!(has(&h, Role::Slider, "Halbton 2"));
    assert!(!has(&h, Role::Slider, "Ratio 2"));
    set(&mut h, "op2_pitch_mode", 2.0);
    assert!(has(&h, Role::Slider, "Freq 2"));
    // The voice mode shows its text.
    assert_eq!(
        card(&h)
            .get_by_role_and_label(Role::SpinButton, "Modus")
            .value()
            .unwrap_or_default(),
        "Poly"
    );
    // On the sound page the knob follows the selected operator's mode too.
    let second = card(&h)
        .get_by_role_and_label(Role::Slider, "Freq 2")
        .rect();
    click_at(&mut h, second.center());
    page_to(&mut h, device, 1);
    assert!(has(&h, Role::Slider, "Freq 2"));
    // The resonance is unused for an oscillator and edits the operator's for a filter type.
    let resonance = || card(&h).get_by_role_and_label(Role::Slider, "Resonanz 2");
    assert!(resonance().accesskit_node().is_disabled());
    assert_eq!(
        resonance().value().unwrap_or_default(),
        Lang::De.devices_unused_value()
    );
    set(&mut h, "op2_type", 1.0);
    let resonance = card(&h).get_by_role_and_label(Role::Slider, "Resonanz 2");
    assert!(!resonance.accesskit_node().is_disabled());
}

/// Every control of the operators and sound pages is in the AccessKit tree under its name.
#[test]
fn every_control_of_the_operators_and_sound_pages_is_accessible() {
    for lang in [Lang::De, Lang::En] {
        let (mut app, device) = app_with_hexa_in(lang, "E-Piano", &[]);
        page(&mut app, device, 0);
        let mut h = harness(app);
        let missing = |h: &Harness<'_, App>, expected: &[(Role, String)]| {
            expected
                .iter()
                // The filter graph's handle is a cutoff and resonance slider too.
                .filter(|(role, name)| {
                    card_in(h, lang)
                        .query_all_by_role_and_label(*role, name)
                        .next()
                        .is_none()
                })
                .cloned()
                .collect::<Vec<_>>()
        };
        let mut operators = Vec::new();
        for n in 1..=6 {
            operators.push((Role::Slider, format!("Ratio {n}")));
            operators.push((Role::Slider, format!("Op {n}")));
            operators.push((Role::Button, lang.devices_operator_n(n)));
        }
        for name in [
            lang.param_hexa_algorithm(),
            lang.param_unison(),
            lang.param_mode(),
        ] {
            operators.push((Role::SpinButton, name.to_owned()));
        }
        for name in [
            lang.param_feedback(),
            lang.param_volume(),
            lang.param_tune(),
            lang.param_detune(),
            lang.param_spread(),
            lang.param_glide(),
            lang.param_hexa_balance(),
        ] {
            operators.push((Role::Slider, name.to_owned()));
        }
        assert_eq!(missing(&h, &operators), [], "{lang:?} operators");
        page_to(&mut h, device, 1);
        let mut sound = Vec::new();
        for n in 1..=6 {
            sound.push((
                Role::RadioButton,
                format!("{}: {n}", lang.devices_operator()),
            ));
        }
        for name in [
            "Ratio 1",
            "Feedback 1",
            "Fold 1",
            "Pan 1",
            "Break 1",
            "Key L 1",
            "Key R 1",
            "Key Rate 1",
        ] {
            sound.push((Role::Slider, name.to_owned()));
        }
        sound.push((Role::Slider, format!("{} 1", lang.param_hexa_resonance())));
        let pitch_mode = format!("{} 1", lang.param_hexa_pitch_mode());
        sound.push((Role::RadioGroup, pitch_mode.clone()));
        sound.push((Role::RadioButton, format!("{pitch_mode}: Ratio")));
        for name in [
            lang.param_hexa_wave(),
            lang.param_type(),
            lang.param_hexa_fm_mode(),
        ] {
            sound.push((Role::ComboBox, format!("{name} 1")));
        }
        // The filter's cells name its parameters without „Filter“.
        for name in [
            lang.param_cutoff(),
            lang.param_resonance(),
            lang.param_drive(),
            lang.param_key(),
        ] {
            sound.push((Role::Slider, name.to_owned()));
        }
        sound.push((Role::ComboBox, lang.param_type().to_owned()));
        sound.push((Role::RadioGroup, lang.param_hexa_slope().to_owned()));
        let graph = format!(
            "{} · {} · 12 dB",
            lang.label_hexa_filter(),
            lang.value_off()
        );
        sound.push((Role::Group, graph));
        assert_eq!(missing(&h, &sound), [], "{lang:?} sound");
    }
}

/// Masks the CPU readout, which changes from run to run; the rectangle is looked up right before
/// the snapshot.
fn mask_cpu(h: &mut Harness<'_, App>) {
    // The same text in both languages.
    let cpu = h
        .get_by_role_and_label(Role::Status, Lang::De.transport_cpu())
        .rect();
    h.mask(cpu.expand(2.0));
}

#[test]
fn snapshot_of_every_page_and_the_envelope_dropdown() {
    // One set of results for the whole test, as kittest requires.
    let mut results = SnapshotResults::new();
    for lang in [Lang::De, Lang::En] {
        snapshot_pages(lang, &mut results);
    }
    results.unwrap();
}

/// The four pages and the open envelope dropdown in `lang`, with operator 2 selected, operator 4
/// in semitones and operator 6 in hertz (the pitch knob follows the pitch mode, #459) and the voice
/// filter a 24 dB low-pass.
fn snapshot_pages(lang: Lang, results: &mut SnapshotResults) {
    // Set the values as part of the CLAP state used to open the fixture.
    let (defaults, device) = app_with_hexa("E-Piano");
    let edits = [
        ("op2_attack", 0.08),
        ("op2_decay", 1.2),
        ("op2_sustain", 0.4),
        ("op4_pitch_mode", 1.0),
        ("op4_semitones", 12.0),
        ("op6_pitch_mode", 2.0),
        ("op6_frequency", 440.0),
        ("filter_type", 1.0),
        ("filter_slope", 1.0),
        ("filter_cutoff", 2400.0),
        ("filter_resonance", 0.35),
        // The effects page with a few effects in use (the hexa-parity proposal's mockup).
        ("eq_low", 2.0),
        ("eq_mid", -1.5),
        ("chorus_mix", 0.25),
        ("delay_mode", 1.0),
        ("delay_mix", 0.2),
        ("reverb_mix", 0.3),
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
    let suffix = match lang {
        Lang::De => "",
        _ => "-en",
    };
    let second = card_in(&h, lang)
        .get_by_role_and_label(Role::Slider, "Ratio 2")
        .rect();
    click_at(&mut h, second.center());
    let mut shoot = |h: &mut Harness<'_, App>, name: &str| {
        // Pointer away and settled: no hover or animation in the picture.
        h.hover_at(Pos2::new(900.0, 300.0));
        h.run_steps(30);
        mask_cpu(h);
        h.snapshot(format!("devices-hexa-{name}{suffix}-1x"));
        results.extend_harness(h);
    };
    shoot(&mut h, "operators");
    page_to(&mut h, device, 1);
    shoot(&mut h, "sound");
    page_to(&mut h, device, 2);
    assert_eq!(
        card_in(&h, lang)
            .get_by_role_and_label(Role::Slider, "Attack")
            .value()
            .unwrap_or_default(),
        "80 ms"
    );
    shoot(&mut h, "envelopes");
    let envelope = match lang {
        Lang::De => "Hüllkurve",
        _ => "Envelope",
    };
    open(&mut h, lang, envelope);
    shoot(&mut h, "envelope-menu");
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    page_to(&mut h, device, EFFECTS);
    shoot(&mut h, "effects");
}
