//! The notes a plugin holds, so an all-notes-off can end each of them (#243).
//!
//! Per key and MIDI channel (an *address*) it keeps the IDs of the sounding addressed notes, a
//! count of notes without an ID and a count of notes that came as MIDI 1.0 messages. A note-off
//! with an ID ends that note only, so a late or repeated one changes nothing; one without an ID
//! ends every structured note of its address, as CLAP's wildcard does. MIDI pairs note-offs with
//! note-ons, and a panic sends one MIDI note-off per MIDI strike still sounding, so a plugin that
//! gives every strike of a key its own voice ends them all.
//!
//! A bit set marks the addresses that hold anything, so a panic visits only those: an empty one
//! looks at 32 words. Everything is allocated in [`HeldNotes::new`]; the rest is RT.

use super::NO_NOTE_ID;

/// MIDI strikes of a key beyond the first that are still sounding, over all addresses, that a
/// panic ends one by one. Bounds the note-offs one panic sends (see `ALL_NOTES_OFF_ROOM`). A
/// repeat beyond the budget marks its address ([`Address::midi_overflow`]): it then counts as
/// held until a panic, which still sends it its counted releases.
pub(crate) const MIDI_REPEATS_KEPT: usize = 1024;

/// The note IDs one address holds at most; more go to its overflow mark.
const IDS_PER_ADDRESS: usize = 8;

/// Keys times MIDI channels; an address's index is `key * 16 + channel`.
const ADDRESSES: usize = 128 * 16;

/// Words of the bit set of held addresses.
const WORDS: usize = ADDRESSES / 64;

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

    fn release(channel: u8, key: u8, midi: bool) -> Note {
        Note {
            channel,
            key,
            velocity: 0,
            note_id: -1,
            midi,
        }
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

/// What one address holds.
#[derive(Debug, Clone, Copy)]
struct Address {
    /// The wire IDs of its sounding addressed notes (`NO_NOTE_ID`: an empty slot).
    ids: [u32; IDS_PER_ADDRESS],
    /// Notes without an ID, from structured note events.
    anonymous: u16,
    /// Notes from MIDI 1.0 messages, paired with their note-offs as MIDI does.
    midi: u16,
    /// A MIDI strike of this address went uncounted ([`MIDI_REPEATS_KEPT`] was used up): its
    /// note-offs can no longer tell when the last strike ends, so the address keeps one strike
    /// counted until a panic.
    midi_overflow: bool,
    /// An addressed note did not fit `ids`: the address counts as held until a wildcard
    /// note-off or a panic ends it.
    overflow: bool,
}

impl Address {
    const EMPTY: Address = Address {
        ids: [NO_NOTE_ID; IDS_PER_ADDRESS],
        anonymous: 0,
        midi: 0,
        midi_overflow: false,
        overflow: false,
    };

    fn held_by_events(&self) -> bool {
        self.anonymous > 0 || self.overflow || self.ids.iter().any(|&id| id != NO_NOTE_ID)
    }

    fn holds(&self) -> bool {
        self.midi > 0 || self.held_by_events()
    }
}

/// The notes a plugin holds (see the module documentation). Allocated at activation; RT: no
/// allocation after.
#[derive(Debug, Clone)]
pub(crate) struct HeldNotes {
    addresses: Box<[Address; ADDRESSES]>,
    /// Bit `index`: the address at `index` may hold a note. Set by every note-on, cleared when an
    /// address empties.
    active: [u64; WORDS],
    /// MIDI strikes counted beyond the first of their address, at most [`MIDI_REPEATS_KEPT`].
    repeats: usize,
    /// Addresses panics have visited, so tests can see a panic skip the empty ones.
    #[cfg(test)]
    visited: usize,
}

impl HeldNotes {
    pub(crate) fn new() -> HeldNotes {
        HeldNotes {
            addresses: Box::new([Address::EMPTY; ADDRESSES]),
            active: [0; WORDS],
            repeats: 0,
            #[cfg(test)]
            visited: 0,
        }
    }

    /// RT. A note-on: recorded and returned, its velocity clamped into `1 ..= 127`. `None` for a
    /// channel ≥ 16 or a key ≥ 128.
    pub(crate) fn on(&mut self, channel: u8, key: u8, velocity: u8, note_id: u32) -> Option<Note> {
        let index = index(channel, key)?;
        let address = &mut self.addresses[index];
        if note_id == NO_NOTE_ID {
            address.anonymous = address.anonymous.saturating_add(1);
        } else if !address.ids.contains(&note_id) {
            match address.ids.iter_mut().find(|id| **id == NO_NOTE_ID) {
                Some(free) => *free = note_id,
                None => address.overflow = true,
            }
        }
        self.mark(index);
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
    /// structured note of its address, as CLAP's wildcard does. `None` for a channel ≥ 16 or a
    /// key ≥ 128.
    pub(crate) fn off(&mut self, channel: u8, key: u8, note_id: u32) -> Option<Note> {
        let index = index(channel, key)?;
        let address = &mut self.addresses[index];
        if note_id == NO_NOTE_ID {
            *address = Address {
                midi: address.midi,
                midi_overflow: address.midi_overflow,
                ..Address::EMPTY
            };
        } else if let Some(id) = address.ids.iter_mut().find(|id| **id == note_id) {
            *id = NO_NOTE_ID;
        }
        self.unmark_if_empty(index);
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
        let index = index(channel, key)?;
        let on = on && velocity > 0;
        let address = &mut self.addresses[index];
        if on {
            if address.midi == 0 {
                address.midi = 1;
            } else if self.repeats < MIDI_REPEATS_KEPT && address.midi < u16::MAX {
                address.midi += 1;
                self.repeats += 1;
            } else {
                address.midi_overflow = true;
            }
            self.mark(index);
        } else {
            match address.midi {
                0 => {}
                // Uncounted strikes may still sound: the last counted one stays until a panic.
                1 if address.midi_overflow => {}
                1 => address.midi = 0,
                _ => {
                    address.midi -= 1;
                    self.repeats -= 1;
                }
            }
            self.unmark_if_empty(index);
        }
        Some(Note {
            channel,
            key,
            velocity: if on { velocity.min(127) } else { 0 },
            note_id: -1,
            midi: true,
        })
    }

    /// RT. The note-offs that end every held note, by key, then channel: a wildcard one for an
    /// address's structured notes and one MIDI one per MIDI strike. Afterwards nothing is held,
    /// also when the iterator is dropped early. Visits only the held addresses.
    pub(crate) fn release_all(&mut self) -> Releases<'_> {
        self.repeats = 0;
        Releases {
            notes: self,
            word: 0,
            current: None,
        }
    }

    /// RT. Forgets every held note without note-offs.
    pub(crate) fn clear(&mut self) {
        self.release_all().for_each(drop);
    }

    fn mark(&mut self, index: usize) {
        self.active[index / 64] |= 1 << (index % 64);
    }

    fn unmark_if_empty(&mut self, index: usize) {
        if !self.addresses[index].holds() {
            self.active[index / 64] &= !(1 << (index % 64));
        }
    }
}

/// The index of an address; `None` out of range.
fn index(channel: u8, key: u8) -> Option<usize> {
    (channel < 16 && key < 128).then(|| usize::from(key) * 16 + usize::from(channel))
}

/// The note-offs of a panic ([`HeldNotes::release_all`]); takes each address as it reaches it.
pub(crate) struct Releases<'a> {
    notes: &'a mut HeldNotes,
    /// The word of the bit set the next address is looked for in.
    word: usize,
    /// The address being released: channel, key, whether its structured notes still need their
    /// release, and how many MIDI note-offs it still needs.
    current: Option<(u8, u8, bool, u16)>,
}

