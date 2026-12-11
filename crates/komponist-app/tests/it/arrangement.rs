//! The arrangement (WP-40) through `egui_kittest` in the whole app: one test per row of the
//! design system's `ix.header` and `ix.clip` (and the ruler, zoom, S10 and drop rows), the
//! snapshot of the demo project next to S01, and the frame time with 200 clips / 10 000 notes.

use std::sync::Arc;

use egui::accesskit::Role;
use egui::{Event, Modifiers, PointerButton, Pos2, Rect, pos2, vec2};
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use egui_kittest::{Harness, SnapshotResults};
use komponist_app::actions::{SelectMode, SelectionChange};
use komponist_app::ui_state::FocusArea;
use komponist_app::{Action, App, EditAction, TransportAction, UiAction};
use komponist_i18n::{Lang, de};
use komponist_model::fixtures::demo_project;
use komponist_model::{
    ClipId, Device, DeviceId, DeviceRole, Meter, PluginRef, Project, Tick, TickRange, TrackId,
};
use komponist_processor::Processor;
use komponist_session::device_host::{
    AssetHost, DevicePresentationHost, DeviceStateHost, OfflineRenderHost, ParameterHost,
    PluginCatalogHost, PluginHost, PluginWindowHost, PresetHost, ProcessorHost,
};

use crate::common::song_with_shipped_instruments;
use crate::common::ui::{
    button, click_at, click_with, double_click, drag, drag_with, harness, harness_at, right_click,
    run_until,
};
use komponist_plugins::{DeviceStatus, PluginManagerEvent, ProcessorSetup};

/// The reference screens show external instruments as installed, even without those bundles.
struct AllInstalled(PluginHost);

impl ProcessorHost for AllInstalled {
    fn create_processor(
        &mut self,
        device: &Device,
        setup: ProcessorSetup,
    ) -> Option<Box<dyn Processor>> {
        self.0.create_processor(device, setup)
    }

    fn release(&mut self, device: DeviceId) {
        self.0.release(device);
    }

    fn status(&self, _device: DeviceId) -> DeviceStatus {
        DeviceStatus::Ok
    }

    fn latency(&self, device: DeviceId) -> u32 {
        self.0.latency(device)
    }

    fn poll(&mut self) -> Vec<PluginManagerEvent> {
        self.0.poll()
    }
}

impl ParameterHost for AllInstalled {}

impl DeviceStateHost for AllInstalled {}

impl PluginCatalogHost for AllInstalled {
    fn role(&self, plugin: &komponist_model::PluginRef) -> Option<DeviceRole> {
        self.0.role(plugin)
    }

    fn catalog(&self) -> &komponist_plugins::Catalog {
        self.0.catalog()
    }

    fn missing_plugins(&self, _project: &Project) -> Vec<komponist_plugins::MissingPlugin> {
        Vec::new()
    }
}

impl PresetHost for AllInstalled {}

impl AssetHost for AllInstalled {}

impl OfflineRenderHost for AllInstalled {}

impl PluginWindowHost for AllInstalled {}

impl DevicePresentationHost for AllInstalled {}

fn hexa(app: &App) -> PluginRef {
    crate::common::shipped_plugin(app.engine().host(), "org.klang-studio.komponist.hexa")
        .expect("build the Hexa fixture with scripts/build-test-plugins.sh")
}

fn demo() -> App {
    App::headless(song_with_shipped_instruments(
        &komponist_session::device_host::PluginHost::headless_fixture(),
    ))
}

fn project(h: &Harness<'_, App>) -> Project {
    Project::clone(h.state().project())
}

fn track_id(h: &Harness<'_, App>, i: usize) -> TrackId {
    h.state().project().tracks[i].id
}

fn clip_id(h: &Harness<'_, App>, track: usize, clip: usize) -> ClipId {
    h.state().project().tracks[track].clips[clip].id
}

/// The rect of the node with `role` and `label`.
/// The rect of the node with `role` and `label`. The piano roll in the dock has its own ruler
/// ("Lineal") and grid dropdown ("Raster"): of several matches, the arrangement's is the topmost.
fn rect_of(h: &Harness<'_, App>, role: Role, label: &str) -> Rect {
    h.get_all_by_role_and_label(role, label)
        .map(|n| n.rect())
        .min_by(|a, b| a.top().total_cmp(&b.top()))
        .expect("node")
}

/// The value of the arrangement's node with `role` and `label` (topmost of several).
fn value_of(h: &Harness<'_, App>, role: Role, label: &str) -> Option<String> {
    h.get_all_by_role_and_label(role, label)
        .min_by(|a, b| a.rect().top().total_cmp(&b.rect().top()))
        .and_then(|n| n.value())
}

fn clip_rect(h: &Harness<'_, App>, label: &str) -> Rect {
    rect_of(h, Role::GridCell, label)
}

fn header_rect(h: &Harness<'_, App>, label: &str) -> Rect {
    rect_of(h, Role::Row, label)
}

/// Screen x of `tick` in the arrangement (from the ruler: bar 1 starts at its left edge).
fn x_of(h: &Harness<'_, App>, tick: Tick) -> f32 {
    let ruler = rect_of(h, Role::Slider, de::A11Y_RULER);
    let v = h.state().ui().arrangement;
    let ppt = v.px_per_bar / BAR as f32;
    ruler.left() + ((tick.0 as f64 - v.scroll_tick) as f32) * ppt
}

const BAR: i64 = Meter::FOUR_FOUR.ticks_per_bar();

fn undo(h: &mut Harness<'_, App>) {
    h.state_mut().dispatch(Action::Edit(EditAction::Undo));
    h.run_steps(2);
}

// ------------------------------------------------------------------------------------------------
// Snapshot

/// The S01 state: Lead A open in the piano roll, playhead at 10.2.120, every device installed.
fn s01() -> App {
    let mut app = demo().with_device_host(Box::new(AllInstalled(
        komponist_session::device_host::PluginHost::headless_fixture(),
    )));
    let lead = app.project().tracks[2].clone();
    app.dispatch(Action::Ui(UiAction::OpenClip(lead.clips[0].id)));
    app.dispatch(Action::Transport(TransportAction::Locate(Tick(36_000))));
    app
}

#[test]
fn snapshot_of_the_demo_next_to_s01() {
    let mut results = SnapshotResults::new();
    for ppp in [1.0, 2.0] {
        let mut h = harness_at(s01(), ppp);
        run_until(&mut h, "a.engine().playhead() == Tick(36_000)", |a| {
            a.engine().playhead() == Tick(36_000)
        });
        h.run_steps(2);
        // The CPU readout depends on the machine.
        let cpu = h
            .get_by_role_and_label(Role::Status, komponist_i18n::de::TRANSPORT_CPU)
            .rect();
        h.mask(cpu.expand(2.0));
        h.snapshot(format!("arrangement-s01-{ppp}x"));
        results.extend_harness(&mut h);
    }
    results.unwrap();
}

/// The same screen in English (#5): the UI texts are English, the demo's names are content.
#[test]
fn snapshot_of_the_demo_next_to_s01_in_english() {
    let mut h = harness_at(s01().with_lang(komponist_i18n::Lang::En), 1.0);
    run_until(&mut h, "a.engine().playhead() == Tick(36_000)", |a| {
        a.engine().playhead() == Tick(36_000)
    });
    h.run_steps(2);
    let cpu = h
        .get_by_role_and_label(Role::Status, komponist_i18n::en::TRANSPORT_CPU)
        .rect();
    h.mask(cpu.expand(2.0));
    h.snapshot("arrangement-s01-en-1x");
}

// ------------------------------------------------------------------------------------------------
// ix.header

/// A point on the header's text, away from the toggles and the meter.
fn on_header(r: Rect) -> Pos2 {
    pos2(r.left() + 40.0, r.center().y)
}

fn lead_header(h: &Harness<'_, App>) -> Rect {
    header_rect(h, "Spur Lead, Hexa")
}

#[test]
fn header_click_selects_the_track_for_the_inspector() {
    let mut h = harness(demo());
    let lead = track_id(&h, 2);
    let at = on_header(lead_header(&h));
    click_at(&mut h, at);
    let sel = &h.state().ui().selection;
    assert_eq!(sel.tracks.iter().copied().collect::<Vec<_>>(), vec![lead]);
    assert!(sel.clips.is_empty());
    assert_eq!(h.state().ui().focus, FocusArea::Arrangement);
    let node = h.get_by_role_and_label(Role::Row, "Spur Lead, Hexa");
    assert_eq!(node.accesskit_node().is_selected(), Some(true));
}

#[test]
fn shift_click_selects_a_range_and_ctrl_click_adds_one() {
    let mut h = harness(demo());
    let ids: Vec<TrackId> = (0..6).map(|i| track_id(&h, i)).collect();
    let at = on_header(header_rect(&h, "Spur Bass, Hexa"));
    click_at(&mut h, at);
    let at = on_header(header_rect(&h, "Spur Pad, Plugin fehlt: Surge XT"));
    click_with(&mut h, at, Modifiers::SHIFT);
    let sel: Vec<TrackId> = h.state().ui().selection.tracks.iter().copied().collect();
    assert_eq!(sel, ids[1..=3].to_vec());
    let at = on_header(header_rect(&h, "Spur Arp, Plugin fehlt: Vital"));
    click_with(&mut h, at, Modifiers::COMMAND);
    assert!(h.state().ui().selection.tracks.contains(&ids[5]));
    assert_eq!(h.state().ui().selection.tracks.len(), 4);
    // Strg-click again takes it out.
    let at = on_header(header_rect(&h, "Spur Arp, Plugin fehlt: Vital"));
    click_with(&mut h, at, Modifiers::COMMAND);
    assert_eq!(h.state().ui().selection.tracks.len(), 3);
}

#[test]
fn double_click_on_the_name_renames_enter_applies_esc_discards() {
    let mut h = harness(demo());
    let at = on_header(lead_header(&h));
    double_click(&mut h, at);
    h.get_by_role_and_label(Role::TextInput, de::ARRANGEMENT_RENAME);
    h.event(Event::Text("Melodie".into()));
    h.key_press(egui::Key::Enter);
    h.run_steps(2);
    assert_eq!(h.state().project().tracks[2].name, "Melodie");
    assert!(
        h.query_by_role_and_label(Role::TextInput, de::ARRANGEMENT_RENAME)
            .is_none()
    );
    // One undo step.
    undo(&mut h);
    assert_eq!(h.state().project().tracks[2].name, "Lead");
    // Esc discards.
    let at = on_header(lead_header(&h));
    double_click(&mut h, at);
    h.event(Event::Text("Weg".into()));
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert_eq!(h.state().project().tracks[2].name, "Lead");
}

/// Types `text` into the open name field (its text is selected) and presses `key`.
fn type_and_end(h: &mut Harness<'_, App>, text: &str, key: egui::Key) {
    h.get_by_role_and_label(Role::TextInput, de::ARRANGEMENT_RENAME);
    if text.is_empty() {
        h.key_press(egui::Key::Backspace);
    } else {
        h.event(Event::Text(text.into()));
    }
    h.run_steps(1);
    h.key_press(key);
    h.run_steps(3);
}

fn name_field_is_open(h: &Harness<'_, App>) -> bool {
    h.query_by_role_and_label(Role::TextInput, de::ARRANGEMENT_RENAME)
        .is_some()
}

fn right_click_menu(pos: Pos2, label: &str, h: &mut Harness<'_, App>) {
    right_click(h, pos);
    let item = h.get_by_role_and_label(Role::MenuItem, label).rect();
    click_at(h, item.center());
    h.run_steps(2);
}

/// Every way to end a rename of track 2 ("Lead"), whatever opened the field: Enter applies as one
/// undo step, Esc discards, an empty name keeps the old one. `open` opens the field.
fn rename_ends_by_the_rules(h: &mut Harness<'_, App>, open: impl Fn(&mut Harness<'_, App>)) {
    open(h);
    assert!(name_field_is_open(h));
    type_and_end(h, "Melodie", egui::Key::Enter);
    assert_eq!(h.state().project().tracks[2].name, "Melodie");
    assert!(!name_field_is_open(h));
    undo(h);
    assert_eq!(h.state().project().tracks[2].name, "Lead", "one undo step");
    open(h);
    type_and_end(h, "Weg", egui::Key::Escape);
    assert_eq!(h.state().project().tracks[2].name, "Lead", "Esc discards");
    assert!(!name_field_is_open(h));
    open(h);
    type_and_end(h, "", egui::Key::Enter);
    assert_eq!(h.state().project().tracks[2].name, "Lead", "empty keeps it");
    assert!(!name_field_is_open(h));
    open(h);
    type_and_end(h, "  ", egui::Key::Enter);
    assert_eq!(h.state().project().tracks[2].name, "Lead", "blank keeps it");
}

