//! The inspector (WP-43) through `egui_kittest`: the clip section (fields, loop, takes after loop
//! recording, step clips, the take being recorded), the track section (colour, instrument,
//! input, channel), the devices list (status, bypass, open, "zu spät"), the compact channel strip,
//! the project with nothing selected, and snapshots next to the S01 inspector.

use crate::common::ui::{click_at, click_with, double_click, drag, harness, harness_at};
use crate::fake_host;

use egui::accesskit::{Role, Toggled};
use egui::{Event, Modifiers, vec2};
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use egui_kittest::{Harness, Node, SnapshotResults};
use komponist_app::actions::{SelectMode, SelectionChange};
use komponist_app::ui_state::{DockTab, InspectorLevel, Panel, SidebarArea};
use komponist_app::{Action, App, EditAction, UiAction};
use komponist_i18n::{Lang, de};
use komponist_model::fixtures::demo_project;
use komponist_model::{ClipId, Project, Tick, TrackId, edits};

use fake_host::FakeHost;

const BAR: i64 = komponist_model::Meter::FOUR_FOUR.ticks_per_bar();

/// The inspector alone: the browser, whose footer also names the selected track, is folded.
fn inspect(mut app: App) -> App {
    app.ui_mut().layout.inspector = true;
    app.ui_mut().layout.sidebar = None;
    app
}

fn s01_project() -> Project {
    let p = demo_project();
    let lead_a = p.tracks[2].clips[0].id;
    edits::set_clip_loop(&p, lead_a, Some(Tick(2 * BAR)), Tick(2 * BAR)).unwrap()
}

/// S01: Lead A selected and open in the editor.
fn s01() -> (App, ClipId, TrackId) {
    let mut app = App::headless(s01_project()).with_device_host(Box::new(FakeHost::new()));
    let clip = app.project().tracks[2].clips[0].id;
    let track = app.project().tracks[2].id;
    app.dispatch(Action::Ui(UiAction::OpenClip(clip)));
    (app, clip, track)
}

fn mask_cpu(h: &mut Harness<'_, App>) {
    let cpu = h
        .get_by_role_and_label(Role::Status, komponist_i18n::de::TRANSPORT_CPU)
        .rect();
    h.mask(cpu.expand(2.0));
}

fn section<'h>(h: &'h Harness<'_, App>, title: &'h str) -> Node<'h> {
    h.get_by_role_and_label(Role::Group, title)
}

/// The rect of node `role` / `label` in section `title`.
fn in_section(h: &Harness<'_, App>, title: &str, role: Role, label: &str) -> egui::Rect {
    section(h, title).get_by_role_and_label(role, label).rect()
}

fn click_in(h: &mut Harness<'_, App>, title: &str, role: Role, label: &str) {
    let at = in_section(h, title, role, label).center();
    click_at(h, at);
}

fn value_in(h: &Harness<'_, App>, title: &str, role: Role, label: &str) -> String {
    section(h, title)
        .get_by_role_and_label(role, label)
        .value()
        .unwrap_or_default()
}

/// Opens the text entry of `label` in `title` with a double-click, types `text`, Enter.
fn enter(h: &mut Harness<'_, App>, title: &str, role: Role, label: &str, text: &str) {
    let at = in_section(h, title, role, label).center();
    double_click(h, at);
    let entry = format!("{label} Eingabe");
    h.get_by_role_and_label(Role::TextInput, &entry)
        .type_text(text);
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
}

/// Chooses `option` in dropdown `label` of section `title`.
fn choose(h: &mut Harness<'_, App>, title: &str, label: &str, option: &str) {
    let at = in_section(h, title, Role::ComboBox, label).center();
    click_at(h, at);
    let item = h.get_by_role_and_label(Role::ListBoxOption, option).rect();
    click_at(h, item.center());
}

fn clip_of(app: &App, id: ClipId) -> komponist_model::Clip {
    (**app.project().find_clip(id).unwrap().1).clone()
}

// ------------------------------------------------------------------------------------------------
// Clip section (S01): name, Start, Länge, Loop, Loop-Länge, Transponieren, Velocity.

