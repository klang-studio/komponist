//! Paired two-bar answers with overlapping notes for the mono breath model.
use komponist_model::edits::{self, NewClip, NewClipContent, NewNote, NewTrack};
use komponist_model::{Hue, Project, Tick};
use std::sync::Arc;

/// Track and factory preset in Night Drive.
pub const TRACK: &str = "Tenor";
/// Automatic breath keeps the phrase playable without recorded controllers.
pub const PRESET: &str = "Tenor Sax";

/// Brass response in the second half.
pub const BRASS: &str = "Trumpet";

pub(super) fn add_track(
    project: &mut Project,
    host: &komponist_session::device_host::PluginHost,
) -> Result<(), String> {
    add_part(project, false, host)?;
    add_part(project, true, host)
}

fn add_part(
    project: &mut Project,
    brass: bool,
    host: &komponist_session::device_host::PluginHost,
) -> Result<(), String> {
    let (name, preset, bar, clip, level, pan) = if brass {
        (BRASS, BRASS, 10, "Trumpet · Call", -10.0, -0.18)
    } else {
        (TRACK, PRESET, 2, "Tenor · Legato", -6.0, 0.18)
    };
    let prepared = super::prepare_device(host, "wind", Some(preset), &[], &[])?;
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
    let notes = if brass {
        [
            (2, 3, 64, 76),
            (6, 3, 67, 86),
            (10, 7, 69, 92),
            (16, 4, 67, 78),
            (23, 5, 64, 72),
        ]
    } else {
        [
            (2, 4, 57, 78),
            (5, 4, 60, 83),
            (8, 6, 64, 91),
            (17, 3, 62, 75),
            (23, 6, 60, 68),
        ]
    }
    .map(|(start, length, pitch, velocity)| NewNote {
        start: Tick::from_steps(start),
        length: Tick::from_steps(length),
        pitch,
        velocity,
    });
    let (mut next, _) = edits::add_clip(
        &next,
        id,
        NewClip {
            start: Tick::from_steps(bar * 16),
            length: Tick::from_steps(2 * 16),
            name: clip.into(),
            content: NewClipContent::Midi {
                notes: notes.into(),
                take_name: String::new(),
            },
        },
    )
    .expect("showcase wind clip");
    let track = Arc::make_mut(next.tracks.iter_mut().find(|t| t.id == id).unwrap());
    track.channel.volume_db = level;
    track.channel.pan = pan;
    let device = &mut track.channel.devices[0];
    *device = Arc::new(prepared.into_device(device.id));
    *project = next;
    Ok(())
}
