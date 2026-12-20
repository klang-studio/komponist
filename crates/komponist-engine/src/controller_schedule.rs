//! Compact MIDI controller placements. Repeated clips keep one template and visit only the
//! periods in the current processor window. Tracking and conversion never allocate on the RT path.

use std::sync::Arc;

use komponist_model::{Clip, ClipContent, ControllerKind, ControllerLane, Tick};
use komponist_processor::processor::{EventBuffer, EventKind};

use crate::sequencer::Window;

const BEND_CENTRE: u16 = 8192;
const CONTROLLERS: usize = 130;

/// The compiled MIDI controller performance of a track.
#[derive(Debug, Default)]
pub struct ControllerSchedule {
    clips: Vec<ControllerClip>,
    pub(crate) has_pitch: bool,
}

#[derive(Debug, Clone)]
struct ControllerClip {
    start: Tick,
    end: Tick,
    latest_end: Tick,
    period: Tick,
    lanes: Vec<ControllerLane>,
}

impl ControllerSchedule {
    pub(crate) fn compile(clips: &[Arc<Clip>]) -> Self {
        let mut clips: Vec<_> = clips
            .iter()
            .filter(|clip| !clip.mute && clip.length > Tick::ZERO)
            .filter_map(|clip| {
                let ClipContent::Midi(midi) = &clip.content else {
                    return None;
                };
                let period = clip
                    .loop_length
                    .filter(|&period| period > Tick::ZERO)
                    .unwrap_or(clip.length);
                let lanes = midi
                    .takes
                    .get(midi.active_take)?
                    .controllers
                    .iter()
                    .filter(|lane| {
                        lane.points
                            .first()
                            .is_some_and(|(tick, _)| *tick < period.min(clip.length))
                    })
                    .cloned()
                    .collect::<Vec<_>>();
                (!lanes.is_empty()).then_some(ControllerClip {
                    start: clip.start,
                    end: clip.end(),
                    latest_end: clip.end(),
                    period,
                    lanes,
                })
            })
            .collect();
        clips.sort_by_key(|clip| clip.start);
        Self::new(clips)
    }

    pub(crate) fn trimmed(&self, end: Tick) -> Option<Self> {
        if self.clips.iter().all(|clip| clip.end <= end) {
            return None;
        }
        let clips: Vec<_> = self
            .clips
            .iter()
            .take_while(|clip| clip.start < end)
            .map(|clip| ControllerClip {
                end: clip.end.min(end),
                ..clip.clone()
            })
            .collect();
        Some(Self::new(clips))
    }

    fn new(mut clips: Vec<ControllerClip>) -> Self {
        index_ends(&mut clips);
        let has_pitch = clips.iter().any(|clip| {
            clip.lanes
                .iter()
                .any(|lane| lane.kind == ControllerKind::PitchBend)
        });
        Self { clips, has_pitch }
    }

    /// RT. Chase controller state before any notes at the transport position, then emit the
    /// controller changes in this window. Leave room for notes in the common event buffer.
    pub(crate) fn sequence(
        &self,
        win: &Window<'_>,
        chase: bool,
        reset_pitch: bool,
        reserved: usize,
        out: &mut EventBuffer,
    ) -> u32 {
        if self.clips.is_empty() && !reset_pitch {
            return 0;
        }
        let mut room = out.room().saturating_sub(reserved + 2) / 2;
        if reset_pitch
            && !push(
                out,
                &mut room,
                0,
                ControllerKind::PitchBend,
                false,
                BEND_CENTRE,
            )
        {
            return 1;
        }
        if !win.playing || self.clips.is_empty() {
            return 0;
        }
        let end = win.start + i64::from(win.frames);
        if !chase
            && (win.sample(self.clips[0].start) >= end
                || self
                    .clips
                    .last()
                    .is_some_and(|clip| win.sample(clip.latest_end) < win.start))
        {
            return 0;
        }
        let from = win.first_tick(win.start);
        let to = win.first_tick(end);
        if chase && from > Tick::ZERO && !self.chase(from - Tick(1), out, &mut room) {
            return 1;
        }
        let first = self.clips.partition_point(|clip| clip.latest_end < from);
        let offset = |tick| (win.sample(tick) - win.start) as u32;
        // An ending clip's bend reset must precede any controller values of the next clip.
        for clip in self.clips[first..]
            .iter()
            .take_while(|clip| clip.start < to)
        {
            if (from..to).contains(&clip.end)
                && clip
                    .lanes
                    .iter()
                    .any(|lane| lane.kind == ControllerKind::PitchBend)
                && !push(
                    out,
                    &mut room,
                    offset(clip.end),
                    ControllerKind::PitchBend,
                    false,
                    BEND_CENTRE,
                )
            {
                return 1;
            }
        }
        for clip in self.clips[first..]
            .iter()
            .take_while(|clip| clip.start < to)
        {
            if clip.end <= from {
                continue;
            }
            for lane in &clip.lanes {
                let mut emit = |tick, value| {
                    push(
                        out,
                        &mut room,
                        offset(tick),
                        lane.kind,
                        lane.high_resolution,
                        value,
                    )
                };
                if !clip.sequence_lane(lane, from, to, &mut emit) {
                    return 1;
                }
            }
        }
        0
    }

