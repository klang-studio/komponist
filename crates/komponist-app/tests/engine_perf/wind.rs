//! Integrated Wind callback measurements for the three 48 kHz / 256-frame budgets.

use std::sync::Arc;

use komponist_model::{
    Project, Tick, TickRange,
    edits::{self, NewClip, NewClipContent, NewNote, NewTrack},
};
use komponist_session::device_host::{PluginCatalogHost, PluginHost};

use super::{BAR, BUFFER, all_ok, app, measure, step_until};
use crate::common::{assert_authored_plain, wait_for_layout};

#[derive(Clone, Copy)]
enum Workload {
    Mono,
    Poly,
    FourMono,
}

impl Workload {
    fn label(self) -> &'static str {
        match self {
            Self::Mono => "Wind mono legato (target <1.5%)",
            Self::Poly => "Wind eight voices plus release tails (target <8%)",
            Self::FourMono => "Wind four mono instances (target <6%)",
        }
    }

    fn notes(self, track: usize) -> Vec<NewNote> {
        if matches!(self, Self::Poly) {
            // Alternate eight-voice voicings every beat. Released voices overlap the
            // next chord's attack while the new chord uses every active voice.
            return (0..8)
                .flat_map(|beat| {
                    let bass = if beat % 2 == 0 { 53 } else { 55 };
                    [0, 3, 7, 10, 12, 15, 19, 22].map(|interval| NewNote {
                        start: Tick(beat * BAR / 4),
                        length: Tick(BAR / 4 - 1),
                        pitch: bass + interval,
                        velocity: 90,
                    })
                })
                .collect();
        }
        let phrase = [0, 3, 7, 10, 7, 3, 5, 2];
        let root = [55, 58, 62, 65][track];
        (0..32)
            .map(|step| {
                let start = Tick::from_steps(step);
                // Overlap successive 16ths, with a different line in each section part.
                let end = (start + Tick(BAR * 5 / 64)).min(Tick(2 * BAR));
                NewNote {
                    start,
                    length: end - start,
                    pitch: root + phrase[(step as usize + track * 2) % phrase.len()],
                    velocity: 88,
                }
            })
            .collect()
    }
}

fn project(host: &PluginHost, workload: Workload) -> Project {
    let tracks = if matches!(workload, Workload::FourMono) {
        4
    } else {
        1
    };
    let (preset, controls): (&str, &[(&str, f64)]) = if matches!(workload, Workload::Poly) {
        ("Trumpet", &[("voices", 1.0)])
    } else {
        (
            "Tenor Sax",
            &[
                ("voices", 0.0),
                ("growl", 0.19),
                ("vibrato", 12.0 / 60.0), // 12 cents on the normalized CLAP control.
                ("room", 0.25),
            ],
        )
    };
    let mut project = Project::new("Wind performance");
    for index in 0..tracks {
        let prepared = host
            .manager()
            .prepare_bundled_device(
                "org.klang-studio.komponist.wind",
                Some(preset),
                controls,
                &[],
            )
            .expect("Wind benchmark preset");
        let (mut next, track) = edits::add_track(
            &project,
            NewTrack {
                name: Some(format!("Wind {}", index + 1)),
                hue: None,
                instrument: Some(prepared.plugin.clone()),
                index: None,
                arm_exclusive: false,
            },
        )
        .unwrap();
        let device = &mut Arc::make_mut(&mut next.tracks[index]).channel.devices[0];
        *device = Arc::new(prepared.into_device(device.id));
        (project, _) = edits::add_clip(
            &next,
            track,
            NewClip {
                start: Tick::ZERO,
                length: Tick(2 * BAR),
                name: "Performance".into(),
                content: NewClipContent::Midi {
                    notes: workload.notes(index),
                    take_name: String::new(),
                },
            },
        )
        .unwrap();
    }
    project.loop_range = TickRange::new(Tick::ZERO, Tick(2 * BAR));
    project.loop_on = true;
    project.validate().expect("valid Wind workload");
    project
}

#[test]
#[ignore = "timing: run in release with --ignored --nocapture"]
fn engine_cpu_wind() {
    let host = PluginHost::headless_fixture();
    if host.catalog().entries().is_empty() {
        assert_ne!(
            std::env::var("KOMPONIST_REQUIRE_FIXTURES").as_deref(),
            Ok("1")
        );
        eprintln!("skipping: build the bundles with scripts/build-test-plugins.sh");
        return;
    }
    // Use one callback thread so the percentages can be compared with the single-core budgets.
    for workload in [Workload::Mono, Workload::Poly, Workload::FourMono] {
        let project = project(&host, workload);
        let devices: Vec<_> = project
            .tracks
            .iter()
            .map(|track| track.channel.devices[0].id)
            .collect();
        let mut app = app(project, Box::new(PluginHost::headless_fixture()), 0);
        assert_eq!(app.settings().audio.sample_rate, 48_000);
        step_until(&mut app, "Wind devices ready", all_ok);
        for &device in &devices {
            assert!(app.engine().host().state_warning(device).is_none());
            wait_for_layout(&mut app, device);
            let poly = matches!(workload, Workload::Poly);
            assert_authored_plain(&app, device, "voices", f64::from(u8::from(poly)));
            if poly {
                assert_authored_plain(&app, device, "polyphony", 8.0);
            } else {
                assert_authored_plain(&app, device, "growl", 0.19);
                assert_authored_plain(&app, device, "vibrato", 12.0);
                assert_authored_plain(&app, device, "room", 0.25);
            }
        }
        measure(workload.label(), &mut app, BUFFER, &devices);
        app.shutdown();
    }
}
