//! Exercise both languages of Wind's generic panel through the staged CLAP.
use crate::common::ui::harness;
use crate::common::{shipped_plugin, wait_for_layout};
use egui::accesskit::Role;
use egui_kittest::kittest::Queryable as _;
use komponist_app::actions::{DropTarget, SelectMode, SelectionChange};
use komponist_app::ui_state::DockTab;
use komponist_app::{Action, App, PluginAction, UiAction};
use komponist_i18n::Lang;
use komponist_model::Project;

#[test]
fn wind_controls_and_demo_phrases() {
    let host = komponist_session::device_host::PluginHost::headless_fixture();
    const PLUGIN: &str = "org.klang-studio.komponist.wind";
    if shipped_plugin(&host, PLUGIN).is_none() {
        assert_ne!(
            std::env::var("KOMPONIST_REQUIRE_FIXTURES").as_deref(),
            Ok("1")
        );
        eprintln!("skipping: Wind fixture not installed");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let demo = komponist_app::showcase::bundled_demo(&host, dir.path()).unwrap();
    let track = demo
        .tracks
        .iter()
        .find(|t| t.name == komponist_app::showcase::wind::TRACK)
        .unwrap();
    assert_eq!(track.channel.devices[0].plugin.id, PLUGIN);
    let komponist_model::ClipContent::Midi(midi) = &track.clips[0].content else {
        panic!("expected a tenor phrase")
    };
    let notes = &midi.active().notes;
    let [bend] = midi.active().controllers.as_slice() else {
        panic!("expected the demo's pitch-bend lane")
    };
    assert_eq!(bend.kind, komponist_model::ControllerKind::PitchBend);
    assert!(bend.linear);
    assert!(bend.points.iter().any(|&(_, value)| value != 8192));
    assert_eq!(bend.points.last().map(|&(_, value)| value), Some(8192));
    assert!(
        notes
            .windows(2)
            .any(|p| p[0].start + p[0].length > p[1].start)
    );
    let brass = demo
        .tracks
        .iter()
        .find(|t| t.name == komponist_app::showcase::wind::BRASS)
        .unwrap();
    assert_eq!(brass.channel.devices[0].plugin.id, PLUGIN);
    let flute = demo
        .tracks
        .iter()
        .find(|t| t.name == komponist_app::showcase::wind::FLUTE)
        .unwrap();
    assert_eq!(flute.channel.devices[0].plugin.id, PLUGIN);
    assert!(
        track.clips[0].start < flute.clips[0].start && flute.clips[0].start < brass.clips[0].start
    );
    for lang in Lang::ALL {
        let mut app = App::headless(Project::new("Wind")).with_lang(lang);
        let plugin = shipped_plugin(app.engine().host(), PLUGIN).unwrap();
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

        for (page, label) in [
            (0, lang.wind_tongue()),
            (1, lang.wind_ww_taper()),
            (2, lang.wind_room()),
            (3, lang.wind_bell()),
        ] {
            h.state_mut()
                .dispatch(Action::Ui(UiAction::SetDevicePage { device, page }));
            h.run_steps(8);
            if let Some(dir) = std::env::var_os("KOMPONIST_WIND_RENDER_DIR") {
                h.render()
                    .unwrap()
                    .save(
                        std::path::PathBuf::from(dir)
                            .join(format!("wind-{}-{page}.png", lang.code())),
                    )
                    .unwrap();
            }
            h.get_by_role_and_label(Role::Slider, label);
            if page == 1 {
                for control in [
                    lang.wind_card_jet_length(),
                    lang.wind_card_jet_offset(),
                    lang.wind_coverage(),
                    lang.wind_air(),
                ] {
                    h.get_by_role_and_label(Role::Slider, control);
                }
            }
            if page == 3 {
                continue;
            }
            let (part, source) = match page {
                0 => (lang.wind_player(), lang.devices_part_none()),
                1 => (lang.wind_instrument(), "Clarinet"),
                _ => (lang.wind_space(), lang.devices_part_none()),
            };
            h.get_by_role_and_label(Role::Button, &lang.devices_part_menu_source(part, source));
        }
    }
}
