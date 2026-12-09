//! hexa's device layout (WP-86, #459) in the app: the card with its five pages, the operator
//! selection (`{env_op}`) and the envelope and LFO dropdowns that follow it (#461), the pitch knob
//! that follows the pitch mode, the carrier fill, a knob turn reaching the document, the presets,
//! the modulation matrix with its grouped menus (#462), the effects with their chain positions
//! (#463), and snapshots of every page in both languages.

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

use crate::common::ui::{click_at, drag, harness, press_and_move, release};
use crate::common::{author_wire_value, instrument_project, set_authored_param, step_until};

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
fn the_card_has_five_authored_pages_and_the_preset_shows_in_the_head() {
    let (app, _) = app_with_hexa("E-Piano");
    let h = harness(app);
    let names: Vec<_> = card(&h)
        .query_all_by_role(Role::RadioButton)
        .map(|node| node.accesskit_node().label().unwrap_or_default())
        .collect();
    assert_eq!(
        names,
        ["Operatoren", "Klang", "Hüllkurven", "Matrix", "Effekte"]
    );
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
    // The graph names the LFO. The dropdown above reports its shape.
    card(&h).get_by_role_and_label(Role::Group, "LFO 4");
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

/// The index of the Matrix page.
const MATRIX: usize = 3;

/// The index of the Effekte page.
const EFFECTS: usize = 4;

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

#[test]
fn analyse_exposes_a_toggle_in_both_languages() {
    use egui::accesskit::Toggled;

    for (lang, name) in [(Lang::De, "Filter Analyse"), (Lang::En, "Filter Analysis")] {
        let (mut app, device) = app_with_hexa_in(lang, "E-Piano", &[("filter_analyse", 0.0)]);
        page(&mut app, device, 1);
        let mut h = harness(app);
        h.run_steps(3);

        for (toggled, next_value) in [(Toggled::False, 1.0), (Toggled::True, 0.0)] {
            let button = card_in(&h, lang).get_by_role_and_label(Role::Button, name);
            assert_eq!(button.accesskit_node().toggled(), Some(toggled), "{lang:?}");
            assert_eq!(button.accesskit_node().is_selected(), None, "{lang:?}");
            button.click_accesskit();
            h.run_steps(3);
            wait_for_value(&mut h, device, "filter_analyse", next_value);
        }

        let button = card_in(&h, lang).get_by_role_and_label(Role::Button, name);
        assert_eq!(
            button.accesskit_node().toggled(),
            Some(Toggled::False),
            "{lang:?}"
        );
    }
}

/// How many samples of the voice filters' output Hexa has copied into the host's tap so far.
fn filter_tapped(app: &App, device: DeviceId) -> u64 {
    app.engine()
        .host()
        .signal_tap(device, "filter")
        .expect("Hexa's spectrum tap")
        .samples()
        .written()
}

/// The filter graph's live spectrum (#472), as the EQ's: the tap runs while the Sound page is on
/// screen and „Analyse“ is on, and the graph shows the spectrum of the voice filters' output.
#[test]
fn the_sound_page_taps_the_voice_filters_only_while_it_is_shown_and_analyse_is_on() {
    use komponist_engine::Command;
    const SECOND: usize = 48_000;
    let (mut app, device) = app_with_hexa_edits("E-Piano", &[]);
    let track = app.project().tracks[0].id;
    page(&mut app, device, 1);
    app.engine_mut().hold_engine().expect("engine held");
    let mut h = harness(app);
    h.run_steps(2);
    let play = |h: &mut Harness<'_, App>, frames: usize| {
        for _ in 0..frames.div_ceil(4800) {
            assert!(h.state_mut().engine_mut().run_held(4800, &[], 0));
            h.run_steps(2);
        }
    };
    // Shown, a note: the view renews the lease, the audio thread copies.
    h.state_mut().engine_mut().send(Command::LiveNote {
        track,
        key: 60,
        velocity: 110,
    });
    play(&mut h, SECOND / 2);
    let shown = filter_tapped(h.state(), device);
    assert!(shown > 0, "the voice filters are tapped");
    let mut latest = [0.0; 256];
    let tap = h
        .state()
        .engine()
        .host()
        .signal_tap(device, "filter")
        .unwrap();
    assert!(tap.samples().read_latest(&mut latest).is_some());
    assert!(
        latest.iter().any(|x| x.abs() > 1e-4),
        "the note is in the tap"
    );

    // „Analyse“ off: the tap stops.
    set_authored_param(h.state_mut(), device, "filter_analyse", 0.0);
    h.run_steps(2);
    play(&mut h, 4800);
    let off = filter_tapped(h.state(), device);
    play(&mut h, SECOND / 2);
    assert_eq!(
        filter_tapped(h.state(), device),
        off,
        "analyse off stops the tap"
    );

    // On again, then another page: the lease runs out within half a second of audio.
    set_authored_param(h.state_mut(), device, "filter_analyse", 1.0);
    h.run_steps(2);
    play(&mut h, 4800);
    assert!(filter_tapped(h.state(), device) > off, "analyse on again");
    page_to(&mut h, device, 0);
    play(&mut h, SECOND);
    let hidden = filter_tapped(h.state(), device);
    play(&mut h, SECOND / 2);
    assert_eq!(
        filter_tapped(h.state(), device),
        hidden,
        "the operators page costs nothing"
    );
    h.state_mut().engine_mut().send(Command::LiveNote {
        track,
        key: 60,
        velocity: 0,
    });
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
        sound.push((Role::Group, lang.label_hexa_filter().to_owned()));
        assert_eq!(missing(&h, &sound), [], "{lang:?} sound");
    }
}

