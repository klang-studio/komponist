//! A sample-less pad bank shown as tabs (#577) with `kp-test-pads`: the card header names the pads
//! in both languages behind the overview page, a tab is local navigation, a note (an articulation
//! too) selects its pad's tab and lights its lamp, a step row of an articulation selects its pad,
//! and the step rows take the pads' and articulations' names.
//!
//! Skipped with a note when the fixture is missing (`scripts/build-test-plugins.sh`).

use crate::common::ui::{click_at, harness};
use crate::common::*;

use std::path::Path;
use std::time::Duration;

use egui::accesskit::{Role, Toggled};
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use egui_kittest::{Harness, SnapshotResults};

use komponist_app::actions::{SelectMode, SelectionChange, TransportAction};
use komponist_app::ui_state::DockTab;
use komponist_app::{Action, App, PluginAction, UiAction};
use komponist_i18n::Lang;
use komponist_model::edits::{self, NewClip, NewClipContent, NewTrack, StepRowSpec};
use komponist_model::{ClipId, DeviceId, PluginFormat, Project, Tick, TrackId};
use komponist_plugin_contract::native_layout::PadPresentation;
use komponist_plugin_manager::DeviceStatus;
use komponist_session::device_host::PluginCatalogHost as _;

const PADS: &str = "org.klang-studio.komponist.test-pads";

/// The fixture on a new track, its card in the dock: `None` without the fixture.
fn pads_app(dir: &Path, lang: Lang) -> Option<(App, TrackId, DeviceId)> {
    pads_app_with(dir, lang, |project, _| (project, ()))
        .map(|(app, track, device, _)| (app, track, device))
}

/// [`pads_app`] with `edit` applied to the project (given the new track) before the app starts.
fn pads_app_with<T>(
    dir: &Path,
    lang: Lang,
    edit: impl FnOnce(Project, TrackId) -> (Project, T),
) -> Option<(App, TrackId, DeviceId, T)> {
    let dirs = clap_fixture_dirs("pads-clap", "kp-test-pads.clap")?;
    let host = scan_fixture_host(dir, &dirs);
    let plugin = host
        .catalog()
        .entries()
        .iter()
        .find(|entry| entry.plugin.format == PluginFormat::Clap && entry.plugin.id == PADS)
        .expect("kp-test-pads in the fixture scan")
        .plugin
        .clone();
    let (project, track) = edits::add_track(
        &Project::new("Drum tabs"),
        NewTrack {
            name: Some("Kit".into()),
            hue: None,
            instrument: Some(plugin),
            index: None,
            arm_exclusive: false,
        },
    )
    .unwrap();
    let device = project.track(track)?.channel.instrument()?.1.id;
    let (project, extra) = edit(project, track);
    let mut app = app_with(project, host).with_lang(lang);
    app.dispatch(Action::Ui(UiAction::Select(SelectionChange::Tracks {
        tracks: vec![track],
        mode: SelectMode::Replace,
    })));
    app.dispatch(Action::Ui(UiAction::SetDockTab(DockTab::Devices)));
    step_until(&mut app, "the running fixture with its tab bank", |app| {
        let host = app.engine().host();
        host.status(device) == DeviceStatus::Ok
            && host
                .native_layout(device)
                .and_then(|layout| layout.pad_bank.as_ref())
                .is_some_and(|bank| bank.presentation == PadPresentation::Tabs)
    });
    Some((app, track, device, extra))
}

/// The page switch's tabs: `(name, selected)` in order.
fn tabs(h: &Harness<'_, App>) -> Vec<(String, bool)> {
    let pages = h.get_by_role_and_label(Role::RadioGroup, h.state().lang().devices_pages());
    pages
        .children()
        .filter(|node| node.accesskit_node().role() == Role::RadioButton)
        .map(|node| {
            let node = node.accesskit_node();
            (
                node.label().unwrap_or_default(),
                node.toggled() == Some(Toggled::True),
            )
        })
        .collect()
}

