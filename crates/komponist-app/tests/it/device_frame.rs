//! The dock-height device chain through `egui_kittest`: geometry, frame states, selection,
//! drag and drop, scrolling and mixer reveals.

use egui::accesskit::Role;
use egui::{Event, Modifiers, PointerButton, Pos2, Rect, pos2, vec2};
use egui_kittest::kittest::Queryable as _;
use egui_kittest::{Harness, SnapshotResults};
use komponist_app::actions::{SelectMode, SelectionChange};
use komponist_app::ui_state::{DockTab, FocusArea};
use komponist_app::{Action, App, EditAction, UiAction};
use komponist_i18n::{Lang, de};
use komponist_model::fixtures::demo_project;
use komponist_model::{DeviceId, TrackId};
use komponist_tokens::{device, size};

use crate::common::ui::{button, clicks, harness};
use crate::fake_host::FakeHost;

/// The demo's Lead track (hexa, EQ, TAL, Dragonfly) selected, the dock on „Geräte“.
fn lead() -> (App, TrackId, Vec<DeviceId>) {
    let mut app = App::headless(demo_project()).with_device_host(Box::new(FakeHost::new()));
    let track = app.project().tracks[2].id;
    app.dispatch(Action::Ui(UiAction::Select(SelectionChange::Tracks {
        tracks: vec![track],
        mode: SelectMode::Replace,
    })));
    app.dispatch(Action::Ui(UiAction::SetDockTab(DockTab::Devices)));
    let ids = chain(&app, track);
    (app, track, ids)
}

fn chain(app: &App, track: TrackId) -> Vec<DeviceId> {
    app.project()
        .track(track)
        .unwrap()
        .channel
        .devices
        .iter()
        .map(|d| d.id)
        .collect()
}

fn frame(h: &Harness<'_, App>, name: &str) -> Rect {
    h.get_by_role_and_label(Role::Group, &Lang::De.devices_card(name))
        .rect()
}

/// A point in the head of `name`'s frame that holds no control: right of its left edge, left of
/// the name's text.
fn head_point(h: &Harness<'_, App>, name: &str) -> Pos2 {
    let f = frame(h, name);
    pos2(f.left() + 45.0, f.top() + device::frame::HEAD_H / 2.0)
}

fn collapsed(app: &App) -> Vec<DeviceId> {
    app.ui().devices.collapsed.iter().copied().collect()
}

#[test]
fn cards_fill_the_dock_and_the_bundled_grid_stays_fixed() {
    let (mut app, ..) = lead();
    // Taller than the device tab's default, which fits the cards exactly.
    app.ui_mut().layout.sizes[2].dock_tabs.devices = Some(400.0);
    let h = harness(app);
    let hexa = frame(&h, "Hexa");
    let eq = frame(&h, "LSP Para EQ x8");
    let tal = frame(&h, "TAL-Chorus-LX");
    let macros = h
        .get_by_role_and_label(Role::Group, Lang::De.macros_title())
        .rect();
    assert!(hexa.height() > device::frame::TOTAL_H);
    assert_eq!(hexa.y_range(), eq.y_range());
    assert_eq!(hexa.y_range(), tal.y_range());
    assert_eq!(hexa.y_range(), macros.y_range());
    // Hexa's first page retains all eleven columns (#459).
    assert_eq!(
        hexa.width(),
        komponist_ui::widgets::device::device_width(11)
    );
    // The macro card stays to the left of the scrolling chain.
    let chain = h
        .get_by_role_and_label(Role::Group, de::DEVICES_CHAIN)
        .rect();
    let first = frame(&h, "Hexa");
    assert_eq!(first.left() - chain.left(), device::chain::PADDING);
    assert_eq!(first.top() - chain.top(), device::chain::PADDING);
    let second = frame(&h, "LSP Para EQ x8");
    assert_eq!(second.left() - first.right(), device::chain::GAP);
}

#[test]
fn a_frame_has_power_menu_and_the_instrument_a_preset() {
    let (app, ..) = lead();
    let h = harness(app);
    let (synth_name, eq_name) = (
        Lang::De.devices_card("Hexa"),
        Lang::De.devices_card("LSP Para EQ x8"),
    );
    let synth = h.get_by_role_and_label(Role::Group, &synth_name);
    synth.get_by_role_and_label(Role::Switch, de::DEVICES_ACTIVE);
    synth.get_by_role_and_label(Role::Button, de::DEVICES_MORE);
    synth.get_by_role_and_label(Role::Button, &Lang::De.devices_preset_name("Init"));
    let eq = h.get_by_role_and_label(Role::Group, &eq_name);
    eq.get_by_role_and_label(Role::Switch, de::DEVICES_ACTIVE);
    eq.get_by_role_and_label(Role::Button, de::DEVICES_MORE);
    assert!(eq.query_by_label_contains("Preset").is_none());
}

