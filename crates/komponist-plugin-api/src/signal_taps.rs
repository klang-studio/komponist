//! Named, bounded CLAP signal streams requested by a visible graph.

use core::ffi::{CStr, c_void};

use serde::{Deserialize, Serialize};

/// Plugin extension ID. Inventory is read on the main thread at initialization.
pub const EXTENSION_ID: &CStr = c"org.klang-studio.komponist.signal-taps";
/// Maximum number of streams in one instance.
pub const MAX_TAPS: usize = 4;
/// Maximum samples per stream in a process block, one per audio frame.
pub const MAX_BLOCK_SAMPLES: usize = 2048;
/// Largest ring capacity the host allocates per stream.
pub const MAX_CAPACITY: u32 = 65_536;

/// A mono audio stream which a host can transform into a spectrum.
pub const SPECTRUM_SOURCE: u32 = 1;
/// A level history stream, in dBFS.
pub const LEVEL_HISTORY: u32 = 2;
/// Gain reduction over time, in positive dB.
pub const REDUCTION: u32 = 3;
/// Position in the bound audio asset, normalized to 0–1. A value of −1 means idle.
pub const PLAYHEAD_POSITION: u32 = 4;
/// One atomic activity frame for a layout's pad bank at the end of an audio block.
pub const PAD_ACTIVITY: u32 = 5;
/// Number of counter and pad-index samples before the playhead positions in a frame.
pub const PAD_ACTIVITY_HEADER: usize = 3;
/// Buffer size that can hold a pad activity frame of the maximum permitted size.
pub const MAX_PAD_ACTIVITY_FRAME: usize = PAD_ACTIVITY_HEADER + crate::native_layout::MAX_PADS;
/// One frame per process block with the step each voice plays in each device-data array.
pub const STEP_POSITIONS: u32 = 6;
/// A snapshot of a piano action after rendering the block.
pub const PIANO_ACTIVITY: u32 = 7;
/// Attack serial, velocity, open damper, energy, tremolo phase, sweep time,
/// held key, sustain pedal and the last struck key (MIDI key / 127).
pub const PIANO_FRAME: usize = 9;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PianoActivity {
    pub attacks: u16,
    pub velocity: f32,
    /// A string sounds with its damper lifted.
    pub open: bool,
    pub energy: f32,
    pub phase: f32,
    pub sweep: f32,
    /// A key is held down.
    pub held: bool,
    /// The sustain pedal is down.
    pub pedal: bool,
    /// The last struck MIDI key.
    pub key: u8,
}
impl PianoActivity {
    pub fn decode(
        [
            serial,
            velocity,
            gate,
            energy,
            phase,
            sweep,
            held,
            pedal,
            key,
        ]: [f32; PIANO_FRAME],
    ) -> Option<Self> {
        let key = key * 127.;
        if serial != f32::from(serial as u16)
            || ![gate, held, pedal].iter().all(|v| matches!(v, 0.0 | 1.0))
            || ![velocity, energy, phase, sweep]
                .iter()
                .all(|v| (0.0..=1.0).contains(v))
            || !(0.0..=127.).contains(&key)
            || (key - key.round()).abs() > 1e-3
        {
            return None;
        }
        Some(Self {
            attacks: serial as u16,
            velocity,
            open: gate == 1.,
            energy,
            phase,
            sweep,
            held: held == 1.,
            pedal: pedal == 1.,
            key: key.round() as u8,
        })
    }
}
/// Most voices a step frame reports.
pub const MAX_STEP_VOICES: usize = 16;
/// The voice and array counts before the positions in a step frame.
pub const STEP_POSITIONS_HEADER: usize = 2;
/// The fixed size of a step frame: header plus one position per voice and declared array.
pub const MAX_STEP_FRAME: usize =
    STEP_POSITIONS_HEADER + MAX_STEP_VOICES * crate::native_layout::MAX_DATA_ARRAYS;

/// A step-positions frame: for each array (layout order) the step each voice plays, `None` for
/// an idle voice.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StepPositions {
    pub voices: usize,
    pub arrays: usize,
    /// `positions[array * voices + voice]`.
    pub positions: Vec<Option<u16>>,
}

