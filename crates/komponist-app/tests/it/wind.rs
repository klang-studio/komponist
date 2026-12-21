//! Exercise both languages of Wind's generic panel through the staged CLAP.
use super::bundled_synth_ui::capture_document_state;
use crate::common::{author_base, step_until};
use crate::snapshot_region::device_snapshot;
use egui_kittest::Harness;
use komponist_app::EditAction;
use komponist_model::DeviceId;

use crate::common::assert_authored_plain;
use crate::common::ui::{click_at, harness};
use crate::common::{shipped_plugin, wait_for_layout};
use egui::accesskit::Role;
use egui_kittest::kittest::NodeT as _;
use egui_kittest::kittest::Queryable as _;
use komponist_app::actions::{DropTarget, SelectMode, SelectionChange, TransportAction};
use komponist_app::ui_state::DockTab;
use komponist_app::{Action, App, PluginAction, UiAction};
use komponist_i18n::Lang;
use komponist_model::Project;

const PLUGIN: &str = "org.klang-studio.komponist.wind";
#[test]
fn wind_controls_and_demo_phrases() {
    let host = komponist_session::device_host::PluginHost::headless_fixture();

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
    let [breath, bend] = midi.active().controllers.as_slice() else {
        panic!("expected the demo's breath and pitch-bend lanes")
    };
    assert_eq!(breath.kind, komponist_model::ControllerKind::Cc(2));
    assert!(breath.linear);
    assert_eq!(breath.points.first().map(|&(_, value)| value), Some(0));
    // Sustain the slur through both note changes, then breathe before the answer.
    let slur_end = notes[2].start + notes[2].length;
    for note in notes.iter() {
        assert!(breath.value_at(note.start).is_some_and(|v| v > 0));
    }
    assert!(
        breath
            .points
            .iter()
            .all(|&(at, value)| at < notes[0].start || at >= slur_end || value > 0)
    );
    assert!(
        breath
            .points
            .iter()
            .any(|&(at, value)| slur_end <= at && at < notes[3].start && value == 0)
    );
    assert!(breath.points.iter().all(|&(_, value)| value & 0x7f == 0));
    assert_eq!(breath.points.last().map(|&(_, value)| value), Some(0));
    assert_eq!(bend.kind, komponist_model::ControllerKind::PitchBend);
    assert!(bend.linear);
    assert!(bend.points.iter().any(|&(_, value)| value != 8192));
    assert_eq!(bend.points.last().map(|&(_, value)| value), Some(8192));
    for pair in notes[..3].windows(2) {
        assert_eq!(
            pair[0].start + pair[0].length - pair[1].start,
            komponist_model::Tick(8)
        );
    }
    assert!(slur_end < notes[3].start);
    let brass = demo
        .tracks
        .iter()
        .find(|t| t.name == komponist_app::showcase::wind::BRASS)
        .unwrap();
    assert_eq!(brass.channel.devices[0].plugin.id, PLUGIN);
    let komponist_model::ClipContent::Midi(midi) = &brass.clips[0].content else {
        panic!("expected polyphonic brass stabs")
    };
    let stabs = midi.active().notes.as_slice();
    assert_eq!(stabs.len(), 12);
    for chord in stabs.as_chunks::<3>().0 {
        assert!(chord.iter().all(|note| note.start == chord[0].start));
        assert!(chord.windows(2).all(|pair| pair[0].pitch != pair[1].pitch));
    }
    let flute = demo
        .tracks
        .iter()
        .find(|t| t.name == komponist_app::showcase::wind::FLUTE)
        .unwrap();
    assert_eq!(flute.channel.devices[0].plugin.id, PLUGIN);
    assert!(
        track.clips[0].start < flute.clips[0].start && flute.clips[0].start < brass.clips[0].start
    );
    let tenor = track.channel.devices[0].id;
    let brass = brass.channel.devices[0].id;
    let mut app = App::headless(demo);
    wait_for_layout(&mut app, tenor);
    wait_for_layout(&mut app, brass);
    assert_authored_plain(&app, tenor, "source", 1.0);
    assert_authored_plain(&app, tenor, "controller", 0.0);
    assert_authored_plain(&app, tenor, "growl", 0.12);
    assert_authored_plain(&app, brass, "voices", 1.0);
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
fn the_two_pages_and_part_menus() {
    let mut shots = egui_kittest::SnapshotResults::new();
    for lang in Lang::ALL {
        let mut app = App::headless(Project::new("Wind")).with_lang(lang);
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
        let labels = &layout.controllers;
        assert_eq!(labels.len(), 5);
        assert_eq!(labels[0].kind, komponist_model::ControllerKind::Cc(2));
        assert_eq!(
            komponist_plugin_contract::native_layout::localized_label(
                &labels[0].labels,
                lang.code(),
                &layout.default_locale,
            ),
            Some(lang.wind_breath()),
        );

        let mut h = harness(crate::snapshot_region::with_open_macros(app));
        h.run_steps(8);

        crate::common::ui::run_until_ui(&mut h, "breath source", |h| {
            h.query_by_role_and_label(Role::RadioButton, lang.wind_view_auto())
                .is_some()
        });
        let suffix = if lang == Lang::En { "-en" } else { "" };
        for (model, name) in [(0, "wood"), (1, "brass")] {
            if model == 1 {
                page(&mut h, device, 1);
                click(&mut h, Role::RadioButton, lang.wind_model_choice_1());
            }
            for (voices, mode) in [(0, "mono"), (1, "poly")] {
                crate::common::set_authored_param(h.state_mut(), device, "voices", voices as f64);
                for (index, side) in [(0, "player"), (1, "instrument")] {
                    page(&mut h, device, index);
                    h.hover_at(egui::pos2(900., 300.));
                    h.run_steps(25);
                    let shot = format!("wind-{name}-{mode}-{side}-1x{suffix}");
                    if let Some(dir) = std::env::var_os("KOMPONIST_WIND_RENDER_DIR") {
                        h.render()
                            .unwrap()
                            .save(std::path::PathBuf::from(dir).join(format!("{shot}.png")))
                            .unwrap();
                    }
                    shots.add(device_snapshot(&mut h, &shot));
                    if index == 0 {
                        h.get_by_role_and_label(Role::Slider, lang.wind_tongue());
                    } else {
                        let tab = if model == 0 {
                            lang.wind_view_exciter()
                        } else {
                            lang.wind_lips()
                        };
                        h.get_by_role_and_label(Role::Tab, tab);
                        h.get_by_role_and_label(Role::RadioButton, tab);
                        h.get_by_role_and_label(Role::Tab, lang.wind_view_bore());
                        assert_eq!(
                            h.query_by_role_and_label(Role::Tab, lang.wind_bell())
                                .is_some(),
                            model == 1
                        );
                    }
                }
            }
        }
        // Confirm that both canvases subscribe to the actual voice monitor.
        for side in [0, 1] {
            page(&mut h, device, side);
            let key = 60 + side as u8;
            // Hold the note until the monitor has observed it, even on a busy CI runner.
            let note = |velocity| {
                Action::Transport(TransportAction::LiveNote {
                    track: Some(track),
                    key,
                    velocity,
                })
            };
            h.state_mut().dispatch(note(100));
            crate::common::ui::run_until_ui(&mut h, "the sounding note", |h| {
                let tap = h
                    .state()
                    .engine()
                    .host()
                    .signal_tap(device, "performance")
                    .unwrap();
                let mut pose = [0.; 16];
                tap.samples().read_latest(&mut pose).is_some()
                    && pose[0] >= 1.
                    && pose[1] == f32::from(key)
                    && pose[15] > 1.
            });
            h.run_steps(3);
            if let Some(dir) = std::env::var_os("KOMPONIST_WIND_RENDER_DIR") {
                h.render()
                    .unwrap()
                    .save(std::path::PathBuf::from(dir).join(format!("active-{side}{suffix}.png")))
                    .unwrap();
            }
            h.state_mut().dispatch(note(0));
        }
        // The shared tab keeps its index when the other tabs change.
        click(&mut h, Role::Tab, lang.wind_space());
        click(&mut h, Role::RadioButton, lang.wind_model_choice_0());
        h.get_by_role_and_label(Role::Slider, lang.wind_room());
        h.get_by_role_and_label(
            Role::Button,
            &lang.devices_part_menu_source(lang.wind_space(), lang.devices_part_none()),
        );
        click(&mut h, Role::RadioButton, lang.wind_view_bore());
        h.get_by_role_and_label(Role::Slider, lang.wind_ww_taper());
        click(&mut h, Role::Tab, lang.wind_view_bore());
        h.key_press(egui::Key::ArrowRight);
        h.run_steps(5);
        h.get_by_role_and_label(Role::Slider, lang.wind_room());
        click(&mut h, Role::Tab, lang.wind_view_exciter());
        crate::common::set_authored_param(h.state_mut(), device, "ww_exciter", 2.);
        h.run_steps(8);
        for control in [
            lang.wind_card_jet_length(),
            lang.wind_card_jet_offset(),
            lang.wind_coverage(),
            lang.wind_air(),
        ] {
            h.get_by_role_and_label(Role::Slider, control);
        }
        crate::common::set_authored_param(h.state_mut(), device, "ww_exciter", 0.);
        h.run_steps(8);
        capture_document_state(h.state_mut(), device, "woodwind");
        let original = author_base(h.state(), device, "vibrato");
        load(
            &mut h,
            &lang.devices_part_menu_source(lang.wind_instrument(), lang.wind_view_clarinet()),
            lang.wind_view_trumpet(),
        );
        capture_document_state(h.state_mut(), device, "trumpet");
        assert_authored_plain(h.state(), device, "model", 1.);
        assert_eq!(author_base(h.state(), device, "vibrato"), original);
        page(&mut h, device, 0);
        load(
            &mut h,
            &lang.devices_part_menu_source(lang.wind_player(), lang.devices_part_none()),
            lang.wind_jazz(),
        );
        capture_document_state(h.state_mut(), device, "jazz");
        assert_authored_plain(h.state(), device, "model", 1.);
        assert_authored_plain(h.state(), device, "vibrato", 28.);
        page(&mut h, device, 1);
        click(&mut h, Role::Tab, lang.wind_bell());
        h.state_mut().dispatch(Action::Edit(EditAction::Undo));
        step_until(h.state_mut(), "undo player only", |a| {
            (author_base(a, device, "vibrato") - original).abs() < 1e-5
        });
        assert_authored_plain(h.state(), device, "model", 1.);
        h.state_mut().dispatch(Action::Edit(EditAction::Undo));
        step_until(h.state_mut(), "undo instrument", |a| {
            author_base(a, device, "model") == 0.
        });
    }
    shots.unwrap();
}
fn load(h: &mut Harness<'_, App>, button: &str, item: &str) {
    click(h, Role::Button, button);
    let at = h
        .get_all_by_role(Role::MenuItemCheckBox)
        .chain(h.get_all_by_role(Role::MenuItem))
        .find(|n| n.accesskit_node().label().as_deref() == Some(item))
        .unwrap()
        .rect()
        .center();
    click_at(h, at);
    h.run_steps(8);
}
