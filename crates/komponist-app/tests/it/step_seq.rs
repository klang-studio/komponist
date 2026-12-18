//! The step sequencer (WP-42) through `egui_kittest`: one test per row of the S03 notes, the
//! toolbar, the lane, the accessibility tree, and the snapshot next to the S03 reference.

use crate::common::ui::{self, H, W, button, click_with, double_click, harness_at, run_until};
use egui::accesskit::{Role, Toggled};
use egui::{Event, Modifiers, PointerButton, Pos2, Rect, pos2, vec2};
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use egui_kittest::{Harness, SnapshotResults};
use komponist_app::actions::SelectionChange;
use komponist_app::ui_state::{FocusArea, Panel, StepLane};
use komponist_app::{Action, App, EditAction, TransportAction, UiAction};
use komponist_engine::TransportState;
use komponist_i18n::{Lang, de};
use komponist_model::edits::{StepClipProp, StepProp};
use komponist_model::fixtures::demo_project;
use komponist_model::{ClipContent, ClipId, Meter, Project, StepClip, Tick, TickRange, TrackId};

/// Dock height of the screens (`ks-view.js` `geo`: 380); the app's default is 320.
const S03_DOCK: f32 = 380.0;
const BAR: i64 = Meter::FOUR_FOUR.ticks_per_bar();
/// Start of "Beat B" (bar 9).
const BEAT_B_START: Tick = Tick(8 * BAR);

/// [`ui::harness`] with the actions of the first frames forgotten.
fn step_harness(app: App) -> Harness<'static, App> {
    let mut h = ui::harness(app);
    h.state_mut().clear_dispatched();
    h
}

/// Node `role` / `label` in the dock: the inspector (WP-43) shows the step clip's fields under
/// the same names, so take the one right of it.
fn in_dock<'h>(h: &'h Harness<'_, App>, role: Role, label: &'h str) -> egui_kittest::Node<'h> {
    // The inspector, the right sidebar, has fields with the same names.
    h.query_all_by_role_and_label(role, label)
        .min_by(|a, b| a.rect().left().total_cmp(&b.rect().left()))
        .unwrap_or_else(|| panic!("no {label} in the dock"))
}

/// The step check boxes ("Step 5, Kick, an, …"); the inspector has check boxes too.
fn step_boxes(h: &Harness<'_, App>) -> usize {
    h.get_all_by_role(Role::CheckBox)
        .filter(|n| {
            n.accesskit_node()
                .label()
                .is_some_and(|l| l.starts_with("Step "))
        })
        .count()
}

fn ui(a: UiAction) -> Action {
    Action::Ui(a)
}

fn edit(e: EditAction) -> Action {
    Action::Edit(e)
}

/// The drum track and its "Beat B" clip at bar 9 (S03).
fn beat_b(app: &App) -> (TrackId, ClipId) {
    let drums = &app.project().tracks[0];
    (drums.id, drums.clips[2].id)
}

/// The step pattern of `clip`.
fn pattern(app: &App, clip: ClipId) -> StepClip {
    let (_, c) = app.project().find_clip(clip).expect("clip");
    match &c.content {
        ClipContent::Step(s) => s.clone(),
        ClipContent::Midi(_) | ClipContent::Audio(_) => panic!("not a step clip"),
    }
}

/// `project` with "Beat B" open in the step sequencer.
fn reference_opened_in(project: Project) -> App {
    let mut app = App::headless(project);
    let (_, clip) = beat_b(&app);
    app.dispatch(ui(UiAction::OpenClip(clip)));
    app
}

fn opened_in(project: Project) -> App {
    let mut app = App::headless(project);
    let (_, clip) = beat_b(&app);
    app.dispatch(ui(UiAction::OpenClip(clip)));
    app
}

/// The demo with "Beat B" open in the step sequencer.
fn opened() -> App {
    opened_in(demo_project())
}

/// The S03 state in `project` (the demo): "Beat B" with the pattern of `Screens.dc.html`
/// `PADS`, `prob`, `ratch` and swing 12 %, the cursor on step 11 of "Closed Hat", the dock 380 high
/// as in the screens, playhead at 10.2.120.
fn s03_in(project: Project) -> App {
    let mut app = reference_opened_in(project);
    let (_, clip) = beat_b(&app);
    let set = |row, step, prop| {
        edit(EditAction::SetStep {
            clip,
            row,
            step,
            prop,
        })
    };
    let actions = [
        set(3, 15, StepProp::On(true)),
        set(3, 15, StepProp::Velocity(60)),
        set(6, 7, StepProp::On(true)),
        set(6, 7, StepProp::Velocity(64)),
        set(7, 5, StepProp::On(true)),
        set(7, 5, StepProp::Velocity(60)),
        set(7, 9, StepProp::On(true)),
        set(7, 9, StepProp::Velocity(58)),
        set(3, 2, StepProp::Probability(50)),
        set(3, 10, StepProp::Probability(50)),
        set(7, 9, StepProp::Probability(75)),
        set(3, 15, StepProp::Ratchet(3)),
        set(0, 14, StepProp::Ratchet(2)),
        edit(EditAction::SetStepClipProp {
            clip,
            prop: StepClipProp::Swing(0.12),
        }),
        ui(UiAction::Select(SelectionChange::Step {
            clip,
            row: 3,
            step: Some(10),
        })),
        ui(UiAction::ResizePanel {
            panel: Panel::Dock,
            size: S03_DOCK,
        }),
        Action::Transport(TransportAction::Locate(Tick(36_000))),
    ];
    for a in actions {
        app.dispatch(a);
    }
    app
}

fn s03() -> App {
    s03_in(demo_project())
}

/// The CPU readout depends on the machine; masked in the snapshots.
fn mask_cpu(h: &mut Harness<'_, App>, lang: Lang) {
    if let Some(cpu) = h.query_by_role_and_label(Role::Status, lang.transport_cpu()) {
        h.mask(cpu.rect().expand(2.0));
    }
}