#[test]
fn the_header_context_menu_renames_a_normal_track() {
    let mut h = harness(demo());
    rename_ends_by_the_rules(&mut h, |h| {
        let at = on_header(lead_header(h));
        right_click_menu(at, de::ROUTING_RENAME, h);
    });
}

#[test]
fn double_click_renames_by_the_same_rules() {
    let mut h = harness(demo());
    rename_ends_by_the_rules(&mut h, |h| {
        let at = on_header(lead_header(h));
        double_click(h, at);
    });
}

#[test]
fn f2_renames_the_selected_track_by_the_same_rules() {
    let mut h = harness(demo());
    let lead = track_id(&h, 2);
    let at = on_header(lead_header(&h));
    click_at(&mut h, at);
    assert!(h.state().ui().selection.tracks.contains(&lead));
    rename_ends_by_the_rules(&mut h, |h| {
        h.key_press(egui::Key::F2);
        h.run_steps(3);
    });
}

#[test]
fn f2_with_several_tracks_selected_renames_the_first() {
    let mut h = harness(demo());
    let drums = track_id(&h, 0);
    let lead = track_id(&h, 2);
    // Selected in the opposite order: "first" is the first in track order.
    for id in [lead, drums] {
        h.state_mut()
            .dispatch(Action::Ui(UiAction::Select(SelectionChange::Tracks {
                tracks: vec![id],
                mode: SelectMode::Toggle,
            })));
    }
    h.run_steps(2);
    h.key_press(egui::Key::F2);
    h.run_steps(3);
    type_and_end(&mut h, "Schlagzeug", egui::Key::Enter);
    let names: Vec<_> = project(&h).tracks.iter().map(|t| t.name.clone()).collect();
    assert_eq!(names[0], "Schlagzeug");
    assert_eq!(names[2], "Lead");
}

#[test]
fn f2_without_a_selection_opens_no_field() {
    let mut h = harness(demo());
    h.state_mut().dispatch(Action::Ui(UiAction::ClearSelection));
    h.key_press(egui::Key::F2);
    h.run_steps(3);
    assert!(!name_field_is_open(&h));
}

#[test]
fn dragging_a_header_reorders_tracks() {
    let mut h = harness(demo());
    let ids: Vec<TrackId> = (0..6).map(|i| track_id(&h, i)).collect();
    let drums = header_rect(&h, "Spur Drums, Klopfer");
    // Lead above Drums: the insert line at the top of the first row.
    let (from, to) = (
        on_header(lead_header(&h)),
        pos2(drums.left() + 40.0, drums.top() + 5.0),
    );
    drag(&mut h, from, to);
    let order: Vec<TrackId> = h.state().project().tracks.iter().map(|t| t.id).collect();
    assert_eq!(order, vec![ids[2], ids[0], ids[1], ids[3], ids[4], ids[5]]);
    // The moved track is selected; one undo step.
    assert!(h.state().ui().selection.tracks.contains(&ids[2]));
    undo(&mut h);
    let order: Vec<TrackId> = h.state().project().tracks.iter().map(|t| t.id).collect();
    assert_eq!(order, ids);
}

#[test]
fn bottom_edge_sets_the_height_alt_for_all_tracks() {
    let mut h = harness(demo());
    let grip = rect_of(
        &h,
        Role::Splitter,
        &Lang::De.arrangement_height_grip("Drums"),
    );
    drag(&mut h, grip.center(), grip.center() + vec2(0.0, 40.0));
    assert_eq!(h.state().project().tracks[0].height, 96);
    assert_eq!(h.state().project().tracks[1].height, 56);
    // Clamped to 160.
    let grip = rect_of(
        &h,
        Role::Splitter,
        &Lang::De.arrangement_height_grip("Drums"),
    );
    drag(&mut h, grip.center(), grip.center() + vec2(0.0, 300.0));
    assert_eq!(h.state().project().tracks[0].height, 160);
    // One undo step per drag.
    undo(&mut h);
    assert_eq!(h.state().project().tracks[0].height, 96);
    // Alt: every track.
    let grip = rect_of(
        &h,
        Role::Splitter,
        &Lang::De.arrangement_height_grip("Bass"),
    );
    drag_with(
        &mut h,
        grip.center(),
        grip.center() - vec2(0.0, 30.0),
        Modifiers::ALT,
    );
    for t in &h.state().project().tracks {
        assert_eq!(t.height, 32, "{}", t.name);
    }
}

#[test]
fn ctrl_t_adds_a_midi_track_and_delete_removes_selected_tracks() {
    let mut h = harness(demo());
    h.key_press_modifiers(Modifiers::COMMAND, egui::Key::T);
    h.run_steps(2);
    let p = project(&h);
    assert_eq!(p.tracks.len(), 7);
    let new = p.tracks[6].id;
    assert!(p.tracks[6].arm, "armed exclusively");
    assert!(h.state().ui().selection.tracks.contains(&new));
    // Its header is there.
    h.get_by_role_and_label(Role::Row, &format!("Spur {}, Hexa", p.tracks[6].name));
    // Entf deletes the selected track.
    h.key_press(egui::Key::Delete);
    h.run_steps(2);
    assert_eq!(h.state().project().tracks.len(), 6);
}

#[test]
fn an_instrument_dropped_on_the_empty_area_makes_an_armed_track() {
    let mut h = harness(demo());
    let below = lead_header(&h).left_bottom() + vec2(300.0, 300.0);
    drop_plugin(hexa(h.state()), below, &mut h);
    let p = project(&h);
    assert_eq!(p.tracks.len(), 7);
    assert!(p.tracks[6].arm);
    assert!(h.state().ui().selection.tracks.contains(&p.tracks[6].id));
    let dispatched: Vec<&Action> = h.state().dispatched().collect();
    assert!(dispatched.iter().any(|a| matches!(
        a,
        Action::Plugin(komponist_app::PluginAction::Add {
            target: komponist_app::actions::DropTarget::NewTrack { index: None },
            ..
        })
    )));
}

#[test]
fn an_instrument_dropped_on_a_header_replaces_the_instrument() {
    let mut h = harness(demo());
    let keys = header_rect(&h, "Spur Keys, Plugin fehlt: Dexed");
    let keys_id = track_id(&h, 4);
    drop_plugin(hexa(h.state()), on_header(keys), &mut h);
    let p = project(&h);
    assert_eq!(p.tracks.len(), 6);
    let t = p.track(keys_id).unwrap();
    assert_eq!(t.channel.devices[0].plugin.name, "Hexa");
    h.get_by_role_and_label(Role::Row, "Spur Keys, Hexa");
}

/// A browser drag (WP-44): the payload is a `PluginRef` in egui's drag and drop, released at
/// `at`.
fn drop_plugin(plugin: komponist_model::PluginRef, at: Pos2, h: &mut Harness<'_, App>) {
    // The payload is supplied below. Start on the edge of the window, outside browser rows.
    let from = pos2(1.0, 1.0);
    h.event(Event::PointerMoved(from));
    h.step();
    button(h, from, PointerButton::Primary, true, Modifiers::NONE);
    h.step();
    egui::DragAndDrop::set_payload(&h.ctx, plugin);
    for i in 1..=4 {
        h.event(Event::PointerMoved(from + (at - from) * (i as f32 / 4.0)));
        h.step();
    }
    button(h, at, PointerButton::Primary, false, Modifiers::NONE);
    h.run_steps(2);
}

// ------------------------------------------------------------------------------------------------
// ix.toggle (M S R I in the headers)

#[test]
fn toggles_switch_alt_is_exclusive_and_solo_mutes_the_others() {
    let mut h = harness(demo());
    let at = rect_of(&h, Role::Button, "Solo · Drums").center();
    click_at(&mut h, at);
    assert!(h.state().project().tracks[0].channel.solo);
    // The others show "stumm durch Solo".
    h.get_by_role_and_label(Role::Row, "Spur Bass, stumm durch Solo");
    // Alt-click on Bass: only Bass.
    let at = rect_of(&h, Role::Button, "Solo · Bass").center();
    click_with(&mut h, at, Modifiers::ALT);
    let solos: Vec<bool> = h
        .state()
        .project()
        .tracks
        .iter()
        .map(|t| t.channel.solo)
        .collect();
    assert_eq!(solos, vec![false, true, false, false, false, false]);
    // R arms (and turns monitoring on); Alt-R arms only this track.
    let at = rect_of(&h, Role::Button, "Record-Arm · Lead").center();
    click_at(&mut h, at);
    let at = rect_of(&h, Role::Button, "Record-Arm · Pad").center();
    click_with(&mut h, at, Modifiers::ALT);
    let armed: Vec<bool> = h.state().project().tracks.iter().map(|t| t.arm).collect();
    assert_eq!(armed, vec![false, false, false, true, false, false]);
    assert!(h.state().project().tracks[3].monitor);
    // I toggles monitoring.
    let at = rect_of(&h, Role::Button, "Monitoring · Pad").center();
    click_at(&mut h, at);
    assert!(!h.state().project().tracks[3].monitor);
    // Armed with I off, the track still monitors (auto-monitoring): I shows the implied look and
    // says why in its value; a track that is not armed says nothing.
    h.run();
    let pad = h.get_by_role_and_label(Role::Button, "Monitoring · Pad");
    assert_eq!(
        pad.value().as_deref(),
        Some("überwacht durch Record-Arm"),
        "armed, I off"
    );
    assert!(
        h.get_by_role_and_label(Role::Button, "Monitoring · Lead")
            .value()
            .is_none(),
        "not armed"
    );
}

#[test]
fn dragging_across_toggles_sweeps_the_state_in_one_undo_step() {
    let mut h = harness(demo());
    let from = rect_of(&h, Role::Button, "Mute · Drums").center();
    let to = rect_of(&h, Role::Button, "Mute · Lead").center();
    drag(&mut h, from, to);
    let muted: Vec<bool> = h
        .state()
        .project()
        .tracks
        .iter()
        .map(|t| t.channel.mute)
        .collect();
    assert_eq!(muted, vec![true, true, true, false, false, true]);
    undo(&mut h);
    let muted: Vec<bool> = h
        .state()
        .project()
        .tracks
        .iter()
        .map(|t| t.channel.mute)
        .collect();
    assert_eq!(muted, vec![false, false, false, false, false, true]);
}

// ------------------------------------------------------------------------------------------------
// ix.clip

const LEAD_A: &str = "Clip Lead A, Takt 9\u{2013}10";
const KEYS_1: &str = "Clip Keys, Takt 5\u{2013}8";

#[test]
fn click_selects_a_clip_and_its_track() {
    let mut h = harness(demo());
    let lead_a = clip_id(&h, 2, 0);
    let at = clip_rect(&h, LEAD_A).center();
    click_at(&mut h, at);
    let sel = &h.state().ui().selection;
    assert_eq!(sel.clips.iter().copied().collect::<Vec<_>>(), vec![lead_a]);
    // Selection sync: the inspector and the mixer show the clip's track.
    assert_eq!(
        sel.tracks.iter().copied().collect::<Vec<_>>(),
        vec![track_id(&h, 2)]
    );
    let node = h.get_by_role_and_label(Role::GridCell, LEAD_A);
    assert_eq!(node.accesskit_node().is_selected(), Some(true));
    let selection_name = Lang::De.status_clips_selected(1);
    let selected = h.get_by_role_and_label(Role::Label, &selection_name);
    assert!(selected.rect().top() >= crate::common::ui::H - komponist_tokens::size::STATUSBAR);
    // Strg-click adds another, a click on empty lane space clears and selects that track.
    let at = clip_rect(&h, KEYS_1).center();
    click_with(&mut h, at, Modifiers::COMMAND);
    assert_eq!(h.state().ui().selection.clips.len(), 2);
    let empty = pos2(x_of(&h, Tick(BAR / 2)), lead_header(&h).center().y);
    click_at(&mut h, empty);
    assert!(h.state().ui().selection.clips.is_empty());
    assert!(h.state().ui().selection.tracks.contains(&track_id(&h, 2)));
}