/// The entry of Hexa's value table `table` whose German text is `label`.
fn table_entry(app: &App, device: DeviceId, table: &str, label: &str) -> f64 {
    let layout = app.engine().host().native_layout(device).unwrap();
    let table = layout.value_table(table).unwrap();
    table
        .entries
        .iter()
        .position(|entry| layout.label(&entry.labels, "de") == Some(label))
        .unwrap_or_else(|| panic!("no entry {label}")) as f64
}

/// The routes of the proposal's matrix mockup (`4-matrix`): six filled rows over E-Piano's own,
/// as wire values of their parameters.
fn mockup_routes(app: &App, device: DeviceId) -> Vec<(&'static str, f64)> {
    // Sources: none, 8 LFOs, 8 envelopes, velocity, key, aftertouch, mod wheel, pitch bend.
    let (lfo1, env1, velocity, key, aftertouch, wheel, bend) =
        (1.0, 9.0, 17.0, 18.0, 19.0, 20.0, 21.0);
    let target = |label| table_entry(app, device, "targets", label);
    let (tune, op2, op4, cutoff) = (
        target("Tune"),
        target("Op 2 · Level"),
        target("Op 4 · Level"),
        target("Filter · Cutoff"),
    );
    let routes: [(&'static str, f64); 24] = [
        ("mod1_dst", tune),
        ("mod1_src", bend),
        ("mod1_via", 0.0),
        ("mod1_amt", 2.0 / 48.0),
        ("mod2_dst", tune),
        ("mod2_src", lfo1),
        ("mod2_via", wheel),
        ("mod2_amt", 0.5 / 48.0),
        ("mod3_dst", op2),
        ("mod3_src", velocity),
        ("mod3_via", 0.0),
        ("mod3_amt", 0.45),
        ("mod4_dst", op2),
        ("mod4_src", env1),
        ("mod4_via", 0.0),
        ("mod4_amt", 0.3),
        ("mod5_dst", op4),
        ("mod5_src", key),
        ("mod5_via", 0.0),
        ("mod5_amt", -0.25),
        ("mod6_dst", cutoff),
        ("mod6_src", aftertouch),
        ("mod6_via", 0.0),
        ("mod6_amt", 0.25),
    ];
    routes
        .into_iter()
        .map(|(key, plain)| {
            let id = parameter(app, device, key);
            (key, author_wire_value(app, device, id, plain))
        })
        .collect()
}

/// Hexa with the mockup's routes on the matrix page, in `lang`.
fn app_with_matrix(lang: Lang) -> (App, DeviceId) {
    let (defaults, device) = app_with_hexa("E-Piano");
    let edits = mockup_routes(&defaults, device);
    drop(defaults);
    let (mut app, device) = app_with_hexa_in(lang, "E-Piano", &edits);
    page(&mut app, device, MATRIX);
    (app, device)
}

/// The labels of the card's rows of the modulation matrix (AccessKit groups „Route …“).
fn route_rows(h: &Harness<'_, App>, lang: Lang) -> Vec<String> {
    card_in(h, lang)
        .query_all_by_role(Role::Group)
        .filter_map(|node| node.accesskit_node().label())
        .filter(|label| label.starts_with("Route "))
        .collect()
}

/// The parameters the last pass sent, in order.
fn sent(h: &Harness<'_, App>, device: DeviceId) -> Vec<(u32, f64)> {
    h.state()
        .dispatched()
        .filter_map(|a| match a {
            Action::Plugin(PluginAction::SetParam {
                device: d,
                id,
                value,
            }) if *d == device => Some((*id, *value)),
            _ => None,
        })
        .collect()
}

#[test]
fn the_matrix_names_every_route_in_both_languages() {
    for (lang, expected) in [
        (
            Lang::De,
            [
                "Route 1: Pitchbend → Tune, +2.00 st",
                "Route 2: LFO 1 über Modrad → Tune, +0.50 st",
                "Route 3: Velocity → Op 2 · Level, +45 %",
                "Route 4: Hüllkurve 1 → Op 2 · Level, +30 %",
                "Route 5: Keytrack → Op 4 · Level, \u{2212}25 %",
                "Route 6: Aftertouch → Filter · Cutoff, +24.0 st",
                "Route 7: leer",
                "Route 8: leer",
            ],
        ),
        (
            Lang::En,
            [
                "Route 1: Pitch Bend → Tune, +2.00 st",
                "Route 2: LFO 1 via Mod Wheel → Tune, +0.50 st",
                "Route 3: Velocity → Op 2 · Level, +45%",
                "Route 4: Envelope 1 → Op 2 · Level, +30%",
                "Route 5: Keytrack → Op 4 · Level, \u{2212}25%",
                "Route 6: Aftertouch → Filter · Cutoff, +24.0 st",
                "Route 7: empty",
                "Route 8: empty",
            ],
        ),
    ] {
        let (app, _) = app_with_matrix(lang);
        let mut h = harness(app);
        h.run_steps(3);
        assert_eq!(route_rows(&h, lang), expected, "{lang:?}");
        // The other pages of rows.
        let rows = format!("{}: 9–16", lang.devices_param_list_pages());
        let switch = card_in(&h, lang)
            .get_by_role_and_label(Role::RadioButton, &rows)
            .rect();
        click_at(&mut h, switch.center());
        h.run_steps(3);
        let empty = route_rows(&h, lang);
        assert_eq!(empty.len(), 8, "{lang:?}");
        assert!(empty[0].starts_with("Route 9: "), "{empty:?}");
    }
}

#[test]
fn every_source_and_target_is_in_the_menus_and_the_keys_reach_them() {
    use komponist_ui::widgets::tree_menu::{Row, TreeGroup, TreeItem, menu_rows};
    let (app, device) = app_with_matrix(Lang::De);
    let mut h = harness(app);
    h.run_steps(3);
    // Every entry of both tables lies in some menu.
    let layout = h.state().engine().host().native_layout(device).unwrap();
    for key in ["sources", "targets"] {
        let table = layout.value_table(key).unwrap();
        let items: Vec<TreeItem<'_>> = table
            .entries
            .iter()
            .map(|entry| TreeItem {
                label: "",
                group: entry.group.map(usize::from),
            })
            .collect();
        let groups: Vec<TreeGroup<'_>> = table
            .groups
            .iter()
            .map(|group| TreeGroup {
                label: "",
                parent: group.parent.map(usize::from),
            })
            .collect();
        let mut reached = Vec::new();
        let mut open = vec![None];
        while let Some(container) = open.pop() {
            for row in menu_rows(&items, &groups, container) {
                match row {
                    Row::Item(i) => reached.push(i),
                    Row::Group(g) => open.push(Some(g)),
                }
            }
        }
        reached.sort_unstable();
        assert_eq!(reached, (0..items.len()).collect::<Vec<_>>(), "{key}");
    }

    // The keys: focus route 1's target (Tune), open it, go down to Op 2, into its menu, down to
    // its envelope stages, into them and take the attack.
    let field = "Route 1 · Ziel";
    card(&h)
        .get_by_role_and_label(Role::ComboBox, field)
        .focus();
    h.run_steps(2);
    let press = |h: &mut Harness<'_, App>, key| {
        h.key_press(key);
        h.run_steps(2);
    };
    press(&mut h, egui::Key::Enter);
    h.get_by_role_and_label(Role::Menu, field);
    let top: Vec<String> = h
        .get_by_role_and_label(Role::Menu, field)
        .query_all_by_role(Role::MenuItem)
        .filter_map(|node| node.accesskit_node().label())
        .collect();
    assert_eq!(
        top,
        [
            "Global",
            "Op 1",
            "Op 2",
            "Op 3",
            "Op 4",
            "Op 5",
            "Op 6",
            "Filter",
            "LFO 1–8",
            "Hüllkurve 1–8"
        ]
    );
    // „Global“ is highlighted (it holds Tune): two down to Op 2.
    press(&mut h, egui::Key::ArrowDown);
    press(&mut h, egui::Key::ArrowDown);
    press(&mut h, egui::Key::ArrowRight);
    let op2: Vec<String> = h
        .get_by_role_and_label(Role::Menu, "Op 2")
        .query_all_by_role(Role::MenuItemRadio)
        .chain(
            h.get_by_role_and_label(Role::Menu, "Op 2")
                .query_all_by_role(Role::MenuItem),
        )
        .filter_map(|node| node.accesskit_node().label())
        .collect();
    assert!(op2.contains(&"Level".to_owned()), "{op2:?}");
    assert!(op2.contains(&"Hüllkurve".to_owned()), "{op2:?}");
    // The highlight starts on the first row; walk down to the stage group's row.
    for _ in 0..op2_row(&h, "Hüllkurve") {
        press(&mut h, egui::Key::ArrowDown);
    }
    press(&mut h, egui::Key::ArrowRight);
    h.get_by_role_and_label(Role::Menu, "Hüllkurve");
    // ← closes the stages again, Enter opens them and keeps the list open (egui also counts
    // Enter as a click on the focused field).
    press(&mut h, egui::Key::ArrowLeft);
    assert!(h.query_by_role_and_label(Role::Menu, "Hüllkurve").is_none());
    press(&mut h, egui::Key::Enter);
    h.get_by_role_and_label(Role::Menu, field);
    h.get_by_role_and_label(Role::Menu, "Hüllkurve");
    let dst = parameter(h.state(), device, "mod1_dst");
    // The first stage is highlighted: take it.
    let first_stage = h
        .get_by_role_and_label(Role::Menu, "Hüllkurve")
        .query_all_by_role(Role::MenuItemRadio)
        .next()
        .and_then(|node| node.accesskit_node().label())
        .unwrap();
    press(&mut h, egui::Key::Enter);
    assert!(
        sent(&h, device).iter().any(|&(id, _)| id == dst),
        "no change of mod1_dst"
    );
    let expected = format!("Op 2 · {first_stage}");
    step_until(h.state_mut(), "route 1 on an envelope stage", |app| {
        let id = parameter(app, device, "mod1_dst");
        app.engine().host().param_value(device, id).unwrap().value
            == author_wire_value(
                app,
                device,
                id,
                table_entry(app, device, "targets", &expected),
            )
    });
    h.run_steps(3);
    assert_eq!(dropdown_value(&h, field), expected);
    assert!(h.query_by_role_and_label(Role::Menu, field).is_none());
}

