//! The routing UI (WP-103): Strg G, folders, sends and the output list in the mixer, the dock
//! chip, the arrangement's group and bus rows, the inspector's „Routing“ section, the
//! new-track dialog's „Bus“ type. Snapshots next to the routing proposal's mockups (internal
//! notes).

use crate::common::BAR;
use crate::common::ui::{
    click_at, click_with, double_click, harness, press_and_move, release, right_click,
};
use crate::fake_host;
use crate::snapshot_region::{dialog_snapshot, popup_snapshot};

use egui::accesskit::Role;
use egui::{Modifiers, Pos2, Rect, pos2};
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use egui_kittest::{Harness, SnapshotResults};
use komponist_app::actions::{SelectMode, SelectionChange};
use komponist_app::ui_state::Panel;
use komponist_app::{Action, App, EditAction, UiAction};
use komponist_i18n::{Lang, de};
use komponist_model::edits::{self, NewBus, SendProp};
use komponist_model::fixtures::demo_project;
use komponist_model::{Project, Tap, Tick, TrackId, TrackOutput, routing};
use std::sync::Arc;

use fake_host::FakeHost;

fn mask_cpu(h: &mut Harness<'_, App>) {
    let lang = h.state().lang();
    let cpu = h
        .get_by_role_and_label(Role::Status, lang.transport_cpu())
        .rect();
    h.mask(cpu.expand(2.0));
}

fn id_of(p: &Project, name: &str) -> TrackId {
    p.tracks
        .iter()
        .find(|t| t.name == name)
        .unwrap_or_else(|| panic!("no track {name}"))
        .id
}

/// The demo (Drums Bass Lead Pad Keys Arp) with two groups („Rhythmus“: Drums, Bass; „Melodie“:
/// Lead, Arp), two effect buses („Hall“ and „Delay“) and sends: Drums → Hall −10, Lead → Hall
/// −6 pre, Lead → Delay −16, Pad → Hall −6, Keys → Delay −12.
fn routed() -> Project {
    let p = demo_project();
    let t = |p: &Project, n: &str| id_of(p, n);
    let (p, _) = edits::add_bus(
        &p,
        NewBus {
            name: Some("Rhythmus".into()),
            ..NewBus::group(vec![t(&p, "Drums"), t(&p, "Bass")])
        },
    )
    .unwrap();
    let (p, _) = edits::add_bus(
        &p,
        NewBus {
            name: Some("Melodie".into()),
            ..NewBus::group(vec![t(&p, "Lead"), t(&p, "Arp")])
        },
    )
    .unwrap();
    let senders = |p: &Project, names: &[&str]| names.iter().map(|n| t(p, n)).collect::<Vec<_>>();
    let (p, hall) = edits::add_bus(
        &p,
        NewBus {
            name: Some("Hall".into()),
            ..NewBus::effect(senders(&p, &["Drums", "Lead", "Pad"]))
        },
    )
    .unwrap();
    let (p, delay) = edits::add_bus(
        &p,
        NewBus {
            name: Some("Delay".into()),
            ..NewBus::effect(senders(&p, &["Lead", "Keys"]))
        },
    )
    .unwrap();
    let send_of = |p: &Project, track: &str, bus: TrackId| {
        p.track(t(p, track)).unwrap().send_to(bus).unwrap().id
    };
    let mut p = p;
    for (track, bus, db, tap) in [
        ("Drums", hall, -10.0, Tap::Post),
        ("Lead", hall, -6.0, Tap::Pre),
        ("Lead", delay, -16.0, Tap::Post),
        ("Pad", hall, -6.0, Tap::Post),
        ("Keys", delay, -12.0, Tap::Post),
    ] {
        let id = send_of(&p, track, bus);
        p = edits::set_send(&p, id, SendProp::LevelDb(db)).unwrap();
        p = edits::set_send(&p, id, SendProp::Tap(tap)).unwrap();
    }
    p
}

fn app_with(p: Project) -> App {
    App::headless(p).with_device_host(Box::new(FakeHost::new()))
}

fn select(app: &mut App, t: TrackId) {
    app.dispatch(Action::Ui(UiAction::Select(SelectionChange::Tracks {
        tracks: vec![t],
        mode: SelectMode::Replace,
    })));
}

#[test]
fn the_full_mixer_with_groups_buses_and_sends() {
    let mut results = SnapshotResults::new();
    for (lang, name) in [
        (Lang::De, "routing-mixer-full-1x"),
        (Lang::En, "routing-mixer-full-en-1x"),
    ] {
        let mut app = mixer_app(routed()).with_lang(lang);
        let lead = id_of(app.project(), "Lead");
        select(&mut app, lead);
        let mut h = harness(app);
        mask_cpu(&mut h);
        h.snapshot(name);
        results.extend_harness(&mut h);
    }
    results.unwrap();
}

#[test]
fn the_arrangement_with_folder_and_busse_section() {
    use komponist_model::automation::{AutomationOwner, AutomationTarget, Point, Points};

    let lang = Lang::De;
    let owner = AutomationOwner::Master;
    let (project, lane) = edits::automation::add_lane(
        &routed(),
        owner,
        AutomationTarget::Volume,
        lang.param_volume().into(),
    )
    .unwrap();
    let project = edits::automation::set_lane_points(
        &project,
        owner,
        lane,
        Points::new(vec![Point::linear(Tick::ZERO, 0.85)]),
    )
    .unwrap();
    let arrangement = |lang| {
        let mut app = app_with(project.clone()).with_lang(lang);
        let lead = id_of(app.project(), "Lead");
        select(&mut app, lead);
        app.dispatch(Action::Ui(UiAction::TogglePanel(Panel::Dock)));
        harness(app)
    };
    let mut h = arrangement(lang);
    // No bus header records, the group „Rhythmus“ included (owner, 2026-12-10); the inspector
    // of a selected bus does.
    for name in ["Hall", "Delay", "Rhythmus"] {
        assert!(
            h.query_by_role_and_label(Role::Button, &lang.routing_record_bus_name(name))
                .is_none()
        );
    }

    let master = h
        .get_by_role_and_label(Role::Group, lang.a11y_automation_master())
        .rect();
    let mut results = SnapshotResults::new();
    mask_cpu(&mut h);
    h.snapshot("routing-arrangement-1x");
    results.extend_harness(&mut h);
    let mut english = arrangement(Lang::En);
    mask_cpu(&mut english);
    english.snapshot("routing-arrangement-en-1x");
    results.extend_harness(&mut english);
    let fold = h.get_by_role_and_label(Role::Button, lang.routing_buses());
    assert_eq!(fold.accesskit_node().data().is_expanded(), Some(true));
    fold.click();
    h.run_steps(3);
    let fold = h.get_by_role_and_label(Role::Button, lang.routing_buses());
    assert_eq!(fold.accesskit_node().data().is_expanded(), Some(false));
    assert_eq!(
        h.get_by_role_and_label(Role::Group, lang.a11y_automation_master())
            .rect(),
        master
    );
    let toggle = h
        .get_all_by_role_and_label(Role::Button, lang.automation_show())
        .find(|node| master.contains_rect(node.rect()))
        .unwrap();
    toggle.click();
    h.run_steps(2);
    assert!(h.state().project().master_automation.shown);
    results.unwrap();
}

