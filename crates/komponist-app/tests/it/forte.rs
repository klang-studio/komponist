//! Both actions and the amplifier through the verified Forte bundle.
use crate::common::ui::{click_at, harness};
use crate::common::{assert_authored_plain, shipped_plugin, wait_for_layout};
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
    use komponist_plugin_api::signal_taps::{PIANO_FRAME, PianoActivity};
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
    crate::common::step_until(h.state_mut(), "Forte attack and open damper", |app| {
        let tap = app.engine().host().signal_tap(device, "action").unwrap();
        let mut frame = [0.; PIANO_FRAME];
        tap.samples()
            .read_latest(&mut frame)
            .and_then(|_| PianoActivity::decode(frame))
            .is_some_and(|p| p.attacks > 0 && p.velocity > 0. && p.open && p.energy > 0.)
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
            .get_by_role_and_label(Role::Button, lang.forte_reed_model())
            .rect()
            .center();
        click_at(&mut h, reed);
        h.run_steps(5);
        assert_authored_plain(h.state(), device, "model", 1.);
        h.get_by_role_and_label(Role::Slider, lang.forte_release());
        h.get_by_role_and_label(Role::Tab, lang.forte_reed());
        let pickup = h
            .get_by_role_and_label(Role::Button, lang.forte_pickup())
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
        for (label, dy) in [
            (lang.forte_upper_handle(), -5.),
            (lang.forte_lower_handle(), 5.),
        ] {
            let handle = h.get_by_role_and_label(Role::Button, label).rect().center();
            crate::common::ui::drag(&mut h, handle, handle + egui::vec2(8., dy));
            h.run_steps(4);
            assert!(crate::common::author_base(h.state(), device, "position") > 0.5);
            assert!(crate::common::author_base(h.state(), device, "distance") > 0.45);
            h.state_mut()
                .dispatch(Action::Edit(komponist_app::EditAction::Undo));
            h.run_steps(4);
            assert_authored_plain(h.state(), device, "position", 0.4);
            assert_authored_plain(
                h.state(),
                device,
                "distance",
                f64::from((0.5f32 - 0.38) / 0.38),
            );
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
