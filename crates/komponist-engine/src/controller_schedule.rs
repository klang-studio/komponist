//! Compact MIDI controller placements. Repeated clips keep one template and visit only the
//! periods in the current processor window. Tracking and conversion never allocate on the RT path.

use std::sync::Arc;

use komponist_model::{Clip, ClipContent, ControllerKind, ControllerLane, Tick};
use komponist_processor::processor::{EventBuffer, EventKind};

use crate::sequencer::Window;

const BEND_CENTRE: u16 = 8192;
const CONTROLLERS: usize = 130;

/// The compiled MIDI controller performance of a track.
#[derive(Debug, Default, PartialEq)]
pub struct ControllerSchedule {
    clips: Vec<ControllerClip>,
    pub(crate) has_pitch: bool,
}

#[derive(Debug, Clone, PartialEq)]
struct ControllerClip {
    start: Tick,
    end: Tick,
    latest_end: Tick,
    period: Tick,
    reset_pitch_at_end: bool,
    lanes: Vec<ControllerLane>,
}

#[derive(Clone, Copy)]
struct ChasedValue<'a> {
    priority: (Tick, bool),
    lane: &'a ControllerLane,
    value: u16,
}

impl ControllerSchedule {
    /// Compiles the controller lanes of the unmuted MIDI clips among `clips`.
    pub fn compile(clips: &[Arc<Clip>]) -> Self {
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
                        lane.initial.is_some()
                            || lane
                                .points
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
                    reset_pitch_at_end: false,
                    lanes,
                })
            })
            .collect();
        clips.sort_by_key(|clip| clip.start);
        Self::new(clips)
    }

    /// Visits every change of a playback from the start as `(tick, kind, high_resolution, value)`,
    /// for MIDI file export, until `emit` returns `false`; returns whether it saw them all. The
    /// changes of one tick come in playback order; ticks are not sorted across clips. A slice also
    /// states the value in effect at its start, which may come from before the first clip.
    #[must_use]
    pub fn for_each_change(
        &self,
        mut emit: impl FnMut(Tick, ControllerKind, bool, u16) -> bool,
    ) -> bool {
        for clip in self.clips.iter().filter(|clip| clip.reset_pitch_at_end) {
            if !emit(clip.end, ControllerKind::PitchBend, false, BEND_CENTRE) {
                return false;
            }
        }
        for clip in &self.clips {
            if clip.lanes.iter().any(|lane| lane.initial.is_some()) {
                // What a chase right after the start finds: a later change of an overlapping clip
                // outranks the inherited value.
                let state = self.state(clip.start + Tick(1), false);
                for lane in clip.lanes.iter().filter(|lane| lane.initial.is_some()) {
                    if let Some(now) = &state[lane_index(lane.kind)]
                        && !emit(clip.start, lane.kind, now.lane.high_resolution, now.value)
                    {
                        return false;
                    }
                }
            }
            for lane in &clip.lanes {
                let mut emit = |tick, value| emit(tick, lane.kind, lane.high_resolution, value);
                if !clip.sequence_lane(lane, clip.start, clip.end, &mut emit) {
                    return false;
                }
            }
        }
        true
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
        let mut has_pitch = false;
        for index in 0..clips.len() {
            let clip = &clips[index];
            let Some(lane) = clip
                .lanes
                .iter()
                .find(|lane| lane.kind == ControllerKind::PitchBend)
            else {
                continue;
            };
            has_pitch = true;
            let at = clip.end - Tick(1);
            let base = clip.pass_at(at);
            let state = lane
                .last_change(at - base)
                .map(|(tick, value)| (base + tick, value));
            let next = clips.partition_point(|candidate| candidate.start < clip.end);
            let continues = state.is_some_and(|state| {
                clips[next..]
                    .iter()
                    .take_while(|candidate| candidate.start == clip.end)
                    .flat_map(|candidate| &candidate.lanes)
                    .filter(|lane| lane.kind == ControllerKind::PitchBend)
                    .any(|lane| {
                        lane.initial
                            .is_some_and(|(tick, value)| (clip.end + tick, value) == state)
                    })
            });
            clips[index].reset_pitch_at_end = !continues;
        }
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
        if chase && !self.chase(from, win.sample(from) == win.start, out, &mut room) {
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
                && clip.reset_pitch_at_end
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

    fn chase(&self, from: Tick, on_tick: bool, out: &mut EventBuffer, room: &mut usize) -> bool {
        self.state(from, on_tick)
            .into_iter()
            .flatten()
            .all(|value| {
                push(
                    out,
                    room,
                    0,
                    value.lane.kind,
                    value.lane.high_resolution,
                    value.value,
                )
            })
    }

    /// The controller values in effect before the events of `from`, by [`lane_index`].
    fn state(&self, from: Tick, on_tick: bool) -> [Option<ChasedValue<'_>>; CONTROLLERS] {
        let tick = from - Tick(1);
        let last_start = if on_tick { from } else { tick };
        // A slice's inherited state can restore a value when it is the only lane. An actual
        // event at the same origin tick retains precedence over the inherited copy.
        let mut values: [Option<ChasedValue<'_>>; CONTROLLERS] = [None; CONTROLLERS];
        for clip in self
            .clips
            .iter()
            .take_while(|clip| clip.start <= last_start)
        {
            let at = tick.min(clip.end - Tick(1));
            let base = clip.pass_at(at);
            let local = at - base;
            for lane in &clip.lanes {
                let (changed, authored, value) = if clip.start == from {
                    let Some((changed, value)) = lane.initial else {
                        continue;
                    };
                    (from + changed, false, value)
                } else if lane.kind == ControllerKind::PitchBend
                    && clip.reset_pitch_at_end
                    && tick >= clip.end
                {
                    (clip.end, true, BEND_CENTRE)
                } else if let Some((changed, value)) = lane.last_change(local) {
                    (base + changed, changed >= Tick::ZERO, value)
                } else {
                    let Some(value) = lane.value_in_pass(local, clip.period, base > clip.start)
                    else {
                        continue;
                    };
                    (base, true, value)
                };
                let index = lane_index(lane.kind);
                let priority = (changed, authored);
                if values[index].is_none_or(|last| priority >= last.priority) {
                    values[index] = Some(ChasedValue {
                        priority,
                        lane,
                        value,
                    });
                }
            }
        }
        values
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
                && lane
                    .points
                    .first()
                    .is_none_or(|(tick, _)| *tick > Tick::ZERO)
                && let Some(value) = lane.value_in_pass(from, self.period, true)
                && !emit(base, value)
            {
                return false;
            }
            if lane
                .for_each_change(from, to, |tick, value| {
                    emit(base + tick, value).then_some(()).ok_or(())
                })
                .is_err()
            {
                return false;
            }
            base += self.period;
        }
        true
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
            initial: None,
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
            reset_pitch_at_end: false,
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
    fn overlapping_chase_uses_the_most_recent_wire_change() {
        let clip = |start, lane| ControllerClip {
            start: Tick(start),
            end: Tick(100),
            latest_end: Tick(100),
            period: Tick(100 - start),
            reset_pitch_at_end: false,
            lanes: vec![lane],
        };
        let schedule = ControllerSchedule::new(vec![
            clip(0, lane(ControllerKind::Cc(1), true, &[(0, 0), (100, 512)])),
            clip(10, lane(ControllerKind::Cc(1), false, &[(0, 8192)])),
        ]);
        assert_eq!(midi_at(&schedule, 20 * 25, 1, true), [(0, [0xb0, 1, 64])]);
        assert_eq!(midi_at(&schedule, 26 * 25, 1, true), [(0, [0xb0, 1, 1])]);
    }

    #[test]
    fn split_hold_neither_sends_nor_chases_over_an_overlapping_change() {
        let clip = |start, end, lane| ControllerClip {
            start: Tick(start),
            end: Tick(end),
            latest_end: Tick(end),
            period: Tick(end - start),
            reset_pitch_at_end: false,
            lanes: vec![lane],
        };
        let mut right = lane(ControllerKind::Cc(2), false, &[]);
        right.initial = Some((Tick(-20), 128));
        let schedule = ControllerSchedule::new(vec![
            clip(0, 20, lane(ControllerKind::Cc(2), false, &[(0, 128)])),
            clip(10, 40, lane(ControllerKind::Cc(2), false, &[(0, 256)])),
            clip(20, 40, right),
        ]);
        assert!(midi_at(&schedule, 20 * 25, 1, false).is_empty());
        assert_eq!(
            midi_at(&schedule, 20 * 25, 1, true),
            [(0, [0xb0, 2, 2]), (0, [0xb0, 34, 0]),]
        );
        let isolated = ControllerSchedule::new(vec![schedule.clips[2].clone()]);
        let changes = |schedule: &ControllerSchedule| {
            let mut changes = Vec::new();
            assert!(schedule.for_each_change(|tick, _, _, value| {
                changes.push((tick.0, value));
                true
            }));
            changes
        };
        assert_eq!(changes(&schedule), [(0, 128), (10, 256), (20, 256)]);
        assert_eq!(changes(&isolated), [(20, 128)]);
        assert!(!schedule.for_each_change(|_, _, _, _| false));
        assert_eq!(
            midi_at(&isolated, 20 * 25, 1, true),
            [(0, [0xb0, 2, 1]), (0, [0xb0, 34, 0]),]
        );
        assert_eq!(
            midi_at(&schedule, 21 * 25, 1, true),
            [(0, [0xb0, 2, 2]), (0, [0xb0, 34, 0]),]
        );
    }

    #[test]
    fn sequencer_retries_controller_chase_after_a_full_window() {
        use crate::sequencer::TrackSeq;

        let schedule = schedule(vec![lane(ControllerKind::Cc(2), false, &[(2, 8195)])]);
        let map = TempoMap::constant(Tempo::new(120.0), Meter::FOUR_FOUR);
        let mut win = Window {
            map: &map,
            rate: 48000.0,
            start: 0,
            frames: 100,
            playing: true,
        };
        let mut seq = TrackSeq::new();
        let mut full = EventBuffer::new(4);
        let mut free = EventBuffer::new(16);
        assert_no_alloc::assert_no_alloc(|| {
            assert_eq!(seq.sequence_controllers(&schedule, &win, &mut full), 1);
            win.start = 100;
            assert_eq!(seq.sequence_controllers(&schedule, &win, &mut free), 0);
        });
        assert_eq!(
            free.events()
                .iter()
                .map(|event| event.kind)
                .collect::<Vec<_>>(),
            [
                EventKind::Midi([0xb0, 2, 64]),
                EventKind::Midi([0xb0, 34, 3]),
            ]
        );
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