/// The same screen in English (#5).
#[test]
fn snapshot_next_to_s03_in_english() {
    let mut h = harness_at(s03().with_lang(Lang::En), 1.0);
    run_until(&mut h, "a.engine().playhead() == Tick(36_000)", |a| {
        a.engine().playhead() == Tick(36_000)
    });
    h.run_steps(2);
    mask_cpu(&mut h, Lang::En);
    h.snapshot("step-seq-s03-en-1x");
}

#[test]
fn snapshots_next_to_s03() {
    let mut results = SnapshotResults::new();
    for ppp in [1.0, 2.0] {
        let mut h = harness_at(s03(), ppp);
        run_until(&mut h, "a.engine().playhead() == Tick(36_000)", |a| {
            a.engine().playhead() == Tick(36_000)
        });
        h.run_steps(2);
        mask_cpu(&mut h, Lang::De);
        h.snapshot(format!("step-seq-s03-{ppp}x"));
        results.extend_harness(&mut h);
    }

    results.unwrap();
}

#[test]
fn snapshots_of_the_running_light_and_compact_32_step_pattern() {
    let mut results = SnapshotResults::new();
    for (lang, suffix) in [(Lang::De, ""), (Lang::En, "-en")] {
        // Loop step 5 of Beat B so the highlight stays on one column.
        let mut app = s03().with_lang(lang);
        let step5 = Tick(BEAT_B_START.0 + 4 * 240);
        for action in [
            TransportAction::SetLoopRange(TickRange::new(step5, Tick(step5.0 + 240))),
            TransportAction::Locate(step5),
            TransportAction::TogglePlay,
        ] {
            app.dispatch(Action::Transport(action));
        }
        let mut h = harness_at(app, 1.0);
        run_until(&mut h, "playback at step 5", |a| {
            a.transport() == TransportState::Playing && a.engine().playhead() > step5
        });
        h.run_steps(2);
        let p = h.state().engine().playhead();
        assert!(p >= step5 && p.0 < step5.0 + 240, "{p:?}");
        let dock_top = H - komponist_tokens::size::STATUSBAR - S03_DOCK;
        h.mask(Rect::from_min_size(Pos2::ZERO, vec2(W, dock_top)));
        h.snapshot(format!("step-seq-running{suffix}-1x"));
        results.extend_harness(&mut h);
        drop(h);

        let mut app = s03().with_lang(lang);
        let (_, clip) = beat_b(&app);
        app.dispatch(edit(EditAction::SetStepClipProp {
            clip,
            prop: StepClipProp::LengthSteps(32),
        }));
        // Keep the second half populated with the pad hits of the first bar.
        for (row, cells) in pattern(&app, clip).rows.iter().enumerate() {
            for (step, cell) in cells
                .steps
                .iter()
                .take(16)
                .enumerate()
                .filter(|(_, s)| s.on)
            {
                for prop in [
                    StepProp::On(true),
                    StepProp::Velocity(cell.velocity),
                    StepProp::Probability(cell.probability),
                    StepProp::Ratchet(cell.ratchet),
                ] {
                    app.dispatch(edit(EditAction::SetStep {
                        clip,
                        row,
                        step: step + 16,
                        prop,
                    }));
                }
            }
        }
        app.ui_mut().layout.dock_maximized = false;
        app.ui_mut().layout.sizes[0].dock_tabs = komponist_app::ui_state::DockHeights::all(290.0);
        let mut h = ui::harness_size(app, vec2(1024.0, 700.0), 1.0);
        run_until(&mut h, "playhead at 10.2.120", |app| {
            app.engine().playhead() == Tick(36_000)
        });
        h.run_steps(3);
        assert_eq!(step_boxes(&h), 32 * 8);
        let ratchet = in_dock(&h, Role::SpinButton, lang.step_seq_ratchet()).rect();
        let to_midi = in_dock(&h, Role::Button, lang.step_seq_to_midi()).rect();
        assert!(ratchet.right() < to_midi.left());
        assert!(ratchet.top() < to_midi.bottom() && to_midi.top() < ratchet.bottom());
        mask_cpu(&mut h, lang);
        h.snapshot(format!("step-seq-compact{suffix}-1x"));
        results.extend_harness(&mut h);
    }
    results.unwrap();
}

// ------------------------------------------------------------------------------------------------
// Pointer helpers

/// The AccessKit node name prefix of step `step` (0-based) of `row`: "Step 5, Kick, ".
fn step_label(row: &str, step: usize) -> String {
    format!("Step {}, {row}, ", step + 1)
}

/// Centre of step `step` of `row` on screen.
fn step_pos(h: &Harness<'_, App>, row: &str, step: usize) -> Pos2 {
    h.get_by_label_contains(&step_label(row, step))
        .rect()
        .center()
}

#[test]
fn step_grid_cells_follow_their_rows_and_columns() {
    let h = step_harness(opened());
    let cell = |row, step| h.get_by_label_contains(&step_label(row, step)).rect();
    let kick = cell("Kick", 0);
    let next = cell("Kick", 1);
    let snare = cell("Snare", 0);
    assert!(kick.width() > 0.0 && kick.height() > 0.0, "{kick:?}");
    assert_eq!(kick.y_range(), next.y_range());
    assert_eq!(kick.x_range(), snare.x_range());
    assert!(kick.right() <= next.left(), "{kick:?} overlaps {next:?}");
    assert!(kick.bottom() <= snare.top(), "{kick:?} overlaps {snare:?}");
}

/// The accessible name of step `step` of `row`.
fn step_name(h: &Harness<'_, App>, row: &str, step: usize) -> String {
    h.get_by_label_contains(&step_label(row, step))
        .accesskit_node()
        .label()
        .unwrap_or_default()
}

