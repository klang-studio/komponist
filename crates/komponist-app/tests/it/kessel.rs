//! Kessel (#580) in the app: the catalog entry, the kit's default step rows from its pad bank,
//! and snapshots of its seven pages.

use egui::Pos2;
use egui::accesskit::Role;
use egui_kittest::kittest::Queryable as _;
use egui_kittest::{Harness, SnapshotResults};
use komponist_app::actions::{DropTarget, SelectMode, SelectionChange};
use komponist_app::ui_state::DockTab;
use komponist_app::{Action, App, PluginAction, UiAction};
use komponist_i18n::Lang;
use komponist_model::{DeviceId, Project};

use crate::common::ui::{click_at, harness};
use crate::common::{shipped_plugin, wait_for_layout};

const PLUGIN: &str = "org.klang-studio.komponist.kessel";

fn app_with_kessel() -> Option<(App, DeviceId)> {
    let mut app = App::headless(Project::new("Kessel"));
    let Some(plugin) = shipped_plugin(app.engine().host(), PLUGIN) else {
        assert!(
            std::env::var_os("KOMPONIST_REQUIRE_FIXTURES").is_none(),
            "build {PLUGIN} with scripts/build-test-plugins.sh"
        );
        eprintln!("skipped: {PLUGIN} is not staged (scripts/build-test-plugins.sh)");
        return None;
    };
    app.dispatch(Action::Plugin(PluginAction::Add {
        plugin,
        target: DropTarget::NewTrack { index: None },
    }));
    let track = app.project().tracks[0].id;
    let device = app.project().tracks[0].channel.devices[0].id;
    app.dispatch(Action::Ui(UiAction::Select(SelectionChange::Tracks {
        tracks: vec![track],
        mode: SelectMode::Replace,
    })));
    app.dispatch(Action::Ui(UiAction::SetDockTab(DockTab::Devices)));
    wait_for_layout(&mut app, device);
    Some((app, device))
}

#[test]
fn kessel_is_an_instrument_and_a_new_step_clip_gets_the_kit() {
    let Some((app, _)) = app_with_kessel() else {
        return;
    };
    let entry = app
        .engine()
        .host()
        .catalog()
        .entries()
        .iter()
        .find(|e| e.plugin.id == PLUGIN)
        .expect("in the catalog")
        .clone();
    assert_eq!(entry.kind, komponist_ipc::PluginKind::Instrument);
    assert_eq!(entry.plugin.name, "Kessel");
    let track = &app.project().tracks[0];
    for lang in [Lang::De, Lang::En] {
        let rows = komponist_app::step_rows::new_clip_rows(lang, track, app.engine().host())
            .expect("the pad bank gives step rows");
        let notes: Vec<u8> = rows.iter().map(|r| r.note).collect();
        // Kick, snare, rimshot, closed and open hat, toms 1–3, ride, crash (concept §3).
        assert_eq!(notes, [36, 38, 40, 42, 46, 48, 45, 43, 51, 49], "{lang:?}");
        let mut names: Vec<&str> = rows.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names[0], if lang == Lang::De { "Bassdrum" } else { "Kick" });
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), rows.len(), "{lang:?}: row names repeat");
    }
}

/// Pad tabs are local navigation in the card header (#577): click the one named `name`.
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

fn mask_cpu(h: &mut Harness<'_, App>, lang: Lang) {
    let cpu = h
        .get_by_role_and_label(Role::Status, lang.transport_cpu())
        .rect();
    h.mask(cpu.expand(2.0));
}

#[test]
fn snapshot_of_the_seven_pages() {
    let mut results = SnapshotResults::new();
    for (lang, suffix) in [(Lang::De, ""), (Lang::En, "-en")] {
        let Some((app, _)) = app_with_kessel() else {
            return;
        };
        let mut h = harness(app.with_lang(lang));
        let tabs = match lang {
            Lang::En => ["Kit", "Kick", "Snare", "Hi-hat", "Toms", "Ride", "Crash"],
            _ => [
                "Kit", "Bassdrum", "Snare", "Hi-Hat", "Toms", "Ride", "Crash",
            ],
        };
        for (tab, name) in tabs
            .into_iter()
            .zip(["kit", "kick", "snare", "hats", "toms", "ride", "crash"])
        {
            click_tab(&mut h, tab);
            h.hover_at(Pos2::new(900.0, 300.0));
            h.run_steps(30);
            mask_cpu(&mut h, lang);
            h.snapshot(format!("kessel-{name}{suffix}"));
            results.extend_harness(&mut h);
        }
    }
    results.unwrap();
}
