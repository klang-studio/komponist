//! volt (WP-95) in the app: the catalog entry, the three pages with their graphs and switches,
//! a project round trip, and snapshots of the pages.

use egui::accesskit::Role;
use egui::{Modifiers, PointerButton, Pos2, vec2};
use egui_kittest::kittest::Queryable as _;
use egui_kittest::{Harness, SnapshotResults};
use komponist_app::actions::{DropTarget, SelectMode, SelectionChange};
use komponist_app::ui_state::DockTab;
use komponist_app::{Action, App, PluginAction, UiAction};
use komponist_i18n::Lang;
use komponist_model::{DeviceId, DeviceRole, Project};

use crate::common::ui::{button, click_at, harness};
use crate::common::{
    assert_authored_plain, author_base, author_parameter, author_wire_value,
    set_authored_param as set, shipped_plugin, step_until, wait_for_layout,
};

const PLUGIN: &str = "org.klang-studio.komponist.volt";

fn app_with_volt() -> (App, DeviceId) {
    let mut app = App::headless(Project::new("Volt"));
    app.dispatch(Action::Plugin(PluginAction::Add {
        plugin: shipped_plugin(app.engine().host(), PLUGIN).unwrap(),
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
    (app, device)
}

fn page(app: &mut App, device: DeviceId, page: usize) {
    app.dispatch(Action::Ui(UiAction::SetDevicePage { device, page }));
}

fn page_to(h: &mut Harness<'_, App>, device: DeviceId, page: usize) {
    h.state_mut()
        .dispatch(Action::Ui(UiAction::SetDevicePage { device, page }));
    h.run_steps(3);
}

fn mask_cpu(h: &mut Harness<'_, App>, lang: Lang) {
    let cpu = h
        .get_by_role_and_label(Role::Status, lang.transport_cpu())
        .rect();
    h.mask(cpu.expand(2.0));
}

#[test]
fn snapshot_of_the_three_pages() {
    let mut results = SnapshotResults::new();
    for (lang, suffix) in [(Lang::De, ""), (Lang::En, "-en")] {
        let (mut app, device) = app_with_volt();
        // The state of the proposal's mockups: LFO 1 → cutoff, velocity → volume, Hk. 3 → pulse width
        // A, mod wheel → drive; the filter envelope is the second, shorter one.
        for (key, v) in [
            ("mod1_src", 1.0),
            ("mod1_dst", 6.0),
            ("mod1_amt", 0.25),
            ("mod2_src", 4.0),
            ("mod2_dst", 9.0),
            ("mod2_amt", 0.30),
            ("mod3_src", 3.0),
            ("mod3_dst", 3.0),
            ("mod3_amt", 0.40),
            ("mod4_src", 6.0),
            ("mod4_dst", 8.0),
            ("mod4_amt", 0.35),
            ("filt_a", 0.002),
            ("filt_d", 0.35),
        ] {
            set(&mut app, device, key, v);
        }
        let mut h = harness(app.with_lang(lang));
        for (index, name) in ["volt-klang-1x", "volt-huellkurven-1x", "volt-matrix-1x"]
            .into_iter()
            .enumerate()
        {
            if index != 0 {
                page_to(&mut h, device, index);
            }
            h.hover_at(Pos2::new(900.0, 300.0));
            h.run_steps(30);
            mask_cpu(&mut h, lang);
            h.snapshot(format!("{name}{suffix}"));
            results.extend_harness(&mut h);
        }
    }
    results.unwrap();
}

const CARD: &str = "Volt";

fn card<'h>(h: &'h Harness<'_, App>) -> egui_kittest::Node<'h> {
    // The accessible name of the card (`devices_card`) lives as long as the harness' tree.
    let name: &'static str = Box::leak(Lang::De.devices_card(CARD).into_boxed_str());
    h.get_by_role_and_label(Role::Group, name)
}

fn slider_value(h: &Harness<'_, App>, label: &str) -> String {
    card(h)
        .get_by_role_and_label(Role::Slider, label)
        .value()
        .unwrap_or_default()
}

fn press_label(h: &mut Harness<'_, App>, role: Role, label: &str) {
    let at = card(h).get_by_role_and_label(role, label).rect().center();
    click_at(h, at);
}

#[test]
fn volt_is_an_instrument_in_the_catalog_and_adding_it_makes_a_track() {
    let mut app = App::headless(Project::new("Volt"));
    let entry = app
        .engine()
        .host()
        .catalog()
        .entries()
        .iter()
        .find(|e| e.plugin.name == "Volt")
        .expect("in the catalog")
        .clone();
    assert_eq!(
        entry.kind,
        komponist_bridge_protocol::PluginKind::Instrument
    );
    assert_eq!(entry.plugin.id, PLUGIN);
    assert!(komponist_plugin_manager::requires_bundled(&entry.plugin));
    app.dispatch(Action::Plugin(PluginAction::Add {
        plugin: entry.plugin,
        target: DropTarget::NewTrack { index: None },
    }));
    let device = &app.project().tracks[0].channel.devices[0];
    assert_eq!(device.plugin.name, "Volt");
    assert_eq!(device.role, DeviceRole::Instrument);
}

#[test]
fn the_card_has_three_pages_and_the_switches_choose_the_envelope_and_the_lfo() {
    let (app, device) = app_with_volt();
    let mut h = harness(app);
    for name in ["Klang", "Hüllkurven", "Matrix"] {
        card(&h).get_by_role_and_label(Role::RadioButton, name);
    }
    // Klang: the filter and the signal graph are there, the cutoff shows its value.
    assert_eq!(slider_value(&h, "Cutoff"), "1.2 kHz");
    assert_eq!(slider_value(&h, "Lautstärke"), "\u{2212}6.0 dB");
    page_to(&mut h, device, 1);
    // The amplitude envelope first; the switch picks the filter and the third envelope.
    assert_eq!(slider_value(&h, "A"), "3.0 ms");
    press_label(&mut h, Role::RadioButton, "Hüllkurve: Filter");
    assert_eq!(slider_value(&h, "A"), "2.0 ms");
    assert_eq!(slider_value(&h, "D"), "350 ms");
    press_label(&mut h, Role::RadioButton, "Hüllkurve: Mod");
    assert_eq!(slider_value(&h, "A"), "1.0 ms");
    assert_eq!(slider_value(&h, "D"), "600 ms");
    // LFO 1 first, then LFO 2.
    assert_eq!(slider_value(&h, "Rate"), "4.5 Hz");
    press_label(&mut h, Role::RadioButton, "LFO: LFO 2");
    assert_eq!(slider_value(&h, "Rate"), "0.6 Hz");
    // A knob turn goes to the parameter of the chosen envelope only.
    let a = card(&h).get_by_role_and_label(Role::Slider, "A").rect();
    h.hover_at(a.center());
    h.step();
    button(
        &h,
        a.center(),
        PointerButton::Primary,
        true,
        Modifiers::NONE,
    );
    h.step();
    h.hover_at(a.center() - vec2(0.0, 30.0));
    h.step();
    button(
        &h,
        a.center() - vec2(0.0, 30.0),
        PointerButton::Primary,
        false,
        Modifiers::NONE,
    );
    h.run_steps(3);
    let id = author_parameter(h.state(), device, "mod_a");
    let minimum = author_wire_value(h.state(), device, id, 0.0011);
    step_until(h.state_mut(), "the modulation envelope edit", |app| {
        author_base(app, device, "mod_a") > minimum
    });
    assert_authored_plain(h.state(), device, "amp_a", 0.003);
    assert_authored_plain(h.state(), device, "filt_a", 0.002);
}

#[test]
fn a_synced_lfo_shows_its_divider_instead_of_the_rate() {
    let (mut app, device) = app_with_volt();
    set(&mut app, device, "lfo1_sync", 1.0);
    page(&mut app, device, 1);
    let h = harness(app);
    assert!(
        card(&h)
            .query_by_role_and_label(Role::Slider, "Rate")
            .is_none()
    );
    assert_eq!(slider_value(&h, "Teiler"), "1/4");
}

#[test]
fn knob_turns_and_routing_are_saved_in_the_project_and_load_again() {
    let (mut app, device) = app_with_volt();
    for (key, v) in [
        ("cutoff", 640.0),
        ("mod2_src", 6.0),
        ("mod2_dst", 1.0),
        ("mod2_amt", -0.25),
        ("lfo2_div", 6.0),
        ("mode", 2.0),
        ("unison", 5.0),
    ] {
        set(&mut app, device, key, v);
    }
    let project = crate::common::project_with_snapshot(&mut app, device);
    let json = komponist_model::persist::to_json(&project).unwrap();
    let loaded = komponist_model::persist::from_json(&json).unwrap();
    let mut reopened = App::headless(loaded);
    wait_for_layout(&mut reopened, device);
    assert_authored_plain(&reopened, device, "cutoff", 640.0);
    assert_authored_plain(&reopened, device, "mod2_amt", -0.25);
}
