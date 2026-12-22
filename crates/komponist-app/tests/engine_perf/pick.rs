//! Pick through the shipped CLAP and the single-threaded engine callback.
use super::{Action, App, BAR, BUFFER, TransportAction, all_ok, app, measure_playing, step_until};
use crate::common::{PATIENCE, assert_authored_plain, wait_for_layout};
use komponist_model::{
    DeviceId, Project, Tempo, Tick, TickRange,
    edits::{self, NewClip, NewClipContent, NewNote, NewTrack},
};
use komponist_plugin_manager::{DeviceStatus, ProcessorSetup};
use komponist_session::device_host::{PluginCatalogHost, PluginHost, ProcessorHost};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Clone, Copy)]
enum Part {
    Steel,
    Twelve,
    Lead,
    Bass,
}

impl Part {
    fn preset(self) -> &'static str {
        match self {
            Self::Steel => "Steel Strummer",
            Self::Twelve => "Twelve-String Jangle",
            Self::Lead => "Singing Lead",
            Self::Bass => "Finger Bass",
        }
    }

    fn controls(self) -> &'static [(&'static str, f64)] {
        match self {
            Self::Steel | Self::Twelve => &[("window", 0.)],
            Self::Lead => &[("cabinet", 2.)],
            Self::Bass => &[("bass_build", 1.)],
        }
    }

    fn check(self, app: &App, id: DeviceId) {
        let check = |key, value| assert_authored_plain(app, id, key, value);
        for &(key, value) in self.controls() {
            check(key, value);
        }
        match self {
            Self::Steel | Self::Twelve => {
                check("model", 0.);
                check("build", if matches!(self, Self::Steel) { 1. } else { 2. });
                check("strum", 1.);
                check("direction", 0.);
            }
            Self::Lead => {
                check("model", 1.);
                check("pickup_type", 1.);
                check("amp", 2.);
                check("amp_off", 0.);
            }
            Self::Bass => {
                check("model", 2.);
                check("output", 1.);
            }
        }
    }

    fn sounding(self, frame: &[f32], course: usize) -> bool {
        if matches!(self, Self::Twelve) {
            // The displayed course level sums both strings. Require the same
            // course bit in both activity masks in a single performance frame.
            let bit = 1u8 << course;
            frame[14] as u8 & frame[15] as u8 & bit != 0
        } else {
            frame[course + 6] > 1e-7
        }
    }

    fn notes(self) -> Vec<NewNote> {
        // Ten milliseconds of separation at 150 BPM keeps each new attack distinct.
        let gap = Tick(Tick::from_steps(1).0 / 10);
        let mut notes = Vec::new();
        for step in 0..16 {
            let mut play = |pitch, length| {
                notes.push(NewNote {
                    start: Tick::from_steps(step),
                    length: Tick::from_steps(length) - gap,
                    pitch,
                    velocity: 102,
                })
            };
            match self {
                Self::Steel | Self::Twelve if step % 2 == 0 => {
                    let chord = if step % 4 == 0 {
                        [40, 47, 52, 55, 59, 64]
                    } else {
                        [43, 47, 50, 55, 59, 67]
                    };
                    for key in chord {
                        play(key, 2);
                    }
                }
                Self::Lead => play(
                    [
                        40, 43, 45, 47, 50, 52, 47, 45, 45, 48, 50, 52, 55, 57, 52, 50,
                    ][step as usize],
                    1,
                ),
                Self::Bass if step % 2 == 0 => {
                    play([23, 28, 31, 33, 38, 43, 38, 28][step as usize / 2], 2)
                }
                _ => {}
            }
        }
        notes
    }
}

fn project(part: Part, notes: Vec<NewNote>) -> Project {
    let mut host = PluginHost::headless_fixture();
    let started = Instant::now();
    let prepared = host
        .manager()
        .prepare_bundled_device(
            "org.klang-studio.komponist.pick",
            Some(part.preset()),
            part.controls(),
            &[],
        )
        .expect("Pick preset");
    let prepare = started.elapsed();
    let mut project = Project::new("Pick performance");
    project.tempo = Tempo::new(150.);
    let (mut project, track) = edits::add_track(
        &project,
        NewTrack {
            name: Some(part.preset().into()),
            hue: None,
            instrument: Some(prepared.plugin.clone()),
            index: None,
            arm_exclusive: false,
        },
    )
    .unwrap();
    let device = &mut Arc::make_mut(&mut project.tracks[0]).channel.devices[0];
    *device = Arc::new(prepared.into_device(device.id));

    // Time activation without transport, track edits or the cost of starting the app.
    let start = Instant::now();
    let _processor = host
        .create_processor(
            device,
            ProcessorSetup {
                sample_rate: 48000.,
                max_block: BUFFER as usize,
            },
        )
        .expect("Pick processor");
    while host.status(device.id) != DeviceStatus::Ok {
        assert!(start.elapsed() < PATIENCE, "Pick activation timed out");
        host.poll();
        std::thread::sleep(Duration::from_micros(100));
    }
    let create = start.elapsed();
    eprintln!(
        "{}: prepare {:.2} ms, activate {:.2} ms, setup {:.2} ms (target <10 ms)",
        part.preset(),
        prepare.as_secs_f64() * 1000.,
        create.as_secs_f64() * 1000.,
        (prepare + create).as_secs_f64() * 1000.
    );
    let (mut project, _) = edits::add_clip(
        &project,
        track,
        NewClip {
            start: Tick::ZERO,
            length: Tick(BAR),
            name: part.preset().into(),
            content: NewClipContent::Midi {
                notes,
                take_name: String::new(),
            },
        },
    )
    .unwrap();
    project.loop_range = TickRange::new(Tick::ZERO, Tick(BAR));
    project.loop_on = true;
    project.validate().unwrap();
    project
}