fn selected_tab(h: &Harness<'_, App>) -> String {
    tabs(h)
        .into_iter()
        .find_map(|(name, selected)| selected.then_some(name))
        .unwrap_or_default()
}

fn click_tab(h: &mut Harness<'_, App>, name: &str) {
    let tab = h
        .get_all_by_role_and_label(Role::RadioButton, name)
        .next()
        .unwrap_or_else(|| panic!("tab {name}"))
        .rect()
        .center();
    click_at(h, tab);
    h.run_steps(3);
}

/// Plays `key` live and waits until the fixture reports the hit on `pad`, still sounding.
fn strike(h: &mut Harness<'_, App>, track: TrackId, device: DeviceId, key: u8, pad: usize) {
    let hits_before = activity(h, device).map_or(0, |(hit, ..)| hit);
    for velocity in [100, 0] {
        h.state_mut()
            .dispatch(Action::Transport(TransportAction::LiveNote {
                track: Some(track),
                key,
                velocity,
            }));
    }
    let deadline = Deadline::after(PATIENCE);
    loop {
        h.step();
        if activity(h, device)
            .is_some_and(|(hit, last, sounding)| hit != hits_before && last == pad && sounding)
        {
            break;
        }
        assert!(!deadline.passed(), "the fixture did not report the hit");
        std::thread::sleep(Duration::from_millis(5));
    }
    h.run_steps(3);
}

/// The fixture's latest activity frame: the hit counter, the last pad hit and whether it sounds.
fn activity(h: &Harness<'_, App>, device: DeviceId) -> Option<(u32, usize, bool)> {
    let host = h.state().engine().host();
    let layout = host.native_layout(device)?;
    let bank = layout.pad_bank.as_ref()?;
    let tap = host.signal_tap(device, bank.activity_tap.as_deref()?)?;
    let (_, frame) = tap.pad_activity(bank.pads.len())?;
    Some((
        frame.hit,
        frame.last_pad,
        frame.playheads[frame.last_pad].is_some(),
    ))
}

#[test]
fn the_header_names_the_pads_as_tabs_behind_the_overview_in_both_languages() {
    let mut results = SnapshotResults::new();
    for (lang, names, snapshot) in [
        (Lang::De, ["Kit", "Bassdrum", "Snare"], "pad-tabs"),
        (Lang::En, ["Kit", "Kick", "Snare"], "pad-tabs-en"),
    ] {
        let dir = scratch(snapshot);
        let Some((mut app, _, _)) = pads_app(&dir, lang) else {
            return;
        };
        // Hold audio before the first frame so late blocks cannot reach the status bar.
        app.engine_mut().hold_engine().expect("engine held");
        let mut h = harness(app);
        // The overview page shows first; no pad grid.
        assert_eq!(
            tabs(&h),
            names.map(|name| (name.to_owned(), name == "Kit")),
            "{lang:?}"
        );
        assert!(
            h.get_all_by_role(Role::Button).all(|node| !node
                .accesskit_node()
                .label()
                .unwrap_or_default()
                .starts_with("Pad ")),
            "a tab bank draws no pad grid"
        );
        let volume = if lang == Lang::De {
            "Lautstärke"
        } else {
            "Volume"
        };
        assert!(
            h.query_by_role_and_label(Role::Slider, volume).is_some(),
            "{lang:?}"
        );
        // The fixture's bridge reports its realtime scheduling whenever it gets there, and the
        // notice depends on the test machine's permissions: the status bar is not part of the
        // snapshot.
        h.state_mut().ui_mut().status = None;
        h.step();
        let screen = h.ctx.content_rect();
        h.mask(egui::Rect::from_min_max(
            egui::pos2(
                screen.left(),
                screen.bottom() - komponist_tokens::size::STATUSBAR,
            ),
            screen.max,
        ));
        let cpu = h
            .get_by_role_and_label(Role::Status, h.state().lang().transport_cpu())
            .rect();
        h.mask(cpu.expand(2.0));
        h.snapshot(snapshot);
        results.extend_harness(&mut h);
    }
}