// ------------------------------------------------------------------------------------------------
// Helpers

/// A right-click at `pos`, then a click on the menu entry `label`.
fn menu_choice(h: &mut Harness<'_, App>, pos: Pos2, label: &str) {
    right_click(h, pos);
    let item = h.get_by_role_and_label(Role::MenuItem, label).rect();
    click_at(h, item.center());
    h.run_steps(2);
}

fn edits_of<'a>(app: &'a App, f: impl Fn(&EditAction) -> bool + 'a) -> Vec<&'a EditAction> {
    app.dispatched()
        .filter_map(|a| match a {
            Action::Edit(e) if f(e) => Some(e),
            _ => None,
        })
        .collect()
}

fn mixer_app(p: Project) -> App {
    let mut app = app_with(p);
    app.dispatch(Action::Ui(UiAction::TogglePanel(Panel::Dock)));
    app.dispatch(Action::Ui(UiAction::ToggleMixer));
    app
}

/// The strip group of track or bus `name` (`Kanal …` or `Busspur …`).
fn strip_rect(h: &Harness<'_, App>, label: &str) -> Rect {
    h.get_by_role_and_label(Role::Group, label).rect()
}

/// A point on the name of a header row, clear of the fold arrow, the toggles and the meter (a
/// click there selects, a drag reorders, a secondary click opens the track menu).
fn header_grip(h: &Harness<'_, App>, name: &str) -> Pos2 {
    header_rect(h, name).left_center() + egui::vec2(HEADER_GRIP_X, 0.0)
}

/// How far [`header_grip`] lies from the header's left edge: past the colour bar and the fold
/// arrow, well before the toggles.
const HEADER_GRIP_X: f32 = 48.0;

/// The arrangement's header row of a track (`Spur Drums, Sampler`) or a group.
fn header_rect(h: &Harness<'_, App>, name: &str) -> Rect {
    let prefixes = [
        format!("Spur {name}"),
        Lang::De.routing_group_name(name, "unfolded"),
        Lang::De.routing_group_name(name, "folded"),
        Lang::De.routing_effect_bus_name(name),
    ];
    h.get_all_by_role(Role::Row)
        .find(|n| {
            n.accesskit_node().label().is_some_and(|l| {
                prefixes
                    .iter()
                    .any(|p| l == *p || l.starts_with(&format!("{p},")))
            })
        })
        .unwrap_or_else(|| panic!("no header {name}"))
        .rect()
}

fn has_header(h: &Harness<'_, App>, name: &str) -> bool {
    let prefix = format!("Spur {name}");
    h.get_all_by_role(Role::Row).any(|n| {
        n.accesskit_node()
            .label()
            .is_some_and(|l| l == prefix || l.starts_with(&format!("{prefix},")))
    })
}

fn select_many(app: &mut App, tracks: &[TrackId]) {
    app.dispatch(Action::Ui(UiAction::Select(SelectionChange::Tracks {
        tracks: tracks.to_vec(),
        mode: SelectMode::Replace,
    })));
}

// ------------------------------------------------------------------------------------------------
// Creating: Strg G, „Send zu neuem Bus“

#[test]
fn ctrl_g_groups_the_selected_tracks_in_one_undo_step() {
    let p = demo_project();
    let (drums, bass) = (id_of(&p, "Drums"), id_of(&p, "Bass"));
    let mut app = app_with(p);
    select_many(&mut app, &[drums, bass]);
    let mut h = harness(app);
    h.key_press_modifiers(Modifiers::COMMAND, egui::Key::G);
    h.run_steps(3);
    let p = h.state().project();
    let group = p.tracks.iter().find(|t| t.is_group()).expect("a group");
    assert_eq!(group.name, "Gruppe 1");
    assert_eq!(p.tracks[0].id, group.id, "where the topmost track was");
    for t in [drums, bass] {
        assert_eq!(p.track(t).unwrap().output, TrackOutput::Bus(group.id));
    }
    assert_eq!(routing::group_members(p, group.id), vec![drums, bass]);
    // The group is selected and its name is in the edit mode.
    assert!(h.state().ui().selection.tracks.contains(&group.id));
    assert!(
        h.query_by_role_and_label(Role::TextInput, "Spurname")
            .is_some(),
        "the name field is open"
    );
    // One undo step for all of it.
    let before = h.state().project().tracks.len();
    assert_eq!(before, 7);
    h.state_mut().dispatch(Action::Edit(EditAction::Undo));
    assert_eq!(h.state().project().tracks.len(), 6);
    assert!(h.state().project().tracks.iter().all(|t| !t.is_bus()));
    assert_eq!(
        h.state().project().track(drums).unwrap().output,
        TrackOutput::Master
    );
}

#[test]
fn ctrl_g_keeps_no_pending_rename_while_the_arrangement_is_hidden() {
    let p = demo_project();
    let (drums, bass) = (id_of(&p, "Drums"), id_of(&p, "Bass"));
    let mut app = mixer_app(p);
    select_many(&mut app, &[drums, bass]);
    let mut h = harness(app);
    let l = &h.state().ui().layout;
    assert!(l.mixer_view, "the mixer hides the arrangement");
    h.key_press_modifiers(Modifiers::COMMAND, egui::Key::G);
    h.run_steps(3);
    let p = h.state().project();
    let group = p.tracks.iter().find(|t| t.is_group()).expect("a group");
    assert_eq!(group.name, "Gruppe 1", "the automatic name stays");
    assert_eq!(h.state().ui().arrangement.rename_request, None);
    // Back in the arrangement no name field opens late.
    h.state_mut().dispatch(Action::Ui(UiAction::ToggleMixer));
    h.run_steps(3);
    assert!(!h.state().ui().layout.mixer_view);
    assert!(
        h.query_by_role_and_label(Role::TextInput, "Spurname")
            .is_none(),
        "no stale rename"
    );
    assert!(has_header_of_group(&h, "Gruppe 1"));
}

fn has_header_of_group(h: &Harness<'_, App>, name: &str) -> bool {
    h.get_all_by_role(Role::Row).any(|n| {
        n.accesskit_node().label().is_some_and(|l| {
            l.starts_with(&Lang::De.routing_group_name(name, "unfolded"))
                || l.starts_with(&Lang::De.routing_group_name(name, "folded"))
        })
    })
}

