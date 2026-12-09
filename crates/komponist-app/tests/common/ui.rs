//! The app in a kittest harness and real pointer input for it (#231): one copy of the harness
//! setup and of the click and drag gestures for every module of the `it` binary.
//!
//! Every gesture starts with [`settle`] (half a second without input), so two gestures in a row
//! are never one double-click and a press never lands in a drag that egui still tracks, and ends
//! with a few frames for the app to apply what the gesture did. Modifiers are sent as
//! `ModifiersChanged` before the press and cleared after the release, as a window would.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use egui::{Event, Key, Modifiers, PointerButton, Pos2, vec2};
use egui_kittest::{Harness, SnapshotOptions};
use komponist_app::App;
use komponist_testkit::{PATIENCE, wait_until};

/// The window of the app tests: a 1080p screen.
pub const W: f32 = 1920.0;
pub const H: f32 = 1080.0;

/// The frames of half a second at 60 Hz: longer than egui's double-click window, so the next
/// press is a new click.
pub const SETTLE_FRAMES: usize = 30;

/// The frames a drag takes from its press to its release.
pub const DRAG_FRAMES: usize = 8;

/// `crates/komponist-app/tests/snapshots`.
pub fn snapshot_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/snapshots")
}

/// `app` in a [`W`] × [`H`] harness at `pixels_per_point`, with 60 Hz frames (so two clicks fit
/// egui's double-click window) and snapshots in [`snapshot_dir`]; no frame run yet.
pub fn harness_at(app: App, pixels_per_point: f32) -> Harness<'static, App> {
    harness_size(app, vec2(W, H), pixels_per_point)
}

/// A harness at a specified logical window size.
pub fn harness_size(app: App, size: egui::Vec2, pixels_per_point: f32) -> Harness<'static, App> {
    komponist_ui::snapshot::builder::<App>(pixels_per_point)
        .with_size(size)
        .with_options(SnapshotOptions::new().output_path(snapshot_dir()))
        .with_max_steps(64)
        .with_step_dt(1.0 / 60.0)
        .build_ui_state(|ui, app: &mut App| app.show(ui), app)
}

/// [`harness_at`] 1× after the first three frames (layout, AccessKit tree, deferred requests).
pub fn harness(app: App) -> Harness<'static, App> {
    let mut h = harness_at(app, 1.0);
    h.run_steps(3);
    h
}

/// The blank arrangement area that accepts drops to create a track.
pub fn arrangement_drop_area(h: &Harness<'_, App>) -> egui::Rect {
    let app = h.state();
    let screen = egui::Rect::from_min_size(Pos2::ZERO, vec2(W, H));
    let panel = komponist_app::layout::compute(screen, &app.ui().layout)
        .arrangement
        .expect("visible arrangement");
    let area = komponist_app::views::arrangement::geometry::Geometry::new(
        panel,
        app.project(),
        &app.ui().arrangement,
    )
    .new_track();
    assert!(area.is_positive(), "no free space for a drop");
    area
}

/// Runs frames (one every 5 ms) until `done` holds for the app; panics naming `what` after the
/// (scaled) [`PATIENCE`]. For what the app gets from other threads: the engine, bridges, workers.
#[track_caller]
pub fn run_until(h: &mut Harness<'_, App>, what: &str, done: impl FnMut(&App) -> bool) {
    run_until_within(h, what, PATIENCE, done);
}

/// [`run_until`] with a `patience` of its own, for what takes long in a debug build (an export).
#[track_caller]
pub fn run_until_within(
    h: &mut Harness<'_, App>,
    what: &str,
    patience: Duration,
    mut done: impl FnMut(&App) -> bool,
) {
    wait_until(what, patience, Duration::from_millis(5), || {
        done(h.state()) || {
            h.step();
            false
        }
    });
}