    fn chase(&self, tick: Tick, out: &mut EventBuffer, room: &mut usize) -> bool {
        let mut values: [Option<(Tick, &ControllerLane, u16)>; CONTROLLERS] = [None; CONTROLLERS];
        for clip in self.clips.iter().take_while(|clip| clip.start <= tick) {
            let at = tick.min(clip.end - Tick(1));
            let base = clip.pass_at(at);
            let local = at - base;
            for lane in &clip.lanes {
                let pitch_end = lane.kind == ControllerKind::PitchBend && tick >= clip.end;
                let (changed, value) = if pitch_end {
                    (clip.end, BEND_CENTRE)
                } else {
                    let Some(value) = lane.value_in_pass(local, clip.period, base > clip.start)
                    else {
                        continue;
                    };
                    let at = lane.points.partition_point(|&(point, _)| point <= local);
                    let changed = match at.checked_sub(1) {
                        Some(index) if lane.linear && lane.points.get(at).is_some() => {
                            base + local.max(lane.points[index].0)
                        }
                        Some(index) => base + lane.points[index].0,
                        None => base,
                    };
                    (changed, value)
                };
                let index = lane_index(lane.kind);
                if values[index].is_none_or(|(last, _, _)| changed >= last) {
                    values[index] = Some((changed, lane, value));
                }
            }
        }
        values
            .into_iter()
            .flatten()
            .all(|(_, lane, value)| push(out, room, 0, lane.kind, lane.high_resolution, value))
    }
}

fn index_ends(clips: &mut [ControllerClip]) {
    let mut latest = Tick::ZERO;
    for clip in clips {
        latest = latest.max(clip.end);
        clip.latest_end = latest;
    }
}

impl ControllerClip {
    fn pass_at(&self, tick: Tick) -> Tick {
        self.start + Tick((tick - self.start).0.max(0) / self.period.0 * self.period.0)
    }

    fn sequence_lane(
        &self,
        lane: &ControllerLane,
        from: Tick,
        to: Tick,
        emit: &mut impl FnMut(Tick, u16) -> bool,
    ) -> bool {
        let mut base = self.pass_at(from);
        let end = to.min(self.end);
        while base < end {
            let from = (from - base).max(Tick::ZERO);
            let to = (end - base).min(self.period);
            if from == Tick::ZERO
                && base > self.start
                && lane.points[0].0 > Tick::ZERO
                && let Some(value) = lane.value_in_pass(from, self.period, true)
                && !emit(base, value)
            {
                return false;
            }
            if !play_span(lane, from, to, |tick, value| emit(base + tick, value)) {
                return false;
            }
            base += self.period;
        }
        true
    }
}

fn play_span(
    lane: &ControllerLane,
    from: Tick,
    to: Tick,
    mut emit: impl FnMut(Tick, u16) -> bool,
) -> bool {
    let mut index = lane.points.partition_point(|&(tick, _)| tick < from);
    if lane.linear && index > 0 {
        index -= 1;
    }
    for (index, &(tick, value)) in lane.points.iter().enumerate().skip(index) {
        if tick >= to {
            break;
        }
        if tick >= from && !emit(tick, value) {
            return false;
        }
        if lane.linear
            && let Some(&(next, _)) = lane.points.get(index + 1)
        {
            let end = next.min(to);
            let mut cursor = (tick + Tick(1)).max(from);
            while cursor < end {
                let value = lane.value_at(cursor).expect("ramp starts at a point");
                let previous = lane
                    .value_at(cursor - Tick(1))
                    .expect("previous tick is in the ramp");
                if quantize(lane, value) != quantize(lane, previous) && !emit(cursor, value) {
                    return false;
                }
                // The ramp is monotonic. Jump to the first tick with a different wire value.
                let current = quantize(lane, value);
                let (mut low, mut high) = (cursor.0 + 1, end.0);
                while low < high {
                    let mid = low + (high - low) / 2;
                    let value = lane.value_at(Tick(mid)).expect("midpoint is in the ramp");
                    if quantize(lane, value) == current {
                        low = mid + 1;
                    } else {
                        high = mid;
                    }
                }
                cursor = Tick(low);
            }
        }
    }
    true
}