#[test]
fn a_box_on_empty_space_selects_the_clips_it_touches() {
    let mut h = harness(demo());
    let lead = lead_header(&h);
    let keys = header_rect(&h, "Spur Keys, Plugin fehlt: Dexed");
    let from = pos2(x_of(&h, Tick(BAR + BAR / 2)), lead.center().y);
    let to = pos2(x_of(&h, Tick(6 * BAR + BAR / 2)), keys.center().y);
    drag(&mut h, from, to);
    let mut want = vec![clip_id(&h, 3, 0), clip_id(&h, 4, 0)];
    want.sort();
    let got: Vec<ClipId> = h.state().ui().selection.clips.iter().copied().collect();
    assert_eq!(got, want);
}

#[test]
fn dragging_moves_on_the_grid_shift_without_snap() {
    let mut h = harness(demo());
    let keys = clip_id(&h, 4, 0);
    let r = clip_rect(&h, KEYS_1);
    let px_per_bar = h.state().ui().arrangement.px_per_bar;
    // 4.3 bars right: snaps to 4 bars (start bar 9).
    drag(&mut h, r.center(), r.center() + vec2(4.3 * px_per_bar, 0.0));
    let start = |h: &Harness<'_, App>| h.state().project().find_clip(keys).unwrap().1.start;
    assert_eq!(start(&h), Tick(8 * BAR));
    // One undo step.
    undo(&mut h);
    assert_eq!(start(&h), Tick(4 * BAR));
    // Shift: off the grid.
    let r = clip_rect(&h, KEYS_1);
    drag_with(
        &mut h,
        r.center(),
        r.center() + vec2(0.5 * px_per_bar, 0.0),
        Modifiers::SHIFT,
    );
    let s = start(&h).0;
    assert!((s - (4 * BAR + BAR / 2)).abs() < 100, "{s}");
}

#[test]
fn dragging_to_another_track_moves_the_clip_there() {
    let mut h = harness(demo());
    let lead_a = clip_id(&h, 2, 0);
    let r = clip_rect(&h, LEAD_A);
    // Two rows down: Keys, which is free in bars 9–10.
    drag(&mut h, r.center(), r.center() + vec2(0.0, 2.0 * 56.0));
    let (track, clip) = h.state().project().find_clip(lead_a).unwrap();
    assert_eq!(track.name, "Keys");
    assert_eq!(clip.start, Tick(8 * BAR));
}

#[test]
fn alt_drag_copies_and_the_original_stays() {
    let mut h = harness(demo());
    let lead_a = clip_id(&h, 2, 0);
    let r = clip_rect(&h, LEAD_A);
    let from = r.center();
    let to = from + vec2(0.0, 2.0 * 56.0);
    // Mid-drag: the original shows dashed, the copy is selected.
    h.event(Event::ModifiersChanged(Modifiers::ALT));
    h.event(Event::PointerMoved(from));
    h.step();
    button(&h, from, PointerButton::Primary, true, Modifiers::ALT);
    h.step();
    for i in 1..=6 {
        h.event(Event::PointerMoved(from + (to - from) * (i as f32 / 6.0)));
        h.step();
    }
    assert!(
        h.query_by_role_and_label(Role::GridCell, LEAD_A).is_some(),
        "the copy on Keys has the same name and bars"
    );
    button(&h, to, PointerButton::Primary, false, Modifiers::ALT);
    h.event(Event::ModifiersChanged(Modifiers::NONE));
    h.run_steps(2);
    let p = project(&h);
    assert_eq!(
        p.find_clip(lead_a).unwrap().0.name,
        "Lead",
        "original stays"
    );
    let copy = p.tracks[4]
        .clips
        .iter()
        .find(|c| c.start == Tick(8 * BAR))
        .expect("copy on Keys");
    assert_eq!(copy.name, "Lead A");
    assert_eq!(
        h.state()
            .ui()
            .selection
            .clips
            .iter()
            .copied()
            .collect::<Vec<_>>(),
        vec![copy.id]
    );
    // One undo step removes the copy.
    undo(&mut h);
    assert_eq!(project(&h).tracks[4].clips.len(), 2);
}

#[test]
fn dragging_the_edge_trims_with_the_length_in_a_tooltip() {
    let mut h = harness(demo());
    let keys = clip_id(&h, 4, 0);
    let r = clip_rect(&h, KEYS_1);
    let px_per_bar = h.state().ui().arrangement.px_per_bar;
    let from = pos2(r.right() - 2.0, r.bottom() - 6.0);
    let to = from - vec2(1.4 * px_per_bar, 0.0);
    h.event(Event::PointerMoved(from));
    h.step();
    button(&h, from, PointerButton::Primary, true, Modifiers::NONE);
    h.step();
    for i in 1..=6 {
        h.event(Event::PointerMoved(from + (to - from) * (i as f32 / 6.0)));
        h.step();
    }
    // 4 bars − 1.4 → the end snaps to bar 8: 3 bars, "3.0.0".
    h.get_by_label("3.0.0");
    button(&h, to, PointerButton::Primary, false, Modifiers::NONE);
    h.run_steps(2);
    assert_eq!(
        h.state().project().find_clip(keys).unwrap().1.length,
        Tick(3 * BAR)
    );
    assert!(h.query_by_label("3.0.0").is_none(), "tooltip gone");
}

#[test]
fn the_top_right_corner_loops_the_clip() {
    let mut h = harness(demo());
    let keys = clip_id(&h, 4, 0);
    let r = clip_rect(&h, KEYS_1);
    let px_per_bar = h.state().ui().arrangement.px_per_bar;
    let from = pos2(r.right() - 3.0, r.top() + 4.0);
    drag(&mut h, from, from + vec2(2.0 * px_per_bar, 0.0));
    let c = h.state().project().find_clip(keys).unwrap().1.clone();
    assert_eq!(c.length, Tick(6 * BAR));
    assert_eq!(c.loop_length, Some(Tick(4 * BAR)));
    // The looped clip shows its ▾ and its repetition; AccessKit names the new bars.
    h.get_by_role_and_label(Role::GridCell, "Clip Keys, Takt 5\u{2013}10");
}

#[test]
fn double_click_opens_a_clip_or_makes_a_one_bar_clip() {
    let mut h = harness(demo());
    let lead_a = clip_id(&h, 2, 0);
    let at = clip_rect(&h, LEAD_A).center();
    double_click(&mut h, at);
    assert_eq!(h.state().ui().editor.clip, Some(lead_a));
    assert_eq!(h.state().ui().focus, FocusArea::PianoRoll);
    // Empty space of Lead in bar 3: an empty MIDI clip, one bar, opened with the pencil.
    let at = pos2(
        x_of(&h, Tick(2 * BAR + BAR / 3)),
        lead_header(&h).center().y,
    );
    double_click(&mut h, at);
    let p = project(&h);
    let new = p.tracks[2]
        .clips
        .iter()
        .find(|c| c.start == Tick(2 * BAR))
        .expect("new clip");
    assert_eq!(new.length, Tick(BAR));
    assert_eq!(new.name, de::ARRANGEMENT_NEW_MIDI_CLIP);
    assert_eq!(h.state().ui().editor.clip, Some(new.id));
    assert_eq!(
        h.state().ui().piano_roll.tool,
        komponist_app::ui_state::Tool::Pencil
    );
}

#[test]
fn ctrl_d_ctrl_e_and_0_act_on_the_selected_clip() {
    let mut h = harness(demo());
    let keys = clip_id(&h, 4, 0);
    let at = clip_rect(&h, KEYS_1).center();
    click_at(&mut h, at);
    // Strg D: a copy right behind it.
    h.key_press_modifiers(Modifiers::COMMAND, egui::Key::D);
    h.run_steps(2);
    let p = project(&h);
    assert!(p.tracks[4].clips.iter().any(|c| c.start == Tick(8 * BAR)));
    // 0 mutes the selection (the copy).
    h.key_press(egui::Key::Num0);
    h.run_steps(2);
    let p = project(&h);
    let copy = p.tracks[4]
        .clips
        .iter()
        .find(|c| c.start == Tick(8 * BAR))
        .unwrap();
    assert!(copy.mute);
    h.get_by_role_and_label(Role::GridCell, "Clip Keys, Takt 9\u{2013}12, stumm");
    // Strg E splits the selected clip at the playhead.
    let at = clip_rect(&h, KEYS_1).center();
    click_at(&mut h, at);
    h.state_mut()
        .dispatch(Action::Transport(TransportAction::Locate(Tick(6 * BAR))));
    // The engine counts in samples: the playhead lands within a tick of bar 7.
    run_until(
        &mut h,
        "(a.engine().playhead().0 - 6 * BAR) .abs() <= 1",
        |a| (a.engine().playhead().0 - 6 * BAR).abs() <= 1,
    );
    let at = h.state().engine().playhead();
    h.key_press_modifiers(Modifiers::COMMAND, egui::Key::E);
    h.run_steps(2);
    let p = project(&h);
    assert_eq!(p.find_clip(keys).unwrap().1.length, at - Tick(4 * BAR));
    assert!(p.tracks[4].clips.iter().any(|c| c.start == at));
}

#[test]
fn esc_during_a_drag_cancels_it() {
    let mut h = harness(demo());
    let keys = clip_id(&h, 4, 0);
    let r = clip_rect(&h, KEYS_1);
    let from = r.center();
    let to = from + vec2(200.0, 0.0);
    h.event(Event::PointerMoved(from));
    h.step();
    button(&h, from, PointerButton::Primary, true, Modifiers::NONE);
    h.step();
    for i in 1..=5 {
        h.event(Event::PointerMoved(from + (to - from) * (i as f32 / 5.0)));
        h.step();
    }
    assert_ne!(
        h.state().project().find_clip(keys).unwrap().1.start,
        Tick(4 * BAR)
    );
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    // Moving on after Esc changes nothing.
    h.event(Event::PointerMoved(to + vec2(150.0, 0.0)));
    h.run_steps(2);
    button(
        &h,
        to + vec2(150.0, 0.0),
        PointerButton::Primary,
        false,
        Modifiers::NONE,
    );
    h.run_steps(2);
    assert_eq!(
        h.state().project().find_clip(keys).unwrap().1.start,
        Tick(4 * BAR)
    );
    assert_eq!(h.state().doc().undo_label(), None);
    // The selection stays.
    assert!(h.state().ui().selection.clips.contains(&keys));
}

// ------------------------------------------------------------------------------------------------
// Ruler, zoom, grid, scroll

#[test]
fn ruler_lower_half_seeks_without_changing_the_loop() {
    let mut h = harness(demo());
    let ruler = rect_of(&h, Role::Slider, de::A11Y_RULER);
    // Click at bar 5 + a bit: on the beat.
    let x = x_of(&h, Tick(4 * BAR + 100));
    click_at(&mut h, pos2(x, ruler.top() + 4.0));
    run_until(&mut h, "a.engine().playhead() == Tick(4 * BAR)", |a| {
        a.engine().playhead() == Tick(4 * BAR)
    });
    // Telemetry may arrive after the previous frame painted its AccessKit tree. Paint a new
    // frame after observing the engine position before checking the ruler's accessible value.
    h.step();
    assert_eq!(
        value_of(&h, Role::Slider, de::A11Y_RULER).as_deref(),
        Some("5.1.000")
    );
    // The lower half still seeks while dragging.
    let y = ruler.bottom() - 3.0;
    let from = pos2(x_of(&h, Tick(2 * BAR)), y);
    let target = Tick(6 * BAR);
    let to = pos2(x_of(&h, target), y);
    h.state_mut()
        .dispatch(Action::Transport(TransportAction::ToggleLoop));
    assert!(!h.state().project().loop_on);
    let loop_range = h.state().project().loop_range;
    drag(&mut h, from, to);
    // The tempo map rounds to a sample and floors back to a tick.
    run_until(
        &mut h,
        &format!("the playhead within a tick of {target:?}"),
        |a| a.engine().playhead().0.abs_diff(target.0) <= 1,
    );
    let p = project(&h);
    assert!(!p.loop_on);
    assert_eq!(p.loop_range, loop_range);
}