/// [`run_until`] for a condition on the harness itself, such as a node that a worker's answer
/// makes appear.
#[track_caller]
pub fn run_until_ui(
    h: &mut Harness<'_, App>,
    what: &str,
    mut done: impl FnMut(&Harness<'_, App>) -> bool,
) {
    wait_until(what, PATIENCE, Duration::from_millis(5), || {
        done(h) || {
            h.step();
            false
        }
    });
}

/// Runs frames (one every 5 ms) for `time` of wall-clock time, for the engine to play meanwhile.
pub fn run_for(h: &mut Harness<'_, App>, time: Duration) {
    let end = Instant::now() + time;
    while Instant::now() < end {
        std::thread::sleep(Duration::from_millis(5));
        h.step();
    }
}

/// Half a second without input ([`SETTLE_FRAMES`]).
pub fn settle(h: &mut Harness<'_, App>) {
    h.run_steps(SETTLE_FRAMES);
}

/// Queues a press or release of `button` at `pos`; no frame runs.
pub fn button(
    h: &Harness<'_, App>,
    pos: Pos2,
    button: PointerButton,
    pressed: bool,
    modifiers: Modifiers,
) {
    h.event(Event::PointerButton {
        pos,
        button,
        pressed,
        modifiers,
    });
}

/// Moves the pointer to `pos` and runs a frame, so the app sees it hover there before a press.
fn hover(h: &mut Harness<'_, App>, pos: Pos2, modifiers: Modifiers) {
    h.hover_at(pos);
    h.event(Event::ModifiersChanged(modifiers));
    h.step();
}

/// Ends a gesture: frames for the app to apply it, then the modifiers released.
fn finish(h: &mut Harness<'_, App>) {
    h.run_steps(2);
    h.event(Event::ModifiersChanged(Modifiers::NONE));
    h.run_steps(1);
}

/// `count` clicks of `button` at `pos` with `modifiers` held, one frame apart (two make a
/// double-click).
pub fn clicks(
    h: &mut Harness<'_, App>,
    pos: Pos2,
    which: PointerButton,
    modifiers: Modifiers,
    count: usize,
) {
    settle(h);
    hover(h, pos, modifiers);
    for i in 0..count {
        if i > 0 {
            h.step();
        }
        button(h, pos, which, true, modifiers);
        button(h, pos, which, false, modifiers);
    }
    finish(h);
}

/// A primary click at `pos` with `modifiers` held.
pub fn click_with(h: &mut Harness<'_, App>, pos: Pos2, modifiers: Modifiers) {
    clicks(h, pos, PointerButton::Primary, modifiers, 1);
}

/// A primary click at `pos`.
pub fn click_at(h: &mut Harness<'_, App>, pos: Pos2) {
    click_with(h, pos, Modifiers::NONE);
}

/// A secondary (context menu) click at `pos`.
pub fn right_click(h: &mut Harness<'_, App>, pos: Pos2) {
    clicks(h, pos, PointerButton::Secondary, Modifiers::NONE, 1);
}

/// A primary double-click at `pos` with `modifiers` held.
pub fn double_click_with(h: &mut Harness<'_, App>, pos: Pos2, modifiers: Modifiers) {
    clicks(h, pos, PointerButton::Primary, modifiers, 2);
}

/// A primary double-click at `pos`.
pub fn double_click(h: &mut Harness<'_, App>, pos: Pos2) {
    double_click_with(h, pos, Modifiers::NONE);
}

/// Presses the primary button at `from` with `press` held, switches to `held` and moves to `to`
/// in [`DRAG_FRAMES`] frames; the button stays down (finish with [`release`]).
pub fn press_and_move_with(
    h: &mut Harness<'_, App>,
    from: Pos2,
    to: Pos2,
    press: Modifiers,
    held: Modifiers,
) {
    settle(h);
    hover(h, from, press);
    button(h, from, PointerButton::Primary, true, press);
    h.step();
    h.event(Event::ModifiersChanged(held));
    for i in 1..=DRAG_FRAMES {
        h.hover_at(from + (to - from) * (i as f32 / DRAG_FRAMES as f32));
        h.step();
    }
}

/// [`press_and_move_with`] with the same `modifiers` held throughout.
pub fn press_and_move(h: &mut Harness<'_, App>, from: Pos2, to: Pos2, modifiers: Modifiers) {
    press_and_move_with(h, from, to, modifiers, modifiers);
}

/// Releases the primary button at `at` (with `modifiers` still held) and ends the gesture.
pub fn release(h: &mut Harness<'_, App>, at: Pos2, modifiers: Modifiers) {
    button(h, at, PointerButton::Primary, false, modifiers);
    finish(h);
}

/// A primary drag from `from` to `to` with `modifiers` held.
pub fn drag_with(h: &mut Harness<'_, App>, from: Pos2, to: Pos2, modifiers: Modifiers) {
    press_and_move(h, from, to, modifiers);
    release(h, to, modifiers);
}

/// A primary drag from `from` to `to`.
pub fn drag(h: &mut Harness<'_, App>, from: Pos2, to: Pos2) {
    drag_with(h, from, to, Modifiers::NONE);
}

/// Presses `key` with `modifiers` held and runs two frames for the app to apply it.
pub fn key_with(h: &mut Harness<'_, App>, modifiers: Modifiers, key: Key) {
    h.key_press_modifiers(modifiers, key);
    h.run_steps(2);
}

/// Presses `key` and runs two frames for the app to apply it.
pub fn key(h: &mut Harness<'_, App>, key: Key) {
    key_with(h, Modifiers::NONE, key);
}