#[test]
fn the_clip_fields_show_and_change_the_clip() {
    let (app, clip, _) = s01();
    let mut h = harness(inspect(app));
    let c = de::INSPECTOR_GROUP_TIME;
    let notes = de::INSPECTOR_CLIP_NOTES;
    h.get_by_role_and_label(Role::Label, "Lead A");
    h.get_by_role_and_label(Role::Label, de::INSPECTOR_KIND_MIDI_CLIP);
    assert_eq!(
        value_in(&h, c, Role::SpinButton, de::INSPECTOR_CLIP_START),
        "9.1.1"
    );
    assert_eq!(
        value_in(&h, c, Role::SpinButton, de::INSPECTOR_CLIP_LENGTH),
        "2.0.0"
    );
    assert_eq!(
        value_in(&h, c, Role::SpinButton, de::INSPECTOR_CLIP_LOOP_LENGTH),
        "2.0.0"
    );
    assert_eq!(
        value_in(&h, notes, Role::SpinButton, de::INSPECTOR_CLIP_TRANSPOSE),
        "0 st"
    );
    assert_eq!(
        value_in(&h, notes, Role::SpinButton, de::INSPECTOR_CLIP_VELOCITY),
        "+0 %"
    );
    let looped = section(&h, c).get_by_role_and_label(Role::Switch, de::INSPECTOR_CLIP_LOOP);
    assert_eq!(looped.accesskit_node().toggled(), Some(Toggled::True));

    // Start: drag up 16 px = one bar later, one undo step.
    let start = in_section(&h, c, Role::SpinButton, de::INSPECTOR_CLIP_START);
    drag(&mut h, start.center(), start.center() - vec2(0.0, 16.0));
    assert_eq!(clip_of(h.state(), clip).start, Tick(9 * BAR));
    assert_eq!(h.state().undo_text().as_deref(), Some("Clip ändern"));
    // Länge by text entry; the clip keeps its loop.
    enter(
        &mut h,
        c,
        Role::SpinButton,
        de::INSPECTOR_CLIP_LENGTH,
        "4.0.0",
    );
    let now = clip_of(h.state(), clip);
    assert_eq!(
        (now.length, now.loop_length),
        (Tick(4 * BAR), Some(Tick(2 * BAR)))
    );
    // Loop-Länge.
    enter(
        &mut h,
        c,
        Role::SpinButton,
        de::INSPECTOR_CLIP_LOOP_LENGTH,
        "1.0.0",
    );
    assert_eq!(clip_of(h.state(), clip).loop_length, Some(Tick(BAR)));
    // Transponieren and Velocity.
    enter(
        &mut h,
        notes,
        Role::SpinButton,
        de::INSPECTOR_CLIP_TRANSPOSE,
        "-5",
    );
    assert_eq!(clip_of(h.state(), clip).transpose, -5);
    assert_eq!(
        value_in(&h, notes, Role::SpinButton, de::INSPECTOR_CLIP_TRANSPOSE),
        "\u{2212}5 st"
    );
    enter(
        &mut h,
        notes,
        Role::SpinButton,
        de::INSPECTOR_CLIP_VELOCITY,
        "20",
    );
    assert_eq!(clip_of(h.state(), clip).velocity_pct, 20);
    let velocity = in_section(&h, notes, Role::SpinButton, de::INSPECTOR_CLIP_VELOCITY);
    click_with(&mut h, velocity.center(), Modifiers::ALT);
    assert_eq!(clip_of(h.state(), clip).velocity_pct, 0);
    // Loop off: Loop-Länge is disabled; on again loops the whole clip.
    click_in(&mut h, c, Role::Switch, de::INSPECTOR_CLIP_LOOP);
    assert_eq!(clip_of(h.state(), clip).loop_length, None);
    let ll = section(&h, c).get_by_role_and_label(Role::SpinButton, de::INSPECTOR_CLIP_LOOP_LENGTH);
    assert!(ll.accesskit_node().is_disabled());
    click_in(&mut h, c, Role::Switch, de::INSPECTOR_CLIP_LOOP);
    assert_eq!(clip_of(h.state(), clip).loop_length, Some(Tick(4 * BAR)));
    // Rename by double-click on the name.
    let name = h
        .get_by_role_and_label(Role::Label, "Lead A")
        .rect()
        .center();
    double_click(&mut h, name);
    h.get_by_role_and_label(Role::TextInput, de::INSPECTOR_RENAME)
        .type_text("Hook");
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    assert_eq!(clip_of(h.state(), clip).name, "Hook");
}

/// Types `text` into the open inspector name field (empty: delete the selected text) and presses `key`.
fn type_and_end(h: &mut Harness<'_, App>, text: &str, key: egui::Key) {
    h.get_by_role_and_label(Role::TextInput, de::INSPECTOR_RENAME);
    if text.is_empty() {
        h.key_press(egui::Key::Backspace);
    } else {
        h.event(Event::Text(text.into()));
    }
    h.run_steps(1);
    h.key_press(key);
    h.run_steps(3);
}

fn f2(h: &mut Harness<'_, App>) {
    h.key_press(egui::Key::F2);
    h.run_steps(3);
}

#[test]
fn f2_renames_the_selected_clip_in_the_inspector_by_the_same_rules() {
    let (app, clip, _) = s01();
    let mut h = harness(inspect(app));
    f2(&mut h);
    type_and_end(&mut h, "Hook", egui::Key::Enter);
    assert_eq!(clip_of(h.state(), clip).name, "Hook");
    h.state_mut().dispatch(Action::Edit(EditAction::Undo));
    h.run_steps(2);
    assert_eq!(clip_of(h.state(), clip).name, "Lead A", "one undo step");
    f2(&mut h);
    type_and_end(&mut h, "Weg", egui::Key::Escape);
    assert_eq!(clip_of(h.state(), clip).name, "Lead A", "Esc discards");
    f2(&mut h);
    type_and_end(&mut h, "", egui::Key::Enter);
    assert_eq!(clip_of(h.state(), clip).name, "Lead A", "empty keeps it");
    // Nothing is left open.
    assert!(
        h.query_by_role_and_label(Role::TextInput, de::INSPECTOR_RENAME)
            .is_none()
    );
}