/// The row of `label` in the open menu „Op 2“, counted from its first row.
fn op2_row(h: &Harness<'_, App>, label: &str) -> usize {
    let menu = h.get_by_role_and_label(Role::Menu, "Op 2");
    let mut rows: Vec<(f32, String)> = menu
        .query_all_by_role(Role::MenuItemRadio)
        .chain(menu.query_all_by_role(Role::MenuItem))
        .filter_map(|node| Some((node.rect().top(), node.accesskit_node().label()?)))
        .collect();
    rows.sort_by(|a, b| a.0.total_cmp(&b.0));
    rows.iter().position(|(_, l)| l == label).unwrap()
}

#[test]
fn a_source_fills_an_empty_route_and_none_empties_it_in_one_step() {
    let (app, device) = app_with_matrix(Lang::De);
    let mut h = harness(app);
    h.run_steps(3);
    // Route 7 is empty: its source field reads „—“ and picking Velocity fills it.
    let field = "Route 7 · Quelle";
    assert_eq!(dropdown_value(&h, field), "—");
    let rect = card(&h).get_by_role_and_label(Role::ComboBox, field).rect();
    click_at(&mut h, rect.center());
    h.run_steps(3);
    let velocity = h
        .get_by_role_and_label(Role::Menu, field)
        .get_by_role_and_label(Role::MenuItemRadio, "Velocity")
        .rect();
    click_at(&mut h, velocity.center());
    h.run_steps(2);
    let src = parameter(h.state(), device, "mod7_src");
    assert!(sent(&h, device).iter().any(|&(id, _)| id == src));
    step_until(h.state_mut(), "route 7 filled", |app| {
        app.engine().host().param_value(device, src).unwrap().value > 0.0
    });
    h.run_steps(3);
    assert!(route_rows(&h, Lang::De)[6].starts_with("Route 7: Velocity → "));

    // „— (keine)“ on route 3 resets source, via, target and depth in one gesture.
    let field = "Route 3 · Quelle";
    let rect = card(&h).get_by_role_and_label(Role::ComboBox, field).rect();
    click_at(&mut h, rect.center());
    h.run_steps(3);
    let none = h
        .get_by_role_and_label(Role::Menu, field)
        .get_by_role_and_label(Role::MenuItemRadio, "— (keine)")
        .rect();
    click_at(&mut h, none.center());
    h.run_steps(1);
    let actions: Vec<&Action> = h.state().dispatched().collect();
    let begin = actions
        .iter()
        .position(|a| matches!(a, Action::Plugin(PluginAction::BeginParamGesture { .. })))
        .expect("a gesture");
    let end = actions
        .iter()
        .position(|a| {
            matches!(
                a,
                Action::Edit(komponist_app::actions::EditAction::EndGesture)
            )
        })
        .expect("its end");
    let ids: Vec<u32> = actions[begin..end]
        .iter()
        .filter_map(|a| match a {
            Action::Plugin(PluginAction::SetParam { id, .. }) => Some(*id),
            _ => None,
        })
        .collect();
    for key in ["mod3_src", "mod3_dst", "mod3_amt"] {
        let id = parameter(h.state(), device, key);
        assert!(ids.contains(&id), "{key} not reset");
    }
    let src = parameter(h.state(), device, "mod3_src");
    step_until(h.state_mut(), "route 3 emptied", |app| {
        app.engine().host().param_value(device, src).unwrap().value == 0.0
    });
    h.run_steps(3);
    assert_eq!(route_rows(&h, Lang::De)[2], "Route 3: leer");
}

