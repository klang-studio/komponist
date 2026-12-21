//! Exercise the three instrument models through the staged CLAP in both languages.
use crate::common::{shipped_plugin, ui::harness, wait_for_layout};
use komponist_app::actions::{DropTarget, SelectMode, SelectionChange};
use komponist_app::ui_state::DockTab;
use komponist_app::{Action, App, PluginAction, UiAction};
use komponist_i18n::Lang;
use komponist_model::Project;
const PLUGIN: &str = "org.klang-studio.komponist.pick";
#[test]
fn instrument_panel() {
    for lang in Lang::ALL {
        let mut app = App::headless(Project::new("Pick")).with_lang(lang);
        let Some(plugin) = shipped_plugin(app.engine().host(), PLUGIN) else {
            assert_ne!(
                std::env::var("KOMPONIST_REQUIRE_FIXTURES").as_deref(),
                Ok("1")
            );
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
        let layout = app.engine().host().native_layout(device).unwrap();
        assert_eq!(layout.param_groups().len(), 4);
        let mut h = harness(crate::snapshot_region::with_open_macros(app));
        h.run_steps(8);
        for page in 0..3 {
            crate::common::set_authored_param(h.state_mut(), device, "model", [0., 2., 1.][page]);
            h.state_mut()
                .dispatch(Action::Ui(UiAction::SetDevicePage { device, page }));
            h.run_steps(12);
            if let Some(dir) = std::env::var_os("KOMPONIST_PICK_RENDER_DIR") {
                h.render()
                    .unwrap()
                    .save(
                        std::path::PathBuf::from(dir)
                            .join(format!("pick-{page}-{}.png", lang.code())),
                    )
                    .unwrap();
            }
        }
    }
}

#[test]
fn the_demo_opens_with_low_e_and_alternating_guitar_strokes() {
    let host = komponist_session::device_host::PluginHost::headless_fixture();
    if shipped_plugin(&host, PLUGIN).is_none() {
        assert_ne!(
            std::env::var("KOMPONIST_REQUIRE_FIXTURES").as_deref(),
            Ok("1")
        );
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let demo = komponist_app::showcase::bundled_demo(&host, dir.path()).unwrap();
    let track = demo
        .tracks
        .iter()
        .find(|t| t.name == komponist_app::showcase::pick::TRACK)
        .unwrap();
    assert_eq!(track.channel.devices[0].plugin.id, PLUGIN);
    let komponist_model::ClipContent::Midi(midi) = &track.clips[0].content else {
        panic!("expected a guitar phrase")
    };
    let notes = &midi.takes[midi.active_take].notes;
    assert!(
        notes
            .iter()
            .any(|n| n.start == komponist_model::Tick::ZERO && n.pitch == 40)
    );
    for step in [6, 12, 16, 22, 28, 30] {
        assert_eq!(
            notes
                .iter()
                .filter(|n| n.start == komponist_model::Tick::from_steps(step))
                .count(),
            4
        );
    }
}