#[test]
fn send_to_new_bus_creates_a_bus_and_a_send_at_minus_6_post() {
    let mut app = app_with(demo_project());
    let lead = id_of(app.project(), "Lead");
    select(&mut app, lead);
    let mut h = harness(app);
    let at = header_grip(&h, "Lead");
    menu_choice(&mut h, at, de::ROUTING_SEND_TO_NEW_BUS);
    let p = h.state().project();
    let bus = p.tracks.iter().find(|t| t.is_bus()).expect("a bus");
    assert!(!bus.folder, "an effect bus");
    assert_eq!(bus.name, "Bus 1");
    let send = p.track(lead).unwrap().send_to(bus.id).expect("a send");
    assert_eq!(
        (send.level_db, send.tap, send.enabled),
        (-6.0, Tap::Post, true)
    );
    // It stands in the „Busse“ section and one undo removes both.
    assert!(
        h.query_by_role_and_label(Role::Button, de::ROUTING_BUSES)
            .is_some()
    );
    h.state_mut().dispatch(Action::Edit(EditAction::Undo));
    assert!(h.state().project().tracks.iter().all(|t| !t.is_bus()));
    assert!(h.state().project().track(lead).unwrap().sends.is_empty());
}

#[test]
fn the_context_menu_groups_the_selection_and_names_the_shortcut() {
    let p = demo_project();
    let (drums, bass) = (id_of(&p, "Drums"), id_of(&p, "Bass"));
    let mut app = app_with(p);
    select_many(&mut app, &[drums, bass]);
    let mut h = harness(app);
    let at = header_grip(&h, "Drums");
    right_click(&mut h, at);
    let item = h.get_by_role_and_label(Role::MenuItem, de::ROUTING_GROUP_TRACKS);
    let rect = item.rect();
    click_at(&mut h, rect.center());
    h.run_steps(2);
    assert!(h.state().project().tracks.iter().any(|t| t.is_group()));
    assert_eq!(
        edits_of(h.state(), |e| matches!(e, EditAction::GroupTracks(_))).len(),
        1
    );
}

// ------------------------------------------------------------------------------------------------
// Groups in the arrangement

#[test]
fn a_group_folds_and_unfolds() {
    let mut h = harness(app_with(routed()));
    assert!(has_header(&h, "Drums") && has_header(&h, "Bass"));
    let fold = h
        .get_by_role_and_label(Role::Button, "Gruppe Rhythmus einklappen")
        .rect();
    click_at(&mut h, fold.center());
    let rhythmus = id_of(h.state().project(), "Rhythmus");
    assert!(h.state().project().track(rhythmus).unwrap().folded);
    assert!(
        !has_header(&h, "Drums") && !has_header(&h, "Bass"),
        "members are folded away"
    );
    assert!(
        h.query_by_role_and_label(
            Role::Row,
            &Lang::De.routing_group_name("Rhythmus", "folded")
        )
        .is_some()
    );
    // The other group stays open.
    assert!(has_header(&h, "Lead"));
    let unfold = h
        .get_by_role_and_label(Role::Button, "Gruppe Rhythmus ausklappen")
        .rect();
    click_at(&mut h, unfold.center());
    assert!(!h.state().project().track(rhythmus).unwrap().folded);
    assert!(has_header(&h, "Drums"));
}

#[test]
fn deleting_a_group_dissolves_it() {
    let mut h = harness(app_with(routed()));
    let (drums, bass) = (
        id_of(h.state().project(), "Drums"),
        id_of(h.state().project(), "Bass"),
    );
    let at = header_grip(&h, "Rhythmus");
    menu_choice(&mut h, at, de::ROUTING_UNGROUP);
    let p = h.state().project();
    assert!(
        p.tracks.iter().all(|t| t.name != "Rhythmus"),
        "the group is gone"
    );
    for t in [drums, bass] {
        assert_eq!(
            p.track(t).unwrap().output,
            TrackOutput::Master,
            "the tracks stay"
        );
    }
    // One undo brings the group back with its members.
    h.state_mut().dispatch(Action::Edit(EditAction::Undo));
    let p = h.state().project();
    let group = id_of(p, "Rhythmus");
    assert_eq!(routing::group_members(p, group), vec![drums, bass]);
}