#[test]
fn ruler_loop_sets_and_resizes_one_undo_step_per_drag() {
    let mut h = harness(demo());
    h.state_mut()
        .dispatch(Action::Transport(TransportAction::ToggleLoop));
    h.run_steps(2);
    let initial = h.state().project().loop_range;
    let upper_y = strip_y(&h);
    let point = |h: &Harness<'_, App>, tick| pos2(x_of(h, Tick(tick)), upper_y);
    // Use several moved frames before release. The preview does not edit the document.
    let from = point(&h, 2 * BAR + 500);
    let to = point(&h, 6 * BAR - 400);
    crate::common::ui::press_and_move(&mut h, from, to, Modifiers::NONE);
    assert_eq!(h.state().project().loop_range, initial);
    assert_eq!(h.state().doc().undo_label(), None);
    crate::common::ui::release(&mut h, to, Modifiers::NONE);
    let set = TickRange::new(Tick(2 * BAR), Tick(6 * BAR));
    assert_eq!(h.state().project().loop_range, set);
    assert!(!h.state().project().loop_on);
    assert_eq!(h.state().doc().undo_label(), Some("undo-set-loop-range"));
    h.get_by_role_and_label(Role::Slider, "Loop, Takt 3–7");

    let start = point(&h, set.start.0);
    let new_start = point(&h, BAR);
    drag(&mut h, start, new_start);
    let moved = TickRange::new(Tick(BAR), set.end);
    assert_eq!(h.state().project().loop_range, moved);
    assert_eq!(h.state().doc().undo_label(), Some("undo-move-loop-range"));

    let end = point(&h, moved.end.0);
    let new_end = point(&h, 5 * BAR);
    drag(&mut h, end, new_end);
    assert_eq!(
        h.state().project().loop_range,
        TickRange::new(moved.start, Tick(5 * BAR))
    );
    undo(&mut h);
    assert_eq!(h.state().project().loop_range, moved);
    undo(&mut h);
    assert_eq!(h.state().project().loop_range, set);
    undo(&mut h);
    assert_eq!(h.state().project().loop_range, initial);
    assert_eq!(h.state().doc().undo_label(), None);
    assert_eq!(h.state().engine().playhead(), Tick::ZERO);
}

/// The middle of the loop strip along the top of the ruler (loop proposal L1).
fn strip_y(h: &Harness<'_, App>) -> f32 {
    let seek = rect_of(h, Role::Slider, de::A11Y_RULER);
    seek.top() - komponist_ui::widgets::metrics::timeline::RULER_LOOP_STRIP / 2.0
}

#[test]
fn ruler_loop_escape_discards_the_preview_and_clicking_seeks() {
    let mut h = harness(demo());
    let initial = h.state().project().loop_range;
    let y = strip_y(&h);
    let from = pos2(x_of(&h, Tick(BAR + BAR / 2)), y);
    let to = pos2(x_of(&h, Tick(4 * BAR)), y);
    click_at(&mut h, from);
    run_until(&mut h, "the playhead within a tick of the click", |a| {
        a.engine().playhead().0.abs_diff(BAR + BAR / 2) <= 1
    });
    assert_eq!(h.state().project().loop_range, initial);
    assert_eq!(h.state().doc().undo_label(), None);

    crate::common::ui::press_and_move(&mut h, from, to, Modifiers::NONE);
    h.get_by_role_and_label(Role::Slider, "Loop, Takt 2–5");
    crate::common::ui::key(&mut h, egui::Key::Escape);
    crate::common::ui::release(&mut h, to, Modifiers::NONE);
    assert_eq!(h.state().project().loop_range, initial);
    assert_eq!(h.state().doc().undo_label(), None);
}

#[test]
fn ruler_loop_strip_needs_a_bar_line_and_moves_only_by_its_ends() {
    let mut h = harness(demo());
    let initial = h.state().project().loop_range;
    assert_eq!(initial, TickRange::new(Tick(8 * BAR), Tick(12 * BAR)));
    let y = strip_y(&h);
    let point = |h: &Harness<'_, App>, tick| pos2(x_of(h, Tick(tick)), y);

    // A press that wanders within its bar is a click: it positions the playhead on the beat of
    // the press and sets no loop.
    let from = point(&h, 2 * BAR + 100);
    let within = point(&h, 3 * BAR - 200);
    assert!(within.x - from.x > 12.0, "the move counts as a drag");
    crate::common::ui::press_and_move(&mut h, from, within, Modifiers::NONE);
    crate::common::ui::release(&mut h, within, Modifiers::NONE);
    // The tempo map rounds to a sample and floors back to a tick.
    run_until(&mut h, "the playhead within a tick of bar 3", |a| {
        a.engine().playhead().0.abs_diff(2 * BAR) <= 1
    });
    let playhead = h.state().engine().playhead();
    assert_eq!(h.state().project().loop_range, initial);
    assert_eq!(h.state().doc().undo_label(), None);

    // A drag from the middle of the band does not move the loop: it sets a new one from the bar
    // it started in.
    let (from, to) = (point(&h, 9 * BAR + BAR / 2), point(&h, 11 * BAR + BAR / 4));
    drag(&mut h, from, to);
    assert_eq!(
        h.state().project().loop_range,
        TickRange::new(Tick(9 * BAR), Tick(11 * BAR))
    );
    assert_eq!(h.state().doc().undo_label(), Some("undo-set-loop-range"));
    assert_eq!(h.state().engine().playhead(), playhead);

    // A click on an end of the band, without a drag, positions the playhead there and leaves the
    // loop as it is.
    let set = h.state().project().loop_range;
    let end = point(&h, set.end.0);
    click_at(&mut h, end);
    run_until(&mut h, "the playhead within a tick of the loop end", |a| {
        a.engine().playhead().0.abs_diff(set.end.0) <= 1
    });
    assert_eq!(h.state().project().loop_range, set);
    assert_eq!(h.state().doc().undo_label(), Some("undo-set-loop-range"));
}

#[test]
fn ruler_playhead_cap_is_below_the_loop_strip() {
    // A press on the playhead cap (just below the strip) positions the playhead, never the loop.
    let mut h = harness(demo());
    let initial = h.state().project().loop_range;
    let seek = rect_of(&h, Role::Slider, de::A11Y_RULER);
    let from = pos2(x_of(&h, Tick(BAR)), seek.top() + 2.0);
    let to = pos2(x_of(&h, Tick(5 * BAR)), seek.top() + 2.0);
    drag(&mut h, from, to);
    run_until(&mut h, "the playhead within a tick of bar 6", |a| {
        a.engine().playhead().0.abs_diff(5 * BAR) <= 1
    });
    assert_eq!(h.state().project().loop_range, initial);
    assert_eq!(h.state().doc().undo_label(), None);
}

#[test]
fn ruler_loop_snapshots_on_and_off_in_both_languages() {
    let mut results = SnapshotResults::new();
    for lang in [Lang::De, Lang::En] {
        let mut h = harness(demo().with_lang(lang));
        let span = lang.a11y_loop_range(lang.a11y_bars(9, 13));
        h.get_by_role_and_label(Role::Slider, &span);
        for state in ["on", "off"] {
            let cpu = h
                .get_by_role_and_label(Role::Status, lang.transport_cpu())
                .rect();
            h.mask(cpu.expand(2.0));
            let suffix = if lang == Lang::En { "-en" } else { "" };
            h.snapshot(format!("arrangement-loop-{state}-1x{suffix}"));
            results.extend_harness(&mut h);
            h.state_mut()
                .dispatch(Action::Transport(TransportAction::ToggleLoop));
            h.run_steps(2);
        }
    }
    results.unwrap();
}

#[test]
fn plus_zooms_around_the_mouse_and_alt_plus_vertically() {
    let mut h = harness(demo());
    let lead = lead_header(&h);
    let at = pos2(x_of(&h, Tick(8 * BAR)), lead.center().y);
    h.event(Event::PointerMoved(at));
    h.run_steps(2);
    h.key_press(egui::Key::Plus);
    h.run_steps(2);
    let v = h.state().ui().arrangement;
    assert_eq!(v.px_per_bar, 72.0 * 1.25);
    // Bar 9 stays under the mouse.
    assert!(
        (x_of(&h, Tick(8 * BAR)) - at.x).abs() < 0.5,
        "{}",
        x_of(&h, Tick(8 * BAR))
    );
    h.key_press(egui::Key::Minus);
    h.run_steps(2);
    assert_eq!(h.state().ui().arrangement.px_per_bar, 72.0);
    // Alt +: taller rows.
    h.key_press_modifiers(Modifiers::ALT, egui::Key::Plus);
    h.run_steps(2);
    assert_eq!(h.state().ui().arrangement.v_zoom, 1.25);
    assert_eq!(lead_header(&h).height(), 70.0);
}

#[test]
fn ctrl_wheel_keeps_the_bar_under_the_arrangement_pointer() {
    let mut h = harness(demo());
    let tick = Tick(8 * BAR);
    let anchor = pos2(x_of(&h, tick), lead_header(&h).center().y);
    let before = h.state().ui().arrangement.px_per_bar;
    let modifiers = Modifiers::CTRL;
    h.hover_at(anchor);
    h.step();
    h.event_modifiers(
        Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: vec2(0.0, 60.0),
            modifiers,
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
        },
        modifiers,
    );
    h.run_steps(20);

    assert!(h.state().ui().arrangement.px_per_bar > before);
    assert!((x_of(&h, tick) - anchor.x).abs() < 0.5);
}

#[test]
fn buttons_zoom_around_the_playhead() {
    let mut h = harness(demo());
    h.state_mut()
        .dispatch(Action::Transport(TransportAction::Locate(Tick(12 * BAR))));
    run_until(&mut h, "a.engine().playhead() == Tick(12 * BAR)", |a| {
        a.engine().playhead() == Tick(12 * BAR)
    });
    let before = x_of(&h, Tick(12 * BAR));
    h.get_by_role_and_label(Role::Button, de::VIEW_ZOOM_IN)
        .click();
    h.run_steps(2);
    assert_eq!(h.state().ui().arrangement.px_per_bar, 90.0);
    assert!((x_of(&h, Tick(12 * BAR)) - before).abs() < 0.5);
    h.get_by_role_and_label(Role::Button, de::VIEW_ZOOM_OUT)
        .click();
    h.run_steps(2);
    assert_eq!(h.state().ui().arrangement.px_per_bar, 72.0);
}

#[test]
fn z_fits_the_selection() {
    let mut h = harness(demo());
    let at = clip_rect(&h, "Clip Lead B, Takt 13\u{2013}16").center();
    click_at(&mut h, at);
    h.key_press(egui::Key::Z);
    h.run_steps(2);
    let v = h.state().ui().arrangement;
    assert_eq!(v.scroll_tick, (12 * BAR) as f64);
    let ruler = rect_of(&h, Role::Slider, de::A11Y_RULER);
    // 4 bars fill the timeline (clamped to 160 px per bar).
    assert_eq!(v.px_per_bar, (ruler.width() / 4.0).min(160.0));
    // The fit is not re-anchored: Lead B starts at the left edge.
    assert!((x_of(&h, Tick(12 * BAR)) - ruler.left()).abs() < 0.5);
    assert!(
        (clip_rect(&h, "Clip Lead B, Takt 13\u{2013}16").left() - ruler.left() - 1.0).abs() < 0.5
    );
}

#[test]
fn z_brings_the_tracks_of_the_selection_into_view() {
    let mut h = harness(demo());
    // Tall rows: Arp lies below the view.
    for _ in 0..8 {
        h.key_press_modifiers(Modifiers::ALT, egui::Key::Plus);
    }
    h.run_steps(2);
    assert!(h.query_by_label_contains("Spur Arp").is_none());
    let arp = clip_id(&h, 5, 0);
    h.state_mut()
        .dispatch(Action::Ui(UiAction::Select(SelectionChange::Clips {
            clips: vec![arp],
            mode: SelectMode::Replace,
        })));
    h.key_press(egui::Key::Z);
    h.run_steps(3);
    h.get_by_label_contains("Spur Arp");
    h.get_by_role_and_label(Role::GridCell, "Clip Arp, Takt 9\u{2013}16, stumm");
}

#[test]
fn ctrl_brackets_step_the_grid_and_the_header_shows_it() {
    let mut h = harness(demo());
    h.key_press_modifiers(Modifiers::COMMAND, egui::Key::OpenBracket);
    h.run_steps(2);
    assert_eq!(h.state().ui().arrangement.grid, komponist_model::Grid::Half);
    assert_eq!(
        value_of(&h, Role::ComboBox, de::VIEW_GRID).as_deref(),
        Some("1/2")
    );
    h.key_press_modifiers(Modifiers::COMMAND, egui::Key::CloseBracket);
    h.run_steps(2);
    assert_eq!(h.state().ui().arrangement.grid, komponist_model::Grid::Bar);
    // Snap off from the header.
    h.get_by_role_and_label(Role::Button, de::VIEW_SNAP).click();
    h.run_steps(2);
    assert!(!h.state().ui().arrangement.snap);
}

