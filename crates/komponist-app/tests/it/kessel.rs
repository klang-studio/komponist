//! Kessel (#580) in the app: the catalog entry, the kit's default step rows from its pad bank,
//! the card's short labels per model, and snapshots of its seven pages.

use egui::Pos2;
use egui::accesskit::Role;
use egui_kittest::kittest::{NodeT as _, Queryable as _};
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
    assert_eq!(
        entry.kind,
        komponist_bridge_protocol::PluginKind::Instrument
    );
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
            if name == "kick" {
                click_option(&mut h, lang.choice_kessel_model_fm());
                h.hover_at(Pos2::new(900.0, 300.0));
                h.run_steps(30);
                mask_cpu(&mut h, lang);
                h.snapshot(format!("kessel-kick-fm{suffix}"));
                results.extend_harness(&mut h);
            }
        }
    }
    results.unwrap();
}

/// Click the option `option` of a segment or selector on the card („Modell: Analog“).
fn click_option(h: &mut Harness<'_, App>, option: &str) {
    let suffix = format!(": {option}");
    let at = h
        .get_all_by_role(Role::RadioButton)
        .find(|node| {
            node.accesskit_node()
                .label()
                .is_some_and(|label| label.ends_with(&suffix))
        })
        .unwrap_or_else(|| panic!("option {option}"))
        .rect()
        .center();
    click_at(h, at);
    h.run_steps(3);
}

/// The names of the knobs on the card, as drawn: elided where they do not fit a cell.
fn knob_names(h: &Harness<'_, App>) -> Vec<(String, String)> {
    use komponist_ui::widgets::device::{LABEL, cell_width, elided_galley};
    use komponist_ui::widgets::metrics::device::KNOB_CELL_NAME_INSET;

    let painter = h.ctx.layer_painter(egui::LayerId::debug());
    let room = cell_width(1) - 2.0 * KNOB_CELL_NAME_INSET;
    // The knobs of the card in the dock, without the large volume knob (wider than the others),
    // whose name has more room.
    let knobs: Vec<_> = h
        .get_all_by_role(Role::Slider)
        .filter(|node| node.rect().min.y > 640.0)
        .map(|node| {
            let label = node
                .accesskit_node()
                .label()
                .unwrap_or_default()
                .to_string();
            (label, node.rect().width())
        })
        .collect();
    let regular = knobs.iter().map(|(_, w)| *w).fold(f32::INFINITY, f32::min);
    let card = knobs
        .into_iter()
        .filter(|(_, width)| *width <= regular + 1.0)
        .map(|(label, _)| label)
        .collect::<Vec<_>>();
    card.into_iter()
        .map(|name| {
            let drawn = elided_galley(&painter, &name, &LABEL, None, room)
                .text()
                .to_owned();
            (name, drawn)
        })
        .collect()
}

/// Every knob of every page names its parameter in full, under every available model and for each
/// tom, in German and English: the card shows short labels per model (#580).
#[test]
fn every_knob_name_fits_its_cell() {
    let mut cut = Vec::new();
    for lang in [Lang::De, Lang::En] {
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
        let models = [
            lang.choice_kessel_model_acoustic(),
            lang.choice_kessel_model_analog(),
            lang.choice_kessel_model_fm(),
        ];
        for tab in tabs {
            click_tab(&mut h, tab);
            let model_count = match tab {
                "Kit" => 0,
                "Kick" | "Bassdrum" => 3,
                _ => 2,
            };
            for model in &models[..model_count] {
                click_option(&mut h, model);
                let toms: &[&str] = if tab == "Toms" {
                    &["Tom 1", "Tom 2", "Tom 3"]
                } else {
                    &[""]
                };
                for tom in toms {
                    if !tom.is_empty() {
                        click_option(&mut h, tom);
                    }
                    for (name, drawn) in knob_names(&h) {
                        if name != drawn {
                            cut.push(format!("{lang:?} {tab} {model} {tom}: {name} → {drawn}"));
                        }
                    }
                }
            }
            if tab == "Kit" {
                for (name, drawn) in knob_names(&h) {
                    if name != drawn {
                        cut.push(format!("{lang:?} Kit: {name} → {drawn}"));
                    }
                }
            }
        }
    }
    assert!(cut.is_empty(), "elided:\n{}", cut.join("\n"));
}

/// A model-dependent knob shows the short name of the parameter it edits under each model
/// („Größe“, then „Klick“), and describes itself with the full name.
#[test]
fn the_card_label_follows_the_model() {
    let Some((app, _)) = app_with_kessel() else {
        return;
    };
    let mut h = harness(app.with_lang(Lang::De));
    click_tab(&mut h, "Bassdrum");
    let description = |h: &Harness<'_, App>, name: &str| {
        h.get_by_role_and_label(Role::Slider, name)
            .accesskit_node()
            .description()
            .map(|d| d.to_string())
    };
    assert_eq!(description(&h, "Größe").as_deref(), Some("Bassdrum Größe"));
    click_option(&mut h, "Analog");
    assert_eq!(description(&h, "Klick").as_deref(), Some("Bassdrum Klick"));
    assert!(h.query_by_role_and_label(Role::Slider, "Größe").is_none());
}

/// The card header keeps the device name whole next to the seven pad tabs, in both languages.
#[test]
fn the_header_shows_the_whole_name_next_to_the_tabs() {
    use komponist_tokens::typography;
    use komponist_ui::widgets::{font_at, metrics::SEMIBOLD};

    for lang in [Lang::De, Lang::En] {
        let Some((app, _)) = app_with_kessel() else {
            return;
        };
        let h = harness(app.with_lang(lang));
        let tabs = h
            .get_by_role_and_label(Role::RadioGroup, lang.devices_pages())
            .rect();
        let name = h
            .get_all_by_role(Role::Label)
            .find(|node| {
                let r = node.rect();
                r.center().y > tabs.top() && r.center().y < tabs.bottom() && r.right() < tabs.left()
            })
            .expect("the device name left of the tabs")
            .rect();
        let full = h.ctx.fonts_mut(|fonts| {
            fonts
                .layout_no_wrap(
                    "Kessel".into(),
                    font_at(&typography::UI, SEMIBOLD),
                    egui::Color32::PLACEHOLDER,
                )
                .size()
                .x
        });
        assert!(
            name.width() >= full.floor(),
            "{lang:?}: {} < {full}",
            name.width()
        );
    }
}