/// Masks the CPU readout, which changes from run to run; the rectangle is looked up right before
/// the snapshot.
/// E-Piano on the matrix page in `lang`: the routing grid shows algorithm 5 (2 → 1, 4 → 3, 6 → 5
/// at full depth, carriers 1, 3 and 5, feedback 20 % on operator 6).
fn app_with_routing(lang: Lang) -> (Harness<'static, App>, DeviceId) {
    let (mut app, device) = app_with_hexa_in(lang, "E-Piano", &[]);
    page(&mut app, device, MATRIX);
    let mut h = harness(app);
    h.run_steps(3);
    (h, device)
}

/// Whether the node is on: a checked check box or a selected radio button.
fn is_on(node: &egui_kittest::Node<'_>) -> bool {
    let node = node.accesskit_node();
    node.toggled() == Some(egui::accesskit::Toggled::True) || node.is_selected() == Some(true)
}

/// Whether the routing grid's row `name` („Op 3“) is the selected one.
fn row_selected(h: &Harness<'_, App>, lang: Lang, name: &str) -> bool {
    is_on(&card_in(h, lang).get_by_role_and_label(Role::RadioButton, name))
}

/// The label of the node with the keyboard focus.
fn focused(h: &Harness<'_, App>) -> String {
    card(h)
        .query_all_by_role(Role::Slider)
        .chain(card(h).query_all_by_role(Role::CheckBox))
        .find(|node| node.is_focused())
        .and_then(|node| node.accesskit_node().label())
        .unwrap_or_default()
}

/// The last value parameter `key` was sent.
fn last_sent(h: &Harness<'_, App>, device: DeviceId, key: &str) -> Option<f64> {
    let id = parameter(h.state(), device, key);
    sent(h, device)
        .into_iter()
        .filter(|&(sent, _)| sent == id)
        .map(|(_, value)| value)
        .next_back()
}

/// Waits until parameter `key` has the plain value `plain`.
fn wait_for_value(h: &mut Harness<'_, App>, device: DeviceId, key: &str, plain: f64) {
    step_until(h.state_mut(), key, |app| {
        let id = parameter(app, device, key);
        (parameter_value(app, device, id) - author_wire_value(app, device, id, plain)).abs() < 1e-6
    });
    h.run_steps(3);
}

#[test]
fn the_routing_grid_names_every_cell_in_both_languages() {
    for (lang, route, feedback, empty, audible, silent) in [
        (
            Lang::De,
            "Op 2 → Op 1, 100 %",
            "Feedback Op 6, 20 %",
            "Op 1 → Op 2, 0 %",
            "Op 1 hörbar",
            "Op 2 hörbar",
        ),
        (
            Lang::En,
            "Op 2 → Op 1, 100%",
            "Feedback Op 6, 20%",
            "Op 1 → Op 2, 0%",
            "Op 1 audible",
            "Op 2 audible",
        ),
    ] {
        let (h, _) = app_with_routing(lang);
        let card = card_in(&h, lang);
        card.get_by_role_and_label(Role::Slider, route);
        card.get_by_role_and_label(Role::Slider, feedback);
        card.get_by_role_and_label(Role::Slider, empty);
        assert!(is_on(&card.get_by_role_and_label(Role::CheckBox, audible)));
        assert!(!is_on(&card.get_by_role_and_label(Role::CheckBox, silent)));
        // 30 routes, 6 feedbacks and 6 outputs: a node per cell.
        let labels: Vec<String> = card
            .query_all_by_role(Role::Slider)
            .chain(card.query_all_by_role(Role::CheckBox))
            .filter_map(|node| node.accesskit_node().label())
            .collect();
        let count = |f: &dyn Fn(&str) -> bool| labels.iter().filter(|l| f(l)).count();
        assert_eq!(count(&|l| l.starts_with("Op ") && l.contains(" → Op ")), 30);
        assert_eq!(count(&|l| l.starts_with("Feedback Op ")), 6);
        let output = if lang == Lang::De {
            " hörbar"
        } else {
            " audible"
        };
        assert_eq!(count(&|l| l.ends_with(output)), 6);
        // The row names select the operator; operator 1 is selected at the start.
        assert!(row_selected(&h, lang, "Op 1"));
        assert!(!row_selected(&h, lang, "Op 6"));
    }
}