/// The rendered frame (1x) without the "Raster" dropdowns, whose label names the grid, and
/// without the CPU readout.
fn render_without_grid_labels(h: &mut Harness<'_, App>, label: &str) -> Vec<u8> {
    let mut rects: Vec<Rect> = h
        .get_all_by_role_and_label(Role::ComboBox, label)
        .map(|n| n.rect())
        .collect();
    rects.push(
        h.get_by_role_and_label(Role::Status, komponist_i18n::de::TRANSPORT_CPU)
            .rect(),
    );
    let img = h.render().expect("render");
    let (w, ht) = (img.width() as usize, img.height() as usize);
    let mut raw = img.into_raw();
    for r in rects {
        for y in r.top().max(0.0) as usize..(r.bottom().ceil() as usize).min(ht) {
            for x in r.left().max(0.0) as usize..(r.right().ceil() as usize).min(w) {
                raw[(y * w + x) * 4..(y * w + x) * 4 + 4].fill(0);
            }
        }
    }
    raw
}

/// The "Raster" dropdown changes the drawn grid lines of the lanes (every value, at a zoom where
/// it fits), and at low zoom the display thins out to a coarser level.
#[test]
fn the_grid_dropdown_changes_the_lane_grid_lines() {
    use komponist_model::Grid;
    let grids = [
        Grid::Bar,
        Grid::Half,
        Grid::Quarter,
        Grid::Eighth,
        Grid::Sixteenth,
        Grid::ThirtySecond,
        Grid::QuarterTriplet,
        Grid::EighthTriplet,
        Grid::SixteenthTriplet,
    ];
    let mut images = Vec::new();
    for grid in grids {
        let mut app = demo();
        app.ui_mut().arrangement.px_per_bar = 288.0;
        app.ui_mut().arrangement.grid = grid;
        let mut h = harness(app);
        images.push((grid, render_without_grid_labels(&mut h, de::VIEW_GRID)));
    }
    for (i, (a, ia)) in images.iter().enumerate() {
        for (b, ib) in &images[i + 1..] {
            assert!(ia != ib, "{a:?} and {b:?} draw the same grid");
        }
    }
    // At 72 px per bar a 1/32 raster (2.25 px) thins to the 1/8 level (9 px): same picture as 1/8.
    let render = |grid: Grid| {
        let mut app = demo();
        app.ui_mut().arrangement.grid = grid;
        render_without_grid_labels(&mut harness(app), de::VIEW_GRID)
    };
    assert!(
        render(Grid::ThirtySecond) == render(Grid::Eighth),
        "thinned 1/32 looks like 1/8"
    );
    // Snap keeps the chosen raster.
    let mut app = demo();
    app.ui_mut().arrangement.grid = Grid::ThirtySecond;
    let h = harness(app);
    assert_eq!(
        h.state().ui().arrangement.grid.ticks(demo_project().meter),
        Tick(120)
    );
}

/// The thinned grid (1/16 at 72 px per bar draws 1/8 lines) and the full one (288 px per bar).
#[test]
fn snapshots_of_the_arrangement_grid() {
    let mut results = SnapshotResults::new();
    for px_per_bar in [72.0, 288.0] {
        let mut app = demo();
        app.ui_mut().arrangement.px_per_bar = px_per_bar;
        app.ui_mut().arrangement.grid = komponist_model::Grid::Sixteenth;
        let mut h = harness(app);
        let cpu = h
            .get_by_role_and_label(Role::Status, komponist_i18n::de::TRANSPORT_CPU)
            .rect();
        h.mask(cpu.expand(2.0));
        h.snapshot(format!("arrangement-grid-16-{px_per_bar}px-1x"));
        results.extend_harness(&mut h);
    }
    results.unwrap();
}

#[test]
fn the_wheel_scrolls_and_ctrl_wheel_zooms() {
    let mut h = harness(demo());
    let at = pos2(x_of(&h, Tick(4 * BAR)), lead_header(&h).center().y);
    h.event(Event::PointerMoved(at));
    h.step();
    h.event_modifiers(
        Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: vec2(0.0, -200.0),
            modifiers: Modifiers::SHIFT,
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
        },
        Modifiers::SHIFT,
    );
    h.run_steps(20);
    assert!(h.state().ui().arrangement.scroll_tick > 0.0);
    // Taller rows than the view: vertical scrolling.
    for _ in 0..8 {
        h.key_press_modifiers(Modifiers::ALT, egui::Key::Plus);
    }
    h.run_steps(2);
    h.event(Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: vec2(0.0, -120.0),
        modifiers: Modifiers::NONE,
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
    });
    h.run_steps(20);
    assert!(h.state().ui().arrangement.scroll_y > 0.0);
}

#[test]
fn arrangement_clip_fits_its_track_row_below_the_ruler() {
    let h = harness(App::headless(komponist_model::fixtures::demo_song()));
    let row = header_rect(
        &h,
        &Lang::De.a11y_track_instrument("Lead", de::ARRANGEMENT_NO_INSTRUMENT),
    );
    let clip = clip_rect(&h, LEAD_A);
    let ruler = rect_of(&h, Role::Slider, de::A11Y_RULER);
    assert!(ruler.bottom() <= row.top(), "{ruler:?} overlaps {row:?}");
    assert!(row.right() <= clip.left(), "{row:?} overlaps {clip:?}");
    assert!(clip.height() > 0.0 && clip.width() > 0.0, "{clip:?}");
    assert!(
        clip.top() >= row.top() && clip.bottom() <= row.bottom(),
        "{clip:?} leaves the track row {row:?}"
    );
}

#[test]
fn only_visible_tracks_and_clips_have_nodes() {
    let mut h = harness(demo());
    assert_eq!(h.query_all_by_role(Role::Row).count(), 6);
    let clips = h.query_all_by_role(Role::GridCell).count();
    assert_eq!(clips, 13);
    // Tall rows: the last tracks leave the view, their nodes go.
    for _ in 0..8 {
        h.key_press_modifiers(Modifiers::ALT, egui::Key::Plus);
    }
    h.run_steps(2);
    let rows = h.query_all_by_role(Role::Row).count();
    assert!(rows < 6, "{rows} rows");
    assert!(h.query_all_by_role(Role::GridCell).count() < clips);
}

// ------------------------------------------------------------------------------------------------
// S10

#[test]
fn an_empty_project_shows_the_hint_and_its_primary_action() {
    let mut h = harness(App::headless(komponist_model::fixtures::empty_project()));
    h.get_by_role_and_label(Role::Label, de::ARRANGEMENT_EMPTY_TITLE);
    h.get_by_role_and_label(Role::Button, de::ARRANGEMENT_NEW_TRACK_BUTTON);
    assert!(h.query_by_label("0 Spuren").is_none());
    h.get_by_role_and_label(Role::Button, de::ARRANGEMENT_OPEN_PROJECT);
    h.get_by_role_and_label(Role::Button, de::ARRANGEMENT_ADD_MIDI_TRACK)
        .click();
    h.run_steps(2);
    let p = project(&h);
    assert_eq!(p.tracks.len(), 1);
    assert!(p.tracks[0].arm);
    assert!(h.state().ui().selection.tracks.contains(&p.tracks[0].id));
    // The hint disappears with the first track.
    assert!(
        h.query_by_role_and_label(Role::Label, de::ARRANGEMENT_EMPTY_TITLE)
            .is_none()
    );
    // A double-click into the new track makes a one-bar clip and opens it (S10 "Leere Spur").
    let r = header_rect(&h, &format!("Spur {}, Hexa", p.tracks[0].name));
    let at = pos2(x_of(&h, Tick(BAR / 2)), r.center().y);
    double_click(&mut h, at);
    let p = project(&h);
    assert_eq!(p.tracks[0].clips.len(), 1);
    assert_eq!(h.state().ui().editor.clip, Some(p.tracks[0].clips[0].id));
}

#[test]
fn snapshot_of_an_empty_project_next_to_s10() {
    let mut h = harness_at(
        App::headless(komponist_model::fixtures::empty_project()),
        1.0,
    );
    h.run_steps(3);
    let cpu = h
        .get_by_role_and_label(Role::Status, komponist_i18n::de::TRANSPORT_CPU)
        .rect();
    h.mask(cpu.expand(2.0));
    h.snapshot("arrangement-s10-1x");
}

// ------------------------------------------------------------------------------------------------
// The R2 add menu and the configurable track dialog

mod new_track {
    use komponist_i18n::de;

    use super::*;

    fn dialog_open(h: &Harness<'_, App>) -> bool {
        h.query_by_role_and_label(Role::Dialog, de::NEW_TRACK_TITLE)
            .is_some()
    }

    fn open_dialog(h: &mut Harness<'_, App>) {
        h.state_mut()
            .dispatch(Action::Ui(UiAction::OpenNewTrackDialog));
        h.run_steps(3);
        assert!(dialog_open(h));
    }

    fn undo_text(h: &Harness<'_, App>) -> Option<String> {
        h.state().undo_text()
    }

    fn names_of(h: &Harness<'_, App>) -> Vec<String> {
        h.state()
            .project()
            .tracks
            .iter()
            .map(|t| t.name.clone())
            .collect()
    }

    fn option(h: &Harness<'_, App>, name: &str) -> Rect {
        h.get_by_role_and_label(Role::ListBoxOption, name).rect()
    }

    fn type_in(h: &mut Harness<'_, App>, label: &str, text: &str) {
        h.get_by_role_and_label(Role::TextInput, label).focus();
        h.run_steps(1);
        h.key_press_modifiers(Modifiers::COMMAND, egui::Key::A);
        h.run_steps(1);
        h.get_by_role_and_label(Role::TextInput, label)
            .type_text(text);
        h.run_steps(2);
    }

    #[test]
    fn escape_cancels_the_dialog_without_a_change() {
        let mut h = harness(demo());
        let before = names_of(&h);
        let undo_before = undo_text(&h);
        assert!(!dialog_open(&h));
        open_dialog(&mut h);
        // Hexa is chosen, the name is the automatic one, the count 1.
        let sel = h.get_by_role_and_label(Role::ListBoxOption, "Hexa");
        assert!(sel.accesskit_node().is_selected() == Some(true));
        h.get_by_role_and_label(Role::SpinButton, de::NEW_TRACK_COUNT);
        h.get_by_role_and_label(Role::TextInput, de::NEW_TRACK_NAME);
        h.key_press(egui::Key::Escape);
        h.run_steps(3);
        assert!(!dialog_open(&h));
        assert_eq!(names_of(&h), before);
        assert_eq!(undo_text(&h), undo_before);
        // "Abbrechen" does the same.
        open_dialog(&mut h);
        h.get_by_role_and_label(Role::Button, de::DIALOG_CANCEL)
            .click();
        h.run_steps(3);
        assert!(!dialog_open(&h));
        assert_eq!(names_of(&h), before);
    }

    #[test]
    fn enter_and_space_on_the_focused_button_open_the_add_menu() {
        for key in [egui::Key::Enter, egui::Key::Space] {
            let mut h = harness(demo());
            h.get_by_role_and_label(Role::Button, de::ARRANGEMENT_NEW_TRACK_BUTTON)
                .focus();
            h.run_steps(2);
            h.key_press(key);
            h.run_steps(3);
            h.get_by_role_and_label(Role::MenuItem, de::ARRANGEMENT_MIDI_TRACK_MENU);
            h.get_by_role_and_label(Role::MenuItem, de::ARRANGEMENT_AUDIO_TRACK_MENU);
            h.get_by_role_and_label(Role::MenuItem, de::ARRANGEMENT_GROUP_SELECTION_MENU);
            h.get_by_role_and_label(Role::MenuItem, Lang::De.routing_kind_effect_bus());
            assert!(!dialog_open(&h), "{key:?}");
        }
    }

    #[test]
    fn the_add_menu_creates_a_midi_track() {
        let mut h = harness(demo());
        let count = h.state().project().tracks.len();
        let at = rect_of(&h, Role::Button, de::ARRANGEMENT_NEW_TRACK_BUTTON).center();
        click_at(&mut h, at);
        let midi = rect_of(&h, Role::MenuItem, de::ARRANGEMENT_MIDI_TRACK_MENU).center();
        click_at(&mut h, midi);
        assert_eq!(h.state().project().tracks.len(), count + 1);
        assert!(!dialog_open(&h));
    }

