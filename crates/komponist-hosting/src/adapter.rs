//! What the CLAP and VST3 processors share (#243): the stereo adaptation of a plugin's audio ports
//! ([`StereoAdapter`]) and the held-note tracking behind all-notes-off ([`HeldNotes`]).
//!
//! komponist always hands a plugin stereo in and stereo out; the plugin's ports (CLAP) or buses
//! (VST3) are adapted:
//!
//! - **Input:** the main input port gets the stereo input; a mono port gets `(L + R) / 2`, a port
//!   with more than two channels gets L and R in its first two channels and silence in the rest.
//!   The sidechain port (#6) gets the block's sidechain the same way, or silence without one; a
//!   plugin may opt into the main input as the fallback for an unconnected sidechain. Every further
//!   input port is silent.
//! - **Output:** the main output port is read back; a mono port goes to both channels, a port with
//!   more channels contributes its first two; channels the plugin flags silent (VST3
//!   `silenceFlags`) are zeroed. Other output ports are rendered and discarded. A plugin without
//!   output ports passes the input through.
//!
//! Notes: a wire `NoteOn` is always a note-on, its velocity clamped into `1 ..= 127` (the wire
//! contract's range; a note end has its own kind, `NoteOff`). Channels ≥ 16 and keys ≥ 128 are
//! dropped (the wire format does not range-check them). All-notes-off becomes one note-off per
//! held note and sustain off (CC 64 = 0) on every channel whose pedal the host passed down
//! ([`Pedals`]), so notes a pedal holds after their key went up end too; the event lists keep
//! [`ALL_NOTES_OFF_ROOM`] spare slots. The hard cut stays the processor's reset.
//!
//! Everything is allocated in the constructors (activation, main thread); the rest is RT.

/// "No note id" in `WireEvent::note_id`.
pub(crate) const NO_NOTE_ID: u32 = u32::MAX;

/// The sustain controller.
pub(crate) const CC_SUSTAIN: u8 = 64;

/// Room in an input event list beyond one slot per wire event, for all-notes-offs: up to two
/// note-offs (structured and MIDI) for every address held when the block began and a sustain off for every pedal down then, plus one
/// release for each wire event of the block, since a note or pedal pressed in the block and
/// released by a later all-notes-off takes two slots, its own and its release's. So any number of
/// all-notes-offs in one block fits.
pub(crate) const ALL_NOTES_OFF_ROOM: usize =
    2 * 16 * 128 + 16 + komponist_ipc::shm::INPUT_EVENT_CAPACITY;

/// Channel counts of one direction's audio ports (CLAP) or buses (VST3) and which ones are the
/// main and the sidechain port.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct AudioLayout {
    pub(crate) channels: Vec<u32>,
    pub(crate) main: Option<usize>,
    /// Inputs only: the sidechain port (#6).
    pub(crate) sidechain: Option<usize>,
    /// Inputs only: an unconnected sidechain gets the main input (a plugin's opt-in).
    pub(crate) sidechain_from_main: bool,
}

impl AudioLayout {
    fn total_channels(&self) -> usize {
        self.channels.iter().map(|&c| c as usize).sum()
    }
}

/// Scratch audio for every port of one direction, channel after channel, `stride` = the largest
/// block; and the adaptation to and from stereo (module docs).
#[derive(Debug)]
pub(crate) struct StereoAdapter {
    channels: Vec<u32>,
    main: Option<usize>,
    sidechain: Option<usize>,
    sidechain_from_main: bool,
    /// Per port: the index of its first channel.
    firsts: Vec<usize>,
    stride: usize,
    /// Never resized after `new`, so pointers into it stay valid (VST3 hands them to the plugin).
    data: Vec<f32>,
}

impl StereoAdapter {
    /// Main thread, at activation: buffers for `layout` and blocks of up to `max_frames`.
    pub(crate) fn new(layout: &AudioLayout, max_frames: usize) -> StereoAdapter {
        let firsts = layout
            .channels
            .iter()
            .scan(0usize, |first, &count| {
                let this = *first;
                *first += count as usize;
                Some(this)
            })
            .collect();
        StereoAdapter {
            channels: layout.channels.clone(),
            main: layout.main,
            sidechain: layout.sidechain,
            // Only with a main port that has channels to take the signal from.
            sidechain_from_main: layout.sidechain_from_main
                && layout.main.is_some_and(|main| layout.channels[main] > 0),
            firsts,
            stride: max_frames,
            data: vec![0.0; layout.total_channels() * max_frames],
        }
    }

