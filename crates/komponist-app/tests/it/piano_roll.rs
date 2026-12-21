//! The piano roll (WP-41) through `egui_kittest`: one test per row of `ix.note`
//! (`Designsystem.dc.html`), the toolbar, the keyboard, the velocity lane, the AccessKit nodes
//! of the visible notes, snapshots next to the S01 dock and of an empty clip, and the frame time
//! with 10 000 notes.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use crate::snapshot_region::dock_snapshot;
use egui::accesskit::Role;
use egui::{Event, Modifiers, PointerButton, Pos2, Rect, pos2, vec2};
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use egui_kittest::{Harness, SnapshotResults};
use komponist_app::actions::{SelectMode, SelectionChange};
use komponist_app::ui_state::{FocusArea, Tool};
use komponist_app::views::piano_roll::geometry::Geometry;
use komponist_app::{Action, App, EditAction, TransportAction, UiAction};
use komponist_i18n::{Lang, de};
use komponist_model::edits::{NewClip, NewClipContent, NewNote};
use komponist_model::fixtures::demo_project;
use komponist_model::{ClipContent, ClipId, Grid, Meter, Note, NoteId, Project, Tick};

use crate::common::ui::{
    H, W, button, click_with, double_click, drag_with, harness, harness_at, harness_size,
    press_and_move_with, release, run_until,
};
use crate::common::{PATIENCE, wait_until};
use komponist_tokens::size;

const BAR: i64 = Meter::FOUR_FOUR.ticks_per_bar();

/// The node with `role` and `label` in the dock: the arrangement above has its own ruler
/// ("Lineal"), "Snap" and zoom buttons, so of several matches the piano roll's is the lowest.
fn dock_node<'h>(h: &'h Harness<'_, App>, role: Role, label: &'h str) -> egui_kittest::Node<'h> {
    h.get_all_by_role_and_label(role, label)
        .max_by(|a, b| a.rect().top().total_cmp(&b.rect().top()))
        .expect("node")
}

/// The toolbar's field `label`: the inspector (WP-43) shows the clip's fields under the same
/// names, so take the one left of it (the inspector is the right sidebar).
fn toolbar_field<'h>(h: &'h Harness<'_, App>, label: &'h str) -> egui_kittest::Node<'h> {
    h.query_all_by_role_and_label(Role::SpinButton, label)
        .min_by(|a, b| a.rect().left().total_cmp(&b.rect().left()))
        .unwrap_or_else(|| panic!("no toolbar field {label}"))
}

/// Dock height of the interaction tests: 30 key rows, so all of Lead A (G3 … C5) and some room
/// above are visible.
const TEST_DOCK: f32 = 500.0;

/// The demo with Lead A (bars 9–10) open in the piano roll, the dock [`TEST_DOCK`] high.
fn reference_lead_a() -> (App, ClipId) {
    let mut app = App::headless(demo_project());
    app.ui_mut().layout.sizes[2].dock_tabs = komponist_app::ui_state::DockHeights::all(TEST_DOCK);
    let clip = app.project().tracks[2].clips[0].id;
    app.dispatch(Action::Ui(UiAction::OpenClip(clip)));
    (app, clip)
}

fn lead_a() -> (App, ClipId) {
    let mut app = App::headless(demo_project());
    app.ui_mut().layout.sizes[2].dock_tabs = komponist_app::ui_state::DockHeights::all(TEST_DOCK);
    let clip = app.project().tracks[2].clips[0].id;
    app.dispatch(Action::Ui(UiAction::OpenClip(clip)));
    (app, clip)
}

fn notes_of(app: &App, clip: ClipId) -> Vec<Note> {
    let (_, c) = app.project().find_clip(clip).unwrap();
    match &c.content {
        ClipContent::Midi(m) => m.active().notes.to_vec(),
        ClipContent::Step(_) | ClipContent::Audio(_) => unreachable!(),
    }
}

/// The piano roll's geometry in the harness window (the dock body at the default layout).
fn geometry(h: &Harness<'_, App>, clip: ClipId) -> Geometry {
    let app = h.state();
    let (_, c) = app.project().find_clip(clip).unwrap();
    // The dock body: below the tab strip, between browser and inspector, above the status bar.
    let screen = Rect::from_min_size(Pos2::ZERO, vec2(W, H));
    let dock = komponist_app::layout::compute(screen, &app.ui().layout).dock;
    Geometry::with_toolbar_height(
        dock,
        &app.ui().piano_roll,
        c.start,
        app.project().meter,
        komponist_tokens::size::dock::COLLAPSED,
    )
}

fn note_center(g: &Geometry, n: &Note) -> Pos2 {
    g.note_rect(n.start, n.length, n.pitch).center()
}

fn select(app: &mut App, notes: Vec<NoteId>) {
    app.dispatch(Action::Ui(UiAction::Select(SelectionChange::Notes {
        notes,
        mode: SelectMode::Replace,
    })));
}

fn undo(h: &mut Harness<'_, App>) {
    h.key_press_modifiers(Modifiers::COMMAND, egui::Key::Z);
    h.run_steps(2);
}

// ------------------------------------------------------------------------------------------------
// Legato

#[test]
fn legato_extends_only_selected_notes_and_undo_restores_the_phrase() {
    for lang in [Lang::De, Lang::En] {
        let (app, clip) = lead_a();
        let mut app = app.with_lang(lang);
        let mut expected = notes_of(&app, clip);
        let original = expected.clone();
        let last = expected.len() - 1;
        select(&mut app, vec![expected[last].id, expected[0].id]);
        app.ui_mut().piano_roll.grid = Grid::EighthTriplet;
        expected[0].length = expected[last].start - expected[0].start + Tick(10);
        let mut h = harness(app);
        let pos = dock_node(&h, Role::Button, lang.piano_roll_legato())
            .rect()
            .center();
        click_with(&mut h, pos, Modifiers::NONE);
        assert_eq!(notes_of(h.state(), clip), expected);
        undo(&mut h);
        assert_eq!(notes_of(h.state(), clip), original);
    }
}

// ix.note

/// "Stift: Klick / Ziehen — Note setzen, Länge = Raster / Länge aufziehen."
#[test]
fn pencil_click_sets_a_grid_note_and_drag_pulls_its_length() {
    let (mut app, clip) = lead_a();
    app.dispatch(Action::Ui(UiAction::SetTool(Tool::Pencil)));
    let mut h = harness(app);
    let g = geometry(&h, clip);
    let before = notes_of(h.state(), clip).len();
    // An empty spot: key 75 (D#5) at the start of bar 10 + a bit.
    let at = pos2(g.x_of_local(Tick(BAR + 300)), g.row_top(75) + 4.0);
    click_with(&mut h, at, Modifiers::NONE);
    let notes = notes_of(h.state(), clip);
    assert_eq!(notes.len(), before + 1);
    let new = notes.iter().find(|n| n.pitch == 75).expect("a note on D#5");
    assert_eq!((new.start, new.length), (Tick(BAR + 240), Tick(240)));
    assert_eq!(new.velocity, 100);
    assert_eq!(h.state().ui().selection.notes, [new.id].into());
    assert_eq!(h.state().undo_text().as_deref(), Some("Noten hinzufügen"));
    // Drag from an empty spot: the length follows in grid steps.
    let from = pos2(g.x_of_local(Tick(0)) + 2.0, g.row_top(76) + 4.0);
    let to = pos2(g.x_of_local(Tick(4 * 240)) + 3.0, from.y);
    drag_with(&mut h, from, to, Modifiers::NONE);
    let n = notes_of(h.state(), clip)
        .into_iter()
        .find(|n| n.pitch == 76)
        .expect("a note on E5");
    assert_eq!((n.start, n.length), (Tick(0), Tick(4 * 240)));
    // One undo step each.
    undo(&mut h);
    assert!(notes_of(h.state(), clip).iter().all(|n| n.pitch != 76));
}

/// "Zeiger: Doppelklick — Note setzen oder löschen."
#[test]
fn pointer_double_click_sets_and_deletes() {
    let (app, clip) = lead_a();
    let mut h = harness(app);
    assert_eq!(h.state().ui().piano_roll.tool, Tool::Pointer);
    let g = geometry(&h, clip);
    let at = pos2(g.x_of_local(Tick(BAR + 2 * 240 + 10)), g.row_top(75) + 4.0);
    double_click(&mut h, at);
    let notes = notes_of(h.state(), clip);
    let new = *notes.iter().find(|n| n.pitch == 75).expect("set");
    assert_eq!((new.start, new.length), (Tick(BAR + 480), Tick(240)));
    // Past egui's double-click window, so the next two clicks are not a triple click.
    h.run_steps(30);
    double_click(&mut h, note_center(&g, &new));
    assert!(
        notes_of(h.state(), clip).iter().all(|n| n.id != new.id),
        "deleted"
    );
}