    #[test]
    fn one_track_with_hexa_is_what_a_drop_makes() {
        let mut dropped = harness(demo());
        let at = crate::common::ui::arrangement_drop_area(&dropped).center();
        drop_plugin(hexa(dropped.state()), at, &mut dropped);
        assert!(!dialog_open(&dropped), "a drop does not open the dialog");

        let mut h = harness(demo());
        open_dialog(&mut h);
        h.get_by_role_and_label(Role::Button, de::NEW_TRACK_CREATE)
            .click();
        h.run_steps(3);
        assert!(!dialog_open(&h));
        let (a, b) = (project(&h), project(&dropped));
        assert_eq!(a.tracks.len(), 7);
        let (made, drop) = (a.tracks.last().unwrap(), b.tracks.last().unwrap());
        assert_eq!(made.name, drop.name);
        assert_eq!(
            made.channel.devices[0].plugin,
            drop.channel.devices[0].plugin
        );
        assert_eq!(made.channel.devices[0].plugin.name, "Hexa");
        assert!(made.arm && made.monitor);
        assert_eq!(
            h.state()
                .ui()
                .selection
                .tracks
                .iter()
                .copied()
                .collect::<Vec<_>>(),
            [made.id]
        );
        assert_eq!(undo_text(&h), undo_text(&dropped));
        assert_eq!(undo_text(&h).as_deref(), Some(de::UNDO_NEW_MIDI_TRACK));
    }

    #[test]
    fn three_tracks_without_instrument_are_numbered_and_one_undo_removes_them() {
        let mut h = harness(App::headless(komponist_model::fixtures::empty_project()));
        open_dialog(&mut h);
        let none = option(&h, de::NEW_TRACK_NO_INSTRUMENT).center();
        click_at(&mut h, none);
        h.get_by_role_and_label(Role::SpinButton, de::NEW_TRACK_COUNT)
            .set_value_accesskit(3.0);
        h.run_steps(2);
        h.key_press(egui::Key::Enter);
        h.run_steps(3);
        assert!(!dialog_open(&h));
        assert_eq!(names_of(&h), ["MIDI", "MIDI 2", "MIDI 3"]);
        let p = project(&h);
        assert!(p.tracks.iter().all(|t| t.channel.devices.is_empty()));
        assert_eq!(
            p.tracks.iter().filter(|t| t.arm).count(),
            1,
            "only the last is armed"
        );
        assert!(p.tracks[2].arm);
        assert_eq!(h.state().ui().selection.tracks.len(), 3);
        assert_eq!(undo_text(&h).as_deref(), Some(de::UNDO_ADD_TRACKS));
        undo(&mut h);
        assert!(project(&h).tracks.is_empty(), "one undo removes all three");
    }

    #[test]
    fn a_typed_name_numbers_the_tracks_and_the_instrument_choice_is_remembered() {
        let mut h = harness(demo());
        open_dialog(&mut h);
        type_in(&mut h, de::NEW_TRACK_NAME, "Lead");
        h.get_by_role_and_label(Role::SpinButton, de::NEW_TRACK_COUNT)
            .set_value_accesskit(2.0);
        h.run_steps(2);
        let at = option(&h, de::NEW_TRACK_NO_INSTRUMENT).center();
        click_at(&mut h, at);
        h.get_by_role_and_label(Role::Button, de::NEW_TRACK_CREATE)
            .click();
        h.run_steps(3);
        let names = names_of(&h);
        assert_eq!(names[6..], ["Lead 1", "Lead 2"]);
        // The next dialog starts with "Kein Instrument".
        open_dialog(&mut h);
        let none = h.get_by_role_and_label(Role::ListBoxOption, de::NEW_TRACK_NO_INSTRUMENT);
        assert!(none.accesskit_node().is_selected() == Some(true));
    }

    #[test]
    fn the_search_filters_the_instruments() {
        let mut h = harness(demo());
        open_dialog(&mut h);
        assert!(
            h.query_by_role_and_label(Role::ListBoxOption, "Hexa")
                .is_some()
        );
        h.get_by_role_and_label(Role::ListBoxOption, de::NEW_TRACK_NO_INSTRUMENT);
        type_in(&mut h, de::NEW_TRACK_SEARCH, "sampl");
        assert!(
            h.query_by_role_and_label(Role::ListBoxOption, "Hexa")
                .is_none()
        );
        // The first hit is chosen; Enter creates with it.
        let sampler = h
            .query_all_by_role(Role::ListBoxOption)
            .find(|n| n.accesskit_node().is_selected() == Some(true))
            .expect("a chosen hit")
            .accesskit_node()
            .label()
            .unwrap_or_default();
        assert!(sampler.to_lowercase().contains("sampl"), "{sampler}");
        h.key_press(egui::Key::Enter);
        h.run_steps(3);
        let p = project(&h);
        assert_eq!(
            p.tracks.last().unwrap().channel.devices[0].plugin.name,
            sampler
        );
    }

    #[test]
    fn arrow_keys_move_the_choice() {
        let mut h = harness(demo());
        open_dialog(&mut h);
        h.key_press(egui::Key::ArrowUp);
        h.run_steps(2);
        let none = h.get_by_role_and_label(Role::ListBoxOption, de::NEW_TRACK_NO_INSTRUMENT);
        assert!(none.accesskit_node().is_selected() == Some(true));
    }

    fn mask_cpu(h: &mut Harness<'_, App>, lang: Lang) {
        // The CPU readout depends on the machine.
        let cpu = h
            .get_by_role_and_label(Role::Status, lang.transport_cpu())
            .rect();
        h.mask(cpu.expand(2.0));
    }

    #[test]
    fn snapshots_of_the_add_menu_and_dialog() {
        let mut results = SnapshotResults::new();
        for (lang, snapshot) in [
            (Lang::De, "arrangement-add-menu-1x"),
            (Lang::En, "arrangement-add-menu-en-1x"),
        ] {
            let mut h = harness(demo().with_lang(lang));
            let at = rect_of(&h, Role::Button, lang.arrangement_new_track_button()).center();
            click_at(&mut h, at);
            h.run_steps(3);
            h.get_by_role_and_label(Role::MenuItem, lang.arrangement_midi_track_menu());
            mask_cpu(&mut h, lang);
            h.snapshot(snapshot);
            results.extend_harness(&mut h);
        }
        let mut h = harness(demo());
        open_dialog(&mut h);
        h.run_steps(3);
        mask_cpu(&mut h, Lang::De);
        h.snapshot("new-track-dialog-1x");
        results.extend_harness(&mut h);
        results.unwrap();
    }
}

// Audio clips use the same canvas and undo grouping as MIDI, with source trim and envelopes.
fn audio_project() -> (Project, ClipId) {
    use komponist_model::AudioFile;
    use komponist_model::edits::{self, NewAudioTrack, NewClip, NewClipContent};
    let mut p = Project::new("Audio gestures");
    p.tempo = komponist_model::Tempo::new(120.0);
    let (p, track) = edits::add_audio_track(&p, NewAudioTrack::default()).unwrap();
    let file = AudioFile::new(
        std::path::Path::new("/missing/verse.wav"),
        None,
        384000,
        48000,
        1,
    );
    let (p, clip) = edits::add_clip(
        &p,
        track,
        NewClip {
            start: Tick(BAR),
            length: Tick(2 * BAR),
            name: "Verse".into(),
            content: NewClipContent::Audio { file, offset: 0 },
        },
    )
    .unwrap();
    let (p, _) = edits::add_audio_track(&p, NewAudioTrack::default()).unwrap();
    (p, clip)
}
fn audio_data(h: &Harness<'_, App>, clip: ClipId) -> komponist_model::AudioClip {
    let (_, c) = h.state().project().find_clip(clip).unwrap();
    let komponist_model::ClipContent::Audio(a) = &c.content else {
        panic!("audio clip expected")
    };
    a.clone()
}
/// The arrangement rect of audio clip `clip`. Its label ends in the missing-file suffix, which
/// the file pool's asynchronous check decides: step (bounded) until the node is there instead of
/// assuming it after a fixed number of frames (#267).
fn audio_rect(h: &mut Harness<'_, App>, clip: ClipId) -> Rect {
    let (_, c) = h.state().project().find_clip(clip).unwrap();
    let palette = komponist_tokens::TrackPalette::new(150);
    let model = komponist_ui::timeline::ClipModel::new(&c.name, &palette);
    let name = komponist_ui::timeline::clip_access(
        Lang::De,
        &model,
        c.start,
        c.end(),
        h.state().project().meter,
        komponist_ui::timeline::ClipState::REST,
    )
    .name;
    let label = format!("{name}{}", Lang::De.a11y_audio_missing_suffix());
    for _ in 0..100 {
        let found = h
            .query_all_by_role_and_label(Role::GridCell, &label)
            .map(|n| n.rect())
            .min_by(|a, b| a.top().total_cmp(&b.top()));
        if let Some(rect) = found {
            return rect;
        }
        h.step();
    }
    clip_rect(h, &label)
}
#[test]
fn audio_gain_fades_and_source_trim_are_single_undo_steps() {
    let (p, id) = audio_project();
    let mut h = harness(App::headless(p));
    let r = audio_rect(&mut h, id);
    // The grip at unity is one third below the header. Move it down by twelve dB.
    let parts = komponist_ui::timeline::audio_parts(r, 0.0, 0.0, 0.0);
    drag(
        &mut h,
        parts.gain.center(),
        parts.gain.center() + vec2(0.0, 12.0),
    );
    assert!(
        (audio_data(&h, id).gain_db + 12.0).abs() < 0.1,
        "gain was {}",
        audio_data(&h, id).gain_db
    );
    undo(&mut h);
    assert_eq!(audio_data(&h, id).gain_db, 0.0);
    let parts = komponist_ui::timeline::audio_parts(audio_rect(&mut h, id), 0.0, 0.0, 0.0);
    drag(
        &mut h,
        parts.fade_in.center(),
        parts.fade_in.center() + vec2(18.0, 0.0),
    );
    assert!(audio_data(&h, id).fade_in > Tick::ZERO);
    undo(&mut h);
    assert_eq!(audio_data(&h, id).fade_in, Tick::ZERO);
    let r = audio_rect(&mut h, id);
    drag(
        &mut h,
        pos2(r.left() + 2.0, r.bottom() - 4.0),
        pos2(r.left() + 74.0, r.bottom() - 4.0),
    );
    let (_, c) = h.state().project().find_clip(id).unwrap();
    assert_eq!(c.start, Tick(2 * BAR));
    assert_eq!(audio_data(&h, id).offset, 96000);
    undo(&mut h);
    assert_eq!(audio_data(&h, id).offset, 0);
}
#[test]
fn audio_controls_expose_localized_accesskit_values() {
    for lang in [Lang::De, Lang::En] {
        let (p, id) = audio_project();
        let mut h = harness(App::headless(p).with_lang(lang));
        h.state_mut()
            .dispatch(Action::Ui(UiAction::Select(SelectionChange::Clips {
                clips: vec![id],
                mode: SelectMode::Replace,
            })));
        h.run_steps(2);
        assert!(
            h.query_by_role_and_label(Role::Slider, lang.audio_clip_fade_in())
                .is_some()
        );
        assert_eq!(
            value_of(&h, Role::Slider, lang.audio_clip_gain_line()),
            Some("0.0 dB".into())
        );
        assert!(
            h.query_by_role_and_label(Role::Slider, lang.audio_clip_start())
                .is_some()
        );
        assert!(
            h.query_by_role_and_label(Role::Slider, lang.audio_clip_end())
                .is_some()
        );
    }
}
#[test]
fn audio_end_trim_never_loops_or_passes_the_source_end() {
    let (p, id) = audio_project();
    let mut h = harness(App::headless(p));
    let r = audio_rect(&mut h, id);
    drag(
        &mut h,
        pos2(r.right() - 2.0, r.top() + 4.0),
        pos2(r.right() + 720.0, r.top() + 4.0),
    );
    let (_, c) = h.state().project().find_clip(id).unwrap();
    assert!(c.loop_length.is_none());
    assert_eq!(
        c.length,
        audio_data(&h, id).max_length(h.state().project().tempo)
    );
    undo(&mut h);
    assert_eq!(
        h.state().project().find_clip(id).unwrap().1.length,
        Tick(2 * BAR)
    );
}
#[test]
fn audio_trimming_out_and_back_restores_covered_material() {
    use komponist_model::edits::{self, NewClip, NewClipContent};
    let (p, id) = audio_project();
    let track = p.tracks[0].id;
    let file = match &p.find_clip(id).unwrap().1.content {
        komponist_model::ClipContent::Audio(a) => a.file.clone(),
        _ => unreachable!(),
    };
    let (p, neighbor) = edits::add_clip(
        &p,
        track,
        NewClip {
            start: Tick(3 * BAR),
            length: Tick(BAR),
            name: "Next".into(),
            content: NewClipContent::Audio { file, offset: 0 },
        },
    )
    .unwrap();
    let mut app = App::headless(p.clone());
    app.dispatch(Action::Edit(EditAction::BeginGesture {
        label: "undo-clip-length".into(),
    }));
    app.dispatch(Action::Edit(EditAction::SetClipLength {
        clip: id,
        length: Tick(3 * BAR),
    }));
    assert!(app.project().find_clip(neighbor).is_none());
    app.dispatch(Action::Edit(EditAction::SetClipLength {
        clip: id,
        length: Tick(2 * BAR),
    }));
    assert_eq!(
        app.project().find_clip(neighbor).unwrap().1,
        p.find_clip(neighbor).unwrap().1
    );
    app.dispatch(Action::Edit(EditAction::EndGesture));
}