    /// The main port.
    pub(crate) fn main(&self) -> Option<usize> {
        self.main
    }

    /// The index of `port`'s first channel among all channels.
    pub(crate) fn first_channel(&self, port: usize) -> usize {
        self.firsts[port]
    }

    /// Main thread: a pointer to the first sample of every channel, in order. They stay valid
    /// while `self` lives (the buffer is never resized; moving `self` does not move it).
    pub(crate) fn channel_pointers(&mut self) -> Vec<*mut f32> {
        let stride = self.stride;
        let total: usize = self.channels.iter().map(|&c| c as usize).sum();
        let base = self.data.as_mut_ptr();
        // `wrapping_add`: with `stride == 0` every pointer is the (dangling) base, never read.
        (0..total)
            .map(|ch| base.wrapping_add(ch * stride))
            .collect()
    }

    /// Channel `ch` of `port`, `frames` long.
    pub(crate) fn port_channel(&mut self, port: usize, ch: usize, frames: usize) -> &mut [f32] {
        let start = (self.firsts[port] + ch) * self.stride;
        &mut self.data[start..start + frames]
    }

    /// Channel `ch` of the main port, `frames` long.
    pub(crate) fn main_channel(&mut self, ch: usize, frames: usize) -> &mut [f32] {
        let main = self.main.expect("a main port");
        self.port_channel(main, ch, frames)
    }

    fn main_channels(&self) -> usize {
        self.main.map_or(0, |m| self.channels[m] as usize)
    }

    /// RT. Per port, its channels' first `frames` samples; the shape the clack buffer builders
    /// want. No allocation.
    pub(crate) fn ports_mut(
        &mut self,
        frames: usize,
    ) -> impl ExactSizeIterator<Item = impl Iterator<Item = &mut [f32]>> {
        let stride = self.stride;
        let mut rest = self.data.as_mut_slice();
        self.channels.iter().map(move |&count| {
            let (port, tail) = std::mem::take(&mut rest).split_at_mut(count as usize * stride);
            rest = tail;
            port.chunks_exact_mut(stride.max(1))
                .map(move |c| &mut c[..frames])
        })
    }

    /// RT. Writes the stereo `src` into `port`, adapted to its channel count: a mono port gets the
    /// mid signal, a port with more channels L and R and (already) silence in the rest.
    fn write_stereo(&mut self, port: usize, src: [&[f32]; 2], frames: usize) {
        match self.channels[port] {
            0 => {}
            1 => {
                let mono = self.port_channel(port, 0, frames);
                for ((m, l), r) in mono.iter_mut().zip(src[0]).zip(src[1]) {
                    *m = 0.5 * (l + r);
                }
            }
            _ => {
                for (ch, samples) in src.iter().enumerate() {
                    self.port_channel(port, ch, frames)
                        .copy_from_slice(&samples[..frames]);
                }
            }
        }
    }

    /// RT. Zeroes the first `frames` of every channel.
    pub(crate) fn clear(&mut self, frames: usize) {
        // `max(1)`: `chunks_exact_mut(0)` panics, and with `stride == 0` there is no sample.
        for channel in self.data.chunks_exact_mut(self.stride.max(1)) {
            channel[..frames].fill(0.0);
        }
    }

    /// RT, input side: silences every port, then writes the stereo `input` into the main port and
    /// the `sidechain` into its port, adapted to their channel counts. Without a sidechain this
    /// block, only a plugin that opted into the main-input fallback gets the main signal there.
    pub(crate) fn fill_from_stereo(
        &mut self,
        input: [&[f32]; 2],
        sidechain: Option<[&[f32]; 2]>,
        frames: usize,
    ) {
        self.clear(frames);
        if let Some(main) = self.main {
            self.write_stereo(main, input, frames);
        }
        let sidechain = sidechain.or(self.sidechain_from_main.then_some(input));
        if let (Some(port), Some(sidechain)) = (self.sidechain, sidechain) {
            self.write_stereo(port, sidechain, frames);
        }
    }

    /// RT, output side: copies the main port into the stereo `output` (mono to both channels);
    /// channel `c` is zeroed instead if bit `c` of `silent` is set. Without a main port the `input`
    /// passes through.
    pub(crate) fn read_to_stereo(
        &mut self,
        input: [&[f32]; 2],
        output: &mut [&mut [f32]; 2],
        frames: usize,
        silent: u64,
    ) {
        let copy = |this: &mut StereoAdapter, ch: usize, dst: &mut [f32]| {
            if silent & (1 << ch) != 0 {
                dst[..frames].fill(0.0);
            } else {
                dst[..frames].copy_from_slice(this.main_channel(ch, frames));
            }
        };
        match self.main_channels() {
            0 => {
                for (dst, src) in output.iter_mut().zip(input) {
                    dst[..frames].copy_from_slice(&src[..frames]);
                }
            }
            1 => {
                let [left, right] = output;
                copy(self, 0, left);
                right[..frames].copy_from_slice(&left[..frames]);
            }
            _ => {
                for (ch, dst) in output.iter_mut().enumerate() {
                    copy(self, ch, dst);
                }
            }
        }
    }

