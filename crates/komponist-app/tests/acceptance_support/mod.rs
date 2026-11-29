//! Shared by the `acceptance_*` tests (WP-60): a headless 1920 × 1080 app driven only through
//! AccessKit names and real pointer and key events.

#![allow(dead_code)]

use egui::accesskit::Role;
use egui::{Modifiers, Rect};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use komponist_app::App;
use std::path::{Path, PathBuf};

pub use crate::common::ui::{H, W, click_at, double_click, drag, harness};

/// A fresh scratch folder for one test, under the cargo target's tmp.
pub fn scratch(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("acceptance-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

pub fn key(h: &mut Harness<'_, App>, key: egui::Key) {
    h.key_press(key);
    h.run_steps(2);
}

pub fn ctrl(h: &mut Harness<'_, App>, key: egui::Key) {
    h.key_press_modifiers(Modifiers::COMMAND, key);
    h.run_steps(2);
}

pub fn ctrl_shift(h: &mut Harness<'_, App>, key: egui::Key) {
    h.key_press_modifiers(Modifiers::COMMAND | Modifiers::SHIFT, key);
    h.run_steps(2);
}

/// Rect of the first node with `role` whose label starts with `prefix`.
pub fn rect_of(h: &Harness<'_, App>, role: Role, prefix: &str) -> Rect {
    h.get_all_by_role(role)
        .find(|n| {
            n.accesskit_node()
                .label()
                .is_some_and(|l| l.starts_with(prefix))
        })
        .unwrap_or_else(|| panic!("no {role:?} named {prefix}…"))
        .rect()
}

/// Clicks the node `role` + exact `label`.
pub fn click(h: &mut Harness<'_, App>, role: Role, label: &str) {
    let rect = h.get_by_role_and_label(role, label).rect();
    click_at(h, rect.center());
}
