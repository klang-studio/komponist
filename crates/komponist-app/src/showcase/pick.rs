//! An open low E and short answering guitar strokes over the opening keys.
use komponist_model::edits::{self, NewClip, NewClipContent, NewNote, NewTrack};
use komponist_model::{Hue, Project, Tick};
use std::sync::Arc;

pub const TRACK: &str = "Steel";
pub const PRESET: &str = "Steel Strummer";

pub(super) fn add_track(
    project: &mut Project,
    host: &komponist_session::device_host::PluginHost,
) -> Result<(), String> {
    let prepared = super::prepare_device(host, "pick", Some(PRESET), &[], &[])?;
    let (next, track) = edits::add_track(
        project,
        NewTrack {
            name: Some(TRACK.into()),
            hue: Some(Hue::GREEN),
            instrument: Some(prepared.plugin.clone()),
            index: None,
            arm_exclusive: false,
        },
    )
    .expect("showcase guitar track");
    let mut notes = Vec::new();
    // Leave gaps for the tines. The eighth-note offbeats reverse the strum.
    for (step, length, velocity, chord) in [
        (0, 4, 91, &[40][..]),
        (6, 2, 80, &[52, 55, 59, 64]),
        (12, 3, 87, &[47, 52, 55, 59]),
        (16, 3, 85, &[43, 50, 55, 59]),
        (22, 2, 78, &[50, 55, 59, 64]),
        (28, 2, 83, &[47, 52, 55, 59]),
        (30, 2, 73, &[52, 55, 59, 64]),
    ] {
        notes.extend(chord.iter().map(|&pitch| NewNote {
            start: Tick::from_steps(step),
            length: Tick::from_steps(length),
            pitch,
            velocity,
        }));
    }
    let (mut next, _) = edits::add_clip(
        &next,
        track,
        NewClip {
            start: Tick::ZERO,
            length: Tick::from_steps(32),
            name: "Steel · Offbeats".into(),
            content: NewClipContent::Midi {
                notes,
                take_name: String::new(),
            },
        },
    )
    .expect("showcase guitar clip");
    let t = Arc::make_mut(next.tracks.iter_mut().find(|t| t.id == track).unwrap());
    t.channel.volume_db = -6.;
    t.channel.pan = -0.2;
    let id = t.channel.devices[0].id;
    t.channel.devices[0] = Arc::new(prepared.into_device(id));
    *project = next;
    Ok(())
}
