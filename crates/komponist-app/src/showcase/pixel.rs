//! Pixel in the demo (#421, Pixel proposal §9): a „Chip“ track in the second half that answers
//! the Lead. Its preset „Chip Chord“ plays in the chip arpeggio voice mode, so each held octave
//! flickers between its two notes at 30 Hz, the classic one-channel chord. The line stays in
//! A minor pentatonic over the Pad's C and Am and ends on E.

use std::sync::Arc;

use komponist_model::edits::{self, NewClip, NewClipContent, NewNote, NewTrack};
use komponist_model::{Hue, Project, Tick};

use super::prepare_device;

/// Name of the track.
pub const TRACK: &str = "Chip";
/// The factory preset it plays (chip arpeggio voice mode).
pub const PRESET: &str = "Chip Chord";
/// Its volume in dB (set by `render_levels`).
const VOLUME_DB: f32 = -10.0;
/// The countermelody from bar 9: start and length in 1/16 steps, upper note. Each note sounds
/// with the octave below, which the chip arpeggio alternates with it.
const LINE: [(i64, i64, u8); 18] = [
    // Bars 9–10, over C: up to A and back.
    (8, 4, 76),
    (12, 4, 79),
    (16, 8, 81),
    (24, 4, 79),
    (28, 4, 76),
    // Bars 11–12, over Am.
    (40, 4, 72),
    (44, 4, 76),
    (48, 8, 74),
    (56, 4, 72),
    (60, 4, 69),
    // Bars 13–14, over C: one step higher at the top.
    (72, 4, 76),
    (76, 4, 79),
    (80, 8, 84),
    (88, 4, 81),
    (92, 4, 79),
    // Bars 15–16, over Am: down to E.
    (104, 4, 76),
    (108, 4, 74),
    (112, 12, 76),
];

pub(super) fn add_track(
    project: &mut Project,
    host: &komponist_session::device_host::PluginHost,
) -> Result<(), String> {
    let prepared = prepare_device(host, "pixel", Some(PRESET), &[], &[])?;
    let (next, track) = edits::add_track(
        project,
        NewTrack {
            name: Some(TRACK.into()),
            hue: Some(Hue::MAGENTA),
            instrument: Some(prepared.plugin.clone()),
            index: None,
            arm_exclusive: false,
        },
    )
    .expect("showcase pixel track");
    let notes: Vec<NewNote> = LINE
        .iter()
        .flat_map(|&(start, length, pitch)| {
            [pitch, pitch - 12].map(|pitch| NewNote {
                start: Tick::from_steps(start),
                length: Tick::from_steps(length),
                pitch,
                velocity: 96,
            })
        })
        .collect();
    let (mut next, _) = edits::add_clip(
        &next,
        track,
        NewClip {
            start: Tick::from_steps(8 * 16),
            length: Tick::from_steps(8 * 16),
            name: "Chip Line".into(),
            content: NewClipContent::Midi {
                notes,
                take_name: String::new(),
            },
        },
    )
    .expect("showcase pixel clip");
    let t = next
        .tracks
        .iter_mut()
        .find(|candidate| candidate.id == track)
        .expect("showcase pixel track");
    let t = Arc::make_mut(t);
    t.channel.volume_db = VOLUME_DB;
    t.channel.pan = -0.2;
    let id = t.channel.devices[0].id;
    t.channel.devices[0] = Arc::new(prepared.into_device(id));
    *project = next;
    Ok(())
}
