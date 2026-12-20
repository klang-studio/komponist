//! Frame time of the app with the arrangement showing 16 tracks with 200 clips and 10 000 notes
//! (WP-40 "Done when", WP-61, ARCHITECTURE §9.2: UI frame ≤ 8 ms). Measured in release builds:
//!
//! ```text
//! cargo test --release -p komponist-app --test arrangement_perf -- --ignored --nocapture
//! ```
//!
//! The whole UI frame (`App::show`: shell, transport, arrangement with every clip visible,
//! placeholders of the other views) plus egui's tessellation, on one thread, at 1× and 2×: the
//! first frame (clip previews built) and the median and worst of the following ones (previews
//! cached).
//!
//! The budgets are those of ARCHITECTURE §9.2 times `KOMPONIST_TEST_TIME_SCALE` (default 1): the
//! nightly job (#229) runs this suite on a shared CI runner with a larger factor.

use std::sync::Arc;
use std::time::{Duration, Instant};

use egui::{Context, RawInput, Rect, pos2, vec2};
use komponist_app::actions::{SelectMode, SelectionChange};
use komponist_app::{Action, App, TransportAction, UiAction};
use komponist_model::fixtures::demo_project;
use komponist_model::{Clip, ClipContent, ClipId, MidiClip, Note, NoteId, Project, Take, Tick};

#[cfg(debug_assertions)]
#[global_allocator]
static ALLOC: assert_no_alloc::AllocDisabler = assert_no_alloc::AllocDisabler;

const TRACKS: usize = 16;
const CLIPS: usize = 200;
const NOTES_PER_CLIP: usize = 50;
const BAR: i64 = komponist_model::Meter::FOUR_FOUR.ticks_per_bar();
const FRAMES: usize = 60;
const BUDGET: Duration = Duration::from_millis(8);

/// The demo's six tracks plus ten, with 200 one-bar clips of 50 notes (10 000 notes) dealt round
/// the tracks (12 or 13 per track).
fn big_project() -> Project {
    let mut p = demo_project();
    while p.tracks.len() < TRACKS {
        let t = Arc::clone(&p.tracks[p.tracks.len() % 6]);
        let mut t = komponist_model::Track::clone(&t);
        t.id = komponist_model::TrackId(p.alloc_id().expect("fixture identifiers"));
        // Own devices (the engine plays every track).
        for d in &mut t.channel.devices {
            Arc::make_mut(d).id =
                komponist_model::DeviceId(p.alloc_id().expect("fixture identifiers"));
        }
        p.tracks.push(Arc::new(t));
    }
    let template = Clip::clone(&p.tracks[2].clips[0]);
    let mut seed = 0x2545_f491_u64;
    let mut next = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    let mut clips: Vec<Vec<Arc<Clip>>> = vec![Vec::new(); TRACKS];
    for ci in 0..CLIPS {
        let mut notes: Vec<Note> = (0..NOTES_PER_CLIP)
            .map(|n| Note {
                id: NoteId(p.alloc_id().expect("fixture identifiers")),
                start: Tick((n as i64 * BAR) / NOTES_PER_CLIP as i64),
                length: Tick::from_steps(1 + (next() % 4) as i64),
                pitch: 40 + (next() % 40) as u8,
                velocity: 1 + (next() % 127) as u8,
            })
            .collect();
        notes.sort_by_key(|n| (n.start, n.pitch));
        let mut c = template.clone();
        c.id = ClipId(p.alloc_id().expect("fixture identifiers"));
        c.start = Tick((ci / TRACKS) as i64 * BAR);
        c.length = Tick(BAR);
        c.loop_length = None;
        c.content = ClipContent::Midi(MidiClip {
            takes: vec![Take {
                name: String::new(),
                controllers: Vec::new(),
                notes: Arc::new(notes),
            }],
            active_take: 0,
        });
        clips[ci % TRACKS].push(Arc::new(c));
    }
    for (ti, clips) in clips.into_iter().enumerate() {
        let mut t = komponist_model::Track::clone(&p.tracks[ti]);
        t.clips = clips;
        p.tracks[ti] = Arc::new(t);
    }
    p
}

fn input(frame: usize) -> RawInput {
    RawInput {
        screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1920.0, 1080.0))),
        time: Some(frame as f64 / 60.0),
        ..Default::default()
    }
}

/// One frame: the app's UI pass and its tessellation.
fn frame(ctx: &Context, app: &mut App, n: usize) -> Duration {
    let start = Instant::now();
    let mut out = ctx.run_ui(input(n), |ui| app.show(ui));
    out.textures_delta.clear();
    let prims = ctx.tessellate(out.shapes, out.pixels_per_point);
    let t = start.elapsed();
    assert!(!prims.is_empty());
    t
}

/// What the frame shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Case {
    /// The arrangement alone, nothing selected.
    Idle,
    /// The arrangement alone, every clip selected.
    AllSelected,
    /// Playing on the null backend (16 hexa tracks in real time on the audio thread), the
    /// dock open with one clip in the piano roll: playhead, meters and both canvases move.
    Playing,
    /// Playback with four shown, densely sampled lanes on every track.
    Automation,
}