/// Deleting an effect bus acts at once (owner, 2026-11-15): no dialog, one undo step that brings
/// back the bus, the sends to it and the outputs into it.
fn deleted_bus_comes_back_with_one_undo(
    mut h: Harness<'static, App>,
    delete: impl Fn(&mut Harness<'_, App>),
) {
    let before = Arc::clone(h.state().project());
    let hall = id_of(&before, "Hall");
    let keys = id_of(&before, "Keys");
    assert_eq!(before.track(keys).unwrap().output, TrackOutput::Bus(hall));
    delete(&mut h);
    assert!(h.state().ui().dialog.is_none(), "no confirmation dialog");
    let p = h.state().project();
    assert!(p.tracks.iter().all(|t| t.name != "Hall"), "the bus is gone");
    assert!(
        p.tracks
            .iter()
            .flat_map(|t| &t.sends)
            .all(|s| s.target != hall),
        "its sends are gone"
    );
    assert_eq!(p.track(keys).unwrap().output, TrackOutput::Master);
    h.state_mut().dispatch(Action::Edit(EditAction::Undo));
    let p = h.state().project();
    assert_eq!(p.tracks.len(), before.tracks.len());
    for t in &before.tracks {
        let now = p.track(t.id).expect("track is back");
        assert_eq!(now.output, t.output, "{}", t.name);
        assert_eq!(now.sends, t.sends, "{}", t.name);
    }
}

fn routed_with_output_to_hall() -> Project {
    let p = routed();
    let (keys, hall) = (id_of(&p, "Keys"), id_of(&p, "Hall"));
    edits::set_output(&p, &[keys], TrackOutput::Bus(hall)).unwrap()
}

#[test]
fn deleting_a_bus_from_its_menu_needs_no_confirmation() {
    let mut app = app_with(routed_with_output_to_hall());
    app.dispatch(Action::Ui(UiAction::TogglePanel(Panel::Dock)));
    let h = harness(app);
    deleted_bus_comes_back_with_one_undo(h, |h| {
        let at = header_grip(h, "Hall");
        menu_choice(h, at, de::ROUTING_DELETE_BUS);
    });
}

#[test]
fn del_deletes_the_selected_bus_at_once() {
    let p = routed_with_output_to_hall();
    let hall = id_of(&p, "Hall");
    let mut app = app_with(p);
    select(&mut app, hall);
    let h = harness(app);
    deleted_bus_comes_back_with_one_undo(h, |h| {
        h.key_press(egui::Key::Delete);
        h.run_steps(3);
    });
}

// ------------------------------------------------------------------------------------------------
// Dragging a track onto a bus: the arrangement's group header, the mixer's bus strip

fn status_text(h: &Harness<'_, App>) -> Option<String> {
    h.state().ui().status.as_ref().map(|s| s.text.clone())
}

/// `routed()` with the group „Rhythmus“ inside „Melodie“: dropping „Melodie“ on „Rhythmus“ would
/// close a loop.
fn nested_groups() -> Project {
    let p = routed();
    let (rhythmus, melodie) = (id_of(&p, "Rhythmus"), id_of(&p, "Melodie"));
    edits::set_output(&p, &[rhythmus], TrackOutput::Bus(melodie)).unwrap()
}

#[test]
fn a_header_dragged_onto_a_group_sets_its_output_in_one_undo_step() {
    let mut h = harness(app_with(routed()));
    let (pad, rhythmus) = (
        id_of(h.state().project(), "Pad"),
        id_of(h.state().project(), "Rhythmus"),
    );
    assert_eq!(
        h.state().project().track(pad).unwrap().output,
        TrackOutput::Master
    );
    let from = header_grip(&h, "Pad");
    let onto = header_grip(&h, "Rhythmus");
    h.state_mut().clear_dispatched();
    press_and_move(&mut h, from, onto, Modifiers::NONE);
    mask_cpu(&mut h);
    h.snapshot("routing-drop-on-group-1x");
    release(&mut h, onto, Modifiers::NONE);
    assert_eq!(
        h.state().project().track(pad).unwrap().output,
        TrackOutput::Bus(rhythmus)
    );
    assert!(edits_of(h.state(), |e| matches!(e, EditAction::MoveTracks { .. })).is_empty());
    h.state_mut().dispatch(Action::Edit(EditAction::Undo));
    assert_eq!(
        h.state().project().track(pad).unwrap().output,
        TrackOutput::Master
    );
}

#[test]
fn a_header_dragged_between_rows_still_reorders() {
    let mut h = harness(app_with(routed()));
    let pad = id_of(h.state().project(), "Pad");
    let from = header_grip(&h, "Pad");
    // The top edge of the „Rhythmus“ header: the insert slot, not the group.
    let rhythmus = header_rect(&h, "Rhythmus");
    let at = pos2(rhythmus.center().x, rhythmus.top() + 3.0);
    h.state_mut().clear_dispatched();
    press_and_move(&mut h, from, at, Modifiers::NONE);
    release(&mut h, at, Modifiers::NONE);
    assert!(edits_of(h.state(), |e| matches!(e, EditAction::SetOutput { .. })).is_empty());
    assert_eq!(
        edits_of(h.state(), |e| matches!(e, EditAction::MoveTracks { .. })).len(),
        1
    );
    assert_eq!(
        h.state().project().track(pad).unwrap().output,
        TrackOutput::Master
    );
}

#[test]
fn a_header_dropped_on_a_group_that_would_loop_is_refused_with_the_reason() {
    let mut h = harness(app_with(nested_groups()));
    let (rhythmus, melodie) = (
        id_of(h.state().project(), "Rhythmus"),
        id_of(h.state().project(), "Melodie"),
    );
    let from = header_grip(&h, "Melodie");
    let onto = header_grip(&h, "Rhythmus");
    h.state_mut().clear_dispatched();
    press_and_move(&mut h, from, onto, Modifiers::NONE);
    release(&mut h, onto, Modifiers::NONE);
    assert!(edits_of(h.state(), |e| matches!(e, EditAction::SetOutput { .. })).is_empty());
    assert_eq!(
        h.state().project().track(melodie).unwrap().output,
        TrackOutput::Master
    );
    assert_eq!(
        status_text(&h).as_deref(),
        Some(
            Lang::De
                .routing_reason_feedback("Rhythmus", "Melodie")
                .as_str()
        )
    );
    assert_eq!(
        h.state().project().track(rhythmus).unwrap().output,
        TrackOutput::Bus(melodie)
    );
}

/// The point on the name row of a mixer strip.
fn strip_name_at(h: &Harness<'_, App>, label: &str) -> Pos2 {
    let r = strip_rect(h, label);
    pos2(r.center().x, r.top() + 14.0)
}

#[test]
fn a_strip_dragged_onto_a_bus_strip_sets_its_output() {
    let mut h = harness(mixer_app(routed()));
    let (pad, rhythmus) = (
        id_of(h.state().project(), "Pad"),
        id_of(h.state().project(), "Rhythmus"),
    );
    let from = strip_name_at(&h, &Lang::De.mixer_strip("Pad"));
    let onto = strip_rect(&h, &Lang::De.routing_bus_strip("Rhythmus")).center();
    press_and_move(&mut h, from, onto, Modifiers::NONE);
    // The accent ring is up while the pointer is over the strip.
    mask_cpu(&mut h);
    h.snapshot("routing-drop-on-bus-strip-1x");
    release(&mut h, onto, Modifiers::NONE);
    assert_eq!(
        h.state().project().track(pad).unwrap().output,
        TrackOutput::Bus(rhythmus)
    );
    h.state_mut().dispatch(Action::Edit(EditAction::Undo));
    assert_eq!(
        h.state().project().track(pad).unwrap().output,
        TrackOutput::Master
    );
}

#[test]
fn a_strip_dropped_elsewhere_or_on_a_looping_bus_changes_nothing() {
    let mut h = harness(mixer_app(nested_groups()));
    let melodie = id_of(h.state().project(), "Melodie");
    // On a bus that would loop: refused with the reason.
    let from = strip_name_at(&h, &Lang::De.routing_bus_strip("Melodie"));
    let onto = strip_rect(&h, &Lang::De.routing_bus_strip("Rhythmus")).center();
    h.state_mut().clear_dispatched();
    press_and_move(&mut h, from, onto, Modifiers::NONE);
    release(&mut h, onto, Modifiers::NONE);
    assert!(edits_of(h.state(), |e| matches!(e, EditAction::SetOutput { .. })).is_empty());
    assert_eq!(
        status_text(&h).as_deref(),
        Some(
            Lang::De
                .routing_reason_feedback("Rhythmus", "Melodie")
                .as_str()
        )
    );
    assert_eq!(
        h.state().project().track(melodie).unwrap().output,
        TrackOutput::Master
    );
    // On a track strip: nothing.
    let from = strip_name_at(&h, &Lang::De.mixer_strip("Pad"));
    let onto = strip_rect(&h, &Lang::De.mixer_strip("Keys")).center();
    press_and_move(&mut h, from, onto, Modifiers::NONE);
    release(&mut h, onto, Modifiers::NONE);
    assert!(edits_of(h.state(), |e| matches!(e, EditAction::SetOutput { .. })).is_empty());
}

#[test]
fn clips_are_refused_on_buses() {
    let mut app = app_with(routed());
    app.dispatch(Action::Ui(UiAction::TogglePanel(Panel::Dock)));
    let mut h = harness(app);
    let p = Arc::clone(h.state().project());
    let (group, hall) = (id_of(&p, "Rhythmus"), id_of(&p, "Hall"));
    // The model refuses.
    for bus in [group, hall] {
        let before = Arc::clone(h.state().project());
        h.state_mut().dispatch(Action::Edit(EditAction::AddClip {
            track: bus,
            clip: komponist_model::edits::NewClip {
                start: komponist_model::Tick(0),
                length: komponist_model::Tick(BAR),
                name: "x".into(),
                content: komponist_model::edits::NewClipContent::Midi {
                    notes: Vec::new(),
                    take_name: String::new(),
                },
            },
        }));
        assert!(Arc::ptr_eq(&before, h.state().project()) || *before == **h.state().project());
        assert!(h.state().project().track(bus).unwrap().clips.is_empty());
    }
    // A double-click on the lane of an effect bus adds nothing and says why.
    let lane = header_rect(&h, "Hall");
    h.state_mut().clear_dispatched();
    let at = pos2(900.0, lane.center().y);
    double_click(&mut h, at);
    assert!(h.state().project().track(hall).unwrap().clips.is_empty());
    assert!(
        edits_of(h.state(), |e| matches!(e, EditAction::AddClip { .. })).is_empty(),
        "no AddClip is sent"
    );
    let status = h.state().ui().status.as_ref().map(|s| s.text.clone());
    assert_eq!(status.as_deref(), Some(de::ROUTING_NO_CLIPS));
}

// ------------------------------------------------------------------------------------------------
// The mixer: bus strips, sends, the output list

#[test]
fn effect_bus_strips_are_pinned_after_tracks_and_groups_before_the_master() {
    let h = harness(mixer_app(routed()));
    let lead = strip_rect(&h, "Kanal Lead");
    let arp = strip_rect(&h, "Kanal Arp");
    let master = strip_rect(&h, "Kanal Master");
    let [rhythm, melody, hall, delay] = ["Rhythmus", "Melodie", "Hall", "Delay"]
        .map(|name| strip_rect(&h, &Lang::De.routing_bus_strip(name)));
    assert!(rhythm.right() <= melody.left());
    assert!(melody.right() <= lead.left());
    assert!(lead.right() <= arp.left());
    assert!(arp.right() <= hall.left());
    assert!(hall.right() <= delay.left());
    assert!(delay.right() <= master.left());
    assert!((master.left() - delay.right()).abs() < 2.0);
    // A bus strip has M and S but no R.
    let label = Lang::De.routing_bus_strip("Hall");
    let group = h.get_by_role_and_label(Role::Group, &label);
    // M and S, no R: the strip of a track has the „Record-Arm“ toggle, a bus's has not.
    let record = |label: &str| {
        h.get_all_by_role(Role::Button)
            .filter(|n| {
                n.accesskit_node()
                    .label()
                    .is_some_and(|l| l.contains("Record-Arm"))
            })
            .any(|n| {
                let r = n.rect();
                r.center().x > strip_rect(&h, label).left()
                    && r.center().x < strip_rect(&h, label).right()
            })
    };
    assert!(record("Kanal Lead"));
    assert!(!record(&label));
    let _ = group;
}

#[test]
fn the_mixer_joins_group_tabs_to_their_strips_and_folds_members() {
    use komponist_app::ui_state::DockTab;

    let p = routed();
    let outer = NewBus {
        name: Some("Synths".to_owned()),
        ..NewBus::group(vec![id_of(&p, "Melodie"), id_of(&p, "Keys")])
    };
    let (p, _) = edits::add_bus(&p, outer).unwrap();
    let rhythm = id_of(&p, "Rhythmus");
    let drums = id_of(&p, "Drums");
    let bass = id_of(&p, "Bass");
    let mut snapshots = SnapshotResults::new();
    for lang in [Lang::De, Lang::En] {
        for fullscreen in [false, true] {
            let app = if fullscreen {
                mixer_app(p.clone()).with_lang(lang)
            } else {
                let mut app = app_with(p.clone()).with_lang(lang);
                app.dispatch(Action::Ui(UiAction::SetDockTab(DockTab::Mixer)));
                app
            };
            let mut h = harness(app);
            let tab = |h: &Harness<'_, App>, name: &str| {
                let label = lang.arrangement_group_fold(name, "collapse");
                // In the compact mode the arrangement has a fold button above the mixer.
                h.get_all_by_role_and_label(Role::Button, &label)
                    .map(|node| node.rect())
                    .max_by(|a, b| a.top().total_cmp(&b.top()))
                    .expect("group tab")
            };
            let outer = tab(&h, "Synths");
            let inner = tab(&h, "Melodie");
            let lead = strip_rect(&h, &lang.mixer_strip("Lead"));
            assert!(outer.bottom() <= inner.top());
            assert!(inner.right() >= lead.right());
            let outer_strip = strip_rect(&h, &lang.routing_bus_strip("Synths"));
            assert_eq!(outer.left(), outer_strip.left());
            let hall = strip_rect(&h, &lang.routing_bus_strip("Hall"));
            let fold = tab(&h, "Rhythmus");
            click_at(&mut h, fold.center());
            assert!(h.state().project().track(rhythm).unwrap().folded);
            for name in ["Drums", "Bass"] {
                assert!(
                    h.query_by_role_and_label(Role::Group, &lang.mixer_strip(name))
                        .is_none()
                );
            }
            assert_eq!(
                h.state().project().track(drums).unwrap().output,
                TrackOutput::Bus(rhythm)
            );
            assert_eq!(
                h.state().project().track(bass).unwrap().output,
                TrackOutput::Bus(rhythm)
            );
            assert_eq!(strip_rect(&h, &lang.routing_bus_strip("Hall")), hall);
            let mode = if fullscreen { "fullscreen" } else { "compact" };
            let suffix = if lang == Lang::En { "-en" } else { "" };
            mask_cpu(&mut h);
            h.snapshot(format!("mixer-groups-{mode}{suffix}-1x"));
            snapshots.extend_harness(&mut h);
            h.state_mut().dispatch(Action::Edit(EditAction::Undo));
            h.run_steps(2);
            assert!(!h.state().project().track(rhythm).unwrap().folded);
            strip_rect(&h, &lang.mixer_strip("Drums"));
        }
    }
    snapshots.unwrap();
}

