//! Quartett's provisional panel through the verified CLAP bundle.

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

const PLUGIN: &str = "org.klang-studio.komponist.quartett";

#[test]
fn the_provisional_quartett_panel_is_usable_in_both_languages() {
    let screenshots = std::env::var_os("KOMPONIST_SYNTH_UI_PNG_DIR").map(PathBuf::from);
    for lang in Lang::ALL {
        let mut app = App::headless(Project::new("Quartett")).with_lang(lang);
        let Some(plugin) = shipped_plugin(app.engine().host(), PLUGIN) else {
            assert_ne!(
                std::env::var("KOMPONIST_REQUIRE_FIXTURES").as_deref(),
                Ok("1"),
                "required bundled fixture {PLUGIN} is missing"
            );
            eprintln!("skipping: build Quartett with scripts/build-test-plugins.sh");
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
        h.get_by_role_and_label(Role::ComboBox, lang.quartett_model());
        let auto_dynamics = h
            .get_by_role_and_label(Role::Button, lang.quartett_auto_dynamics())
            .rect();
        click_at(&mut h, auto_dynamics.center());
        h.run_steps(5);
        assert_authored_plain(h.state(), device, "auto_dynamics", 0.0);
        for (page, name) in ["play", "body"].into_iter().enumerate() {
            h.state_mut()
                .dispatch(Action::Ui(UiAction::SetDevicePage { device, page }));
            h.run_steps(6);
            if page == 1 {
                h.get_by_role_and_label(Role::Slider, lang.quartett_resonance());
                let strings = h
                    .get_by_role_and_label(Role::ComboBox, lang.quartett_strings())
                    .rect();
                // In English the mixer also has a Mute button. Use the
                // instrument switch in the same row as the string selector.
                let mute = h
                    .get_all_by_role_and_label(Role::Button, lang.quartett_mute())
                    .map(|node| node.rect())
                    .find(|rect| rect.y_range().intersects(strings.y_range()))
                    .expect("bridge mute on the Body page");
                click_at(&mut h, mute.center());
                h.run_steps(5);
                assert_authored_plain(h.state(), device, "mute", 1.0);
            }
            if let Some(dir) = &screenshots {
                let suffix = if lang == Lang::En { "-en" } else { "" };
                h.render()
                    .unwrap()
                    .save(dir.join(format!("quartett-{name}-1x{suffix}.png")))
                    .unwrap();
            }
        }
    }
}