    /// The whole scratch buffer (tests).
    #[cfg(test)]
    pub(crate) fn data_mut(&mut self) -> &mut [f32] {
        &mut self.data
    }
}

/// A note-on (`velocity` 1 ..= 127) or note-off (`velocity` 0) for a plugin, after [`HeldNotes`]
/// recorded it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Note {
    pub(crate) channel: u8,
    pub(crate) key: u8,
    pub(crate) velocity: u8,
    /// The plugin's note id: `-1` for none, else the wire id's low 31 bits.
    pub(crate) note_id: i32,
    /// A release of notes that came as MIDI 1.0 messages: a port that takes MIDI gets it as a
    /// MIDI note-off, the form those notes arrived in.
    pub(crate) midi: bool,
}

impl Note {
    pub(crate) fn is_on(&self) -> bool {
        self.velocity > 0
    }
}

/// The note id a plugin gets for a wire note id: `-1` for [`NO_NOTE_ID`], else its low 31 bits
/// (CLAP and VST3 ids are non-negative `i32`s).
pub(crate) fn plugin_note_id(note_id: u32) -> i32 {
    if note_id == NO_NOTE_ID {
        -1
    } else {
        (note_id & i32::MAX as u32) as i32
    }
}

/// The channels whose sustain pedal the host passed down to the plugin and not up again, so an
/// all-notes-off lifts exactly those: notes a pedal holds after their key went up get no
/// note-off. RT: no allocation.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Pedals(u16);

impl Pedals {
    /// Follows a MIDI 1.0 message the plugin receives: sustain (CC 64, down from 64) and Reset All
    /// Controllers (CC 121, pedal up).
    pub(crate) fn observe(&mut self, [status, controller, value]: [u8; 3]) {
        if status & 0xF0 != 0xB0 {
            return;
        }
        let bit = 1 << (status & 0x0F);
        match controller & 0x7F {
            CC_SUSTAIN if value & 0x7F >= 64 => self.0 |= bit,
            CC_SUSTAIN | 121 => self.0 &= !bit,
            _ => {}
        }
    }

    /// The channels whose pedal is down, lowest first; afterwards none is.
    pub(crate) fn release(&mut self) -> impl Iterator<Item = u8> + use<> {
        let mut down = std::mem::take(&mut self.0);
        std::iter::from_fn(move || {
            if down == 0 {
                return None;
            }
            let channel = down.trailing_zeros() as u8;
            down &= down - 1;
            Some(channel)
        })
    }

    /// Marks `channel`'s pedal down again (a release that could not be sent).
    pub(crate) fn keep(&mut self, channel: u8) {
        self.0 |= 1 << (channel & 0x0F);
    }

    /// Follows a controller the host tried to pass on through a mapping (VST3): `delivered` is
    /// `None` where the plugin maps no parameter to it, `Some(false)` where the mapped change was
    /// dropped. Only what reached the plugin changes its pedal; a dropped release goes to `retry`.
    pub(crate) fn deliver(
        &mut self,
        retry: &mut Pedals,
        message: [u8; 3],
        delivered: Option<bool>,
    ) {
        let [status, controller, value] = message;
        let release = match controller & 0x7F {
            CC_SUSTAIN => value & 0x7F < 64,
            121 => true,
            _ => return,
        };
        match delivered {
            Some(true) => self.observe(message),
            Some(false) if release && self.0 & (1 << (status & 0x0F)) != 0 => {
                retry.keep(status & 0x0F);
            }
            // Unmapped, or a press that did not arrive: the plugin's pedal did not change.
            Some(false) | None => {}
        }
    }

    /// Releases every pedal through `send` (`false`: the release was dropped), keeping each
    /// dropped one in `retry` for the next attempt.
    pub(crate) fn lift(&mut self, retry: &mut Pedals, mut send: impl FnMut(u8) -> bool) {
        for channel in self.release() {
            if !send(channel) {
                retry.keep(channel);
            }
        }
    }
}

/// The note IDs one address (key and channel) holds at most; more go to its overflow mark.
const IDS_PER_ADDRESS: usize = 8;