impl Iterator for Releases<'_> {
    type Item = Note;

    fn next(&mut self) -> Option<Note> {
        loop {
            if let Some((channel, key, events, midi)) = &mut self.current {
                if std::mem::take(events) {
                    return Some(Note::release(*channel, *key, false));
                }
                if *midi > 0 {
                    *midi -= 1;
                    return Some(Note::release(*channel, *key, true));
                }
                self.current = None;
            }
            let active = &mut self.notes.active;
            while self.word < WORDS && active[self.word] == 0 {
                self.word += 1;
            }
            let bits = active.get_mut(self.word)?;
            let index = self.word * 64 + bits.trailing_zeros() as usize;
            *bits &= *bits - 1;
            let address = std::mem::replace(&mut self.notes.addresses[index], Address::EMPTY);
            #[cfg(test)]
            {
                self.notes.visited += 1;
            }
            self.current = Some((
                (index % 16) as u8,
                (index / 16) as u8,
                address.held_by_events(),
                address.midi,
            ));
        }
    }
}

impl Drop for Releases<'_> {
    /// Takes the addresses not reached yet, so nothing stays held.
    fn drop(&mut self) {
        self.for_each(drop);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn late_and_repeated_note_offs_end_only_their_own_note() {
        let mut held = HeldNotes::new();
        // A, panic, B, a late note-off of A, panic.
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
        // A note-off without an ID ends every structured note of its address, not MIDI ones.
        held.on(3, 64, 100, 7).unwrap();
        held.on(3, 64, 100, 8).unwrap();
        held.midi(3, 64, 100, true).unwrap();
        held.off(3, 64, NO_NOTE_ID).unwrap();
        let released: Vec<_> = held.release_all().map(|n| n.midi).collect();
        assert_eq!(released, [true]);
        // MIDI pairs note-offs with note-ons.
        held.midi(2, 40, 90, true);
        held.midi(2, 40, 90, true);
        held.midi(2, 40, 0, true);
        assert_eq!(held.release_all().count(), 1);
    }

    /// Seventh review: two strikes of one key as MIDI got one note-off from a panic, so a plugin
    /// with a voice per strike kept one sounding.
    #[test]
    fn every_midi_strike_of_a_key_gets_its_own_release() {
        let mut held = HeldNotes::new();
        held.midi(0, 60, 90, true);
        held.midi(0, 60, 90, true);
        held.midi(0, 60, 90, true);
        held.midi(0, 60, 0, false);
        let released: Vec<_> = held.release_all().collect();
        assert_eq!(released.len(), 2, "two strikes still sound");
        assert!(released.iter().all(|n| n.midi && n.key == 60 && !n.is_on()));
        // The repeats a panic counts are bounded; the address itself is always released.
        for _ in 0..MIDI_REPEATS_KEPT + 10 {
            held.midi(1, 70, 90, true);
        }
        held.midi(2, 71, 90, true);
        held.midi(2, 71, 90, true);
        assert_eq!(held.release_all().count(), 1 + MIDI_REPEATS_KEPT + 1);
        // The panic gave the budget back.
        held.midi(2, 71, 90, true);
        held.midi(2, 71, 90, true);
        assert_eq!(held.release_all().count(), 2);
    }

    /// Eighth review: with the repeat budget used up, a second strike of another key went
    /// uncounted, so the note-off of the first left the second sounding but no longer held.
    #[test]
    fn an_uncounted_repeat_keeps_its_key_held_until_a_panic() {
        let mut held = HeldNotes::new();
        for _ in 0..=MIDI_REPEATS_KEPT {
            held.midi(1, 70, 90, true);
        }
        for _ in 0..=MIDI_REPEATS_KEPT {
            held.midi(1, 70, 0, false);
        }
        // The budget is free again, then used up by another key.
        for _ in 0..=MIDI_REPEATS_KEPT {
            held.midi(1, 71, 90, true);
        }
        held.midi(2, 72, 90, true);
        held.midi(2, 72, 90, true);
        held.midi(2, 72, 0, false);
        // Even more note-offs than strikes do not end it.
        held.midi(2, 72, 0, false);
        let released: Vec<_> = held.release_all().map(|n| (n.channel, n.key)).collect();
        assert_eq!(released.iter().filter(|&&a| a == (2, 72)).count(), 1);
        assert_eq!(released.len(), 1 + MIDI_REPEATS_KEPT + 1);
        // The panic clears the mark.
        held.midi(2, 72, 90, true);
        held.midi(2, 72, 0, false);
        assert_eq!(held.release_all().count(), 0);
    }

    #[test]
    fn a_dropped_release_list_still_ends_every_note() {
        let mut held = HeldNotes::new();
        held.on(0, 10, 100, NO_NOTE_ID);
        held.on(5, 90, 100, NO_NOTE_ID);
        assert_eq!(held.release_all().take(1).count(), 1);
        assert_eq!(held.release_all().count(), 0);
        held.on(0, 10, 100, NO_NOTE_ID);
        held.clear();
        assert_eq!(held.release_all().count(), 0);
    }

    /// Seventh review: a panic copied and walked the whole table, about 29 µs each even when
    /// nothing was held, so a block of 1,000 panics overran a 128-frame block's 2.67 ms. A panic
    /// looks at the addresses the bit set marks, and an address a note-off emptied is unmarked.
    #[test]
    fn a_panic_visits_only_the_held_addresses() {
        let mut held = HeldNotes::new();
        let visited = |held: &mut HeldNotes| {
            let before = held.visited;
            let released = held.release_all().count();
            (held.visited - before, released)
        };
        assert_eq!(visited(&mut held), (0, 0), "an empty panic visits nothing");
        held.on(0, 60, 100, 1);
        held.on(5, 90, 100, NO_NOTE_ID);
        held.midi(3, 10, 100, true);
        held.on(1, 20, 100, 2);
        held.off(1, 20, 2);
        assert_eq!(visited(&mut held), (3, 3));
        assert_eq!(visited(&mut held), (0, 0));
    }

    /// The time a panic takes at several fill levels (optimised: `cargo test --release -p
    /// komponist-plugin-host held_notes::tests::panic_cost -- --ignored --nocapture`).
    #[test]
    #[ignore = "release performance measurement"]
    fn panic_cost() {
        let mut held = HeldNotes::new();
        for addresses in [0usize, 16, 256, 2048] {
            let start = std::time::Instant::now();
            for _ in 0..1000 {
                for index in 0..addresses {
                    held.on((index % 16) as u8, (index / 16) as u8, 100, NO_NOTE_ID);
                }
                std::hint::black_box(held.release_all().count());
            }
            let us = start.elapsed().as_secs_f64() * 1e3;
            println!("{addresses} held addresses: {us:.2} µs per note-ons and panic");
        }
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
        assert!(held.midi(16, 0, 1, true).is_none());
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
            // Every address holds a structured and a MIDI note, and MIDI repeats use up their
            // budget: the most one panic sends.
            for key in 0..128 {
                for channel in 0..16 {
                    held.on(channel, key, 100, NO_NOTE_ID);
                    held.midi(channel, key, 100, true);
                    held.midi(channel, key, 100, true);
                }
            }
            let released = held.release_all().count();
            held.on(0, 1, 1, 1);
            held.clear();
            released + held.release_all().count()
        });
        assert_eq!(released, 2 * ADDRESSES + MIDI_REPEATS_KEPT);
        assert_eq!(
            released + 16 + komponist_bridge_protocol::shm::INPUT_EVENT_CAPACITY,
            super::super::ALL_NOTES_OFF_ROOM
        );
    }
}