/// "Ziehen — Zeit und Tonhöhe. Shift: ohne Snap. Alt: Kopie."
#[test]
fn dragging_moves_in_time_and_pitch() {
    let (app, clip) = lead_a();
    let mut h = harness(app);
    let g = geometry(&h, clip);
    let n = notes_of(h.state(), clip)[2]; // G4, 0 … 2 steps
    let from = note_center(&g, &n);
    let step = g.axis.width(Tick(240));
    // Two steps right (+ a bit, snapped away), two keys up.
    let to = from + vec2(2.0 * step + 4.0, -2.0 * g.key_height);
    drag_with(&mut h, from, to, Modifiers::NONE);
    let moved = *notes_of(h.state(), clip)
        .iter()
        .find(|q| q.id == n.id)
        .unwrap();
    assert_eq!(moved.start, n.start + Tick(480));
    assert_eq!(moved.pitch, n.pitch + 2);
    assert_eq!(h.state().undo_text().as_deref(), Some("Noten verschieben"));
    undo(&mut h);
    assert_eq!(notes_of(h.state(), clip)[2], n, "one undo step");

    // Shift held while dragging: without snap (Shift on the press would toggle the selection).
    let from = note_center(&g, &n);
    press_and_move_with(
        &mut h,
        from,
        from + vec2(step * 0.5, 0.0),
        Modifiers::NONE,
        Modifiers::SHIFT,
    );
    release(&mut h, from + vec2(step * 0.5, 0.0), Modifiers::SHIFT);
    let moved = *notes_of(h.state(), clip)
        .iter()
        .find(|q| q.id == n.id)
        .unwrap();
    let off = (moved.start - n.start).0;
    assert!(
        (100..=140).contains(&off),
        "free move by half a step: {off}"
    );

    // Alt: a copy, the original stays.
    undo(&mut h);
    let count = notes_of(h.state(), clip).len();
    let from = note_center(&g, &n);
    drag_with(&mut h, from, from + vec2(4.0 * step, 0.0), Modifiers::ALT);
    let notes = notes_of(h.state(), clip);
    assert_eq!(notes.len(), count + 1);
    assert!(notes.contains(&n), "original unchanged");
    let copy = notes
        .iter()
        .find(|q| q.pitch == n.pitch && q.start == n.start + Tick(960))
        .expect("copy one beat later");
    assert_eq!(h.state().ui().selection.notes, [copy.id].into());
    assert_eq!(h.state().undo_text().as_deref(), Some("Noten kopieren"));
}

#[test]
fn esc_during_a_drag_restores_the_notes() {
    let (app, clip) = lead_a();
    let mut h = harness(app);
    let g = geometry(&h, clip);
    let n = notes_of(h.state(), clip)[2];
    let label = h.state().doc().undo_label().map(str::to_owned);
    let from = note_center(&g, &n);
    let step = g.axis.width(Tick(240));
    h.hover_at(from);
    h.step();
    button(&h, from, PointerButton::Primary, true, Modifiers::NONE);
    h.step();
    for i in 1..=4 {
        h.hover_at(from + vec2(i as f32 * step, 0.0));
        h.step();
    }
    let moved = notes_of(h.state(), clip)
        .into_iter()
        .find(|q| q.id == n.id)
        .unwrap();
    assert_eq!(moved.start, n.start + Tick(4 * 240), "moving");
    h.key_press(egui::Key::Escape);
    h.step();
    // Moving on after Esc changes nothing.
    h.hover_at(from + vec2(6.0 * step, 0.0));
    h.step();
    button(
        &h,
        from + vec2(6.0 * step, 0.0),
        PointerButton::Primary,
        false,
        Modifiers::NONE,
    );
    h.run_steps(2);
    assert!(notes_of(h.state(), clip).contains(&n), "back at the start");
    assert_eq!(h.state().doc().undo_label().map(str::to_owned), label);
}

/// "Kante ziehen — Länge ändern, gilt für alle ausgewählten Noten."
#[test]
fn edge_drag_resizes_all_selected() {
    let (mut app, clip) = lead_a();
    let notes = notes_of(&app, clip);
    let (a, b) = (notes[0], notes[1]); // C4 and E4, 8 steps each
    select(&mut app, vec![a.id, b.id]);
    let mut h = harness(app);
    let g = geometry(&h, clip);
    let r = g.note_rect(a.start, a.length, a.pitch);
    let from = pos2(r.right() - 2.0, r.center().y);
    let step = g.axis.width(Tick(240));
    drag_with(&mut h, from, from + vec2(-2.0 * step, 0.0), Modifiers::NONE);
    let after = notes_of(h.state(), clip);
    let get = |id| after.iter().find(|n| n.id == id).unwrap();
    assert_eq!(get(a.id).length, a.length - Tick(480));
    assert_eq!(get(b.id).length, b.length - Tick(480));
    assert_eq!(h.state().undo_text().as_deref(), Some("Noten-Länge"));
}

/// "Strg-Ziehen ↕ auf Note — Velocity ändern, Wert im Tooltip."
#[test]
fn ctrl_drag_changes_velocity() {
    for lang in [komponist_i18n::Lang::De, komponist_i18n::Lang::En] {
        check_ctrl_drag_velocity(lang);
    }
}

fn check_ctrl_drag_velocity(lang: komponist_i18n::Lang) {
    let (mut app, clip) = lead_a();
    let notes = notes_of(&app, clip);
    let first = notes[0];
    let grabbed = notes
        .iter()
        .skip(1)
        .find(|note| note.velocity != first.velocity)
        .copied()
        .unwrap();
    select(&mut app, vec![first.id, grabbed.id]);
    let mut h = harness(app.with_lang(lang));
    let g = geometry(&h, clip);
    let rect = g.note_rect(grabbed.start, grabbed.length, grabbed.pitch);
    let from = rect.center();
    let modifiers = Modifiers::COMMAND;
    h.hover_at(from);
    h.event(Event::ModifiersChanged(modifiers));
    h.step();
    button(&h, from, PointerButton::Primary, true, modifiers);
    h.step();

    for (dy, offset) in [(-9.0, 6), (-15.0, 10), (9.0, -6)] {
        h.hover_at(from + vec2(0.0, dy));
        h.run_steps(2);
        let mut expected = notes.clone();
        for note in expected
            .iter_mut()
            .filter(|note| [first.id, grabbed.id].contains(&note.id))
        {
            note.velocity = (i16::from(note.velocity) + offset).clamp(1, 127) as u8;
        }
        assert_eq!(notes_of(h.state(), clip), expected);
        let velocity = expected
            .iter()
            .find(|note| note.id == grabbed.id)
            .unwrap()
            .velocity;
        let status = h.state().lang().piano_roll_velocity_status(velocity);
        h.get_by_role_and_label(Role::Label, &status);
        assert!(
            h.query_all_by_label(&velocity.to_string()).any(|node| {
                let bounds = node.rect();
                bounds.bottom() <= rect.top() && (bounds.center().x - rect.center().x).abs() < 2.0
            }),
            "expected a {velocity} tooltip above the grabbed note",
        );
        if offset == 10
            && let Some(dir) = std::env::var_os("KOMPONIST_VELOCITY_PREVIEW")
        {
            h.render()
                .unwrap()
                .save(PathBuf::from(dir).join(format!("velocity-{}.png", lang.code())))
                .unwrap();
        }
    }

    button(
        &h,
        from + vec2(0.0, 9.0),
        PointerButton::Primary,
        false,
        modifiers,
    );
    h.event(Event::ModifiersChanged(Modifiers::NONE));
    h.run_steps(2);
    assert_eq!(h.state().undo_text().as_deref(), Some("Velocity"));
    undo(&mut h);
    assert_eq!(notes_of(h.state(), clip), notes);
}

/// "↑ ↓ / Shift ↑ ↓ — Halbton / Oktave." and "← → / Q — Ein Rasterschritt / quantisieren."
#[test]
fn arrows_transpose_and_nudge_q_quantizes() {
    let (mut app, clip) = lead_a();
    let n = notes_of(&app, clip)[3]; // A4 at 2 steps
    select(&mut app, vec![n.id]);
    let mut h = harness(app);
    let get = |h: &Harness<'_, App>| {
        *notes_of(h.state(), clip)
            .iter()
            .find(|q| q.id == n.id)
            .unwrap()
    };
    h.key_press(egui::Key::ArrowUp);
    h.run_steps(2);
    assert_eq!(get(&h).pitch, n.pitch + 1);
    h.key_press_modifiers(Modifiers::SHIFT, egui::Key::ArrowDown);
    h.run_steps(2);
    assert_eq!(get(&h).pitch, n.pitch + 1 - 12);
    h.key_press(egui::Key::ArrowRight);
    h.run_steps(2);
    assert_eq!(get(&h).start, n.start + Tick(240));
    h.key_press(egui::Key::ArrowLeft);
    h.run_steps(2);
    assert_eq!(get(&h).start, n.start);
    // Q: off-grid notes snap to the grid.
    let g = geometry(&h, clip);
    let from = note_center(&g, &get(&h));
    press_and_move_with(
        &mut h,
        from,
        from + vec2(g.axis.width(Tick(100)), 0.0),
        Modifiers::NONE,
        Modifiers::SHIFT,
    );
    release(
        &mut h,
        from + vec2(g.axis.width(Tick(100)), 0.0),
        Modifiers::SHIFT,
    );
    assert_eq!(get(&h).start, n.start + Tick(100));
    h.key_press(egui::Key::Q);
    h.run_steps(2);
    assert_eq!(get(&h).start, n.start);
    // The toolbar button does the same.
    h.get_by_role_and_label(Role::Button, de::PIANO_ROLL_QUANTIZE)
        .click();
    h.run_steps(2);
    assert_eq!(h.state().undo_text().as_deref(), Some("Quantisieren"));
}

/// A nudge that the clip start clamps to zero changes nothing: no undo step, not dirty (#220).
#[test]
fn a_nudge_that_changes_nothing_leaves_no_undo_step() {
    let (mut app, clip) = lead_a();
    let first = *notes_of(&app, clip).iter().min_by_key(|n| n.start).unwrap();
    assert_eq!(
        first.start,
        Tick(0),
        "Lead A starts with a note at the clip start"
    );
    select(&mut app, vec![first.id]);
    let mut h = harness(app);
    assert!(!h.state().doc().is_dirty());
    let undo_before = h.state().undo_text();
    h.key_press(egui::Key::ArrowLeft);
    h.run_steps(2);
    assert_eq!(
        notes_of(h.state(), clip).iter().map(|n| n.start).min(),
        Some(Tick(0))
    );
    assert_eq!(h.state().undo_text(), undo_before);
    assert_eq!(h.state().undo_text().as_deref(), None);
    assert!(!h.state().doc().is_dirty());
}

