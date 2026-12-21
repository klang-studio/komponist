//! Exercise the three instrument models through the staged CLAP in both languages.
use super::bundled_synth_ui::capture_document_state;
use crate::common::ui::{click_at, drag};
use crate::common::{assert_authored_plain, author_base, step_until};
use crate::common::{shipped_plugin, ui::harness, wait_for_layout};
use crate::snapshot_region::device_snapshot;
use egui::accesskit::Role;
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use komponist_app::EditAction;
use komponist_app::actions::{DropTarget, SelectMode, SelectionChange};
use komponist_app::ui_state::DockTab;
use komponist_app::{Action, App, PluginAction, UiAction};
use komponist_i18n::Lang;
use komponist_model::Project;
const PLUGIN: &str = "org.klang-studio.komponist.pick";
#[test]
fn instrument_panel() {
    let mut shots = egui_kittest::SnapshotResults::new();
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
        let suffix = if lang == Lang::En { "-en" } else { "" };
        crate::common::ui::run_until_ui(&mut h, "Pick model selector", |h| {
            h.query_by_role_and_label(Role::RadioButton, lang.pick_view_guitar())
                .is_some()
        });
        for (model, key, parts) in [
            (
                lang.pick_view_guitar(),
                "guitar",
                vec![lang.pick_body(), lang.pick_mic()],
            ),
            (
                lang.pick_model_choice_1(),
                "electric",
                vec![
                    lang.pick_view_pickup(),
                    lang.pick_amp(),
                    lang.pick_cabinet(),
                ],
            ),
            (
                lang.pick_model_choice_2(),
                "bass",
                vec![lang.pick_view_pickup(), lang.pick_output()],
            ),
        ] {
            click(&mut h, Role::RadioButton, model);
            for (part, label) in [
                lang.pick_view_play(),
                lang.pick_strings(),
                lang.pick_pluck(),
            ]
            .into_iter()
            .chain(parts)
            .enumerate()
            {
                click(&mut h, Role::Tab, label);
                h.hover_at(egui::pos2(800., 320.));
                h.run_steps(12);
                let shot = format!("pick-{key}-{part}-1x{suffix}");
                if let Some(dir) = std::env::var_os("KOMPONIST_PICK_RENDER_DIR") {
                    h.render()
                        .unwrap()
                        .save(std::path::PathBuf::from(dir).join(format!("{shot}.png")))
                        .unwrap();
                }
                shots.add(device_snapshot(&mut h, &shot));
            }
        }
        // A fretted note on a double course must reach the drawing once.
        click(&mut h, Role::RadioButton, lang.pick_view_guitar());
        crate::common::set_authored_param(h.state_mut(), device, "build", 2.);
        h.run_steps(10);
        let note = |velocity| {
            Action::Transport(komponist_app::actions::TransportAction::LiveNote {
                track: Some(track),
                key: 43,
                velocity,
            })
        };
        h.state_mut().dispatch(note(98));
        crate::common::ui::run_until_ui(&mut h, "low G on the paired E course", |h| {
            let tap = h
                .state()
                .engine()
                .host()
                .signal_tap(device, "performance")
                .unwrap();
            let mut pose = [0.; 16];
            tap.samples().read_latest(&mut pose).is_some()
                && pose[0] == 4.
                && pose[6] > 0.
                && pose[12] == 1.
        });
        let fretted = format!("{} E, {} 3", lang.pick_view_string(), lang.pick_view_fret());
        crate::common::ui::run_until_ui(&mut h, "accessible fret on the paired course", |h| {
            h.query_by_role_and_label(Role::Label, &fretted).is_some()
        });
        h.run_steps(3);
        if let Some(dir) = std::env::var_os("KOMPONIST_PICK_RENDER_DIR") {
            h.render()
                .unwrap()
                .save(std::path::PathBuf::from(dir).join(format!("active{suffix}.png")))
                .unwrap();
        }
        h.state_mut().dispatch(note(0));
        click(&mut h, Role::Tab, lang.pick_view_play());
        click(&mut h, Role::CheckBox, lang.pick_view_enabled());
        assert_authored_plain(h.state(), device, "capo_on", 1.);
        click(&mut h, Role::CheckBox, lang.pick_open_strings());
        assert_authored_plain(h.state(), device, "open_strings", 0.);
        click(&mut h, Role::CheckBox, lang.pick_open_strings());
        for (id, label) in [("point", lang.pick_point()), ("capo", lang.pick_capo())] {
            let original = author_base(h.state(), device, id);
            let at = h.get_by_role_and_label(Role::Slider, label).rect().center();
            drag(&mut h, at, at + egui::vec2(36., 0.));
            h.run_steps(10);
            assert_ne!(author_base(h.state(), device, id), original);
            h.state_mut().dispatch(Action::Edit(EditAction::Undo));
            step_until(h.state_mut(), "undo one drag", |app| {
                (author_base(app, device, id) - original).abs() < 1e-5
            });
            h.run_steps(6);
        }
        click(&mut h, Role::CheckBox, lang.pick_view_enabled());
        crate::common::set_authored_param(h.state_mut(), device, "build", 1.);
        h.run_steps(10);
        capture_document_state(h.state_mut(), device, "steel");
        let original = author_base(h.state(), device, "pluck");
        let source = h
            .get_all_by_role(Role::Button)
            .filter_map(|node| node.accesskit_node().label())
            .find(|s| s.starts_with(&lang.devices_part_menu_source(lang.pick_playing(), "")))
            .unwrap();
        load(&mut h, &source, "Bossa");
        capture_document_state(h.state_mut(), device, "bossa");
        assert_authored_plain(h.state(), device, "build", 1.);
        assert_authored_plain(h.state(), device, "pluck", 0.);
        h.state_mut().dispatch(Action::Edit(EditAction::Undo));
        step_until(h.state_mut(), "undo Bossa playing settings", |app| {
            author_base(app, device, "pluck") == original
        });
    }
    shots.unwrap();
}
fn click(h: &mut Harness<'_, App>, role: Role, label: &str) {
    let pos = h.get_by_role_and_label(role, label).rect().center();
    click_at(h, pos);
    h.run_steps(5);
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
    use komponist_app::showcase::pick;
    use komponist_model::{ClipContent, Tick};
    let track = |name: &str| demo.tracks.iter().find(|t| t.name == name).unwrap();
    let phrase = |name: &str| {
        let t = track(name);
        assert_eq!(t.channel.devices[0].plugin.id, PLUGIN);
        let ClipContent::Midi(midi) = &t.clips[0].content else {
            panic!("expected MIDI on {name}")
        };
        &midi.active().notes
    };
    let notes = phrase(pick::TRACK);
    assert!(notes.iter().any(|n| n.start == Tick::ZERO && n.pitch == 40));
    for step in [6, 12, 16, 22, 28, 30] {
        assert_eq!(
            notes
                .iter()
                .filter(|n| n.start == Tick::from_steps(step))
                .count(),
            4
        );
    }
    for (name, muted, normal) in [(pick::TRACK, 6, 12), (pick::FUNK, 7, 11)] {
        for (step, key) in [(muted, 14), (normal, 12)] {
            let at = Tick::from_steps(step);
            assert!(
                phrase(name)
                    .iter()
                    .any(|n| n.pitch == key && n.start + n.length == at)
            );
            assert!(phrase(name).iter().any(|n| n.pitch >= 40 && n.start == at));
        }
    }
    let bass = phrase(pick::BASS);
    let e = bass
        .iter()
        .find(|n| n.pitch == 28 && n.start == Tick::from_steps(4))
        .unwrap();
    let g = bass
        .iter()
        .find(|n| n.pitch == 31 && n.start == Tick::from_steps(6))
        .unwrap();
    assert!(e.start + e.length > g.start);
    let steel = track(pick::TRACK).channel.devices[0].id;
    let bass = track(pick::BASS).channel.devices[0].id;
    let mut app = crate::common::app_with(demo, host);
    for id in [steel, bass] {
        wait_for_layout(&mut app, id);
    }
    assert_authored_plain(&app, steel, "strum", 1.);
    assert_authored_plain(&app, steel, "window", 0.);
    assert_authored_plain(&app, steel, "direction", 0.);
    assert_authored_plain(&app, steel, "muted", 0.24);
    assert_authored_plain(&app, bass, "legato", 1.);
    app.shutdown();
}