fn quantize(lane: &ControllerLane, value: u16) -> u16 {
    if lane.high_resolution || lane.kind == ControllerKind::PitchBend {
        value
    } else {
        value >> 7
    }
}

fn lane_index(kind: ControllerKind) -> usize {
    match kind {
        ControllerKind::Cc(number) => usize::from(number.min(127)),
        ControllerKind::PitchBend => 128,
        ControllerKind::ChannelPressure => 129,
    }
}

fn push(
    out: &mut EventBuffer,
    room: &mut usize,
    offset: u32,
    kind: ControllerKind,
    high_resolution: bool,
    value: u16,
) -> bool {
    let coarse = (value >> 7) as u8;
    let fine = (value & 127) as u8;
    let data = match kind {
        ControllerKind::Cc(number) => [0xb0, number, coarse],
        ControllerKind::PitchBend => [0xe0, fine, coarse],
        ControllerKind::ChannelPressure => [0xd0, coarse, 0],
    };
    let paired = high_resolution && matches!(kind, ControllerKind::Cc(0..=31));
    let needed = 1 + usize::from(paired);
    let Some(left) = room.checked_sub(needed) else {
        return false;
    };
    *room = left;
    out.push(offset, EventKind::Midi(data));
    if paired {
        out.push(offset, EventKind::Midi([0xb0, data[1] + 32, fine]));
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use komponist_model::{Meter, Tempo, TempoMap};

    fn lane(kind: ControllerKind, linear: bool, points: &[(i64, u16)]) -> ControllerLane {
        ControllerLane {
            kind,
            linear,
            high_resolution: kind == ControllerKind::Cc(2),
            points: points
                .iter()
                .map(|&(tick, value)| (Tick(tick), value))
                .collect(),
        }
    }

    fn schedule(lanes: Vec<ControllerLane>) -> ControllerSchedule {
        ControllerSchedule::new(vec![ControllerClip {
            start: Tick(0),
            end: Tick(36),
            latest_end: Tick(36),
            period: Tick(16),
            lanes,
        }])
    }

    fn midi_at(
        schedule: &ControllerSchedule,
        start: i64,
        frames: u32,
        chase: bool,
    ) -> Vec<(u32, [u8; 3])> {
        let map = TempoMap::constant(Tempo::new(120.0), Meter::FOUR_FOUR);
        let window = Window {
            map: &map,
            rate: 48000.0,
            start,
            frames,
            playing: true,
        };
        let mut out = EventBuffer::new(128);
        assert_no_alloc::assert_no_alloc(|| {
            assert_eq!(schedule.sequence(&window, chase, false, 0, &mut out), 0);
        });
        out.events()
            .iter()
            .map(|event| {
                let EventKind::Midi(data) = event.kind else {
                    panic!("MIDI")
                };
                (event.offset, data)
            })
            .collect()
    }

    #[test]
    fn sample_offsets_repeats_chase_and_bend_reset() {
        let schedule = schedule(vec![
            lane(ControllerKind::Cc(2), false, &[(2, 8195), (10, 8520)]),
            lane(ControllerKind::PitchBend, false, &[(4, 8193), (12, 8704)]),
        ]);
        assert_eq!(
            midi_at(&schedule, 25, 100, false),
            [
                (25, [0xb0, 2, 64]),
                (25, [0xb0, 34, 3]),
                (75, [0xe0, 1, 64])
            ]
        );
        assert_eq!(
            midi_at(&schedule, 6 * 25, 40, true),
            [(0, [0xb0, 2, 64]), (0, [0xb0, 34, 3]), (0, [0xe0, 1, 64])]
        );
        assert_eq!(
            midi_at(&schedule, 16 * 25, 60, false),
            [
                (0, [0xb0, 2, 66]),
                (0, [0xb0, 34, 72]),
                (0, [0xe0, 0, 64]),
                (50, [0xb0, 2, 64]),
                (50, [0xb0, 34, 3])
            ]
        );
        assert_eq!(midi_at(&schedule, 36 * 25, 1, false), [(0, [0xe0, 0, 64])]);
    }

    #[test]
    fn authored_ramp_steps_at_the_first_tick_of_each_wire_value() {
        let schedule = schedule(vec![lane(ControllerKind::Cc(1), true, &[(0, 0), (8, 512)])]);
        assert_eq!(
            midi_at(&schedule, 0, 225, true),
            [
                (0, [0xb0, 1, 0]),
                (50, [0xb0, 1, 1]),
                (100, [0xb0, 1, 2]),
                (150, [0xb0, 1, 3]),
                (200, [0xb0, 1, 4])
            ]
        );
    }
}
