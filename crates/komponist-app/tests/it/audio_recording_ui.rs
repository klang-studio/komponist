//! Recording controls use null capture and synthetic inventory; never enumerate real hardware.

use crate::common::ui::{run_until, run_until_ui};
use crate::snapshot_region::{
    Frame, arrangement_area, dialog_snapshot, inspector_snapshot, popup_snapshot,
};
use komponist_app::dialogs::new_track::first_unused_input;
use komponist_app::meters::Meters;
use komponist_app::ui_state::StatusKind;
use komponist_app::{Action, App, EditAction};
use komponist_model::edits::{self, ExclusiveFlag, NewAudioTrack, NewBus, TrackProp};
use komponist_model::{
    AudioFile, AudioInput, AudioTake, ClipContent, HardwareInput, MonitorMode, Project, Tick,
    TrackOutput,
};

fn audio(input: AudioInput) -> (Project, komponist_model::TrackId) {
    edits::add_audio_track(
        &Project::new("Recording"),
        NewAudioTrack {
            input,
            ..Default::default()
        },
    )
    .unwrap()
}

#[test]
fn arm_refuses_missing_and_unavailable_inputs_without_disarming_other_tracks() {
    for input in [
        AudioInput::None,
        AudioInput::Hardware(HardwareInput {
            first: 7,
            stereo: true,
        }),
    ] {
        let (p, armed) = audio(AudioInput::None);
        let p = edits::set_track_prop(&p, &[armed], TrackProp::Arm(true)).unwrap();
        let (p, target) = edits::add_audio_track(
            &p,
            NewAudioTrack {
                input,
                ..Default::default()
            },
        )
        .unwrap();
        let mut app = App::headless(p);
        app.dispatch(Action::Edit(EditAction::SetExclusive {
            track: target,
            flag: ExclusiveFlag::Arm,
        }));
        assert!(app.project().track(armed).unwrap().arm);
        assert!(!app.project().track(target).unwrap().arm);
        assert_eq!(app.ui().status.as_ref().unwrap().kind, StatusKind::Problem);
        app.dispatch(Action::Edit(EditAction::SetTrackProp {
            tracks: vec![target],
            prop: TrackProp::Arm(true),
        }));
        assert!(!app.project().track(target).unwrap().arm);
    }
}

#[test]
fn synthetic_input_arms_and_first_unused_mono_skips_both_stereo_channels() {
    let (p, track) = audio(AudioInput::Hardware(HardwareInput {
        first: 0,
        stereo: true,
    }));
    assert_eq!(
        first_unused_input(&p, 4),
        AudioInput::Hardware(HardwareInput {
            first: 2,
            stereo: false
        })
    );
    assert_eq!(first_unused_input(&p, 2), AudioInput::None);
    let mut app = App::headless(p);
    let _source = app.engine_mut().set_test_audio_input(2, 48_000).unwrap();
    app.dispatch(Action::Edit(EditAction::SetTrackProp {
        tracks: vec![track],
        prop: TrackProp::Arm(true),
    }));
    assert!(app.project().track(track).unwrap().arm);
}

#[test]
fn bus_record_creates_an_armed_track_outside_the_group_with_one_undo() {
    let (p, member) = audio(AudioInput::None);
    let (p, bus) = edits::add_bus(&p, NewBus::group(vec![member])).unwrap();
    let original = p.clone();
    let mut app = App::headless(p);
    app.dispatch(Action::Edit(EditAction::RecordBus(bus)));
    let created = app
        .project()
        .tracks
        .iter()
        .find(|t| t.id != member && t.id != bus)
        .unwrap();
    assert!(created.is_audio() && created.arm);
    assert_eq!(created.audio.input, AudioInput::Bus(bus));
    assert_eq!(created.audio.monitor, MonitorMode::Off);
    assert_eq!(created.output, TrackOutput::Master);
    assert!(komponist_model::routing::group_ancestors(app.project(), created.id).is_empty());
    let order: Vec<_> = app.project().tracks.iter().map(|t| t.id).collect();
    assert_eq!(order, [bus, member, created.id]);
    app.dispatch(Action::Edit(EditAction::Undo));
    assert_eq!(**app.project(), original);
}