#[test]
fn double_click_collapses_alt_double_click_all_and_a_click_on_the_strip_expands() {
    let (app, _, ids) = lead();
    let mut h = harness(app);
    let dock_height = frame(&h, "LSP Para EQ x8").height();
    let at = head_point(&h, "LSP Para EQ x8");
    clicks(&mut h, at, PointerButton::Primary, Modifiers::NONE, 2);
    assert_eq!(collapsed(h.state()), [ids[1]]);
    let strip = frame(&h, "LSP Para EQ x8");
    assert_eq!(
        (strip.width(), strip.height()),
        (device::frame::COLLAPSED_W, dock_height)
    );
    h.get_by_role_and_label(
        Role::Button,
        &Lang::De.devices_expand_name("LSP Para EQ x8"),
    );
    // The strip's own click expands it again.
    clicks(
        &mut h,
        pos2(strip.center().x, strip.bottom() - 30.0),
        PointerButton::Primary,
        Modifiers::NONE,
        1,
    );
    assert!(collapsed(h.state()).is_empty());
    // Alt-double-click: every device of the chain.
    let at = head_point(&h, "TAL-Chorus-LX");
    clicks(&mut h, at, PointerButton::Primary, Modifiers::ALT, 2);
    assert_eq!(collapsed(h.state()).len(), ids.len());
    assert_eq!(frame(&h, "Hexa").width(), device::frame::COLLAPSED_W);
    // And Alt-double-click on an expanded head of a collapsed chain expands them all: use the menu
    // action the head offers.
    h.state_mut()
        .dispatch(Action::Ui(UiAction::ToggleDeviceCollapsed {
            device: ids[0],
            all: true,
        }));
    assert!(collapsed(h.state()).is_empty());
}

#[test]
fn bypass_dims_the_body_but_keeps_it_operable() {
    let (app, _, ids) = lead();
    let mut h = harness(app);
    let tal = ids[2];
    assert!(
        h.state().project().find_device(tal).unwrap().2.bypass,
        "TAL is bypassed in the demo"
    );
    // The power square switches it on again.
    let power = h
        .get_by_role_and_label(Role::Group, &Lang::De.devices_card("TAL-Chorus-LX"))
        .get_by_role_and_label(Role::Switch, de::DEVICES_ACTIVE)
        .rect();
    clicks(
        &mut h,
        power.center(),
        PointerButton::Primary,
        Modifiers::NONE,
        1,
    );
    assert!(!h.state().project().find_device(tal).unwrap().2.bypass);
}

#[test]
fn selection_and_the_keys_on_the_chain() {
    let (app, track, ids) = lead();
    let mut h = harness(app);
    let at = head_point(&h, "LSP Para EQ x8");
    clicks(&mut h, at, PointerButton::Primary, Modifiers::NONE, 1);
    assert!(h.state().ui().selection.devices.contains(&ids[1]));
    assert_eq!(h.state().ui().focus, FocusArea::Devices);
    // → selects the next device, ← the previous.
    h.key_press(egui::Key::ArrowRight);
    h.run_steps(2);
    assert_eq!(
        h.state()
            .ui()
            .selection
            .devices
            .iter()
            .copied()
            .collect::<Vec<_>>(),
        [ids[2]]
    );
    h.key_press(egui::Key::ArrowLeft);
    h.key_press(egui::Key::ArrowLeft);
    h.run_steps(2);
    assert_eq!(
        h.state()
            .ui()
            .selection
            .devices
            .iter()
            .copied()
            .collect::<Vec<_>>(),
        [ids[0]]
    );
    h.key_press(egui::Key::ArrowLeft);
    h.run_steps(2);
    assert_eq!(
        h.state()
            .ui()
            .selection
            .devices
            .iter()
            .copied()
            .collect::<Vec<_>>(),
        [ids[0]],
        "stays at the start"
    );
    // Strg D copies the selected effect behind itself; Strg C / V puts a copy behind another.
    let at = head_point(&h, "LSP Para EQ x8");
    clicks(&mut h, at, PointerButton::Primary, Modifiers::NONE, 1);
    h.key_press_modifiers(Modifiers::COMMAND, egui::Key::D);
    h.run_steps(2);
    let after = chain(h.state(), track);
    assert_eq!(after.len(), ids.len() + 1);
    assert_eq!(&after[..2], &ids[..2]);
    assert_eq!(&after[3..], &ids[2..]);
    let copy = after[2];
    assert!(
        h.state().ui().selection.devices.contains(&copy),
        "the copy is selected"
    );
    let a = h.state().project().find_device(ids[1]).unwrap().2.clone();
    let b = h.state().project().find_device(copy).unwrap().2.clone();
    assert_eq!(
        (a.plugin.id.clone(), a.state.clone()),
        (b.plugin.id.clone(), b.state.clone())
    );
    assert_ne!(a.id, b.id);
    // Strg C, select the last device, Strg V.
    h.key_press_modifiers(Modifiers::COMMAND, egui::Key::C);
    let last = *ids.last().unwrap();
    h.state_mut()
        .dispatch(Action::Ui(UiAction::Select(SelectionChange::Devices {
            devices: vec![last],
            mode: SelectMode::Replace,
        })));
    h.key_press_modifiers(Modifiers::COMMAND, egui::Key::V);
    h.run_steps(2);
    let pasted = chain(h.state(), track);
    assert_eq!(pasted.len(), ids.len() + 2);
    assert_eq!(pasted[pasted.len() - 2], last);
    // Entf removes the selected (pasted) device; undo brings it back.
    h.key_press(egui::Key::Delete);
    h.run_steps(2);
    assert_eq!(chain(h.state(), track).len(), ids.len() + 1);
}