/// "Strg A / Entf — Alle wählen / löschen."
#[test]
fn ctrl_a_selects_all_and_delete_deletes() {
    let (app, clip) = lead_a();
    let mut h = harness(app);
    let total = notes_of(h.state(), clip).len();
    h.key_press_modifiers(Modifiers::COMMAND, egui::Key::A);
    h.run_steps(2);
    assert_eq!(h.state().ui().selection.notes.len(), total);
    h.get_by_label(&komponist_i18n::Lang::De.status_notes_selected("Lead A", total));
    h.key_press(egui::Key::Delete);
    h.run_steps(2);
    assert!(notes_of(h.state(), clip).is_empty());
    // The empty clip stays free of instructions.
    assert!(h.query_by_label_contains("Stift: Klick").is_none());
}

// ------------------------------------------------------------------------------------------------
// Selection, tools, keyboard, lane

#[test]
fn click_shift_click_and_box_select() {
    let (app, clip) = lead_a();
    let mut h = harness(app);
    let g = geometry(&h, clip);
    let notes = notes_of(h.state(), clip);
    click_with(&mut h, note_center(&g, &notes[2]), Modifiers::NONE);
    assert_eq!(h.state().ui().selection.notes, [notes[2].id].into());
    click_with(&mut h, note_center(&g, &notes[3]), Modifiers::SHIFT);
    assert_eq!(
        h.state().ui().selection.notes,
        [notes[2].id, notes[3].id].into()
    );
    click_with(&mut h, note_center(&g, &notes[2]), Modifiers::SHIFT);
    assert_eq!(h.state().ui().selection.notes, [notes[3].id].into());
    // A box from an empty spot on G#4 down to C4 over the first 220 ticks takes C4, E4, G4
    // (A4 starts at 480).
    let a = pos2(g.x_of_local(Tick(220)), g.row_top(68) + 6.0);
    let b = pos2(g.x_of_local(Tick(0)) + 1.0, g.row_top(60) + 10.0);
    drag_with(&mut h, a, b, Modifiers::NONE);
    let want: std::collections::BTreeSet<NoteId> = [notes[0].id, notes[1].id, notes[2].id].into();
    assert_eq!(h.state().ui().selection.notes, want);
    // A click on empty space clears.
    click_with(
        &mut h,
        pos2(g.x_of_local(Tick(BAR + 3000)), g.row_top(75) + 3.0),
        Modifiers::NONE,
    );
    assert!(h.state().ui().selection.notes.is_empty());
}

#[test]
fn eraser_deletes_by_click_and_drag() {
    let (mut app, clip) = lead_a();
    app.dispatch(Action::Ui(UiAction::SetTool(Tool::Eraser)));
    let mut h = harness(app);
    let g = geometry(&h, clip);
    let notes = notes_of(h.state(), clip);
    click_with(&mut h, note_center(&g, &notes[2]), Modifiers::NONE);
    assert_eq!(notes_of(h.state(), clip).len(), notes.len() - 1);
    // Drag across the C4 and E4 rows at the clip start.
    let from = pos2(g.x_of_local(Tick(100)), g.row_top(64) + 5.0);
    let to = pos2(g.x_of_local(Tick(100)), g.row_top(60) + 5.0);
    drag_with(&mut h, from, to, Modifiers::NONE);
    let left = notes_of(h.state(), clip);
    assert!(
        left.iter()
            .all(|n| n.id != notes[0].id && n.id != notes[1].id)
    );
    undo(&mut h);
    assert_eq!(notes_of(h.state(), clip).len(), notes.len() - 1, "one step");
}

#[test]
fn toolbar_switches_tools_grid_and_snap() {
    let (app, _) = lead_a();
    let mut h = harness(app);
    h.get_by_role_and_label(Role::RadioButton, de::PIANO_ROLL_PENCIL)
        .click();
    h.run_steps(2);
    assert_eq!(h.state().ui().piano_roll.tool, Tool::Pencil);
    h.key_press(egui::Key::Num3);
    h.run_steps(2);
    assert_eq!(h.state().ui().piano_roll.tool, Tool::Eraser);
    dock_node(&h, Role::Button, de::VIEW_SNAP).click();
    h.run_steps(2);
    assert!(!h.state().ui().piano_roll.snap);
    h.key_press_modifiers(Modifiers::COMMAND, egui::Key::CloseBracket);
    h.run_steps(2);
    assert_eq!(h.state().ui().piano_roll.grid, Grid::Eighth);
    dock_node(&h, Role::Button, de::VIEW_ZOOM_IN).click();
    h.run_steps(2);
    assert!(h.state().ui().piano_roll.px_per_bar > 320.0);
    h.key_press_modifiers(Modifiers::ALT, egui::Key::Plus);
    h.run_steps(2);
    assert_eq!(h.state().ui().piano_roll.key_height, 15.0);
}

#[test]
fn toolbar_fields_change_the_selection() {
    let (mut app, clip) = lead_a();
    let n = notes_of(&app, clip)[2]; // G4, velocity 100, 2 steps
    select(&mut app, vec![n.id]);
    let mut h = harness(app);
    let field = toolbar_field(&h, de::PIANO_ROLL_VELOCITY);
    assert_eq!(field.value().as_deref(), Some("100"));
    toolbar_field(&h, de::PIANO_ROLL_LENGTH);
    let note = toolbar_field(&h, de::PIANO_ROLL_NOTE);
    assert_eq!(note.value().as_deref(), Some("G4"));
    note.increment_accesskit();
    h.run_steps(2);
    let get = |h: &Harness<'_, App>| {
        *notes_of(h.state(), clip)
            .iter()
            .find(|q| q.id == n.id)
            .unwrap()
    };
    assert_eq!(get(&h).pitch, n.pitch + 1);
    toolbar_field(&h, de::PIANO_ROLL_LENGTH).increment_accesskit();
    h.run_steps(2);
    assert_eq!(get(&h).length, n.length + Tick(240));
    // Drag ↑ on Vel: 10 px = +10, one undo step.
    let r = toolbar_field(&h, de::PIANO_ROLL_VELOCITY).rect();
    drag_with(
        &mut h,
        r.center(),
        r.center() + vec2(0.0, -10.0),
        Modifiers::NONE,
    );
    assert_eq!(get(&h).velocity, 110);
    assert_eq!(h.state().undo_text().as_deref(), Some("Velocity"));
}

#[test]
fn toolbar_displays_ranges_and_moves_selected_values_together() {
    let (mut app, clip) = lead_a();
    let notes = notes_of(&app, clip);
    select(&mut app, vec![notes[0].id, notes[2].id]);
    let mut h = harness(app);
    let value = |h: &Harness<'_, App>, label| toolbar_field(h, label).value();
    assert_eq!(value(&h, de::PIANO_ROLL_NOTE).as_deref(), Some("C4–G4"));
    assert_eq!(value(&h, de::PIANO_ROLL_LENGTH).as_deref(), Some("1/8–1/2"));
    assert_eq!(
        value(&h, de::PIANO_ROLL_VELOCITY).as_deref(),
        Some("70–100")
    );
    let note = toolbar_field(&h, de::PIANO_ROLL_NOTE);
    let length = toolbar_field(&h, de::PIANO_ROLL_LENGTH);
    let velocity = toolbar_field(&h, de::PIANO_ROLL_VELOCITY);
    assert!(note.rect().right() <= length.rect().left());
    assert!(length.rect().right() <= velocity.rect().left());
    note.increment_accesskit();
    h.run_steps(2);
    assert_eq!(value(&h, de::PIANO_ROLL_NOTE).as_deref(), Some("C#4–G#4"));
    let start = toolbar_field(&h, de::PIANO_ROLL_VELOCITY).rect().center();
    drag_with(&mut h, start, start - vec2(0.0, 40.0), Modifiers::NONE);
    assert_eq!(
        value(&h, de::PIANO_ROLL_VELOCITY).as_deref(),
        Some("97–127")
    );
    undo(&mut h);
    assert_eq!(
        value(&h, de::PIANO_ROLL_VELOCITY).as_deref(),
        Some("70–100")
    );
}

#[test]
fn keyboard_click_auditions_on_the_clip_track() {
    let (app, clip) = lead_a();
    let mut h = harness(app);
    let track = h.state().project().find_clip(clip).unwrap().0.id;
    h.state_mut().clear_dispatched();
    let key = h.get_by_role_and_label(Role::Button, "Taste C4");
    let at = key.rect().center();
    h.hover_at(at);
    h.step();
    button(&h, at, PointerButton::Primary, true, Modifiers::NONE);
    h.run_steps(2);
    let on = Action::Transport(TransportAction::LiveNote {
        track: Some(track),
        key: 60,
        velocity: 100,
    });
    assert!(h.state().dispatched().any(|a| *a == on));
    button(&h, at, PointerButton::Primary, false, Modifiers::NONE);
    h.run_steps(2);
    let off = Action::Transport(TransportAction::LiveNote {
        track: Some(track),
        key: 60,
        velocity: 0,
    });
    assert!(h.state().dispatched().any(|a| *a == off));
    assert_eq!(h.state().ui().focus, FocusArea::PianoRoll);
}