/// A project with one effect bus „Bus 1“ fed by Lead (−6 dB post) and nothing else routed.
fn lead_to_a_bus() -> (Project, TrackId, TrackId) {
    let p = demo_project();
    let lead = id_of(&p, "Lead");
    let (p, bus) = edits::add_bus(&p, NewBus::effect(vec![lead])).unwrap();
    (p, lead, bus)
}

/// Runs the held engine for `frames` and returns the highest peak `track` reached meanwhile.
fn peak_while(h: &mut Harness<'_, App>, track: TrackId, frames: usize) -> f32 {
    let meter = Arc::clone(h.state().engine().track_meter(track).expect("meter"));
    let _ = meter.take();
    assert!(h.state_mut().engine_mut().run_held(frames, &[], 0));
    let (l, r) = meter.take();
    l.max(r)
}

#[test]
fn a_send_drag_is_one_undo_step_and_uses_the_fast_path() {
    let (p, lead, bus) = lead_to_a_bus();
    let mut app = mixer_app(p);
    app.engine_mut().hold_engine().expect("engine held");
    let mut h = harness(app);
    h.state_mut()
        .dispatch(Action::Transport(komponist_app::TransportAction::Locate(
            komponist_model::Tick(9 * BAR),
        )));
    h.state_mut().dispatch(Action::Transport(
        komponist_app::TransportAction::TogglePlay,
    ));
    h.run_steps(2);
    let loud = peak_while(&mut h, bus, 24_000);
    assert!(loud > 0.005, "the bus hears Lead through the send: {loud}");
    let sent = h.state().engine().programs_sent();
    h.state_mut().clear_dispatched();

    // Drag the send to the left end: silent, no recompile while the pointer is down.
    let label = Lang::De.routing_send_on("Bus 1", komponist_model::format::fmt_db(-6.0), "post");
    let row = strip_rect(&h, "Kanal Lead");
    let slider = h
        .get_by_role_and_label(Role::Group, "Kanal Lead")
        .get_by_role_and_label(Role::Slider, &label)
        .rect();
    assert!(row.contains_rect(slider));
    let from = slider.center();
    let to = pos2(from.x - 300.0, from.y);
    press_and_move(&mut h, from, to, Modifiers::NONE);
    assert!(h.state().doc().in_gesture());
    let level = h
        .state()
        .project()
        .track(lead)
        .unwrap()
        .send_to(bus)
        .unwrap()
        .level_db;
    assert!(level < -60.0, "the level followed the pointer: {level}");
    assert_eq!(
        h.state().engine().programs_sent(),
        sent,
        "no recompile during the drag"
    );
    let _ = peak_while(&mut h, bus, 4_800);
    let silent = peak_while(&mut h, bus, 9_600);
    assert!(silent < 1e-4, "the fast path reached the engine: {silent}");

    release(&mut h, to, Modifiers::NONE);
    assert!(!h.state().doc().in_gesture());
    assert_eq!(
        h.state().engine().programs_sent(),
        sent + 1,
        "one compile at the end"
    );
    let begins = edits_of(h.state(), |e| matches!(e, EditAction::BeginGesture { .. }));
    assert_eq!(
        begins,
        [&EditAction::BeginGesture {
            label: "undo-send-level".to_owned()
        }]
    );
    assert_eq!(
        edits_of(h.state(), |e| matches!(e, EditAction::EndGesture)).len(),
        1
    );
    assert!(edits_of(h.state(), |e| matches!(e, EditAction::SetSend { .. })).len() > 1);
    assert_eq!(h.state().undo_text().as_deref(), Some("Send-Pegel"));
    // One undo brings the level back.
    h.state_mut().dispatch(Action::Edit(EditAction::Undo));
    let back = h
        .state()
        .project()
        .track(lead)
        .unwrap()
        .send_to(bus)
        .unwrap()
        .level_db;
    assert_eq!(back, -6.0);
}

