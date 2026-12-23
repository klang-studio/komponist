//! MIDI file export (#743): what clips play, as a type 1 Standard MIDI File.
//!
//! Notes and controllers come from the engine's own schedules, so clip loops, transposition,
//! velocity changes, step patterns and linear controller ramps are in the file as they sound. MIDI
//! effects, automation and the mixer are not: a MIDI file has the performance, not the sound.

use std::sync::Arc;

use komponist_engine::compile::compile_notes;
use komponist_engine::controller_schedule::ControllerSchedule;
use komponist_model::edits::NewNote;
use komponist_model::midi_file::{self, MAX_EVENTS, Performance};
use komponist_model::{Clip, ClipContent, ClipId, Project, Tick, TrackId, TrackKind};

/// What to export.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MidiScope {
    /// Every MIDI track with clips.
    Project,
    /// These tracks, in display order.
    Tracks(Vec<TrackId>),
    /// One clip, from its start and also when it is muted.
    Clip(ClipId),
}

/// Why nothing was exported.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MidiExportError {
    /// The scope holds no MIDI or step clips.
    Empty,
    /// More than [`MAX_EVENTS`] notes and controller changes: a short loop fills a huge clip.
    TooLarge,
}

impl MidiScope {
    /// The clip, the only track or the project: what the file is named after.
    pub fn name(&self, project: &Project) -> String {
        let name = match self {
            MidiScope::Project => None,
            MidiScope::Tracks(tracks) => match tracks.as_slice() {
                [track] => project.track(*track).map(|track| &track.name),
                _ => None,
            },
            MidiScope::Clip(clip) => project.find_clip(*clip).map(|(_, clip)| &clip.name),
        };
        name.unwrap_or(&project.name).clone()
    }
}

/// The bytes of a `.mid` file with what `scope` plays.
pub fn midi_bytes(project: &Project, scope: &MidiScope) -> Result<Vec<u8>, MidiExportError> {
    // Notes and controller changes left for the whole file.
    let mut room = MAX_EVENTS;
    let performances = match scope {
        MidiScope::Clip(id) => {
            let (_, clip) = project.find_clip(*id).ok_or(MidiExportError::Empty)?;
            let mut clip = Clip::clone(clip);
            clip.start = Tick::ZERO;
            clip.mute = false;
            performance(clip.name.clone(), &[Arc::new(clip)], &mut room)?
                .into_iter()
                .collect()
        }
        MidiScope::Project | MidiScope::Tracks(_) => {
            let mut performances = Vec::new();
            for track in &project.tracks {
                let wanted = match scope {
                    MidiScope::Tracks(tracks) => tracks.contains(&track.id),
                    _ => true,
                };
                if wanted && track.kind == TrackKind::Midi {
                    performances.extend(performance(track.name.clone(), &track.clips, &mut room)?);
                }
            }
            performances
        }
    };
    if performances.is_empty() {
        return Err(MidiExportError::Empty);
    }
    let name = scope.name(project);
    midi_file::write(&name, project.tempo, project.meter, &performances)
        .ok_or(MidiExportError::TooLarge)
}

/// What `clips` of one track play, or `None` without an unmuted MIDI or step clip.
fn performance(
    name: String,
    clips: &[Arc<Clip>],
    room: &mut usize,
) -> Result<Option<Performance>, MidiExportError> {
    let clips: Vec<_> = clips
        .iter()
        .filter(|clip| !clip.mute && !matches!(clip.content, ClipContent::Audio(_)))
        .map(certain_steps)
        .collect();
    let Some(end) = clips.iter().map(|clip| clip.end()).max() else {
        return Ok(None);
    };
    let schedule = compile_notes(&clips);
    *room = room
        .checked_sub(schedule.len())
        .ok_or(MidiExportError::TooLarge)?;
    let notes = schedule
        .iter()
        .map(|note| NewNote {
            start: note.start,
            length: note.length,
            pitch: note.key,
            velocity: note.velocity,
        })
        .collect();
    let mut controllers = Vec::new();
    let complete =
        ControllerSchedule::compile(&clips).for_each_change(|at, kind, high_resolution, value| {
            let fits = controllers.len() < *room;
            if fits {
                controllers.push((at, kind, high_resolution, value));
            }
            fits
        });
    if !complete {
        return Err(MidiExportError::TooLarge);
    }
    *room -= controllers.len();
    Ok(Some(Performance {
        name,
        notes,
        controllers,
        end,
    }))
}

