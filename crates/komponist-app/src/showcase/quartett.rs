//! A four-bar answer to the electric piano. Each silent articulation change
//! precedes the first note of its phrase, including when playback starts at the clip.
use komponist_model::edits::{self, NewClip, NewClipContent, NewNote, NewTrack};
use komponist_model::{Hue, Project, Tick};
use std::sync::Arc;

/// Track and factory preset in Night Drive.
pub const TRACK: &str = "Cello";
/// The switch option is enabled only on this demo instance.
pub const PRESET: &str = "Quartet Desk";

pub(super) fn add_track(
    project: &mut Project,
    host: &komponist_session::device_host::PluginHost,
) -> Result<(), String> {
    let prepared = super::prepare_device(
        host,
        "quartett",
        Some(PRESET),
        &[("key_switches", 1.0)],
        &[],
    )?;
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
    .expect("showcase cello track");
    let notes = [
        (0, 8, 15, 64), // D♯0: pizzicato
        (4, 3, 48, 88),
        (10, 3, 55, 78),
        (20, 3, 52, 86),
        (26, 3, 55, 80),
        (32, 8, 12, 64), // C0: arco
        (34, 13, 57, 78),
        (48, 12, 52, 72),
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
            start: Tick::from_steps(4 * 16),
            length: Tick::from_steps(4 * 16),
            name: "Pizzicato · Arco".into(),
            content: NewClipContent::Midi {
                notes: notes.into(),
                take_name: String::new(),
            },
        },
    )
    .expect("showcase cello clip");
    let track = Arc::make_mut(next.tracks.iter_mut().find(|t| t.id == id).unwrap());
    track.channel.volume_db = -4.0;
    track.channel.pan = -0.18;
    let device = &mut track.channel.devices[0];
    *device = Arc::new(prepared.into_device(device.id));
    *project = next;
    Ok(())
}