#[test]
fn f2_on_a_clip_shows_a_hidden_inspector() {
    let (mut app, clip, _) = s01();
    app.ui_mut().layout.inspector = false;
    let mut h = harness(app);
    assert!(!h.state().ui().layout.inspector);
    f2(&mut h);
    assert!(h.state().ui().layout.inspector);
    type_and_end(&mut h, "Hook", egui::Key::Enter);
    assert_eq!(clip_of(h.state(), clip).name, "Hook");
}

#[test]
fn f2_renames_the_track_here_when_the_arrangement_and_the_mixer_are_hidden() {
    let (mut app, _, track) = s01();
    app.dispatch(Action::Ui(UiAction::Select(SelectionChange::Clips {
        clips: Vec::new(),
        mode: SelectMode::Replace,
    })));
    // Dock maximised on the editor tab: no arrangement, no mixer.
    app.dispatch(Action::Ui(UiAction::SetDockTab(DockTab::Editor)));
    app.dispatch(Action::Ui(UiAction::ToggleDockMaximized));
    let mut h = harness(inspect(app));
    assert!(h.state().ui().layout.dock_maximized);
    f2(&mut h);
    type_and_end(&mut h, "Melodie", egui::Key::Enter);
    let p = h.state().project();
    assert_eq!(p.track(track).unwrap().name, "Melodie");
}

#[test]
fn the_takes_of_a_loop_recording_are_listed_and_selectable() {
    let (app, clip, _) = s01();
    let mut app = app;
    // Two more takes, as loop recording makes them.
    let p = edits::add_take(app.project(), clip, "Take 2".into())
        .unwrap()
        .0;
    let p = edits::add_take(&p, clip, "Take 3".into()).unwrap().0;
    let mut app2 = App::headless(p).with_device_host(Box::new(FakeHost::new()));
    app2.dispatch(Action::Ui(UiAction::OpenClip(clip)));
    app = app2;
    let mut h = harness(inspect(app));
    let list = section(&h, de::INSPECTOR_CLIP_NOTES)
        .get_by_role_and_label(Role::ListBox, de::INSPECTOR_CLIP_TAKES);
    let rows: Vec<(String, Option<bool>)> = list
        .get_all_by_role(Role::ListBoxOption)
        .map(|n| {
            let n = n.accesskit_node();
            (n.label().unwrap_or_default(), n.is_selected())
        })
        .collect();
    assert_eq!(
        rows,
        [
            ("Take 1".to_owned(), Some(false)),
            ("Take 2".to_owned(), Some(false)),
            ("Take 3".to_owned(), Some(true)),
        ]
    );
    // The first take: the hand-drawn one, unnamed in the model, shows as "Take 1".
    let first = list
        .get_all_by_role(Role::ListBoxOption)
        .next()
        .unwrap()
        .rect();
    click_at(&mut h, first.center());
    assert!(
        h.state()
            .dispatched()
            .any(|a| *a == Action::Edit(EditAction::SelectTake { clip, take: 0 }))
    );
    let komponist_model::ClipContent::Midi(m) = &clip_of(h.state(), clip).content else {
        panic!()
    };
    assert_eq!(m.active_take, 0);
}

#[test]
fn a_step_clip_shows_pattern_resolution_swing_and_always_loops() {
    let mut app = App::headless(demo_project());
    let beat_b = app.project().tracks[0].clips[2].id;
    app.dispatch(Action::Ui(UiAction::OpenClip(beat_b)));
    let mut h = harness(inspect(app));
    let c = de::INSPECTOR_CLIP_PATTERN;
    h.get_by_role_and_label(Role::Label, de::INSPECTOR_KIND_STEP_CLIP);
    assert_eq!(
        value_in(&h, c, Role::SpinButton, de::INSPECTOR_CLIP_PATTERN),
        "16 Steps"
    );
    assert_eq!(
        value_in(&h, c, Role::ComboBox, de::INSPECTOR_CLIP_RESOLUTION),
        "1/16"
    );
    let looped = section(&h, de::INSPECTOR_GROUP_TIME)
        .get_by_role_and_label(Role::Switch, de::INSPECTOR_CLIP_LOOP);
    assert_eq!(looped.accesskit_node().toggled(), Some(Toggled::True));
    assert!(looped.accesskit_node().is_disabled());
    enter(
        &mut h,
        c,
        Role::SpinButton,
        de::INSPECTOR_CLIP_PATTERN,
        "32",
    );
    enter(&mut h, c, Role::SpinButton, de::INSPECTOR_CLIP_SWING, "25");
    choose(&mut h, c, de::INSPECTOR_CLIP_RESOLUTION, "1/8");
    let komponist_model::ClipContent::Step(s) = &clip_of(h.state(), beat_b).content else {
        panic!()
    };
    assert_eq!(s.length_steps, 32);
    assert!((s.swing - 0.25).abs() < 1e-6);
    assert_eq!(s.resolution, komponist_model::StepResolution::Eighth);
}