/// Presses at `from`, moves through `path` one frame per point, releases at the last point.
fn drag_along(h: &mut Harness<'_, App>, from: Pos2, path: &[Pos2], modifiers: Modifiers) {
    h.event(Event::PointerMoved(from));
    button(h, from, PointerButton::Primary, true, modifiers);
    h.step();
    let mut last = from;
    for p in path {
        h.event(Event::PointerMoved(*p));
        h.step();
        last = *p;
    }
    button(h, last, PointerButton::Primary, false, modifiers);
    h.run_steps(2);
}

fn step_of(app: &App, clip: ClipId, row: usize, step: usize) -> komponist_model::Step {
    pattern(app, clip).rows[row].steps[step]
}

// ------------------------------------------------------------------------------------------------
// S03 notes, one test per row

/// "Klick / Ziehen ↔: Step an oder aus / mehrere Steps in einer Zeile malen."
#[test]
fn click_and_sideways_drag_paint_steps_in_one_row() {
    let mut h = step_harness(opened());
    let (_, clip) = beat_b(h.state());
    // Click: Kick step 2 turns on (velocity 100), a second click turns it off.
    assert!(!step_of(h.state(), clip, 0, 1).on);
    h.get_by_label_contains(&step_label("Kick", 1)).click();
    h.run_steps(2);
    assert!(step_of(h.state(), clip, 0, 1).on);
    assert_eq!(step_name(&h, "Kick", 1), "Step 2, Kick, an, Velocity 100");
    h.get_by_label_contains(&step_label("Kick", 1)).click();
    h.run_steps(2);
    assert!(!step_of(h.state(), clip, 0, 1).on);
    assert_eq!(step_name(&h, "Kick", 1), "Step 2, Kick, aus");

    // Drag ↔ from an off step paints on; leaving the row does not paint other rows.
    let from = step_pos(&h, "Snare", 1);
    let path = [
        step_pos(&h, "Snare", 2),
        step_pos(&h, "Clap", 3),
        step_pos(&h, "Clap", 4),
    ];
    drag_along(&mut h, from, &path, Modifiers::NONE);
    let snare = pattern(h.state(), clip).rows[1].steps;
    assert!((1..=4).all(|i| snare[i].on), "Snare 2–5 painted on");
    assert!(
        !pattern(h.state(), clip).rows[2].steps[3].on,
        "Clap untouched"
    );
    // One drag, one undo step: undo takes the whole stroke back, nothing before it.
    h.state_mut().dispatch(edit(EditAction::Undo));
    let snare = pattern(h.state(), clip).rows[1].steps;
    assert!(
        (1..=3).all(|i| !snare[i].on),
        "one undo removes the whole stroke"
    );
    assert!(snare[4].on, "Snare step 5 was set before");
    h.state_mut().dispatch(edit(EditAction::Undo));
    assert!(
        step_of(h.state(), clip, 0, 1).on,
        "the next undo is the click before"
    );
    h.state_mut().dispatch(edit(EditAction::Redo));
    h.run_steps(2);

    // Drag ↔ from a set step paints off: Closed Hat steps 1 and 3 are set, 2 is not.
    assert!(step_of(h.state(), clip, 3, 0).on && step_of(h.state(), clip, 3, 2).on);
    let from = step_pos(&h, "Closed Hat", 0);
    let path = [step_pos(&h, "Closed Hat", 1), step_pos(&h, "Closed Hat", 2)];
    drag_along(&mut h, from, &path, Modifiers::NONE);
    let hat = pattern(h.state(), clip).rows[3].steps;
    assert!(!hat[0].on && !hat[1].on && !hat[2].on);
    assert!(hat[4].on, "steps the pointer did not reach stay");
}

/// "Ziehen ↕ auf Step: Velocity, Helligkeit folgt dem Wert, Lane zeigt die Zeile."
#[test]
fn vertical_drag_on_a_step_sets_its_velocity_and_the_lane_shows_the_row() {
    let mut app = opened();
    app.dispatch(ui(UiAction::ResizePanel {
        panel: Panel::Dock,
        size: S03_DOCK,
    }));
    let mut h = step_harness(app);
    let (_, clip) = beat_b(h.state());
    // Snare step 5 has velocity 110; 30 px down in small moves: 80.
    let from = step_pos(&h, "Snare", 4);
    let path: Vec<Pos2> = (1..=6).map(|k| from + vec2(0.0, 5.0 * k as f32)).collect();
    drag_along(&mut h, from, &path, Modifiers::NONE);
    let s = step_of(h.state(), clip, 1, 4);
    assert!(s.on, "a velocity drag keeps the step on");
    assert_eq!(s.velocity, 80);
    assert_eq!(step_name(&h, "Snare", 4), "Step 5, Snare, an, Velocity 80");
    // Up past the top: clamped to 127.
    let from = step_pos(&h, "Snare", 4);
    let path: Vec<Pos2> = (1..=12).map(|k| from - vec2(0.0, 6.0 * k as f32)).collect();
    drag_along(&mut h, from, &path, Modifiers::NONE);
    assert_eq!(step_of(h.state(), clip, 1, 4).velocity, 127);

    // The lane shows the pressed row's velocities without repeating its name.
    assert!(
        h.query_by_role_and_label(Role::Label, "Zeile Snare")
            .is_none()
    );
    let bar = h.get_by_label("Velocity Step 5");
    assert_eq!(bar.accesskit_node().numeric_value(), Some(127.0));
    let bar = h.get_by_label("Velocity Step 13");
    assert_eq!(bar.accesskit_node().numeric_value(), Some(116.0));
    // Brightness follows the velocity: the cell's colour is the note colour of the value
    // (`grid::cell_look`, unit-tested); here the step cursor moved with the press.
    let cursor = h.state().ui().selection.step.unwrap();
    assert_eq!((cursor.row, cursor.step), (1, Some(4)));
}

