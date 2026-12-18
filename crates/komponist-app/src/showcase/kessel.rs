//! Kessel plays a syncopated FM groove in the second half of Night Drive.

use std::sync::Arc;

use komponist_model::edits::{
    self, NewClip, NewClipContent, NewTrack, StepClipProp, StepProp, StepRowSpec,
};
use komponist_model::{Hue, Project, Tick, TrackId};
use komponist_session::device_host::PluginHost;

/// Name of the Kessel track.
pub const TRACK: &str = "Kessel";
/// Factory kit used by the demo.
pub const PRESET: &str = "Digital";
// Set from the solo and master renders in showcase::render_levels.
const VOLUME_DB: f32 = -6.0;

pub(super) fn add_track(project: &mut Project, host: &PluginHost) -> Result<TrackId, String> {
    let device = super::prepare_device(host, "kessel", Some(PRESET), &[], &[])?;
    let (mut next, track) = edits::add_track(
        project,
        NewTrack {
            name: Some(TRACK.into()),
            hue: Some(Hue::ORANGE),
            instrument: Some(device.plugin.clone()),
            index: None,
            arm_exclusive: false,
        },
    )
    .expect("showcase Kessel track");
    let kessel = next
        .tracks
        .iter_mut()
        .find(|candidate| candidate.id == track)
        .expect("showcase Kessel track");
    let channel = &mut Arc::make_mut(kessel).channel;
    channel.volume_db = VOLUME_DB;
    let id = channel.devices[0].id;
    channel.devices[0] = Arc::new(device.into_device(id));

    let bar = next.meter.ticks_per_bar();
    for (start, bars, name, fill) in [
        (8, 2, "Digital Groove", false),
        (10, 2, "Digital Fill", true),
        (12, 4, "Digital Groove", false),
    ] {
        let row = |name: &str, note| StepRowSpec {
            name: name.into(),
            note,
        };
        let (p, clip) = edits::add_clip(
            &next,
            track,
            NewClip {
                start: Tick(start * bar),
                length: Tick(bars * bar),
                name: name.into(),
                content: NewClipContent::Step {
                    rows: vec![
                        row("Kick", 36),
                        row("Closed Hat", 42),
                        row("Open Hat", 46),
                        row("Tom 1", 48),
                        row("Tom 2", 45),
                        row("Tom 3", 43),
                        row("Crash", 49),
                    ],
                },
            },
        )
        .expect("showcase Kessel clip");
        // Clap is the snare's optional articulation, added below the kick through the row edit.
        let p = edits::add_step_row(&p, clip, 1, row("Clap", 39)).expect("showcase clap row");
        next = edits::set_step_clip_prop(&p, clip, StepClipProp::LengthSteps(32))
            .expect("two-bar Kessel pattern");

        // Offbeat hats and a soft syncopated kick leave room for the sampled Drums.
        for (row, hits) in [
            (0, &[(0, 94), (7, 80), (16, 91), (26, 78)][..]),
            (1, &[(4, 97), (12, 92), (20, 96), (28, 93)]),
            (
                2,
                &[
                    (2, 67),
                    (6, 74),
                    (10, 65),
                    (14, 77),
                    (18, 68),
                    (22, 72),
                    (30, 75),
                ],
            ),
            (3, &[(24, 72)]),
            (7, &[(0, 87)]),
        ] {
            for &(step, velocity) in hits {
                next = edits::set_step(&next, clip, row, step, StepProp::On(true)).unwrap();
                next =
                    edits::set_step(&next, clip, row, step, StepProp::Velocity(velocity)).unwrap();
            }
        }
        if fill {
            for (row, step, velocity, ratchet) in [(4, 29, 91, 2), (5, 30, 89, 3), (6, 31, 99, 2)] {
                next = edits::set_step(&next, clip, row, step, StepProp::On(true)).unwrap();
                next =
                    edits::set_step(&next, clip, row, step, StepProp::Velocity(velocity)).unwrap();
                next = edits::set_step(&next, clip, row, step, StepProp::Ratchet(ratchet)).unwrap();
            }
        }
    }
    *project = next;
    Ok(track)
}