#[test]
fn a_tab_is_local_navigation_and_notes_select_their_pads_tab() {
    let dir = scratch("pad-tabs-notes");
    let Some((app, track, device)) = pads_app(&dir, Lang::En) else {
        return;
    };
    let before = app.project().clone();
    let mut h = harness(app);
    assert_eq!(selected_tab(&h), "Kit");

    // A click on a tab shows its pad's page and writes nothing.
    click_tab(&mut h, "Kick");
    assert_eq!(selected_tab(&h), "Kick");
    assert!(h.query_by_role_and_label(Role::Slider, "Level").is_some());
    click_tab(&mut h, "Kit");
    assert_eq!(selected_tab(&h), "Kit");
    assert_eq!(h.state().project(), &before);
    assert!(!h.state().dispatched().any(|action| matches!(
        action,
        Action::Edit(_)
            | Action::Plugin(PluginAction::SetParam { .. } | PluginAction::AuditionNote { .. })
    )));

    // „Follow input“ is on: the rimshot, an articulation, selects the snare's tab, the kick its own.
    strike(&mut h, track, device, 40, 1);
    assert_eq!(selected_tab(&h), "Snare");
    strike(&mut h, track, device, 36, 0);
    assert_eq!(selected_tab(&h), "Kick");
    // The cross-stick (37) as well, from the overview page.
    click_tab(&mut h, "Kit");
    strike(&mut h, track, device, 37, 1);
    assert_eq!(selected_tab(&h), "Snare");
}

fn add_step_clip(project: Project, track: TrackId, rows: &[(&str, u8)]) -> (Project, ClipId) {
    let clip = NewClip {
        start: Tick::ZERO,
        length: Tick(BAR),
        name: "Beat".into(),
        content: NewClipContent::Step {
            rows: rows
                .iter()
                .map(|&(name, note)| StepRowSpec {
                    name: name.into(),
                    note,
                })
                .collect(),
        },
    };
    edits::add_clip(&project, track, clip).unwrap()
}

#[test]
fn step_rows_take_the_pad_names_and_an_articulation_row_selects_its_pad() {
    let dir = scratch("pad-tabs-rows");
    // Stored names the instrument's names replace; 42 is no pad's note and keeps its own.
    let rows = [("A", 36), ("B", 38), ("C", 40), ("D", 37), ("Hat", 42)];
    let Some((mut app, _, _, clip)) = pads_app_with(&dir, Lang::De, |project, track| {
        add_step_clip(project, track, &rows)
    }) else {
        return;
    };
    // The step sequencer in the dock names the rows.
    app.dispatch(Action::Ui(UiAction::OpenClip(clip)));
    app.dispatch(Action::Ui(UiAction::SetDockTab(DockTab::Editor)));
    let mut h = harness(app);
    for name in ["Bassdrum", "Snare", "Rimshot", "Rimclick", "Hat"] {
        let label = h.state().lang().step_seq_row(name);
        assert!(
            h.query_by_role_and_label(Role::Button, &label).is_some(),
            "row {label}"
        );
    }
    // The clip stays open while the dock shows the devices.
    h.state_mut()
        .dispatch(Action::Ui(UiAction::SetDockTab(DockTab::Devices)));
    h.run_steps(3);
    assert_eq!(selected_tab(&h), "Kit");
    // The rimshot's row selects the snare and leaves the overview page.
    h.state_mut()
        .dispatch(Action::Ui(UiAction::Select(SelectionChange::Step {
            clip,
            row: 2,
            step: None,
        })));
    h.run_steps(4);
    assert_eq!(selected_tab(&h), "Snare");
    // Back to the overview, then the snare's other row: a row change of the same pad still
    // leaves the overview.
    click_tab(&mut h, "Kit");
    assert_eq!(selected_tab(&h), "Kit");
    h.state_mut()
        .dispatch(Action::Ui(UiAction::Select(SelectionChange::Step {
            clip,
            row: 1,
            step: None,
        })));
    h.run_steps(4);
    assert_eq!(selected_tab(&h), "Snare");
    // The kick's tab selects the kick's row (its primary note).
    click_tab(&mut h, "Bassdrum");
    assert_eq!(
        h.state().ui().selection.step.map(|cursor| cursor.row),
        Some(0)
    );
}