impl StepPositions {
    /// Audio thread. Write one complete frame into `out` (at least [`MAX_STEP_FRAME`] long) for
    /// `voices` voices and `arrays` arrays; `step(array, voice)` is the step or `None` when idle.
    /// Allocation-free.
    pub fn write(
        out: &mut [f32],
        voices: usize,
        arrays: usize,
        step: impl Fn(usize, usize) -> Option<u16>,
    ) -> usize {
        let voices = voices.min(MAX_STEP_VOICES);
        let arrays = arrays.min(crate::native_layout::MAX_DATA_ARRAYS);
        let Some(frame) = out.get_mut(..MAX_STEP_FRAME) else {
            return 0;
        };
        frame.fill(-1.0);
        frame[0] = voices as f32;
        frame[1] = arrays as f32;
        for array in 0..arrays {
            for voice in 0..voices {
                if let Some(index) = step(array, voice) {
                    frame[STEP_POSITIONS_HEADER + array * voices + voice] = f32::from(index);
                }
            }
        }
        MAX_STEP_FRAME
    }

    /// Accept only a complete frame with `arrays` arrays (the layout's count), whole steps below
    /// `lengths[array]` and −1 padding.
    pub fn decode(samples: &[f32], lengths: &[u16]) -> Option<Self> {
        let [voices, arrays, positions @ ..] = samples else {
            return None;
        };
        let count = |value: f32, max: usize| {
            ((0.0..=max as f32).contains(&value) && value.fract() == 0.0).then_some(value as usize)
        };
        let voices = count(*voices, MAX_STEP_VOICES)?;
        let arrays = count(*arrays, crate::native_layout::MAX_DATA_ARRAYS)?;
        if samples.len() != MAX_STEP_FRAME || arrays != lengths.len() {
            return None;
        }
        let used = voices * arrays;
        if positions[used..].iter().any(|&value| value != -1.0) {
            return None;
        }
        let positions = positions[..used]
            .iter()
            .enumerate()
            .map(|(index, &value)| match value {
                -1.0 => Some(None),
                value => count(
                    value,
                    usize::from(lengths[index / voices]).saturating_sub(1),
                )
                .map(|step| Some(step as u16)),
            })
            .collect::<Option<Vec<_>>>()?;
        Some(Self {
            voices,
            arrays,
            positions,
        })
    }

    /// The steps of the sounding voices in `array`.
    pub fn steps(&self, array: usize) -> impl Iterator<Item = u16> + '_ {
        self.positions
            .iter()
            .skip(array * self.voices)
            .take(if array < self.arrays { self.voices } else { 0 })
            .filter_map(|step| *step)
    }
}

/// A bounded activity frame for a pad-selected panel.
#[derive(Clone, Debug, PartialEq)]
pub struct PadActivity {
    pub hit: u32,
    pub last_pad: usize,
    pub playheads: [Option<f32>; crate::native_layout::MAX_PADS],
}

impl PadActivity {
    /// Encode a frame as exact finite f32 samples, preserving all bits of the hit counter.
    pub fn write(
        out: &mut [f32],
        hit: u32,
        last_pad: usize,
        positions: impl Iterator<Item = Option<f32>>,
    ) {
        let [lo, hi, pad, positions_out @ ..] = out else {
            return;
        };
        *lo = f32::from(hit as u16);
        *hi = f32::from((hit >> 16) as u16);
        *pad = last_pad as f32;
        let mut positions = positions;
        for slot in positions_out {
            *slot = positions.next().flatten().unwrap_or(-1.0);
        }
    }

    /// Accept only complete frames whose counters, selection and positions are in range.
    pub fn decode(samples: &[f32], count: usize) -> Option<Self> {
        let [lo, hi, pad, positions @ ..] = samples else {
            return None;
        };
        let integer = |value: f32, limit: u16| {
            ((0.0..=f32::from(limit)).contains(&value) && value.fract() == 0.0)
                .then_some(value as u16)
        };
        let hit = u32::from(integer(*lo, u16::MAX)?) | (u32::from(integer(*hi, u16::MAX)?) << 16);
        if !(1..=crate::native_layout::MAX_PADS).contains(&count)
            || samples.len() != MAX_PAD_ACTIVITY_FRAME
            || positions[count..].iter().any(|&position| position != -1.0)
        {
            return None;
        }
        let last_pad = usize::from(integer(*pad, count as u16 - 1)?);
        let mut playheads = [None; crate::native_layout::MAX_PADS];
        for (entry, &position) in playheads.iter_mut().zip(positions) {
            match position {
                -1.0 => {}
                value if (0.0..=1.0).contains(&value) => *entry = Some(value),
                _ => return None,
            }
        }
        Some(Self {
            hit,
            last_pad,
            playheads,
        })
    }
}