/// "Alt-Ziehen ↕: Wahrscheinlichkeit, Wert unten rechts im Step."
#[test]
fn alt_drag_sets_the_probability_and_alt_click_cycles_it() {
    let mut h = step_harness(opened());
    let (_, clip) = beat_b(h.state());
    // Alt-drag 40 px down on Kick step 1: 100 → 60 %.
    let from = step_pos(&h, "Kick", 0);
    let path: Vec<Pos2> = (1..=8).map(|k| from + vec2(0.0, 5.0 * k as f32)).collect();
    drag_along(&mut h, from, &path, Modifiers::ALT);
    let s = step_of(h.state(), clip, 0, 0);
    assert!(s.on);
    assert_eq!(s.probability, 60);
    assert_eq!(
        step_name(&h, "Kick", 0),
        "Step 1, Kick, an, Velocity 120, Wahrscheinlichkeit 60 %"
    );
    // Alt-click without dragging: 100 → 75 → 50 → 25 → 100 (a value off the cycle goes to 100).
    let at = step_pos(&h, "Kick", 0);
    let mut seen = Vec::new();
    for _ in 0..5 {
        click_with(&mut h, at, Modifiers::ALT);
        seen.push(step_of(h.state(), clip, 0, 0).probability);
    }
    assert_eq!(seen, [100, 75, 50, 25, 100]);
    // Alt on an off step just sets it.
    let at = step_pos(&h, "Kick", 1);
    click_with(&mut h, at, Modifiers::ALT);
    assert!(step_of(h.state(), clip, 0, 1).on);
}

/// "Shift-Klick: Ratchet 1 → 2 → 3 → 4, Step teilt sich sichtbar."
#[test]
fn shift_click_cycles_the_ratchet() {
    let mut h = step_harness(opened());
    let (_, clip) = beat_b(h.state());
    let mut seen = Vec::new();
    for _ in 0..4 {
        h.get_by_label_contains(&step_label("Kick", 0))
            .click_modifiers(Modifiers::SHIFT);
        h.run_steps(2);
        seen.push(step_of(h.state(), clip, 0, 0).ratchet);
    }
    assert_eq!(seen, [2, 3, 4, 1]);
    h.get_by_label_contains(&step_label("Kick", 0))
        .click_modifiers(Modifiers::SHIFT);
    h.run_steps(2);
    assert_eq!(
        step_name(&h, "Kick", 0),
        "Step 1, Kick, an, Velocity 120, Ratchet 2"
    );
    assert!(
        step_of(h.state(), clip, 0, 0).on,
        "Shift-click keeps the step on"
    );
}

/// WP-47a: a header click keeps the step column of the cursor (prototype `onHdr` sets only
/// `sel.row`), so the status bar reports the same step of the new row.
#[test]
fn a_header_click_keeps_the_step_column() {
    let mut h = step_harness(opened());
    let (_, clip) = beat_b(h.state());
    h.get_by_label_contains(&step_label("Closed Hat", 10))
        .click_modifiers(Modifiers::SHIFT);
    h.run_steps(2);
    let cursor = h.state().ui().selection.step.unwrap();
    assert_eq!((cursor.row, cursor.step), (3, Some(10)));
    h.get_by_role_and_label(Role::Button, "Zeile Snare").click();
    h.run_steps(2);
    let cursor = h.state().ui().selection.step.unwrap();
    assert_eq!((cursor.clip, cursor.row, cursor.step), (clip, 1, Some(10)));
    h.get_by_label("Beat B · Step 11 · Snare");
}

/// WP-47a: velocity, probability and ratchet changes from the grid are announced in the status
/// bar like the prototype's `app.status`.
#[test]
fn step_edits_are_announced_in_the_status_bar() {
    let mut h = step_harness(opened());
    h.get_by_label_contains(&step_label("Kick", 0))
        .click_modifiers(Modifiers::SHIFT);
    h.run_steps(2);
    let status = h.state().ui().status.clone().expect("status");
    assert_eq!(status.text, "Ratchet ×2");
    h.get_by_label_contains(&step_label("Kick", 0))
        .click_modifiers(Modifiers::ALT);
    h.run_steps(2);
    assert_eq!(
        h.state().ui().status.clone().unwrap().text,
        "Wahrscheinlichkeit 75 %"
    );
}

/// WP-47a: the toolbar fields are the design system's number field: a double-click opens the
/// text entry, which starts right of the key.
#[test]
fn a_toolbar_field_takes_typed_values() {
    let mut h = step_harness(opened());
    let (_, clip) = beat_b(h.state());
    let field = in_dock(&h, Role::SpinButton, de::STEP_SEQ_LENGTH);
    let at = field.rect().center();
    double_click(&mut h, at);
    let entry = h.get_by_label("Länge Eingabe");
    assert!(entry.is_focused());
    h.event(Event::Text("8".to_owned()));
    h.key_press(egui::Key::Enter);
    h.run_steps(2);
    assert_eq!(pattern(h.state(), clip).length_steps, 8);
}