#[test]
fn take_actions_preserve_shared_properties_and_are_undoable() {
    let (p, track) = audio(AudioInput::None);
    let file = AudioFile::new(
        std::path::Path::new("/missing/recording.wav"),
        None,
        48_000,
        96_000,
        1,
    );
    let (p, clip) = edits::add_clip(
        &p,
        track,
        edits::NewClip {
            name: "Passes".into(),
            start: Tick::ZERO,
            length: Tick(960),
            content: edits::NewClipContent::Audio {
                file: file.clone(),
                offset: 0,
            },
        },
    )
    .unwrap();
    let (mut p, _) = edits::add_audio_take(
        &p,
        clip,
        AudioTake {
            name: "Second".into(),
            file,
            offset: 48,
        },
    )
    .unwrap();
    let track = std::sync::Arc::make_mut(&mut p.tracks[0]);
    let clip_data = std::sync::Arc::make_mut(&mut track.clips[0]);
    let ClipContent::Audio(a) = &mut clip_data.content else {
        panic!("audio")
    };
    a.gain_db = -4.0;
    a.fade_in = Tick(24);
    a.fade_out = Tick(48);
    let mut app = App::headless(p);
    app.dispatch(Action::Edit(EditAction::SelectAudioTake { clip, take: 0 }));
    app.dispatch(Action::Edit(EditAction::RenameAudioTake {
        clip,
        take: 1,
        name: "Final".into(),
    }));
    app.dispatch(Action::Edit(EditAction::RemoveAudioTake { clip, take: 1 }));
    let ClipContent::Audio(a) = &app.project().tracks[0].clips[0].content else {
        panic!("audio")
    };
    assert_eq!(a.takes.len(), 1);
    assert_eq!(a.gain_db, -4.0);
    assert_eq!((a.fade_in, a.fade_out), (Tick(24), Tick(48)));
    app.dispatch(Action::Edit(EditAction::Undo));
    let ClipContent::Audio(a) = &app.project().tracks[0].clips[0].content else {
        panic!("audio")
    };
    assert_eq!(a.takes[1].name, "Final");
}

#[test]
fn input_meter_is_drained_once_and_shared_by_all_views() {
    let (p, track) = audio(AudioInput::None);
    let mut app = App::headless(p);
    app.engine_mut().hold_engine().unwrap();
    app.step();
    let meter = app.engine().track_meter(track).unwrap();
    meter.record_input(0.5, 0.25);
    let mut meters = Meters::new();
    meters.update(app.engine(), 1.0);
    let first = meters.input(track).unwrap().level_db(0);
    assert!((first + 6.0206).abs() < 0.01);
    assert_eq!(meter.take_input(), (0.0, 0.0));
    assert_eq!(meters.input(track).unwrap().level_db(0), first);
    assert_eq!(meters.input(track).unwrap().level_db(0), first);
    assert!(meters.track(track).unwrap().level_db(0) < first);
}

use egui::accesskit::Role;
use egui::vec2;
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use egui_kittest::{Harness, SnapshotOptions, SnapshotResults};
use komponist_app::actions::{SelectMode, SelectionChange, SettingsAction, UiAction};
use komponist_app::audio_settings::AudioDevices;
use komponist_app::dialogs::settings;
use komponist_i18n::Lang;

struct CaptureDevices(Vec<komponist_audio::InputDeviceInfo>);
impl AudioDevices for CaptureDevices {
    fn hosts(&self) -> Vec<komponist_audio::HostKind> {
        vec![komponist_audio::HostKind::Null]
    }
    fn devices(&self, _: komponist_audio::HostKind) -> Vec<komponist_audio::DeviceInfo> {
        vec![]
    }
    fn input_devices(&self, _: komponist_audio::HostKind) -> Vec<komponist_audio::InputDeviceInfo> {
        self.0.clone()
    }
}
fn harness(mut app: App) -> Harness<'static, App> {
    // The inspector with the browser folded, as this view was laid out.
    app.ui_mut().layout.inspector = true;
    app.ui_mut().layout.sidebar = None;
    let snapshots = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/snapshots");
    let mut h = komponist_ui::snapshot::builder::<App>(1.0)
        .with_size(vec2(1280.0, 800.0))
        .with_options(SnapshotOptions::new().output_path(snapshots))
        .with_max_steps(64)
        .build_ui_state(|ui, app: &mut App| app.show(ui), app);
    h.run_steps(3);
    h
}
fn mask_paths(h: &mut Harness<'_, App>) {
    let paths: Vec<_> = h
        .query_all_by_role(Role::Label)
        .filter(|node| {
            let access = node.accesskit_node();
            access
                .value()
                .is_some_and(|value| value.starts_with('/') || value.contains(":\\"))
                || access
                    .label()
                    .is_some_and(|label| label.starts_with('/') || label.contains(":\\"))
        })
        .map(|node| node.rect())
        .collect();
    for rect in paths {
        h.mask(rect);
    }
}

fn live_snapshot(h: &mut Harness<'_, App>, results: &mut SnapshotResults, lang: Lang) {
    // Keep the live recording across transport, track, inspector, waveform and status bar.
    mask_paths(h);
    if let Some(cpu) = h.query_by_role_and_label(Role::Status, lang.transport_cpu()) {
        h.mask(cpu.rect().expand(2.0));
    }
    h.snapshot(format!(
        "audio-recording-live-inspector{}-1x",
        if lang == Lang::En { "-en" } else { "" }
    ));
    results.extend_harness(h);
}