#[test]
fn the_send_row_sets_the_default_with_alt_click_and_names_pre_and_post() {
    let mut p = routed();
    let (lead, hall) = (id_of(&p, "Lead"), id_of(&p, "Hall"));
    let id = p.track(lead).unwrap().send_to(hall).unwrap().id;
    p = edits::set_send(&p, id, SendProp::LevelDb(-20.0)).unwrap();
    let mut h = harness(mixer_app(p));
    // Pre: „vor Fader“ in the accessible name, as the proposal's names.
    let label = Lang::De.routing_send_on("Hall", komponist_model::format::fmt_db(-20.0), "pre");
    assert_eq!(label, "Send Hall, \u{2212}20.0 dB, vor Fader");
    let slider = h
        .get_by_role_and_label(Role::Group, "Kanal Lead")
        .get_by_role_and_label(Role::Slider, &label)
        .rect();
    // Alt-click: the default, −6 dB.
    click_with(&mut h, slider.center(), Modifiers::ALT);
    let level = h
        .state()
        .project()
        .track(lead)
        .unwrap()
        .send_to(hall)
        .unwrap()
        .level_db;
    assert_eq!(level, -6.0);
}

#[test]
fn the_pre_post_switch_of_the_inspector_flips_the_tap() {
    let p = routed();
    let (lead, hall) = (id_of(&p, "Lead"), id_of(&p, "Hall"));
    let mut app = app_with(p);
    // The inspector with the browser folded, as this view was laid out.
    app.ui_mut().layout.inspector = true;
    app.ui_mut().layout.sidebar = None;
    select(&mut app, lead);
    let mut h = harness(app);
    let name = Lang::De.routing_send_tap("Lead", "Hall", "pre");
    let chip = h.get_by_role_and_label(Role::Button, &name).rect();
    click_at(&mut h, chip.center());
    let tap = h
        .state()
        .project()
        .track(lead)
        .unwrap()
        .send_to(hall)
        .unwrap()
        .tap;
    assert_eq!(tap, Tap::Post);
    assert_eq!(h.state().undo_text().as_deref(), Some("Send ändern"));
    // And back.
    let name = Lang::De.routing_send_tap("Lead", "Hall", "post");
    let chip = h.get_by_role_and_label(Role::Button, &name).rect();
    click_at(&mut h, chip.center());
    assert_eq!(
        h.state()
            .project()
            .track(lead)
            .unwrap()
            .send_to(hall)
            .unwrap()
            .tap,
        Tap::Pre
    );
}

#[test]
fn the_output_list_offers_only_valid_targets() {
    // Rhythmus (Drums, Bass) outputs to Hall: Hall cannot output to Rhythmus (a loop), nor to
    // itself.
    let p = demo_project();
    let (drums, bass) = (id_of(&p, "Drums"), id_of(&p, "Bass"));
    let (p, group) = edits::add_bus(
        &p,
        NewBus {
            name: Some("Rhythmus".into()),
            ..NewBus::group(vec![drums, bass])
        },
    )
    .unwrap();
    let (p, hall) = edits::add_bus(
        &p,
        NewBus {
            name: Some("Hall".into()),
            ..NewBus::effect(vec![drums])
        },
    )
    .unwrap();
    let p = edits::set_output(&p, &[group], TrackOutput::Bus(hall)).unwrap();
    let rows = komponist_app::views::routing::output_targets(Lang::De, &p, hall);
    let blocked: Vec<&str> = rows
        .iter()
        .filter(|r| r.blocked.is_some())
        .map(|r| r.label.as_str())
        .collect();
    assert_eq!(blocked, ["Rhythmus", "Hall"]);
    assert_eq!(rows[0].label, "Master");
    assert!(rows[0].blocked.is_none());

    let mut h = harness(mixer_app(p));
    let button = h
        .get_by_role_and_label(Role::Group, &Lang::De.routing_bus_strip("Hall"))
        .get_by_role_and_label(Role::Button, &Lang::De.routing_output_name("Master"))
        .rect();
    click_at(&mut h, button.center());
    let item = |h: &Harness<'_, App>, label: &str| {
        h.get_by_role_and_label(Role::MenuItemRadio, label)
            .accesskit_node()
            .is_disabled()
    };
    assert!(!item(&h, "Master"));
    assert!(
        item(&h, &Lang::De.routing_blocked("Rhythmus")),
        "the loop is greyed"
    );
    assert!(
        item(&h, &Lang::De.routing_blocked("Hall")),
        "so is the bus itself"
    );
    h.get_by_role_and_label(Role::MenuItem, de::ROUTING_NEW_BUS);
    h.get_by_role_and_label(Role::MenuItem, de::ROUTING_NEW_GROUP);
    // Choosing the greyed row does nothing.
    h.state_mut().clear_dispatched();
    let blocked = h
        .get_by_role_and_label(Role::MenuItemRadio, &Lang::De.routing_blocked("Rhythmus"))
        .rect();
    click_at(&mut h, blocked.center());
    assert!(edits_of(h.state(), |e| matches!(e, EditAction::SetOutput { .. })).is_empty());
    assert_eq!(
        h.state().project().track(hall).unwrap().output,
        TrackOutput::Master
    );
}