/// "Zeilen-Header: Klick spielt das Pad an und wählt die Zeile; Reihenfolge wie klopfer-Pads."
#[test]
fn a_row_header_sounds_its_pad_and_selects_the_row() {
    let mut h = step_harness(opened());
    let (drums, clip) = beat_b(h.state());
    h.get_by_role_and_label(Role::Button, "Zeile Snare").click();
    h.run_steps(2);
    let note = |velocity| {
        Action::Transport(TransportAction::LiveNote {
            track: Some(drums),
            key: 37,
            velocity,
        })
    };
    let got: Vec<Action> = h.state().dispatched().cloned().collect();
    let on = got.iter().position(|a| *a == note(100)).expect("note on");
    let off = got.iter().position(|a| *a == note(0)).expect("note off");
    assert!(on < off);
    let cursor = h.state().ui().selection.step.unwrap();
    assert_eq!((cursor.clip, cursor.row, cursor.step), (clip, 1, None));
    assert_eq!(
        h.get_by_role_and_label(Role::Button, "Zeile Snare")
            .accesskit_node()
            .toggled(),
        Some(Toggled::True)
    );

    // A held press sounds until the release.
    let at = h
        .get_by_role_and_label(Role::Button, "Zeile Kick")
        .rect()
        .center();
    h.state_mut().clear_dispatched();
    h.event(Event::PointerMoved(at));
    button(&h, at, PointerButton::Primary, true, Modifiers::NONE);
    h.run_steps(3);
    let kick = |velocity| {
        Action::Transport(TransportAction::LiveNote {
            track: Some(drums),
            key: 36,
            velocity,
        })
    };
    assert!(h.state().dispatched().any(|a| *a == kick(100)));
    assert!(!h.state().dispatched().any(|a| *a == kick(0)));
    button(&h, at, PointerButton::Primary, false, Modifiers::NONE);
    h.run_steps(2);
    assert!(h.state().dispatched().any(|a| *a == kick(0)));

    // Rows in pad order: top to bottom, notes rising from 36 (klopfer pads 1–8).
    let names = [
        "Kick",
        "Snare",
        "Clap",
        "Closed Hat",
        "Open Hat",
        "Tom",
        "Rim",
        "Perc",
    ];
    let tops: Vec<f32> = names
        .iter()
        .map(|n| {
            h.get_by_role_and_label(Role::Button, &format!("Zeile {n}"))
                .rect()
                .top()
        })
        .collect();
    assert!(tops.windows(2).all(|w| w[0] < w[1]));
    let notes: Vec<u8> = pattern(h.state(), clip)
        .rows
        .iter()
        .map(|r| r.note)
        .collect();
    assert_eq!(notes, (36..44).collect::<Vec<u8>>());
}

/// The row header's M and S: click mutes, Alt-click S solos only this row, the others show
/// "stumm durch Solo".
#[test]
fn row_mute_and_solo() {
    let mut h = step_harness(opened());
    let (_, clip) = beat_b(h.state());
    h.get_by_label("Mute · Kick").click();
    h.run_steps(2);
    assert!(pattern(h.state(), clip).rows[0].mute);
    h.get_by_label("Solo · Closed Hat").click();
    h.run_steps(2);
    h.get_by_label("Solo · Snare")
        .click_modifiers(Modifiers::ALT);
    h.run_steps(2);
    let solo: Vec<bool> = pattern(h.state(), clip)
        .rows
        .iter()
        .map(|r| r.solo)
        .collect();
    assert_eq!(
        solo,
        [false, true, false, false, false, false, false, false]
    );
    // Undo takes the exclusive solo back in one step.
    h.state_mut().dispatch(edit(EditAction::Undo));
    let solo: Vec<bool> = pattern(h.state(), clip)
        .rows
        .iter()
        .map(|r| r.solo)
        .collect();
    assert_eq!(
        solo,
        [false, false, false, true, false, false, false, false]
    );
}

/// "Lauflicht: Spalte des aktuellen Steps hellt auf, gesetzte Steps leuchten mit Kontur."
/// The look is unit-tested (`grid::cell_look`, `pattern::current_step`) and shown in the
/// snapshot `step-seq-running-1x`; here: playback leaves the pattern alone and the view keeps
/// its nodes while the light runs.
#[test]
fn the_running_light_runs_without_editing() {
    let mut app = opened();
    let step5 = Tick(BEAT_B_START.0 + 4 * 240);
    for a in [
        TransportAction::SetLoopRange(TickRange::new(step5, Tick(step5.0 + 480))),
        TransportAction::Locate(step5),
        TransportAction::TogglePlay,
    ] {
        app.dispatch(Action::Transport(a));
    }
    let mut h = step_harness(app);
    run_until(&mut h, "a.transport() == TransportState::Playing", |a| {
        a.transport() == TransportState::Playing
    });
    let revision = h.state().doc().revision();
    h.run_steps(10);
    assert_eq!(h.state().doc().revision(), revision);
    assert_eq!(step_boxes(&h), 8 * 16);
}

/// "Als MIDI-Clip: Wandelt das Pattern in einen normalen MIDI-Clip um."
#[test]
fn as_midi_clip_converts_the_pattern() {
    let mut h = step_harness(opened());
    let (_, clip) = beat_b(h.state());
    let hits = pattern(h.state(), clip).hits(Tick(4 * BAR)).len();
    h.get_by_role_and_label(Role::Button, de::STEP_SEQ_TO_MIDI)
        .click();
    h.run_steps(3);
    let (_, c) = h.state().project().find_clip(clip).unwrap();
    let ClipContent::Midi(midi) = &c.content else {
        panic!("still a step clip");
    };
    assert_eq!(midi.active().notes.len(), hits);
    assert_eq!(
        h.state().ui().editor_area(h.state().project()),
        FocusArea::PianoRoll
    );
    assert!(h.query_by_label_contains(&step_label("Kick", 0)).is_none());
}

// ------------------------------------------------------------------------------------------------
// Toolbar, lane, accessibility

