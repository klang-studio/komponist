//! Pipe's provisional panel through the verified CLAP bundle.

use std::path::PathBuf;

use egui::accesskit::Role;
use egui_kittest::kittest::Queryable as _;
use komponist_app::actions::{DropTarget, SelectMode, SelectionChange};
use komponist_app::ui_state::DockTab;
use komponist_app::{Action, App, PluginAction, UiAction};
use komponist_i18n::Lang;
use komponist_model::Project;

use crate::common::ui::{click_at, harness};
use crate::common::{assert_authored_plain, shipped_plugin, wait_for_layout};

const PLUGIN: &str = "org.klang-studio.komponist.pipe";

#[test]
fn the_provisional_pipe_panel_is_usable_in_both_languages() {
    let screenshots = std::env::var_os("KOMPONIST_SYNTH_UI_PNG_DIR").map(PathBuf::from);
    for lang in Lang::ALL {
        let mut app = App::headless(Project::new("Pipe")).with_lang(lang);
        let Some(plugin) = shipped_plugin(app.engine().host(), PLUGIN) else {
            assert_ne!(
                std::env::var("KOMPONIST_REQUIRE_FIXTURES").as_deref(),
                Ok("1"),
                "required bundled fixture {PLUGIN} is missing"
            );
            eprintln!("skipping: build Pipe with scripts/build-test-plugins.sh");
            return;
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
        h.get_by_role_and_label(Role::ComboBox, lang.pipe_model());
        let percussion = h
            .get_by_role_and_label(Role::Button, lang.pipe_percussion())
            .rect();
        click_at(&mut h, percussion.center());
        h.run_steps(5);
        assert_authored_plain(h.state(), device, "percussion", 1.0);
        for (page, name) in ["register", "works", "pipes", "wind"]
            .into_iter()
            .enumerate()
        {
            if page == 2 {
                h.state_mut()
                    .dispatch(Action::Ui(UiAction::SetDevicePage { device, page: 0 }));
                h.run_steps(3);
                h.get_by_role_and_label(Role::ComboBox, lang.pipe_model())
                    .click();
                h.run();
                h.get_by_role_and_label(Role::ListBoxOption, lang.pipe_pipes())
                    .click();
                h.run_steps(5);
                assert_eq!(
                    h.get_by_role_and_label(Role::ComboBox, lang.pipe_model())
                        .value()
                        .as_deref(),
                    Some(lang.pipe_pipes())
                );
            }
            h.state_mut()
                .dispatch(Action::Ui(UiAction::SetDevicePage { device, page }));
            h.run_steps(6);
            if page == 1 {
                h.get_by_role_and_label(Role::Slider, lang.pipe_card_volume());
                h.get_by_role_and_label(Role::ComboBox, lang.pipe_rotor_speed());
                h.get_by_role_and_label(Role::SpinButton, lang.pipe_split());
            }
            if page == 2 {
                let principal = h
                    .get_by_role_and_label(Role::Button, lang.pipe_stop_principal_8())
                    .rect();
                click_at(&mut h, principal.center());
                h.run_steps(5);
                assert_authored_plain(h.state(), device, "stop_principal_8", 0.0);
            }
            if page == 3 {
                h.get_by_role_and_label(Role::ComboBox, lang.pipe_temperament());
                h.get_by_role_and_label(Role::Button, lang.pipe_swell());
            }
            if let Some(dir) = &screenshots {
                let suffix = if lang == Lang::En { "-en" } else { "" };
                h.render()
                    .unwrap()
                    .save(dir.join(format!("pipe-{name}-1x{suffix}.png")))
                    .unwrap();
            }
        }

        h.state_mut()
            .dispatch(Action::Ui(UiAction::SetDevicePage { device, page: 0 }));
        h.run_steps(3);
        h.get_by_role_and_label(Role::ComboBox, lang.pipe_model())
            .click();
        h.run();
        h.get_by_role_and_label(Role::ListBoxOption, lang.pipe_accordion())
            .click();
        h.run_steps(5);
        assert_eq!(
            h.get_by_role_and_label(Role::ComboBox, lang.pipe_model())
                .value()
                .as_deref(),
            Some(lang.pipe_accordion())
        );
        h.get_by_role_and_label(Role::RadioButton, lang.pipe_acc_reeds())
            .click();
        h.run_steps(5);
        h.get_by_role_and_label(Role::ComboBox, lang.pipe_acc_register());
        h.get_by_role_and_label(Role::ComboBox, lang.pipe_acc_bass_register());
        h.get_by_role_and_label(Role::ComboBox, lang.pipe_acc_reversal());
        h.get_by_role_and_label(Role::Slider, lang.pipe_acc_card_response());
        h.get_by_role_and_label(Role::Slider, lang.pipe_acc_card_key_noise());
        let save = |h: &mut egui_kittest::Harness<'_, App>, name: &str| {
            if let Some(dir) = &screenshots {
                let suffix = if lang == Lang::En { "-en" } else { "" };
                h.render()
                    .unwrap()
                    .save(dir.join(format!("pipe-{name}-1x{suffix}.png")))
                    .unwrap();
            }
        };
        save(&mut h, "accordion");
        h.get_by_role_and_label(Role::ComboBox, lang.pipe_acc_build())
            .click();
        h.run();
        h.get_by_role_and_label(Role::ListBoxOption, lang.pipe_harmonium())
            .click();
        h.run_steps(5);
        assert_authored_plain(h.state(), device, "acc_build", 1.0);
        save(&mut h, "harmonium");
    }
}
