//! A syncopated tonewheel part around the chorus and a quieter pipe-organ answer.

use std::sync::Arc;

use komponist_model::automation::{AutomationOwner, AutomationTarget, Point, Points, Shape};
use komponist_model::edits::{self, NewClip, NewClipContent, NewNote, NewTrack};
use komponist_model::{DeviceId, Hue, Project, Tick, TrackId};
use komponist_plugin_manager::bundled_initial_state::InitialDevice;
use komponist_session::device_host::PluginHost;

pub const TONEWHEEL_TRACK: &str = "Tonewheel";
pub const TONEWHEEL_PRESET: &str = "Gospel";
pub const PIPES_TRACK: &str = "Chapel";
pub const PIPES_PRESET: &str = "Chapel";

pub(super) fn add_tracks(project: &mut Project, host: &PluginHost) -> Result<(), String> {
    // Keep the 16′ drawbar out of the bass line and add a little 4′ definition.
    let tonewheel = super::prepare_device(
        host,
        "pipe",
        Some(TONEWHEEL_PRESET),
        &[
            ("drawbar_16", 0.0),
            ("drawbar_4", 3.0),
            ("rotor_speed", 1.0),
        ],
        &["rotor_speed", "expression"],
    )?;
    let rotor = tonewheel.targets["rotor_speed"].clone();
    let expression = tonewheel.targets["expression"].0.clone();
    let (track, device) = add_track(project, TONEWHEEL_TRACK, Hue::YELLOW, -9.01, tonewheel);

    // A minor in bars 7–8, C major in 9–10. Leave the downbeats to the bass and kick.
    for (bar, name, voicing) in [
        (6, "Slow rotor", [57, 60, 64]),
        (8, "Fast rotor", [55, 60, 64]),
    ] {
        let notes = [2, 6, 12, 18, 24, 28]
            .into_iter()
            .enumerate()
            .flat_map(|(hit, start)| {
                voicing.map(|pitch| note(start, if hit == 4 { 3 } else { 2 }, pitch, 75))
            })
            .collect();
        add_clip(project, track, bar, name, notes);
    }
    let owner = AutomationOwner::Track(track);
    let rotor_points = [(6, rotor.1), (8, 1.0), (10, rotor.1)].map(|(bar, value)| Point {
        tick: Tick::from_steps(bar * 16),
        value,
        shape: Shape::Hold,
    });
    let expression_points = [(6, 0.48), (7, 0.63), (8, 0.74), (9, 0.88), (10, 0.58)]
        .map(|(bar, value)| Point::linear(Tick::from_steps(bar * 16), value));
    for (parameter, label, points) in [
        (rotor.0, "Pipe · Rotor", rotor_points.to_vec()),
        (expression, "Pipe · Expression", expression_points.to_vec()),
    ] {
        let (next, lane) = edits::automation::add_lane(
            project,
            owner,
            AutomationTarget::Param {
                device,
                param: parameter,
            },
            label.into(),
        )
        .expect("showcase Pipe automation lane");
        *project = edits::automation::set_lane_points(&next, owner, lane, Points::new(points))
            .expect("showcase Pipe automation points");
    }

    let pipes = super::prepare_device(host, "pipe", Some(PIPES_PRESET), &[], &[])?;
    let (track, _) = add_track(project, PIPES_TRACK, Hue::VIOLET, -16.34, pipes);
    // Open A-minor intervals answer the organ without doubling the lead melody.
    add_clip(
        project,
        track,
        10,
        "Chapel answer",
        vec![
            note(4, 10, 57, 76),
            note(4, 10, 60, 72),
            note(19, 10, 52, 74),
            note(22, 7, 60, 70),
        ],
    );
    Ok(())
}

fn note(start: i64, length: i64, pitch: u8, velocity: u8) -> NewNote {
    NewNote {
        start: Tick::from_steps(start),
        length: Tick::from_steps(length),
        pitch,
        velocity,
    }
}

fn add_track(
    project: &mut Project,
    name: &str,
    hue: Hue,
    volume_db: f32,
    prepared: InitialDevice,
) -> (TrackId, DeviceId) {
    let (mut next, id) = edits::add_track(
        project,
        NewTrack {
            name: Some(name.into()),
            hue: Some(hue),
            instrument: Some(prepared.plugin.clone()),
            index: None,
            arm_exclusive: false,
        },
    )
    .expect("showcase Pipe track");
    let track = Arc::make_mut(next.tracks.iter_mut().find(|t| t.id == id).unwrap());
    track.channel.volume_db = volume_db;
    let device = track.channel.devices[0].id;
    track.channel.devices[0] = Arc::new(prepared.into_device(device));
    *project = next;
    (id, device)
}

fn add_clip(project: &mut Project, track: TrackId, bar: i64, name: &str, notes: Vec<NewNote>) {
    let (next, _) = edits::add_clip(
        project,
        track,
        NewClip {
            start: Tick::from_steps(bar * 16),
            length: Tick::from_steps(2 * 16),
            name: name.into(),
            content: NewClipContent::Midi {
                notes,
                take_name: String::new(),
            },
        },
    )
    .expect("showcase Pipe clip");
    *project = next;
}
