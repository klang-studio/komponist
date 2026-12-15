//! Soft, syncopated electric piano chords leave the second half to Pixel.
use std::sync::Arc;

use komponist_model::edits::{self, NewClip, NewClipContent, NewNote, NewTrack};
use komponist_model::{Hue, Project, Tick};

use super::prepare_device;

/// Name of the track.
pub const TRACK: &str = "Tines";
/// The factory preset it plays.
pub const PRESET: &str = "Velvet";
/// Its volume in dB (set by `render_levels`).
const VOLUME_DB: f32 = -4.0;
pub(super) fn add_track(
    project: &mut Project,
    host: &komponist_session::device_host::PluginHost,
) -> Result<(), String> {
    let prepared = prepare_device(host, "forte", Some(PRESET), &[], &[])?;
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
    .expect("showcase forte track");
    let mut notes = Vec::new();
    for bar in 0..8 {
        let chord = if bar % 4 < 2 {
            [55, 64, 71]
        } else {
            [57, 64, 72]
        };
        for (beat, length, velocity) in [(2, 5, 88), (11, 3, 69)] {
            if beat == 11 && bar % 2 == 1 {
                continue;
            }
            notes.extend(chord.map(|pitch| NewNote {
                start: Tick::from_steps(bar * 16 + beat),
                length: Tick::from_steps(length),
                pitch,
                velocity,
            }));
        }
    }
    let (mut next, _) = edits::add_clip(
        &next,
        track,
        NewClip {
            start: Tick::from_steps(0),
            length: Tick::from_steps(8 * 16),
            name: "Afterglow".into(),
            content: NewClipContent::Midi {
                notes,
                take_name: String::new(),
            },
        },
    )
    .expect("showcase forte clip");
    let t = next
        .tracks
        .iter_mut()
        .find(|candidate| candidate.id == track)
        .expect("showcase forte track");
    let t = Arc::make_mut(t);
    t.channel.volume_db = VOLUME_DB;
    t.channel.pan = 0.18;
    let id = t.channel.devices[0].id;
    t.channel.devices[0] = Arc::new(prepared.into_device(id));
    *project = next;
    Ok(())
}