#[test]
fn input_chooser_monitoring_bus_record_and_capture_settings_in_both_languages() {
    let mut results = SnapshotResults::new();
    for lang in [Lang::De, Lang::En] {
        let (p, track) = audio(AudioInput::Hardware(HardwareInput {
            first: 0,
            stereo: false,
        }));
        let p = edits::set_track_prop(&p, &[track], TrackProp::Name("Voice".into())).unwrap();
        let p =
            edits::set_track_prop(&p, &[track], TrackProp::MonitorMode(MonitorMode::Auto)).unwrap();
        let p = edits::set_track_prop(&p, &[track], TrackProp::Arm(true)).unwrap();
        let (p, bus) = edits::add_bus(
            &p,
            NewBus {
                name: Some("Loop Bus".into()),
                ..NewBus::group(vec![track])
            },
        )
        .unwrap();
        let mut app = App::headless(p)
            .with_lang(lang)
            .with_settings_plugin_rows(Vec::new())
            .with_audio_devices(Box::new(CaptureDevices(vec![
                komponist_audio::InputDeviceInfo {
                    id: Some(komponist_audio::DeviceId("test:capture".into())),
                    name: "Test Capture".into(),
                    channels: 4,
                    is_default: true,
                    sample_rate: 48_000,
                },
            ])));
        let _source = app.engine_mut().set_test_audio_input(4, 48_000).unwrap();
        app.dispatch(Action::Ui(UiAction::Select(SelectionChange::Tracks {
            tracks: vec![track],
            mode: SelectMode::Replace,
        })));
        let mut h = harness(app);
        h.set_size(vec2(1440.0, 800.0));
        h.run_steps(3);
        let input_name = lang.audio_input_tip(lang.audio_input_mono(1));
        let input = h
            .get_all_by_role_and_label(Role::Button, &input_name)
            .find(|node| {
                node.accesskit_node()
                    .description()
                    .is_some_and(|description| {
                        description.starts_with(
                            &lang.arrangement_audio_input_armed(lang.audio_input_mono(1)),
                        )
                    })
            })
            .expect("the arrangement input line exposes its armed state");
        let input_rect = input.rect();
        input.click();
        h.run_steps(3);
        let suffix = if lang == Lang::En { "-en" } else { "" };
        run_until_ui(&mut h, "the input in the list", |h| {
            h.query_by_role_and_label(Role::MenuItem, "Test Capture")
                .is_some()
        });
        h.get_by_role_and_label(Role::MenuItem, "Test Capture");
        h.run_steps(4);
        results.add(popup_snapshot(
            &mut h,
            &format!("audio-recording-input-channels{suffix}-1x"),
            input_rect,
        ));
        h.get_by_role_and_label(Role::MenuItem, lang.audio_input_section_bus())
            .click();
        h.run_steps(2);
        let blocked = format!("Loop Bus · {}", lang.audio_input_loop());
        assert!(
            h.get_by_role_and_label(Role::MenuItem, &blocked)
                .accesskit_node()
                .is_disabled()
        );
        results.add(popup_snapshot(
            &mut h,
            &format!("audio-recording-input-loop{suffix}-1x"),
            input_rect,
        ));
        h.key_press(egui::Key::Escape);
        h.run_steps(2);
        let monitor = h
            .get_all_by_role(Role::Button)
            .find(|node| node.accesskit_node().value().as_deref() == Some(lang.ui_monitor_auto()))
            .expect("Auto monitoring control");
        assert!(
            monitor
                .accesskit_node()
                .description()
                .unwrap()
                .contains(lang.audio_monitor_auto_armed())
        );
        monitor.click();
        h.run_steps(2);
        assert_eq!(
            h.state().project().track(track).unwrap().audio.monitor,
            MonitorMode::Off
        );
        let control = h
            .get_all_by_role(Role::Button)
            .find(|node| node.accesskit_node().value().as_deref() == Some(lang.ui_monitor_off()))
            .unwrap();
        control.click();
        h.run_steps(2);
        assert_eq!(
            h.state().project().track(track).unwrap().audio.monitor,
            MonitorMode::On
        );
        h.get_all_by_role(Role::Button)
            .find(|node| node.accesskit_node().value().as_deref() == Some(lang.ui_monitor_on()))
            .unwrap()
            .click_secondary();
        h.run_steps(2);
        h.get_by_role_and_label(Role::MenuItemCheckBox, lang.ui_monitor_menu_auto())
            .click();
        h.run_steps(2);
        assert_eq!(
            h.state().project().track(track).unwrap().audio.monitor,
            MonitorMode::Auto
        );
        let area = arrangement_area(&h);
        let geometry = komponist_app::views::arrangement::geometry::Geometry::new(
            area,
            h.state().project(),
            &h.state().ui().arrangement,
        );
        let headers = egui::Rect::from_x_y_ranges(geometry.header_x, area.y_range());
        assert!(headers.contains_rect(input_rect));
        results.add(Frame::capture(&mut h).compare(
            &format!("audio-recording-header{suffix}-1x"),
            headers,
            0.0,
        ));
        h.state_mut().dispatch(Action::Ui(UiAction::ToggleMixer));
        h.run_steps(3);
        let strip = lang.routing_bus_strip("Loop Bus");
        let button = h
            .get_by_role_and_label(Role::Group, &strip)
            .get_by_role_and_label(Role::Button, "Loop Bus");
        let bus_trigger = button.rect();
        button.click_secondary();
        h.run_steps(2);
        h.get_by_role_and_label(Role::MenuItem, lang.routing_record_bus());
        results.add(popup_snapshot(
            &mut h,
            &format!("audio-recording-mixer{suffix}-1x"),
            bus_trigger,
        ));
        h.key_press(egui::Key::Escape);
        h.run_steps(2);
        h.state_mut().dispatch(Action::Ui(UiAction::OpenSettings(
            komponist_app::ui_state::SettingsSection::Audio,
        )));
        h.run_steps(4);
        h.get_by_role_and_label(Role::ComboBox, lang.settings_input_device());
        h.get_by_role_and_label(Role::RadioButton, lang.settings_capture_pcm24());
        results.add(dialog_snapshot(
            &mut h,
            &format!("audio-recording-settings{suffix}-1x"),
        ));
        assert!(h.state().project().track(bus).unwrap().is_bus());
    }
    results.unwrap();
}