#[test]
fn a_drag_raises_a_route_and_a_click_takes_it_out_and_back() {
    let (mut h, device) = app_with_routing(Lang::De);
    // Drag operator 1's empty route to operator 2 up.
    let rect = card(&h)
        .get_by_role_and_label(Role::Slider, "Op 1 → Op 2, 0 %")
        .rect();
    drag(&mut h, rect.center(), rect.center() - vec2(0.0, 40.0));
    h.run_steps(2);
    let raised = last_sent(&h, device, "op1_to2").expect("the drag sent op1_to2");
    let id = parameter(h.state(), device, "op1_to2");
    assert!(
        raised > author_wire_value(h.state(), device, id, 0.1),
        "{raised}"
    );
    // A click takes the full route 2 → 1 out …
    let route = card(&h)
        .get_by_role_and_label(Role::Slider, "Op 2 → Op 1, 100 %")
        .rect();
    click_at(&mut h, route.center());
    wait_for_value(&mut h, device, "op2_to1", 0.0);
    card(&h).get_by_role_and_label(Role::Slider, "Op 2 → Op 1, 0 %");
    // … and the routing matches no algorithm any more: „Frei“.
    wait_for_value(&mut h, device, "algorithm", 0.0);
    // A second click brings the last depth back.
    click_at(&mut h, route.center());
    wait_for_value(&mut h, device, "op2_to1", 1.0);
    // A route dragged down to 0 comes back at the depth the drag started at.
    let route = card(&h)
        .get_by_role_and_label(Role::Slider, "Op 4 → Op 3, 100 %")
        .rect();
    drag(&mut h, route.center(), route.center() + vec2(0.0, 240.0));
    wait_for_value(&mut h, device, "op4_to3", 0.0);
    click_at(&mut h, route.center());
    wait_for_value(&mut h, device, "op4_to3", 1.0);
    // A click switches operator 2 on.
    let output = card(&h)
        .get_by_role_and_label(Role::CheckBox, "Op 2 hörbar")
        .rect();
    click_at(&mut h, output.center());
    wait_for_value(&mut h, device, "op2_output", 1.0);
    assert!(is_on(
        &card(&h).get_by_role_and_label(Role::CheckBox, "Op 2 hörbar")
    ));
}

#[test]
fn the_arrows_walk_the_grid_plus_and_minus_step_and_a_row_selects_its_operator() {
    let (mut h, device) = app_with_routing(Lang::De);
    let press = |h: &mut Harness<'_, App>, key| {
        h.key_press(key);
        h.run_steps(2);
    };
    card(&h)
        .get_by_role_and_label(Role::Slider, "Op 2 → Op 1, 100 %")
        .focus();
    h.run_steps(2);
    assert_eq!(focused(&h), "Op 2 → Op 1, 100 %");
    // A cell taking the focus selects its row.
    assert!(row_selected(&h, Lang::De, "Op 2"));
    assert!(!row_selected(&h, Lang::De, "Op 1"));
    press(&mut h, egui::Key::ArrowRight);
    assert_eq!(focused(&h), "Feedback Op 2, 0 %");
    press(&mut h, egui::Key::ArrowDown);
    assert_eq!(focused(&h), "Op 3 → Op 2, 0 %");
    assert!(row_selected(&h, Lang::De, "Op 3"));
    // The arrows stop at the edge.
    for _ in 0..6 {
        press(&mut h, egui::Key::ArrowLeft);
    }
    assert_eq!(focused(&h), "Op 3 → Op 1, 0 %");
    press(&mut h, egui::Key::ArrowRight);
    // + raises the focused route by 1 %, − lowers it again.
    press(&mut h, egui::Key::Plus);
    wait_for_value(&mut h, device, "op3_to2", 0.01);
    assert_eq!(focused(&h), "Op 3 → Op 2, 1 %");
    press(&mut h, egui::Key::Minus);
    wait_for_value(&mut h, device, "op3_to2", 0.0);
    // The row is the operator selection: the envelope page shows operator 3, the first page has
    // its column selected.
    page_to(&mut h, device, 2);
    assert_eq!(dropdown_value(&h, "Hüllkurve"), "Op 3");
    page_to(&mut h, device, 0);
    assert!(op_selected(&h, 3));
    // A click on a row name selects it, and the other pages follow.
    page_to(&mut h, device, MATRIX);
    let row = card(&h)
        .get_by_role_and_label(Role::RadioButton, "Op 5")
        .rect();
    click_at(&mut h, row.center());
    h.run_steps(2);
    assert!(row_selected(&h, Lang::De, "Op 5"));
    page_to(&mut h, device, 0);
    assert!(op_selected(&h, 5));
    // And the operator columns select the row.
    let third = card(&h)
        .get_by_role_and_label(Role::Slider, "Ratio 3")
        .rect();
    click_at(&mut h, third.center());
    page_to(&mut h, device, MATRIX);
    assert!(row_selected(&h, Lang::De, "Op 3"));
    // The selected row selects its operator again after the envelope page moved on to a
    // modulation envelope.
    page_to(&mut h, device, 2);
    choose(&mut h, "Hüllkurve", "Mod 3");
    page_to(&mut h, device, MATRIX);
    assert!(row_selected(&h, Lang::De, "Op 3"));
    let row = card(&h)
        .get_by_role_and_label(Role::RadioButton, "Op 3")
        .rect();
    click_at(&mut h, row.center());
    h.run_steps(2);
    page_to(&mut h, device, 2);
    assert_eq!(dropdown_value(&h, "Hüllkurve"), "Op 3");
}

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

