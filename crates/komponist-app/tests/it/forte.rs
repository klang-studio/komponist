//! Both actions and the amplifier through the verified Forte bundle.
use super::bundled_synth_ui::capture_document_state;
use crate::common::ui::{click_at, harness};
use crate::common::{
    assert_authored_plain, author_base, author_parameter, author_wire_value, shipped_plugin,
    step_until, wait_for_layout,
};
use egui::accesskit::Role;
use egui_kittest::kittest::Queryable as _;
use komponist_app::actions::{DropTarget, SelectMode, SelectionChange};
use komponist_app::ui_state::DockTab;
use komponist_app::{Action, App, PluginAction, UiAction};
use komponist_i18n::Lang;
use komponist_model::{DeviceId, Project};

const PLUGIN: &str = "org.klang-studio.komponist.forte";

fn app_with_forte(lang: Lang) -> Option<(App, DeviceId)> {
    let mut app = App::headless(Project::new("Forte")).with_lang(lang);
    let Some(plugin) = shipped_plugin(app.engine().host(), PLUGIN) else {
        assert!(
            std::env::var_os("KOMPONIST_REQUIRE_FIXTURES").is_none_or(|value| value != "1"),
            "required bundled fixture {PLUGIN} is missing from the catalog"
        );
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
fn audition_reaches_the_visible_mechanism_through_the_bundle() {
    use komponist_plugin_contract::signal_taps::{LIVE_VALUES_FRAME, LiveValues};
    let Some((app, device)) = app_with_forte(Lang::De) else {
        return;
    };
    let mut h = harness(app);
    h.run_steps(8);
    let button = h
        .get_by_role_and_label(Role::Button, Lang::De.forte_strike())
        .rect()
        .center();
    click_at(&mut h, button);
    // The action leaves its rest: every channel of the pose is 0 there.
    crate::common::step_until(h.state_mut(), "Forte's action moving", |app| {
        let tap = app.engine().host().signal_tap(device, "action").unwrap();
        let mut frame = [0.; LIVE_VALUES_FRAME];
        tap.samples()
            .read_latest(&mut frame)
            .and_then(|_| LiveValues::decode(&frame))
            .is_some_and(|pose| pose.0.iter().any(|value| *value != 0.))
    });
}

#[test]
fn action_selection_and_amp_follow_the_live_instrument() {
    let mut results = egui_kittest::SnapshotResults::new();
    for lang in [Lang::De, Lang::En] {
        let Some((app, device)) = app_with_forte(lang) else {
            return;
        };
        let mut h = harness(app);
        h.run_steps(8);
        let shot = |h: &mut egui_kittest::Harness<'_, App>, name: &str| {
            h.hover_at(egui::pos2(900., 300.));
            h.run_steps(30);
            let cpu = h
                .get_by_role_and_label(Role::Status, lang.transport_cpu())
                .rect();
            h.mask(cpu.expand(2.));
            let suffix = if lang == Lang::En { "-en" } else { "" };
            h.snapshot(format!("forte-{name}-1x{suffix}"));
        };
        shot(&mut h, "tine");
        h.get_by_role_and_label(Role::Slider, lang.forte_wood());
        let damper = h
            .get_by_role_and_label(Role::Tab, lang.forte_mute())
            .rect()
            .center();
        click_at(&mut h, damper);
        h.run_steps(3);
        h.get_by_role_and_label(Role::Slider, lang.forte_release());
        crate::common::ui::key(&mut h, egui::Key::ArrowRight);
        h.run_steps(3);
        h.get_by_role_and_label(Role::Slider, lang.forte_distance());
        crate::common::ui::key(&mut h, egui::Key::ArrowLeft);
        h.run_steps(3);
        let reed = h
            .get_by_role_and_label(Role::RadioButton, lang.forte_reed_model())
            .rect()
            .center();
        click_at(&mut h, reed);
        h.run_steps(5);
        assert_authored_plain(h.state(), device, "model", 1.);
        h.get_by_role_and_label(Role::Slider, lang.forte_release());
        h.get_by_role_and_label(Role::Tab, lang.forte_reed());
        // The label and the drawn part both select it; take the label, drawn last.
        let pickup = h
            .get_all_by_role_and_label(Role::RadioButton, lang.forte_pickup())
            .last()
            .unwrap()
            .rect()
            .center();
        click_at(&mut h, pickup);
        h.run_steps(4);
        let distance = h
            .get_by_role_and_label(Role::Slider, lang.forte_distance())
            .rect()
            .center();
        click_at(&mut h, distance);
        h.run_steps(4);
        assert_authored_plain(
            h.state(),
            device,
            "distance",
            f64::from((0.5f32 - 0.38) / 0.38),
        );
        shot(&mut h, "reed");
        // Each drag is one undo step once the plugin's snapshot of the edits
        // before it is in the document. After an undo, the plugin's snapshots
        // count as its echo for `ECHO_QUIET` and make no step, so the next
        // drag waits for that.
        let gap = f64::from((0.5f32 - 0.38) / 0.38);
        capture_document_state(h.state_mut(), device, "the distance click");
        for (label, dy) in [
            (lang.forte_upper_handle(), -5.),
            (lang.forte_lower_handle(), 5.),
        ] {
            for _ in 0..60 {
                if h.query_by_role_and_label(Role::Slider, label).is_some() {
                    break;
                }
                h.step();
            }
            let handle = h.get_by_role_and_label(Role::Slider, label).rect().center();
            crate::common::ui::drag(&mut h, handle, handle + egui::vec2(8., dy));
            h.run_steps(4);
            assert!(crate::common::author_base(h.state(), device, "position") > 0.5);
            assert!(crate::common::author_base(h.state(), device, "distance") > 0.45);
            capture_document_state(h.state_mut(), device, "the dragged plate");
            h.state_mut()
                .dispatch(Action::Edit(komponist_app::EditAction::Undo));
            let (position, distance) = (
                author_wire_value(
                    h.state(),
                    device,
                    author_parameter(h.state(), device, "position"),
                    0.4,
                ),
                author_wire_value(
                    h.state(),
                    device,
                    author_parameter(h.state(), device, "distance"),
                    gap,
                ),
            );
            step_until(h.state_mut(), "undo of the dragged plate", |app| {
                (author_base(app, device, "position") - position).abs() < 1e-6
                    && (author_base(app, device, "distance") - distance).abs() < 1e-6
            });
            std::thread::sleep(komponist_app::param_undo::ECHO_QUIET);
            h.run_steps(4);
        }
        let amp = h
            .get_by_role_and_label(Role::RadioButton, lang.forte_amp())
            .rect()
            .center();
        click_at(&mut h, amp);
        h.run_steps(4);
        let depth = h
            .get_by_role_and_label(Role::Slider, lang.forte_depth())
            .rect()
            .center();
        click_at(&mut h, depth);
        h.run_steps(4);
        assert_authored_plain(
            h.state(),
            device,
            "depth",
            f64::from((0.5f32 - 0.38) / 0.38),
        );
        shot(&mut h, "amp");
        h.get_by_role_and_label(Role::Button, lang.forte_strike());
        for label in [lang.forte_volume(), lang.forte_rate(), lang.forte_stereo()] {
            h.get_by_role_and_label(Role::Slider, label);
        }
        for (label, key) in [(lang.forte_drive(), "drive"), (lang.forte_tone(), "tone")] {
            let slider = h.get_by_role_and_label(Role::Slider, label).rect();
            click_at(&mut h, slider.center());
            h.run_steps(4);
            assert_authored_plain(h.state(), device, key, f64::from((0.5f32 - 0.38) / 0.38));
        }
        results.extend_harness(&mut h);
    }
    results.unwrap();
}

#[test]
fn upright_side_section_switches_its_parts_and_controls() {
    let mut results = egui_kittest::SnapshotResults::new();
    for lang in [Lang::De, Lang::En] {
        let Some((app, device)) = app_with_forte(lang) else {
            return;
        };
        let mut h = harness(app);
        h.run_steps(8);
        let upright = h
            .get_by_role_and_label(Role::RadioButton, lang.forte_upright_model())
            .rect()
            .center();
        click_at(&mut h, upright);
        h.run_steps(5);
        assert_authored_plain(h.state(), device, "model", 2.);
        for label in [
            lang.forte_hardness(),
            lang.forte_felt(),
            lang.forte_dynamics(),
            lang.forte_curve(),
        ] {
            h.get_by_role_and_label(Role::Slider, label);
        }
        h.hover_at(egui::pos2(900., 300.));
        h.run_steps(30);
        let cpu = h
            .get_by_role_and_label(Role::Status, lang.transport_cpu())
            .rect();
        h.mask(cpu.expand(2.));
        let suffix = if lang == Lang::En { "-en" } else { "" };
        h.snapshot(format!("forte-upright-1x{suffix}"));
        if lang == Lang::De {
            // Soft hammer with much felt: a faint head with a long felt line.
            for (label, key, end, plain) in [
                (lang.forte_hardness(), "hardness", 0.38, 0.),
                (lang.forte_felt(), "felt", 0.76, 1.),
            ] {
                let slider = h.get_by_role_and_label(Role::Slider, label).rect();
                click_at(
                    &mut h,
                    egui::pos2(slider.left() + end * slider.width(), slider.center().y),
                );
                h.run_steps(4);
                assert_authored_plain(h.state(), device, key, plain);
            }
            h.hover_at(egui::pos2(900., 300.));
            h.run_steps(30);
            // The CPU readout changes from run to run; a snapshot uses the masks set before it.
            let cpu = h
                .get_by_role_and_label(Role::Status, lang.transport_cpu())
                .rect();
            h.mask(cpu.expand(2.));
            h.snapshot("forte-upright-felt-1x");
        }
        // The drawing's parts select the matching tab.
        for (part, sliders) in [
            (
                lang.forte_strings(),
                [
                    lang.forte_decay(),
                    lang.forte_spread(),
                    lang.forte_stiffness(),
                    lang.forte_coupling(),
                ],
            ),
            (
                lang.forte_mute(),
                [
                    lang.forte_damper(),
                    lang.forte_release(),
                    lang.forte_noise(),
                    lang.forte_resonance(),
                ],
            ),
            (
                lang.forte_soundboard(),
                [
                    lang.forte_body(),
                    lang.forte_warmth(),
                    lang.forte_width(),
                    lang.forte_tail(),
                ],
            ),
        ] {
            let label = h
                .get_all_by_role_and_label(Role::RadioButton, part)
                .last()
                .unwrap()
                .rect()
                .center();
            click_at(&mut h, label);
            h.run_steps(3);
            h.get_by_role_and_label(Role::Tab, part);
            for slider in sliders {
                h.get_by_role_and_label(Role::Slider, slider);
            }
        }
        let width = h
            .get_by_role_and_label(Role::Slider, lang.forte_width())
            .rect()
            .center();
        click_at(&mut h, width);
        h.run_steps(4);
        assert_authored_plain(
            h.state(),
            device,
            "width",
            f64::from((0.5f32 - 0.38) / 0.38),
        );
        results.extend_harness(&mut h);
    }
    results.unwrap();
}

#[test]
fn the_plugin_window_moves_with_the_instrument_without_the_dock() {
    let Some((mut app, device)) = app_with_forte(Lang::De) else {
        return;
    };
    // The window alone shows Forte: the dock shows the editor.
    app.dispatch(Action::Ui(UiAction::SetDockTab(DockTab::Editor)));
    app.show_embedded_plugin_frames(true);
    let mut h = harness(app);
    h.state_mut()
        .dispatch(Action::Plugin(PluginAction::OpenWindow(device)));
    h.run_steps(8);
    assert!(
        h.state().plugin_frame(device).is_some(),
        "the window opened"
    );
    h.state_mut()
        .dispatch(Action::Plugin(PluginAction::AuditionNote {
            device,
            key: 60,
        }));
    let mut moved = false;
    for _ in 0..120 {
        h.step();
        if h.state()
            .plugin_frame(device)
            .is_some_and(|frame| frame.moving_canvases.iter().any(|key| key == "mechanism"))
        {
            moved = true;
            break;
        }
    }
    assert!(moved, "the window's mechanism got the strike's motion");
}

#[test]
fn a_bypassed_forte_still_shows_its_drawing() {
    let Some((mut app, device)) = app_with_forte(Lang::De) else {
        return;
    };
    // Bypassed before the dock ever drew it, as a project saved that way opens.
    app.dispatch(Action::Edit(komponist_app::EditAction::SetDeviceBypass {
        device,
        bypass: true,
    }));
    let mut h = harness(app);
    let mut drawn = false;
    for _ in 0..120 {
        h.step();
        if h.state().engine().host().device_display(device).is_some() {
            drawn = true;
            break;
        }
    }
    assert!(drawn, "the bypassed card asked for its display");
}