#[test]
fn the_take_being_recorded_shows_while_recording() {
    let mut app = App::headless(komponist_model::fixtures::empty_project());
    app.dispatch(Action::Edit(EditAction::NewMidiTrack));
    app.dispatch(Action::Transport(
        komponist_app::TransportAction::ToggleCountIn,
    ));
    app.engine_mut().hold_engine().expect("engine held");
    let mut h = harness(inspect(app));
    h.key_press(egui::Key::R);
    h.step();
    assert!(h.state_mut().engine_mut().run_held(48_000, &[], 0));
    h.run_steps(3);
    assert!(h.state().recording().is_some());
    let c = de::INSPECTOR_SECTION_CLIP;
    h.get_by_role_and_label(Role::Status, de::INSPECTOR_CLIP_RECORDING);
    h.get_by_role_and_label(Role::Label, "Take 1");
    section(&h, c).get_by_role_and_label(Role::Label, "Noten 0");
    section(&h, c).get_by_role_and_label(Role::Label, "Quantisieren aus");
}

// ------------------------------------------------------------------------------------------------
// Track section: colour swatches, Instrument, Eingang, Kanal, rename.

#[test]
fn the_track_section_sets_colour_instrument_input_and_channel() {
    let (app, _, lead) = s01();
    let mut h = harness(inspect(app));
    let t = de::INSPECTOR_GROUP_SOURCE;
    choose_level(&mut h, Lang::De, de::INSPECTOR_SECTION_TRACK);
    h.get_by_role_and_label(Role::Label, "3 von 6 Spuren · 3 Clips");
    h.get_by_role_and_label(Role::Button, de::INSPECTOR_COLOUR)
        .click();
    h.run_steps(3);
    let green_name = Lang::De.inspector_swatch("Grün");
    let green = h.get_by_role_and_label(Role::RadioButton, &green_name);
    assert_eq!(green.accesskit_node().toggled(), Some(Toggled::True));
    h.get_by_role_and_label(Role::RadioButton, &Lang::De.inspector_swatch("Rot"))
        .click();
    h.run_steps(3);
    let track = |app: &App| (**app.project().track(lead).unwrap()).clone();
    assert_eq!(track(h.state()).hue, komponist_model::Hue::RED);

    assert_eq!(
        value_in(&h, t, Role::ComboBox, de::INSPECTOR_TRACK_INSTRUMENT),
        "Hexa"
    );
    choose(&mut h, t, de::INSPECTOR_TRACK_INSTRUMENT, "Surge XT");
    assert_eq!(track(h.state()).channel.devices[0].plugin.name, "Surge XT");
    assert_eq!(
        value_in(&h, t, Role::ComboBox, de::INSPECTOR_TRACK_INPUT),
        de::INSPECTOR_TRACK_ALL_INPUTS
    );
    choose(&mut h, t, de::INSPECTOR_TRACK_MIDI_CHANNEL, "3");
    assert_eq!(
        track(h.state()).midi_channel,
        komponist_model::MidiChannelSel::Channel(2)
    );
    choose(
        &mut h,
        t,
        de::INSPECTOR_TRACK_MIDI_CHANNEL,
        de::INSPECTOR_TRACK_OMNI,
    );
    assert_eq!(
        track(h.state()).midi_channel,
        komponist_model::MidiChannelSel::Omni
    );
    // Rename.
    let name = h.get_by_role_and_label(Role::Label, "Lead").rect().center();
    double_click(&mut h, name);
    h.get_by_role_and_label(Role::TextInput, de::INSPECTOR_RENAME)
        .type_text("Melodie");
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    assert_eq!(track(h.state()).name, "Melodie");
}

// ------------------------------------------------------------------------------------------------
// Mixer summary and navigation.

#[test]
fn the_mixer_summary_selects_the_strip_and_stays_visible() {
    let (app, _, lead) = s01();
    let mut h = harness(inspect(app));
    choose_level(&mut h, Lang::De, de::INSPECTOR_SECTION_TRACK);
    let mixer = de::INSPECTOR_GROUP_MIXER;
    let channel = &h.state().project().track(lead).unwrap().channel;
    let summary = Lang::De.inspector_mixer_summary(
        komponist_model::format::fmt_db(channel.volume_db),
        komponist_model::format::fmt_pan(channel.pan),
        channel.devices.len(),
    );
    section(&h, mixer).get_by_role_and_label(Role::Label, &summary);
    click_in(
        &mut h,
        mixer,
        Role::Button,
        de::INSPECTOR_CHANNEL_SHOW_IN_MIXER,
    );
    assert_eq!(h.state().ui().layout.dock_tab, DockTab::Mixer);
    assert!(h.state().ui().selection.tracks.contains(&lead));
    section(&h, mixer);
}

