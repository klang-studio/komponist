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
use crate::snapshot_region::device_snapshot;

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
        assert_eq!(&names[5..8], ["Tom 1", "Tom 2", "Tom 3"]);
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), rows.len(), "{lang:?}: row names repeat");
    }
}

#[test]
fn the_step_editor_names_the_primary_note_separately_from_its_pad_tab() {
    use komponist_app::EditAction;
    use komponist_model::edits::{NewClip, NewClipContent, StepRowSpec};
    use komponist_model::{Meter, Tick};

    for lang in [Lang::De, Lang::En] {
        let Some((app, _)) = app_with_kessel() else {
            return;
        };
        let mut app = app.with_lang(lang);
        let track = app.project().tracks[0].id;
        app.dispatch(Action::Edit(EditAction::AddClip {
            track,
            clip: NewClip {
                start: Tick::ZERO,
                length: Tick(Meter::FOUR_FOUR.ticks_per_bar()),
                name: "Beat".into(),
                content: NewClipContent::Step {
                    rows: vec![StepRowSpec {
                        name: "Toms".into(),
                        note: 48,
                    }],
                },
            },
        }));
        let clip = app.project().track(track).unwrap().clips[0].id;
        app.dispatch(Action::Ui(UiAction::SetDockTab(DockTab::Devices)));
        let mut h = harness(app);
        h.get_by_role_and_label(Role::RadioButton, "Toms");
        h.state_mut().dispatch(Action::Ui(UiAction::OpenClip(clip)));
        h.state_mut()
            .dispatch(Action::Ui(UiAction::SetDockTab(DockTab::Editor)));
        h.run_steps(3);
        h.get_by_role_and_label(Role::Button, &lang.step_seq_row("Tom 1"));
        h.check_accessibility();
    }
}

fn part_menu(h: &Harness<'_, App>, lang: Lang, page: &str) -> egui::Rect {
    let name = lang.devices_part_menu(page);
    h.get_all_by_role(Role::Button)
        .find(|node| {
            node.accesskit_node()
                .label()
                .is_some_and(|label| label.starts_with(&name))
        })
        .expect("the part menu")
        .rect()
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

#[test]
fn snapshot_of_the_seven_pages() {
    let mut results = SnapshotResults::new();
    for (lang, suffix) in [(Lang::De, ""), (Lang::En, "-en")] {
        let Some((app, _)) = app_with_kessel() else {
            return;
        };
        let app = crate::snapshot_region::with_open_macros(app);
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
            results.add(device_snapshot(&mut h, &format!("kessel-{name}{suffix}")));
            if name == "kit" {
                let menu = part_menu(&h, lang, tab);
                click_at(&mut h, menu.center());
                h.hover_at(Pos2::new(900.0, 300.0));
                h.run_steps(8);
                results.add(device_snapshot(
                    &mut h,
                    &format!("kessel-part-menu{suffix}"),
                ));
                h.key_press(egui::Key::Escape);
                h.run_steps(3);
            }
            if name == "snare" {
                click_option(&mut h, lang.label_kessel_clap());
                click_detail(&mut h, lang.label_kessel_clap());
                h.hover_at(Pos2::new(900.0, 300.0));
                h.run_steps(8);
                results.add(device_snapshot(&mut h, &format!("kessel-clap{suffix}")));
                click_option(&mut h, lang.kessel_canvas_hit());
                click_detail(&mut h, lang.label_kessel_card_stick());
            }
            if name != "kit" {
                for (model, tag) in [
                    (lang.choice_kessel_model_analog(), "analog"),
                    (lang.choice_kessel_model_fm(), "fm"),
                ] {
                    click_option(&mut h, model);
                    if name == "snare" && tag == "fm" {
                        click_detail(&mut h, lang.kessel_canvas_modulator());
                    }

                    h.hover_at(Pos2::new(900.0, 300.0));
                    h.run_steps(30);
                    results.add(device_snapshot(
                        &mut h,
                        &format!("kessel-{name}-{tag}{suffix}"),
                    ));
                    if name == "snare" {
                        click_option(&mut h, lang.label_kessel_clap());
                        click_detail(&mut h, lang.label_kessel_clap());
                        h.hover_at(Pos2::new(900.0, 300.0));
                        h.run_steps(8);
                        results.add(device_snapshot(
                            &mut h,
                            &format!("kessel-clap-{tag}{suffix}"),
                        ));
                        click_option(&mut h, lang.kessel_canvas_hit());
                    }
                }
            }
        }
    }
    results.unwrap();
}