// Read the playing instance, not a second render. A ringing tail alone cannot
// pass the fret check, and a silent amp cannot pass the track meter check.
fn verify_notes(app: &mut App, id: DeviceId, part: Part, notes: &[NewNote]) {
    let open: &[u8] = match part {
        Part::Bass => &[23, 28, 33, 38, 43],
        _ => &[40, 45, 50, 55, 59, 64],
    };
    let track = app.project().tracks[0].id;
    let mut heard = vec![false; notes.len()];
    let mut cursor = None;
    app.dispatch(Action::Transport(TransportAction::TogglePlay));
    let started = Instant::now();

    step_until(app, "all Pick pitches sounding", |app| {
        let engine = app.engine();
        let now = engine.playhead();
        let (l, r) = engine.track_meter(track).unwrap().take();
        let tap = engine
            .host()
            .signal_tap(id, "performance")
            .expect("Pick performance tap");
        if started.elapsed() > Duration::from_secs(8) {
            let missing: Vec<_> = notes
                .iter()
                .zip(&heard)
                .filter(|(_, ok)| !**ok)
                .map(|(n, _)| (n.start, n.pitch))
                .collect();
            panic!("missing notes {missing:?}, playhead {now:?}");
        }
        if let Some((at, values)) = tap.live_values()
            && cursor.replace(at) != Some(at)
            && l.max(r) > 1e-5
        {
            let frame = values.0;
            for (note, seen) in notes.iter().zip(&mut heard) {
                let elapsed = now - note.start;
                if elapsed > Tick(note.length.0 / 3) && elapsed < Tick(note.length.0 * 4 / 5) {
                    *seen |= open.iter().enumerate().any(|(i, &key)| {
                        frame[i] > 0.
                            && key + frame[i] as u8 - 1 == note.pitch
                            && part.sounding(&frame, i)
                    });
                }
            }
        }
        heard.iter().all(|v| *v)
    });
    eprintln!("{}: verified {} sounding notes", part.preset(), notes.len());
}

#[test]
#[ignore = "timing: run in release with --ignored --nocapture"]
fn engine_cpu_pick() {
    if PluginHost::headless_fixture()
        .catalog()
        .entries()
        .is_empty()
    {
        assert_ne!(
            std::env::var("KOMPONIST_REQUIRE_FIXTURES").as_deref(),
            Ok("1")
        );
        eprintln!("skipping: build the bundles with scripts/build-test-plugins.sh");
        return;
    }
    for (part, budget) in [
        (Part::Steel, 1.),
        (Part::Twelve, 1.5),
        (Part::Lead, 2.),
        (Part::Bass, 1.5),
    ] {
        let notes = part.notes();
        let project = project(part, notes.clone());
        let id = project.tracks[0].channel.devices[0].id;
        let mut app = app(project, Box::new(PluginHost::headless_fixture()), 0);
        assert_eq!(app.settings().audio.sample_rate, 48000);
        step_until(&mut app, "Pick ready", all_ok);
        wait_for_layout(&mut app, id);
        assert!(app.engine().host().state_warning(id).is_none());
        part.check(&app, id);
        verify_notes(&mut app, id, part, &notes);
        // Let the display tap lease expire before timing the callback.
        let config = app.settings().audio.clone();
        super::step_for_measurement(&mut app, &config, Duration::from_secs(1));
        measure_playing(
            &format!("Pick {} (target <{budget}%)", part.preset()),
            &mut app,
            BUFFER,
            &[id],
        );
        app.shutdown();
    }
}

#[test]
fn twelve_requires_both_strings_on_the_expected_course() {
    let mut frame = [0.; 16];
    frame[11] = 0.1;
    for (primary, partner) in [(32., 0.), (0., 32.), (32., 16.), (16., 32.)] {
        frame[14] = primary;
        frame[15] = partner;
        assert!(Part::Steel.sounding(&frame, 5));
        assert!(!Part::Twelve.sounding(&frame, 5));
    }
    frame[14] = 63.;
    assert!(Part::Twelve.sounding(&frame, 5));
}
