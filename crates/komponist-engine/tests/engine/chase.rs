//! Note chasing (WP-61): playback start, locate while playing and loop wrap start the notes that
//! sound across the new position; program swaps do not.

use komponist_engine::export::{BitDepth, ExportJob};
use komponist_engine::program::SeqNote;
use komponist_engine::testing::{EventLog, TestSine};
use komponist_engine::{Command, Program};
use komponist_model::{Tick, TickRange};

use crate::common::*;

/// 120 bpm at 48 kHz: 25 samples per tick, one bar = 96 000 samples.
const BAR_SAMPLES: u64 = 96_000;

/// A rig with a logged `TestSine` in slot 0, `p` installed, the playhead at `at`, then `Play`.
fn play_from(p: &Program, at: i64) -> (Rig, EventLog) {
    let mut rig = Rig::new(RATE, 512);
    let (sine, log) = TestSine::logged(1 << 16);
    rig.insert(0, sine);
    rig.set_program(p);
    rig.send(Command::Locate(Tick(at)));
    rig.send(Command::Play);
    (rig, log)
}

fn keys(log: &mut EventLog) -> Vec<(u64, &'static str, u8)> {
    notes(&drain(log))
        .into_iter()
        .map(|n| (n.0, n.1, n.2))
        .collect()
}

#[test]
fn play_inside_a_long_note_starts_it_with_its_remaining_length() {
    let p = program(
        120.0,
        vec![track(
            1,
            0,
            vec![
                note(0, 2 * BAR, 60),
                // Ended before the position: not chased.
                note(BAR / 2, 100, 62),
                // Ends exactly at the position: not chased.
                note(BAR / 2, BAR / 2, 64),
            ],
        )],
    );
    let (mut rig, mut log) = play_from(&p, BAR);
    rig.process(2 * BAR_SAMPLES as usize, 1000);
    assert_eq!(keys(&mut log), [(0, "on", 60), (BAR_SAMPLES, "off", 60)]);
    // The chased note sounds from the first frame.
    assert!(rig.l[0] != 0.0 || rig.l[1] != 0.0);
}

#[test]
fn locate_while_playing_chases_at_the_new_position() {
    let p = program(
        120.0,
        vec![track(
            1,
            0,
            vec![note(0, BAR / 4, 60), note(BAR, 2 * BAR, 67)],
        )],
    );
    let (mut rig, mut log) = play_from(&p, 0);
    rig.process(10_000, 1000);
    rig.send(Command::Locate(Tick(2 * BAR)));
    rig.process(10_000, 1000);
    // The note sounding at the locate ends there; the pad under the new position starts.
    assert_eq!(
        keys(&mut log),
        [(0, "on", 60), (10_000, "off", 60), (10_000, "on", 67)]
    );
}

#[test]
fn loop_wrap_chases_notes_that_started_before_the_loop_start() {
    let mut p = program(
        120.0,
        vec![track(
            1,
            0,
            vec![note(0, 3 * BAR, 60), note(BAR + BAR / 2, BAR / 4, 64)],
        )],
    );
    p.loop_range = TickRange::new(Tick(BAR), Tick(2 * BAR));
    p.loop_on = true;
    let (mut rig, mut log) = play_from(&p, BAR);
    // Two laps.
    rig.process(2 * BAR_SAMPLES as usize, 1000);
    let half = BAR_SAMPLES / 2;
    let quarter = BAR_SAMPLES / 4;
    assert_eq!(
        keys(&mut log),
        [
            (0, "on", 60),
            (half, "on", 64),
            (half + quarter, "off", 64),
            // Wrap: sequenced notes end at the loop end, the pad starts again at the loop start.
            (BAR_SAMPLES, "off", 60),
            (BAR_SAMPLES, "on", 60),
            (BAR_SAMPLES + half, "on", 64),
            (BAR_SAMPLES + half + quarter, "off", 64),
        ]
    );
}