#[test]
fn toolbar_fields_change_the_pattern_and_the_selected_step() {
    let mut h = step_harness(opened());
    let (_, clip) = beat_b(h.state());
    // Länge 16 → 17, then 32 (the new steps show up as nodes).
    in_dock(&h, Role::SpinButton, de::STEP_SEQ_LENGTH).increment_accesskit();
    h.run_steps(2);
    assert_eq!(pattern(h.state(), clip).length_steps, 17);
    in_dock(&h, Role::SpinButton, de::STEP_SEQ_LENGTH).set_value_accesskit(32.0);
    h.run_steps(2);
    assert_eq!(pattern(h.state(), clip).length_steps, 32);
    assert_eq!(step_boxes(&h), 8 * 32);
    // Swing 12 %.
    in_dock(&h, Role::SpinButton, de::STEP_SEQ_SWING).set_value_accesskit(12.0);
    h.run_steps(2);
    assert!((pattern(h.state(), clip).swing - 0.12).abs() < 1e-6);
    // Auflösung: 1/8.
    in_dock(&h, Role::ComboBox, de::STEP_SEQ_RESOLUTION).click();
    h.run_steps(3);
    h.get_by_label("1/8").click();
    h.run_steps(3);
    assert_eq!(
        pattern(h.state(), clip).resolution,
        komponist_model::StepResolution::Eighth
    );

    // No step selected: no step fields.
    assert!(
        h.query_by_role_and_label(Role::SpinButton, de::STEP_SEQ_VELOCITY)
            .is_none()
    );
    // Select Closed Hat step 11 and check its context in the status bar alongside the fields.
    h.get_by_label_contains(&step_label("Closed Hat", 10))
        .click_modifiers(Modifiers::SHIFT);
    h.run_steps(2);
    h.get_by_label("Beat B · Step 11 · Closed Hat");
    let vel = h.get_by_role_and_label(Role::SpinButton, de::STEP_SEQ_VELOCITY);
    assert_eq!(vel.accesskit_node().numeric_value(), Some(52.0));
    vel.increment_accesskit();
    h.run_steps(2);
    assert_eq!(step_of(h.state(), clip, 3, 10).velocity, 53);
    h.get_by_role_and_label(Role::SpinButton, de::STEP_SEQ_PROBABILITY)
        .set_value_accesskit(50.0);
    h.run_steps(2);
    assert_eq!(step_of(h.state(), clip, 3, 10).probability, 50);
    let ratchet = h.get_by_role_and_label(Role::SpinButton, de::STEP_SEQ_RATCHET);
    assert_eq!(ratchet.accesskit_node().numeric_value(), Some(2.0));
    ratchet.decrement_accesskit();
    h.run_steps(2);
    assert_eq!(step_of(h.state(), clip, 3, 10).ratchet, 1);
    // An off step under the cursor: the fields go away.
    h.get_by_label_contains(&step_label("Closed Hat", 10))
        .click();
    h.run_steps(2);
    assert!(!step_of(h.state(), clip, 3, 10).on);
    assert!(
        h.query_by_role_and_label(Role::SpinButton, de::STEP_SEQ_VELOCITY)
            .is_none()
    );
}

#[test]
fn lane_tabs_switch_and_a_drag_in_the_lane_sets_values() {
    let mut app = opened();
    app.dispatch(ui(UiAction::ResizePanel {
        panel: Panel::Dock,
        size: S03_DOCK,
    }));
    let mut h = step_harness(app);
    let (_, clip) = beat_b(h.state());
    // The lane shows the first row until a row is selected.
    assert!(
        h.query_by_role_and_label(Role::Label, "Zeile Kick")
            .is_none()
    );
    // Drag across Kick steps 1 and 5 near the bottom: low velocities, the cursor follows.
    let b1 = h.get_by_label("Velocity Step 1").rect();
    let b5 = h.get_by_label("Velocity Step 5").rect();
    let low = |r: Rect| pos2(r.center().x, r.bottom() - 4.0);
    drag_along(&mut h, low(b1), &[low(b5)], Modifiers::NONE);
    let v1 = step_of(h.state(), clip, 0, 0).velocity;
    let v5 = step_of(h.state(), clip, 0, 4).velocity;
    assert!(v1 < 20 && v5 < 20, "{v1} {v5}");
    assert_eq!(h.state().ui().selection.step.unwrap().step, Some(4));
    // Off steps keep their value.
    assert_eq!(step_of(h.state(), clip, 0, 1).velocity, 100);
    // AccessKit: a lane bar takes increments.
    h.get_by_label("Velocity Step 5").increment_accesskit();
    h.run_steps(2);
    assert_eq!(step_of(h.state(), clip, 0, 4).velocity, v5 + 1);

    // The probability tab shows and sets probabilities.
    h.get_by_role_and_label(Role::RadioButton, de::STEP_SEQ_PROBABILITY)
        .click();
    h.run_steps(2);
    assert_eq!(h.state().ui().step_seq.lane, StepLane::Probability);
    let bar = h.get_by_label("Wahrscheinlichkeit Step 1");
    assert_eq!(bar.accesskit_node().numeric_value(), Some(100.0));
    bar.set_value_accesskit(25.0);
    h.run_steps(2);
    assert_eq!(step_of(h.state(), clip, 0, 0).probability, 25);
    h.get_by_role_and_label(Role::RadioButton, de::STEP_SEQ_RATCHET)
        .click();
    h.run_steps(2);
    assert_eq!(h.state().ui().step_seq.lane, StepLane::Ratchet);
    h.get_by_label("Ratchet Step 1");
}

#[test]
fn esc_cancels_a_drag() {
    let mut h = step_harness(opened());
    let (_, clip) = beat_b(h.state());
    let undo = h.state().doc().undo_label().map(str::to_owned);
    let from = step_pos(&h, "Snare", 4);
    h.event(Event::PointerMoved(from));
    button(&h, from, PointerButton::Primary, true, Modifiers::NONE);
    h.step();
    for k in 1..=4 {
        h.event(Event::PointerMoved(from + vec2(0.0, 5.0 * k as f32)));
        h.step();
    }
    assert_eq!(step_of(h.state(), clip, 1, 4).velocity, 90);
    h.key_press(egui::Key::Escape);
    h.step();
    h.event(Event::PointerMoved(from + vec2(0.0, 40.0)));
    h.step();
    button(
        &h,
        from + vec2(0.0, 40.0),
        PointerButton::Primary,
        false,
        Modifiers::NONE,
    );
    h.run_steps(2);
    assert_eq!(
        step_of(h.state(), clip, 1, 4).velocity,
        110,
        "back to the start"
    );
    assert_eq!(h.state().doc().undo_label().map(str::to_owned), undo);
}

