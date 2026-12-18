//! The shell through `egui_kittest`: shortcuts, panels, edges, dock, focus, playback, the
//! accessibility tree and the snapshot next to S01.

use crate::common::ui::{
    H, W, click_at, double_click, drag, harness, harness_at, harness_size, run_until,
};
use crate::snapshot_region::popup_snapshot;
use egui::accesskit::{Role, Toggled};
use egui::{Event, Modifiers, PointerButton, pos2};
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use egui_kittest::{Harness, SnapshotResults};
use komponist_app::actions::ProjectAction;
use komponist_app::app::key_to_egui;
use komponist_app::keymap::{KeyScope, Keymap};
use komponist_app::ui_state::{DockTab, FocusArea, Overlay, Panel, SettingsSection, SidebarArea};
use komponist_app::{Action, App, UiAction};
use komponist_engine::TransportState;
use komponist_i18n::{Lang, de, en};
use komponist_model::Tick;
use komponist_model::fixtures::demo_project;
use komponist_tokens::size;

fn demo() -> App {
    App::headless(demo_project())
}

fn egui_mods(m: komponist_app::Modifiers) -> Modifiers {
    // `COMMAND` is Ctrl on Linux and ⌘ on macOS, as in the real input.
    let mut mods = Modifiers::NONE;
    if m.command {
        mods |= Modifiers::COMMAND;
    }
    Modifiers {
        alt: m.alt,
        shift: m.shift,
        ..mods
    }
}

#[test]
fn every_shortcut_dispatches_its_action() {
    let keymap = Keymap::default_bindings();
    for binding in keymap.bindings() {
        let mut app = demo();
        let area = match binding.scope {
            KeyScope::Global | KeyScope::Canvases => FocusArea::Arrangement,
            KeyScope::Area(area) => area,
        };
        if area == FocusArea::Dialog {
            app.dispatch(Action::Ui(UiAction::OpenSettings(SettingsSection::Audio)));
        } else {
            app.dispatch(Action::Ui(UiAction::Focus(area)));
        }
        let mut h = harness(app);
        h.state_mut().clear_dispatched();
        let chord = binding.chord;
        h.key_press_modifiers(egui_mods(chord.mods), key_to_egui(chord.key));
        h.run_steps(2);
        let got: Vec<&Action> = h.state().dispatched().collect();
        assert!(
            got.contains(&&binding.action),
            "{} ({:?}) should dispatch {:?}, got {got:?}",
            chord.label(Lang::De),
            binding.scope,
            binding.action
        );
    }
}

#[test]
fn tab_toggles_the_mixer_only_from_a_canvas() {
    let mut h = harness(demo());
    // Click into the inspector, the right sidebar: Tab moves the widget focus there, the layout
    // stays.
    assert!(h.state().ui().layout.inspector);
    let inspector = pos2(W - 100.0, 500.0);
    click_at(&mut h, inspector);
    assert_eq!(h.state().ui().focus, FocusArea::Inspector);
    h.key_press(egui::Key::Tab);
    h.run_steps(2);
    assert_eq!(h.state().ui().layout.dock_tab, DockTab::Editor);
    assert!(!h.state().ui().layout.dock_maximized);
    // Click into the arrangement: Tab maximises the mixer, Tab again restores.
    click_at(&mut h, pos2(800.0, 300.0));
    assert_eq!(h.state().ui().focus, FocusArea::Arrangement);
    h.key_press(egui::Key::Tab);
    h.run_steps(2);
    let l = h.state().ui().layout;
    assert_eq!(l.dock_tab, DockTab::Editor);
    assert!(l.mixer_view);
    h.key_press(egui::Key::Tab);
    h.run_steps(2);
    assert!(!h.state().ui().layout.dock_maximized);
}

#[test]
fn panels_collapse_and_open_again() {
    let mut h = harness(demo());
    h.key_press_modifiers(Modifiers::COMMAND, egui::Key::Num1);
    h.run_steps(2);
    assert_eq!(h.state().ui().layout.sidebar, None);
    // The rail opens it again.
    h.get_by_role_and_label(Role::Button, de::SHELL_BROWSER)
        .click();
    h.run_steps(2);
    assert_eq!(h.state().ui().layout.sidebar, Some(SidebarArea::Browser));
    // The inspector is the right sidebar, open beside the browser. Ctrl 3 folds it to its level
    // tabs and opens it again; the browser stays.
    assert!(h.state().ui().layout.inspector);
    h.key_press_modifiers(Modifiers::COMMAND, egui::Key::Num3);
    h.run_steps(2);
    assert!(!h.state().ui().layout.inspector);
    assert_eq!(h.state().ui().layout.sidebar, Some(SidebarArea::Browser));
    h.get_by_role_and_label(
        Role::Button,
        &Lang::De.inspector_level(de::INSPECTOR_SECTION_PROJECT),
    )
    .click();
    h.run_steps(2);
    assert!(h.state().ui().layout.inspector);
    h.key_press_modifiers(Modifiers::COMMAND, egui::Key::Num2);
    h.run_steps(2);
    assert_eq!(h.state().ui().layout.sidebar, Some(SidebarArea::Files));
    // The dock's caret collapses it to its tab strip, a tab opens it.
    h.get_by_role_and_label(Role::Button, de::DOCK_COLLAPSE)
        .click();
    h.run_steps(2);
    assert!(!h.state().ui().layout.dock_open);
    h.get_by_role_and_label(Role::Tab, de::DOCK_MIXER).click();
    h.run_steps(2);
    let l = h.state().ui().layout;
    assert!(l.dock_open);
    assert_eq!(l.dock_tab, DockTab::Mixer);
    h.get_by_role_and_label(Role::Button, de::DOCK_MAXIMIZE)
        .click();
    h.run_steps(2);
    assert!(h.state().ui().layout.dock_maximized);
    h.get_by_role_and_label(Role::Button, de::DOCK_MAXIMIZED)
        .click();
    h.run_steps(2);
    assert!(!h.state().ui().layout.dock_maximized);
}