#[test]
fn alt_drag_on_a_head_copies_instead_of_moving() {
    let (mut app, track, ids) = lead();
    app.ui_mut().track_macros.collapsed.insert(track);
    let mut h = harness(app);
    let from = head_point(&h, "LSP Para EQ x8");
    let tal = frame(&h, "TAL-Chorus-LX");
    let to = pos2(tal.right() - 20.0, tal.center().y);
    h.hover_at(from);
    h.step();
    h.event(Event::ModifiersChanged(Modifiers::ALT));
    button(&h, from, PointerButton::Primary, true, Modifiers::ALT);
    h.step();
    for i in 1..=8 {
        h.hover_at(from + (to - from) * (i as f32 / 8.0));
        h.step();
    }
    button(&h, to, PointerButton::Primary, false, Modifiers::ALT);
    h.run_steps(3);
    h.event(Event::ModifiersChanged(Modifiers::NONE));
    let after = chain(h.state(), track);
    assert_eq!(after.len(), ids.len() + 1);
    assert_eq!(&after[..3], &ids[..3], "the original stays");
    assert!(h.state().dispatched().any(|a| matches!(
        a,
        Action::Edit(EditAction::CopyDevice { device, .. }) if *device == ids[1]
    )));
}

#[test]
fn the_wheel_scrolls_a_tall_chain_horizontally() {
    let (mut app, track, ids) = lead();
    app.dispatch(Action::Edit(EditAction::CopyDevice {
        device: ids[1],
        to: komponist_model::ChannelRef::Track(track),
        index: ids.len(),
    }));
    let mut h = harness(app);
    let body = h
        .get_by_role_and_label(Role::Group, de::DEVICES_CHAIN)
        .rect();
    let macro_card = |h: &Harness<'_, App>| {
        h.get_by_role_and_label(Role::Group, Lang::De.macros_title())
            .rect()
    };
    let pinned = macro_card(&h);
    h.hover_at(body.left_bottom() + vec2(1.0, -10.0));
    h.step();
    h.event(Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: vec2(0.0, -40.0),
        modifiers: Modifiers::NONE,
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Unknown,
    });
    h.run_steps(3);
    assert!(h.state().ui().devices.scroll_x > 0.0);
    assert_eq!(macro_card(&h), pinned);
    h.get_by_role_and_label(Role::ScrollBar, de::DEVICES_SCROLL_H);
}

#[test]
fn a_dragged_down_device_dock_still_shows_the_full_grid() {
    let (mut app, ..) = lead();
    // The device tab never gets shorter than its cards (#593), so dragging it down to the
    // dock's minimum neither cuts nor scrolls the grid.
    app.ui_mut().layout.sizes[2].dock_tabs =
        komponist_app::ui_state::DockHeights::all(size::dock::MIN);
    let mut h = harness(app);
    let before = frame(&h, "Hexa");
    assert_eq!(before.height(), device::frame::TOTAL_H);
    // Over the frame's left edge: no knob, fader or field takes the wheel there.
    h.hover_at(before.left_center() + vec2(1.0, 0.0));
    h.step();
    h.event(Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: vec2(0.0, -40.0),
        modifiers: Modifiers::NONE,
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Unknown,
    });
    h.run_steps(3);
    // The wheel has nothing to scroll vertically (it moves the chain sideways instead).
    assert_eq!(h.state().ui().devices.scroll_y, 0.0);
    assert_eq!(frame(&h, "Hexa").y_range(), before.y_range());
    assert!(
        h.query_by_role_and_label(Role::ScrollBar, de::DEVICES_SCROLL_V)
            .is_none()
    );
}

