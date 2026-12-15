//! Status bar M2 (statusbar proposal, internal notes).

mod log;
mod view;

use std::time::Instant;

use komponist_audio::{AudioState, HostKind, StreamConfig};
use komponist_engine::TransportState;
use komponist_i18n::Lang;
use komponist_model::ClipContent;
use komponist_tokens::{Srgba, color};

use crate::app::App;
use crate::ui_state::{FocusArea, StatusKind, StatusMessage};

pub(crate) use log::{Condition, StatusLog};
pub(crate) use view::show;

/// The current context, message and audio output, in that order.
#[derive(Debug, Clone, PartialEq)]
pub struct StatusModel {
    /// Selection or recording.
    pub left: String,
    /// Colour of the selection or recording text.
    pub left_color: Srgba,
    /// Posted message, independent of the context.
    pub message: Option<StatusMessage>,
    /// Full audio readout.
    pub right: String,
    /// Colour of the audio readout.
    pub right_color: Srgba,
    right_compact: Option<String>,
    audio_running: bool,
}

/// "48 kHz", "44.1 kHz".
pub fn fmt_rate(rate: u32) -> String {
    let khz = f64::from(rate) / 1000.0;
    if (khz - khz.round()).abs() < 1e-9 {
        format!("{khz:.0} kHz")
    } else {
        format!("{khz:.1} kHz")
    }
}

/// The audio output as the status bar shows it: driver, rate, buffer and its latency
/// (`buffer / rate`): "PipeWire · 48 kHz · 256 Samples · 5.3 ms".
pub fn fmt_output(config: &StreamConfig, t: Lang) -> String {
    let host = match config.host {
        HostKind::CoreAudio => "CoreAudio",
        HostKind::Wasapi => "WASAPI",
        HostKind::Asio => "ASIO",
        HostKind::PipeWire => "PipeWire",
        HostKind::Jack => "JACK",
        HostKind::Alsa => "ALSA",
        HostKind::Null => t.transport_no_device(),
    };
    t.status_output(
        host,
        fmt_rate(config.sample_rate),
        config.buffer_frames,
        fmt_latency(config),
    )
}

fn fmt_latency(config: &StreamConfig) -> String {
    let ms = f64::from(config.buffer_frames) * 1000.0 / f64::from(config.sample_rate.max(1));
    format!("{ms:.1}")
}

/// What the status bar shows for `app` at `now`.
pub fn model(app: &App, now: Instant) -> StatusModel {
    let t = app.lang();
    let mut s = StatusModel {
        left: String::new(),
        left_color: color::TEXT_2,
        message: app.messages.current(now).cloned(),
        right: String::new(),
        right_color: color::TEXT_3,
        right_compact: None,
        audio_running: false,
    };
    match app.engine().audio_state() {
        AudioState::Running { config, .. } => {
            s.audio_running = true;
            s.right = fmt_output(config, t);
            s.right_compact =
                Some(t.status_audio_compact(fmt_rate(config.sample_rate), fmt_latency(config)));
            if app.engine().stats().realtime_denied() {
                s.right = format!("{} · {}", t.status_no_realtime(), s.right);
                s.right_color = color::STATE_WARNING;
            }
        }
        AudioState::NoDevice { .. } => {
            s.right = t.status_audio_stopped_device().to_owned();
            s.right_color = color::STATE_WARNING;
        }
        AudioState::Stopped => {
            s.right = t.status_audio_stopped().to_owned();
            s.right_color = color::STATE_WARNING;
        }
    }
    context(app, &mut s);
    s
}