/// One tap from the main-thread inventory. The index is stable for the instance's lifetime.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Descriptor {
    /// Stable ASCII key with zero padding, used by the layout.
    pub name: [u8; 32],
    /// One of the stream kinds above.
    pub kind: u32,
    /// One reported sample per this many audio frames.
    pub audio_frames_per_sample: u32,
    /// If nonzero, scale the frame interval by the nearest whole ratio to this rate.
    pub reference_rate: u32,
    /// Requested capacity in history samples, including room for the writer.
    pub capacity: u32,
}

impl Descriptor {
    /// Zeroed output for the inventory callback.
    pub const EMPTY: Self = Self {
        name: [0; 32],
        kind: 0,
        audio_frames_per_sample: 0,
        reference_rate: 0,
        capacity: 0,
    };

    /// Construct an inventory entry with a fixed key; the host validates its value on load.
    pub const fn new(key: &str, kind: u32, audio_frames_per_sample: u32, capacity: u32) -> Self {
        let bytes = key.as_bytes();
        assert!(bytes.len() <= 32);
        let mut name = [0; 32];
        let mut i = 0;
        while i < bytes.len() {
            name[i] = bytes[i];
            i += 1;
        }
        Self {
            name,
            kind,
            audio_frames_per_sample,
            reference_rate: 0,
            capacity,
        }
    }

    /// Set the nominal audio clock for rate-scaled reporting intervals.
    pub const fn at_reference_rate(mut self, rate: u32) -> Self {
        self.reference_rate = rate;
        self
    }

    /// Frame interval at the actual audio rate.
    pub fn frame_interval(&self, audio_rate: f32) -> u32 {
        let multiplier = if self.reference_rate == 0 {
            1
        } else {
            (audio_rate / self.reference_rate as f32).round().max(1.0) as u32
        };
        self.audio_frames_per_sample.saturating_mul(multiplier)
    }

    /// Actual samples per second of the stream.
    pub fn sample_rate(&self, audio_rate: f32) -> f32 {
        audio_rate / self.frame_interval(audio_rate).max(1) as f32
    }

    /// A validated layout key. It starts with a lowercase letter.
    pub fn key(&self) -> Option<&str> {
        let end = self
            .name
            .iter()
            .position(|byte| *byte == 0)
            .unwrap_or(self.name.len());
        let (name, padding) = self.name.split_at(end);
        let name = std::str::from_utf8(name).ok()?;
        (valid_key(name) && padding.iter().all(|&b| b == 0)).then_some(name)
    }

    /// Validates inventory metadata before it can affect allocation or display.
    pub fn valid(&self) -> bool {
        self.key().is_some()
            && matches!(
                self.kind,
                SPECTRUM_SOURCE
                    | LEVEL_HISTORY
                    | REDUCTION
                    | PLAYHEAD_POSITION
                    | PAD_ACTIVITY
                    | STEP_POSITIONS
                    | PIANO_ACTIVITY
            )
            && (1..=MAX_BLOCK_SAMPLES as u32).contains(&self.audio_frames_per_sample)
            && (self.reference_rate == 0 || (8_000..=384_000).contains(&self.reference_rate))
            && (2..=MAX_CAPACITY).contains(&self.capacity)
            && (self.kind != PAD_ACTIVITY || self.capacity >= 2 * MAX_PAD_ACTIVITY_FRAME as u32)
            && (self.kind != PIANO_ACTIVITY || self.capacity >= 2 * PIANO_FRAME as u32)
            && (self.kind != STEP_POSITIONS || self.capacity >= 2 * MAX_STEP_FRAME as u32)
    }
}

/// Syntax shared by an inventory key and its layout references.
pub fn valid_key(name: &str) -> bool {
    name.len() <= 32
        && name.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'-' | b'_'))
}