/// Every visible step is a check box named like "Step 5, Kick, an, Velocity 100"; with a low
/// dock only the visible rows have nodes, and the wheel scrolls the rows.
#[test]
fn visible_steps_are_accesskit_check_boxes() {
    let mut h = step_harness(opened());
    let boxes = step_boxes(&h);
    assert_eq!(boxes, 8 * 16);
    assert_eq!(step_name(&h, "Kick", 4), "Step 5, Kick, an, Velocity 100");
    assert_eq!(step_name(&h, "Kick", 1), "Step 2, Kick, aus");
    h.state_mut().dispatch(ui(UiAction::ResizePanel {
        panel: Panel::Dock,
        size: komponist_tokens::size::dock::MIN,
    }));
    h.run_steps(3);
    let visible = step_boxes(&h);
    assert!((16..8 * 16).contains(&visible), "{visible}");
    assert!(h.query_by_label_contains(&step_label("Perc", 0)).is_none());
    let at = h
        .get_by_label_contains(&step_label("Kick", 8))
        .rect()
        .center();
    h.event(Event::PointerMoved(at));
    h.event(Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: vec2(0.0, -400.0),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
        modifiers: Modifiers::NONE,
    });
    h.run_steps(10);
    assert!(h.query_by_label_contains(&step_label("Perc", 0)).is_some());
}

/// A row menu whose row scrolls out of view closes instead of staying open undrawn (it would
/// keep the arrow keys from the value fields), and scrolling back does not bring it back.
#[test]
fn a_row_menu_closes_when_its_row_scrolls_out_of_view() {
    let mut h = step_harness(opened());
    h.state_mut().dispatch(ui(UiAction::ResizePanel {
        panel: Panel::Dock,
        size: komponist_tokens::size::dock::MIN,
    }));
    h.run_steps(3);
    open_row_menu(&mut h, Lang::De, "Kick");
    assert!(!menu_items(&h).is_empty(), "the menu opened");
    let wheel = |h: &mut Harness<'_, App>, dy: f32| {
        h.event(Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: vec2(0.0, dy),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
            modifiers: Modifiers::NONE,
        });
        h.run_steps(10);
    };
    let at = h
        .get_by_label_contains(&step_label("Kick", 12))
        .rect()
        .center();
    h.event(Event::PointerMoved(at));
    wheel(&mut h, -400.0);
    assert!(
        h.query_by_role_and_label(Role::Button, &Lang::De.step_seq_row("Kick"))
            .is_none(),
        "the kick's row scrolled out of view"
    );
    assert!(menu_items(&h).is_empty(), "the menu closed with its row");
    assert!(komponist_ui::widgets::floating::current(&h.ctx).is_none());
    wheel(&mut h, 400.0);
    assert!(
        h.query_by_role_and_label(Role::Button, &Lang::De.step_seq_row("Kick"))
            .is_some()
    );
    assert!(menu_items(&h).is_empty(), "scrolling back leaves it closed");
}

#[test]
fn step_clip_automation_uses_the_pattern_grid_and_preserves_the_pattern() {
    use komponist_app::views::automation::Action as Automation;
    use komponist_model::automation::AutomationTarget;

    let mut app = opened();
    let (_, clip) = beat_b(&app);
    let before = pattern(&app, clip);
    app.dispatch(Action::Automation(Automation::AddClip(
        clip,
        AutomationTarget::Pan,
        de::PARAM_PAN.into(),
    )));
    let mut h = step_harness(app);
    let lane = h
        .get_all_by_role_and_label(Role::Group, "Clip-Automation Pan")
        .map(|node| node.rect())
        .max_by(|a, b| a.left().total_cmp(&b.left()))
        .unwrap();
    let at = pos2(lane.left() + 123.0, lane.center().y);
    double_click(&mut h, at);
    let points = &h.state().project().find_clip(clip).unwrap().1.automation[0].points;
    assert_eq!(points.as_slice().len(), 1);
    assert_eq!(points.as_slice()[0].tick.0 % before.resolution.ticks().0, 0);
    assert_eq!(pattern(h.state(), clip), before);
}

// ------------------------------------------------------------------------------------------------
// Rows from the instrument, the row menu (#578)

/// Opens the menu of the row header `row` with a secondary click.
fn open_row_menu(h: &mut Harness<'_, App>, lang: Lang, row: &str) {
    let at = h
        .get_by_role_and_label(Role::Button, &lang.step_seq_row(row))
        .rect()
        .center();
    ui::right_click(h, at);
    h.run_steps(2);
}

/// Clicks the entry `label` of an open menu.
fn pick(h: &mut Harness<'_, App>, label: &str) {
    let at = h
        .get_by_role_and_label(Role::MenuItem, label)
        .rect()
        .center();
    ui::click_at(h, at);
    h.run_steps(2);
}

fn menu_items(h: &Harness<'_, App>) -> Vec<String> {
    h.query_all_by_role(Role::MenuItem)
        .filter_map(|n| n.accesskit_node().label())
        .collect()
}