#[test]
fn dock_editor_follows_selection_without_leaving_devices_and_opens_on_double_click() {
    let mut h = harness_size(demo(), egui::vec2(1024.0, 700.0), 1.0);
    h.run_steps(3);
    h.get_by_role_and_label(Role::Tab, de::DOCK_EDITOR);
    h.get_by_label(de::SHELL_NO_CLIP_OPEN);
    let first = h
        .get_by_role_and_label(Role::GridCell, "Clip Bass, Takt 1–8")
        .rect()
        .center();
    let second = h
        .get_by_role_and_label(Role::GridCell, "Clip Beat A, Takt 1–4")
        .rect()
        .center();
    click_at(&mut h, first);
    h.get_by_role_and_label(Role::Tab, "Bass · Piano Roll");
    assert!(!h.state().ui().layout.dock_maximized);

    h.get_by_role_and_label(Role::Tab, de::DOCK_DEVICES).click();
    h.run_steps(2);
    click_at(&mut h, second);
    assert_eq!(h.state().ui().layout.dock_tab, DockTab::Devices);
    h.get_by_role_and_label(Role::Tab, "Beat A · Step Sequencer");

    h.get_by_role_and_label(Role::Button, de::DOCK_COLLAPSE)
        .click();
    h.run_steps(2);
    let second = h
        .get_by_role_and_label(Role::GridCell, "Clip Beat A, Takt 1–4")
        .rect()
        .center();
    double_click(&mut h, second);
    assert_eq!(h.state().ui().layout.dock_tab, DockTab::Editor);
    assert!(h.state().ui().layout.dock_open);
    assert!(h.state().ui().layout.dock_maximized);
    h.get_by_role_and_label(Role::Tab, "Beat A · Step Sequencer");
}

#[test]
fn dock_uses_the_most_recent_clip_in_a_multiple_selection() {
    use komponist_app::actions::{SelectMode, SelectionChange};

    let mut app = demo();
    let lead = app.project().tracks[2].clips[0].id;
    let beat = app.project().tracks[0].clips[0].id;
    assert!(beat < lead);
    for (id, mode) in [(lead, SelectMode::Replace), (beat, SelectMode::Add)] {
        app.dispatch(Action::Ui(UiAction::Select(SelectionChange::Clips {
            clips: vec![id],
            mode,
        })));
    }
    let mut h = harness(app);
    assert_eq!(h.state().ui().selection.clips.len(), 2);
    assert_eq!(h.state().ui().editor.clip, Some(beat));
    h.get_by_role_and_label(Role::Tab, "Beat A · Step Sequencer");
    h.state_mut()
        .dispatch(Action::Edit(komponist_app::EditAction::RemoveClips(vec![
            beat,
        ])));
    h.run_steps(2);
    assert_eq!(h.state().ui().editor.clip, Some(lead));
    h.get_by_role_and_label(Role::Tab, "Lead A · Piano Roll");
}

#[test]
fn dock_t2_tabs_share_one_row_in_both_languages() {
    use komponist_app::actions::{SelectMode, SelectionChange};

    let mut results = SnapshotResults::new();
    for lang in [Lang::De, Lang::En] {
        let suffix = if lang == Lang::En { "-en" } else { "" };
        for (tab, mode) in [
            (DockTab::Editor, "editor"),
            (DockTab::Devices, "devices"),
            (DockTab::Mixer, "mixer"),
            (DockTab::Editor, "collapsed"),
        ] {
            let mut app = demo().with_lang(lang);
            let clip = app.project().tracks[0].clips[0].id;
            app.dispatch(Action::Ui(UiAction::Select(SelectionChange::Clips {
                clips: vec![clip],
                mode: SelectMode::Replace,
            })));
            app.dispatch(Action::Ui(UiAction::Select(SelectionChange::Step {
                clip,
                row: 0,
                step: Some(0),
            })));
            app.dispatch(Action::Ui(UiAction::SetDockTab(tab)));
            if mode == "collapsed" {
                app.dispatch(Action::Ui(UiAction::TogglePanel(Panel::Dock)));
            }
            let mut h = harness_size(app, egui::vec2(1024.0, 700.0), 1.0);
            h.run_steps(3);
            let step = lang.dock_tab_title("Beat A", lang.dock_step_sequencer());
            let tab_rect = h.get_by_role_and_label(Role::Tab, &step).rect();
            let max_rect = h
                .get_by_role_and_label(Role::Button, lang.dock_maximize())
                .rect();
            assert!(tab_rect.right() < max_rect.left());
            assert!((tab_rect.center().y - max_rect.center().y).abs() <= 1.0);
            if mode == "editor" {
                let automation = h
                    .get_by_role_and_label(Role::Button, lang.automation_clip())
                    .rect();
                let to_midi = h
                    .get_by_role_and_label(Role::Button, lang.step_seq_to_midi())
                    .rect();
                let ratchet = h
                    .get_by_role_and_label(Role::SpinButton, lang.step_seq_ratchet())
                    .rect();
                assert!(
                    ratchet.right() <= automation.left(),
                    "{lang:?}: {ratchet:?} overlaps {automation:?}"
                );
                assert!(automation.right() <= to_midi.left());
                assert!(to_midi.right() < max_rect.left());
            }
            if tab == DockTab::Devices && mode == "devices" {
                let add = h
                    .get_by_role_and_label(Role::Button, lang.devices_add())
                    .rect();
                assert!((add.center().y - tab_rect.center().y).abs() <= 1.0);
            }
            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1024.0, 700.0));
            let dock = komponist_app::layout::compute(screen, &h.state().ui().layout).dock;
            h.mask(egui::Rect::from_min_max(
                egui::Pos2::ZERO,
                pos2(screen.right(), dock.top()),
            ));
            h.snapshot(format!("dock-t2-{mode}{suffix}-1x"));
            results.extend_harness(&mut h);
        }
    }
    results.unwrap();
}