/// An inventory has one stable name for each bit in the request mask.
pub fn valid_inventory(inventory: &[Descriptor]) -> bool {
    !inventory.is_empty()
        && inventory.len() <= MAX_TAPS
        && inventory
            .iter()
            .enumerate()
            .all(|(i, d)| d.valid() && inventory[..i].iter().all(|other| other.name != d.name))
}

/// The plugin's C callback table. No callback runs on the audio thread when the request mask is zero.
#[repr(C)]
pub struct Extension {
    /// Returns the number of immutable descriptors.
    pub count: Option<unsafe extern "C" fn(plugin: *const c_void) -> u32>,
    /// Writes one descriptor and returns 1, or reports absence with 0.
    pub info: Option<
        unsafe extern "C" fn(plugin: *const c_void, index: u32, out: *mut Descriptor) -> u32,
    >,
    /// Starts a collection interval before processing. Set bits identify the requested tap indices.
    pub begin: Option<unsafe extern "C" fn(plugin: *const c_void, mask: u32)>,
    /// After processing, writes up to `capacity` finite samples in time order and returns their count.
    pub read: Option<
        unsafe extern "C" fn(
            plugin: *const c_void,
            index: u32,
            out: *mut f32,
            capacity: u32,
        ) -> u32,
    >,
}

/// Bounded readings from one completed process call. Samples beyond each count are ignored.
#[repr(C)]
pub struct BlockTaps {
    counts: [u32; MAX_TAPS],
    samples: [[f32; MAX_BLOCK_SAMPLES]; MAX_TAPS],
}

impl BlockTaps {
    /// Empty backing storage, for allocation and initialization off the audio thread.
    pub const EMPTY: Self = Self {
        counts: [0; MAX_TAPS],
        samples: [[0.0; MAX_BLOCK_SAMPLES]; MAX_TAPS],
    };

    /// Audio thread. Clears metadata without copying the sample backing storage.
    pub fn clear(&mut self) {
        self.counts.fill(0);
    }

    /// Audio thread. Let a producer fill one stream. A malformed count or sample discards the stream.
    pub fn fill(&mut self, index: usize, read: impl FnOnce(&mut [f32]) -> usize) {
        if let Some(slot) = self.samples.get_mut(index) {
            let count = read(slot);
            self.counts[index] = if slot
                .get(..count)
                .is_some_and(|samples| samples.iter().all(|s| s.is_finite()))
            {
                count as u32
            } else {
                0
            };
        }
    }