/// What one address holds.
#[derive(Debug, Clone, Copy, Default)]
struct Address {
    /// The wire IDs of its sounding addressed notes (`NO_NOTE_ID`: an empty slot).
    ids: [u32; IDS_PER_ADDRESS],
    /// Notes without an ID, from structured note events.
    anonymous: u16,
    /// Notes from MIDI 1.0 messages, paired with their note-offs as MIDI does.
    midi: u16,
    /// An addressed note did not fit `ids`: the address counts as held until a wildcard
    /// note-off or a panic ends it.
    overflow: bool,
}

impl Address {
    const EMPTY: Address = Address {
        ids: [NO_NOTE_ID; IDS_PER_ADDRESS],
        anonymous: 0,
        midi: 0,
        overflow: false,
    };

    fn held_by_events(&self) -> bool {
        self.anonymous > 0 || self.overflow || self.ids.iter().any(|&id| id != NO_NOTE_ID)
    }
}

/// The notes a plugin holds, per key and MIDI channel, so an all-notes-off can end each sounding
/// address: the IDs of its addressed notes (a late or repeated note-off of an ID ends only that
/// note, if it still sounds), and counts of notes without an ID and of MIDI notes. Allocated at
/// activation; RT: no allocation after.
#[derive(Debug, Clone)]
pub(crate) struct HeldNotes {
    held: Box<[[Address; 16]; 128]>,
}

impl HeldNotes {
    pub(crate) fn new() -> HeldNotes {
        HeldNotes {
            held: Box::new([[Address::EMPTY; 16]; 128]),
        }
    }

    /// RT. A note-on: recorded and returned, its velocity clamped into `1 ..= 127`. `None` for a
    /// channel ≥ 16 or a key ≥ 128.
    pub(crate) fn on(&mut self, channel: u8, key: u8, velocity: u8, note_id: u32) -> Option<Note> {
        let address = self.slot(channel, key)?;
        if note_id == NO_NOTE_ID {
            address.anonymous = address.anonymous.saturating_add(1);
        } else if !address.ids.contains(&note_id) {
            match address.ids.iter_mut().find(|id| **id == NO_NOTE_ID) {
                Some(free) => *free = note_id,
                None => address.overflow = true,
            }
        }
        Some(Note {
            channel,
            key,
            velocity: velocity.clamp(1, 127),
            note_id: plugin_note_id(note_id),
            midi: false,
        })
    }

    /// RT. A note-off: recorded and returned (also for a note that is not held). One with an ID
    /// ends that note only; a late or repeated one changes nothing. One without an ID ends every
    /// note of its address, as CLAP's wildcard does. `None` for a channel ≥ 16 or a key ≥ 128.
    pub(crate) fn off(&mut self, channel: u8, key: u8, note_id: u32) -> Option<Note> {
        let address = self.slot(channel, key)?;
        if note_id == NO_NOTE_ID {
            let midi = address.midi;
            *address = Address::EMPTY;
            address.midi = midi;
        } else if let Some(id) = address.ids.iter_mut().find(|id| **id == note_id) {
            *id = NO_NOTE_ID;
        }
        Some(Note {
            channel,
            key,
            velocity: 0,
            note_id: plugin_note_id(note_id),
            midi: false,
        })
    }

    /// RT. A MIDI 1.0 note message (a note-on with velocity 0 is a note-off): counted, as MIDI
    /// pairs note-offs with note-ons, and returned. `None` for a channel ≥ 16 or a key ≥ 128.
    pub(crate) fn midi(&mut self, channel: u8, key: u8, velocity: u8, on: bool) -> Option<Note> {
        let address = self.slot(channel, key)?;
        let on = on && velocity > 0;
        address.midi = if on {
            address.midi.saturating_add(1)
        } else {
            address.midi.saturating_sub(1)
        };
        Some(Note {
            channel,
            key,
            velocity: if on { velocity.min(127) } else { 0 },
            note_id: -1,
            midi: true,
        })
    }

    /// RT. A wildcard note-off for every address that still holds a note, by key, then channel
    /// (and a MIDI one for its MIDI notes); afterwards nothing is held. At most two per address.
    pub(crate) fn release_all(&mut self) -> impl Iterator<Item = Note> + use<> {
        let held = std::mem::replace(&mut *self.held, [[Address::EMPTY; 16]; 128]);
        (0..128u8).flat_map(move |key| {
            let addresses = held[key as usize];
            (0..16u8).flat_map(move |channel| {
                let address = addresses[channel as usize];
                let release = |midi| Note {
                    channel,
                    key,
                    velocity: 0,
                    note_id: -1,
                    midi,
                };
                let events = address.held_by_events().then(|| release(false));
                let midi = (address.midi > 0).then(|| release(true));
                events.into_iter().chain(midi)
            })
        })
    }

