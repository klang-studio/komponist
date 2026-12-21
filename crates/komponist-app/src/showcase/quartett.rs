//! A four-bar answer to the electric piano. Each silent articulation change
//! precedes the first note of its phrase, including when playback starts at the clip.
use komponist_model::automation::{AutomationOwner, AutomationTarget, Point, Points};
use komponist_model::edits::{self, NewClip, NewClipContent, NewNote, NewTrack};
use komponist_model::{Hue, Project, Tick};
use std::sync::Arc;

/// Track and factory preset in Night Drive.
pub const TRACK: &str = "Cello";
/// Duo preset used for both articulations.
pub const PRESET: &str = "Quartet Desk";

pub(super) fn add_track(
    project: &mut Project,
    host: &komponist_session::device_host::PluginHost,
) -> Result<(), String> {
    let prepared = super::prepare_device(
        host,
        "quartett",
        Some(PRESET),
        &[("key_switches", 1.0), ("auto_dynamics", 0.0)],
        &["dynamics"],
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
    let start = Tick::from_steps(4 * 16);
    let notes = [
        (0, 8, 15, 64), // D♯0: pizzicato
        (4, 3, 48, 88),
        (10, 3, 55, 78),
        (20, 3, 52, 86),
        (26, 3, 55, 80),
        (32, 8, 18, 64), // F♯0: one continuous bow across the whole phrase
        // Overlap by one sixteenth to keep the bow moving. Only G3 is soft
        // enough to trigger a slide, from E3 on the D string into bar 8.
        (34, 9, 57, 78),
        (42, 7, 52, 72),
        (48, 12, 55, 32),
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
            start,
            length: Tick::from_steps(4 * 16),
            name: "Pizzicato · Endless".into(),
            content: NewClipContent::Midi {
                notes: notes.into(),
                take_name: String::new(),
            },
        },
    )
    .expect("showcase cello clip");
    let track = Arc::make_mut(next.tracks.iter_mut().find(|t| t.id == id).unwrap());
    track.channel.volume_db = -10.02;
    track.channel.pan = -0.18;
    let device = &mut track.channel.devices[0];
    let target = AutomationTarget::Param {
        device: device.id,
        param: prepared.targets["dynamics"].0.clone(),
    };
    *device = Arc::new(prepared.into_device(device.id));

    // Keep the plucks at their original level. Swell through the slide,
    // then leave the end of bar 8 clear for the next section.
    let owner = AutomationOwner::Track(id);
    let (next, lane) =
        edits::automation::add_lane(&next, owner, target, "Quartett · Dynamics".into())
            .expect("showcase cello dynamics lane");
    let points = [(0, 0.5), (29, 0.5), (34, 0.35), (50, 0.72), (60, 0.26)]
        .map(|(step, value)| Point::linear(start + Tick::from_steps(step), value));
    *project = edits::automation::set_lane_points(&next, owner, lane, Points::new(points.into()))
        .expect("showcase cello dynamics envelope");
    Ok(())
}