#[test]
fn dragging_clip_section_edges_resizes_without_editing_the_clip() {
    use komponist_i18n::Lang;
    use komponist_model::automation::AutomationTarget;

    let lang = Lang::De;
    let (app, clip) = lead_a();
    let volume = lang.param_volume();
    let pan = lang.param_pan();
    let project = komponist_model::edits::automation::add_clip_automation(
        app.project(),
        clip,
        AutomationTarget::Volume,
        volume.into(),
    )
    .unwrap();
    let project = komponist_model::edits::automation::add_clip_automation(
        &project,
        clip,
        AutomationTarget::Pan,
        pan.into(),
    )
    .unwrap();
    let mut app = App::headless(project);
    app.ui_mut().layout.sizes[2].dock_tabs = komponist_app::ui_state::DockHeights::all(TEST_DOCK);
    app.dispatch(Action::Ui(UiAction::OpenClip(clip)));
    // A splitter drag must stay separate from note and envelope editing even in pencil mode.
    app.ui_mut().piano_roll.tool = Tool::Pencil;
    let original = app.project().find_clip(clip).unwrap().1.clone();
    let mut h = harness(app);

    let group = |h: &Harness<'_, App>, label: &str| {
        h.get_all_by_role_and_label(Role::Group, label)
            .map(|node| node.rect())
            .max_by(|a, b| a.height().total_cmp(&b.height()))
            .unwrap()
    };
    let volume_lane = lang.a11y_automation_clip_lane(volume);
    let pan_lane = lang.a11y_automation_clip_lane(pan);
    let notes_height = |h: &Harness<'_, App>| {
        h.get_by_role_and_label(Role::Grid, lang.piano_roll_notes())
            .rect()
            .height()
    };
    let velocity = lang.piano_roll_velocity_lane();
    let resize = |h: &mut Harness<'_, App>, label, dy| {
        let from = h
            .get_by_role_and_label(Role::Splitter, &lang.dock_section_height(label))
            .rect()
            .center();
        drag_with(h, from, from + vec2(0.0, dy), Modifiers::NONE);
    };
    resize(&mut h, volume, -32.0);
    assert_eq!(group(&h, &volume_lane).height(), 128.0);
    assert_eq!(group(&h, &pan_lane).height(), 96.0);

    let notes_before = notes_height(&h);
    resize(&mut h, velocity, -40.0);
    assert_eq!(group(&h, velocity).height(), 104.0);
    assert_eq!(notes_height(&h), notes_before - 40.0);
    assert_eq!(group(&h, &volume_lane).height(), 128.0);
    assert_eq!(h.state().project().find_clip(clip).unwrap().1, &original);

    resize(&mut h, pan, 120.0);
    assert_eq!(group(&h, &pan_lane).height(), 48.0);
    assert_eq!(group(&h, &volume_lane).height(), 128.0);

    let splitter = lang.dock_section_height(pan);
    h.get_by_role_and_label(Role::Splitter, &splitter)
        .increment_accesskit();
    h.run();
    let step = komponist_tokens::space::SPACE_2;
    assert_eq!(group(&h, &pan_lane).height(), 48.0 + step);
    h.get_by_role_and_label(Role::Splitter, &splitter).focus();
    h.run();
    h.key_press(egui::Key::ArrowDown);
    h.run();
    assert_eq!(group(&h, &pan_lane).height(), 48.0);
    assert_eq!(h.state().project().find_clip(clip).unwrap().1, &original);
    assert!(h.state().doc().undo_label().is_none());
}

#[test]
fn velocity_lane_sets_the_nearest_start() {
    let (app, clip) = lead_a();
    let mut h = harness(app);
    let g = geometry(&h, clip);
    let lane = g.lane.unwrap();
    let notes = notes_of(h.state(), clip);
    // Step 4: B4 alone (velocity 112). Press at the stem's base + 26 px → 64.
    let b4 = notes.iter().find(|n| n.start == Tick(4 * 240)).unwrap();
    let at = pos2(g.x_of_local(b4.start) + 2.0, lane.bottom() - 4.0 - 26.0);
    click_with(&mut h, at, Modifiers::NONE);
    let after = notes_of(h.state(), clip);
    assert_eq!(after.iter().find(|n| n.id == b4.id).unwrap().velocity, 64);
    assert_eq!(h.state().undo_text().as_deref(), Some("Velocity"));
}

#[test]
fn velocity_lane_drag_keeps_the_grabbed_marker() {
    let (app, clip) = lead_a();
    let mut h = harness(app);
    let g = geometry(&h, clip);
    let lane = g.lane.unwrap();
    let notes = notes_of(h.state(), clip);
    let grabbed = notes.iter().find(|n| n.start == Tick(4 * 240)).unwrap();
    let other = notes.iter().find(|n| n.start > grabbed.start).unwrap();
    let base = lane.bottom() - 4.0;
    let from = pos2(g.x_of_local(grabbed.start) + 2.0, base - 26.0);
    let over_other = pos2(g.x_of_local(other.start) + 2.0, base - 13.0);
    let past_lane = pos2(lane.right() + 10.0, base - 39.0);

    h.hover_at(from);
    h.step();
    button(&h, from, PointerButton::Primary, true, Modifiers::NONE);
    h.step();
    h.hover_at(over_other);
    h.step();
    let mut expected = notes.clone();
    let index = expected.iter().position(|n| n.id == grabbed.id).unwrap();
    expected[index].velocity = 32;
    assert_eq!(notes_of(h.state(), clip), expected);

    h.hover_at(past_lane);
    h.step();
    button(
        &h,
        past_lane,
        PointerButton::Primary,
        false,
        Modifiers::NONE,
    );
    h.run_steps(2);
    expected[index].velocity = 95;
    assert_eq!(notes_of(h.state(), clip), expected);
    undo(&mut h);
    assert_eq!(notes_of(h.state(), clip), notes);
}

#[test]
fn notes_past_the_clip_end_lengthen_it() {
    let (mut app, clip) = lead_a();
    app.dispatch(Action::Ui(UiAction::SetTool(Tool::Pencil)));
    let mut h = harness(app);
    let g = geometry(&h, clip);
    assert_eq!(
        h.state().project().find_clip(clip).unwrap().1.length,
        Tick(2 * BAR)
    );
    let at = pos2(g.x_of_local(Tick(2 * BAR + 300)), g.row_top(72) + 4.0);
    click_with(&mut h, at, Modifiers::NONE);
    assert_eq!(
        h.state().project().find_clip(clip).unwrap().1.length,
        Tick(3 * BAR)
    );
    undo(&mut h);
    assert_eq!(
        h.state().project().find_clip(clip).unwrap().1.length,
        Tick(2 * BAR),
        "note and clip length are one undo step"
    );
}

// ------------------------------------------------------------------------------------------------
// Empty clip, playback, accessibility

/// S10 "Leerer Clip — Piano Roll zeigt Raster und Klaviatur, Stift ist vorausgewählt."
fn reference_empty_clip_app() -> (App, ClipId) {
    let mut app = App::headless(demo_project());
    let track = app.project().tracks[2].id;
    app.dispatch(Action::Edit(EditAction::AddClip {
        track,
        clip: NewClip {
            start: Tick(16 * BAR),
            length: Tick(BAR),
            name: "MIDI-Clip".to_owned(),
            content: NewClipContent::Midi {
                notes: Vec::new(),
                take_name: String::new(),
            },
        },
    }));
    let clip = app.ui().editor.clip.expect("opened");
    (app, clip)
}

fn empty_clip_app() -> (App, ClipId) {
    let mut app = App::headless(demo_project());
    let track = app.project().tracks[2].id;
    app.dispatch(Action::Edit(EditAction::AddClip {
        track,
        clip: NewClip {
            start: Tick(16 * BAR),
            length: Tick(BAR),
            name: "MIDI-Clip".to_owned(),
            content: NewClipContent::Midi {
                notes: Vec::new(),
                take_name: String::new(),
            },
        },
    }));
    let clip = app.ui().editor.clip.expect("opened");
    (app, clip)
}

#[test]
fn an_empty_clip_opens_with_the_pencil() {
    let (app, clip) = empty_clip_app();
    assert_eq!(app.ui().piano_roll.tool, Tool::Pencil);
    let mut h = harness(app);
    assert!(h.query_by_label_contains("Stift: Klick").is_none());
    h.get_by_role_and_label(Role::Button, "Taste C4");
    assert!(notes_of(h.state(), clip).is_empty());
    let g = geometry(&h, clip);
    click_with(
        &mut h,
        pos2(g.x_of_local(Tick(10)), g.row_top(64) + 3.0),
        Modifiers::NONE,
    );
    assert_eq!(notes_of(h.state(), clip).len(), 1);
    h.get_by_role_and_label(Role::GridCell, "Note E4, 17.1.000");
}

#[test]
fn visible_notes_have_accesskit_nodes() {
    let (mut app, clip) = lead_a();
    let n = notes_of(&app, clip)[3];
    select(&mut app, vec![n.id]);
    let h = harness(app);
    // Lead A starts at bar 9: C4 at 9.1.000; A4 two steps later.
    h.get_by_role_and_label(Role::GridCell, "Note C4, 9.1.000");
    let a4 = h.get_by_role_and_label(Role::GridCell, "Note A4, 9.1.120");
    assert_eq!(a4.accesskit_node().is_selected(), Some(true));
    let grid = h
        .get_by_role_and_label(Role::Grid, de::PIANO_ROLL_NOTES)
        .rect();
    let keyboard = h
        .get_by_role_and_label(Role::Group, de::PIANO_ROLL_KEYBOARD)
        .rect();
    let lane = h
        .get_by_role_and_label(Role::Group, de::PIANO_ROLL_VELOCITY_LANE)
        .rect();
    let ruler = dock_node(&h, Role::Slider, "Lineal").rect();
    assert!(grid.contains_rect(a4.rect()), "{grid:?} / {:?}", a4.rect());
    assert!(keyboard.right() <= grid.left(), "{keyboard:?} / {grid:?}");
    assert!(ruler.bottom() <= grid.top(), "{ruler:?} / {grid:?}");
    assert!(grid.bottom() <= lane.top(), "{grid:?} / {lane:?}");
    // Only visible notes: none below the lowest visible key.
    let g = geometry(&h, clip);
    let hidden = notes_of(h.state(), clip)
        .iter()
        .filter(|n| n.pitch < g.bottom_key() || n.pitch > g.top_key)
        .count();
    let cells = h
        .root()
        .children_recursive()
        .filter(|c| {
            // Notes only: the arrangement's clips are grid cells too.
            let n = c.accesskit_node();
            n.role() == Role::GridCell && n.label().is_some_and(|l| l.starts_with("Note "))
        })
        .count();
    assert_eq!(cells, notes_of(h.state(), clip).len() - hidden);
}