    /// RT. Forgets every held note without note-offs.
    pub(crate) fn clear(&mut self) {
        *self.held = [[Address::EMPTY; 16]; 128];
    }

    fn slot(&mut self, channel: u8, key: u8) -> Option<&mut Address> {
        self.held
            .get_mut(usize::from(key))?
            .get_mut(usize::from(channel))
    }
}

#[cfg(test)]
mod pedal_tests {
    use super::*;

    #[test]
    fn late_and_repeated_note_offs_end_only_their_own_note() {
        let mut held = HeldNotes::new();
        // The review's sequence: A, panic, B, a late note-off of A, panic.
        held.on(0, 60, 100, 1).unwrap();
        assert_eq!(held.release_all().count(), 1);
        held.on(0, 60, 100, 2).unwrap();
        held.off(0, 60, 1).unwrap();
        assert_eq!(held.release_all().count(), 1, "B still sounds");
        // A repeated note-off of one ID leaves another one held.
        held.on(0, 60, 100, 3).unwrap();
        held.on(0, 60, 100, 4).unwrap();
        held.off(0, 60, 3).unwrap();
        held.off(0, 60, 3).unwrap();
        assert_eq!(held.release_all().count(), 1, "4 still sounds");
        // More IDs than an address keeps: it stays held until a wildcard or a panic.
        for id in 10..20 {
            held.on(0, 61, 100, id).unwrap();
        }
        for id in 10..20 {
            held.off(0, 61, id).unwrap();
        }
        assert_eq!(
            held.release_all().count(),
            1,
            "the overflow is released by the panic"
        );
        // Raw MIDI notes are held too, and released in their own form.
        held.midi(3, 62, 90, true).unwrap();
        let released: Vec<_> = held.release_all().collect();
        assert_eq!(released.len(), 1);
        assert!(released[0].midi && released[0].channel == 3);
    }

    #[test]
    fn a_retrigger_keeps_its_key_held_after_the_first_note_off() {
        let mut held = HeldNotes::new();
        held.on(0, 60, 100, 1).unwrap();
        held.on(0, 60, 100, 2).unwrap();
        // The first note's late note-off: the retrigger still sounds.
        held.off(0, 60, 1).unwrap();
        let released: Vec<_> = held.release_all().map(|n| (n.channel, n.key)).collect();
        assert_eq!(released, [(0, 60)], "the panic still ends the retrigger");
        assert_eq!(held.release_all().count(), 0);
        // A note-off without an ID ends every note of its address.
        held.on(3, 64, 100, 7).unwrap();
        held.on(3, 64, 100, 8).unwrap();
        held.off(3, 64, NO_NOTE_ID).unwrap();
        assert_eq!(held.release_all().count(), 0);
        // MIDI pairs note-offs with note-ons.
        held.midi(2, 40, 90, true);
        held.midi(2, 40, 90, true);
        held.midi(2, 40, 0, true);
        assert_eq!(held.release_all().count(), 1);
    }

    #[test]
    fn pedals_follow_sustain_and_reset_and_lift_once() {
        let mut pedals = Pedals::default();
        pedals.observe([0xB0, 64, 127]);
        pedals.observe([0xB3, 64, 64]);
        pedals.observe([0xB5, 64, 63]);
        pedals.observe([0x93, 64, 127]);
        assert_eq!(pedals.release().collect::<Vec<_>>(), [0, 3]);
        assert_eq!(pedals.release().count(), 0, "a second panic lifts nothing");
        pedals.observe([0xB2, 64, 127]);
        pedals.observe([0xB2, 121, 0]);
        assert_eq!(
            pedals.release().count(),
            0,
            "reset all controllers lifts it"
        );
    }

