//! Quartett's two pages through the verified CLAP bundle.

use super::bundled_synth_ui::capture_document_state;
use crate::common::{author_base, step_until};
use crate::snapshot_region::device_snapshot;
use egui_kittest::Harness;
use komponist_app::EditAction;
use komponist_model::DeviceId;

use egui::accesskit::Role;
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use komponist_app::actions::{DropTarget, SelectMode, SelectionChange};
use komponist_app::ui_state::DockTab;
use komponist_app::{Action, App, PluginAction, UiAction};
use komponist_i18n::Lang;
use komponist_model::Project;

use crate::common::ui::{click_at, harness};
use crate::common::{assert_authored_plain, shipped_plugin, wait_for_layout};

const PLUGIN: &str = "org.klang-studio.komponist.quartett";

fn setup(lang: Lang) -> Option<(Harness<'static, App>, DeviceId)> {
    let mut app = App::headless(Project::new("Quartett")).with_lang(lang);
    let Some(plugin) = shipped_plugin(app.engine().host(), PLUGIN) else {
        assert_ne!(
            std::env::var("KOMPONIST_REQUIRE_FIXTURES").as_deref(),
            Ok("1"),
            "required bundled fixture {PLUGIN} is missing"
        );
        eprintln!("skipping: build Quartett with scripts/build-test-plugins.sh");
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

    let mut h = harness(crate::snapshot_region::with_open_macros(app));
    h.run_steps(8);
    crate::common::ui::run_until_ui(&mut h, "the drawing", |h| {
        h.query_by_role_and_label(Role::RadioButton, lang.quartett_model_choice_0())
            .is_some()
    });
    Some((h, device))
}
fn click(h: &mut Harness<'_, App>, role: Role, label: &str) {
    let pos = h.get_by_role_and_label(role, label).rect().center();
    click_at(h, pos);
    h.run_steps(5);
}
fn page(h: &mut Harness<'_, App>, device: DeviceId, page: usize) {
    h.state_mut()
        .dispatch(Action::Ui(UiAction::SetDevicePage { device, page }));
    h.run_steps(6);
}
#[test]
fn both_drawings_in_every_model_and_language() {
    let mut shots = egui_kittest::SnapshotResults::new();
    for lang in Lang::ALL {
        let Some((mut h, device)) = setup(lang) else {
            return;
        };
        let suffix = if lang == Lang::En { "-en" } else { "" };
        for (index, (model, name)) in [
            ("violin", lang.quartett_model_choice_0()),
            ("viola", lang.quartett_model_choice_1()),
            ("cello", lang.quartett_model_choice_2()),
            ("bass", lang.quartett_model_choice_3()),
        ]
        .into_iter()
        .enumerate()
        {
            page(&mut h, device, 0);
            if index > 0 {
                click(&mut h, Role::RadioButton, name);
            }
            assert_authored_plain(h.state(), device, "model", index as f64);
            h.hover_at(egui::pos2(900., 300.));
            h.run_steps(30);
            h.get_by_value(&lang.quartett_view_string("G", 1));
            h.get_by_value(&lang.quartett_view_status(lang.quartett_articulation_choice_0()));
            shots.add(device_snapshot(
                &mut h,
                &format!("quartett-{model}-playing-1x{suffix}"),
            ));
            click(&mut h, Role::RadioButton, lang.quartett_instrument());
            h.get_by_value(lang.quartett_view_response());
            assert!(h.get_all_by_role(Role::Label).any(|n| {
                n.accesskit_node()
                    .value()
                    .is_some_and(|s| s.starts_with("A0 ") && s.ends_with(" Hz"))
            }));
            // The body target surrounds the strings, so click its lower bout.
            let body = h
                .get_all_by_role_and_label(Role::RadioButton, lang.quartett_corpus())
                .map(|n| n.rect())
                .find(|r| r.height() > 100.)
                .unwrap();
            click_at(&mut h, body.left_center() + egui::vec2(12., 38.));
            h.hover_at(egui::pos2(900., 300.));
            h.run_steps(30);
            h.get_by_role_and_label(Role::Slider, lang.quartett_resonance());
            shots.add(device_snapshot(
                &mut h,
                &format!("quartett-{model}-body-1x{suffix}"),
            ));
        }
    }
    shots.unwrap();
}
#[test]
fn the_baroque_bow_is_one_undo_on_a_fresh_cello() {
    let Some((mut h, device)) = setup(Lang::En) else {
        return;
    };
    click(&mut h, Role::RadioButton, "Cello");
    capture_document_state(h.state_mut(), device, "cello");
    page(&mut h, device, 1);
    click(&mut h, Role::Tab, "Bow");
    let button = h
        .get_all_by_role(Role::Button)
        .find(|n| {
            n.accesskit_node()
                .label()
                .is_some_and(|s| s.starts_with("Load part: Bow,"))
        })
        .expect("bow part")
        .rect();
    click_at(&mut h, button.center());
    h.run_steps(4);
    let at = h
        .get_all_by_role(Role::MenuItemCheckBox)
        .chain(h.get_all_by_role(Role::MenuItem))
        .find(|n| n.accesskit_node().label().as_deref() == Some("Baroque Violin"))
        .unwrap()
        .rect()
        .center();
    click_at(&mut h, at);
    h.run_steps(6);
    capture_document_state(h.state_mut(), device, "baroque bow");
    assert_authored_plain(h.state(), device, "attack", 0.8);
    assert_authored_plain(h.state(), device, "model", 2.);
    assert_authored_plain(h.state(), device, "tuning", 440.);
    h.state_mut().dispatch(Action::Edit(EditAction::Undo));
    step_until(h.state_mut(), "undo bow only", |a| {
        (author_base(a, device, "attack") - 0.5).abs() < 1e-5
    });
    assert_authored_plain(h.state(), device, "model", 2.);
}
#[test]
fn endless_bow_is_visible_in_both_languages() {
    let mut shots = egui_kittest::SnapshotResults::new();
    for lang in Lang::ALL {
        let Some((mut h, device)) = setup(lang) else {
            return;
        };
        crate::common::set_authored_param(h.state_mut(), device, "articulation", 6.);
        h.hover_at(egui::pos2(900., 300.));
        h.run_steps(30);
        h.get_by_value(&lang.quartett_view_status(lang.quartett_articulation_choice_6()));
        let suffix = if lang == Lang::En { "-en" } else { "" };
        shots.add(device_snapshot(
            &mut h,
            &format!("quartett-endless-1x{suffix}"),
        ));
    }
    shots.unwrap();
}

#[test]
fn playing_reaches_the_visible_string_and_finger() {
    let Some((mut h, device)) = setup(Lang::En) else {
        return;
    };
    h.state_mut()
        .dispatch(Action::Plugin(PluginAction::AuditionNote {
            device,
            key: 71,
        }));
    crate::common::ui::run_until_ui(&mut h, "the active finger", |h| {
        h.get_all_by_role(Role::Label).any(|n| {
            n.accesskit_node()
                .value()
                .is_some_and(|s| s.contains("Finger "))
        })
    });
    let tap = h
        .state()
        .engine()
        .host()
        .signal_tap(device, "performance")
        .unwrap();
    let mut pose = [0.; 16];
    tap.samples().read_latest(&mut pose).unwrap();
    assert!(pose[4..8].iter().any(|&v| v > 0.));
    page(&mut h, device, 1);
    h.state_mut()
        .dispatch(Action::Plugin(PluginAction::AuditionNote {
            device,
            key: 69,
        }));
    crate::common::ui::run_until_ui(&mut h, "sounding partials", |h| {
        h.get_all_by_role(Role::Label).any(|n| {
            n.accesskit_node()
                .value()
                .is_some_and(|s| s.starts_with("Partials of string ") && s.ends_with(" Hz"))
        })
    });
}

#[test]
fn one_drag_one_undo_and_stepped_rows_from_the_drawing() {
    let Some((mut h, device)) = setup(Lang::En) else {
        return;
    };
    let pressure = h
        .get_by_role_and_label(Role::Slider, "Pressure")
        .rect()
        .center();
    let before = author_base(h.state(), device, "pressure");
    crate::common::ui::drag(&mut h, pressure, pressure - egui::vec2(0., 28.));
    h.run_steps(5);
    assert!(author_base(h.state(), device, "pressure") > before);
    h.state_mut().dispatch(Action::Edit(EditAction::Undo));
    step_until(h.state_mut(), "undo pressure", |a| {
        (author_base(a, device, "pressure") - before).abs() < 1e-5
    });
    let auto = h
        .get_by_role_and_label(Role::Slider, Lang::En.quartett_view_card_auto())
        .rect()
        .center();
    crate::common::ui::drag(&mut h, auto, auto + egui::vec2(0., 148.));
    h.run_steps(5);
    assert_authored_plain(h.state(), device, "auto_dynamics", 0.);
    page(&mut h, device, 1);
    let mute = h
        .get_by_role_and_label(Role::Slider, Lang::En.quartett_mute())
        .rect()
        .center();
    crate::common::ui::drag(&mut h, mute, mute - egui::vec2(0., 148.));
    h.run_steps(5);
    assert_authored_plain(h.state(), device, "mute", 1.);
    click(&mut h, Role::RadioButton, "Room");
    h.get_by_role_and_label(Role::Slider, "Players");
    click(&mut h, Role::RadioButton, "Strings");
    let row = h.get_by_role_and_label(Role::Slider, "Strings");
    row.focus();
    h.run_steps(2);
    crate::common::ui::key(&mut h, egui::Key::ArrowRight);
    h.run_steps(5);
    assert_authored_plain(h.state(), device, "strings", 2.);
}

#[test]
fn the_room_offers_width_only_for_a_duo() {
    use crate::common::ui::key;
    let mut shots = egui_kittest::SnapshotResults::new();
    for lang in Lang::ALL {
        let Some((mut h, device)) = setup(lang) else {
            return;
        };
        click(&mut h, Role::RadioButton, lang.quartett_model_choice_2());
        page(&mut h, device, 1);
        click(
            &mut h,
            Role::RadioButton,
            lang.quartett_perspective_choice_1(),
        );
        assert_authored_plain(h.state(), device, "players", 0.);
        assert!(
            h.query_by_role_and_label(Role::Slider, lang.quartett_width())
                .is_none()
        );
        capture_document_state(h.state_mut(), device, "solo cello");
        let suffix = if lang == Lang::En { "-en" } else { "" };
        for name in ["solo", "duo"] {
            if name == "duo" {
                h.get_by_role_and_label(Role::Slider, lang.quartett_players())
                    .focus();
                h.run_steps(2);
                key(&mut h, egui::Key::ArrowRight);
                h.run_steps(5);
                assert_authored_plain(h.state(), device, "players", 1.);
                h.get_by_role_and_label(Role::Slider, lang.quartett_width());
                click(&mut h, Role::Tab, lang.quartett_perspective_choice_1());
            }
            h.hover_at(egui::pos2(900., 300.));
            h.run_steps(30);
            shots.add(device_snapshot(
                &mut h,
                &format!("quartett-room-{name}-1x{suffix}"),
            ));
        }
        capture_document_state(h.state_mut(), device, "duo cello");
        h.state_mut().dispatch(Action::Edit(EditAction::Undo));
        step_until(h.state_mut(), "undo duo", |a| {
            author_base(a, device, "players") == 0.
        });
        h.run_steps(6);
        assert_authored_plain(h.state(), device, "players", 0.);
        h.get_by_role_and_label(Role::Slider, lang.quartett_players());
        assert!(
            h.query_by_role_and_label(Role::Slider, lang.quartett_width())
                .is_none()
        );
    }
    shots.unwrap();
}