#[test]
fn notes_and_keys_light_up_while_playing() {
    // Pure part in `edit::tests::playhead_inside_clips_and_loops`; here through the engine.
    let (mut app, clip) = lead_a();
    app.dispatch(Action::Transport(TransportAction::Locate(Tick(8 * BAR))));
    let mut h = harness(app);
    h.key_press(egui::Key::Space);
    run_until(&mut h, "the playhead in bar 9", |a| {
        a.engine().playhead() >= Tick(8 * BAR + 100)
    });
    h.step();
    let g = geometry(&h, clip);
    let image = h.render().expect("render");
    let ppp = 1.0;
    // C4 (60) sounds from the clip start for 8 steps: its key shows `key-playing`.
    let key = Rect::from_min_size(
        pos2(g.keys.left() + 2.0, g.row_top(60) + 2.0),
        vec2(4.0, 4.0),
    );
    let px = image.get_pixel((key.center().x * ppp) as u32, (key.center().y * ppp) as u32);
    let playing =
        komponist_tokens::TrackPalette::new(h.state().project().tracks[2].hue.0).key_playing;
    assert_eq!([px[0], px[1], px[2]], [playing[0], playing[1], playing[2]]);
    h.key_press(egui::Key::Space);
    h.run_steps(2);
}

// ------------------------------------------------------------------------------------------------
// Snapshots

/// The S01 state of the dock: Lead A, notes 7 and 8 selected (`pianoRoll({sel:[6,7]})`),
/// playhead at 10.2.120, stopped.
fn s01() -> App {
    let (mut app, clip) = reference_lead_a();
    app.ui_mut().layout.sizes[2].dock_tabs =
        komponist_app::ui_state::DockHeights::all(size::dock::DEFAULT);
    let notes = notes_of(&app, clip);
    select(&mut app, vec![notes[6].id, notes[7].id]);
    app.dispatch(Action::Transport(TransportAction::Locate(Tick(36_000))));
    app
}

/// The same screen in English (#5).
#[test]
fn snapshot_of_the_piano_roll_in_english() {
    let mut h = harness_at(s01().with_lang(komponist_i18n::Lang::En), 1.0);
    run_until(&mut h, "the playhead at 10.2.120", |a| {
        a.engine().playhead() == Tick(36_000)
    });
    h.state_mut().ui_mut().piano_roll.top_key = 74;
    h.run_steps(3);
    dock_snapshot(&mut h, "piano-roll-s01-en-1x").unwrap();
}

#[test]
fn snapshots_of_the_piano_roll() {
    let mut results = SnapshotResults::new();
    for ppp in [1.0, 2.0] {
        let mut h = harness_at(s01(), ppp);
        run_until(&mut h, "the playhead at 10.2.120", |a| {
            a.engine().playhead() == Tick(36_000)
        });
        // The screen's key range (`pianoRoll`: `TOP=74`); opening the clip fitted it to the top.
        h.state_mut().ui_mut().piano_roll.top_key = 74;
        h.run_steps(3);
        results.add(dock_snapshot(&mut h, &format!("piano-roll-s01-{ppp}x")));
    }
    let (app, _) = reference_empty_clip_app();
    let mut h = harness_at(app, 1.0);
    h.run_steps(3);
    results.add(dock_snapshot(&mut h, "piano-roll-empty-1x"));

    // At 24 px note names fit. At 4 px a white selection outline is still visible.
    for (name, key_height, px_per_bar) in [("keys-24", 24.0, 640.0), ("keys-4", 4.0, 160.0)] {
        let mut app = s01();
        app.ui_mut().layout.sizes[2].dock_tabs =
            komponist_app::ui_state::DockHeights::all(TEST_DOCK);
        app.ui_mut().piano_roll.key_height = key_height;
        app.ui_mut().piano_roll.px_per_bar = px_per_bar;
        let mut h = harness_at(app, 1.0);
        h.run_steps(3);
        let top = if key_height > 12.0 { 74 } else { 90 };
        h.state_mut().ui_mut().piano_roll.top_key = top;
        h.run_steps(2);
        results.add(dock_snapshot(&mut h, &format!("piano-roll-{name}-1x")));
    }
    results.unwrap();
}

#[test]
fn snapshots_of_the_compact_and_empty_piano_roll() {
    let mut results = SnapshotResults::new();
    let viewport = vec2(1024.0, 700.0);
    for (lang, suffix) in [(Lang::De, ""), (Lang::En, "-en")] {
        let mut app = s01().with_lang(lang);
        app.ui_mut().layout.dock_maximized = false;
        app.ui_mut().layout.sizes[0].dock_tabs = komponist_app::ui_state::DockHeights::all(290.0);
        let mut h = harness_size(app, viewport, 1.0);
        run_until(&mut h, "the playhead at 10.2.120", |a| {
            a.engine().playhead() == Tick(36_000)
        });
        h.state_mut().ui_mut().piano_roll.top_key = 74;
        h.run_steps(3);
        let lane = dock_node(&h, Role::Group, lang.piano_roll_velocity_lane());
        assert_eq!(lane.rect().height(), 48.0);
        let length = toolbar_field(&h, lang.piano_roll_length());
        let zoom = dock_node(&h, Role::Button, lang.view_zoom_out());
        assert!(length.rect().right() < zoom.rect().left());
        assert!(
            length.rect().top() < zoom.rect().bottom()
                && zoom.rect().top() < length.rect().bottom()
        );
        results.add(dock_snapshot(
            &mut h,
            &format!("piano-roll-compact{suffix}-1x"),
        ));
    }

    let (app, _) = reference_empty_clip_app();
    let mut h = harness_at(app.with_lang(Lang::En), 1.0);
    h.run_steps(3);
    results.add(dock_snapshot(&mut h, "piano-roll-empty-en-1x"));
    results.unwrap();
}

/// Every "Raster" value changes the drawn grid lines at a zoom where it fits; at low zoom the
/// display thins out to a coarser level while the snap grid stays.
#[test]
fn every_raster_draws_its_own_grid_and_thins_at_low_zoom() {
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
    let render = |grid: Grid, px_per_bar: f32| {
        let (mut app, clip) = lead_a();
        app.ui_mut().piano_roll.px_per_bar = px_per_bar;
        app.ui_mut().piano_roll.grid = grid;
        let mut h = harness(app);
        h.run_steps(2);
        let grid = geometry(&h, clip).grid;
        crate::snapshot_region::Frame::capture(&mut h).crop("piano roll grid", grid, 0.0)
    };
    let images: Vec<_> = grids.iter().map(|g| render(*g, 960.0)).collect();
    for i in 0..grids.len() {
        for j in i + 1..grids.len() {
            assert!(
                images[i] != images[j],
                "{:?} and {:?} draw the same grid",
                grids[i],
                grids[j]
            );
        }
    }
    // 160 px per bar: a 1/32 (5 px) draws the 1/16 level (10 px), a 1/16 triplet (6.7 px) the
    // 1/8 triplet level (13 px).
    assert!(render(Grid::ThirtySecond, 160.0) == render(Grid::Sixteenth, 160.0));
    assert!(render(Grid::SixteenthTriplet, 160.0) == render(Grid::EighthTriplet, 160.0));
    // Snap is untouched by the display.
    let (mut app, _) = lead_a();
    app.ui_mut().piano_roll.grid = Grid::ThirtySecond;
    assert_eq!(app.ui().piano_roll.grid, Grid::ThirtySecond);
}

/// A 1/32 raster at 160 px per bar (thinned to 1/16) and at 640 px per bar (full).
#[test]
fn snapshots_of_the_piano_roll_grid() {
    let mut results = SnapshotResults::new();
    for px_per_bar in [160.0, 640.0] {
        let (mut app, clip) = reference_lead_a();
        app.ui_mut().piano_roll.px_per_bar = px_per_bar;
        app.ui_mut().piano_roll.grid = Grid::ThirtySecond;
        let mut h = harness(app);
        h.run_steps(2);
        let g = geometry(&h, clip);
        let area = g.keys.union(g.ruler).union(g.grid);
        results.add(crate::snapshot_region::Frame::capture(&mut h).compare(
            &format!("piano-roll-grid-32-{px_per_bar}px-1x"),
            area,
            0.0,
        ));
    }
    results.unwrap();
}

// ------------------------------------------------------------------------------------------------
// Performance

/// 10 000 notes in one clip (ARCHITECTURE §9.2: UI frame ≤ 8 ms). Debug builds are slow, so
/// the hard limit is only checked with optimisations; the time is printed either way.
#[test]
fn ten_thousand_notes_frame_time() {
    let p: Project = demo_project();
    let track = p.tracks[2].id;
    let notes: Vec<NewNote> = (0..10_000)
        .map(|i| NewNote {
            start: Tick(i as i64 * 60),
            length: Tick(120 + (i as i64 % 7) * 60),
            pitch: 48 + (i * 7 % 36) as u8,
            velocity: 30 + (i * 13 % 97) as u8,
        })
        .collect();
    let (p, clip) = komponist_model::edits::add_clip(
        &p,
        track,
        NewClip {
            start: Tick(32 * BAR),
            length: Tick(10_000 * 60 + BAR),
            name: "Dicht".to_owned(),
            content: NewClipContent::Midi {
                notes,
                take_name: String::new(),
            },
        },
    )
    .unwrap();
    let mut app = App::headless(p);
    app.dispatch(Action::Ui(UiAction::OpenClip(clip)));
    // Zoomed out so that thousands are visible: 1/16 bar per 24 px.
    app.ui_mut().piano_roll.px_per_bar = 24.0;
    app.ui_mut().piano_roll.key_height = 4.0;
    app.dispatch(Action::Ui(UiAction::SelectAll));
    let mut h = harness(app);
    let mut times = Vec::new();
    for i in 0..20 {
        h.hover_at(pos2(600.0 + i as f32, 900.0));
        let t = Instant::now();
        h.step();
        times.push(t.elapsed());
    }
    times.sort();
    let median = times[times.len() / 2];
    eprintln!("piano roll, 10 000 notes, median frame (whole app, CPU side): {median:?}");
    if !cfg!(debug_assertions) {
        assert!(median < Duration::from_millis(8), "{median:?}");
    }
}