#[test]
fn program_swap_does_not_chase() {
    let empty = program(120.0, vec![track(1, 0, vec![])]);
    let (mut rig, mut log) = play_from(&empty, 0);
    rig.process(1000, 500);
    // A note under the playhead appears (an edit while playing): it is not started mid-way.
    let edited = program(120.0, vec![track(1, 0, vec![note(0, BAR, 60)])]);
    rig.set_program(&edited);
    rig.process(1000, 500);
    assert_eq!(keys(&mut log), []);
}

#[test]
fn probability_applies_to_chased_notes() {
    let never = SeqNote {
        probability: 0,
        ..note(0, 2 * BAR, 60)
    };
    let p = program(120.0, vec![track(1, 0, vec![never, note(0, 2 * BAR, 62)])]);
    let (mut rig, mut log) = play_from(&p, BAR);
    rig.process(1000, 500);
    assert_eq!(keys(&mut log), [(0, "on", 62)]);
}

#[test]
fn chasing_scans_thousands_of_notes_without_allocating() {
    // 10 000 short notes before a long one: the scan runs inside `assert_no_alloc` (Rig).
    let mut notes: Vec<SeqNote> = (0..10_000).map(|i| note(i, 1, 40)).collect();
    notes.push(note(10_000, 100 * BAR, 72));
    let p = program(120.0, vec![track(1, 0, notes)]);
    let (mut rig, mut log) = play_from(&p, 20_000);
    rig.process(512, 512);
    assert_eq!(keys(&mut log), [(0, "on", 72)]);
}

#[test]
fn an_export_starting_inside_a_pad_renders_the_pad() {
    let p = program(120.0, vec![track(1, 0, vec![note(0, 4 * BAR, 60)])]);
    let mut rig = Rig::new(RATE, 512);
    rig.insert(0, TestSine::new());
    rig.set_program(&p);
    let dir = crate::export::dir("chase");
    let range = ExportJob::frames_of(
        &p.tempo_map,
        TickRange::new(Tick(BAR), Tick(2 * BAR)),
        RATE as u32,
    );
    let job = ExportJob {
        path: dir.join("pad.wav"),
        sample_rate: RATE as u32,
        range,
        tail: 0,
        bit_depth: BitDepth::Float32,
        normalize: None,
        dither: false,
    };
    let (result, _) = crate::export::run(&mut rig, &p, &job);
    result.expect("export");
    let wav = crate::export::read(&job.path);
    // The pad sounds from the first frame of the file to its end.
    let first = &wav.samples[..2 * 64];
    assert!(first.iter().any(|&x| x != 0.0), "silent start");
    let silent_frames = wav
        .samples
        .chunks(2)
        .collect::<Vec<_>>()
        .windows(64)
        .filter(|w| w.iter().all(|f| f[0] == 0.0 && f[1] == 0.0))
        .count();
    assert_eq!(silent_frames, 0);
}