#[test]
fn master_is_the_same_subject_in_the_arrangement_and_the_mixer() {
    let (app, ..) = s01();
    let mut h = harness(inspect(app));
    let master = h
        .get_by_role_and_label(Role::Button, de::AUTOMATION_MASTER)
        .rect();
    click_at(&mut h, master.center());
    h.run_steps(3);
    assert!(h.state().ui().selection.master);
    assert!(h.state().ui().selection.clips.is_empty());
    let mixer = de::INSPECTOR_GROUP_MIXER;
    section(&h, de::ROUTING_OUTPUT);
    click_in(
        &mut h,
        mixer,
        Role::Button,
        de::INSPECTOR_CHANNEL_SHOW_IN_MIXER,
    );
    assert_eq!(h.state().ui().layout.dock_tab, DockTab::Mixer);
    assert!(h.state().ui().selection.master);
    section(&h, mixer);
}

// ------------------------------------------------------------------------------------------------
// Nothing selected: the project.

#[test]
fn with_nothing_selected_the_project_shows() {
    let mut h = harness(inspect(App::headless(demo_project())));
    let p = de::INSPECTOR_GROUP_TIME;
    h.get_by_role_and_label(Role::Label, "Night Drive");
    assert_eq!(
        value_in(&h, p, Role::SpinButton, de::INSPECTOR_PROJECT_TEMPO),
        "124.00 BPM"
    );
    section(&h, p).get_by_role_and_label(Role::Label, "Taktart 4/4");
    section(&h, de::INSPECTOR_GROUP_AUDIO).get_by_role_and_label(Role::Label, "Abtastrate 48 kHz");
    section(&h, de::INSPECTOR_GROUP_CONTENTS).get_by_role_and_label(Role::Label, "Spuren 6");
    section(&h, p).get_by_role_and_label(Role::Label, "Länge 16 Takte");

    enter(
        &mut h,
        p,
        Role::SpinButton,
        de::INSPECTOR_PROJECT_TEMPO,
        "128",
    );
    assert_eq!(h.state().project().tempo.bpm, 128.0);
}

// #92: what the engine leaves out.

/// The demo with MIDI tracks appended up to one beyond the engine's limit; the last one holds the
/// Pad's instrument, so the engine leaves out a track with a device.
fn over_the_track_limit() -> (Project, TrackId) {
    let mut p = demo_project();
    let instrument = p.tracks[3].channel.devices[0].plugin.clone();
    let mut last = None;
    while p.tracks.len() <= komponist_engine::MAX_TRACKS {
        let full = p.tracks.len() == komponist_engine::MAX_TRACKS;
        let spec = edits::NewTrack {
            name: full.then(|| "Zu viel".to_owned()),
            hue: None,
            instrument: full.then(|| instrument.clone()),
            index: None,
            arm_exclusive: false,
        };
        let (next, id) = edits::add_track(&p, spec).unwrap();
        p = next;
        last = Some(id);
    }
    (p, last.unwrap())
}

#[test]
fn a_track_beyond_the_limit_says_it_is_not_played() {
    let mut results = SnapshotResults::new();
    for lang in [Lang::De, Lang::En] {
        let (p, last) = over_the_track_limit();
        let mut app = App::headless(p)
            .with_device_host(Box::new(FakeHost::new()))
            .with_lang(lang);
        app.dispatch(Action::Ui(UiAction::Select(SelectionChange::Tracks {
            tracks: vec![last],
            mode: SelectMode::Replace,
        })));
        let mut h = harness(inspect(app));
        h.run_steps(2);
        // The status bar says it once the program is sent.
        let status = h.state().ui().status.clone().expect("a status message");
        assert_eq!(status.kind, komponist_app::ui_state::StatusKind::Problem);
        let expected = match lang {
            Lang::De => "1 Spur spielt nicht: mehr als 128 Spuren",
            _ => "1 track not played: more than 128 tracks",
        };
        assert_eq!(status.text, expected);
        let detail = match lang {
            Lang::De => "Spielt nicht: mehr als 128 Spuren",
            _ => "Not played: more than 128 tracks",
        };
        let state = komponist_ui::widgets::problem::marked(detail);
        h.get_by_role_and_label(Role::Status, &state);
        mask_cpu(&mut h);
        let suffix = if lang == Lang::En { "-en" } else { "" };
        h.snapshot(format!("inspector-not-played{suffix}-1x"));
        results.extend_harness(&mut h);
    }
    results.unwrap();
}