// ---------------------------------------------------------------------------------------------
// WP-47a: editor polish

/// Z fits the clip's length across the grid, from its start, and shows its notes.
#[test]
fn z_fits_the_clip() {
    let (app, clip) = lead_a();
    let mut h = harness(app);
    h.state_mut()
        .dispatch(Action::Ui(UiAction::Focus(FocusArea::PianoRoll)));
    h.state_mut().ui_mut().piano_roll.scroll_tick = 1000.0;
    h.state_mut().dispatch(Action::Ui(UiAction::ZoomToFit));
    h.run_steps(3);
    let g = geometry(&h, clip);
    let pr = h.state().ui().piano_roll;
    assert_eq!(pr.scroll_tick, 0.0);
    // Lead A is two bars long.
    let clip_end = g.x_of_local(Tick(2 * BAR));
    assert!(
        (clip_end - g.grid.right()).abs() < 1.5,
        "the clip ends at the right edge of the grid: {clip_end} vs {}",
        g.grid.right()
    );
}

/// + / − zoom around the mouse pointer: the tick under it stays where it is.
#[test]
fn zoom_keeps_the_tick_under_the_pointer() {
    let (app, clip) = lead_a();
    let mut h = harness(app);
    h.state_mut()
        .dispatch(Action::Ui(UiAction::Focus(FocusArea::PianoRoll)));
    let g = geometry(&h, clip);
    let x = g.x_of_local(Tick(BAR));
    let at = pos2(x, g.grid.center().y);
    let tick = g.tick_at(x);
    h.hover_at(at);
    h.run_steps(2);
    for steps in [1, 1, -1] {
        h.state_mut().dispatch(Action::Ui(UiAction::Zoom {
            vertical: false,
            steps,
        }));
        h.run_steps(2);
        let after = geometry(&h, clip);
        assert!(
            (after.tick_at(x) - tick).abs() * f64::from(after.axis.px_per_tick) < 1.0,
            "the tick under the pointer moved"
        );
    }
    assert!(h.state().ui().piano_roll.px_per_bar > 320.0);
}

/// Without the pointer over the grid, + / − zoom around the playhead when it is visible.
#[test]
fn zoom_without_a_pointer_keeps_the_playhead_in_place() {
    let (mut app, clip) = lead_a();
    // Bar 9 + 1 beat: Lead A starts at bar 9, so the playhead is visible at the left.
    let head = Tick(8 * BAR + 960);
    app.dispatch(Action::Transport(TransportAction::Locate(head)));
    let mut h = harness(app);
    h.state_mut()
        .dispatch(Action::Ui(UiAction::Focus(FocusArea::PianoRoll)));
    run_until(&mut h, "the playhead at the locate", |a| {
        a.engine().playhead() == head
    });
    h.hover_at(pos2(2.0, 2.0));
    h.run_steps(2);
    let g = geometry(&h, clip);
    let x = g.axis.x(head);
    h.state_mut().dispatch(Action::Ui(UiAction::Zoom {
        vertical: false,
        steps: 1,
    }));
    h.run_steps(2);
    let after = geometry(&h, clip);
    assert!((after.axis.x(head) - x).abs() < 1.0, "playhead stayed");
    assert!(h.state().ui().piano_roll.px_per_bar > 320.0);
}

/// Alt + / Alt − change the key height in whole pixels, within the limits.
#[test]
fn key_heights_change_in_whole_pixels() {
    let (mut app, _) = lead_a();
    app.dispatch(Action::Ui(UiAction::Focus(FocusArea::PianoRoll)));
    let mut seen = vec![app.ui().piano_roll.key_height];
    for _ in 0..5 {
        app.dispatch(Action::Ui(UiAction::Zoom {
            vertical: true,
            steps: 1,
        }));
        seen.push(app.ui().piano_roll.key_height);
    }
    assert_eq!(seen, [12.0, 15.0, 19.0, 24.0, 24.0, 24.0]);
    for _ in 0..12 {
        app.dispatch(Action::Ui(UiAction::Zoom {
            vertical: true,
            steps: -1,
        }));
        let h = app.ui().piano_roll.key_height;
        assert_eq!(h, h.round(), "whole pixels");
    }
    assert_eq!(app.ui().piano_roll.key_height, size::key::MIN);
}

/// The toolbar's grid and snap act on the piano roll whatever has the focus.
#[test]
fn the_toolbar_names_its_editor_for_grid_and_snap() {
    let (app, _) = lead_a();
    let mut h = harness(app);
    h.state_mut()
        .dispatch(Action::Ui(UiAction::Focus(FocusArea::Arrangement)));
    let arrangement = h.state().ui().arrangement.grid;
    dock_node(&h, Role::ComboBox, de::VIEW_GRID).click();
    h.run_steps(3);
    h.get_by_role_and_label(Role::ListBoxOption, "1/8").click();
    h.run_steps(3);
    assert_eq!(h.state().ui().piano_roll.grid, Grid::Eighth);
    assert_eq!(h.state().ui().arrangement.grid, arrangement, "untouched");
    let snap = h.state().ui().arrangement.snap;
    dock_node(&h, Role::Button, de::VIEW_SNAP).click();
    h.run_steps(2);
    assert!(!h.state().ui().piano_roll.snap);
    assert_eq!(h.state().ui().arrangement.snap, snap, "untouched");
}

/// A computer keyboard note lights its key like a playing note (prototype `app.held`).
#[test]
fn held_keyboard_notes_light_their_keys() {
    let (mut app, clip) = lead_a();
    app.dispatch(Action::Ui(UiAction::ToggleKeyboardMidi));
    let mut h = harness(app);
    let g = geometry(&h, clip);
    // C4 is 60; the key row, sampled in the white keys' area.
    let at = pos2(g.keys.left() + 6.0, g.row(60).center().y);
    let sample = |h: &mut Harness<'_, App>| {
        let img = h.render().expect("render");
        *img.get_pixel(at.x as u32, at.y as u32)
    };
    let before = sample(&mut h);
    // Physical key A plays C4 (`NOTE_KEYS`).
    h.event(Event::Key {
        key: egui::Key::A,
        physical_key: Some(egui::Key::A),
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    });
    h.run_steps(2);
    let held = sample(&mut h);
    assert_ne!(before, held, "the key lights up while held");
    h.event(Event::Key {
        key: egui::Key::A,
        physical_key: Some(egui::Key::A),
        pressed: false,
        repeat: false,
        modifiers: Modifiers::NONE,
    });
    h.run_steps(2);
    assert_eq!(sample(&mut h), before, "and goes dark on release");
}

/// A key held on a MIDI input lights its key too (engine telemetry `held_input_keys`, WP-61),
/// whether or not a track listens to the input.
#[test]
fn held_midi_input_notes_light_their_keys() {
    let (source, receiver) = komponist_audio::TestMidiSource::new();
    let mut app = App::headless_with_midi(demo_project(), receiver);
    app.ui_mut().layout.sizes[2].dock_tabs = komponist_app::ui_state::DockHeights::all(TEST_DOCK);
    let clip = app.project().tracks[2].clips[0].id;
    app.dispatch(Action::Ui(UiAction::OpenClip(clip)));
    let mut h = harness(app);
    let g = geometry(&h, clip);
    let at = pos2(g.keys.left() + 6.0, g.row(60).center().y);
    let sample = |h: &mut Harness<'_, App>| {
        let img = h.render().expect("render");
        *img.get_pixel(at.x as u32, at.y as u32)
    };
    let before = sample(&mut h);
    let port = komponist_audio::MidiPortId(0);
    // The null backend takes the message within a few callbacks (real time).
    let wait = |h: &mut Harness<'_, App>, lit: bool, why: &str| {
        wait_until(why, PATIENCE, Duration::from_millis(10), || {
            h.run_steps(1);
            (sample(h) != before) == lit
        });
    };
    assert!(source.note_on(port, 60, 100));
    wait(&mut h, true, "the key lights up while held");
    assert!(source.note_off(port, 60));
    wait(&mut h, false, "and goes dark on release");
}

/// A drag on a toolbar field is one gesture; Esc restores the notes and the field sends
/// nothing more.
#[test]
fn esc_cancels_a_toolbar_field_drag() {
    let (mut app, clip) = lead_a();
    let n = notes_of(&app, clip)[2];
    select(&mut app, vec![n.id]);
    let mut h = harness(app);
    let r = toolbar_field(&h, de::PIANO_ROLL_VELOCITY).rect();
    let from = r.center();
    h.hover_at(from);
    h.step();
    button(&h, from, PointerButton::Primary, true, Modifiers::NONE);
    h.step();
    for i in 1..=8 {
        h.hover_at(from + vec2(0.0, -(i as f32)));
        h.step();
    }
    let velocity = |h: &Harness<'_, App>| {
        notes_of(h.state(), clip)
            .iter()
            .find(|q| q.id == n.id)
            .unwrap()
            .velocity
    };
    assert_eq!(velocity(&h), n.velocity.saturating_add(8).min(127));
    h.key_press(egui::Key::Escape);
    h.step();
    assert_eq!(velocity(&h), n.velocity, "back at the start");
    for i in 9..=14 {
        h.hover_at(from + vec2(0.0, -(i as f32)));
        h.step();
    }
    button(
        &h,
        from + vec2(0.0, -14.0),
        PointerButton::Primary,
        false,
        Modifiers::NONE,
    );
    h.run_steps(2);
    assert_eq!(velocity(&h), n.velocity, "nothing changes after Esc");
}