    #[test]
    fn only_controllers_that_reach_the_plugin_change_its_pedal() {
        let (mut pedals, mut retry) = (Pedals::default(), Pedals::default());
        // A press that the full pool dropped did not reach the plugin.
        pedals.deliver(&mut retry, [0xB0, 64, 127], Some(false));
        assert_eq!(pedals.release().count(), 0);
        pedals.deliver(&mut retry, [0xB1, 64, 127], Some(true));
        // CC 121 the plugin does not map leaves its pedal down.
        pedals.deliver(&mut retry, [0xB1, 121, 0], None);
        // A dropped release is retried; the pedal stays down until one arrives.
        pedals.deliver(&mut retry, [0xB1, 64, 0], Some(false));
        assert_eq!(retry.release().collect::<Vec<_>>(), [1]);
        assert_eq!(pedals.release().collect::<Vec<_>>(), [1]);
        // An arrived release lifts it.
        pedals.deliver(&mut retry, [0xB2, 64, 127], Some(true));
        pedals.deliver(&mut retry, [0xB2, 64, 0], Some(true));
        assert_eq!(pedals.release().count(), 0);
        assert_eq!(retry.release().count(), 0);
    }

    #[test]
    fn a_dropped_release_is_kept_for_the_next_block() {
        let mut pedals = Pedals::default();
        for channel in [1, 4, 9] {
            pedals.observe([0xB0 | channel, 64, 100]);
        }
        let mut retry = Pedals::default();
        // A full pool takes only the first release.
        let mut room = 1;
        pedals.lift(&mut retry, |_| {
            let sent = room > 0;
            room -= i32::from(sent);
            sent
        });
        assert_eq!(pedals.release().count(), 0);
        let mut sent = Vec::new();
        let mut next = Pedals::default();
        retry.lift(&mut next, |channel| {
            sent.push(channel);
            true
        });
        assert_eq!(sent, [4, 9]);
        assert_eq!(next.release().count(), 0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout(channels: &[u32], main: Option<usize>, sidechain: Option<usize>) -> AudioLayout {
        AudioLayout {
            channels: channels.to_vec(),
            main,
            sidechain,
            sidechain_from_main: false,
        }
    }

    #[test]
    fn ports_mut_shapes_channels() {
        let mut ports = StereoAdapter::new(&layout(&[1, 2, 0, 1], Some(0), None), 3);
        for (i, sample) in ports.data_mut().iter_mut().enumerate() {
            *sample = i as f32;
        }
        let shapes: Vec<Vec<Vec<f32>>> = ports
            .ports_mut(2)
            .map(|port| port.map(|c| c.to_vec()).collect())
            .collect();
        assert_eq!(
            shapes,
            vec![
                vec![vec![0.0, 1.0]],
                vec![vec![3.0, 4.0], vec![6.0, 7.0]],
                vec![],
                vec![vec![9.0, 10.0]],
            ]
        );
    }

    #[test]
    fn channel_pointers_point_into_the_buffer() {
        let mut ports = StereoAdapter::new(&layout(&[2, 0, 1], Some(0), None), 4);
        let pointers = ports.channel_pointers();
        assert_eq!(pointers.len(), 3);
        let base = ports.data_mut().as_mut_ptr();
        for (ch, &pointer) in pointers.iter().enumerate() {
            assert_eq!(pointer, base.wrapping_add(ch * 4));
        }
        assert_eq!(ports.first_channel(2), 2);
        // No channels: no pointers.
        assert!(
            StereoAdapter::new(&AudioLayout::default(), 4)
                .channel_pointers()
                .is_empty()
        );
    }

    #[test]
    fn the_sidechain_goes_into_its_port_or_silence() {
        let left = [1.0, 2.0, 3.0];
        let right = [3.0, 4.0, 5.0];
        let sc = [[0.5f32; 3], [-0.5f32; 3]];
        // Main stereo, a stereo sidechain port, a mono third port.
        let mut ports = StereoAdapter::new(&layout(&[2, 2, 1], Some(0), Some(1)), 4);
        ports.data_mut().fill(9.0);
        ports.fill_from_stereo([&left, &right], Some([&sc[0], &sc[1]]), 3);
        assert_eq!(ports.main_channel(0, 3), &left);
        assert_eq!(ports.main_channel(1, 3), &right);
        assert_eq!(ports.port_channel(1, 0, 3), &sc[0]);
        assert_eq!(ports.port_channel(1, 1, 3), &sc[1]);
        assert_eq!(ports.port_channel(2, 0, 3), &[0.0; 3]);
        // No sidechain this block: the port is silent again.
        ports.fill_from_stereo([&left, &right], None, 3);
        assert_eq!(ports.port_channel(1, 0, 3), &[0.0; 3]);
        assert_eq!(ports.port_channel(1, 1, 3), &[0.0; 3]);
        // A mono sidechain port gets the mid signal.
        let mut ports = StereoAdapter::new(&layout(&[2, 1], Some(0), Some(1)), 3);
        ports.fill_from_stereo([&left, &right], Some([&left, &right]), 3);
        assert_eq!(ports.port_channel(1, 0, 3), &[2.0, 3.0, 4.0]);
    }

    #[test]
    fn an_opted_in_sidechain_uses_main_only_until_a_source_is_connected() {
        let input = [[1.0, 2.0], [3.0, 4.0]];
        let mut opted = layout(&[2, 2], Some(0), Some(1));
        opted.sidechain_from_main = true;
        let mut ports = StereoAdapter::new(&opted, 2);
        ports.fill_from_stereo([&input[0], &input[1]], None, 2);
        assert_eq!(ports.port_channel(1, 0, 2), &input[0]);
        assert_eq!(ports.port_channel(1, 1, 2), &input[1]);
        let silence = [0.0; 2];
        ports.fill_from_stereo([&input[0], &input[1]], Some([&silence, &silence]), 2);
        assert_eq!(ports.port_channel(1, 0, 2), &silence);
        assert_eq!(ports.port_channel(1, 1, 2), &silence);
        // A main port without channels has nothing to fall back to.
        let mut empty_main = layout(&[0, 2], Some(0), Some(1));
        empty_main.sidechain_from_main = true;
        let mut ports = StereoAdapter::new(&empty_main, 2);
        ports.data_mut().fill(9.0);
        ports.fill_from_stereo([&input[0], &input[1]], None, 2);
        assert_eq!(ports.port_channel(1, 0, 2), &silence);
    }

    #[test]
    fn stereo_input_adapts_to_the_main_port() {
        let left = [1.0, 2.0, 3.0];
        let right = [3.0, 4.0, 5.0];
        // Sidechain (2 ch) first, mono main second: main gets the mid signal, the rest is silent.
        let mut ports = StereoAdapter::new(&layout(&[2, 1], Some(1), None), 4);
        ports.data_mut().fill(9.0);
        ports.fill_from_stereo([&left, &right], None, 3);
        assert_eq!(ports.main_channel(0, 3), &[2.0, 3.0, 4.0]);
        assert_eq!(&ports.data_mut()[0..3], &[0.0; 3]);
        assert_eq!(&ports.data_mut()[4..7], &[0.0; 3]);
        // Four channels: L and R, then silence.
        let mut ports = StereoAdapter::new(&layout(&[4], Some(0), None), 3);
        ports.fill_from_stereo([&left, &right], None, 3);
        assert_eq!(ports.main_channel(0, 3), &left);
        assert_eq!(ports.main_channel(1, 3), &right);
        assert_eq!(ports.main_channel(3, 3), &[0.0; 3]);
    }

    #[test]
    fn the_main_output_adapts_to_stereo() {
        let input = [[7.0f32; 2], [8.0f32; 2]];
        let input = [&input[0][..], &input[1][..]];
        let (mut l, mut r) = ([0.0f32; 2], [0.0f32; 2]);
        // Mono to both channels.
        let mut ports = StereoAdapter::new(&layout(&[1], Some(0), None), 2);
        ports.main_channel(0, 2).copy_from_slice(&[0.5, -0.5]);
        ports.read_to_stereo(input, &mut [&mut l, &mut r], 2, 0);
        assert_eq!((l, r), ([0.5, -0.5], [0.5, -0.5]));
        // A mono channel flagged silent: both are zeroed.
        ports.read_to_stereo(input, &mut [&mut l, &mut r], 2, 0b1);
        assert_eq!((l, r), ([0.0; 2], [0.0; 2]));
        // A channel flagged silent is zeroed, the other copied.
        let mut ports = StereoAdapter::new(&layout(&[2], Some(0), None), 2);
        ports.data_mut().fill(0.25);
        ports.read_to_stereo(input, &mut [&mut l, &mut r], 2, 0b10);
        assert_eq!((l, r), ([0.25; 2], [0.0; 2]));
        // No output port: the input passes through.
        let mut ports = StereoAdapter::new(&AudioLayout::default(), 2);
        ports.read_to_stereo(input, &mut [&mut l, &mut r], 2, 0);
        assert_eq!((l, r), ([7.0; 2], [8.0; 2]));
    }

    /// `max_frames == 0` (CLAP used to panic in `clear`, VST3 did not): nothing to do, no panic.
    #[test]
    fn a_zero_frame_adapter_is_inert() {
        let mut ports = StereoAdapter::new(&layout(&[2], Some(0), None), 0);
        ports.clear(0);
        ports.fill_from_stereo([&[], &[]], None, 0);
        assert_eq!(ports.ports_mut(0).map(Iterator::count).sum::<usize>(), 0);
    }

    #[test]
    fn the_adapter_allocates_nothing_while_processing() {
        let left = [1.0f32; 4];
        let right = [2.0f32; 4];
        let mut ports = StereoAdapter::new(&layout(&[2, 1, 1], Some(0), Some(1)), 4);
        let (mut l, mut r) = ([0.0f32; 4], [0.0f32; 4]);
        assert_no_alloc::assert_no_alloc(|| {
            ports.fill_from_stereo([&left, &right], Some([&right, &left]), 4);
            let channels: usize = ports.ports_mut(4).map(Iterator::count).sum();
            ports.clear(4);
            ports.read_to_stereo([&left, &right], &mut [&mut l, &mut r], 4, 0);
            assert_eq!(channels, 4);
        });
    }

    #[test]
    fn notes_are_held_until_released() {
        let mut held = HeldNotes::new();
        let on = held.on(2, 60, 100, 7).unwrap();
        assert_eq!(
            on,
            Note {
                channel: 2,
                key: 60,
                velocity: 100,
                note_id: 7,
                midi: false,
            }
        );
        assert!(on.is_on());
        held.on(0, 60, 1, NO_NOTE_ID).unwrap();
        held.on(15, 127, 127, u32::MAX - 1).unwrap();
        held.on(1, 0, 64, 9).unwrap();
        // Ended before the all-notes-off: not released again.
        let off = held.off(1, 0, 9).unwrap();
        assert!(!off.is_on());
        assert_eq!(off.note_id, 9);
        // A note-off of another ID ends nothing that sounds.
        held.off(0, 60, 5).unwrap();
        let released: Vec<(u8, u8)> = held.release_all().map(|n| (n.key, n.channel)).collect();
        // By key, then channel.
        assert_eq!(released, [(60, 0), (60, 2), (127, 15)]);
        assert!(held.release_all().all(|n| !n.is_on() && n.note_id == -1));
        assert_eq!(held.release_all().count(), 0);
    }

    #[test]
    fn out_of_range_notes_are_dropped() {
        let mut held = HeldNotes::new();
        assert!(held.on(16, 60, 100, NO_NOTE_ID).is_none());
        assert!(held.on(0, 128, 100, NO_NOTE_ID).is_none());
        assert!(held.off(255, 255, NO_NOTE_ID).is_none());
        assert!(held.on(0, 0, 1, NO_NOTE_ID).is_some() && held.on(15, 127, 1, 0).is_some());
        assert_eq!(held.release_all().count(), 2);
    }

    /// The divergence #243 resolved: a wire note-on with velocity 0 (outside the wire contract)
    /// stays a note-on (CLAP read it as a note-off, VST3 clamped it), and above 127 it is clamped.
    #[test]
    fn a_wire_note_on_is_always_a_note_on_with_a_valid_velocity() {
        let mut held = HeldNotes::new();
        assert_eq!(held.on(0, 60, 0, NO_NOTE_ID).unwrap().velocity, 1);
        assert_eq!(held.on(0, 61, 200, NO_NOTE_ID).unwrap().velocity, 127);
        assert_eq!(held.release_all().count(), 2);
        // A MIDI note-on with velocity 0 is a note-off.
        held.midi(3, 62, 90, true);
        assert!(!held.midi(3, 62, 0, true).unwrap().is_on());
        assert!(held.midi(3, 62, 5, true).unwrap().is_on());
        assert!(!held.midi(3, 62, 5, false).unwrap().is_on());
        assert_eq!(held.release_all().count(), 0);
    }

    #[test]
    fn note_ids_map_to_non_negative_plugin_ids() {
        assert_eq!(plugin_note_id(NO_NOTE_ID), -1);
        assert_eq!(plugin_note_id(0), 0);
        assert_eq!(plugin_note_id(u32::MAX - 1), i32::MAX - 1);
        assert_eq!(plugin_note_id((1 << 31) | 5), 5);
    }

    #[test]
    fn held_notes_allocate_nothing() {
        let mut held = HeldNotes::new();
        let released = assert_no_alloc::assert_no_alloc(|| {
            // Every address holds a structured and a MIDI note: two releases each.
            for key in 0..128 {
                for channel in 0..16 {
                    held.on(channel, key, 100, NO_NOTE_ID);
                    held.midi(channel, key, 100, true);
                }
            }
            let released = held.release_all().count();
            held.on(0, 1, 1, 1);
            held.clear();
            released + held.release_all().count()
        });
        assert_eq!(
            released + 16 + komponist_ipc::shm::INPUT_EVENT_CAPACITY,
            ALL_NOTES_OFF_ROOM
        );
    }
}