/// The five pages, the open envelope dropdown and the matrix's target menu in `lang`, with
/// operator 2 selected, operator 4 in semitones and operator 6 in hertz (the pitch knob follows the
/// pitch mode, #459) and the voice filter a 24 dB low-pass.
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
    // The controls show the type and slope while the graph keeps its title and description.
    // The Off setting draws a dimmed flat line.
    for (name, kind, slope) in [
        ("sound-filter-off", 0.0, 1.0),
        ("sound-filter-lp12", 1.0, 0.0),
        ("sound-filter-bp", 2.0, 0.0),
        ("sound-filter-hp", 3.0, 1.0),
        ("sound-filter-notch", 4.0, 0.0),
    ] {
        set_authored_param(h.state_mut(), device, "filter_type", kind);
        set_authored_param(h.state_mut(), device, "filter_slope", slope);
        h.run_steps(2);
        let kinds = [
            lang.value_off(),
            lang.choice_hexa_low_pass(),
            lang.choice_hexa_band_pass(),
            lang.choice_hexa_high_pass(),
            lang.choice_hexa_notch(),
        ];
        let card = card_in(&h, lang);
        let graph = card.get_by_role_and_label(Role::Group, lang.label_hexa_filter());
        assert_eq!(
            graph.accesskit_node().description().as_deref(),
            Some(lang.label_hexa_filter_description())
        );
        let filter_type = card.get_by_role_and_label(Role::ComboBox, lang.param_type());
        assert_eq!(filter_type.value().as_deref(), Some(kinds[kind as usize]));
        let slope = format!(
            "{}: {}",
            lang.param_hexa_slope(),
            ["12 dB", "24 dB"][slope as usize]
        );
        let slope = card.get_by_role_and_label(Role::RadioButton, &slope);
        assert_eq!(slope.accesskit_node().is_selected(), Some(true));
        shoot(&mut h, name);
    }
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
    drop(h);

    // The matrix with the mockup's routes, and route 3's target menu open on „Op 2“.
    let (app, _) = app_with_matrix(lang);
    let mut h = harness(app);
    h.run_steps(2);
    shoot(&mut h, "matrix");
    let target = format!("Route 3 · {}", lang.param_hexa_target());
    let rect = card_in(&h, lang)
        .get_by_role_and_label(Role::ComboBox, &target)
        .rect();
    click_at(&mut h, rect.center());
    h.run_steps(2);
    // The list opens on the group of the current target; → opens it.
    h.key_press(egui::Key::ArrowRight);
    h.run_steps(2);
    h.get_by_role_and_label(Role::Menu, "Op 2");
    let mut shoot_open = |h: &mut Harness<'_, App>, name: &str| {
        h.run_steps(30);
        mask_cpu(h);
        h.snapshot(format!("devices-hexa-{name}{suffix}-1x"));
        results.extend_harness(h);
    };
    shoot_open(&mut h, "matrix-target-menu");
}

#[test]
fn turning_the_rows_page_closes_a_list_left_open() {
    let (app, _) = app_with_matrix(Lang::De);
    let mut h = harness(app);
    h.run_steps(3);
    let field = "Route 1 · Ziel";
    let at = card(&h).get_by_role_and_label(Role::ComboBox, field).rect();
    click_at(&mut h, at.center());
    h.run_steps(3);
    h.get_by_role_and_label(Role::Menu, field);
    // The wheel over the switch turns to rows 9–16 without a click that would close the list.
    let rows = format!("{}: 9–16", Lang::De.devices_param_list_pages());
    let switch = card(&h)
        .get_by_role_and_label(Role::RadioButton, &rows)
        .rect();
    h.hover_at(switch.center());
    h.step();
    h.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Line,
        delta: egui::vec2(0.0, -1.0),
        modifiers: egui::Modifiers::NONE,
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
    });
    h.run_steps(3);
    let shown = route_rows(&h, Lang::De);
    assert!(shown[0].starts_with("Route 9: "), "{shown:?}");
    assert!(h.query_by_role_and_label(Role::Menu, field).is_none());
    assert_eq!(komponist_ui::widgets::floating::current(&h.ctx), None);
}

#[test]
fn none_while_mapping_a_track_macro_maps_the_source_and_keeps_the_route() {
    use komponist_app::views::track_macros::Action as Macro;
    let (app, device) = app_with_matrix(Lang::De);
    let mut h = harness(app);
    h.run_steps(3);
    let track = h.state().project().tracks[0].id;
    h.state_mut()
        .dispatch(Action::Macro(Macro::ToggleMapping { track }));
    h.run_steps(3);
    let field = "Route 3 · Quelle";
    let rect = card(&h).get_by_role_and_label(Role::ComboBox, field).rect();
    click_at(&mut h, rect.center());
    h.run_steps(3);
    let none = h
        .get_by_role_and_label(Role::Menu, field)
        .get_by_role_and_label(Role::MenuItemRadio, "— (keine)")
        .rect();
    click_at(&mut h, none.center());
    h.run_steps(1);
    let actions: Vec<&Action> = h.state().dispatched().collect();
    assert!(
        actions
            .iter()
            .any(|a| matches!(a, Action::Macro(Macro::Map { .. }))),
        "the source was not mapped: {actions:?}"
    );
    let ids: Vec<u32> = actions
        .iter()
        .filter_map(|a| match a {
            Action::Plugin(PluginAction::SetParam { id, .. }) => Some(*id),
            _ => None,
        })
        .collect();
    for key in ["mod3_src", "mod3_dst", "mod3_amt"] {
        let id = parameter(h.state(), device, key);
        assert!(!ids.contains(&id), "{key} changed while mapping");
    }
}