/// The velocity lane announces its value in the status bar.
#[test]
fn the_velocity_lane_announces_the_value() {
    let (app, clip) = lead_a();
    let mut h = harness(app);
    let g = geometry(&h, clip);
    let lane = g.lane.unwrap();
    let notes = notes_of(h.state(), clip);
    let b4 = notes.iter().find(|n| n.start == Tick(4 * 240)).unwrap();
    let at = pos2(g.x_of_local(b4.start) + 2.0, lane.bottom() - 4.0 - 26.0);
    click_with(&mut h, at, Modifiers::NONE);
    assert_eq!(h.state().ui().status.clone().unwrap().text, "Velocity 64");
}

#[test]
fn midi_clip_automation_edits_local_content_time_without_changing_notes() {
    use komponist_app::views::automation::Action as Automation;
    use komponist_model::automation::AutomationTarget;

    let (mut app, clip) = lead_a();
    let notes = notes_of(&app, clip);
    app.dispatch(Action::Automation(Automation::AddClip(
        clip,
        AutomationTarget::Volume,
        "Lautstärke".into(),
    )));
    let mut h = harness(app);
    let lane = h
        .get_all_by_role_and_label(Role::Group, "Clip-Automation Lautstärke")
        .map(|node| node.rect())
        .max_by(|a, b| a.left().total_cmp(&b.left()))
        .unwrap();
    double_click(&mut h, pos2(lane.left() + 24.0, lane.center().y));
    let (track, clip_data) = h.state().project().find_clip(clip).unwrap();
    let envelope = &clip_data.automation[0];
    assert_eq!(envelope.points.as_slice().len(), 1);
    assert!(envelope.points.as_slice()[0].tick < clip_data.start);
    assert!(track.automation.lane(&AutomationTarget::Volume).is_some());
    let from = clip_automation_points(&h).next().unwrap().rect().center();
    drag_with(&mut h, from, from - vec2(0.0, 12.0), Modifiers::NONE);
    let moved = clip_automation_points(&h).next().unwrap().rect().center();
    assert!(
        (from.y - moved.y - 12.0).abs() < 0.5,
        "{from:?} → {moved:?}"
    );
    h.state_mut().dispatch(Action::Edit(EditAction::Undo));
    assert_eq!(notes_of(h.state(), clip), notes);
    h.state_mut().dispatch(Action::Edit(EditAction::Undo));
    assert!(
        h.state().project().find_clip(clip).unwrap().1.automation[0]
            .points
            .is_empty()
    );
}

#[test]
fn removing_the_last_clip_envelope_turns_off_the_automation_button() {
    use egui::accesskit::Toggled;
    use komponist_app::views::automation::Action as Automation;
    use komponist_i18n::Lang;
    use komponist_model::automation::AutomationTarget;

    let lang = Lang::De;
    let (mut app, clip) = lead_a();
    app.dispatch(Action::Automation(Automation::AddClip(
        clip,
        AutomationTarget::Pan,
        lang.param_pan().into(),
    )));
    let mut h = harness(app);
    let button = |h: &Harness<'_, App>| {
        h.get_by_role_and_label(Role::Button, lang.automation_clip())
            .rect()
            .center()
    };
    let at = button(&h);
    // Opening the section again stores an explicit visibility preference.
    click_with(&mut h, at, Modifiers::NONE);
    click_with(&mut h, at, Modifiers::NONE);
    assert_eq!(
        h.get_by_role_and_label(Role::Button, lang.automation_clip())
            .accesskit_node()
            .toggled(),
        Some(Toggled::True)
    );

    let close = h
        .get_by_role_and_label(Role::Button, lang.automation_clip_remove())
        .rect()
        .center();
    click_with(&mut h, close, Modifiers::NONE);
    assert_eq!(
        h.get_by_role_and_label(Role::Button, lang.automation_clip())
            .accesskit_node()
            .toggled(),
        Some(Toggled::False)
    );
    let at = button(&h);
    click_with(&mut h, at, Modifiers::NONE);
    h.get_by_role_and_label(Role::TextInput, lang.automation_search());
}

#[test]
fn snapshot_of_clip_automation_in_german_and_english() {
    use komponist_app::views::automation::{Action as Automation, Source};
    use komponist_model::automation::{AutomationTarget, Point, Points, Shape};

    let mut results = SnapshotResults::new();
    for (lang, name) in [
        (komponist_i18n::Lang::De, "automation-clip-de-1x"),
        (komponist_i18n::Lang::En, "automation-clip-en-1x"),
    ] {
        let (app, clip) = reference_lead_a();
        let mut app = app.with_lang(lang);
        app.dispatch(Action::Automation(Automation::AddClip(
            clip,
            AutomationTarget::Pan,
            lang.param_pan().to_owned(),
        )));
        app.dispatch(Action::Automation(Automation::Points(
            Source::Clip(clip, AutomationTarget::Pan),
            Points::new(vec![
                Point {
                    tick: Tick(0),
                    value: 0.2,
                    shape: Shape::Curve { tension: -0.5 },
                },
                Point::linear(Tick(2 * BAR), 0.75),
            ]),
            "undo-automation-add-point",
        )));
        let mut h = harness(app);
        results.add(dock_snapshot(&mut h, name));
    }
    results.unwrap();
}

fn lead_a_with_clip_automation() -> (App, ClipId, komponist_model::automation::Points) {
    use komponist_model::automation::{AutomationTarget, Point, Points};
    use komponist_model::edits::automation::{add_clip_automation, set_clip_points};

    let project = komponist_model::fixtures::demo_song();
    let clip = project.tracks[2].clips[0].id;
    let target = AutomationTarget::Pan;
    let points = Points::new(vec![
        Point::linear(Tick(BAR / 2), 0.25),
        Point::linear(Tick(3 * BAR / 2), 0.75),
    ]);
    let project =
        add_clip_automation(&project, clip, target.clone(), de::PARAM_PAN.into()).unwrap();
    let project = set_clip_points(&project, clip, &target, points.clone()).unwrap();
    let mut app = App::headless(project);
    app.ui_mut().layout.sizes[2].dock_tabs = komponist_app::ui_state::DockHeights::all(TEST_DOCK);
    app.dispatch(Action::Ui(UiAction::OpenClip(clip)));
    (app, clip, points)
}

fn clip_automation_points<'a>(
    h: &'a Harness<'_, App>,
) -> impl Iterator<Item = egui_kittest::Node<'a>> + 'a {
    h.get_all_by_role(Role::Slider).filter(|node| {
        node.accesskit_node()
            .label()
            .is_some_and(|label| label.starts_with("Punkt "))
    })
}

#[test]
fn trimmed_clip_automation_points_are_preserved_and_inactive_until_restored() {
    let (app, clip, points) = lead_a_with_clip_automation();
    let mut h = harness(app);
    assert_eq!(clip_automation_points(&h).count(), 2);
    let ghost = clip_automation_points(&h).last().unwrap();
    let at = ghost.rect().center();
    ghost.click_accesskit();
    h.run_steps(2);

    h.state_mut()
        .dispatch(Action::Edit(EditAction::SetClipLength {
            clip,
            length: Tick(BAR),
        }));
    h.run_steps(2);
    assert_eq!(clip_automation_points(&h).count(), 1);
    h.key_press(egui::Key::Delete);
    h.run_steps(2);
    double_click(&mut h, at);
    drag_with(&mut h, at, at + vec2(16.0, 10.0), Modifiers::COMMAND);
    let saved = |h: &Harness<'_, App>| {
        h.state().project().find_clip(clip).unwrap().1.automation[0]
            .points
            .clone()
    };
    assert_eq!(saved(&h), points);

    // An edit inside the shortened clip still preserves the retained point.
    clip_automation_points(&h).next().unwrap().click_accesskit();
    h.run_steps(2);
    h.key_press(egui::Key::Delete);
    h.run_steps(2);
    assert_eq!(saved(&h).as_slice(), &points.as_slice()[1..]);

    h.state_mut()
        .dispatch(Action::Edit(EditAction::SetClipLength {
            clip,
            length: Tick(2 * BAR),
        }));
    h.run_steps(2);
    assert_eq!(clip_automation_points(&h).count(), 1);
    assert_eq!(saved(&h).as_slice(), &points.as_slice()[1..]);
}

#[test]
fn reopening_a_clip_from_a_new_document_clears_automation_view_state() {
    use komponist_app::ProjectAction;
    use komponist_session::project_io::save_project;

    let (app, clip, _) = lead_a_with_clip_automation();
    let mut replacement = (**app.project()).clone();
    replacement.name = "Next automation document".into();
    let dir = crate::common::scratch("clip-automation-document");
    let path = dir.join("next.komponist");
    save_project(&path, &replacement).unwrap();
    let mut h = harness(app);
    clip_automation_points(&h).next().unwrap().click_accesskit();
    h.run_steps(2);
    assert_eq!(
        clip_automation_points(&h)
            .next()
            .unwrap()
            .accesskit_node()
            .is_selected(),
        Some(true)
    );
    let button = dock_node(&h, Role::Button, "Automation").rect().center();
    click_with(&mut h, button, Modifiers::NONE);
    assert_eq!(clip_automation_points(&h).count(), 0);

    h.state_mut()
        .dispatch(Action::Project(ProjectAction::OpenPath(path)));
    run_until(&mut h, "the replacement project open", |a| {
        a.project().name == replacement.name
    });
    h.state_mut().dispatch(Action::Ui(UiAction::OpenClip(clip)));
    h.run_steps(3);

    let first = clip_automation_points(&h).next().unwrap();
    assert_eq!(first.accesskit_node().is_selected(), Some(false));
}