#[test]
fn compiled_controller_lanes_chase_before_notes_at_transport_wrap() {
    use komponist_engine::compile::{self, NoEnv};
    use komponist_model::edits::{self, NewClip, NewClipContent, NewNote, NewTrack};
    use komponist_model::{ControllerKind, ControllerLane, Project, Tempo};
    use komponist_processor::EventKind;

    let mut project = Project::new("Controller loop");
    project.tempo = Tempo::new(120.0);
    project.loop_range = TickRange::new(Tick(10), Tick(30));
    project.loop_on = true;
    let demo = komponist_model::fixtures::demo_project();
    let instrument = demo.tracks[0].channel.devices[0].plugin.clone();
    let (project, track) = edits::add_track(
        &project,
        NewTrack {
            name: None,
            hue: None,
            instrument: Some(instrument),
            index: None,
            arm_exclusive: false,
        },
    )
    .unwrap();
    let (project, clip) = edits::add_clip(
        &project,
        track,
        NewClip {
            name: "Breath".into(),
            start: Tick::ZERO,
            length: Tick(40),
            content: NewClipContent::Midi {
                take_name: String::new(),
                notes: vec![NewNote {
                    start: Tick(5),
                    length: Tick(30),
                    pitch: 60,
                    velocity: 100,
                }],
            },
        },
    )
    .unwrap();
    let project = edits::set_take_controllers(
        &project,
        clip,
        vec![ControllerLane {
            kind: ControllerKind::Cc(2),
            high_resolution: true,
            linear: false,
            initial: None,
            points: vec![(Tick(2), (64 << 7) + 3), (Tick(20), (75 << 7) + 7)],
        }],
    )
    .unwrap();
    let program = compile::build(&project, None, &NoEnv);
    let slot = program.track(track).unwrap().instrument().unwrap().slot;
    let mut rig = Rig::new(RATE, 128);
    let (sine, mut log) = TestSine::logged(512);
    rig.insert(slot.0, sine);
    rig.set_program(&program);
    rig.send(Command::Locate(Tick(10)));
    rig.send(Command::Play);
    rig.process(501, 128);
    let log = drain(&mut log);
    let relevant = log
        .into_iter()
        .filter_map(|event| {
            use komponist_engine::testing::Logged;
            match event {
                Logged::Event {
                    frame,
                    kind: EventKind::Midi([0xb0, cc, value]),
                } => Some((frame, cc, value)),
                Logged::Event {
                    frame,
                    kind: EventKind::NoteOn { key, .. },
                } => Some((frame, 0, key)),
                _ => None,
            }
        })
        .collect::<Vec<_>>();
    assert_eq!(
        relevant,
        [
            (0, 2, 64),
            (0, 34, 3),
            (0, 0, 60),
            (250, 2, 75),
            (250, 34, 7),
            (500, 2, 64),
            (500, 34, 3),
            (500, 0, 60),
        ]
    );
}

#[test]
fn removing_a_bend_schedule_centres_pitch_without_retriggering_notes() {
    use komponist_engine::compile::{self, NoEnv};
    use komponist_engine::testing::Logged;
    use komponist_model::edits;
    use komponist_model::{ControllerKind, ControllerLane, Tempo};
    use komponist_processor::EventKind;

    let mut project = komponist_model::fixtures::demo_project();
    project.tempo = Tempo::new(120.0);
    project.loop_on = false;
    let track = project.tracks[1].id;
    let clip = &project.tracks[1].clips[0];
    let (id, start) = (clip.id, clip.start);
    let bent = edits::set_take_controllers(
        &project,
        id,
        vec![ControllerLane {
            kind: ControllerKind::PitchBend,
            high_resolution: false,
            linear: false,
            initial: None,
            points: vec![(Tick::ZERO, 8193)],
        }],
    )
    .unwrap();
    let p = compile::build(&bent, None, &NoEnv);
    let slot = p.track(track).unwrap().instrument().unwrap().slot;
    let mut rig = Rig::new(RATE, 128);
    let (sine, mut log) = TestSine::logged(512);
    rig.insert(slot.0, sine);
    rig.set_program(&p);
    rig.send(Command::Locate(start));
    rig.send(Command::Play);
    rig.process(10, 128);
    // Force a fresh clip allocation while preserving the original controller data.
    let same = edits::set_clip_length(&bent, id, clip.length).unwrap();
    let same = compile::build(&same, Some(&p), &NoEnv);
    rig.set_program(&same);
    rig.process(10, 128);
    let restored = compile::build(&project, Some(&same), &NoEnv);
    rig.set_program(&restored);
    rig.process(10, 128);
    let events = drain(&mut log);
    assert!(!events.iter().any(|event| matches!(event,
        Logged::Event { frame, kind: EventKind::NoteOn { .. } } if *frame >= 10
    )));
    let bends: Vec<_> = events
        .into_iter()
        .filter_map(|event| match event {
            Logged::Event {
                frame,
                kind: EventKind::Midi([0xe0, fine, coarse]),
            } => Some((frame, fine, coarse)),
            _ => None,
        })
        .collect();
    assert_eq!(bends, [(0, 1, 64), (20, 0, 64)]);
}