#[test]
fn audio_left_trim_out_and_back_restores_covered_material() {
    use komponist_model::edits::{self, NewClip, NewClipContent};
    let (mut p, id) = audio_project();
    let track = Arc::make_mut(&mut p.tracks[0]);
    let main = Arc::make_mut(&mut track.clips[0]);
    let komponist_model::ClipContent::Audio(a) = &mut main.content else {
        unreachable!()
    };
    a.offset = 96000;
    let file = a.file.clone();
    let (p, prior) = edits::add_clip(
        &p,
        p.tracks[0].id,
        NewClip {
            start: Tick::ZERO,
            length: Tick(BAR),
            name: "Before".into(),
            content: NewClipContent::Audio { file, offset: 0 },
        },
    )
    .unwrap();
    let mut app = App::headless(p.clone());
    app.dispatch(Action::Edit(EditAction::BeginGesture {
        label: "undo-clip-length".into(),
    }));
    app.dispatch(Action::Edit(EditAction::TrimAudioClipStart {
        clip: id,
        start: Tick::ZERO,
    }));
    assert!(app.project().find_clip(prior).is_none());
    app.dispatch(Action::Edit(EditAction::TrimAudioClipStart {
        clip: id,
        start: Tick(BAR),
    }));
    assert_eq!(
        app.project().find_clip(prior).unwrap().1,
        p.find_clip(prior).unwrap().1
    );
    assert_eq!(
        app.project().find_clip(id).unwrap().1,
        p.find_clip(id).unwrap().1
    );
}
#[test]
fn audio_split_and_duplicate_keep_file_windows() {
    let (p, id) = audio_project();
    let mut h = harness(App::headless(p));
    h.state_mut()
        .dispatch(Action::Ui(UiAction::Select(SelectionChange::Clips {
            clips: vec![id],
            mode: SelectMode::Replace,
        })));
    h.state_mut()
        .dispatch(Action::Transport(TransportAction::Locate(Tick(2 * BAR))));
    run_until(&mut h, "a.engine().playhead() == Tick(2 * BAR)", |a| {
        a.engine().playhead() == Tick(2 * BAR)
    });
    h.state_mut()
        .dispatch(Action::Edit(EditAction::SplitAtPlayhead));
    h.run_steps(2);
    let right = h.state().project().tracks[0].clips[1].id;
    assert_eq!(audio_data(&h, right).offset, 96000);
    assert_eq!(audio_data(&h, id).file, audio_data(&h, right).file);
    h.state_mut()
        .dispatch(Action::Ui(UiAction::Select(SelectionChange::Clips {
            clips: vec![right],
            mode: SelectMode::Replace,
        })));
    h.state_mut()
        .dispatch(Action::Edit(EditAction::DuplicateSelection));
    h.run_steps(2);
    let clips = &h.state().project().tracks[0].clips;
    assert_eq!(clips.len(), 3);
    let copy = clips[2].id;
    assert_eq!(clips[2].start, Tick(3 * BAR));
    assert_eq!(audio_data(&h, copy).offset, 96000);
    assert_eq!(audio_data(&h, copy).file, audio_data(&h, right).file);
}
#[test]
fn audio_mixed_selection_stays_on_grid_and_wrong_track_refuses() {
    use komponist_model::edits::{self, NewClip, NewClipContent, NewTrack};
    let (p, audio) = audio_project();
    let (p, midi_track) = edits::add_track(
        &p,
        NewTrack {
            name: None,
            hue: None,
            instrument: None,
            index: None,
            arm_exclusive: false,
        },
    )
    .unwrap();
    let (p, midi) = edits::add_clip(
        &p,
        midi_track,
        NewClip {
            start: Tick(1000),
            length: Tick(BAR),
            name: "MIDI".into(),
            content: NewClipContent::Midi {
                notes: vec![],
                take_name: String::new(),
            },
        },
    )
    .unwrap();
    let mut app = App::headless(p);
    app.ui_mut().arrangement.snap = true;
    app.dispatch(Action::Ui(UiAction::Select(SelectionChange::Clips {
        clips: vec![audio, midi],
        mode: SelectMode::Replace,
    })));
    let mut h = harness(app);
    let name = Lang::De.a11y_clip("MIDI", Lang::De.a11y_bars(1, 2));
    let r = clip_rect(&h, &name);
    drag(
        &mut h,
        pos2(r.center().x, r.bottom() - 4.0),
        pos2(r.center().x + 43.0, r.bottom() - 4.0),
    );
    let (_, c) = h.state().project().find_clip(audio).unwrap();
    assert_eq!(c.start, Tick(2 * BAR));
    undo(&mut h);
    h.state_mut()
        .dispatch(Action::Ui(UiAction::Select(SelectionChange::Clips {
            clips: vec![audio],
            mode: SelectMode::Replace,
        })));
    h.run_steps(2);
    let r = audio_rect(&mut h, audio);
    drag(
        &mut h,
        pos2(r.center().x, r.bottom() - 4.0),
        pos2(r.center().x + 72.0, r.bottom() + 108.0),
    );
    let (track, c) = h.state().project().find_clip(audio).unwrap();
    assert_ne!(track.id, midi_track);
    assert_eq!(c.start, Tick(BAR));
}

#[test]
fn audio_move_and_both_trim_edges_honor_disabled_grid_snapping() {
    let (p, id) = audio_project();
    let mut app = App::headless(p);
    app.ui_mut().arrangement.snap = false;
    let mut h = harness(app);
    let grid = h
        .state()
        .ui()
        .arrangement
        .grid
        .ticks(h.state().project().meter)
        .0;
    let r = audio_rect(&mut h, id);
    drag(
        &mut h,
        pos2(r.center().x, r.bottom() - 4.0),
        pos2(r.center().x + 19.0, r.bottom() - 4.0),
    );
    let start = h.state().project().find_clip(id).unwrap().1.start.0;
    assert!(start > BAR && start < 2 * BAR);
    assert_ne!(
        start.rem_euclid(grid),
        0,
        "disabled snap must keep the free move"
    );
    undo(&mut h);
    let r = audio_rect(&mut h, id);
    drag(
        &mut h,
        pos2(r.left() + 2.0, r.bottom() - 4.0),
        pos2(r.left() + 21.0, r.bottom() - 4.0),
    );
    let start = h.state().project().find_clip(id).unwrap().1.start.0;
    assert!(start > BAR && start < 2 * BAR);
    assert_ne!(
        start.rem_euclid(grid),
        0,
        "source start follows the free pointer"
    );
    assert!(audio_data(&h, id).offset > 0);
    undo(&mut h);
    let r = audio_rect(&mut h, id);
    drag(
        &mut h,
        pos2(r.right() - 2.0, r.top() + 3.0),
        pos2(r.right() - 21.0, r.top() + 3.0),
    );
    let length = h.state().project().find_clip(id).unwrap().1.length.0;
    assert!(length < 2 * BAR && length > BAR);
    assert_ne!(
        length.rem_euclid(grid),
        0,
        "end trim follows the free pointer"
    );
    undo(&mut h);
    assert_eq!(
        h.state().project().find_clip(id).unwrap().1.start,
        Tick(BAR)
    );
    assert_eq!(
        h.state().project().find_clip(id).unwrap().1.length,
        Tick(2 * BAR)
    );
}

#[test]
fn automation_lane_edits_and_undo_keep_the_arrangement_clip_selection() {
    use komponist_app::views::automation::{Action as Automation, Source};
    use komponist_model::automation::{AutomationOwner, AutomationTarget};

    let mut app = demo();
    let track = app.project().tracks[0].id;
    let owner = AutomationOwner::Track(track);
    app.dispatch(Action::Automation(Automation::ShowTarget {
        owner,
        replace: None,
        target: AutomationTarget::Volume,
        label: de::PARAM_VOLUME.to_owned(),
    }));
    let mut h = harness(app);
    let lane = h.state().project().track(track).unwrap().automation.lanes[0].id;
    let name = format!(
        "Automation {}, {}",
        de::PARAM_VOLUME,
        h.state().project().tracks[0].name
    );
    let group = h
        .get_all_by_role_and_label(Role::Group, &name)
        .map(|node| node.rect())
        .max_by(|a, b| a.left().total_cmp(&b.left()))
        .unwrap();
    double_click(&mut h, pos2(group.left() + 25.0, group.center().y));
    let points = &h.state().project().track(track).unwrap().automation.lanes[0].points;
    let [created] = *points.as_slice() else {
        panic!("expected exactly one automation point");
    };
    assert!(h.state().ui().selection.clips.is_empty());
    h.state_mut().dispatch(Action::Edit(EditAction::Undo));
    assert!(
        h.state().project().track(track).unwrap().automation.lanes[0]
            .points
            .is_empty()
    );
    h.state_mut().dispatch(Action::Edit(EditAction::Redo));
    assert_eq!(
        h.state().project().track(track).unwrap().automation.lanes[0]
            .points
            .as_slice(),
        [created]
    );
    h.state_mut()
        .dispatch(Action::Automation(Automation::Remove(Source::Lane(
            owner, lane,
        ))));
    assert!(
        h.state()
            .project()
            .track(track)
            .unwrap()
            .automation
            .lanes
            .is_empty()
    );
}

#[test]
fn opening_an_offscreen_automation_lane_reveals_its_drop_target() {
    use komponist_app::actions::DropTarget;
    use komponist_app::views::automation::Action as Automation;
    use komponist_model::automation::{AutomationOwner, AutomationTarget};
    use komponist_model::edits::{self, TrackProp};

    let project = song_with_shipped_instruments(
        &komponist_session::device_host::PluginHost::headless_fixture(),
    );
    let tracks: Vec<_> = project.tracks.iter().map(|track| track.id).collect();
    let &track = tracks.last().unwrap();
    let project = edits::set_track_prop(&project, &tracks, TrackProp::Height(150)).unwrap();
    let name = Lang::De.a11y_automation_lane(de::PARAM_VOLUME, &project.track(track).unwrap().name);
    let mut h = harness(App::headless(project));
    assert_eq!(h.state().ui().arrangement.scroll_y, 0.0);

    h.state_mut()
        .dispatch(Action::Automation(Automation::ShowTarget {
            owner: AutomationOwner::Track(track),
            replace: None,
            target: AutomationTarget::Volume,
            label: de::PARAM_VOLUME.into(),
        }));
    h.run_steps(3);

    assert!(h.state().ui().arrangement.scroll_y > 0.0);
    let lane = h
        .get_all_by_role_and_label(Role::Group, &name)
        .map(|node| node.rect())
        .max_by(|a, b| a.left().total_cmp(&b.left()))
        .unwrap();
    drop_plugin(hexa(h.state()), lane.center(), &mut h);
    assert_eq!(h.state().project().tracks.len(), tracks.len());
    assert!(h.state().dispatched().any(|action| matches!(
        action,
        Action::Plugin(komponist_app::PluginAction::Add {
            target: DropTarget::Track(id),
            ..
        }) if *id == track
    )));
}