    /// A validated stream, or an empty slice when nothing was written. In shared memory the
    /// writer is another process that [`BlockTaps::fill`] cannot hold to its checks, so the reader
    /// checks again: a count past the plane or a non-finite sample discards the stream.
    pub fn samples(&self, index: usize) -> &[f32] {
        let Some((&count, samples)) = self.counts.get(index).zip(self.samples.get(index)) else {
            return &[];
        };
        samples
            .get(..count as usize)
            .filter(|samples| samples.iter().all(|s| s.is_finite()))
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pad_activity_preserves_all_hit_counter_bits_and_checks_frames() {
        let mut frame = [0.0; MAX_PAD_ACTIVITY_FRAME];
        PadActivity::write(&mut frame, u32::MAX, 1, [Some(0.25), None].into_iter());
        let activity = PadActivity::decode(&frame, 2).unwrap();
        assert_eq!(activity.hit, u32::MAX);
        assert_eq!(activity.last_pad, 1);
        assert_eq!(&activity.playheads[..2], &[Some(0.25), None]);
        assert!(PadActivity::decode(&frame, 1).is_none());
        assert!(PadActivity::decode(&frame[..frame.len() - 1], 2).is_none());
        frame[1] = 65_536.0;
        assert!(PadActivity::decode(&frame, 2).is_none());
        frame[1] = 0.0;
        frame[4] = -0.5;
        assert!(PadActivity::decode(&frame, 2).is_none());
        frame[4] = -1.0;
        frame[5] = 0.5;
        assert!(PadActivity::decode(&frame, 2).is_none());
    }

    #[test]
    fn step_frames_carry_one_step_per_voice_and_array() {
        let mut frame = [0.0; MAX_STEP_FRAME];
        let written = StepPositions::write(&mut frame, 2, 3, |array, voice| {
            (voice == 0).then_some(array as u16 + 4)
        });
        assert_eq!(written, MAX_STEP_FRAME);
        let lengths = [16, 16, 8];
        let steps = StepPositions::decode(&frame, &lengths).unwrap();
        assert_eq!((steps.voices, steps.arrays), (2, 3));
        assert_eq!(steps.steps(2).collect::<Vec<_>>(), [6]);
        assert_eq!(steps.steps(3).count(), 0);
        assert!(
            StepPositions::decode(&frame, &lengths[..2]).is_none(),
            "array count"
        );
        assert!(StepPositions::decode(&frame[..MAX_STEP_FRAME - 1], &lengths).is_none());
        assert!(
            StepPositions::decode(&frame, &[16, 16, 6]).is_none(),
            "past the length"
        );
        frame[STEP_POSITIONS_HEADER + 1] = 0.5;
        assert!(StepPositions::decode(&frame, &lengths).is_none());
        frame[STEP_POSITIONS_HEADER + 1] = -1.0;
        frame[MAX_STEP_FRAME - 1] = 0.0;
        assert!(StepPositions::decode(&frame, &lengths).is_none(), "padding");
        frame[MAX_STEP_FRAME - 1] = -1.0;
        frame[0] = 17.0;
        assert!(
            StepPositions::decode(&frame, &lengths).is_none(),
            "too many voices"
        );
        let mut short = [0.0; 4];
        assert_eq!(StepPositions::write(&mut short, 1, 1, |_, _| None), 0);
        let mut descriptor = Descriptor::new("steps", STEP_POSITIONS, 1, 2 * MAX_STEP_FRAME as u32);
        assert!(descriptor.valid());
        descriptor.capacity -= 1;
        assert!(!descriptor.valid());
    }

    #[test]
    fn piano_frames_reject_invalid_controls_and_partial_storage() {
        let frame = [65535., 1., 1., 0.4, 0.2, 0.9, 1., 0., 60. / 127.];
        let activity = PianoActivity::decode(frame).unwrap();
        assert_eq!(activity.attacks, u16::MAX);
        assert_eq!(
            (activity.held, activity.pedal, activity.key),
            (true, false, 60)
        );
        for (slot, value) in [
            (0, 0.5),
            (0, 65536.),
            (1, -1.),
            (2, 0.4),
            (3, f32::NAN),
            (4, 1.1),
            (5, f32::INFINITY),
            (6, 0.5),
            (7, 2.),
            (8, 0.5 / 127.),
            (8, 1.5),
        ] {
            let mut bad = frame;
            bad[slot] = value;
            assert!(PianoActivity::decode(bad).is_none());
        }
        assert!(!Descriptor::new("action", PIANO_ACTIVITY, 1, 11).valid());
    }

    #[test]
    fn malformed_inventories_and_readings_are_ignored() {
        let mut descriptor = Descriptor::EMPTY;
        descriptor.name[..4].copy_from_slice(b"gain");
        descriptor.kind = REDUCTION;
        descriptor.audio_frames_per_sample = 32;
        descriptor.capacity = 1024;
        assert!(valid_inventory(&[descriptor]));
        assert!(!valid_inventory(&[descriptor, descriptor]));
        descriptor.capacity = MAX_CAPACITY + 1;
        assert!(!valid_inventory(&[descriptor]));

        let mut block = BlockTaps::EMPTY;
        block.fill(0, |samples| {
            samples[..3].copy_from_slice(&[1.0, 2.0, 3.0]);
            3
        });
        block.fill(1, |samples| samples.len() + 1);
        block.fill(2, |samples| {
            samples[0] = f32::INFINITY;
            1
        });
        assert_eq!(block.samples(0), [1.0, 2.0, 3.0]);
        assert!(block.samples(1).is_empty() && block.samples(2).is_empty());
        block.clear();
        assert!(block.samples(0).is_empty());

        // #230: written past `fill` (by a hostile bridge through shared memory).
        block.counts = [3, u32::MAX, MAX_BLOCK_SAMPLES as u32 + 1, 1];
        block.samples[0][1] = f32::NAN;
        block.samples[3][0] = 0.5;
        assert!(block.samples(0).is_empty() && block.samples(1).is_empty());
        assert!(block.samples(2).is_empty());
        assert_eq!(block.samples(3), [0.5]);
    }
}
