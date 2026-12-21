//! Forte in the demo: soft, syncopated electric piano chords in the first eight bars, then the
//! Upright model takes over with low, broken piano chords over the Pad's C and Am while Pixel
//! answers the Lead.
use std::sync::Arc;

use komponist_model::edits::{self, NewClip, NewClipContent, NewNote, NewTrack};
use komponist_model::{Hue, Project, Tick};

use super::prepare_device;

/// Name of the track.
pub const TRACK: &str = "Tines";
/// The factory preset it plays.
pub const PRESET: &str = "Velvet";
/// Its volume in dB (set by `render_levels`).
const VOLUME_DB: f32 = -10.02;
/// Name of the Upright track.
pub const UPRIGHT_TRACK: &str = "Upright";
/// The factory preset it plays: the worn upright.
pub const UPRIGHT_PRESET: &str = "Parlour";
/// Its volume in dB (set by `render_levels`).
const UPRIGHT_VOLUME_DB: f32 = -6.02;

pub(super) fn add_tracks(
    project: &mut Project,
    host: &komponist_session::device_host::PluginHost,
) -> Result<(), String> {
    add_track(project, host)?;
    add_upright(project, host)
}

fn add_track(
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

/// Bars 9–16: per two bars a low root on the downbeat, the chord broken upwards and held, and a
/// softer answer on beat three of the second bar (C, Am, C, Am).
fn add_upright(
    project: &mut Project,
    host: &komponist_session::device_host::PluginHost,
) -> Result<(), String> {
    let prepared = prepare_device(host, "forte", Some(UPRIGHT_PRESET), &[], &[])?;
    let (next, track) = edits::add_track(
        project,
        NewTrack {
            name: Some(UPRIGHT_TRACK.into()),
            hue: Some(Hue::GREEN),
            instrument: Some(prepared.plugin.clone()),
            index: None,
            arm_exclusive: false,
        },
    )
    .expect("showcase upright track");
    let mut notes = Vec::new();
    for pair in 0..4 {
        let start = pair * 32;
        let (root, chord) = if pair % 2 == 0 {
            (36, [48, 55, 64])
        } else {
            (33, [45, 52, 60])
        };
        let note = |offset: i64, length: i64, pitch: u8, velocity: u8| NewNote {
            start: Tick::from_steps(start + offset),
            length: Tick::from_steps(length),
            pitch,
            velocity,
        };
        notes.push(note(0, 30, root, 84));
        for (i, pitch) in chord.into_iter().enumerate() {
            notes.push(note(2 * i as i64, 14 - 2 * i as i64, pitch, 74));
        }
        for pitch in chord {
            notes.push(note(24, 8, pitch + 12, 60));
        }
    }
    let (mut next, _) = edits::add_clip(
        &next,
        track,
        NewClip {
            start: Tick::from_steps(8 * 16),
            length: Tick::from_steps(8 * 16),
            name: "Parlour".into(),
            content: NewClipContent::Midi {
                notes,
                take_name: String::new(),
            },
        },
    )
    .expect("showcase upright clip");
    let t = next
        .tracks
        .iter_mut()
        .find(|candidate| candidate.id == track)
        .expect("showcase upright track");
    let t = Arc::make_mut(t);
    t.channel.volume_db = UPRIGHT_VOLUME_DB;
    t.channel.pan = -0.12;
    let id = t.channel.devices[0].id;
    t.channel.devices[0] = Arc::new(prepared.into_device(id));
    *project = next;
    Ok(())
}