#[test]
fn the_clip_automation_chooser_adds_a_macro_envelope() {
    use komponist_i18n::Lang;
    use komponist_model::automation::AutomationTarget;

    let (app, clip) = lead_a();
    let mut h = harness(app);
    let button = h
        .get_by_role_and_label(Role::Button, Lang::De.automation_clip())
        .rect()
        .center();
    click_with(&mut h, button, Modifiers::NONE);
    let label = Lang::De.macros_slot(1);
    let option = h
        .get_by_role_and_label(Role::ListBoxOption, &label)
        .rect()
        .center();
    click_with(&mut h, option, Modifiers::NONE);
    let (track, clip) = h.state().project().find_clip(clip).unwrap();
    let target = AutomationTarget::Macro { index: 0 };
    assert_eq!(clip.automation[0].target, target);
    assert!(track.automation.lane(&target).is_some());
    assert!(
        h.get_all_by_role_and_label(Role::Group, &Lang::De.a11y_automation_clip_lane(label))
            .next()
            .is_some()
    );
}

#[test]
fn named_keys_and_silent_switches_from_a_bridged_instrument() {
    let mut results = SnapshotResults::new();
    for (lang, key, note, switch, ordinary, suffix) in [
        (
            Lang::De,
            "Taste D♯0, Pizzicato",
            "Note Abgedämpft · D0, 1.1.000",
            "Taste D0, Abgedämpft",
            "Taste G0, Bell",
            "",
        ),
        (
            Lang::En,
            "Key D♯0, Pizzicato",
            "Note Palm mute · D0, 1.1.000",
            "Key D0, Palm mute",
            "Key G0, Bell",
            "-en",
        ),
    ] {
        let dir = crate::common::scratch("named-keys");
        let Some((mut app, device)) = super::part_presets::parts_app(&dir, lang, None, "Keys")
        else {
            eprintln!("skipping: build kp-test-parts with scripts/build-test-plugins.sh");
            return;
        };
        assert_eq!(app.engine().host().note_names(device).len(), 3);
        let track = app.project().tracks[0].id;
        let notes = [14, 19, 15, 19]
            .into_iter()
            .enumerate()
            .map(|(i, pitch)| NewNote {
                start: Tick(i as i64 * BAR / 2),
                length: Tick(BAR / 2),
                pitch,
                velocity: 90,
            })
            .collect();
        app.dispatch(Action::Edit(EditAction::AddClip {
            track,
            clip: NewClip {
                start: Tick::ZERO,
                length: Tick(2 * BAR),
                name: "Articulations".into(),
                content: NewClipContent::Midi {
                    notes,
                    take_name: String::new(),
                },
            },
        }));
        app.ui_mut().piano_roll.key_height = 18.0;
        app.ui_mut().piano_roll.px_per_bar = 320.0;
        app.ui_mut().piano_roll.velocity_lane = false;
        let mut h = harness(app);
        h.run_steps(6);
        h.get_by_role_and_label(Role::Button, key);
        let silent = h.get_by_role_and_label(Role::Button, switch);
        assert_eq!(
            silent.accesskit_node().description().as_deref(),
            Some(lang.piano_roll_key_switch())
        );
        let sounding = h.get_by_role_and_label(Role::Button, ordinary);
        assert!(sounding.accesskit_node().description().is_none());
        h.get_by_role_and_label(Role::GridCell, note);
        h.get_by_role_and_label(Role::GridCell, "Note Pizzicato · D♯0, 2.1.000");
        results.add(dock_snapshot(
            &mut h,
            &format!("piano-roll-named-keys-1x{suffix}"),
        ));
    }
    results.unwrap();
}

fn controller_lanes(app: &App, clip: ClipId) -> &[komponist_model::ControllerLane] {
    let (_, clip) = app.project().find_clip(clip).unwrap();
    let ClipContent::Midi(midi) = &clip.content else {
        panic!("MIDI clip");
    };
    &midi.active().controllers
}

#[test]
fn controller_curve_is_drawn_moved_and_undone() {
    use komponist_model::{ControllerKind, ControllerLane};

    let (mut app, clip) = lead_a();
    app.dispatch(Action::Edit(EditAction::SetControllerLanes {
        clip,
        lanes: vec![ControllerLane {
            kind: ControllerKind::Cc(2),
            high_resolution: false,
            linear: false,
            initial: None,
            points: vec![(Tick(0), 1024)],
        }],
    }));
    let lang = app.lang();
    let mut h = harness(app);
    let at = dock_node(&h, Role::Button, lang.piano_roll_velocity())
        .rect()
        .center();
    click_with(&mut h, at, Modifiers::NONE);
    let cc = lang.piano_roll_cc(2);
    let item = h
        .get_by_role_and_label(Role::MenuItemCheckBox, &cc)
        .rect()
        .center();
    click_with(&mut h, item, Modifiers::NONE);
    assert_eq!(
        h.state().ui().piano_roll.controller_lane,
        Some(ControllerKind::Cc(2))
    );

    let at = dock_node(&h, Role::Button, &cc).rect().center();
    click_with(&mut h, at, Modifiers::NONE);
    let line = h
        .get_by_role_and_label(Role::MenuItemCheckBox, lang.piano_roll_controller_line())
        .rect()
        .center();
    click_with(&mut h, line, Modifiers::NONE);
    let g = geometry(&h, clip);
    let y = g.lane.unwrap().center().y;
    let a = pos2(g.x_of_local(Tick(1450)), y + 8.0);
    let b = pos2(g.x_of_local(Tick(2890)), y - 10.0);
    drag_with(&mut h, a, b, Modifiers::NONE);
    let points = controller_lanes(h.state(), clip)[0].points.clone();
    assert!(points.len() > 2);
    assert_eq!(points[0], (Tick::ZERO, 1024));
    assert_eq!(points.last().unwrap().0, Tick(2880));

    click_with(&mut h, at, Modifiers::NONE);
    let pointer = h
        .get_by_role_and_label(Role::MenuItemCheckBox, lang.piano_roll_controller_select())
        .rect()
        .center();
    click_with(&mut h, pointer, Modifiers::NONE);
    let (tick, value) = *points.last().unwrap();
    let (_, model) = h.state().project().find_clip(clip).unwrap();
    let label = lang.piano_roll_controller_point(
        &cc,
        komponist_model::format::fmt_bar_pos(model.start + tick, h.state().project().meter),
        value,
    );
    let point = h
        .get_by_role_and_label(Role::ListItem, &label)
        .rect()
        .center();
    drag_with(
        &mut h,
        point,
        point + vec2(g.axis.width(Tick(480)) + 1.0, 0.0),
        Modifiers::NONE,
    );
    assert_eq!(
        controller_lanes(h.state(), clip)[0]
            .points
            .last()
            .unwrap()
            .0,
        Tick(3360)
    );
    undo(&mut h);
    assert_eq!(controller_lanes(h.state(), clip)[0].points, points);
    undo(&mut h);
    assert_eq!(
        controller_lanes(h.state(), clip)[0].points,
        [(Tick(0), 1024)]
    );

    click_with(&mut h, at, Modifiers::NONE);
    let pencil = h
        .get_by_role_and_label(Role::MenuItemCheckBox, lang.piano_roll_controller_pencil())
        .rect()
        .center();
    click_with(&mut h, pencil, Modifiers::NONE);
    drag_with(&mut h, a, b, Modifiers::NONE);
    let freehand = &controller_lanes(h.state(), clip)[0].points;
    assert!(freehand.len() > 2);
    assert_eq!(freehand[0], (Tick::ZERO, 1024));
    assert_eq!(freehand.last().unwrap().0, Tick(2880));
    undo(&mut h);
    assert_eq!(
        controller_lanes(h.state(), clip)[0].points,
        [(Tick(0), 1024)]
    );

    click_with(&mut h, at, Modifiers::NONE);
    let carry = h
        .get_by_role_and_label(Role::MenuItemCheckBox, lang.piano_roll_move_with_notes())
        .rect()
        .center();
    click_with(&mut h, carry, Modifiers::NONE);
    let note = notes_of(h.state(), clip)
        .into_iter()
        .find(|note| note.start == Tick::ZERO)
        .unwrap();
    let from = note_center(&g, &note);
    let to = from + vec2(g.axis.width(Tick(480)) + 1.0, 0.0);
    drag_with(&mut h, from, to, Modifiers::NONE);
    assert_eq!(
        controller_lanes(h.state(), clip)[0].points,
        [(Tick(480), 1024)]
    );
    undo(&mut h);
    assert_eq!(
        controller_lanes(h.state(), clip)[0].points,
        [(Tick(0), 1024)]
    );
}

#[test]
fn snapshot_of_controller_lane_in_german_and_english() {
    use komponist_model::{ControllerKind, ControllerLane};
    let mut results = SnapshotResults::new();
    for (lang, name) in [
        (Lang::De, "piano-roll-controller-1x"),
        (Lang::En, "piano-roll-controller-en-1x"),
    ] {
        let (app, clip) = reference_lead_a();
        let mut app = app.with_lang(lang);
        let kind = ControllerKind::PitchBend;
        app.dispatch(Action::Edit(EditAction::SetControllerLanes {
            clip,
            lanes: vec![ControllerLane {
                kind,
                high_resolution: false,
                linear: true,
                initial: None,
                points: vec![
                    (Tick(0), 8192),
                    (Tick(1920), 12000),
                    (Tick(3840), 5500),
                    (Tick(5760), 8192),
                ],
            }],
        }));
        app.ui_mut().piano_roll.controller_lane = Some(kind);
        let mut h = harness(app);
        h.get_by_role_and_label(Role::Button, lang.piano_roll_pitch_bend());
        results.add(dock_snapshot(&mut h, name));
    }
    results.unwrap();
}
