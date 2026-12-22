//! Wind performances in Night Drive, from a slurred tenor line to polyphonic brass hits.
use komponist_model::edits::{self, NewClip, NewClipContent, NewNote, NewTrack};
use komponist_model::{ControllerKind, ControllerLane, Hue, Project, Tick};
use std::sync::Arc;

/// Track and factory preset in Night Drive.
pub const TRACK: &str = "Tenor";
/// Factory starting point for the tenor's MIDI-controlled breath performance.
pub const PRESET: &str = "Tenor Sax";

/// Polyphonic brass response in the second half.
pub const BRASS: &str = "Trumpet";

/// Flute response before the brass entrance.
pub const FLUTE: &str = "Flute";

enum Part {
    Tenor,
    Flute,
    Trumpet,
}

pub(super) fn add_track(
    project: &mut Project,
    host: &komponist_session::device_host::PluginHost,
) -> Result<(), String> {
    add_part(project, Part::Tenor, host)?;
    add_part(project, Part::Flute, host)?;
    add_part(project, Part::Trumpet, host)
}

fn add_part(
    project: &mut Project,
    part: Part,
    host: &komponist_session::device_host::PluginHost,
) -> Result<(), String> {
    let (name, preset, bar, clip, level, pan) = match part {
        Part::Trumpet => (BRASS, BRASS, 10, "Trumpet · Call", -16.02, -0.18),
        Part::Tenor => (TRACK, PRESET, 2, "Tenor · Legato", -12.02, 0.18),
        Part::Flute => (FLUTE, FLUTE, 6, "Flute · Octave", -16.02, 0.12),
    };
    let player: &[(&str, f64)] = match part {
        Part::Tenor => &[("source", 1.0), ("controller", 0.0), ("growl", 0.12)],
        Part::Trumpet => &[("voices", 1.0)],
        Part::Flute => &[],
    };
    let prepared = super::prepare_device(host, "wind", Some(preset), player, &[])?;
    let (next, id) = edits::add_track(
        project,
        NewTrack {
            name: Some(name.into()),
            hue: Some(Hue::GREEN),
            instrument: Some(prepared.plugin.clone()),
            index: None,
            arm_exclusive: false,
        },
    )
    .expect("showcase wind track");
    let notes: &[(i64, i64, u8, u8)] = match part {
        // Syncopated A-minor and G voicings answer the Chapel organ.
        Part::Trumpet => &[
            (2, 2, 60, 75),
            (2, 2, 64, 82),
            (2, 2, 69, 80),
            (9, 2, 57, 78),
            (9, 2, 64, 83),
            (9, 2, 72, 81),
            (19, 2, 59, 74),
            (19, 2, 62, 78),
            (19, 2, 67, 82),
            (26, 3, 55, 74),
            (26, 3, 62, 80),
            (26, 3, 71, 84),
        ],
        Part::Flute => &[
            (2, 4, 64, 62),
            (5, 6, 76, 80),
            (10, 5, 74, 73),
            (14, 6, 72, 68),
            (23, 6, 69, 58),
        ],
        Part::Tenor => &[
            (2, 3, 57, 78),
            (5, 3, 60, 83),
            (8, 6, 64, 91),
            (17, 3, 62, 75),
            (23, 6, 60, 68),
        ],
    };
    let notes = notes
        .iter()
        .map(|&(start, length, pitch, velocity)| NewNote {
            start: Tick::from_steps(start),
            length: Tick::from_steps(length),
            pitch,
            velocity,
        })
        .collect();
    let (mut next, clip_id) = edits::add_clip(
        &next,
        id,
        NewClip {
            start: Tick::from_steps(bar * 16),
            length: Tick::from_steps(2 * 16),
            name: clip.into(),
            content: NewClipContent::Midi {
                notes,
                take_name: String::new(),
            },
        },
    )
    .expect("showcase wind clip");
    if matches!(part, Part::Tenor) {
        // Bind the opening phrase with the piano roll's sixteenth-note grid.
        let (_, clip) = next.find_clip(clip_id).expect("tenor clip");
        let komponist_model::ClipContent::Midi(midi) = &clip.content else {
            unreachable!()
        };
        let phrase: Vec<_> = midi
            .active()
            .notes
            .iter()
            .take(3)
            .map(|note| note.id)
            .collect();
        next = edits::legato_notes(&next, clip_id, &phrase, Tick::from_steps(1))
            .expect("tenor legato");
        // Keep the breath continuous across the slur, then give each answer its own attack.
        let breath = ControllerLane {
            kind: ControllerKind::Cc(2),
            high_resolution: false,
            linear: true,
            initial: None,
            points: [
                (0, 0),
                (2, 64),
                (6, 79),
                (9, 94),
                (12, 87),
                (14, 70),
                (16, 0),
                (17, 73),
                (19, 62),
                (21, 0),
                (23, 58),
                (25, 82),
                (28, 57),
                (30, 0),
            ]
            .map(|(step, value)| (Tick::from_steps(step), value << 7))
            .into(),
        };
        // Bend gently into the sustained answer, then settle back to concert pitch.
        let bend = ControllerLane {
            kind: ControllerKind::PitchBend,
            high_resolution: false,
            linear: true,
            initial: None,
            points: [
                (0, 8192),
                (8, 8192),
                (10, 7520),
                (12, 8192),
                (23, 8192),
                (26, 8600),
                (29, 8192),
            ]
            .map(|(step, value)| (Tick::from_steps(step), value))
            .into(),
        };
        next = edits::set_take_controllers(&next, clip_id, vec![breath, bend])
            .expect("showcase tenor controller performance");
    }
    let track = Arc::make_mut(next.tracks.iter_mut().find(|t| t.id == id).unwrap());
    track.channel.volume_db = level;
    track.channel.pan = pan;
    let device = &mut track.channel.devices[0];
    *device = Arc::new(prepared.into_device(device.id));
    *project = next;
    Ok(())
}