#[test]
fn snapshot_of_the_s01_inspector_in_english() {
    let (app, ..) = s01();
    let mut h = harness_at(inspect(app.with_lang(komponist_i18n::Lang::En)), 1.0);
    h.run_steps(4);
    let cpu = h
        .get_by_role_and_label(Role::Status, komponist_i18n::en::TRANSPORT_CPU)
        .rect();
    h.mask(cpu.expand(2.0));
    h.snapshot("inspector-s01-en-1x");
}

#[test]
fn snapshots_next_to_the_s01_inspector() {
    let mut results = SnapshotResults::new();
    for ppp in [1.0, 2.0] {
        let (app, ..) = s01();
        let mut h = harness_at(inspect(app), ppp);
        h.run_steps(4);
        mask_cpu(&mut h);
        h.snapshot(format!("inspector-s01-{ppp}x"));
        results.extend_harness(&mut h);
    }
    // S03: the step clip Beat B.
    let mut app = App::headless(demo_project()).with_device_host(Box::new(FakeHost::new()));
    let beat_b = app.project().tracks[0].clips[2].id;
    app.dispatch(Action::Ui(UiAction::OpenClip(beat_b)));
    let mut h = harness_at(inspect(app), 1.0);
    h.run_steps(4);
    mask_cpu(&mut h);
    h.snapshot("inspector-s03-1x");
    results.extend_harness(&mut h);
    results.unwrap();
}

fn choose_level(h: &mut Harness<'_, App>, lang: Lang, level: &str) {
    h.get_by_role_and_label(Role::Button, &lang.inspector_level(level))
        .click();
    h.run_steps(3);
}

#[test]
fn levels_keep_an_explicit_parent_only_while_available() {
    let (app, lead_a, lead) = s01();
    let mut h = harness(inspect(app));
    let lang = Lang::De;
    let project = lang.inspector_section_project();
    let track = lang.inspector_section_track();
    let clip = lang.inspector_section_clip();
    for level in [project, track, clip] {
        h.get_by_role_and_label(Role::Button, &lang.inspector_level(level));
    }
    assert!(h.query_by_role_and_label(Role::Group, track).is_none());
    section(&h, lang.inspector_group_time());
    choose_level(&mut h, lang, track);
    let bass = h.state().project().tracks[1].clips[0].id;
    h.state_mut()
        .dispatch(Action::Ui(UiAction::Select(SelectionChange::Clips {
            clips: vec![bass],
            mode: SelectMode::Replace,
        })));
    h.run_steps(3);
    section(&h, lang.inspector_group_source());
    h.get_by_role_and_label(Role::Label, "Bass");
    assert_eq!(h.state().ui().selection.clips, [bass].into());
    h.state_mut()
        .dispatch(Action::Ui(UiAction::TogglePanel(Panel::Browser)));
    h.state_mut()
        .dispatch(Action::Ui(UiAction::Select(SelectionChange::Clips {
            clips: Vec::new(),
            mode: SelectMode::Replace,
        })));
    h.state_mut()
        .dispatch(Action::Ui(UiAction::Select(SelectionChange::Tracks {
            tracks: Vec::new(),
            mode: SelectMode::Replace,
        })));
    h.run_steps(3);
    assert_eq!(h.state().ui().layout.sidebar, Some(SidebarArea::Browser));
    h.state_mut()
        .dispatch(Action::Ui(UiAction::Select(SelectionChange::Clips {
            clips: vec![lead_a],
            mode: SelectMode::Replace,
        })));
    h.run_steps(3);
    assert_eq!(h.state().ui().inspector.level, None);
    assert!(h.state().ui().selection.tracks.contains(&lead));
    // The inspector stayed open beside the browser and shows the clip again.
    section(&h, lang.inspector_group_time());
    h.get_by_role_and_label(Role::Button, &lang.inspector_path("Lead"))
        .click();
    h.run_steps(3);
    assert_eq!(h.state().ui().selection.tracks, [lead].into());
    assert!(h.state().ui().selection.clips.is_empty());
    assert!(h.state().ui().editor.clip.is_none());
    section(&h, lang.inspector_group_source());
}

#[test]
fn selected_notes_add_a_level_and_the_shortcut_opens_the_deepest() {
    let (app, clip, _) = s01();
    let mut h = harness(inspect(app));
    let lang = Lang::De;
    let notes = lang.inspector_clip_notes();
    let note_name = lang.inspector_level(notes);
    assert!(
        h.query_by_role_and_label(Role::Button, &note_name)
            .is_none()
    );
    let first = match &clip_of(h.state(), clip).content {
        komponist_model::ClipContent::Midi(midi) => midi.active().notes[0].id,
        _ => unreachable!(),
    };
    h.state_mut()
        .dispatch(Action::Ui(UiAction::Select(SelectionChange::Notes {
            notes: vec![first],
            mode: SelectMode::Replace,
        })));
    h.run_steps(3);
    h.get_by_role_and_label(Role::Button, &note_name);
    section(&h, lang.inspector_group_time());
    choose_level(&mut h, lang, notes);
    section(&h, notes);
    assert_eq!(h.state().ui().inspector.level, Some(InspectorLevel::Notes));
    choose_level(&mut h, lang, lang.inspector_section_track());
    h.key_press_modifiers(Modifiers::COMMAND, egui::Key::Num3);
    h.run_steps(3);
    section(&h, notes);
    h.key_press_modifiers(Modifiers::COMMAND, egui::Key::Num3);
    h.run_steps(3);
    assert!(!h.state().ui().layout.inspector);
}