/// A file cannot roll dice: steps that never play are left out and the others always play, as in
/// [`komponist_model::edits::step_clip_to_midi`].
fn certain_steps(clip: &Arc<Clip>) -> Arc<Clip> {
    let mut clip = Arc::clone(clip);
    if matches!(clip.content, ClipContent::Step(_))
        && let ClipContent::Step(steps) = &mut Arc::make_mut(&mut clip).content
    {
        for step in steps.rows.iter_mut().flat_map(|row| &mut row.steps) {
            step.on &= step.probability > 0;
        }
    }
    clip
}

#[cfg(test)]
mod tests {
    use komponist_model::edits::{self, ClipProp, NewClip, NewClipContent, NewTrack, StepProp};
    use komponist_model::midi_file::MidiFile;
    use komponist_model::{ControllerKind, ControllerLane};

    use super::*;

    const BAR: i64 = 3840;

    fn new_track(p: &Project, name: &str) -> (Project, TrackId) {
        let spec = NewTrack {
            name: Some(name.into()),
            hue: None,
            instrument: None,
            index: None,
            arm_exclusive: false,
        };
        edits::add_track(p, spec).unwrap()
    }

    fn clip(p: &Project, track: TrackId, start: i64, content: NewClipContent) -> (Project, ClipId) {
        let spec = NewClip {
            start: Tick(start),
            length: Tick(BAR),
            name: "Clip".into(),
            content,
        };
        edits::add_clip(p, track, spec).unwrap()
    }

    fn midi(notes: &[(i64, i64, u8, u8)]) -> NewClipContent {
        NewClipContent::Midi {
            notes: notes
                .iter()
                .map(|&(start, length, pitch, velocity)| NewNote {
                    start: Tick(start),
                    length: Tick(length),
                    pitch,
                    velocity,
                })
                .collect(),
            take_name: String::new(),
        }
    }

    fn exported(p: &Project, scope: MidiScope) -> MidiFile {
        MidiFile::parse(&midi_bytes(p, &scope).unwrap()).unwrap()
    }

    fn starts(file: &MidiFile, part: usize) -> Vec<(i64, i64, u8, u8)> {
        file.parts[part]
            .notes
            .iter()
            .map(|n| (n.start.0, n.length.0, n.pitch, n.velocity))
            .collect()
    }

    #[test]
    fn a_looped_transposed_clip_exports_what_it_plays() {
        let (p, track) = new_track(&Project::new("Song"), "Keys");
        let (p, id) = clip(
            &p,
            track,
            BAR,
            midi(&[(0, 1500, 60, 100), (1000, 100, 127, 100)]),
        );
        let p = edits::set_clip_loop(&p, id, Some(Tick(1440)), Tick(BAR)).unwrap();
        let p = edits::set_clip_prop(&p, id, ClipProp::Transpose(2)).unwrap();
        let p = edits::set_clip_prop(&p, id, ClipProp::VelocityPct(-50)).unwrap();
        let file = exported(&p, MidiScope::Clip(id));
        // 127 + 2 is no key; the last repetition is cut at the clip end.
        let expected = [(0, 1440, 62, 50), (1440, 1440, 62, 50), (2880, 960, 62, 50)];
        assert_eq!(starts(&file, 0), expected);
        assert_eq!(file.parts[0].end, Tick(BAR));
        assert_eq!(file.parts[0].name.as_deref(), Some("Clip"));
        // On its track the clip keeps its place in the song.
        let file = exported(&p, MidiScope::Tracks(vec![track]));
        assert_eq!(starts(&file, 0)[0], (BAR, 1440, 62, 50));
        assert_eq!(file.parts[0].name.as_deref(), Some("Keys"));
    }

    #[test]
    fn step_clips_export_their_hits_without_chance() {
        let (p, track) = new_track(&Project::new("Song"), "Drums");
        let (mut p, id) = clip(&p, track, 0, NewClipContent::Step { rows: Vec::new() });
        for (step, probability) in [(0, 100), (4, 50), (8, 0)] {
            for prop in [
                StepProp::On(true),
                StepProp::Probability(probability),
                StepProp::Ratchet(2),
            ] {
                p = edits::set_step(&p, id, 0, step, prop).unwrap();
            }
        }
        let file = exported(&p, MidiScope::Project);
        let starts: Vec<_> = starts(&file, 0).iter().map(|n| n.0).collect();
        assert_eq!(starts, [0, 120, 960, 1080]);
    }