/// „Zeile entfernen“ removes a row with its steps, „Andere Note hinzufügen“ adds an empty row
/// below the clicked one and selects it; one undo step each. Without a pad bank the menu offers
/// only the other notes and the removal.
#[test]
fn the_row_menu_removes_rows_and_adds_any_note_below_the_row() {
    let mut h = step_harness(opened());
    let (_, clip) = beat_b(h.state());
    let before = pattern(h.state(), clip);

    open_row_menu(&mut h, Lang::De, "Snare");
    assert!(
        h.query_by_label(&Lang::De.step_seq_row_menu("Snare"))
            .is_some(),
        "the menu is named after its row"
    );
    assert_eq!(
        h.get_by_role_and_label(Role::Button, "Zeile Snare")
            .accesskit_node()
            .data()
            .is_expanded(),
        Some(true)
    );
    assert_eq!(
        menu_items(&h),
        [de::STEP_SEQ_ADD_NOTE, de::STEP_SEQ_REMOVE_ROW]
    );
    let cursor = h.state().ui().selection.step.unwrap();
    assert_eq!(
        (cursor.clip, cursor.row),
        (clip, 1),
        "the click selects the row"
    );

    // Remove the snare: the clap (with its steps) moves up, the selection stays on row 1.
    pick(&mut h, de::STEP_SEQ_REMOVE_ROW);
    let removed = pattern(h.state(), clip);
    assert_eq!(removed.rows.len(), 7);
    assert_eq!(removed.rows[1], before.rows[2]);
    assert_eq!(h.state().undo_text().as_deref(), Some("Zeile entfernen"));
    assert!(
        h.query_by_role_and_label(Role::Button, "Zeile Snare")
            .is_none()
    );
    h.state_mut().dispatch(edit(EditAction::Undo));
    assert_eq!(pattern(h.state(), clip), before);
    h.state_mut().dispatch(edit(EditAction::Redo));
    assert_eq!(pattern(h.state(), clip), removed);
    h.state_mut().dispatch(edit(EditAction::Undo));
    h.run_steps(2);

    // Add the first other note below the kick: an empty row 1, selected.
    open_row_menu(&mut h, Lang::De, "Kick");
    let submenu = h
        .get_by_role_and_label(Role::MenuItem, de::STEP_SEQ_ADD_NOTE)
        .rect()
        .center();
    ui::click_at(&mut h, submenu);
    h.run_steps(2);
    let notes = menu_items(&h);
    assert_eq!(notes.len(), 2 + 128 - 8, "every note without a row");
    assert!(
        !notes.iter().any(|n| n == "C2"),
        "the kick's note has a row"
    );
    pick(&mut h, "C-1");
    let added = pattern(h.state(), clip);
    assert_eq!(added.rows.len(), 9);
    assert_eq!(
        (added.rows[1].name.as_str(), added.rows[1].note),
        ("C-1", 0)
    );
    assert!(added.rows[1].steps.iter().all(|s| !s.on));
    assert_eq!(added.rows[2], before.rows[1]);
    assert_eq!(h.state().ui().selection.step.map(|c| c.row), Some(1));
    assert_eq!(h.state().undo_text().as_deref(), Some("Zeile hinzufügen"));
    h.state_mut().dispatch(edit(EditAction::Undo));
    assert_eq!(pattern(h.state(), clip), before);
    h.state_mut().dispatch(edit(EditAction::Redo));
    assert_eq!(pattern(h.state(), clip), added);
}

/// The menu in English, and the removal is unavailable for the last row.
#[test]
fn the_row_menu_in_english_keeps_the_last_row() {
    let mut app = opened().with_lang(Lang::En);
    let (_, clip) = beat_b(&app);
    for _ in 0..7 {
        app.dispatch(edit(EditAction::RemoveStepRow { clip, row: 1 }));
    }
    assert_eq!(pattern(&app, clip).rows.len(), 1);
    let mut h = step_harness(app);
    open_row_menu(&mut h, Lang::En, "Kick");
    assert!(
        h.query_by_label(&Lang::En.step_seq_row_menu("Kick"))
            .is_some()
    );
    let items = menu_items(&h);
    let (pads, rest) = items.split_at(items.len().saturating_sub(2));
    assert_eq!(rest, ["Add Other Note", "Remove Row"]);
    // Once the bundled sampler has loaded, its pads without a row come first, unnamed pads under
    // the S03 names of their positions.
    let s03 = [
        "Add Snare",
        "Add Clap",
        "Add Closed Hat",
        "Add Open Hat",
        "Add Tom",
        "Add Rim",
        "Add Perc",
    ];
    assert!(pads.is_empty() || pads == s03, "{pads:?}");
    pick(&mut h, "Remove Row");
    assert_eq!(pattern(h.state(), clip).rows.len(), 1, "disabled");
}

/// A clip with ten rows (Kessel's default rows): the rows that do not fit scroll, the lane keeps
/// its height; next to `step-seq-s03`.
#[test]
fn snapshots_of_a_ten_row_clip() {
    let mut results = SnapshotResults::new();
    for (lang, suffix) in [(Lang::De, ""), (Lang::En, "-en")] {
        let mut app = s03().with_lang(lang);
        let (_, clip) = beat_b(&app);
        for (index, name, note) in [(8, "Ride", 51), (9, "Crash", 49)] {
            app.dispatch(edit(EditAction::AddStepRow {
                clip,
                index,
                row: komponist_model::edits::StepRowSpec {
                    name: name.into(),
                    note,
                },
            }));
        }
        for (row, step, velocity) in [
            (8, 2, 70),
            (8, 6, 64),
            (8, 10, 72),
            (8, 14, 60),
            (9, 0, 110),
        ] {
            for prop in [StepProp::On(true), StepProp::Velocity(velocity)] {
                app.dispatch(edit(EditAction::SetStep {
                    clip,
                    row,
                    step,
                    prop,
                }));
            }
        }
        // The cursor where S03 has it: the new rows do not take the selection.
        app.dispatch(ui(UiAction::Select(SelectionChange::Step {
            clip,
            row: 3,
            step: Some(10),
        })));
        let mut h = harness_at(app, 1.0);
        run_until(&mut h, "playhead at 10.2.120", |a| {
            a.engine().playhead() == Tick(36_000)
        });
        h.run_steps(2);
        assert_eq!(pattern(h.state(), clip).rows.len(), 10);
        for row in ["Ride", "Crash"] {
            assert!(
                h.query_by_role_and_label(Role::Button, &lang.step_seq_row(row))
                    .is_some(),
                "{row}"
            );
        }
        let lane = in_dock(&h, Role::RadioButton, lang.step_seq_velocity()).rect();
        let crash = h
            .get_by_role_and_label(Role::Button, &lang.step_seq_row("Crash"))
            .rect();
        assert!(crash.bottom() <= lane.top() + 1.0, "{crash:?} {lane:?}");
        let dock_top = H - komponist_tokens::size::STATUSBAR - S03_DOCK;
        h.mask(Rect::from_min_size(Pos2::ZERO, vec2(W, dock_top)));
        h.snapshot(format!("step-seq-ten-rows{suffix}-1x"));
        results.extend_harness(&mut h);
    }
    results.unwrap();
}