// ------------------------------------------------------------------------------------------------
// Rows from the instrument, the row menu, row selection opens the tab (#578)

#[test]
fn a_new_step_clip_takes_the_pads_then_their_default_row_articulations() {
    for (lang, rows) in [
        (Lang::De, [("Bassdrum", 36), ("Snare", 38), ("Rimshot", 40)]),
        (Lang::En, [("Kick", 36), ("Snare", 38), ("Rimshot", 40)]),
    ] {
        let dir = scratch(&format!("pad-tabs-new-rows-{}", lang.code()));
        let Some((app, track, _)) = pads_app(&dir, lang) else {
            return;
        };
        let track = app.project().track(track).unwrap();
        let got = komponist_app::step_rows::new_clip_rows(lang, track, app.engine().host())
            .expect("a pad bank gives step rows");
        let got: Vec<(&str, u8)> = got.iter().map(|r| (r.name.as_str(), r.note)).collect();
        // The cross-stick has no `default_row`: the row menu offers it.
        assert_eq!(got, rows, "{lang:?}");
    }
}

/// The open step clip on the fixture's track with the rows a new clip gets, in the dock's editor.
fn rows_app(dir: &Path, lang: Lang) -> Option<(App, DeviceId, ClipId)> {
    let rows = [("Bassdrum", 36), ("Snare", 38), ("Rimshot", 40)];
    let (mut app, _, device, clip) = pads_app_with(dir, lang, |project, track| {
        add_step_clip(project, track, &rows)
    })?;
    app.dispatch(Action::Ui(UiAction::OpenClip(clip)));
    app.dispatch(Action::Ui(UiAction::SetDockTab(DockTab::Editor)));
    Some((app, device, clip))
}

fn open_row_menu(h: &mut Harness<'_, App>, row: &str) {
    let label = h.state().lang().step_seq_row(row);
    let at = h
        .get_by_role_and_label(Role::Button, &label)
        .rect()
        .center();
    crate::common::ui::right_click(h, at);
    h.run_steps(2);
}

fn menu_items(h: &Harness<'_, App>) -> Vec<String> {
    h.query_all_by_role(Role::MenuItem)
        .filter_map(|node| node.accesskit_node().label())
        .collect()
}

fn select_row(h: &mut Harness<'_, App>, clip: ClipId, row: usize) {
    h.state_mut()
        .dispatch(Action::Ui(UiAction::Select(SelectionChange::Step {
            clip,
            row,
            step: None,
        })));
    h.run_steps(4);
}

fn rows(app: &App, clip: ClipId) -> Vec<(String, u8)> {
    let (_, c) = app.project().find_clip(clip).unwrap();
    let komponist_model::ClipContent::Step(steps) = &c.content else {
        panic!("step clip expected");
    };
    steps
        .rows
        .iter()
        .map(|r| (r.name.clone(), r.note))
        .collect()
}