/// The dock strip is the i18n pilot: in English its tabs, buttons and accessible names switch.
#[test]
fn dock_strip_speaks_english() {
    let mut h = harness(demo().with_lang(Lang::En));
    assert_eq!(h.state().lang(), Lang::En);
    h.get_by_role_and_label(Role::Tab, en::DOCK_DEVICES);
    h.get_by_role_and_label(Role::Tab, en::DOCK_MIXER);
    h.get_by_role_and_label(Role::Button, en::DOCK_MAXIMIZE);
    h.get_by_role_and_label(Role::Tab, en::DOCK_EDITOR);
    h.get_by_role_and_label(Role::Button, en::DOCK_COLLAPSE)
        .click();
    h.run_steps(2);
    assert!(!h.state().ui().layout.dock_open);
    h.get_by_role_and_label(Role::Button, en::DOCK_EXPAND);
    assert!(h.query_by_label(de::DOCK_DEVICES).is_none());
}

#[test]
fn edges_resize_panels_and_double_click_resets() {
    let mut h = harness(demo());
    let edge = |h: &Harness<'_, App>, name: &str| {
        h.get_by_role_and_label(Role::Splitter, name)
            .rect()
            .center()
    };
    let from = edge(&h, de::SHELL_BROWSER_EDGE);
    drag(&mut h, from, pos2(330.0, from.y));
    assert_eq!(h.state().ui().layout.sizes[2].sidebar, Some(330.0));
    let from = edge(&h, de::SHELL_BROWSER_EDGE);
    drag(&mut h, from, pos2(900.0, from.y));
    assert_eq!(
        h.state().ui().layout.sizes[2].sidebar,
        Some(size::browser::MAX)
    );
    let from = edge(&h, de::SHELL_BROWSER_EDGE);
    double_click(&mut h, from);
    assert_eq!(h.state().ui().layout.sizes[2].sidebar, None);
    let from = edge(&h, de::SHELL_DOCK_EDGE);
    drag(&mut h, from, pos2(from.x, 515.0));
    let dock_bottom = H - size::STATUSBAR - size::PANEL_GAP;
    // Only the active tab's height changes (#593).
    let tab = h.state().ui().layout.dock_tab;
    let dock = |h: &Harness<'_, App>| h.state().ui().layout.sizes[2].dock_tabs;
    assert_eq!(dock(&h).get(tab), Some(dock_bottom - 515.0));
    for other in [DockTab::Editor, DockTab::Devices, DockTab::Mixer] {
        if other != tab {
            assert_eq!(dock(&h).get(other), None);
        }
    }
    let from = edge(&h, de::SHELL_DOCK_EDGE);
    drag(&mut h, from, pos2(from.x, 60.0));
    assert_eq!(dock(&h).get(tab), Some(H * 0.7));
    let from = edge(&h, de::SHELL_DOCK_EDGE);
    double_click(&mut h, from);
    assert_eq!(dock(&h).get(tab), None);
    // The inspector's edge sits left of its level tabs and measures from the right window edge.
    let from = edge(&h, de::SHELL_INSPECTOR_EDGE);
    let right = from.x + size::PANEL_GAP / 2.0 + 300.0;
    let to = pos2(from.x - 40.0, from.y);
    drag(&mut h, from, to);
    assert_eq!(h.state().ui().layout.sizes[2].inspector, Some(right - to.x));
    let from = edge(&h, de::SHELL_INSPECTOR_EDGE);
    drag(&mut h, from, pos2(100.0, from.y));
    assert_eq!(
        h.state().ui().layout.sizes[2].inspector,
        Some(size::inspector::MAX)
    );
    let from = edge(&h, de::SHELL_INSPECTOR_EDGE);
    double_click(&mut h, from);
    assert_eq!(h.state().ui().layout.sizes[2].inspector, None);
    // The edges are splitters with names.
    for name in [
        de::SHELL_BROWSER_EDGE,
        de::SHELL_INSPECTOR_EDGE,
        de::SHELL_DOCK_EDGE,
    ] {
        h.get_by_role_and_label(Role::Splitter, name);
    }
}

#[test]
fn space_plays_the_demo_through_the_null_backend() {
    let mut h = harness(demo());
    let position = |h: &Harness<'_, App>| {
        h.get_by_role_and_label(Role::Status, de::TRANSPORT_POSITION)
            .value()
            .unwrap_or_default()
    };
    assert_eq!(position(&h), "1.1.000");
    h.key_press(egui::Key::Space);
    run_until(&mut h, "a.engine().playhead() > Tick(960)", |a| {
        a.engine().playhead() > Tick(960)
    });
    assert_eq!(h.state().transport(), TransportState::Playing);
    h.step();
    assert_ne!(position(&h), "1.1.000", "the position advances");
    let play = h.get_by_role_and_label(Role::Button, de::TRANSPORT_PLAY);
    assert_eq!(play.accesskit_node().toggled(), Some(Toggled::True));
    h.key_press(egui::Key::Space);
    run_until(&mut h, "a.transport() == TransportState::Stopped", |a| {
        a.transport() == TransportState::Stopped
    });
}