#[test]
fn choosing_an_output_routes_the_track_into_the_group() {
    let p = routed();
    let (pad, rhythmus) = (id_of(&p, "Pad"), id_of(&p, "Rhythmus"));
    let mut h = harness(mixer_app(p));
    let button = h
        .get_by_role_and_label(Role::Group, "Kanal Pad")
        .get_by_role_and_label(Role::Button, &Lang::De.routing_output_name("Master"))
        .rect();
    click_at(&mut h, button.center());
    let rhythmus_row = h
        .get_by_role_and_label(Role::MenuItemRadio, "Rhythmus")
        .rect();
    click_at(&mut h, rhythmus_row.center());
    assert_eq!(
        h.state().project().track(pad).unwrap().output,
        TrackOutput::Bus(rhythmus)
    );
    assert_eq!(routing::group_of(h.state().project(), pad), Some(rhythmus));
}

// ------------------------------------------------------------------------------------------------
// Solo follows the signal path

#[test]
fn solo_of_a_member_keeps_the_group_audible_through_the_gate_table() {
    let p = routed();
    let (drums, pad) = (id_of(&p, "Drums"), id_of(&p, "Pad"));
    let group = id_of(&p, "Rhythmus");
    let mut app = app_with(p);
    let mut h = {
        let mut h = harness(mixer_app_from(&mut app));
        h.run_steps(2);
        h
    };
    h.state_mut()
        .dispatch(Action::Edit(EditAction::SetTrackProp {
            tracks: vec![drums],
            prop: komponist_model::edits::TrackProp::Channel(
                komponist_model::edits::ChannelProp::Solo(true),
            ),
        }));
    h.run_steps(3);
    // The engine's table: the group's output is open, Pad's is not.
    let program = h.state().engine().program().expect("a program");
    let index = |t: TrackId| program.tracks.iter().position(|x| x.id == t).unwrap();
    let (group_i, pad_i, drums_i) = (index(group), index(pad), index(drums));
    let Some(komponist_engine::Command::SetGates(table)) =
        h.state().engine().gates(h.state().project())
    else {
        panic!("a gate table");
    };
    assert!(table.output_open(drums_i), "the soloed member");
    assert!(
        table.output_open(group_i),
        "the group it feeds stays audible"
    );
    assert!(!table.output_open(pad_i), "Pad is solo-muted");
    // The mixer says the same: the group strip is not dimmed, Pad's is (stumm durch Solo).
    let strips = komponist_app::views::mixer::model::strips(
        Lang::De,
        h.state().project(),
        &Default::default(),
        h.state().engine().host(),
    );
    let by = |name: &str| strips.iter().find(|s| s.name == name).unwrap();
    assert!(!by("Rhythmus").dim && !by("Rhythmus").implied);
    assert!(by("Pad").implied);
    assert!(by("Melodie").implied, "a group that is not on the path");
    assert!(
        by("Rhythmus").follows_solo,
        "its S shows that it only follows"
    );
}

fn mixer_app_from(app: &mut App) -> App {
    let project = (**app.project()).clone();
    mixer_app(project)
}

// ------------------------------------------------------------------------------------------------
// The new-track dialog

#[test]
fn the_new_track_dialog_creates_a_bus() {
    let mut app = app_with(demo_project());
    app.dispatch(Action::Ui(UiAction::OpenNewTrackDialog));
    let mut h = harness(app);
    assert!(
        h.query_by_role_and_label(Role::ListBox, "Instrument")
            .is_some(),
        "a MIDI track has an instrument list"
    );
    let bus = h.get_by_role_and_label(Role::RadioButton, "Bus").rect();
    click_at(&mut h, bus.center());
    assert!(
        h.query_by_role_and_label(Role::ListBox, "Instrument")
            .is_none(),
        "the instrument picker is hidden for a bus"
    );
    dialog_snapshot(&mut h, "routing-new-bus-dialog-1x").unwrap();
    let create = h.get_by_role_and_label(Role::Button, "Anlegen").rect();
    click_at(&mut h, create.center());
    let p = h.state().project();
    assert_eq!(p.tracks.len(), 7);
    let bus = p.tracks.last().unwrap();
    assert!(bus.is_bus() && !bus.folder);
    assert_eq!(bus.name, "Bus 1");
    assert!(bus.channel.devices.is_empty());
    assert_eq!(h.state().undo_text().as_deref(), Some("Bus anlegen"));
}

// ------------------------------------------------------------------------------------------------
// Snapshots next to the mockups

#[test]
fn the_dock_mixer_shows_devices_and_leaves_routing_to_the_fullscreen_mixer() {
    let p = routed();
    let lead = id_of(&p, "Lead");
    let mut app = app_with(p);
    select(&mut app, lead);
    app.dispatch(Action::Ui(UiAction::SetDockTab(
        komponist_app::ui_state::DockTab::Mixer,
    )));
    let mut h = harness(app);
    let name = Lang::De.mixer_strip("Lead");
    let strip = h.get_by_role_and_label(Role::Group, &name);
    strip.get_by_role_and_label(Role::Button, &Lang::De.mixer_device_chain("Lead"));
    assert!(
        strip
            .query_by_role_and_label(Role::Label, de::ROUTING_SENDS)
            .is_none()
    );
    assert!(
        strip
            .query_by_role_and_label(Role::Button, &Lang::De.routing_output_name("Melodie"))
            .is_none()
    );
    mask_cpu(&mut h);
    h.snapshot("routing-dock-1x");
}

#[test]
fn extra_sends_reveal_the_tracks_inspector() {
    let mut p = routed();
    let lead = id_of(&p, "Lead");
    let mut last_bus = TrackId(0);
    for _ in 0..2 {
        (p, last_bus) = edits::add_bus(&p, NewBus::effect(vec![lead])).unwrap();
    }
    let hidden = p.track(last_bus).unwrap().name.clone();
    let mut app = mixer_app(p);
    select(&mut app, lead);
    let mut h = harness(app);
    let name = Lang::De.mixer_strip("Lead");
    let lead_strip = h.get_by_role_and_label(Role::Group, &name);
    let send = Lang::De.routing_send_on(&hidden, "−6.0", "post");
    assert!(
        lead_strip
            .query_by_role_and_label(Role::Slider, &send)
            .is_none()
    );
    let more = lead_strip
        .get_by_role_and_label(Role::Button, &Lang::De.mixer_more_sends(2))
        .rect();
    click_at(&mut h, more.center());
    assert!(h.state().ui().selection.tracks.contains(&lead));
    h.get_by_role_and_label(Role::Slider, &send);
}

