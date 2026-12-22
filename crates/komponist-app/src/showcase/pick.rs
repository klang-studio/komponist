//! Acoustic opening and an electric call and response in bars 13–14.
use komponist_model::edits::{self, NewClip, NewClipContent, NewNote, NewTrack};
use komponist_model::{Hue, Project, Tick};
use std::sync::Arc;

pub const TRACK: &str = "Steel";
pub const PRESET: &str = "Steel Strummer";

pub const FUNK: &str = "Funk";
pub const BASS: &str = "Fret Bass";
pub const CLEAN: &str = "Clean Funk";
pub const FINGER: &str = "Finger Bass";

pub(super) fn add_track(
    project: &mut Project,
    host: &komponist_session::device_host::PluginHost,
) -> Result<(), String> {
    // Latch each key switch in the gap before its chord, then restore normal
    // plucking before the reply. The switches stay visible in the piano roll.
    const PALM_MUTE: &[u8] = &[14];
    const NORMAL: &[u8] = &[12];
    // Leave gaps for the tines. The eighth-note offbeats reverse the strum.
    add(
        project,
        host,
        (TRACK, PRESET),
        &[("window", 0.)],
        0,
        (-12.02, -0.2),
        &[
            (0, 4, 91, &[40][..]),
            (5, 1, 80, PALM_MUTE),
            (6, 2, 80, &[52, 55, 59, 64]),
            (11, 1, 80, NORMAL),
            (12, 3, 87, &[47, 52, 55, 59]),
            (16, 3, 85, &[43, 50, 55, 59]),
            (22, 2, 78, &[50, 55, 59, 64]),
            (28, 2, 83, &[47, 52, 55, 59]),
            (30, 2, 73, &[52, 55, 59, 64]),
        ],
    )?;
    add(
        project,
        host,
        (FUNK, CLEAN),
        &[],
        192,
        (-16.02, 0.24),
        &[
            (3, 1, 87, &[55, 59, 62]),
            (6, 1, 80, PALM_MUTE),
            (7, 1, 76, &[55, 59, 62]),
            (10, 1, 80, NORMAL),
            (11, 1, 90, &[57, 60, 64]),
            (14, 1, 77, &[55, 59, 62]),
            (19, 1, 85, &[53, 57, 60]),
            (23, 1, 73, &[53, 57, 60]),
            (27, 1, 92, &[55, 59, 62]),
            (30, 2, 80, &[57, 60, 64]),
        ],
    )?;
    add(
        project,
        host,
        (BASS, FINGER),
        &[("legato", 1.)],
        192,
        (-16.02, 0.),
        &[
            (0, 3, 95, &[28]),
            // Overlap E1 and G1 on the lowest string for a hammer-on.
            (4, 3, 78, &[28]),
            (6, 1, 84, &[31]),
            (8, 3, 95, &[33]),
            (12, 2, 87, &[31]),
            (16, 3, 95, &[38]),
            (20, 2, 76, &[38]),
            (22, 1, 85, &[41]),
            (24, 3, 93, &[31]),
            (28, 2, 87, &[33]),
        ],
    )
}

type Stroke<'a> = (i64, i64, u8, &'a [u8]);
fn add(
    project: &mut Project,
    host: &komponist_session::device_host::PluginHost,
    (name, preset): (&str, &str),
    controls: &[(&str, f64)],
    start: i64,
    mix: (f32, f32),
    phrase: &[Stroke<'_>],
) -> Result<(), String> {
    let prepared = super::prepare_device(host, "pick", Some(preset), controls, &[])?;
    let (next, track) = edits::add_track(
        project,
        NewTrack {
            name: Some(name.into()),
            hue: Some(Hue::GREEN),
            instrument: Some(prepared.plugin.clone()),
            index: None,
            arm_exclusive: false,
        },
    )
    .expect("showcase guitar track");
    let mut notes = Vec::new();
    for &(step, length, velocity, chord) in phrase {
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
            start: Tick::from_steps(start),
            length: Tick::from_steps(32),
            name: format!("{name} · {preset}"),
            content: NewClipContent::Midi {
                notes,
                take_name: String::new(),
            },
        },
    )
    .expect("showcase guitar clip");
    let t = Arc::make_mut(next.tracks.iter_mut().find(|t| t.id == track).unwrap());
    t.channel.volume_db = mix.0;
    t.channel.pan = mix.1;
    let id = t.channel.devices[0].id;
    t.channel.devices[0] = Arc::new(prepared.into_device(id));
    *project = next;
    Ok(())
}