fn measure(ppp: f32, case: Case) -> (Duration, Duration, Duration) {
    let ctx = Context::default();
    komponist_ui::install(&ctx);
    ctx.set_pixels_per_point(ppp);
    let mut project = big_project();
    if case == Case::Automation {
        add_dense_automation(&mut project);
    }
    let mut app = App::headless(project);
    // 56 px per bar: all 13 bars of every track in the 1154 px of timeline.
    app.ui_mut().arrangement.px_per_bar = 56.0;
    app.ui_mut().layout.dock_open = case == Case::Playing;
    if case == Case::Playing {
        let clip = app.project().tracks[2].clips[0].id;
        app.dispatch(Action::Ui(UiAction::OpenClip(clip)));
        app.dispatch(Action::Transport(TransportAction::TogglePlay));
    }
    if case == Case::Automation {
        app.dispatch(Action::Transport(TransportAction::TogglePlay));
    }
    if case == Case::AllSelected {
        let clips = app
            .project()
            .tracks
            .iter()
            .flat_map(|t| t.clips.iter().map(|c| c.id))
            .collect();
        app.dispatch(Action::Ui(UiAction::Select(SelectionChange::Clips {
            clips,
            mode: SelectMode::Replace,
        })));
    }
    // Fonts and icons.
    ctx.run_ui(input(0), |_| {}).textures_delta.clear();
    let first = frame(&ctx, &mut app, 1);
    let mut times: Vec<Duration> = (2..2 + FRAMES).map(|n| frame(&ctx, &mut app, n)).collect();
    times.sort();
    (first, times[FRAMES / 2], times[FRAMES - 1])
}

#[test]
fn the_big_project_has_16_tracks_200_clips_and_10_000_notes() {
    let p = big_project();
    let clips: usize = p.tracks.iter().map(|t| t.clips.len()).sum();
    let notes: usize = p
        .tracks
        .iter()
        .flat_map(|t| &t.clips)
        .map(|c| match &c.content {
            ClipContent::Midi(m) => m.active().notes.len(),
            ClipContent::Step(_) | ClipContent::Audio(_) => 0,
        })
        .sum();
    assert_eq!((p.tracks.len(), clips, notes), (TRACKS, CLIPS, 10_000));
}

#[test]
#[ignore = "timing: run in release with --ignored --nocapture"]
fn frame_time_with_200_clips_and_10_000_notes() {
    let mut worst_median = Duration::ZERO;
    for ppp in [1.0, 2.0] {
        for case in [Case::Idle, Case::AllSelected, Case::Playing] {
            let (first, median, max) = measure(ppp, case);
            println!(
                "{ppp}x, {case:?}: first frame {:.2} ms, median {:.2} ms, worst {:.2} ms",
                first.as_secs_f64() * 1e3,
                median.as_secs_f64() * 1e3,
                max.as_secs_f64() * 1e3,
            );
            worst_median = worst_median.max(median);
        }
    }
    if cfg!(debug_assertions) {
        println!("(debug build: the budget is checked in release builds only)");
    } else {
        let budget = komponist_testkit::scaled(BUDGET);
        assert!(
            worst_median < budget,
            "median frame {worst_median:?} over {budget:?}"
        );
    }
}

fn add_dense_automation(project: &mut Project) {
    use komponist_model::automation::{
        AutomationMode, AutomationTarget, LANE_HEIGHT_DEFAULT, Lane, LaneId, Point, Points,
    };
    use komponist_model::params::ParamId;

    let tracks = project.tracks.clone();
    let points = Points::new(
        (0..2_000)
            .map(|i| Point::linear(Tick(i * 20), ((i % 37) as f32) / 36.0))
            .collect(),
    );
    for (index, track) in tracks.iter().enumerate() {
        let device = track
            .channel
            .devices
            .first()
            .expect("fixture instrument")
            .id;
        let targets = [
            AutomationTarget::Volume,
            AutomationTarget::Pan,
            AutomationTarget::Param {
                device,
                param: ParamId::new("feedback"),
            },
            AutomationTarget::Param {
                device,
                param: ParamId::new("op1_attack"),
            },
        ];
        let lanes = targets
            .into_iter()
            .map(|target| {
                Arc::new(Lane {
                    id: LaneId(project.alloc_id().expect("fixture identifiers")),
                    target,
                    label: String::from("Automation"),
                    mode: AutomationMode::Read,
                    points: points.clone(),
                    height: LANE_HEIGHT_DEFAULT,
                })
            })
            .collect();
        let track = Arc::make_mut(&mut project.tracks[index]);
        track.automation.shown = true;
        track.automation.lanes = lanes;
    }
}

#[test]
#[ignore = "timing: run in release with --ignored --nocapture"]
fn frame_time_with_dense_automation_lanes() {
    for ppp in [1.0, 2.0] {
        let (first, median, max) = measure(ppp, Case::Automation);
        println!(
            "{ppp}x, automation: first frame {:.2} ms, median {:.2} ms, worst {:.2} ms",
            first.as_secs_f64() * 1e3,
            median.as_secs_f64() * 1e3,
            max.as_secs_f64() * 1e3,
        );
        if !cfg!(debug_assertions) {
            let (median_budget, budget) = (
                komponist_testkit::scaled(Duration::from_millis(2)),
                komponist_testkit::scaled(BUDGET),
            );
            assert!(
                median < median_budget,
                "median frame {median:?} over {median_budget:?}"
            );
            assert!(max < budget, "worst frame {max:?} over {budget:?}");
        }
    }
}
