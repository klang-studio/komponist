//! A two-bar tenor answer with overlapping notes for the mono breath model.
use komponist_model::edits::{self, NewClip, NewClipContent, NewNote, NewTrack};
use komponist_model::{Hue, Project, Tick};
use std::sync::Arc;

/// Track and factory preset in Night Drive.
pub const TRACK: &str = "Tenor";
/// Automatic breath keeps the phrase playable without recorded controllers.
pub const PRESET: &str = "Tenor Sax";

pub(super) fn add_track(
    project: &mut Project,
    host: &komponist_session::device_host::PluginHost,
) -> Result<(), String> {
    let prepared = super::prepare_device(host, "wind", Some(PRESET), &[], &[])?;
    let (next, id) = edits::add_track(
        project,
        NewTrack {
            name: Some(TRACK.into()),
            hue: Some(Hue::GREEN),
            instrument: Some(prepared.plugin.clone()),
            index: None,
            arm_exclusive: false,
        },
    )
    .expect("showcase tenor track");
    let notes = [
        (2, 4, 57, 78),
        (5, 4, 60, 83),
        (8, 6, 64, 91),
        (17, 3, 62, 75),
        (23, 6, 60, 68),
    ]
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
            start: Tick::from_steps(2 * 16),
            length: Tick::from_steps(2 * 16),
            name: "Tenor · Legato".into(),
            content: NewClipContent::Midi {
                notes: notes.into(),
                take_name: String::new(),
            },
        },
    )
    .expect("showcase tenor clip");
    let track = Arc::make_mut(next.tracks.iter_mut().find(|t| t.id == id).unwrap());
    track.channel.volume_db = -6.0;
    track.channel.pan = 0.18;
    let device = &mut track.channel.devices[0];
    *device = Arc::new(prepared.into_device(device.id));
    *project = next;
    Ok(())
}