#[test]
fn capture_device_choices_distinguish_disabled_default_and_disconnected() {
    let (entries, index) = settings::input_entries(Lang::En, &[], None);
    assert_eq!(index, 0);
    assert!(entries[0].config.is_none());
    assert_eq!(entries[1].config, Some(Default::default()));
    let missing = komponist_audio::InputConfig {
        device: Some("Disconnected".into()),
        device_id: None,
    };
    let (entries, index) = settings::input_entries(Lang::En, &[], Some(&missing));
    assert_eq!(entries[index].config, Some(missing));
    assert!(entries[index].label.contains("Disconnected"));
}

#[test]
fn reselecting_the_same_input_retries_saving_settings() {
    use komponist_app::settings::Settings;
    use komponist_audio::{DeviceId, HostKind, InputConfig};
    use komponist_model::Document;
    use komponist_session::engine_sync::EngineSync;

    let dir = crate::export::scratch("capture-settings-write");
    let path = dir.join("settings.json");
    let previous = InputConfig {
        device: Some("Previous capture input".into()),
        device_id: Some(DeviceId("fake:previous".into())),
    };
    let other = InputConfig {
        device: Some("New capture input".into()),
        device_id: Some(DeviceId("fake:new".into())),
    };
    let mut settings = Settings::default();
    settings.audio.host = HostKind::Null;
    settings.audio_input = Some(previous.clone());
    settings.save(&path).unwrap();
    // A directory at the destination blocks promotion while preserving the previous file.
    let previous_file = path.with_extension("backup");
    std::fs::rename(&path, &previous_file).unwrap();
    std::fs::create_dir(&path).unwrap();
    let engine = EngineSync::null(Box::new(
        komponist_session::device_host::PluginHost::headless_fixture(),
    ));
    let (project, _) = audio(AudioInput::None);
    let mut app = App::new(Document::new(project), engine, settings, Some(path.clone()));
    let choose = || Action::Settings(SettingsAction::SetAudioInput(Some(other.clone())));
    app.dispatch(choose());
    assert_eq!(app.settings().audio_input, Some(other.clone()));
    assert_eq!(
        Settings::load(&previous_file).unwrap().audio_input,
        Some(previous)
    );
    std::fs::remove_dir(&path).unwrap();
    std::fs::rename(previous_file, &path).unwrap();
    app.dispatch(choose());
    assert_eq!(Settings::load(&path).unwrap().audio_input, Some(other));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn failed_track_input_selection_keeps_the_previous_route_and_device() {
    use komponist_app::settings::Settings;
    use komponist_audio::{DeviceId, HostKind, InputConfig, StreamConfig};
    use komponist_model::Document;
    use komponist_session::engine_sync::EngineSync;

    let dir = crate::export::scratch("capture-settings-rollback");
    let path = dir.join("settings.json");
    let config = |name: &str| InputConfig {
        device: Some(name.into()),
        device_id: Some(DeviceId(format!("test:{name}"))),
    };
    let previous = config("previous");
    let attempted = config("failed");
    let mut settings = Settings::default();
    settings.audio.host = HostKind::Null;
    settings.audio_input = Some(previous.clone());
    settings.save(&path).unwrap();

    let mut engine = EngineSync::null(Box::new(
        komponist_session::device_host::PluginHost::headless_fixture(),
    ));
    engine.set_audio_input(Some(previous.clone())).unwrap();
    // Reject the stream launch without asking a hardware backend to open a device.
    assert!(
        engine
            .set_audio(&StreamConfig {
                sample_rate: 0,
                ..settings.audio.clone()
            })
            .is_err()
    );
    let old_route = AudioInput::Hardware(HardwareInput {
        first: 0,
        stereo: false,
    });
    let new_route = AudioInput::Hardware(HardwareInput {
        first: 1,
        stereo: false,
    });
    let (project, track) = audio(old_route);
    let mut app = App::new(Document::new(project), engine, settings, Some(path.clone()));
    app.dispatch(Action::Settings(SettingsAction::ChooseTrackAudioInput {
        track,
        input: new_route,
        device: attempted.clone(),
    }));
    assert_eq!(app.project().track(track).unwrap().audio.input, old_route);
    assert_eq!(app.engine().audio_input_config(), Some(&previous));
    assert_eq!(app.settings().audio_input, Some(previous.clone()));
    assert_eq!(Settings::load(&path).unwrap().audio_input, Some(previous));

    app.dispatch(Action::Settings(SettingsAction::SetAudioInput(Some(
        attempted.clone(),
    ))));
    assert_eq!(app.engine().audio_input_config(), Some(&attempted));
    assert_eq!(Settings::load(&path).unwrap().audio_input, Some(attempted));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn track_input_choice_validates_the_open_streams_channel_count() {
    use komponist_audio::{AudioState, DeviceId, InputConfig};

    let config = InputConfig {
        device: Some("Two-channel input".into()),
        device_id: Some(DeviceId("mock:capture".into())),
    };
    let initial = AudioInput::Hardware(HardwareInput {
        first: 0,
        stereo: false,
    });
    let (project, track) = audio(initial);
    let mut app = App::headless(project);
    app.dispatch(Action::Settings(SettingsAction::SetAudioInput(Some(
        config.clone(),
    ))));
    let _source = app.engine_mut().set_test_audio_input(2, 48_000).unwrap();
    let choose = |input| {
        Action::Settings(SettingsAction::ChooseTrackAudioInput {
            track,
            input: AudioInput::Hardware(input),
            device: config.clone(),
        })
    };

    // A stale four-channel inventory may still have offered stereo channels three and four.
    app.dispatch(choose(HardwareInput {
        first: 2,
        stereo: true,
    }));
    assert_eq!(app.project().track(track).unwrap().audio.input, initial);
    assert_eq!(app.settings().audio_input.as_ref(), Some(&config));
    assert_eq!(app.engine().audio_input_config(), Some(&config));
    assert_eq!(app.engine().audio_input_channels(), 2);
    assert!(matches!(
        app.engine().audio_state(),
        AudioState::Running { .. }
    ));

    let stereo = HardwareInput {
        first: 0,
        stereo: true,
    };
    app.dispatch(choose(stereo));
    assert_eq!(
        app.project().track(track).unwrap().audio.input,
        AudioInput::Hardware(stereo)
    );
}

#[test]
fn pipewire_capture_and_monitor_keep_distinct_labels_and_selections() {
    use komponist_audio::{DeviceId, InputConfig, InputDeviceInfo};

    let name = "Hotone MP80";
    let devices: Vec<_> = [
        "pipewire:alsa_output.usb-Hotone-MP80.analog-stereo",
        "pipewire:alsa_input.usb-Hotone-MP80.analog-stereo",
    ]
    .into_iter()
    .enumerate()
    .map(|(index, id)| InputDeviceInfo {
        id: Some(DeviceId(id.into())),
        name: name.into(),
        channels: 2,
        is_default: index == 0,
        sample_rate: 48_000,
    })
    .collect();
    let source = InputConfig {
        device: Some(name.into()),
        device_id: devices[1].id.clone(),
    };
    let legacy = InputConfig {
        device: source.device.clone(),
        device_id: None,
    };
    assert_eq!(source.device_index(&devices), Some(1));
    assert_eq!(source.device_index(&devices[..1]), None);
    assert_eq!(legacy.device_index(&devices), None);
    assert_eq!(legacy.device_index(&devices[1..]), Some(0));
    assert_eq!(InputConfig::default().device_index(&devices), Some(0));

    for (lang, monitor_label, source_label) in [
        (
            Lang::De,
            "Ausgabe-Monitor: Hotone MP80",
            "Eingang: Hotone MP80",
        ),
        (
            Lang::En,
            "Output monitor: Hotone MP80",
            "Input: Hotone MP80",
        ),
    ] {
        let (entries, selected) = settings::input_entries(lang, &devices, Some(&source));
        assert_eq!(entries.len(), 4);
        assert_eq!(selected, 3);
        assert_eq!(entries[2].label, monitor_label);
        assert_eq!(entries[2].config.as_ref().unwrap().device_id, devices[0].id);
        assert_eq!(entries[3].label, source_label);
        assert_eq!(entries[3].config, Some(source.clone()));

        let (p, track) = audio(AudioInput::Hardware(HardwareInput {
            first: 0,
            stereo: false,
        }));
        let mut app = App::headless(p)
            .with_lang(lang)
            .with_audio_devices(Box::new(CaptureDevices(devices.clone())));
        app.dispatch(Action::Settings(SettingsAction::SetAudioInput(Some(
            source.clone(),
        ))));
        let _input = app.engine_mut().set_test_audio_input(2, 48_000).unwrap();
        app.dispatch(Action::Ui(UiAction::Select(SelectionChange::Tracks {
            tracks: vec![track],
            mode: SelectMode::Replace,
        })));
        let mut h = harness(app);
        let label = lang.audio_input_tip(lang.audio_input_mono(1));
        h.get_all_by_role_and_label(Role::Button, &label)
            .next()
            .unwrap()
            .click();
        h.run_steps(3);
        run_until_ui(&mut h, "the input in the list", |h| {
            h.query_by_role_and_label(Role::MenuItem, source_label)
                .is_some()
        });
        h.get_by_role_and_label(Role::MenuItem, monitor_label);
        assert_eq!(
            h.get_by_role_and_label(Role::MenuItem, source_label)
                .accesskit_node()
                .is_selected(),
            Some(true)
        );
        h.key_press(egui::Key::Escape);
        h.run_steps(2);

        h.state_mut().dispatch(Action::Ui(UiAction::OpenSettings(
            komponist_app::ui_state::SettingsSection::Audio,
        )));
        h.run_steps(4);
        h.get_by_role_and_label(Role::ComboBox, lang.settings_input_device())
            .click();
        h.run_steps(3);
        run_until_ui(&mut h, "the input in the list", |h| {
            h.query_by_role_and_label(Role::ListBoxOption, source_label)
                .is_some()
        });
        h.get_by_role_and_label(Role::ListBoxOption, monitor_label);
        h.get_by_role_and_label(Role::ListBoxOption, source_label);
    }
}

#[test]
fn take_rows_expose_selection_duration_and_delete_in_both_languages() {
    let dir = crate::export::scratch("recording-ui-takes");
    let path = dir.join("take.wav");
    let mut writer = hound::WavWriter::create(
        &path,
        hound::WavSpec {
            channels: 1,
            sample_rate: 48_000,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        },
    )
    .unwrap();
    for n in 0..96_000 {
        writer
            .write_sample((12_000.0 * (n as f32 * 0.08).sin()) as i16)
            .unwrap();
    }
    writer.finalize().unwrap();
    let file = AudioFile::new(&path, None, 96_000, 48_000, 1);
    let (p, track) = audio(AudioInput::None);
    let (p, clip) = edits::add_clip(
        &p,
        track,
        edits::NewClip {
            name: "Recorded loop".into(),
            start: Tick::ZERO,
            length: Tick(960),
            content: edits::NewClipContent::Audio {
                file: file.clone(),
                offset: 0,
            },
        },
    )
    .unwrap();
    let (p, _) = edits::add_audio_take(
        &p,
        clip,
        AudioTake {
            name: "Second pass".into(),
            file,
            offset: 0,
        },
    )
    .unwrap();
    let mut results = SnapshotResults::new();
    for lang in [Lang::De, Lang::En] {
        let mut app = App::headless(p.clone()).with_lang(lang);
        app.dispatch(Action::Ui(UiAction::Select(SelectionChange::Clips {
            clips: vec![clip],
            mode: SelectMode::Replace,
        })));
        let mut h = harness(app);
        let first = lang.inspector_take(1);
        let first_node = h.get_by_role_and_label(Role::RadioButton, &first);
        assert_eq!(
            first_node.accesskit_node().description().as_deref(),
            Some("00:02")
        );
        assert_eq!(
            h.get_by_role_and_label(Role::RadioButton, "Second pass")
                .accesskit_node()
                .toggled(),
            Some(egui::accesskit::Toggled::True)
        );
        first_node.click();
        h.run_steps(3);
        let ClipContent::Audio(audio) = &h.state().project().tracks[0].clips[0].content else {
            panic!("audio")
        };
        assert_eq!(audio.active_take, 0);
        // A fixed sleep can capture empty take/arranger waves when the shared peak worker
        // is busy with other parallel tests. Wait for the actual source state, then paint it.
        let pooled = komponist_audiofile::FilePool::global().open(&path).unwrap();
        run_until(&mut h, "the take waveform", |_| {
            matches!(
                pooled.peaks_state(),
                komponist_audiofile::PeakState::Ready(_)
            )
        });
        h.run_steps(3);
        // Keep the accessible path while masking the process-specific directory.
        if let Some(path) = h.query_by_role_and_label(Role::Label, lang.audio_file_path()) {
            h.mask(path.rect());
        }
        let take = h.get_by_role_and_label(Role::RadioButton, &first);
        assert!(
            take.is_focused(),
            "{lang:?}: a pointer click retains take focus"
        );
        let expected = komponist_ui::px::snap_rect(
            take.rect().expand(komponist_tokens::focus::OFFSET),
            h.ctx.pixels_per_point(),
        );
        let has_ring = |h: &Harness<'_, App>| {
            h.output().shapes.iter().any(|clipped| {
                matches!(&clipped.shape, egui::Shape::Rect(shape) if shape.rect == expected
                    && shape.stroke.color == komponist_tokens::egui_support::color32(
                        komponist_tokens::focus::OUTLINE_COLOR))
            })
        };
        assert!(!has_ring(&h), "{lang:?}: pointer focus has no outline");
        h.key_press(egui::Key::F12);
        h.run_steps(3);
        assert!(has_ring(&h), "{lang:?}: keyboard focus has an outline");
        mask_paths(&mut h);
        let suffix = if lang == Lang::En { "-en" } else { "" };
        results.add(inspector_snapshot(
            &mut h,
            &format!("audio-recording-takes{suffix}-1x"),
        ));
        h.key_press(egui::Key::Delete);
        h.run_steps(3);
        assert_eq!(
            h.state().project().tracks[0].clips.len(),
            1,
            "Delete on a take must retain the clip"
        );
        let ClipContent::Audio(a) = &h.state().project().tracks[0].clips[0].content else {
            panic!("audio")
        };
        assert_eq!(a.takes.len(), 1);
        assert_eq!(a.takes[0].name, "Second pass");
        h.state_mut().dispatch(Action::Edit(EditAction::Undo));
        h.run_steps(3);
        h.get_by_role_and_label(Role::Button, &lang.audio_take_remove("Second pass"))
            .click();
        h.run_steps(3);
        let ClipContent::Audio(audio) = &h.state().project().tracks[0].clips[0].content else {
            panic!("audio")
        };
        assert_eq!(audio.takes.len(), 1);
    }
    results.unwrap();
}

#[test]
fn provisional_recordings_chip_is_persistent_and_fits_the_transport_in_both_languages() {
    use komponist_app::panels::transport::{self, TransportModel};
    use std::sync::Arc;
    struct Bar {
        project: Arc<Project>,
        meters: Meters,
        lang: Lang,
        keymap: komponist_app::keymap::Keymap,
    }
    let mut results = SnapshotResults::new();
    for lang in [Lang::De, Lang::En] {
        let state = Bar {
            project: Arc::new(Project::new("Voice Session")),
            meters: Meters::new(),
            lang,
            keymap: komponist_app::keymap::Keymap::default_bindings(),
        };
        let mut h = komponist_ui::snapshot::builder::<Bar>(1.0)
            .with_size(vec2(1280.0, komponist_app::metrics::transport::HEIGHT))
            .with_options(SnapshotOptions::new().output_path(
                std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/snapshots"),
            ))
            .build_ui_state(
                |ui, state: &mut Bar| {
                    let menu = komponist_app::application_menu::Snapshot::new(
                        state.lang,
                        &state.keymap,
                        komponist_app::application_menu::Backend::Egui,
                        &[],
                        true,
                    );
                    let model = TransportModel {
                        undo: None,
                        redo: None,
                        mixer: false,
                        project: &state.project,
                        dirty: true,
                        state: komponist_engine::TransportState::Stopped,
                        playhead: Tick::ZERO,
                        cpu: 0.0,
                        audio: &komponist_audio::AudioState::Stopped,
                        keymap: &state.keymap,
                        lang: state.lang,
                        master_display: Default::default(),
                        menu: &menu,
                        provisional_recordings: Some(std::path::Path::new(
                            "/tmp/komponist/Voice Session",
                        )),
                    };
                    transport::show(ui, ui.max_rect(), &model, &mut state.meters, &mut vec![]);
                },
                state,
            );
        h.run_steps(3);
        let chip = h
            .get_by_role_and_label(Role::Label, lang.audio_recordings_provisional())
            .rect();
        let play = h
            .get_by_role_and_label(Role::Button, lang.transport_play())
            .rect();
        let master = h
            .get_by_role_and_label(Role::Meter, lang.transport_master())
            .rect();
        assert!(play.right() < chip.left() && chip.right() < master.left());
        h.run_steps(3);
        h.get_by_role_and_label(Role::Label, lang.audio_recordings_provisional());
        h.snapshot(format!(
            "audio-recording-provisional{}-1x",
            if lang == Lang::En { "-en" } else { "" }
        ));
        results.extend_harness(&mut h);
    }
    results.unwrap();
}

#[test]
fn capture_device_changes_are_refused_while_recording() {
    let (mut p, track) = audio(AudioInput::Hardware(HardwareInput {
        first: 0,
        stereo: false,
    }));
    p.count_in_bars = 0;
    let p = edits::set_track_prop(&p, &[track], TrackProp::Arm(true)).unwrap();
    let mut app = App::headless(p)
        .with_recording_directory(crate::export::scratch("recording-ui-device-guard"));
    let _source = app.engine_mut().set_test_audio_input(2, 48_000).unwrap();
    app.step();
    app.dispatch(Action::Transport(
        komponist_app::actions::TransportAction::ToggleRecord,
    ));
    assert!(app.audio_recording().is_some());
    app.dispatch(Action::Settings(
        komponist_app::actions::SettingsAction::SetAudioInput(None),
    ));
    assert!(app.audio_recording().is_some());
    assert_eq!(app.engine().audio_input_channels(), 2);
    assert_eq!(
        app.ui().status.as_ref().unwrap().text,
        Lang::De.audio_input_change_recording()
    );
    app.dispatch(Action::Transport(
        komponist_app::actions::TransportAction::DiscardTake,
    ));
}

#[test]
fn live_audio_inspector_and_input_status_render_in_both_languages() {
    let mut results = SnapshotResults::new();
    for lang in [Lang::De, Lang::En] {
        let (p, bus) = edits::add_bus(
            &Project::new("Live Audio"),
            NewBus {
                name: Some("Source Bus".into()),
                ..Default::default()
            },
        )
        .unwrap();
        let (mut p, track) = edits::add_audio_track(
            &p,
            NewAudioTrack {
                name: Some("Voice".into()),
                input: AudioInput::Bus(bus),
                ..Default::default()
            },
        )
        .unwrap();
        p.count_in_bars = 0;
        let p = edits::set_track_prop(&p, &[track], TrackProp::Arm(true)).unwrap();
        let mut app = App::headless(p)
            .with_lang(lang)
            .with_recording_directory(crate::export::scratch("recording-ui-live"));
        app.engine_mut().hold_engine().unwrap();
        app.step();
        app.dispatch(Action::Ui(UiAction::Select(SelectionChange::Tracks {
            tracks: vec![track],
            mode: SelectMode::Replace,
        })));
        app.dispatch(Action::Transport(
            komponist_app::actions::TransportAction::ToggleRecord,
        ));
        assert!(app.engine_mut().run_held(4_800, &[], 0));
        crate::common::step_until(&mut app, "the published live capture", |app| {
            app.audio_recording().is_some_and(|recording| {
                recording.clip(track).is_some()
                    && recording
                        .progress(track)
                        .is_some_and(|progress| progress.frames == 4_800)
            })
        });
        let expected = lang.status_recording_input("Voice", lang.audio_input_bus("Source Bus"));
        assert_eq!(
            komponist_app::panels::statusbar::model(&app, std::time::Instant::now()).left,
            expected
        );
        let mut h = harness(app);
        h.get_by_role_and_label(Role::Group, lang.inspector_section_clip())
            .get_by_role_and_label(
                Role::Label,
                &format!(
                    "{} {}",
                    lang.new_track_input(),
                    lang.audio_input_bus("Source Bus")
                ),
            );
        h.get_by_role_and_label(Role::Label, &format!("{} 1", lang.inspector_clip_takes()));
        assert!(
            h.get_all_by_role(Role::Label).any(
                |node| node.accesskit_node().label().as_deref() == Some(lang.audio_file_path())
            )
        );
        h.get_by_role_and_label(Role::Label, lang.audio_recordings_provisional());
        let path = h
            .get_all_by_role(Role::Label)
            .find(|node| node.accesskit_node().label().as_deref() == Some(lang.audio_file_path()))
            .unwrap()
            .rect();
        h.mask(path);
        // A generated filename contains the session timestamp. Keep the surrounding live toolbar
        // visible while masking its filename through the right edge, independent of name width.
        let filename = h
            .state()
            .audio_recording()
            .unwrap()
            .progress(track)
            .unwrap()
            .path
            .file_name()
            .unwrap()
            .to_string_lossy()
            .into_owned();
        let name_rect = h.get_by_role_and_label(Role::Label, &filename).rect();
        let waveform = h
            .get_by_role_and_label(Role::Group, lang.audio_live_waveform())
            .rect();
        h.mask(egui::Rect::from_x_y_ranges(
            name_rect.left()..=waveform.right(),
            name_rect.y_range(),
        ));
        live_snapshot(&mut h, &mut results, lang);
        h.state_mut().dispatch(Action::Transport(
            komponist_app::actions::TransportAction::DiscardTake,
        ));
        h.run_steps(2);
    }
    results.unwrap();
}

#[test]
fn input_gain_is_accessible_and_accepts_keyboard_entry_in_both_languages() {
    let mut results = SnapshotResults::new();
    for lang in [Lang::De, Lang::En] {
        let (p, track) = audio(AudioInput::Hardware(HardwareInput {
            first: 0,
            stereo: false,
        }));
        let mut app = App::headless(p).with_lang(lang);
        app.dispatch(Action::Ui(UiAction::Select(SelectionChange::Tracks {
            tracks: vec![track],
            mode: SelectMode::Replace,
        })));
        let mut h = harness(app);
        let field = h.get_by_role_and_label(Role::SpinButton, lang.audio_input_gain());
        field.focus();
        h.key_press(egui::Key::Enter);
        h.run_steps(2);
        let entry = lang.ui_number_entry(lang.audio_input_gain());
        h.get_by_role_and_label(Role::TextInput, &entry)
            .type_text("12");
        h.key_press(egui::Key::Enter);
        h.run_steps(3);
        assert_eq!(
            h.state()
                .project()
                .track(track)
                .unwrap()
                .audio
                .input_gain_tenths_db,
            120
        );
        let name = h.state().project().track(track).unwrap().name.clone();
        h.get_by_role_and_label(Role::Meter, &lang.audio_input_meter(name));
        let suffix = if lang == Lang::En { "-en" } else { "" };
        results.add(inspector_snapshot(
            &mut h,
            &format!("audio-recording-input-gain{suffix}-1x"),
        ));
    }
    results.unwrap();
}