/// The row menu with the snare's cross-stick in front, in both languages, next to
/// `step-seq-s03`.
#[test]
fn snapshots_of_the_row_menu() {
    let mut results = SnapshotResults::new();
    for (lang, items, snapshot) in [
        (
            Lang::De,
            [
                "Rimclick hinzufügen",
                "Andere Note hinzufügen",
                "Zeile entfernen",
            ],
            "step-seq-row-menu",
        ),
        (
            Lang::En,
            ["Add Cross-stick", "Add Other Note", "Remove Row"],
            "step-seq-row-menu-en",
        ),
    ] {
        let dir = scratch(snapshot);
        let Some((mut app, _, _)) = rows_app(&dir, lang) else {
            return;
        };
        app.engine_mut().hold_engine().expect("engine held");
        let mut h = harness(app);
        h.run_steps(3);
        open_row_menu(&mut h, "Snare");
        assert_eq!(menu_items(&h), items, "{lang:?}");
        assert!(
            h.query_by_label(&lang.step_seq_row_menu("Snare")).is_some(),
            "{lang:?}"
        );
        h.state_mut().ui_mut().status = None;
        h.step();
        let screen = h.ctx.content_rect();
        h.mask(egui::Rect::from_min_max(
            egui::pos2(
                screen.left(),
                screen.bottom() - komponist_tokens::size::STATUSBAR,
            ),
            screen.max,
        ));
        if let Some(cpu) = h.query_by_role_and_label(Role::Status, lang.transport_cpu()) {
            h.mask(cpu.rect().expand(2.0));
        }
        h.snapshot(snapshot);
        results.extend_harness(&mut h);
    }
}