#[test]
fn the_inspector_shows_the_routing_section() {
    let p = routed();
    let lead = id_of(&p, "Lead");
    let mut app = app_with(p);
    // The inspector with the browser folded, as this view was laid out.
    app.ui_mut().layout.inspector = true;
    app.ui_mut().layout.sidebar = None;
    select(&mut app, lead);
    let mut h = harness(app);
    h.get_by_role_and_label(Role::Group, de::INSPECTOR_GROUP_SIGNAL_PATH);
    h.get_by_role_and_label(Role::Button, &Lang::De.routing_output_name("Melodie"));
    h.get_by_role_and_label(
        Role::Slider,
        &Lang::De.routing_send_on("Hall", komponist_model::format::fmt_db(-6.0), "pre"),
    );
    mask_cpu(&mut h);
    h.snapshot("routing-inspector-1x");
}

#[test]
fn the_inspector_of_a_bus_lists_its_inputs() {
    let p = routed();
    let hall = id_of(&p, "Hall");
    let mut app = app_with(p);
    // The inspector with the browser folded, as this view was laid out.
    app.ui_mut().layout.inspector = true;
    app.ui_mut().layout.sidebar = None;
    select(&mut app, hall);
    let mut h = harness(app);
    h.get_by_role_and_label(Role::Group, "Bus");
    h.get_by_role_and_label(Role::Label, "Eingänge (3 Sends)");
    h.get_by_role_and_label(Role::Button, "Eingang Lead, \u{2212}6.0 dB pre");
    mask_cpu(&mut h);
    h.snapshot("routing-inspector-bus-1x");
    // A click on an input selects its track.
    let input = h
        .get_by_role_and_label(Role::Button, "Eingang Drums, \u{2212}10.0 dB")
        .rect();
    click_at(&mut h, input.center());
    let drums = id_of(h.state().project(), "Drums");
    assert!(h.state().ui().selection.tracks.contains(&drums));
}

#[test]
fn the_track_context_menu() {
    let p = routed();
    let lead = id_of(&p, "Lead");
    let mut app = app_with(p);
    select(&mut app, lead);
    let mut h = harness(app);
    let at = header_grip(&h, "Pad");
    right_click(&mut h, at);
    for label in [
        de::ROUTING_RENAME,
        de::ROUTING_GROUP_TRACKS,
        de::ROUTING_SEND_TO_NEW_BUS,
        de::ROUTING_SEND_TO,
        de::ROUTING_OUTPUT_TO,
    ] {
        h.get_by_role_and_label(Role::MenuItem, label);
    }
    let trigger = header_rect(&h, "Pad");
    popup_snapshot(&mut h, "routing-context-menu-1x", trigger).unwrap();
}

#[test]
fn a_project_without_buses_has_the_send_area_but_no_bus_furniture() {
    // The routing section and the send area are there (owner, 2026-11-15); the label band over
    // the effect buses needs an effect bus.
    let mut app = app_with(demo_project());
    // The inspector with the browser folded, as this view was laid out.
    app.ui_mut().layout.inspector = true;
    app.ui_mut().layout.sidebar = None;
    let lead = id_of(app.project(), "Lead");
    select(&mut app, lead);
    let h = harness(app);
    h.get_by_role_and_label(Role::Group, de::INSPECTOR_GROUP_SIGNAL_PATH);
    h.get_by_role_and_label(Role::Button, &Lang::De.routing_output_name("Master"));
    plus_of(&h, "Lead");
    let mut app = mixer_app(demo_project());
    select(&mut app, lead);
    let h = harness(app);
    plus_of(&h, "Lead");
    assert!(
        h.query_by_role_and_label(Role::Label, de::MIXER_EFFECT_BUSES)
            .is_none()
    );
}

/// The „+“ of `track`'s send list; with the mixer and the inspector open the left one (the
/// mixer's).
fn plus_of(h: &Harness<'_, App>, track: &str) -> Rect {
    h.get_all_by_role_and_label(Role::Button, &Lang::De.routing_add_send_name(track))
        .map(|n| n.rect())
        .min_by(|a, b| a.left().total_cmp(&b.left()))
        .expect("a „+“")
}

/// The first bus without a menu: „+“ offers only „Neuer Effekt-Bus“; it creates the bus and a
/// send at −6 dB post in one undo step.
fn first_bus_through_the_plus(mut h: Harness<'static, App>, lead: TrackId) {
    let plus = plus_of(&h, "Lead");
    click_at(&mut h, plus.center());
    assert!(
        h.query_all_by_role(Role::MenuItemRadio).next().is_none(),
        "no bus to list"
    );
    let item = h
        .get_by_role_and_label(Role::MenuItem, de::ROUTING_NEW_EFFECT_BUS)
        .rect();
    let before = h.state().project().tracks.len();
    click_at(&mut h, item.center());
    let p = h.state().project();
    let bus = p.tracks.iter().find(|t| t.is_bus()).expect("a bus");
    assert!(!bus.folder);
    let send = p.track(lead).unwrap().send_to(bus.id).expect("a send");
    assert_eq!(
        (send.level_db, send.tap, send.enabled),
        (-6.0, Tap::Post, true)
    );
    h.state_mut().dispatch(Action::Edit(EditAction::Undo));
    assert_eq!(h.state().project().tracks.len(), before);
    assert!(h.state().project().track(lead).unwrap().sends.is_empty());
}

#[test]
fn the_first_bus_comes_from_the_plus_in_the_mixer() {
    let mut app = mixer_app(demo_project());
    let lead = id_of(app.project(), "Lead");
    select(&mut app, lead);
    first_bus_through_the_plus(harness(app), lead);
}

#[test]
fn the_first_bus_comes_from_the_plus_in_the_inspector() {
    let mut app = app_with(demo_project());
    // The inspector with the browser folded, as this view was laid out.
    app.ui_mut().layout.inspector = true;
    app.ui_mut().layout.sidebar = None;
    let lead = id_of(app.project(), "Lead");
    select(&mut app, lead);
    first_bus_through_the_plus(harness(app), lead);
}

#[test]
fn the_plus_lists_the_buses_and_the_new_bus_below() {
    let p = routed();
    let pad = id_of(&p, "Pad");
    let mut app = app_with(p);
    // The inspector with the browser folded, as this view was laid out.
    app.ui_mut().layout.inspector = true;
    app.ui_mut().layout.sidebar = None;
    select(&mut app, pad);
    let mut h = harness(app);
    let plus = h
        .get_by_role_and_label(Role::Button, &Lang::De.routing_add_send_name("Pad"))
        .rect();
    click_at(&mut h, plus.center());
    h.get_by_role_and_label(Role::MenuItemRadio, "Delay");
    h.get_by_role_and_label(Role::MenuItem, de::ROUTING_NEW_EFFECT_BUS);
}