#[test]
fn the_notes_level_edits_every_selected_pitch_by_the_same_offset() {
    use komponist_model::format::note_name;

    let (mut app, clip, _) = s01();
    let komponist_model::ClipContent::Midi(midi) = &clip_of(&app, clip).content else {
        unreachable!()
    };
    let selected: Vec<_> = midi
        .active()
        .notes
        .iter()
        .take(2)
        .map(|note| (note.id, note.pitch))
        .collect();
    app.dispatch(Action::Ui(UiAction::Select(SelectionChange::Notes {
        notes: selected.iter().map(|(id, _)| *id).collect(),
        mode: SelectMode::Replace,
    })));
    let mut h = harness(inspect(app));
    let lang = Lang::De;
    let group = lang.inspector_clip_notes();
    choose_level(&mut h, lang, group);
    let pitch = lang.piano_roll_note();
    let minimum = selected.iter().map(|(_, pitch)| *pitch).min().unwrap();
    let maximum = selected.iter().map(|(_, pitch)| *pitch).max().unwrap();
    assert_eq!(
        value_in(&h, group, Role::SpinButton, pitch),
        format!("{}–{}", note_name(minimum), note_name(maximum)),
    );
    enter(
        &mut h,
        group,
        Role::SpinButton,
        pitch,
        &note_name(minimum + 2),
    );
    let pitches = |app: &App| {
        let komponist_model::ClipContent::Midi(midi) = &clip_of(app, clip).content else {
            unreachable!()
        };
        selected
            .iter()
            .map(|(id, _)| {
                midi.active()
                    .notes
                    .iter()
                    .find(|note| note.id == *id)
                    .unwrap()
                    .pitch
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(
        pitches(h.state()),
        selected
            .iter()
            .map(|(_, pitch)| pitch + 2)
            .collect::<Vec<_>>()
    );
    h.state_mut().dispatch(Action::Edit(EditAction::Undo));
    assert_eq!(
        pitches(h.state()),
        selected.iter().map(|(_, pitch)| *pitch).collect::<Vec<_>>()
    );
}

#[test]
fn inspector_sections_fold_per_level() {
    let (app, ..) = s01();
    let mut h = harness(inspect(app));
    let lang = Lang::De;
    let clips = lang.inspector_section_clip();
    let time = lang.inspector_group_time();
    let clip_fold = lang.inspector_fold(time);
    h.get_by_role_and_label(Role::Button, &clip_fold).click();
    h.run_steps(3);
    assert!(
        section(&h, time)
            .query_by_role_and_label(Role::SpinButton, lang.inspector_clip_start())
            .is_none()
    );
    choose_level(&mut h, lang, lang.inspector_section_track());
    section(&h, lang.inspector_group_source());
    choose_level(&mut h, lang, clips);
    assert!(
        section(&h, time)
            .query_by_role_and_label(Role::SpinButton, lang.inspector_clip_start())
            .is_none()
    );
    h.get_by_role_and_label(Role::Button, &clip_fold).click();
    h.run_steps(3);
    section(&h, time).get_by_role_and_label(Role::SpinButton, lang.inspector_clip_start());
}

#[test]
fn the_group_path_and_mixed_list_change_the_shared_selection() {
    let project = demo_project();
    let lead = project.tracks[2].id;
    let clip = project.track(lead).unwrap().clips[0].id;
    let (project, group) = edits::add_bus(
        &project,
        edits::NewBus {
            name: Some("Melodie".to_owned()),
            ..edits::NewBus::group(vec![lead])
        },
    )
    .unwrap();
    let mut app = App::headless(project);
    app.dispatch(Action::Ui(UiAction::OpenClip(clip)));
    let mut h = harness(inspect(app));
    let lang = Lang::De;
    h.get_by_role_and_label(Role::Button, &lang.inspector_path("Melodie"))
        .click();
    h.run_steps(3);
    assert_eq!(h.state().ui().selection.tracks, [group].into());
    assert!(h.state().ui().selection.clips.is_empty());
    choose_level(&mut h, lang, lang.inspector_section_project());
    choose_level(&mut h, lang, lang.inspector_section_bus());
    section(&h, lang.inspector_section_bus());
    let (lead_a, lead_b) = {
        let project = h.state().project();
        let track = project.track(lead).unwrap();
        (track.clips[0].id, track.clips[2].id)
    };
    h.state_mut()
        .dispatch(Action::Ui(UiAction::Select(SelectionChange::Clips {
            clips: vec![lead_a, lead_b],
            mode: SelectMode::Replace,
        })));
    h.run_steps(3);
    h.get_by_role_and_label(Role::Label, &lang.inspector_clips_count(2));
    h.get_by_role_and_label(
        Role::Label,
        &format!("{} {}", lang.inspector_clip_start(), lang.inspector_mixed()),
    );
    h.state_mut()
        .dispatch(Action::Ui(UiAction::Select(SelectionChange::Tracks {
            tracks: vec![group],
            mode: SelectMode::Add,
        })));
    h.run_steps(3);
    h.get_by_role_and_label(Role::Label, &lang.inspector_objects_count(3));
    assert!(
        h.query_by_role_and_label(Role::SpinButton, lang.inspector_clip_start())
            .is_none()
    );
    section(&h, lang.inspector_section_selection())
        .get_by_role_and_label(Role::Button, &lang.inspector_path("Melodie"))
        .click();
    h.run_steps(3);
    assert_eq!(h.state().ui().selection.tracks, [group].into());
    assert!(h.state().ui().selection.clips.is_empty());
}

#[test]
fn inspector_k4b_levels_in_both_languages() {
    let mut results = SnapshotResults::new();
    for lang in [Lang::De, Lang::En] {
        let suffix = if lang == Lang::En { "-en" } else { "" };
        for (name, level) in [
            ("project", InspectorLevel::Project),
            ("track", InspectorLevel::Track),
            ("bus", InspectorLevel::Bus),
            ("master", InspectorLevel::Master),
            ("step", InspectorLevel::Clip),
            ("clip", InspectorLevel::Clip),
            ("notes", InspectorLevel::Notes),
        ] {
            let p = s01_project();
            let lead = p.tracks[2].id;
            let clip = p.tracks[2].clips[0].id;
            let (p, bus) = edits::add_bus(
                &p,
                edits::NewBus {
                    name: Some("Hall".to_owned()),
                    ..edits::NewBus::effect(vec![lead])
                },
            )
            .unwrap();
            let mut app = App::headless(p)
                .with_device_host(Box::new(FakeHost::new()))
                .with_lang(lang);
            match level {
                InspectorLevel::Project => {}
                InspectorLevel::Master => {
                    app.dispatch(Action::Ui(UiAction::Select(SelectionChange::Master)));
                }
                InspectorLevel::Clip if name == "step" => {
                    let step = app.project().tracks[0].clips[2].id;
                    app.dispatch(Action::Ui(UiAction::OpenClip(step)));
                }
                InspectorLevel::Bus => {
                    app.dispatch(Action::Ui(UiAction::Select(SelectionChange::Tracks {
                        tracks: vec![bus],
                        mode: SelectMode::Replace,
                    })))
                }
                _ => app.dispatch(Action::Ui(UiAction::OpenClip(clip))),
            }
            if level == InspectorLevel::Notes {
                let komponist_model::ClipContent::Midi(midi) = &clip_of(&app, clip).content else {
                    unreachable!()
                };
                app.dispatch(Action::Ui(UiAction::Select(SelectionChange::Notes {
                    notes: midi
                        .active()
                        .notes
                        .iter()
                        .take(2)
                        .map(|note| note.id)
                        .collect(),
                    mode: SelectMode::Replace,
                })));
            }
            app.ui_mut().inspector.level = Some(level);
            let mut h = crate::common::ui::harness_size(inspect(app), vec2(1600.0, 1000.0), 1.0);
            h.run_steps(3);
            // The approved concept shows the level tabs and their content without the arrangement:
            // only the right sidebar stays unmasked.
            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(1600.0, 1000.0));
            let left = komponist_app::layout::compute(screen, &h.state().ui().layout)
                .levels
                .left();
            h.mask(egui::Rect::from_min_max(
                egui::Pos2::ZERO,
                egui::pos2(left, 1000.0),
            ));
            h.mask(egui::Rect::from_min_max(
                egui::pos2(left, 0.0),
                egui::pos2(1600.0, komponist_tokens::size::TRANSPORT),
            ));
            h.mask(egui::Rect::from_min_max(
                egui::pos2(left, 1000.0 - komponist_tokens::size::STATUSBAR),
                egui::pos2(1600.0, 1000.0),
            ));
            let snapshot = format!("inspector-k4b-{name}{suffix}-1x");
            if std::env::var_os("KOMPONIST_INSPECTOR_PREVIEW").is_some() {
                h.render()
                    .unwrap()
                    .save(std::env::temp_dir().join(format!("{snapshot}.png")))
                    .unwrap();
            }
            h.snapshot(snapshot);
            results.extend_harness(&mut h);
        }
    }
    results.unwrap();
}