/// The cross-stick from the row menu: a row below the snare, one undo step, selected, and its pad's
/// tab opens. Choosing a row again opens its tab after the overview was chosen; playback moves
/// neither the step selection nor, without „Follow input“, the tab.
#[test]
fn an_added_articulation_row_opens_its_tab_and_playback_leaves_the_selection() {
    let dir = scratch("pad-tabs-row-menu");
    let Some((app, device, clip)) = rows_app(&dir, Lang::De) else {
        return;
    };
    let mut h = harness(app);
    h.run_steps(3);
    open_row_menu(&mut h, "Snare");
    let item = h
        .get_by_role_and_label(Role::MenuItem, "Rimclick hinzufügen")
        .rect()
        .center();
    click_at(&mut h, item);
    h.run_steps(4);
    assert_eq!(
        rows(h.state(), clip),
        [
            ("Bassdrum", 36),
            ("Snare", 38),
            ("Rimclick", 37),
            ("Rimshot", 40)
        ]
        .map(|(name, note)| (name.to_owned(), note))
    );
    assert_eq!(h.state().undo_text().as_deref(), Some("Zeile hinzufügen"));
    assert_eq!(
        h.state().ui().selection.step.map(|cursor| cursor.row),
        Some(2)
    );
    // The new row's name comes from the instrument; the menu offers the cross-stick no more.
    assert!(
        h.query_by_role_and_label(Role::Button, "Zeile Rimclick")
            .is_some()
    );

    h.state_mut()
        .dispatch(Action::Ui(UiAction::SetDockTab(DockTab::Devices)));
    h.run_steps(4);
    assert_eq!(selected_tab(&h), "Snare", "the new row opened its pad");
    // Back to the overview, then the same row again.
    click_tab(&mut h, "Kit");
    select_row(&mut h, clip, 2);
    assert_eq!(selected_tab(&h), "Snare");

    // „Follow input“ off: playback of hits on the snare's rows leaves the kick's tab and row.
    let host = h.state().engine().host();
    let follow = host
        .native_layout(device)
        .and_then(|layout| layout.pad_bank.as_ref()?.follow_param)
        .expect("follow parameter");
    h.state_mut()
        .dispatch(Action::Plugin(PluginAction::SetParam {
            device,
            id: follow,
            value: 0.0,
        }));
    step_until(h.state_mut(), "follow off", |app| {
        app.engine().host().param_base(device, follow) == Some(0.0)
    });
    select_row(&mut h, clip, 0);
    assert_eq!(selected_tab(&h), "Bassdrum");
    for (row, step) in [(1, 0), (2, 4), (3, 8), (1, 12)] {
        h.state_mut()
            .dispatch(Action::Edit(komponist_app::EditAction::SetStep {
                clip,
                row,
                step,
                prop: komponist_model::edits::StepProp::On(true),
            }));
    }
    let hits_before = activity(&h, device).map_or(0, |(hit, ..)| hit);
    for action in [
        TransportAction::SetLoopRange(komponist_model::TickRange::new(Tick::ZERO, Tick(BAR))),
        TransportAction::Locate(Tick::ZERO),
        TransportAction::TogglePlay,
    ] {
        h.state_mut().dispatch(Action::Transport(action));
    }
    let deadline = Deadline::after(PATIENCE);
    while activity(&h, device).map_or(0, |(hit, ..)| hit) < hits_before + 3 {
        h.step();
        assert!(!deadline.passed(), "the fixture did not report the hits");
        std::thread::sleep(Duration::from_millis(5));
    }
    h.run_steps(3);
    assert_eq!(selected_tab(&h), "Bassdrum", "playback keeps the tab");
    assert_eq!(
        h.state().ui().selection.step.map(|cursor| cursor.row),
        Some(0)
    );
    // With „Follow input“ the hits choose the tab, still not the step row.
    h.state_mut()
        .dispatch(Action::Plugin(PluginAction::SetParam {
            device,
            id: follow,
            value: 1.0,
        }));
    step_until(h.state_mut(), "follow on", |app| {
        app.engine().host().param_base(device, follow) == Some(1.0)
    });
    let hits_before = activity(&h, device).map_or(0, |(hit, ..)| hit);
    let deadline = Deadline::after(PATIENCE);
    while selected_tab(&h) != "Snare"
        || activity(&h, device).map_or(0, |(hit, ..)| hit) == hits_before
    {
        h.step();
        assert!(!deadline.passed(), "a hit did not choose the snare's tab");
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(
        h.state().ui().selection.step.map(|cursor| cursor.row),
        Some(0),
        "hits never move the step row"
    );
    // A click on the open tab of the pad the hit chose brings the step row to that pad.
    h.state_mut()
        .dispatch(Action::Transport(TransportAction::TogglePlay));
    h.run_steps(3);
    click_tab(&mut h, "Snare");
    assert_eq!(selected_tab(&h), "Snare");
    assert_eq!(
        h.state().ui().selection.step.map(|cursor| cursor.row),
        Some(1),
        "an explicit choice moves the step row"
    );
}

/// Removing the selected first row selects the row that takes its place, and that row's pad
/// opens although the cursor's index stays 0.
#[test]
fn removing_the_selected_first_row_opens_the_next_rows_tab() {
    let dir = scratch("pad-tabs-remove-first");
    let Some((app, _, clip)) = rows_app(&dir, Lang::De) else {
        return;
    };
    let mut h = harness(app);
    h.state_mut()
        .dispatch(Action::Ui(UiAction::SetDockTab(DockTab::Devices)));
    h.run_steps(3);
    select_row(&mut h, clip, 0);
    assert_eq!(selected_tab(&h), "Bassdrum");
    h.state_mut()
        .dispatch(Action::Edit(komponist_app::EditAction::RemoveStepRow {
            clip,
            row: 0,
        }));
    h.run_steps(4);
    assert_eq!(rows(h.state(), clip)[0].0, "Snare");
    assert_eq!(
        h.state().ui().selection.step.map(|cursor| cursor.row),
        Some(0)
    );
    assert_eq!(selected_tab(&h), "Snare", "the new first row's pad opened");
    // Removing another row leaves the tab alone.
    h.state_mut()
        .dispatch(Action::Edit(komponist_app::EditAction::RemoveStepRow {
            clip,
            row: 1,
        }));
    h.run_steps(4);
    assert_eq!(selected_tab(&h), "Snare");
}