#[test]
fn clicks_focus_areas_and_the_status_bar_follows() {
    let mut h = harness(demo());
    let lead = h.state().project().tracks[2].clone();
    h.state_mut()
        .dispatch(Action::Ui(UiAction::OpenClip(lead.clips[0].id)));
    h.run_steps(2);
    // The editor tab carries the clip name, the editor kind and the accent line (focused).
    let tab = h.get_by_role_and_label(Role::Tab, "Lead A · Piano Roll");
    assert_eq!(tab.accesskit_node().is_selected(), Some(true));
    assert_eq!(h.state().ui().focus, FocusArea::PianoRoll);
    let komponist_model::ClipContent::Midi(midi) = &lead.clips[0].content else {
        unreachable!("Lead A is a MIDI clip");
    };
    let notes = midi
        .active()
        .notes
        .iter()
        .take(2)
        .map(|note| note.id)
        .collect();
    h.state_mut().dispatch(Action::Ui(UiAction::Select(
        komponist_app::actions::SelectionChange::Notes {
            notes,
            mode: komponist_app::actions::SelectMode::Replace,
        },
    )));
    h.run_steps(2);
    h.get_by_role_and_label(Role::Label, "Lead A · 2 Noten ausgewählt");
    click_at(&mut h, pos2(800.0, 300.0));
    assert_eq!(h.state().ui().focus, FocusArea::Arrangement);
    h.get_by_role_and_label(Role::Label, "1 Clip ausgewählt");
    // The null backend of the headless app.
    h.get_by_role_and_label(
        Role::Button,
        &Lang::De.status_audio_settings("Kein Audio-Gerät · 48 kHz · 256 Samples · 5.3 ms"),
    );
}

#[test]
fn every_interactive_node_has_a_german_name() {
    let mut app = demo();
    let lead = app.project().tracks[2].clone();
    app.dispatch(Action::Ui(UiAction::OpenClip(lead.clips[0].id)));
    let h = harness(app);
    let interactive = [
        Role::Button,
        Role::Tab,
        Role::Splitter,
        Role::SpinButton,
        Role::RadioButton,
        Role::CheckBox,
        Role::Meter,
    ];
    let mut seen = 0;
    for node in h.root().children_recursive() {
        let n = node.accesskit_node();
        if interactive.contains(&n.role()) {
            seen += 1;
            let label = n.label().unwrap_or_default();
            assert!(!label.trim().is_empty(), "{:?} without a name", n.role());
        }
    }
    assert!(seen >= 15, "only {seen} interactive nodes");
    for name in [
        de::TRANSPORT_PLAY,
        de::TRANSPORT_STOP,
        de::TRANSPORT_RECORD,
        de::TRANSPORT_LOOP,
        de::TRANSPORT_METRONOME,
        de::TRANSPORT_COUNT_IN,
        de::TRANSPORT_MENU,
    ] {
        h.get_by_role_and_label(Role::Button, name);
    }
    h.get_by_role_and_label(Role::SpinButton, de::TRANSPORT_TEMPO);
    h.get_by_role_and_label(Role::Meter, de::TRANSPORT_MASTER);
}