/// Select the contextual controls beside the canvas.
fn click_detail(h: &mut Harness<'_, App>, name: &str) {
    let point = h.get_by_role_and_label(Role::Tab, name).rect().center();
    click_at(h, point);
    h.run_steps(3);
}

/// Click the option `option` of a segment or selector on the card („Modell: Analog“).
fn click_option(h: &mut Harness<'_, App>, option: &str) {
    let suffix = format!(": {option}");
    let at = h
        .get_all_by_role(Role::RadioButton)
        .find(|node| {
            node.accesskit_node()
                .label()
                .is_some_and(|label| label == option || label.ends_with(&suffix))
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
        .filter(|node| node.rect().min.y > 640.0 && node.accesskit_node().description().is_some())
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
            for model in models.iter().filter(|_| tab != "Kit") {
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

/// Kit targets select the pad's page, and the part menu stays in the visible drawing.
#[test]
fn the_kit_opens_a_part_and_the_canvas_auditions_it() {
    let Some((app, device)) = app_with_kessel() else {
        return;
    };
    let lang = Lang::En;
    let mut h = harness(app.with_lang(lang));
    let kick = h
        .get_by_role_and_label(Role::Button, lang.page_kessel_kick())
        .rect()
        .center();
    click_at(&mut h, kick);
    h.run_steps(8);
    let at = h
        .get_by_role_and_label(Role::Button, lang.kessel_canvas_strike())
        .rect()
        .center();
    click_at(&mut h, at);
    h.run_steps(3);
    assert!(h.state().dispatched().any(|action| matches!(action, Action::Plugin(PluginAction::AuditionNote { device: id, key:36 }) if *id == device)));
    crate::common::step_until(
        h.state_mut(),
        "Kessel's kick reaches the canvas tap",
        |app| {
            let Some(tap) = app.engine().host().signal_tap(device, "drum-activity") else {
                return false;
            };
            let mut frame = [0.0; komponist_plugin_contract::signal_taps::LIVE_VALUES_FRAME];
            tap.samples().read_latest(&mut frame).is_some() && frame[2] == 36.0 && frame[5] > 0.0
        },
    );
    let menu = part_menu(&h, lang, lang.page_kessel_kick());
    let drawing = h
        .get_by_role_and_label(Role::Group, lang.page_kessel_kick())
        .rect();
    assert!(drawing.contains_rect(menu));
    click_at(&mut h, menu.center());
    h.run_steps(3);
    h.get_by_role_and_label(Role::MenuItem, lang.devices_part_save());
    let preset = h
        .get_all_by_role(Role::MenuItemCheckBox)
        .chain(h.get_all_by_role(Role::MenuItem))
        .find(|entry| entry.accesskit_node().label().as_deref() == Some("Digital"))
        .expect("the Digital part")
        .rect()
        .center();
    click_at(&mut h, preset);
    crate::common::step_until(h.state_mut(), "the Digital kick part", |app| {
        let host = app.engine().host();
        let ids = host.native_layout(device).unwrap().author_ids().unwrap();
        host.param_value(device, ids["kick_model"])
            .is_some_and(|v| v.value == 2.0)
            && host
                .param_value(device, ids["snare_model"])
                .is_some_and(|v| v.value == 0.0)
    });
    h.run_steps(8);
    click_option(&mut h, lang.choice_kessel_model_analog());
    h.get_by_role_and_label(Role::RadioButton, lang.kessel_canvas_trigger());
}

/// Each tom in the overview opens its own controls on the shared tom page.
#[test]
fn the_kit_opens_the_selected_tom() {
    for lang in [Lang::De, Lang::En] {
        let Some((app, device)) = app_with_kessel() else {
            return;
        };
        let mut h = harness(app.with_lang(lang));
        for (name, key) in [("Tom 2", 45), ("Tom 3", 43), ("Tom 1", 48)] {
            click_tab(&mut h, "Kit");
            let target = h.get_by_role_and_label(Role::Button, name).rect().center();
            click_at(&mut h, target);
            h.run_steps(3);
            let label = format!("{}: {name}", lang.label_kessel_tom());
            assert_eq!(
                h.get_by_role_and_label(Role::RadioButton, &label)
                    .accesskit_node()
                    .is_selected(),
                Some(true)
            );
            assert!(h.query_by_role_and_label(Role::RadioButton, name).is_none());
            let strike = h
                .get_by_role_and_label(Role::Button, lang.kessel_canvas_strike())
                .rect()
                .center();
            click_at(&mut h, strike);
            assert!(h.state().dispatched().any(|action| matches!(
                action,
                Action::Plugin(PluginAction::AuditionNote { device: id, key: note })
                    if *id == device && *note == key
            )));
        }
    }
}

#[test]
fn tom_detail_buttons_select_the_matching_part_in_each_model() {
    for lang in [Lang::De, Lang::En] {
        let Some((app, _)) = app_with_kessel() else {
            return;
        };
        let mut h = harness(app.with_lang(lang));
        click_tab(&mut h, lang.page_kessel_toms());
        for (model, details) in [
            (
                lang.choice_kessel_model_analog(),
                [
                    lang.kessel_canvas_noise(),
                    lang.kessel_canvas_resonator(),
                    lang.kessel_canvas_pitch(),
                ],
            ),
            (
                lang.choice_kessel_model_fm(),
                [
                    lang.kessel_canvas_modulator(),
                    lang.kessel_canvas_carrier(),
                    lang.kessel_canvas_pitch(),
                ],
            ),
            (
                lang.choice_kessel_model_acoustic(),
                [
                    lang.label_kessel_card_stick(),
                    lang.kessel_canvas_head(),
                    lang.kessel_canvas_shell(),
                ],
            ),
        ] {
            click_option(&mut h, model);
            for detail in details {
                let label = format!("{}: {detail}", lang.kessel_canvas_detail());
                click_option(&mut h, &label);
                assert_eq!(
                    h.get_by_role_and_label(Role::RadioButton, detail)
                        .accesskit_node()
                        .toggled(),
                    Some(egui::accesskit::Toggled::True),
                    "{model}: {detail}"
                );
            }
        }
    }
}

#[test]
fn clap_spread_drags_clear_of_the_envelope() {
    use crate::common::{author_base, step_until, ui::drag};
    for lang in [Lang::De, Lang::En] {
        let Some((app, device)) = app_with_kessel() else {
            return;
        };
        let mut h = harness(app.with_lang(lang));
        click_tab(&mut h, lang.page_kessel_snare());
        click_option(&mut h, lang.label_kessel_clap());
        let spread =
            lang.param_kessel_qualified(lang.label_kessel_clap(), lang.param_kessel_spread());
        for model in [
            lang.choice_kessel_model_analog(),
            lang.choice_kessel_model_fm(),
        ] {
            click_option(&mut h, model);
            let envelope = lang.kessel_canvas_envelope();
            let block = h.get_by_role_and_label(Role::RadioButton, envelope).rect();
            let handle = h.get_by_role_and_label(Role::Slider, &spread).rect();
            assert!(!block.intersects(handle));
            let before = author_base(h.state(), device, "clap_analog_spread");
            drag(
                &mut h,
                handle.center(),
                handle.center() + egui::vec2(12.0, 0.0),
            );
            step_until(h.state_mut(), "Clap spread", |app| {
                author_base(app, device, "clap_analog_spread") > before
            });
            click_option(&mut h, envelope);
            assert_eq!(
                h.get_by_role_and_label(Role::Tab, lang.label_kessel_clap())
                    .accesskit_node()
                    .is_selected(),
                Some(true)
            );
        }
    }
}

#[test]
fn the_acoustic_knobs_publish_localized_step_names() {
    let Some((app, device)) = app_with_kessel() else {
        return;
    };
    let layout = app.engine().host().native_layout(device).unwrap();
    let ids = layout.author_ids().unwrap();
    for lang in [Lang::De, Lang::En] {
        for (param, expected) in [
            (
                "kick_beater",
                [
                    lang.choice_kessel_beater_felt(),
                    lang.choice_kessel_beater_wood(),
                    lang.choice_kessel_beater_plastic(),
                ],
            ),
            (
                "kick_reso_head",
                [
                    lang.choice_kessel_head_closed(),
                    lang.choice_kessel_head_ported(),
                    lang.choice_kessel_head_none(),
                ],
            ),
            (
                "snare_shell",
                [
                    lang.choice_kessel_shell_wood(),
                    lang.choice_kessel_shell_brass(),
                    lang.choice_kessel_shell_steel(),
                ],
            ),
        ] {
            let display = layout.parameter_display(ids[param]).unwrap();
            for (step, text) in expected.into_iter().enumerate() {
                let labels = &display.step_labels[&(step as u32)];
                assert_eq!(
                    layout.label(labels, lang.code()),
                    Some(text),
                    "{param} {step}"
                );
            }
        }
    }
}

#[test]
fn cymbal_details_and_handles_follow_the_acoustic_model() {
    use crate::common::{author_base, step_until, ui::drag};
    for lang in [Lang::De, Lang::En] {
        let Some((app, device)) = app_with_kessel() else {
            return;
        };
        let mut h = harness(app.with_lang(lang));
        for (page, detail, control, id) in [
            (
                lang.page_kessel_hats(),
                lang.param_kessel_opening(),
                lang.param_kessel_opening(),
                "hats_opening",
            ),
            (
                lang.page_kessel_ride(),
                lang.label_kessel_bell(),
                lang.param_kessel_decay(),
                "ride_decay",
            ),
            (
                lang.page_kessel_crash(),
                lang.param_kessel_brightness(),
                lang.param_kessel_decay(),
                "crash_decay",
            ),
        ] {
            click_tab(&mut h, page);
            // The ride also names its bell articulation in the top toolbar.
            let at = h
                .get_all_by_role_and_label(Role::RadioButton, detail)
                .map(|node| node.rect().center())
                .max_by(|a, b| a.y.total_cmp(&b.y))
                .unwrap();
            click_at(&mut h, at);
            h.run_steps(4);
            assert_eq!(
                h.get_by_role_and_label(Role::Tab, detail)
                    .accesskit_node()
                    .is_selected(),
                Some(true),
                "{page}"
            );
            let label = lang.param_kessel_qualified(page, control);
            let point = |h: &Harness<'_, App>| {
                h.get_by_role_and_label(Role::Slider, &label)
                    .rect()
                    .center()
            };
            let from = point(&h);
            let before = author_base(h.state(), device, id);
            let dx = if before > 0.5 { -14.0 } else { 14.0 };
            drag(&mut h, from, from + egui::vec2(dx, 0.0));
            step_until(h.state_mut(), id, |app| {
                (author_base(app, device, id) - before) * f64::from(dx) > 0.0
            });
            h.run_steps(6);
            assert!((point(&h).x - from.x - dx).abs() < 2.0, "{label}");
        }
    }
}

#[test]
fn acoustic_strike_points_follow_the_drum_heads() {
    use crate::common::{author_base, step_until, ui::drag};
    for lang in [Lang::De, Lang::En] {
        let Some((app, device)) = app_with_kessel() else {
            return;
        };
        let mut h = harness(app.with_lang(lang));
        for (page, part, param, delta) in [
            (
                lang.page_kessel_kick(),
                lang.page_kessel_kick(),
                "kick_strike",
                egui::vec2(0.0, -10.0),
            ),
            (
                lang.page_kessel_snare(),
                lang.page_kessel_snare(),
                "snare_strike",
                egui::vec2(-15.0, 0.0),
            ),
            (
                lang.page_kessel_toms(),
                "Tom 1",
                "tom1_strike",
                egui::vec2(-15.0, 0.0),
            ),
        ] {
            click_tab(&mut h, page);
            let name = lang.param_kessel_qualified(part, lang.param_kessel_strike());
            let point =
                |h: &Harness<'_, App>| h.get_by_role_and_label(Role::Slider, &name).rect().center();
            let from = point(&h);
            let before = author_base(h.state(), device, param);
            drag(&mut h, from, from + delta);
            step_until(h.state_mut(), param, |app| {
                author_base(app, device, param) > before
            });
            h.run_steps(6);
            assert!(point(&h).distance(from + delta) < 2.0, "{name}");
        }
    }
}

#[test]
fn the_decay_point_edits_the_sounding_model_without_selecting_the_block() {
    use crate::common::{author_base, step_until, ui::drag};

    for lang in [Lang::De, Lang::En] {
        let Some((app, device)) = app_with_kessel() else {
            return;
        };
        let mut h = harness(app.with_lang(lang));
        click_tab(&mut h, lang.page_kessel_kick());
        let decay = lang.param_kessel_qualified(lang.page_kessel_kick(), lang.param_kessel_decay());
        for (model, block, param) in [
            (
                lang.choice_kessel_model_analog(),
                lang.kessel_canvas_resonator(),
                "kick_analog_decay",
            ),
            (
                lang.choice_kessel_model_fm(),
                lang.kessel_canvas_carrier(),
                "kick_fm_decay",
            ),
        ] {
            click_option(&mut h, model);
            let handle = h.get_by_role_and_label(Role::Slider, &decay).rect();
            let target = h.get_by_role_and_label(Role::RadioButton, block).rect();
            assert!(target.x_range().contains(handle.center().x));
            assert!(target.bottom() <= handle.top() + 0.1);
            let before = author_base(h.state(), device, param);
            drag(
                &mut h,
                handle.center(),
                handle.center() + egui::vec2(12.0, 0.0),
            );
            step_until(h.state_mut(), param, |app| {
                author_base(app, device, param) > before
            });
            let selected = |h: &Harness<'_, App>| {
                h.get_by_role_and_label(Role::Tab, block)
                    .accesskit_node()
                    .is_selected()
            };
            assert_eq!(selected(&h), Some(false));
            click_option(&mut h, block);
            assert_eq!(selected(&h), Some(true));
            // Return to the first tab before switching models.
            click_option(
                &mut h,
                if param == "kick_analog_decay" {
                    lang.kessel_canvas_trigger()
                } else {
                    lang.kessel_canvas_modulator()
                },
            );
        }
    }
}

#[test]
fn the_kick_pitch_block_opens_the_resonator_and_slider_names_keep_their_part() {
    let Some((app, device)) = app_with_kessel() else {
        return;
    };
    let layout = app.engine().host().native_layout(device).unwrap();
    let ids = layout.author_ids().unwrap();
    for lang in [Lang::De, Lang::En] {
        for (author_id, part) in [
            ("kick_fm_index", lang.page_kessel_kick()),
            ("snare_fm_index", "Snare"),
        ] {
            let full = lang.param_kessel_qualified(part, lang.label_kessel_fm_modulation());
            assert_eq!(
                layout
                    .parameter_name(ids[author_id], lang.code())
                    .as_deref(),
                Some(full.as_str())
            );
        }
    }

    let mut h = harness(app.with_lang(Lang::En));
    click_tab(&mut h, "Kick");
    click_option(&mut h, "Analog");
    click_option(&mut h, "Pitch");
    assert_eq!(
        h.get_by_role_and_label(Role::Tab, "Resonator")
            .accesskit_node()
            .is_selected(),
        Some(true)
    );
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