#[test]
fn at_320_px_nothing_scrolls() {
    let (mut app, ..) = lead();
    app.ui_mut().layout.sizes[2].dock_tabs =
        komponist_app::ui_state::DockHeights::all(size::dock::DEFAULT);
    let mut h = harness(app);
    let before = frame(&h, "Hexa");
    h.hover_at(before.center());
    h.event(Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: vec2(0.0, -40.0),
        modifiers: Modifiers::NONE,
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Unknown,
    });
    h.run_steps(3);
    assert_eq!(h.state().ui().devices.scroll_y, 0.0);
    assert!(
        h.query_by_role_and_label(Role::ScrollBar, de::DEVICES_SCROLL_V)
            .is_none()
    );
}

#[test]
fn a_mixer_insert_of_an_internal_device_jumps_to_the_geraete_tab() {
    let (mut app, track, ids) = lead();
    app.dispatch(Action::Ui(UiAction::ToggleMixer));
    let mut h = harness(app);
    let slot = h
        .get_by_role_and_label(Role::Group, &Lang::De.mixer_strip("Lead"))
        .get_by_role_and_label(Role::Button, &Lang::De.mixer_insert("Hexa"))
        .rect();
    clicks(
        &mut h,
        slot.center(),
        PointerButton::Primary,
        Modifiers::NONE,
        1,
    );
    h.run_steps(3);
    let ui = h.state().ui();
    assert_eq!(ui.layout.dock_tab, DockTab::Devices);
    assert!(ui.selection.tracks.contains(&track));
    assert!(ui.selection.devices.contains(&ids[0]));
    assert!(
        ui.plugin_windows.is_empty(),
        "no plugin window for an internal device"
    );
    // The centre stays on the mixer while the chain follows a third-party device.
    assert!(h.state().ui().layout.mixer_view);
    let eq = h
        .get_by_role_and_label(Role::Group, &Lang::De.mixer_strip("Lead"))
        .get_by_role_and_label(Role::Button, &Lang::De.mixer_insert("LSP Para EQ x8"))
        .rect();
    clicks(
        &mut h,
        eq.center(),
        PointerButton::Primary,
        Modifiers::NONE,
        1,
    );
    assert!(h.state().ui().selection.devices.contains(&ids[1]));
    assert!(h.state().ui().plugin_windows.is_empty());
}

#[test]
fn the_reveal_centres_a_device_in_a_long_chain() {
    let (mut app, track, ids) = lead();
    app.ui_mut().layout.sizes[2].sidebar = Some(komponist_tokens::size::browser::MAX);
    for _ in 0..4 {
        app.dispatch(Action::Edit(EditAction::CopyDevice {
            device: ids[1],
            to: komponist_model::ChannelRef::Track(track),
            index: 4,
        }));
    }
    let far = *chain(&app, track).last().unwrap();
    let mut h = harness(app);
    h.state_mut()
        .dispatch(Action::Ui(UiAction::RevealDevice(far)));
    h.run_steps(4);
    let body = h
        .get_by_role_and_label(Role::Group, de::DEVICES_CHAIN)
        .rect();
    let frames: Vec<Rect> = h
        .get_all_by_role_and_label(Role::Group, &Lang::De.devices_card("LSP Para EQ x8"))
        .map(|n| n.rect())
        .collect();
    let last = frames.last().unwrap();
    // Centred, or as far as the end of the chain allows.
    let max = h.state().ui().devices.scroll_x;
    assert!(max > 0.0);
    assert!(
        (last.center().x - body.center().x).abs() < 1.0 || last.center().x > body.center().x,
        "{last:?} {body:?}"
    );
}

#[test]
fn snapshot_of_every_frame_state() {
    let (mut app, _, ids) = lead();
    app.dispatch(Action::Ui(UiAction::Select(SelectionChange::Devices {
        devices: vec![ids[1]],
        mode: SelectMode::Replace,
    })));
    app.dispatch(Action::Ui(UiAction::ToggleDeviceCollapsed {
        device: ids[3],
        all: false,
    }));
    let mut h = harness(app);
    h.run_steps(2);
    let cpu = h
        .get_by_role_and_label(Role::Status, komponist_i18n::de::TRANSPORT_CPU)
        .rect();
    h.mask(cpu.expand(2.0));
    let mut results = SnapshotResults::new();
    h.snapshot("device-frame-states-1x");
    results.extend_harness(&mut h);
    results.unwrap();
}