#[test]
fn panel_sizes_are_saved_in_the_settings() {
    let dir = std::env::temp_dir().join(format!("komponist-shell-settings-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let path = dir.join("settings.json");
    let engine = komponist_session::engine_sync::EngineSync::null(Box::new(
        komponist_session::device_host::PluginHost::headless_fixture(),
    ));
    let app = App::new(
        komponist_model::Document::new(demo_project()),
        engine,
        komponist_app::settings::Settings::default(),
        Some(path.clone()),
    );
    let mut h = harness(app);
    h.state_mut().dispatch(Action::Ui(UiAction::ResizePanel {
        panel: Panel::Browser,
        size: 300.0,
    }));
    h.key_press_modifiers(Modifiers::COMMAND, egui::Key::J);
    h.run_steps(2);
    let saved = komponist_app::settings::Settings::load(&path).unwrap();
    assert_eq!(saved.panels.sizes[2].sidebar, Some(300.0));
    assert!(!saved.panels.show_dock);
    let _ = std::fs::remove_dir_all(&dir);
}

/// #221: a splitter drag writes the settings once, when it is released, not on every frame.
#[test]
fn a_splitter_drag_saves_the_settings_once_at_its_end() {
    let dir = std::env::temp_dir().join(format!("komponist-shell-drag-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("settings.json");
    let engine = komponist_session::engine_sync::EngineSync::null(Box::new(
        komponist_session::device_host::PluginHost::headless_fixture(),
    ));
    let app = App::new(
        komponist_model::Document::new(demo_project()),
        engine,
        komponist_app::settings::Settings::default(),
        Some(path.clone()),
    );
    let mut h = harness(app);
    assert!(!path.exists(), "nothing changed yet");
    // The browser's right edge, dragged in steps.
    let from = h
        .get_by_role_and_label(Role::Splitter, de::SHELL_BROWSER_EDGE)
        .rect()
        .center();
    let to = pos2(320.0, from.y);
    h.hover_at(from);
    h.step();
    h.drag_at(from);
    h.step();
    for i in 1..=6 {
        h.hover_at(from + (to - from) * (i as f32 / 6.0));
        h.step();
        assert!(
            !path.exists(),
            "frame {i} of the drag wrote the settings (width {:?})",
            h.state().ui().layout.sizes[2].sidebar
        );
    }
    assert_eq!(h.state().ui().layout.sizes[2].sidebar, Some(320.0));
    h.drop_at(to);
    h.run_steps(2);
    let saved = komponist_app::settings::Settings::load(&path).unwrap();
    assert_eq!(saved.panels.sizes[2].sidebar, Some(320.0));
    let _ = std::fs::remove_dir_all(&dir);
}

/// The S01 state: Lead A open in the piano roll (focused), playhead at 10.2.120, stopped.
fn s01() -> App {
    let mut app = demo();
    let lead = app.project().tracks[2].clone();
    app.dispatch(Action::Ui(UiAction::OpenClip(lead.clips[0].id)));
    app.dispatch(Action::Transport(komponist_app::TransportAction::Locate(
        Tick(36_000),
    )));
    app
}

/// The CPU readout depends on the machine; masked in the snapshots.
fn mask_cpu(h: &mut Harness<'_, App>) {
    // Label, bar and value.
    let cpu = h
        .get_by_role_and_label(Role::Status, de::TRANSPORT_CPU)
        .rect();
    h.mask(cpu.expand(2.0));
}

#[test]
fn snapshot_of_the_shell_in_english() {
    let mut h = harness_at(s01().with_lang(komponist_i18n::Lang::En), 1.0);
    run_until(&mut h, "the playhead at 10.2.120", |app| {
        app.engine().playhead() == Tick(36_000)
    });
    h.run_steps(2);
    let cpu = h
        .get_by_role_and_label(Role::Status, komponist_i18n::en::TRANSPORT_CPU)
        .rect();
    h.mask(cpu.expand(2.0));
    h.snapshot("shell-s01-en-1x");
}

#[test]
fn snapshots_of_the_shell() {
    let mut results = SnapshotResults::new();
    for ppp in [1.0, 2.0] {
        let mut h = harness_at(s01(), ppp);
        run_until(&mut h, "a.engine().playhead() == Tick(36_000)", |a| {
            a.engine().playhead() == Tick(36_000)
        });
        h.run_steps(2);
        mask_cpu(&mut h);
        h.snapshot(format!("shell-s01-{ppp}x"));
        results.extend_harness(&mut h);
    }

    // Everything collapsed: both rails and the shared dock row.
    let mut app = demo();
    for panel in [Panel::Browser, Panel::Inspector, Panel::Dock] {
        app.dispatch(Action::Ui(UiAction::TogglePanel(panel)));
    }
    let mut h = harness_at(app, 1.0);
    h.run_steps(3);
    mask_cpu(&mut h);
    h.snapshot("shell-collapsed-1x");
    results.extend_harness(&mut h);

    // S04: Tab from the arrangement, mixer maximised, Lead selected.
    for (lang, name) in [
        (Lang::De, "shell-mixer-1x"),
        (Lang::En, "shell-mixer-en-1x"),
    ] {
        let mut app = demo().with_lang(lang);
        let lead = app.project().tracks[2].id;
        app.dispatch(Action::Ui(UiAction::Select(
            komponist_app::actions::SelectionChange::Tracks {
                tracks: vec![lead],
                mode: komponist_app::actions::SelectMode::Replace,
            },
        )));
        app.dispatch(Action::Ui(UiAction::ToggleMixer));
        let mut h = harness_at(app, 1.0);
        h.run_steps(3);
        mask_cpu(&mut h);
        h.snapshot(name);
        results.extend_harness(&mut h);
    }
    results.unwrap();
}

/// Anchor the count-in to its siblings so a shifted button cannot follow its crop.
fn count_in_snapshot(h: &mut Harness<'_, App>, name: &str) -> egui_kittest::SnapshotResult {
    let [repeat, click, count] = [
        de::TRANSPORT_LOOP,
        de::TRANSPORT_METRONOME,
        de::TRANSPORT_COUNT_IN,
    ]
    .map(|label| h.get_by_role_and_label(Role::Button, label).rect());
    let stride = click.min - repeat.min;
    assert!(repeat.right() <= click.left() && click.right() <= count.left());
    assert_eq!(
        count,
        click.translate(stride),
        "{name}: misaligned count-in"
    );
    crate::snapshot_region::Frame::capture(h).compare(
        name,
        repeat.union(count),
        komponist_tokens::space::SPACE_2,
    )
}

/// The count-in button keeps its width without the bar count (owner, 2026-11-15): the icon
/// alone while it is off, the icon and "1" while it is on.
#[test]
fn the_count_in_button_shows_no_digit_while_off() {
    use komponist_app::TransportAction;
    let mut results = SnapshotResults::new();
    let mut widths = Vec::new();
    for off in [false, true] {
        for ppp in [1.0, 2.0] {
            let mut app = demo();
            for panel in [Panel::Browser, Panel::Dock] {
                app.dispatch(Action::Ui(UiAction::TogglePanel(panel)));
            }
            if off {
                app.dispatch(Action::Transport(TransportAction::ToggleCountIn));
            }
            let mut h = harness_at(app, ppp);
            h.run_steps(3);
            let width = h
                .get_by_role_and_label(Role::Button, de::TRANSPORT_COUNT_IN)
                .rect()
                .width();
            if ppp == 1.0 {
                widths.push(width);
            }
            if off {
                results.add(count_in_snapshot(
                    &mut h,
                    &format!("shell-count-in-off-{ppp}x"),
                ));
            }
        }
    }
    assert_eq!(widths[0], widths[1], "the button does not change its width");
    results.unwrap();
}

/// A project that carries a count-in of 12 bars (the edit limits new values, a loaded project may
/// not): the badge shows both digits inside the same fixed button, on or off alike.
#[test]
fn the_count_in_button_keeps_its_size_with_two_digits() {
    use komponist_app::TransportAction;
    let width_of = |h: &Harness<'_, App>| {
        h.get_by_role_and_label(Role::Button, de::TRANSPORT_COUNT_IN)
            .rect()
            .width()
    };
    let one = {
        let mut h = harness_at(demo(), 1.0);
        h.run_steps(3);
        width_of(&h)
    };
    let mut project = demo_project();
    project.count_in_bars = 12;
    let mut app = App::headless(project);
    for panel in [Panel::Browser, Panel::Dock] {
        app.dispatch(Action::Ui(UiAction::TogglePanel(panel)));
    }
    let mut h = harness_at(app, 2.0);
    h.run_steps(3);
    // The bars stand superscript inside the fixed button (button reference design).
    let twelve = width_of(&h);
    assert_eq!(twelve, one, "two digits fit the same button");
    let mut results = SnapshotResults::new();
    results.add(count_in_snapshot(&mut h, "shell-count-in-12-bars-2x"));
    h.state_mut()
        .dispatch(Action::Transport(TransportAction::ToggleCountIn));
    h.run_steps(3);
    assert_eq!(width_of(&h), one, "off, the button keeps its size");
    results.unwrap();
}

#[test]
fn an_armed_track_turns_letters_into_notes() {
    use komponist_app::{EditAction, TransportAction};
    let mut app = demo();
    app.dispatch(Action::Edit(EditAction::NewMidiTrack));
    let track = app.project().tracks.iter().find(|t| t.arm).unwrap().id;
    let note = |key, velocity| {
        Action::Transport(TransportAction::LiveNote {
            track: Some(track),
            key,
            velocity,
        })
    };
    let mut h = harness(app);
    h.state_mut().clear_dispatched();
    h.key_press(egui::Key::A);
    h.key_press(egui::Key::Z);
    h.key_press(egui::Key::L);
    h.run_steps(2);
    let got: Vec<Action> = h.state().dispatched().cloned().collect();
    assert!(
        got.contains(&note(60, 100)) && got.contains(&note(60, 0)),
        "{got:?}"
    );
    // Z plays G# instead of fitting the view (ARCHITECTURE §13.2).
    assert!(got.contains(&note(68, 100)));
    assert!(!got.contains(&Action::Ui(UiAction::ZoomToFit)));
    // Keys that are no notes keep their shortcut.
    assert!(got.contains(&Action::Transport(TransportAction::ToggleLoop)));
}

/// Opens the "⋯" menu as egui-mcp clicks: move, press and release in one batch.
fn open_menu(h: &mut Harness<'_, App>) {
    let at = h
        .get_by_role_and_label(Role::Button, de::TRANSPORT_MENU)
        .rect()
        .center();
    h.event(Event::PointerMoved(at));
    for pressed in [true, false] {
        crate::common::ui::button(h, at, PointerButton::Primary, pressed, Modifiers::NONE);
    }
    // Longer than the tooltip delay: the menu stays open.
    h.run_steps(60);
}

#[test]
fn the_menu_saves_under_a_new_name_and_goes_to_the_start_screen() {
    let mut h = harness(demo());
    open_menu(&mut h);
    h.get_by_label_contains("Speichern unter").click();
    h.run_steps(3);
    assert!(
        h.state()
            .dispatched()
            .any(|a| *a == Action::Project(ProjectAction::SaveAs))
    );
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    open_menu(&mut h);
    h.get_by_label_contains("Zum Startbildschirm").click();
    h.run_steps(3);
    assert_eq!(
        h.state().ui().screen,
        komponist_app::ui_state::Screen::Start
    );
}

#[test]
fn the_start_screen_asks_before_leaving_unsaved_changes() {
    let mut app = demo();
    app.dispatch(Action::Edit(komponist_app::EditAction::NewMidiTrack));
    assert!(app.doc().is_dirty());
    let mut h = harness(app);
    h.state_mut()
        .dispatch(Action::Project(ProjectAction::ShowStartScreen));
    h.run_steps(3);
    h.get_by_value("Änderungen speichern?");
    assert_eq!(
        h.state().ui().screen,
        komponist_app::ui_state::Screen::Project
    );
    h.get_by_label("Nicht speichern").click();
    h.run_steps(3);
    assert_eq!(
        h.state().ui().screen,
        komponist_app::ui_state::Screen::Start
    );
}

#[test]
fn the_menu_opens_the_export_dialog() {
    let mut h = harness(demo());
    open_menu(&mut h);
    h.get_by_label_contains("WAV exportieren").click();
    h.run_steps(3);
    assert!(matches!(
        h.state().ui().dialog,
        Some(komponist_app::ui_state::Dialog::Export(_))
    ));
    assert_eq!(h.state().ui().focus, FocusArea::Dialog);
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    assert!(h.state().ui().dialog.is_none());
}

/// WP-47a: Esc during any open gesture (a mixer fader here, which no canvas handles itself)
/// cancels it: `CancelGesture` through the app's remap, the selection stays.
#[test]
fn esc_cancels_an_open_gesture_for_every_canvas() {
    use komponist_app::EditAction;
    use komponist_model::edits::{ChannelProp, TrackProp};
    let mut h = harness(demo());
    let track = h.state().project().tracks[1].id;
    let before = h.state().project().tracks[1].channel.volume_db;
    h.state_mut()
        .dispatch(Action::Edit(EditAction::BeginGesture {
            label: "Lautstärke".to_owned(),
        }));
    h.state_mut()
        .dispatch(Action::Edit(EditAction::SetTrackProp {
            tracks: vec![track],
            prop: TrackProp::Channel(ChannelProp::VolumeDb(before - 3.0)),
        }));
    assert_eq!(
        h.state().project().tracks[1].channel.volume_db,
        before - 3.0
    );
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert_eq!(h.state().project().tracks[1].channel.volume_db, before);
    assert!(!h.state().doc().in_gesture());
}

/// WP-47a: the Esc that ends a text entry is not the shortcut's: the frame after a text field
/// lost the keyboard focus skips Esc, so the selection stays.
#[test]
fn the_esc_after_a_text_field_lost_focus_is_not_a_shortcut() {
    use komponist_app::actions::{SelectMode, SelectionChange};
    let mut h = harness(demo());
    let clip = h.state().project().tracks[2].clips[0].id;
    h.state_mut()
        .dispatch(Action::Ui(UiAction::Select(SelectionChange::Clips {
            clips: vec![clip],
            mode: SelectMode::Replace,
        })));
    // Ctrl F puts the focus into the browser's search field.
    h.key_press_modifiers(Modifiers::COMMAND, egui::Key::F);
    h.run_steps(3);
    assert!(
        h.ctx.egui_wants_keyboard_input(),
        "the search field has the focus"
    );
    // The field loses the focus (a click elsewhere) in the frame whose input has the Esc.
    h.ctx.memory_mut(|m| {
        if let Some(id) = m.focused() {
            m.surrender_focus(id);
        }
    });
    h.event(Event::Key {
        key: egui::Key::Escape,
        physical_key: Some(egui::Key::Escape),
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    });
    h.event(Event::Key {
        key: egui::Key::Escape,
        physical_key: Some(egui::Key::Escape),
        pressed: false,
        repeat: false,
        modifiers: Modifiers::NONE,
    });
    h.run_steps(2);
    assert!(
        h.state().ui().selection.clips.contains(&clip),
        "that Esc did not clear the selection"
    );
    assert!(
        !h.ctx.egui_wants_keyboard_input(),
        "the field stayed unfocused"
    );
    // The next Esc does (in the arrangement; the browser has its own use of Esc).
    h.state_mut()
        .dispatch(Action::Ui(UiAction::Focus(FocusArea::Arrangement)));
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert!(h.state().ui().selection.clips.is_empty());
}

/// The demo with plugin windows open for Surge XT (Pad), Hexa (Bass) and Dexed (Keys), in that
/// order, in `lang`.
fn with_plugin_windows(lang: Lang) -> (App, [komponist_model::DeviceId; 3]) {
    let mut app = demo().with_lang(lang);
    let device = |app: &App, track: usize| app.project().tracks[track].channel.devices[0].id;
    let devices = [device(&app, 3), device(&app, 1), device(&app, 4)];
    for d in devices {
        app.dispatch(Action::Plugin(komponist_app::PluginAction::OpenWindow(d)));
    }
    (app, devices)
}

#[test]
fn the_menu_lists_the_open_plugin_windows_under_fenster() {
    // No window open: no "Fenster" in the menu.
    let mut h = harness(demo());
    open_menu(&mut h);
    assert!(h.query_by_label(de::APP_MENU_WINDOW).is_none());

    let mut results = SnapshotResults::new();
    for lang in [Lang::De, Lang::En] {
        let (app, [surge, ..]) = with_plugin_windows(lang);
        let mut h = harness(app);
        let menu = match lang {
            Lang::De => de::TRANSPORT_MENU,
            Lang::En => en::TRANSPORT_MENU,
        };
        let at = h.get_by_role_and_label(Role::Button, menu).rect().center();
        click_at(&mut h, at);
        h.run_steps(60);
        h.get_by_label(lang.app_menu_window()).click();
        h.run_steps(3);
        // Project order: Bass, Pad, Keys; built-in names capitalised.
        let pad = lang.app_menu_plugin_window("Surge XT", "Pad");
        for label in [
            lang.app_menu_plugin_window("Hexa", "Bass"),
            pad.clone(),
            lang.app_menu_plugin_window("Dexed", "Keys"),
        ] {
            assert!(h.query_by_label(&label).is_some(), "{label}");
        }
        let suffix = match lang {
            Lang::De => "",
            Lang::En => "-en",
        };
        let trigger = h.get_by_role_and_label(Role::Button, menu).rect();
        results.add(popup_snapshot(
            &mut h,
            &format!("shell-menu-windows{suffix}-1x"),
            trigger,
        ));
        // A pick brings that window forward.
        h.get_by_label(&pad).click();
        h.run_steps(3);
        assert!(
            h.state()
                .dispatched()
                .any(|a| *a == Action::Plugin(komponist_app::PluginAction::FocusWindow(surge)))
        );
    }
}

#[test]
fn compact_sidebar_closes_after_escape_or_an_outside_click() {
    let mut h = harness_size(demo(), egui::vec2(1024.0, 700.0), 1.0);
    h.run_steps(3);
    assert_eq!(h.state().ui().layout.overlay, None);
    h.key_press_modifiers(Modifiers::COMMAND, egui::Key::Num2);
    h.run_steps(3);
    assert_eq!(
        h.state().ui().layout.overlay,
        Some(Overlay::Sidebar(SidebarArea::Files))
    );
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    assert_eq!(h.state().ui().layout.overlay, None);
    h.key_press_modifiers(Modifiers::COMMAND, egui::Key::Num3);
    h.run_steps(3);
    assert_eq!(h.state().ui().layout.overlay, Some(Overlay::Inspector));
    // The inspector slides in from the right edge with its level tabs on the inner side, clear of
    // the track headers on the left; a click beside it closes it.
    let tab = h
        .get_by_role_and_label(
            Role::Button,
            &Lang::De.inspector_level(de::INSPECTOR_SECTION_PROJECT),
        )
        .rect();
    assert!(tab.left() > 1024.0 - 260.0 - 1.0 && tab.right() < 1024.0 - 228.0 + 1.0);
    click_at(&mut h, pos2(400.0, 300.0));
    assert_eq!(h.state().ui().layout.overlay, None);
}

#[test]
fn compact_clip_open_maximises_editor_and_escape_restores_the_centre() {
    let mut h = harness_size(demo(), egui::vec2(1280.0, 800.0), 1.0);
    h.run_steps(3);
    let clip = h.state().project().tracks[2].clips[0].id;
    h.state_mut().dispatch(Action::Ui(UiAction::OpenClip(clip)));
    h.run_steps(3);
    assert!(h.state().ui().layout.dock_maximized);
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    assert!(!h.state().ui().layout.dock_maximized);
}

#[test]
fn responsive_shell_snapshots_in_both_languages() {
    let mut results = SnapshotResults::new();
    for lang in [Lang::De, Lang::En] {
        let suffix = if lang == Lang::En { "-en" } else { "" };
        for (width, height) in [(1600.0, 1000.0), (1280.0, 800.0), (1024.0, 700.0)] {
            let mut app = demo().with_lang(lang);
            let clip = app.project().tracks[2].clips[0].id;
            app.dispatch(Action::Ui(UiAction::Select(
                komponist_app::actions::SelectionChange::Clips {
                    clips: vec![clip],
                    mode: komponist_app::actions::SelectMode::Replace,
                },
            )));
            let mut h = harness_size(app, egui::vec2(width, height), 1.0);
            h.run_steps(3);
            // Both sidebars start open on docked widths; the compact window shows the inspector
            // overlay sliding in from the right.
            if width < 1200.0 {
                h.state_mut()
                    .dispatch(Action::Ui(UiAction::TogglePanel(Panel::Inspector)));
                h.run_steps(3);
            }
            if let Some(cpu) = h.query_by_role_and_label(Role::Status, lang.transport_cpu()) {
                h.mask(cpu.rect().expand(2.0));
            }
            h.snapshot(format!("shell-layout-c-{width}x{height}{suffix}-1x"));
            results.extend_harness(&mut h);
        }
    }
    results.unwrap();
}

#[test]
fn h2_centres_the_transport_and_leaves_clearance_at_the_minimum_width() {
    let mut results = SnapshotResults::new();
    for lang in [Lang::De, Lang::En] {
        let suffix = if lang == Lang::En { "-en" } else { "" };
        for (width, height) in [(1600.0, 1000.0), (1024.0, 700.0)] {
            let wide = width == 1600.0;
            let mut app = demo().with_lang(lang);
            app.dispatch(Action::Edit(komponist_app::EditAction::SetProjectProp(
                komponist_model::edits::ProjectProp::Tempo(komponist_model::Tempo::new(125.0)),
            )));
            let mut h = harness_size(app, egui::vec2(width, height), 1.0);
            h.run_steps(3);

            let start = h
                .get_by_role_and_label(Role::Button, lang.transport_start())
                .rect();
            let record = h
                .get_by_role_and_label(Role::Button, lang.transport_record())
                .rect();
            let readout = h
                .get_by_role_and_label(Role::Status, lang.transport_position())
                .rect();
            // The inspector's Projekt level has fields with the same names further down.
            let in_header = |label: &str| {
                h.query_all_by_role_and_label(Role::SpinButton, label)
                    .map(|node| node.rect())
                    .min_by(|a, b| a.top().total_cmp(&b.top()))
                    .expect("a header field")
            };
            let tempo = in_header(lang.transport_tempo());
            let signature = in_header(lang.transport_meter());
            let count_in = h.get_by_label(lang.transport_count_in()).rect();
            let view = h.get_by_role_and_label(Role::RadioGroup, lang.transport_view());
            let mixer = view
                .get_by_role_and_label(Role::RadioButton, lang.dock_mixer())
                .rect();
            let master = h
                .get_by_role_and_label(Role::Meter, lang.transport_master())
                .rect();
            assert!(mixer.right() <= start.left() && record.right() < readout.left());
            assert!(readout.right() <= tempo.left() && tempo.right() < signature.left());
            assert!(signature.right() < count_in.left() && count_in.right() < master.left());
            let centre = start.left().midpoint(count_in.right());
            assert!(
                (centre / width - if wide { 0.5 } else { 0.52 }).abs() < 0.006,
                "{centre}"
            );

            let cpu = h.query_by_role_and_label(Role::Status, lang.transport_cpu());
            assert_eq!(cpu.is_some(), wide);
            assert_eq!(
                h.query_by_role_and_label(Role::Status, lang.transport_time())
                    .is_some(),
                wide
            );
            assert_eq!(
                h.query_by_role_and_label(Role::Button, lang.transport_undo())
                    .is_some(),
                wide
            );
            if let Some(cpu) = cpu {
                h.mask(cpu.rect().expand(2.0));
            } else {
                let meter = h.get_by_role_and_label(Role::Meter, lang.transport_master());
                assert!(
                    meter
                        .accesskit_node()
                        .description()
                        .unwrap_or_default()
                        .contains(lang.transport_cpu())
                );
            }
            let header =
                komponist_app::layout::compute(h.ctx.content_rect(), &h.state().ui().layout)
                    .transport;
            for control in [
                mixer, start, record, readout, tempo, signature, count_in, master,
            ] {
                assert!(
                    header.contains_rect(control),
                    "{control:?} outside {header:?}"
                );
            }
            results.add(crate::snapshot_region::Frame::capture(&mut h).compare(
                &format!("header-h2-{width}{suffix}-1x"),
                header,
                0.0,
            ));
        }
    }
    results.unwrap();
}

#[test]
fn h2_header_edits_the_meter_and_switches_the_centre() {
    let lang = Lang::En;
    let mut h = harness(demo().with_lang(lang));
    let undo = |h: &Harness<'_, App>| {
        h.get_by_role_and_label(Role::Button, lang.transport_undo())
            .rect()
    };
    let redo = |h: &Harness<'_, App>| {
        h.get_by_role_and_label(Role::Button, lang.transport_redo())
            .rect()
    };
    assert!(
        h.get_by_role_and_label(Role::Button, lang.transport_undo())
            .accesskit_node()
            .is_disabled()
    );
    let time_signature = h
        .get_by_role_and_label(Role::SpinButton, lang.transport_meter())
        .rect();
    double_click(&mut h, time_signature.center());
    h.input_mut().events.push(Event::Text("7/8".to_owned()));
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    assert_eq!(
        h.state().project().meter,
        komponist_model::Meter { num: 7, den: 8 }
    );

    let position = undo(&h).center();
    click_at(&mut h, position);
    assert_eq!(h.state().project().meter, komponist_model::Meter::FOUR_FOUR);
    let position = redo(&h).center();
    click_at(&mut h, position);
    assert_eq!(
        h.state().project().meter,
        komponist_model::Meter { num: 7, den: 8 }
    );

    let mixer = h
        .get_by_role_and_label(Role::RadioButton, lang.dock_mixer())
        .rect();
    click_at(&mut h, mixer.center());
    assert!(h.state().ui().layout.mixer_view);
    let arrangement = h
        .get_by_role_and_label(Role::RadioButton, lang.shell_arrangement())
        .rect();
    click_at(&mut h, arrangement.center());
    assert!(!h.state().ui().layout.mixer_view);
}