#[test]
fn none_empties_a_route_whose_target_a_track_macro_drives_and_leaves_the_target_to_it() {
    use komponist_app::views::track_macros::Action as Macro;
    use komponist_model::automation::AutomationTarget;
    use komponist_model::params::ParamId;
    let (mut app, device) = app_with_matrix(Lang::De);
    let track = app.project().tracks[0].id;
    let dst = parameter(&app, device, "mod3_dst");
    app.dispatch(Action::Macro(Macro::Map {
        track,
        index: 0,
        target: AutomationTarget::Param {
            device,
            param: ParamId::plugin(dst),
        },
    }));
    let mut h = harness(app);
    h.run_steps(3);
    let field = "Route 3 · Quelle";
    let rect = card(&h).get_by_role_and_label(Role::ComboBox, field).rect();
    click_at(&mut h, rect.center());
    h.run_steps(3);
    let none = h
        .get_by_role_and_label(Role::Menu, field)
        .get_by_role_and_label(Role::MenuItemRadio, "— (keine)")
        .rect();
    click_at(&mut h, none.center());
    h.run_steps(1);
    let ids: Vec<u32> = h
        .state()
        .dispatched()
        .filter_map(|a| match a {
            Action::Plugin(PluginAction::SetParam { id, .. }) => Some(*id),
            _ => None,
        })
        .collect();
    // The source and the depth go back in one step (the via is at its default already): the
    // route does not return with its old depth when a source is chosen again. The macro keeps
    // the target.
    for key in ["mod3_src", "mod3_amt"] {
        let id = parameter(h.state(), device, key);
        assert!(ids.contains(&id), "{key} was not reset: {ids:?}");
    }
    assert!(!ids.contains(&dst), "the driven target was written");
}

#[test]
fn a_route_emptied_by_an_update_closes_the_list_of_its_target() {
    let (app, device) = app_with_matrix(Lang::De);
    let mut h = harness(app);
    h.run_steps(3);
    let field = "Route 1 · Ziel";
    let at = card(&h).get_by_role_and_label(Role::ComboBox, field).rect();
    click_at(&mut h, at.center());
    h.run_steps(3);
    h.get_by_role_and_label(Role::Menu, field);
    // An update from outside the list (the host, an undo) empties the route's source: the row
    // shows the source alone and its target's list closes.
    let src = parameter(h.state(), device, "mod1_src");
    let none = author_wire_value(h.state(), device, src, 0.0);
    h.state_mut()
        .dispatch(Action::Plugin(PluginAction::SetParam {
            device,
            id: src,
            value: none,
        }));
    step_until(h.state_mut(), "route 1's source emptied", |app| {
        parameter_value(app, device, src) == 0.0
    });
    h.run_steps(3);
    assert_eq!(route_rows(&h, Lang::De)[0], "Route 1: leer");
    assert!(h.query_by_role_and_label(Role::Menu, field).is_none());
    assert_eq!(komponist_ui::widgets::floating::current(&h.ctx), None);
}

#[test]
fn a_route_emptied_mid_drag_lets_go_of_its_depth_bar() {
    let (app, device) = app_with_matrix(Lang::De);
    let mut h = harness(app);
    h.run_steps(3);
    let bar = card(&h)
        .query_all_by_role(Role::Slider)
        .find(|node| {
            node.accesskit_node()
                .label()
                .is_some_and(|label| label.starts_with("Route 1 · "))
        })
        .expect("route 1's depth bar")
        .rect();
    let from = bar.center();
    press_and_move(&mut h, from, from + vec2(8.0, 0.0), egui::Modifiers::NONE);
    assert!(h.ctx.dragged_id().is_some(), "the bar is being dragged");
    // The host (or an undo) empties the route's source while the button is still down: the bar
    // is no longer drawn, so its drag ends here (the pointer shown again, the gesture closed).
    let src = parameter(h.state(), device, "mod1_src");
    let none = author_wire_value(h.state(), device, src, 0.0);
    h.state_mut()
        .dispatch(Action::Plugin(PluginAction::SetParam {
            device,
            id: src,
            value: none,
        }));
    step_until(h.state_mut(), "route 1's source emptied", |app| {
        parameter_value(app, device, src) == 0.0
    });
    h.step();
    h.step();
    assert_eq!(route_rows(&h, Lang::De)[0], "Route 1: leer");
    assert_eq!(h.ctx.dragged_id(), None);
    release(&mut h, from + vec2(8.0, 0.0), egui::Modifiers::NONE);
}

