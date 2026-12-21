//! Pipe's two native canvases through the verified CLAP bundle.

use egui::{Pos2, Vec2, accesskit::Role};
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use egui_kittest::{Harness, SnapshotResults};
use komponist_app::actions::{DropTarget, SelectMode, SelectionChange};
use komponist_app::ui_state::DockTab;
use komponist_app::{Action, App, EditAction, PluginAction, UiAction};
use komponist_i18n::Lang;
use komponist_model::{DeviceId, Project};

use super::bundled_synth_ui::capture_document_state;
use crate::common::ui::{click_at, drag, harness, right_click, run_until_ui};
use crate::common::{
    assert_authored_plain, author_base, set_authored_param, shipped_plugin, wait_for_layout,
};
use crate::snapshot_region::device_snapshot;

const PLUGIN: &str = "org.klang-studio.komponist.pipe";

fn with_pipe(lang: Lang) -> Option<(Harness<'static, App>, DeviceId)> {
    let mut app = App::headless(Project::new("Pipe")).with_lang(lang);
    let Some(plugin) = shipped_plugin(app.engine().host(), PLUGIN) else {
        assert_ne!(
            std::env::var("KOMPONIST_REQUIRE_FIXTURES").as_deref(),
            Ok("1"),
            "required bundled fixture {PLUGIN} is missing"
        );
        eprintln!("skipping: build Pipe with scripts/build-test-plugins.sh");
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
    let mut h = harness(app);
    h.run_steps(8);
    Some((h, device))
}

fn click_control(h: &mut Harness<'_, App>, role: Role, name: &str) {
    let center = h.get_by_role_and_label(role, name).rect().center();
    click_at(h, center);
    h.run_steps(5);
}

fn page(h: &mut Harness<'_, App>, device: DeviceId, page: usize) {
    h.state_mut()
        .dispatch(Action::Ui(UiAction::SetDevicePage { device, page }));
    h.run_steps(6);
}

#[test]
fn stops_and_drawbar_gestures_are_accessible_and_undoable_in_both_languages() {
    for lang in Lang::ALL {
        let Some((mut h, device)) = with_pipe(lang) else {
            return;
        };
        click_control(&mut h, Role::RadioButton, lang.pipe_pipes());
        assert_authored_plain(h.state(), device, "model", 2.0);
        let id = "stop_principal_8";
        assert_authored_plain(h.state(), device, id, 1.0);
        click_control(&mut h, Role::CheckBox, lang.pipe_stop_principal_8());
        assert_authored_plain(h.state(), device, id, 0.0);
        h.state_mut().dispatch(Action::Edit(EditAction::Undo));
        h.run_steps(5);
        assert_authored_plain(h.state(), device, id, 1.0);

        set_authored_param(h.state_mut(), device, "model", 0.0);
        let label = lang.pipe_drawbar_16();
        // The model parameter changes before the device publishes its new canvas frame.
        run_until_ui(&mut h, "the Tonewheel 16′ drawbar", |h| {
            h.query_by_role_and_label(Role::Slider, label).is_some()
        });
        let id = "drawbar_16";
        let center = h.get_by_role_and_label(Role::Slider, label).rect().center();
        let initial = author_base(h.state(), device, id);
        drag(&mut h, center, center - Vec2::new(0.0, 30.0));
        h.run_steps(5);
        assert!(author_base(h.state(), device, id) < initial);
        h.state_mut().dispatch(Action::Edit(EditAction::Undo));
        h.run_steps(5);
        assert_eq!(author_base(h.state(), device, id), initial);
    }
}

#[test]
fn the_works_components_follow_the_model_and_gospel_part_undoes_in_one_step() {
    for lang in Lang::ALL {
        let Some((mut h, device)) = with_pipe(lang) else {
            return;
        };
        page(&mut h, device, 0);
        set_authored_param(h.state_mut(), device, "scanner", 0.0);
        h.run_steps(6);
        let menu_name = lang.devices_part_menu(lang.pipe_register());
        let menu = h
            .get_all_by_role(Role::Button)
            .find(|node| {
                node.accesskit_node()
                    .label()
                    .is_some_and(|label| label.starts_with(&menu_name))
            })
            .expect("Stops registration menu")
            .rect()
            .center();
        click_at(&mut h, menu);
        h.run_steps(5);
        let gospel = h
            .get_all_by_role(Role::MenuItemCheckBox)
            .chain(h.get_all_by_role(Role::MenuItem))
            .find(|node| node.accesskit_node().label().as_deref() == Some("Gospel"))
            .expect("Gospel registration")
            .rect()
            .center();
        click_at(&mut h, gospel);
        h.run_steps(8);
        assert_authored_plain(h.state(), device, "scanner", 6.0);
        h.state_mut().dispatch(Action::Edit(EditAction::Undo));
        h.run_steps(6);
        assert_authored_plain(h.state(), device, "scanner", 0.0);

        page(&mut h, device, 1);
        click_control(&mut h, Role::RadioButton, lang.pipe_pipes());
        assert!(
            h.query_by_role_and_label(Role::Tab, lang.pipe_wind())
                .is_none()
        );
        let wind = h
            .get_all_by_role_and_label(Role::RadioButton, lang.pipe_wind())
            .next()
            .expect("Wind control context")
            .rect()
            .center();
        click_at(&mut h, wind);
        h.run_steps(7);
        h.get_by_role_and_label(Role::Slider, lang.pipe_wind_pressure());
        click_control(&mut h, Role::RadioButton, lang.pipe_tonewheel());
        assert!(
            h.query_by_role_and_label(Role::Slider, lang.pipe_wind_pressure())
                .is_none()
        );
    }
}

#[test]
fn the_harmonium_canvas_activates_the_build_and_hides_bass_registration() {
    for lang in Lang::ALL {
        let Some((mut h, device)) = with_pipe(lang) else {
            return;
        };
        click_control(&mut h, Role::RadioButton, lang.pipe_accordion());
        let bass = lang.pipe_acc_bass();
        run_until_ui(&mut h, "the accordion bass registration", |h| {
            h.query_by_role_and_label(Role::RadioButton, bass).is_some()
        });
        click_control(&mut h, Role::RadioButton, lang.pipe_harmonium());
        assert_authored_plain(h.state(), device, "acc_build", 1.0);

        // Selection follows the authored value immediately. The device publishes
        // the new hit targets separately, so wait for the complete canvas.
        run_until_ui(&mut h, "the harmonium without bass registration", |h| {
            h.query_by_role_and_label(Role::RadioButton, lang.pipe_harmonium())
                .is_some_and(|node| {
                    node.accesskit_node().toggled() == Some(egui::accesskit::Toggled::True)
                })
                && h.query_by_role_and_label(Role::RadioButton, bass).is_none()
        });
        page(&mut h, device, 1);
        run_until_ui(&mut h, "the harmonium Works controls", |h| {
            h.query_by_role_and_label(Role::RadioButton, lang.pipe_acc_reeds())
                .is_some()
                && h.query_by_role_and_label(Role::Slider, lang.pipe_bass_level())
                    .is_none()
        });
    }
}

#[test]
fn the_console_keeps_its_header_and_edits_percussion_vibrato_and_tone() {
    for lang in Lang::ALL {
        let Some((mut h, device)) = with_pipe(lang) else {
            return;
        };
        let model = lang.pipe_tonewheel();
        click_control(&mut h, Role::RadioButton, model);
        let header = h.get_by_role_and_label(Role::RadioButton, model).rect();
        click_control(&mut h, Role::RadioButton, lang.pipe_second());
        assert_authored_plain(h.state(), device, "perc_harmonic", 0.);
        capture_document_state(h.state_mut(), device, "the initial registration");
        click_control(&mut h, Role::ComboBox, lang.pipe_scanner());
        click_control(&mut h, Role::ListBoxOption, lang.pipe_scanner_c2());
        assert_authored_plain(h.state(), device, "scanner", 5.);
        capture_document_state(h.state_mut(), device, "the selected vibrato");
        h.state_mut().dispatch(Action::Edit(EditAction::Undo));
        h.run_steps(6);
        run_until_ui(&mut h, "the restored registration after undo", |h| {
            author_base(h.state(), device, "scanner") == 0.
                && author_base(h.state(), device, "perc_harmonic") == 0.
        });
        let scanner = h
            .get_by_role_and_label(Role::ComboBox, lang.pipe_scanner())
            .rect();
        super::param_undo::wheel(&mut h, scanner.center(), &[-1., -1., -1.]);
        h.run_steps(60);
        assert_authored_plain(h.state(), device, "scanner", 3.);
        capture_document_state(h.state_mut(), device, "the wheel burst");
        h.state_mut().dispatch(Action::Edit(EditAction::Undo));
        run_until_ui(&mut h, "one undo restores the entire wheel burst", |h| {
            author_base(h.state(), device, "scanner") == 0.
        });
        click_control(&mut h, Role::RadioButton, lang.pipe_third());
        assert_authored_plain(h.state(), device, "perc_harmonic", 1.);
        page(&mut h, device, 1);
        assert_eq!(
            h.get_by_role_and_label(Role::RadioButton, model).rect(),
            header
        );
        click_control(&mut h, Role::RadioButton, lang.pipe_rotor_speed());
        h.get_by_role_and_label(Role::Slider, lang.pipe_rotor_acceleration());
        click_control(&mut h, Role::RadioButton, lang.pipe_transistor());
        page(&mut h, device, 0);
        let center = h
            .get_by_role_and_label(Role::Slider, lang.pipe_brightness())
            .rect()
            .center();
        let initial = author_base(h.state(), device, "brightness");
        drag(&mut h, center, center + Vec2::new(30., 0.));
        h.run_steps(5);
        assert!(author_base(h.state(), device, "brightness") > initial);
    }
}

#[test]
fn works_choices_follow_components_and_rotor_bypass_undoes_with_speed() {
    for lang in Lang::ALL {
        let Some((mut h, device)) = with_pipe(lang) else {
            return;
        };
        page(&mut h, device, 1);
        click_control(&mut h, Role::RadioButton, lang.pipe_tonewheel());
        click_control(&mut h, Role::RadioButton, lang.pipe_works_generator());
        for name in [
            lang.param_mode(),
            lang.pipe_card_speed(),
            lang.pipe_acc_build(),
        ] {
            assert!(h.query_by_role_and_label(Role::ComboBox, name).is_none());
        }
        click_control(&mut h, Role::RadioButton, lang.pipe_scanner());
        click_control(&mut h, Role::ComboBox, lang.param_mode());
        click_control(&mut h, Role::ListBoxOption, lang.pipe_scanner_c2());
        assert_authored_plain(h.state(), device, "scanner", 5.);
        page(&mut h, device, 0);
        h.get_by_role_and_label(Role::ComboBox, lang.pipe_scanner());
        page(&mut h, device, 1);
        click_control(&mut h, Role::RadioButton, lang.pipe_rotor_speed());
        h.get_by_role_and_label(Role::ComboBox, lang.pipe_card_speed());
        click_control(&mut h, Role::RadioButton, lang.pipe_transistor());
        click_control(&mut h, Role::ComboBox, lang.pipe_card_speed());
        click_control(&mut h, Role::ListBoxOption, lang.pipe_rotor_off());
        assert_authored_plain(h.state(), device, "rotor_off", 1.);
        assert_authored_plain(h.state(), device, "rotor_speed", 1.);
        capture_document_state(h.state_mut(), device, "bypassed rotor");
        click_control(&mut h, Role::ComboBox, lang.pipe_card_speed());
        click_control(&mut h, Role::ListBoxOption, lang.pipe_fast());
        assert_authored_plain(h.state(), device, "rotor_off", 0.);
        assert_authored_plain(h.state(), device, "rotor_speed", 2.);
        capture_document_state(h.state_mut(), device, "fast rotor");
        h.state_mut().dispatch(Action::Edit(EditAction::Undo));
        run_until_ui(&mut h, "restored rotor and bypass", |h| {
            author_base(h.state(), device, "rotor_off") == 1.
                && author_base(h.state(), device, "rotor_speed") == 1.
        });
        click_control(&mut h, Role::RadioButton, lang.pipe_pipes());
        click_control(&mut h, Role::RadioButton, lang.pipe_tuning());
        click_control(&mut h, Role::ComboBox, lang.pipe_temperament());
        click_control(&mut h, Role::ListBoxOption, lang.pipe_werckmeister());
        assert_authored_plain(h.state(), device, "temperament", 1.);
        click_control(&mut h, Role::RadioButton, lang.pipe_accordion());
        click_control(&mut h, Role::ComboBox, lang.pipe_acc_build());
        click_control(&mut h, Role::ListBoxOption, lang.pipe_harmonium());
        assert_authored_plain(h.state(), device, "acc_build", 1.);
    }
}

#[test]
fn snapshots_of_stops_and_works_for_every_model() {
    let mut snapshots = SnapshotResults::new();
    for (lang, suffix) in [(Lang::De, ""), (Lang::En, "-en")] {
        let Some((mut h, device)) = with_pipe(lang) else {
            return;
        };
        for (tag, name) in [
            ("pipes", lang.pipe_pipes()),
            ("accordion", lang.pipe_accordion()),
            ("harmonium", lang.pipe_accordion()),
            ("tonewheel", lang.pipe_tonewheel()),
            ("transistor", lang.pipe_transistor()),
        ] {
            page(&mut h, device, 0);
            click_control(&mut h, Role::RadioButton, name);
            if tag == "harmonium" {
                click_control(&mut h, Role::RadioButton, lang.pipe_harmonium());
                assert_authored_plain(h.state(), device, "acc_build", 1.0);
            }
            h.hover_at(Pos2::new(900.0, 300.0));
            h.run_steps(12);
            snapshots.add(device_snapshot(
                &mut h,
                &format!("pipe-stops-{tag}{suffix}"),
            ));
            page(&mut h, device, 1);
            if tag == "pipes" {
                // The electrical models move even while idle. Keep the same resting pose
                // across captures by using the Works canvas's animation toggle once.
                let works = h
                    .get_by_role_and_label(Role::Group, lang.pipe_works())
                    .rect();
                right_click(&mut h, works.min + Vec2::splat(12.0));
                h.get_by_label(lang.devices_canvas_animation()).click();
                h.run_steps(3);
            }
            let part = match tag {
                "tonewheel" => lang.pipe_scanner(),
                "transistor" => lang.pipe_rotor_speed(),
                "pipes" => lang.pipe_tuning(),
                _ => lang.pipe_acc_reeds(),
            };
            click_control(&mut h, Role::RadioButton, part);
            h.hover_at(Pos2::new(900.0, 300.0));
            h.run_steps(12);
            snapshots.add(device_snapshot(
                &mut h,
                &format!("pipe-works-{tag}{suffix}"),
            ));
        }
    }
    snapshots.unwrap();
}