#[test]
fn short_audio_header_keeps_its_input_inside_the_row_and_beside_the_buttons() {
    use komponist_model::edits::{self, NewAudioTrack, TrackProp};

    let lang = Lang::De;
    let (project, track) =
        edits::add_audio_track(&Project::new("Compact"), NewAudioTrack::default()).unwrap();
    let project = edits::set_track_prop(&project, &[track], TrackProp::Height(32)).unwrap();
    let h = harness(App::headless(project));
    let input = h
        .get_by_role_and_label(Role::Button, &lang.audio_input_tip(lang.audio_input_none()))
        .rect();
    let toggle = h
        .get_all_by_role_and_label(Role::Button, lang.automation_show())
        .map(|node| node.rect())
        .min_by(|a, b| a.top().total_cmp(&b.top()))
        .unwrap();
    let header = h
        .get_all_by_role(Role::Row)
        .map(|node| node.rect())
        .find(|r| r.contains(input.center()))
        .unwrap();
    // A 32 px row has no room below the 20 px buttons: the input line ends before them.
    assert!(input.right() <= toggle.left(), "{toggle:?}, {input:?}");
    assert!(
        header.contains_rect(input) && header.contains_rect(toggle),
        "{header:?}: {toggle:?}, {input:?}"
    );
}

#[test]
fn revealing_automation_unfolds_only_the_owners_ancestor_groups() {
    use komponist_app::views::automation::Action as Automation;
    use komponist_model::automation::{AutomationOwner, AutomationTarget};
    use komponist_model::edits::{self, NewAudioTrack, NewBus, TrackProp};

    let (project, track) =
        edits::add_audio_track(&Project::new("Nested"), NewAudioTrack::default()).unwrap();
    let (project, inner) = edits::add_bus(&project, NewBus::group(vec![track])).unwrap();
    let (project, outer) = edits::add_bus(&project, NewBus::group(vec![inner])).unwrap();
    let (project, unrelated) = edits::add_bus(&project, NewBus::group(vec![])).unwrap();
    let project = edits::set_track_prop(
        &project,
        &[inner, outer, unrelated],
        TrackProp::Folded(true),
    )
    .unwrap();
    let owner = AutomationOwner::Track(track);
    let (project, _) = edits::automation::add_lane(
        &project,
        owner,
        AutomationTarget::Volume,
        de::PARAM_VOLUME.to_owned(),
    )
    .unwrap();
    let project = edits::automation::set_shown(&project, owner, true).unwrap();
    let name = Lang::De.a11y_automation_lane(de::PARAM_VOLUME, &project.track(track).unwrap().name);
    let mut h = harness(App::headless(project));
    assert!(h.query_by_role_and_label(Role::Group, &name).is_none());

    h.state_mut()
        .dispatch(Action::Automation(Automation::ShowTarget {
            owner,
            replace: None,
            target: AutomationTarget::Volume,
            label: de::PARAM_VOLUME.to_owned(),
        }));
    h.run_steps(3);

    let revealed = h.state().project();
    assert!(!revealed.track(inner).unwrap().folded);
    assert!(!revealed.track(outer).unwrap().folded);
    assert!(revealed.track(unrelated).unwrap().folded);
    assert!(
        h.query_all_by_role_and_label(Role::Group, &name)
            .next()
            .is_some()
    );
    h.state_mut().dispatch(Action::Edit(EditAction::Undo));
    let previous = h.state().project();
    assert!(previous.track(inner).unwrap().folded);
    assert!(previous.track(outer).unwrap().folded);
}

#[test]
fn opening_a_document_clears_automation_selection_even_with_reused_ids() {
    use komponist_app::ProjectAction;
    use komponist_model::automation::{AutomationOwner, AutomationTarget, Point, Points};
    use komponist_model::edits::{self, NewAudioTrack};
    use komponist_session::project_io::save_project;

    let (project, track) =
        edits::add_audio_track(&Project::new("Original"), NewAudioTrack::default()).unwrap();
    let owner = AutomationOwner::Track(track);
    let (project, lane) = edits::automation::add_lane(
        &project,
        owner,
        AutomationTarget::Volume,
        de::PARAM_VOLUME.to_owned(),
    )
    .unwrap();
    let project = edits::automation::set_shown(&project, owner, true).unwrap();
    let points = Points::new(vec![Point::linear(Tick(480), 0.4)]);
    let project =
        edits::automation::set_lane_points(&project, owner, lane, points.clone()).unwrap();
    let mut replacement = project.clone();
    replacement.name = "Replacement".to_owned();
    let dir = crate::common::scratch("automation-document");
    let path = dir.join("replacement.komponist");
    save_project(&path, &replacement).unwrap();
    let mut h = harness(App::headless(project));
    fn point<'a>(h: &'a Harness<'_, App>) -> egui_kittest::Node<'a> {
        h.get_all_by_role(Role::Slider)
            .find(|node| {
                node.accesskit_node()
                    .label()
                    .is_some_and(|label| label.starts_with("Punkt "))
            })
            .unwrap()
    }
    point(&h).click_accesskit();
    h.run_steps(2);
    assert_eq!(point(&h).accesskit_node().is_selected(), Some(true));

    h.state_mut()
        .dispatch(Action::Project(ProjectAction::OpenPath(path)));
    run_until(&mut h, "the replacement project open", |a| {
        a.project().name == replacement.name
    });
    h.run_steps(2);

    assert_eq!(point(&h).accesskit_node().is_selected(), Some(false));
    h.key_press(egui::Key::Delete);
    h.run_steps(2);
    let opened = &h.state().project().track(track).unwrap().automation.lanes[0];
    assert_eq!(opened.id, lane);
    assert_eq!(opened.points, points);
}

/// The automation toggle sits under the header buttons, reports its lanes as expanded or
/// collapsed and folds them on a click (automation-toggle proposal, variant B, internal notes).
#[test]
fn the_automation_toggle_under_the_buttons_folds_the_lanes() {
    use komponist_app::views::automation::{Action as Automation, Source};
    use komponist_model::automation::{AutomationOwner, AutomationTarget, Point, Points};

    let lang = Lang::De;
    let mut app = demo();
    app.ui_mut().layout.dock_open = false;
    let track = app.project().tracks[2].id;
    let owner = AutomationOwner::Track(track);
    app.dispatch(Action::Automation(Automation::ShowTarget {
        owner,
        replace: None,
        target: AutomationTarget::Volume,
        label: lang.param_volume().to_owned(),
    }));
    // A lane without points is dropped when its lanes are hidden.
    let lane = komponist_app::views::automation::lanes(app.project(), owner)
        .unwrap()
        .lane(&AutomationTarget::Volume)
        .unwrap()
        .id;
    app.dispatch(Action::Automation(Automation::Points(
        Source::Lane(owner, lane),
        Points::new(vec![Point::linear(Tick(0), 0.7)]),
        "undo-automation-add-point",
    )));
    let name = app.project().track(track).unwrap().name.clone();
    let mut h = harness(app);
    let header = |h: &Harness<'_, App>| {
        h.get_all_by_role(Role::Row)
            .find(|n| {
                n.accesskit_node()
                    .label()
                    .is_some_and(|l| l.contains(&*name))
            })
            .unwrap()
            .rect()
    };
    let toggle = |h: &Harness<'_, App>, label: &str| {
        let row = header(h);
        let node = h
            .get_all_by_role_and_label(Role::Button, label)
            .find(|n| row.contains_rect(n.rect()))
            .unwrap();
        (node.rect(), node.accesskit_node().data().is_expanded())
    };
    let (rect, expanded) = toggle(&h, lang.automation_hide());
    assert_eq!(expanded, Some(true));
    // On the second line, under the buttons (which are centred on the name line).
    let row = header(&h);
    assert!(rect.center().y > row.center().y, "{rect:?} in {row:?}");
    click_at(&mut h, rect.center());
    h.run_steps(2);
    assert!(!h.state().project().track(track).unwrap().automation.shown);
    let (_, expanded) = toggle(&h, lang.automation_show());
    assert_eq!(expanded, Some(false));
}

#[test]
fn snapshot_of_arrangement_automation_in_german_and_english() {
    use komponist_app::views::automation::{Action as Automation, Source};
    use komponist_model::automation::{
        AutomationMode, AutomationOwner, AutomationTarget, Point, Points, Shape,
    };

    let mut results = SnapshotResults::new();
    for (lang, name, menu_name) in [
        (
            Lang::De,
            "automation-arrangement-de-1x",
            "automation-mode-menu-de-1x",
        ),
        (
            Lang::En,
            "automation-arrangement-en-1x",
            "automation-mode-menu-en-1x",
        ),
    ] {
        let mut app = demo().with_lang(lang);
        app.ui_mut().layout.dock_open = false;
        let owner = AutomationOwner::Track(app.project().tracks[2].id);
        for (owner, target, label, mode) in [
            (
                owner,
                AutomationTarget::Volume,
                lang.param_volume(),
                AutomationMode::Touch,
            ),
            (
                owner,
                AutomationTarget::Pan,
                lang.param_pan(),
                AutomationMode::Off,
            ),
            (
                AutomationOwner::Master,
                AutomationTarget::Volume,
                lang.param_volume(),
                AutomationMode::Read,
            ),
        ] {
            app.dispatch(Action::Automation(Automation::ShowTarget {
                owner,
                replace: None,
                target: target.clone(),
                label: label.to_owned(),
            }));
            let id = komponist_app::views::automation::lanes(app.project(), owner)
                .unwrap()
                .lane(&target)
                .unwrap()
                .id;
            app.dispatch(Action::Automation(Automation::Points(
                Source::Lane(owner, id),
                Points::new(vec![
                    Point {
                        tick: Tick(0),
                        value: 0.7,
                        shape: Shape::Curve { tension: 0.4 },
                    },
                    Point {
                        tick: Tick(20_000),
                        value: 0.25,
                        shape: Shape::Hold,
                    },
                    Point::linear(Tick(28_000), 0.8),
                ]),
                "undo-automation-add-point",
            )));
            app.dispatch(Action::Automation(Automation::Mode(owner, id, mode)));
        }
        let mut h = harness(app);
        let snapshot = |h: &mut Harness<'_, App>, name| {
            for rect in h
                .query_all_by_role_and_label(Role::Status, lang.transport_cpu())
                .map(|n| n.rect())
                .collect::<Vec<_>>()
            {
                h.mask(rect.expand(2.0));
            }
            h.snapshot(name);
        };
        snapshot(&mut h, name);
        let pan_mode = lang.automation_mode_lane(lang.param_pan());
        h.get_by_role_and_label(Role::ComboBox, &pan_mode).click();
        h.run_steps(2);
        snapshot(&mut h, menu_name);
        h.get_by_role_and_label(Role::ListBoxOption, lang.automation_mode_latch())
            .click();
        h.run_steps(2);
        assert_eq!(
            komponist_app::views::automation::lanes(h.state().project(), owner)
                .unwrap()
                .lane(&AutomationTarget::Pan)
                .unwrap()
                .mode,
            AutomationMode::Latch,
        );
        results.extend_harness(&mut h);
    }
    results.unwrap();
}

#[test]
fn hiding_one_automation_lane_preserves_its_points_and_its_neighbour() {
    use komponist_app::views::automation::Action as Automation;
    use komponist_model::automation::{AutomationOwner, AutomationTarget};

    let mut app = demo();
    // The shipped instruments state the presets they start in once they run.
    crate::common::step_until(&mut app, "the shipped instruments", |app| {
        crate::common::statuses(app)
            .iter()
            .all(|(_, _, status)| *status != DeviceStatus::Loading)
    });
    crate::common::step_for(&mut app, std::time::Duration::from_millis(300));
    let track = &app.project().tracks[0];
    let owner = AutomationOwner::Track(track.id);
    let name = track.name.clone();
    let show = |target, label: &str| {
        Action::Automation(Automation::ShowTarget {
            owner,
            replace: None,
            target,
            label: label.to_owned(),
        })
    };
    app.dispatch(show(AutomationTarget::Volume, de::PARAM_VOLUME));
    app.dispatch(show(AutomationTarget::Pan, de::PARAM_PAN));
    let before = app.project().clone();
    let mut h = harness(app);
    let volume = format!("Automation {}, {name}", de::PARAM_VOLUME);
    let pan = format!("Automation {}, {name}", de::PARAM_PAN);
    let rect = rect_of(&h, Role::Group, &volume);
    right_click_menu(
        pos2(rect.left() + 22.0, rect.bottom() - 6.0),
        de::AUTOMATION_HIDE_LANE,
        &mut h,
    );
    assert!(h.query_by_role_and_label(Role::Group, &volume).is_none());
    assert!(
        h.query_all_by_role_and_label(Role::Group, &pan)
            .next()
            .is_some()
    );
    assert_eq!(h.state().project(), &before);

    h.state_mut()
        .dispatch(show(AutomationTarget::Volume, de::PARAM_VOLUME));
    h.run_steps(2);
}