/// #471: the card's short labels („Resonanz“ under the filter curve, „Attack“ under the envelope
/// dropdown) stay on the card, where the full name is the control's accessible description; the
/// inspector and the automation lanes name the parameters in full, in both languages.
#[test]
fn short_card_labels_stay_on_the_card_and_other_views_show_the_full_names() {
    use komponist_app::views::automation;
    use komponist_model::automation::{AutomationOwner, AutomationTarget};
    use komponist_model::params::ParamId;

    for (lang, envelope) in [(Lang::De, "Hüllkurve"), (Lang::En, "Envelope")] {
        let (mut app, device) = app_with_hexa_in(lang, "E-Piano", &[]);
        let track = app.project().tracks[0].id;
        let track_name = app.project().tracks[0].name.clone();
        let owner = AutomationOwner::Track(track);
        let resonance = lang.param_hexa_filter(lang.param_resonance());
        let attack = lang.param_hexa_env(lang.param_attack(), 3);
        let params = [
            ("filter_resonance", lang.param_resonance(), &resonance),
            ("env3_attack", lang.param_attack(), &attack),
        ];
        for (key, _, _) in params {
            let id = parameter(&app, device, key);
            app.dispatch(Action::Automation(automation::Action::ShowTarget {
                owner,
                replace: None,
                target: AutomationTarget::Param {
                    device,
                    param: ParamId::plugin(id),
                },
                label: key.to_owned(),
            }));
        }
        page(&mut app, device, 1);
        app.ui_mut().layout.sidebar = Some(komponist_app::ui_state::SidebarArea::Inspector);
        let mut h = harness(app);
        h.run_steps(5);
        for (key, short, full) in params {
            let lane = lang.a11y_automation_lane(format!("Hexa · {full}"), &track_name);
            assert!(
                h.query_all_by_role_and_label(Role::Group, &lane)
                    .next()
                    .is_some(),
                "{lane}"
            );
            let id = parameter(h.state(), device, key);
            h.state_mut().dispatch(Action::Ui(UiAction::TouchParam {
                device,
                param: ParamId::plugin(id),
                dragging: false,
            }));
            h.run_steps(3);
            let section = h.get_by_role_and_label(Role::Group, lang.inspector_section_parameter());
            let shown: Vec<String> = section
                .query_all_by_role(Role::Label)
                .filter_map(|node| node.value())
                .collect();
            assert!(shown.contains(full), "{lang:?} {key}: {shown:?}");
            assert!(!shown.iter().any(|text| text == short), "{lang:?} {key}");
            if key == "env3_attack" {
                page_to(&mut h, device, 2);
                open(&mut h, lang, envelope);
                let entry = h.get_by_role_and_label(Role::ListBoxOption, "Mod 3").rect();
                click_at(&mut h, entry.center());
                h.run_steps(3);
            }
            let knob = card_in(&h, lang).get_by_role_and_label(Role::Slider, short);
            assert_eq!(
                knob.accesskit_node().description().as_deref(),
                Some(full.as_str()),
                "{lang:?} {key}"
            );
        }
        // Each option of a segment with a card label carries the full name too („Flanke: 24 dB“).
        page_to(&mut h, device, 1);
        let slope = lang.param_hexa_filter(lang.param_hexa_slope());
        let options: Vec<_> = card_in(&h, lang)
            .query_all_by_role(Role::RadioButton)
            .filter(|node| {
                node.accesskit_node().label().is_some_and(|label| {
                    label.starts_with(&format!("{}: ", lang.param_hexa_slope()))
                })
            })
            .map(|node| node.accesskit_node().description())
            .collect();
        assert_eq!(options.len(), 2, "{lang:?}");
        assert!(
            options.iter().all(|d| d.as_deref() == Some(slope.as_str())),
            "{lang:?}"
        );
    }
}

#[test]
fn grid_and_list_parameter_names_reach_the_inspector_and_automation_picker() {
    use komponist_app::views::automation;
    use komponist_model::automation::{AutomationOwner, AutomationTarget};
    use komponist_model::params::ParamId;

    for lang in [Lang::De, Lang::En] {
        let (mut app, device) = app_with_hexa_in(lang, "E-Piano", &[]);
        let track = &app.project().tracks[0];
        let owner = AutomationOwner::Track(track.id);
        let track_name = track.name.clone();
        let route = parameter(&app, device, "op2_to1");
        app.dispatch(Action::Automation(automation::Action::ShowTarget {
            owner,
            replace: None,
            target: AutomationTarget::Param {
                device,
                param: ParamId::plugin(route),
            },
            label: "op2_to1".into(),
        }));
        app.ui_mut().layout.sidebar = Some(komponist_app::ui_state::SidebarArea::Inspector);
        let mut h = harness(app);
        h.run_steps(5);
        let lane = lang.a11y_automation_lane("Hexa · Op 2 → Op 1", &track_name);
        let cases = [
            ("op2_to1", "Op 2 → Op 1".to_owned()),
            // The operator page already provides an explicit name for this control.
            ("op6_feedback", format!("{} 6", lang.param_feedback())),
            ("op1_output", lang.label_hexa_routing_output("Op 1")),
            ("mod7_amt", format!("Route 7 · {}", lang.param_hexa_depth())),
        ];
        for (key, name) in cases {
            let id = parameter(h.state(), device, key);
            h.state_mut().dispatch(Action::Ui(UiAction::TouchParam {
                device,
                param: ParamId::plugin(id),
                dragging: false,
            }));
            h.run_steps(3);
            let inspector =
                h.get_by_role_and_label(Role::Group, lang.inspector_section_parameter());
            let shown: Vec<_> = inspector
                .query_all_by_role(Role::Label)
                .filter_map(|node| node.value())
                .collect();
            assert!(shown.contains(&name), "{lang:?} {key}: {shown:?}");

            let anchor = h
                .query_all_by_role_and_label(Role::Group, &lane)
                .find_map(|group| {
                    group
                        .query_all_by_role_and_label(Role::ComboBox, lang.a11y_automation_chooser())
                        .next()
                        .map(|chooser| chooser.rect().center())
                })
                .expect("lane header contains the automation picker");
            click_at(&mut h, anchor);
            h.get_by_role_and_label(Role::TextInput, lang.automation_search())
                .type_text(&name);
            h.run_steps(2);
            let label = format!("Hexa · {name}");
            assert!(
                h.query_all_by_role_and_label(Role::ListBoxOption, &label)
                    .next()
                    .is_some(),
                "{lang:?} {key}: {label}"
            );
            h.key_press(egui::Key::Escape);
            h.run_steps(2);
        }
    }
}