    #[test]
    fn controllers_export_with_loops_ramps_and_the_bend_reset() {
        let (p, track) = new_track(&Project::new("Song"), "Lead");
        let (p, id) = clip(&p, track, 0, midi(&[(0, 100, 60, 100)]));
        let lane = |kind, linear, points: &[(i64, u16)]| ControllerLane {
            kind,
            high_resolution: false,
            linear,
            initial: None,
            points: points.iter().map(|&(at, v)| (Tick(at), v)).collect(),
        };
        let lanes = vec![
            lane(ControllerKind::Cc(1), true, &[(0, 0), (400, 4 << 7)]),
            lane(ControllerKind::PitchBend, false, &[(10, 16383)]),
        ];
        let p = edits::set_take_controllers(&p, id, lanes).unwrap();
        let p = edits::set_clip_loop(&p, id, Some(Tick(BAR / 2)), Tick(BAR)).unwrap();
        let file = exported(&p, MidiScope::Clip(id));
        let points = |kind| {
            let lanes = &file.parts[0].controllers;
            let lane = lanes.iter().find(|lane| lane.kind == kind).unwrap();
            lane.points
                .iter()
                .map(|&(at, v)| (at.0, v))
                .collect::<Vec<_>>()
        };
        let modulation = points(ControllerKind::Cc(1));
        assert_eq!(
            modulation.len(),
            10,
            "five wire values per pass: {modulation:?}"
        );
        assert_eq!(modulation[5], (BAR / 2, 0));
        // The bend is centred between the passes and after the clip.
        assert_eq!(
            points(ControllerKind::PitchBend),
            [
                (10, 16383),
                (BAR / 2, 8192),
                (BAR / 2 + 10, 16383),
                (BAR, 8192)
            ]
        );
    }

    #[test]
    fn a_scope_without_midi_is_empty_and_muted_clips_only_export_alone() {
        let empty = Project::new("Song");
        assert_eq!(
            midi_bytes(&empty, &MidiScope::Project),
            Err(MidiExportError::Empty)
        );
        let (p, track) = new_track(&empty, "Keys");
        let (p, id) = clip(&p, track, 0, midi(&[(0, 100, 60, 100)]));
        let p = edits::set_clips_muted(&p, &[id], true).unwrap();
        assert_eq!(
            midi_bytes(&p, &MidiScope::Tracks(vec![track])),
            Err(MidiExportError::Empty)
        );
        assert_eq!(exported(&p, MidiScope::Clip(id)).parts.len(), 1);
    }

    #[test]
    fn a_tiny_controller_loop_in_a_huge_clip_is_too_large() {
        let (p, track) = new_track(&Project::new("Song"), "Lead");
        let (p, id) = clip(&p, track, 0, midi(&[]));
        let lane = ControllerLane {
            kind: ControllerKind::Cc(1),
            high_resolution: false,
            linear: false,
            initial: None,
            points: vec![(Tick(0), 64 << 7)],
        };
        let p = edits::set_take_controllers(&p, id, vec![lane]).unwrap();
        let end = komponist_model::MAX_DOC_TICK;
        let p = edits::set_clip_loop(&p, id, Some(Tick(1)), end).unwrap();
        assert_eq!(
            midi_bytes(&p, &MidiScope::Clip(id)),
            Err(MidiExportError::TooLarge)
        );
    }

    #[test]
    fn the_demo_project_exports_every_midi_track() {
        let p = komponist_model::fixtures::demo_project();
        let file = exported(&p, MidiScope::Project);
        let expected: Vec<_> = p
            .tracks
            .iter()
            .filter(|t| t.kind == TrackKind::Midi && !t.clips.is_empty())
            .map(|t| Some(t.name.clone()))
            .collect();
        let names: Vec<_> = file.parts.iter().map(|part| part.name.clone()).collect();
        assert_eq!(names, expected);
        assert_eq!(file.tempo, Some(p.tempo));
        assert_eq!(file.meter, Some(p.meter));
    }
}