/// Keep conditions in the log once, even when the status bar is offscreen.
pub(crate) fn sync(app: &mut App) {
    app.messages.refresh(app.ui.status.as_ref());
    if app
        .messages
        .missing_files_revision
        .is_some_and(|checked| checked != app.doc().revision())
    {
        app.resolve_missing_project_files();
    }
    let t = app.lang();
    let input = app
        .engine()
        .audio_input_error()
        .map(|error| t.audio_input_open_failed(error));
    let shortfall = app
        .engine()
        .program()
        .map_or(0, |program| program.routing.pdc_shortfall);
    for (condition, text) in [
        (Condition::AudioInput, input),
        (
            Condition::Compensation,
            (shortfall > 0).then(|| t.status_pdc_shortfall(shortfall)),
        ),
    ] {
        if let Some(text) = text {
            app.messages
                .post(text, StatusKind::Problem, None, Some(condition));
        } else {
            app.messages.resolve(condition);
        }
    }
    let project = app.session.document().project();
    app.messages.resolve_where(
        |condition| matches!(condition, Condition::Device(id) if project.find_device(id).is_none()),
    );
}

/// Context from the transport, focus and selection.
fn context(app: &App, s: &mut StatusModel) {
    let t = app.lang();
    let p = app.project();
    let ui = app.ui();
    let sel = &ui.selection;
    match app.transport() {
        TransportState::Recording => {
            let armed: Vec<&str> = p
                .tracks
                .iter()
                .filter(|t| t.arm)
                .map(|t| t.name.as_str())
                .collect();
            s.left = if let Some(recording) = app.audio_recording() {
                let inputs = recording
                    .tracks()
                    .filter_map(|id| p.track(id))
                    .map(|track| crate::views::audio_inputs::input_label(t, p, track.audio.input))
                    .collect::<Vec<_>>()
                    .join(", ");
                t.status_recording_input(armed.join(", "), inputs)
            } else {
                t.status_recording(armed.join(", "))
            };
            // "· Take 1": the take the editor shows (S02).
            if let Some(take) = app
                .recording()
                .and_then(|r| r.first().and_then(|(track, _)| r.take_name(track)))
            {
                s.left.push_str(" · ");
                s.left.push_str(&take);
            }
            s.left_color = color::STATE_RECORD;
            return;
        }
        TransportState::CountIn => {
            s.left = t.status_count_in().to_owned();
            s.left_color = color::STATE_RECORD;
            return;
        }
        TransportState::Playing | TransportState::Stopped => {}
    }
    // A device parameter held and moved: its name and value (WP-89).
    if let Some(touch) = ui.devices.touched.as_ref().filter(|t| t.dragging)
        && let Some(param) = crate::views::devices::model::touched(
            t,
            p,
            app.engine().host(),
            &ui.plugin_windows,
            touch,
        )
    {
        s.left = format!("{} · {}", param.name, param.value);
        return;
    }
    let open = ui.editor.clip.and_then(|c| p.find_clip(c));
    let track = sel.tracks.iter().next().and_then(|t| p.track(*t));
    match (ui.focus, open) {
        (FocusArea::PianoRoll, Some((_, clip)))
            if matches!(clip.content, ClipContent::Midi(_)) && !sel.notes.is_empty() =>
        {
            s.left = t.status_notes_selected(&clip.name, sel.notes.len());
            return;
        }
        (FocusArea::StepSequencer, Some((track, clip))) => {
            if let ClipContent::Step(steps) = &clip.content
                && let Some(cursor) = sel.step.filter(|cursor| cursor.clip == clip.id)
                && let Some(step) = cursor.step
                && step < usize::from(steps.length_steps)
            {
                use crate::step_rows::{device_note_names, instrument, row_names};

                let names = row_names(
                    steps,
                    &device_note_names(instrument(track), app.engine().host(), t),
                );
                if let Some(row) = names.get(cursor.row) {
                    s.left = t.status_step_selected(&clip.name, step + 1, row);
                    return;
                }
            }
        }
        (FocusArea::Waveform, Some((_, clip))) => {
            if let ClipContent::Audio(audio) = &clip.content {
                use crate::views::audio_editor::mapping::Mapping;
                use komponist_model::format::{fmt_pos, fmt_time};

                let mapping = Mapping::new(clip, audio, p.tempo);
                let song = ui
                    .waveform
                    .readout
                    .filter(|(id, _)| *id == clip.id)
                    .map_or_else(
                        || app.engine().playhead().clamp(clip.start, clip.end()),
                        |(_, tick)| tick,
                    );
                let song = if mapping.contains_song(song) {
                    song
                } else {
                    clip.start
                };
                s.left = t.status_audio_position(
                    &clip.name,
                    fmt_time(mapping.source_seconds(song)),
                    fmt_pos(song, p.meter),
                );
                return;
            }
        }
        (FocusArea::Mixer, _) if ui.layout.dock_maximized => {
            if let Some(tr) = track {
                s.left = t.status_track_selected(&tr.name);
            }
            return;
        }
        (FocusArea::Devices, _) => {
            if let Some(tr) = track {
                s.left = t.status_devices(&tr.name, tr.channel.devices.len());
                return;
            }
        }
        _ => {}
    }
    if !sel.clips.is_empty() {
        s.left = t.status_clips_selected(sel.clips.len());
    } else if let Some(tr) = track {
        s.left = t.status_track_selected(&tr.name);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Rect, vec2};
    use komponist_tokens::space;

    use crate::app::STATUS_DURATION;

    #[test]
    fn output_text_matches_s01() {
        // The default host depends on the platform; S01 shows PipeWire.
        let config = StreamConfig {
            host: HostKind::PipeWire,
            ..StreamConfig::default()
        };
        assert_eq!(
            fmt_output(&config, Lang::De),
            "PipeWire · 48 kHz · 256 Samples · 5.3 ms"
        );
        assert_eq!(
            fmt_output(&config, Lang::En),
            "PipeWire · 48 kHz · 256 samples · 5.3 ms"
        );
        assert_eq!(fmt_rate(44_100), "44.1 kHz");
        assert_eq!(fmt_rate(96_000), "96 kHz");
    }

    #[test]
    fn hovering_the_clipped_left_status_shows_the_full_text() {
        use egui_kittest::Harness;
        use egui_kittest::kittest::Queryable as _;

        let message = "Export failed · Warp in audio clip “A long audio clip name that does not fit” · The audio file cannot be read";
        for (width, expected_labels) in [(420.0, 2), (1400.0, 1)] {
            let mut h = Harness::builder()
                .with_size(vec2(width, 200.0))
                .with_step_dt(0.2)
                .with_context_setup(komponist_ui::install)
                .build_ui(|ui| {
                    let rect = Rect::from_min_size(
                        ui.min_rect().min,
                        vec2(ui.available_width(), komponist_tokens::size::STATUSBAR),
                    );
                    let model = StatusModel {
                        left: message.into(),
                        left_color: color::STATE_WARNING,
                        message: None,

                        right: "PipeWire · 48 kHz · 256 samples · 5.3 ms".into(),
                        right_color: color::TEXT_3,
                        audio_running: true,
                        right_compact: Some("48 kHz · 5.3 ms".into()),
                    };
                    show(ui, rect, &model, &mut StatusLog::default(), Lang::En);
                });
            let left = h.get_by_label(message).rect().center();
            h.event(egui::Event::PointerMoved(left));
            h.run_steps(6);
            let labels: Vec<_> = h.query_all_by_label(message).collect();
            assert_eq!(labels.len(), expected_labels);
            assert!(labels.iter().all(|node| node.rect().right() <= width));
        }
    }

    #[test]
    fn compensation_warning_shows_in_both_languages_and_clears_after_a_recompile() {
        use crate::actions::{Action, EditAction};
        use egui_kittest::kittest::Queryable as _;
        use komponist_engine::MAX_PDC_FRAMES;
        use komponist_model::edits::{self, NewDevice, NewTrack};
        use komponist_model::{ChannelRef, DeviceRole, Project};
        use komponist_session::device_host::PluginCatalogHost as _;
        use std::time::Duration;

        let wait_for_shortfall = |app: &mut App, expected| {
            let deadline = Instant::now() + Duration::from_secs(30);
            loop {
                app.step();
                let actual = app
                    .engine()
                    .program()
                    .map(|program| program.routing.pdc_shortfall);
                if actual == Some(expected) {
                    break;
                }
                assert!(
                    Instant::now() < deadline,
                    "expected a PDC shortfall of {expected} frames, got {actual:?}"
                );
                std::thread::sleep(Duration::from_millis(5));
            }
        };

        let track = NewTrack {
            name: None,
            hue: None,
            instrument: None,
            index: None,
            arm_exclusive: false,
        };
        let (project, slow) = edits::add_track(&Project::new("Latency"), track.clone()).unwrap();
        let (mut project, _) = edits::add_track(&project, track).unwrap();
        let host = komponist_session::device_host::PluginHost::headless_fixture();
        let limiter = host
            .catalog()
            .entries()
            .iter()
            .find(|entry| entry.plugin.id == "org.klang-studio.komponist.limiter")
            .expect("build the Limiter fixture with scripts/build-test-plugins.sh")
            .plugin
            .clone();
        let limiter = NewDevice {
            role: DeviceRole::Effect,
            plugin: limiter,
            state: None,
            sidechain: None,
            preset: None,
        };
        // Each limiter contributes 96 frames at the default 48 kHz.
        let limiters = MAX_PDC_FRAMES / 96 + 1;
        let frames = (limiters * 96 - MAX_PDC_FRAMES) as u32;
        for index in 0..limiters {
            (project, _) =
                edits::insert_device(&project, ChannelRef::Track(slow), index, limiter.clone())
                    .unwrap();
        }
        let device = project.track(slow).unwrap().channel.devices[0].id;
        let preview = std::env::var_os("KOMPONIST_PDC_PREVIEW").map(std::path::PathBuf::from);
        if let Some(dir) = &preview {
            komponist_session::project_io::save_project(&dir.join("pdc.komponist"), &project)
                .unwrap();
        }

        for lang in [Lang::De, Lang::En] {
            let mut app = App::headless(project.clone()).with_lang(lang);
            wait_for_shortfall(&mut app, frames);
            let warning = lang.status_pdc_shortfall(frames);
            let status = model(&app, Instant::now());
            let current = status.message.as_ref().unwrap();
            assert_eq!(current.text, warning);
            assert_eq!(current.kind, StatusKind::Problem);
            let mut h = komponist_ui::snapshot::builder(1.0)
                .with_size(vec2(1000.0, 36.0))
                .build_ui_state(
                    |ui, status| {
                        let rect = Rect::from_min_size(
                            ui.min_rect().min,
                            vec2(ui.available_width(), komponist_tokens::size::STATUSBAR),
                        );
                        show(ui, rect, status, &mut StatusLog::default(), lang);
                    },
                    status,
                );
            h.run_steps(2);
            let left = h.get_by_label(&warning).rect();
            let right = h
                .get_by_label(&lang.status_audio_settings(&h.state().right))
                .rect();
            assert!(left.right() + space::SPACE_4 < right.left());
            if let Some(dir) = &preview {
                h.render()
                    .unwrap()
                    .save(dir.join(format!("pdc-{}.png", lang.code())))
                    .unwrap();
            }

            app.dispatch(Action::Edit(EditAction::SetDeviceBypass {
                device,
                bypass: true,
            }));
            wait_for_shortfall(&mut app, 0);
            assert!(
                model(&app, Instant::now())
                    .message
                    .is_none_or(|message| message.text != warning)
            );
        }
    }

    #[test]
    fn plurals() {
        assert_eq!(Lang::De.status_clips_selected(1), "1 Clip ausgewählt");
        assert_eq!(Lang::De.status_clips_selected(3), "3 Clips ausgewählt");
        assert_eq!(Lang::En.status_clips_selected(1), "1 clip selected");
        assert_eq!(Lang::En.status_clips_selected(3), "3 clips selected");
    }

    #[test]
    fn problems_persist_until_dismissed_or_resolved_and_history_can_be_cleared() {
        let mut log = StatusLog::default();
        let info = log
            .post("Connected".into(), StatusKind::Info, None, None)
            .unwrap();
        let old = info.since + STATUS_DURATION;
        assert!(log.current(old).is_none());
        assert_eq!(log.history().count(), 1);
        let source = Condition::AudioInput;
        let problem = log
            .post("Input lost".into(), StatusKind::Problem, None, Some(source))
            .unwrap();
        let success = log
            .post("Saved".into(), StatusKind::Success, None, None)
            .unwrap();
        assert_eq!(
            log.current(success.since + STATUS_DURATION).unwrap().id,
            problem.id
        );
        assert!(log.history().any(|entry| entry.unread));
        log.read();
        assert!(log.history().all(|entry| !entry.unread));
        log.clear(success.since);
        assert_eq!(log.history().count(), 0);
        assert_eq!(log.current(success.since).unwrap().id, problem.id);
        log.dismiss(problem.id);
        assert!(
            log.post("Input lost".into(), StatusKind::Problem, None, Some(source))
                .is_none()
        );
        assert_eq!(log.current(success.since).unwrap().id, success.id);
        log.resolve(source);
        let next = log
            .post("Input lost".into(), StatusKind::Problem, None, Some(source))
            .unwrap();
        assert_ne!(next.id, problem.id);
        assert_eq!(log.current(next.since).unwrap().id, next.id);
        log.resolve(source);
        assert!(log.current(next.since + STATUS_DURATION).is_none());
        assert_eq!(log.history().count(), 1);
    }

    #[test]
    fn statusbar_m2_snapshots_in_both_languages() {
        use egui::{Rect, Role};
        use egui_kittest::{SnapshotOptions, SnapshotResults, kittest::Queryable as _};

        use crate::actions::{Action, UiAction};
        use crate::ui_state::SettingsSection;

        let config = StreamConfig {
            host: HostKind::PipeWire,
            ..StreamConfig::default()
        };
        let mut results = SnapshotResults::new();
        for lang in [Lang::De, Lang::En] {
            let suffix = if lang == Lang::En { "-en" } else { "" };
            let options = SnapshotOptions::new().output_path(
                std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/snapshots"),
            );
            let mut messages = StatusLog::default();
            let clip = lang.status_notes_selected("Lead A", 2);
            let audio_action = Action::Ui(UiAction::OpenSettings(SettingsSection::Audio));
            let folder_action = Action::Project(crate::actions::ProjectAction::ShowInFolder(
                std::path::PathBuf::from("Samples"),
            ));
            let info = messages
                .post(
                    lang.status_midi_connected("Arturia KeyStep"),
                    StatusKind::Info,
                    None,
                    None,
                )
                .unwrap();
            let success = messages
                .post(
                    lang.status_collected(3, "Samples"),
                    StatusKind::Success,
                    Some((
                        lang.export_show_in_folder().into(),
                        Box::new(folder_action.clone()),
                    )),
                    None,
                )
                .unwrap();
            let problem = messages
                .post(
                    lang.status_device_crashed("Airwindows Consolidated"),
                    StatusKind::Problem,
                    Some((
                        lang.status_message_show_device().into(),
                        Box::new(Action::Ui(UiAction::RevealDevice(
                            komponist_model::DeviceId(2),
                        ))),
                    )),
                    Some(Condition::Device(komponist_model::DeviceId(2))),
                )
                .unwrap();
            messages.set_fixture_times();
            let right = fmt_output(&config, lang);
            let config = config.clone();
            let settings_name = lang.status_audio_settings(&right);
            let settings_action = audio_action.clone();
            let state = (messages, None);
            let mut h = komponist_ui::snapshot::builder(1.0)
                .with_options(options)
                .with_size(vec2(1024.0, 262.0))
                .build_ui_state(
                    move |ui, (log, action)| {
                        let screen = ui.ctx().content_rect();
                        let height = komponist_tokens::size::STATUSBAR;
                        let width = screen.width();
                        for (i, message) in [info.clone(), success.clone()].into_iter().enumerate()
                        {
                            ui.push_id(i, |ui| {
                                let rect = Rect::from_min_size(
                                    egui::pos2(screen.left(), (height + space::SPACE_2) * i as f32),
                                    vec2(width, height),
                                );
                                let model = StatusModel {
                                    left: if i == 0 {
                                        String::new()
                                    } else {
                                        lang.status_clips_selected(3)
                                    },
                                    left_color: color::TEXT_2,
                                    right: right.clone(),
                                    right_color: color::TEXT_3,
                                    message: Some(message),
                                    audio_running: true,
                                    right_compact: Some(lang.status_audio_compact(
                                        fmt_rate(config.sample_rate),
                                        fmt_latency(&config),
                                    )),
                                };
                                // The rows are separate examples in the snapshot. Their logs are closed.
                                let _ = show(ui, rect, &model, &mut StatusLog::default(), lang);
                            });
                        }
                        ui.push_id("interactive", |ui| {
                            let rect = Rect::from_min_size(
                                egui::pos2(screen.left(), screen.bottom() - height),
                                vec2(width, height),
                            );
                            let model = StatusModel {
                                left: clip.clone(),
                                left_color: color::TEXT_2,
                                right: right.clone(),
                                right_color: color::TEXT_3,
                                message: log.current(Instant::now() + STATUS_DURATION).cloned(),
                                audio_running: true,
                                right_compact: Some(lang.status_audio_compact(
                                    fmt_rate(config.sample_rate),
                                    fmt_latency(&config),
                                )),
                            };
                            if let Some(clicked) = show(ui, rect, &model, log, lang) {
                                *action = Some(clicked);
                            }
                        });
                    },
                    state,
                );
            h.run_steps(3);
            // The dismiss and the two right-hand actions fit without touching each other.
            let shown = h.get_by_label(&problem.text).rect();
            let dismiss = h.get_by_role_and_label(Role::Button, lang.status_message_dismiss());
            assert!(shown.right() <= dismiss.rect().left());
            h.snapshot(format!("statusbar-m2-kinds{suffix}"));
            h.set_size(vec2(1600.0, 262.0));
            h.run_steps(3);
            h.snapshot(format!("statusbar-m2-wide{suffix}"));
            h.set_size(vec2(1024.0, 262.0));
            h.run_steps(3);

            let counter = lang.status_messages_count(3);
            h.get_by_role_and_label(Role::Button, &counter).click();
            h.run_steps(4);
            let problem_row = h
                .get_by_label(&lang.status_message_problem(&problem.text))
                .rect();
            let success_row = h
                .get_by_label(&lang.status_message_success(lang.status_collected(3, "Samples")))
                .rect();
            let info_row = h
                .get_by_label(
                    &lang.status_message_info(lang.status_midi_connected("Arturia KeyStep")),
                )
                .rect();
            assert!(
                problem_row.bottom() < success_row.top() && success_row.bottom() < info_row.top()
            );
            h.event(egui::Event::PointerGone);
            h.run_steps(2);
            h.snapshot(format!("statusbar-m2-history{suffix}"));
            h.query_all_by_role_and_label(Role::Link, lang.export_show_in_folder())
                .max_by(|a, b| a.rect().top().total_cmp(&b.rect().top()))
                .unwrap()
                .click();
            h.run_steps(3);
            assert_eq!(h.state().1, Some(folder_action));

            h.get_by_role_and_label(Role::Button, &counter).click();
            h.run_steps(3);
            h.get_by_role_and_label(Role::Button, lang.status_messages_clear())
                .click();
            h.run_steps(3);
            h.get_by_label(lang.status_messages_empty());
            assert!(h.query_by_label(&problem.text).is_some());
            h.key_press(egui::Key::Escape);
            h.run_steps(3);
            assert!(h.query_by_label(lang.status_messages_empty()).is_none());
            h.query_all_by_role_and_label(Role::Button, &settings_name)
                .max_by(|a, b| a.rect().top().total_cmp(&b.rect().top()))
                .unwrap()
                .click();
            h.run_steps(3);
            assert_eq!(h.state().1, Some(settings_action));
            h.get_by_role_and_label(Role::Button, lang.status_message_dismiss())
                .click();
            h.run_steps(3);
            assert!(h.query_by_label(&problem.text).is_none());
            let cleared_count = lang.status_messages_count(0);
            assert!(
                h.query_all_by_role_and_label(Role::Button, &cleared_count)
                    .any(|node| node.rect().top() > 200.0)
            );
            results.extend_harness(&mut h);
        }
        results.unwrap();
    }

    #[test]
    fn missing_effect_is_reported_once_and_resolves_after_removal() {
        use crate::actions::{Action, EditAction};
        use komponist_model::edits::{self, NewDevice, NewTrack};
        use komponist_model::{ChannelRef, DeviceRole, PluginFormat, PluginRef, Project};

        let (project, track) = edits::add_track(
            &Project::new("One effect"),
            NewTrack {
                name: Some("Lead".into()),
                hue: None,
                instrument: None,
                index: None,
                arm_exclusive: false,
            },
        )
        .unwrap();
        let (project, device) = edits::insert_device(
            &project,
            ChannelRef::Track(track),
            0,
            NewDevice {
                role: DeviceRole::Effect,
                plugin: PluginRef {
                    format: PluginFormat::Clap,
                    id: "org.komponist.nonexistent.effect".into(),
                    name: "Missing effect".into(),
                    vendor: "".into(),
                    version: "".into(),
                    module: Box::default(),
                },
                state: None,
                sidechain: None,
                preset: None,
            },
        )
        .unwrap();
        let mut app = App::headless(project).with_lang(Lang::En);
        app.check_missing_plugins();
        assert!(app.ui().dialog.is_none());
        let past_expiry = Instant::now() + STATUS_DURATION;
        let id = model(&app, past_expiry).message.unwrap().id;
        app.check_missing_plugins();
        assert_eq!(
            app.messages
                .history()
                .filter(|entry| entry.message.kind == StatusKind::Problem)
                .count(),
            1
        );
        assert_eq!(model(&app, past_expiry).message.unwrap().id, id);

        app.dispatch(Action::Edit(EditAction::RemoveDevice(device)));
        app.step();
        assert!(model(&app, past_expiry).message.is_none());
        assert!(app.messages.history().any(|entry| entry.message.id == id));
    }

    #[test]
    fn clicking_the_audio_status_opens_audio_settings() {
        use crate::ui_state::{Dialog, SettingsSection};
        use egui::Role;
        use egui_kittest::kittest::Queryable as _;

        let lang = Lang::En;
        let app = App::headless(komponist_model::Project::new("Empty")).with_lang(lang);
        let expected = lang.status_audio_settings(model(&app, Instant::now()).right);
        let mut h = komponist_ui::snapshot::builder(1.0)
            .with_size(vec2(1024.0, 760.0))
            .build_ui_state(|ui, app: &mut App| app.show(ui), app);
        h.run_steps(3);
        assert!(model(h.state(), Instant::now()).left.is_empty());
        h.get_by_role_and_label(Role::Button, &expected).click();
        h.run_steps(4);
        assert!(matches!(
            h.state().ui().dialog,
            Some(Dialog::Settings(SettingsSection::Audio))
        ));
    }
}
