//! Standard MIDI Files (`.mid`, #743): [`MidiFile::parse`] turns one into notes and controller
//! lanes, [`write`] turns performances into a type 1 file.
//!
//! The input is untrusted: every malformed file is an error or loses the malformed part, and
//! nothing here panics on it (`check_bytes`, run by the proptests and the `midi_file` fuzz target).
//!
//! What has no place in the document is left out: program changes, polyphonic pressure, SysEx,
//! channel mode messages (CC 120–127), lyrics and markers.

use std::collections::{BTreeMap, VecDeque};
use std::fmt;

use midly::num::{u4, u7, u14, u15, u24, u28};
use midly::{
    EventIter, Format, Header, MetaMessage, MidiMessage, PitchBend, Smf, Timing, TrackEvent,
    TrackEventKind,
};

use crate::edits::{NewNote, valid_meter};
use crate::time::{MAX_DOC_TICK, Meter, PPQ, Tempo, Tick};
use crate::{ControllerKind, ControllerLane};

/// Largest file [`MidiFile::parse`] accepts, in bytes. Songs take kilobytes.
pub const MAX_FILE_BYTES: usize = 16 << 20;
/// Most parts a file may have: each one becomes a clip, most of them a track.
pub const MAX_PARTS: usize = 256;
/// Most notes and controller changes of a file, for import (controllers that go to several parts
/// count for each) and export.
pub const MAX_EVENTS: usize = 1 << 22;
/// Longest part name, in characters.
const MAX_NAME_CHARS: usize = 100;
/// The first channel mode message (All Sound Off); a controller lane never holds one.
const FIRST_MODE_MESSAGE: u8 = 120;
/// The channel General MIDI reserves for drums (channel 10).
const DRUM_CHANNEL: usize = 9;

/// Why a file cannot be imported.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MidiFileError {
    /// Not a Standard MIDI File.
    Invalid,
    /// A type 2 file: independent patterns without a common timeline.
    Sequences,
    /// Positions in SMPTE frames instead of beats.
    Timecode,
    /// No notes and no controllers.
    Empty,
    /// More than [`MAX_FILE_BYTES`], [`MAX_PARTS`] or [`MAX_EVENTS`].
    TooLarge,
    /// An event lies beyond [`MAX_DOC_TICK`].
    TooLong,
}

impl fmt::Display for MidiFileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            MidiFileError::Invalid => "not a MIDI file",
            MidiFileError::Sequences => "type 2 files are not supported",
            MidiFileError::Timecode => "SMPTE time division is not supported",
            MidiFileError::Empty => "no notes and no controllers",
            MidiFileError::TooLarge => "file too large",
            MidiFileError::TooLong => "events beyond the longest project",
        })
    }
}

impl std::error::Error for MidiFileError {}

/// What a file holds, in project ticks.
#[derive(Debug, Clone, PartialEq)]
pub struct MidiFile {
    /// The first tempo, limited to what a project accepts.
    pub tempo: Option<Tempo>,
    /// The first meter, if a project accepts it.
    pub meter: Option<Meter>,
    /// Whether tempo or meter change later in the file.
    pub changes: bool,
    /// One part per file track and channel, in file order. Never empty.
    pub parts: Vec<MidiPart>,
}

/// The notes and controllers of one channel of a file track.
#[derive(Debug, Clone, PartialEq)]
pub struct MidiPart {
    /// Name of the file track.
    pub name: Option<String>,
    /// The channel, `0 ..= 15`, if the file track holds several parts.
    pub channel: Option<u8>,
    /// Notes from the start of the file.
    pub notes: Vec<NewNote>,
    /// Controller lanes from the start of the file, valid for
    /// [`set_take_controllers`](crate::edits::set_take_controllers).
    pub controllers: Vec<ControllerLane>,
    /// End of the file track, at or after the end of the last note and controller.
    pub end: Tick,
}

/// Messages of one part, in file order.
#[derive(Default)]
struct Messages {
    end: Tick,
    notes: Vec<NewNote>,
    /// Indices into `notes` of the sounding notes per key, oldest first.
    open: BTreeMap<u8, VecDeque<usize>>,
    controllers: Vec<(Tick, Controller)>,
}

#[derive(Clone, Copy)]
enum Controller {
    Cc(u8, u8),
    Bend(u16),
    Pressure(u8),
}

impl Messages {
    fn note_on(&mut self, at: Tick, pitch: u8, velocity: u8) {
        self.open
            .entry(pitch)
            .or_default()
            .push_back(self.notes.len());
        self.notes.push(NewNote {
            start: at,
            length: Tick(1),
            pitch,
            velocity,
        });
    }

    fn note_off(&mut self, at: Tick, pitch: u8) {
        if let Some(index) = self.open.get_mut(&pitch).and_then(VecDeque::pop_front) {
            let note = &mut self.notes[index];
            note.length = (at - note.start).max(Tick(1));
        }
    }

    /// Ends the track: notes without a note-off last until here.
    fn finish(&mut self, end: Tick) {
        for (pitch, count) in self
            .open
            .iter()
            .map(|(p, o)| (*p, o.len()))
            .collect::<Vec<_>>()
        {
            for _ in 0..count {
                self.note_off(end, pitch);
            }
        }
        let notes = self.notes.iter().map(|note| note.start + note.length).max();
        let controllers = self.controllers.last().map(|(at, _)| *at + Tick(1));
        self.end = end
            .max(notes.unwrap_or_default())
            .max(controllers.unwrap_or_default())
            .min(MAX_DOC_TICK);
    }
}

impl MidiFile {
    /// Notes and controller changes of all parts.
    pub fn events(&self) -> usize {
        let parts = self.parts.iter();
        parts
            .map(|part| {
                let lanes = part.controllers.iter();
                part.notes.len() + lanes.map(|lane| lane.points.len()).sum::<usize>()
            })
            .sum()
    }

    /// Reads a type 0 or type 1 file. Each channel of a file track becomes a part, because a clip
    /// has no channels. Controllers of a channel whose notes are on another file track join those
    /// notes.
    pub fn parse(bytes: &[u8]) -> Result<MidiFile, MidiFileError> {
        if bytes.len() > MAX_FILE_BYTES {
            return Err(MidiFileError::TooLarge);
        }
        let (ppq, tracks) = read_chunks(bytes)?;
        // `None` beyond the document's range.
        let tick = |at: u64| {
            let scaled = (at.checked_mul(PPQ as u64)? + ppq / 2) / ppq;
            i64::try_from(scaled)
                .ok()
                .map(Tick)
                .filter(|tick| *tick <= MAX_DOC_TICK)
        };

        let mut tempos: Vec<(u64, u32)> = Vec::new();
        let mut meters: Vec<(u64, (u8, u8))> = Vec::new();
        let mut names = Vec::with_capacity(tracks.len());
        let mut ports = Vec::with_capacity(tracks.len());
        let mut parts: BTreeMap<(usize, u8), Messages> = BTreeMap::new();
        for (index, events) in tracks.into_iter().enumerate() {
            let mut name = None;
            let mut port = 0;
            let mut now = 0u64;
            // midly ends a track at a malformed event.
            for event in EventIter::new(events).map_while(Result::ok) {
                now += u64::from(event.delta.as_int());
                match event.kind {
                    TrackEventKind::Midi { channel, message } => {
                        let at = tick(now).ok_or(MidiFileError::TooLong)?;
                        message_into(&mut parts, (index, channel.as_int()), at, message)?;
                    }
                    TrackEventKind::Meta(MetaMessage::TrackName(text)) if name.is_none() => {
                        name = decode_name(text);
                    }
                    TrackEventKind::Meta(MetaMessage::MidiPort(number)) => port = number.as_int(),
                    TrackEventKind::Meta(MetaMessage::Tempo(us)) if us.as_int() > 0 => {
                        tempos.push((now, us.as_int()));
                    }
                    TrackEventKind::Meta(MetaMessage::TimeSignature(num, den, ..)) => {
                        meters.push((now, (num, den)));
                    }
                    _ => {}
                }
            }
            names.push(name);
            ports.push(port);
            let end = tick(now).unwrap_or(MAX_DOC_TICK);
            for (_, part) in parts.range_mut((index, 0)..=(index, 15)) {
                part.finish(end);
            }
        }
        join_controllers(&mut parts, &ports)?;
        parts.retain(|_, part| !part.notes.is_empty() || !part.controllers.is_empty());
        if parts.is_empty() {
            return Err(MidiFileError::Empty);
        }

        let (tempo, tempo_changes) = first(tempos);
        let (meter, meter_changes) = first(meters);
        let siblings = |track: usize| parts.range((track, 0)..=(track, 15)).count();
        let split: Vec<bool> = parts
            .keys()
            .map(|&(track, _)| siblings(track) > 1)
            .collect();
        Ok(MidiFile {
            tempo: tempo.map(tempo_of),
            meter: meter.and_then(meter_of),
            changes: tempo_changes || meter_changes,
            parts: parts
                .into_iter()
                .zip(split)
                .map(|(((track, channel), part), split)| MidiPart {
                    name: names[track].clone(),
                    channel: split.then_some(channel),
                    controllers: lanes(&part.controllers),
                    notes: part.notes,
                    end: part.end,
                })
                .collect(),
        })
    }
}

/// The ticks per quarter note and the bytes of every track. Read here, not with `midly::parse`:
/// midly 0.5.3 overflows on some SMPTE divisions, also in a second header anywhere in the file.
fn read_chunks(mut bytes: &[u8]) -> Result<(u64, Vec<&[u8]>), MidiFileError> {
    let Some((b"MThd", &[_, format, _, _, high, low, ..])) = next_chunk(&mut bytes) else {
        return Err(MidiFileError::Invalid);
    };
    if format == 2 {
        return Err(MidiFileError::Sequences);
    }
    if high & 0x80 != 0 {
        return Err(MidiFileError::Timecode);
    }
    let ppq = u64::from(u16::from_be_bytes([high, low]));
    if ppq == 0 {
        return Err(MidiFileError::Invalid);
    }
    let mut tracks = Vec::new();
    while let Some((id, track)) = next_chunk(&mut bytes) {
        if id == b"MTrk" {
            tracks.push(track);
        }
    }
    Ok((ppq, tracks))
}

/// Takes the next chunk, its type and its content, off `bytes`. A cut off file ends inside its
/// last chunk.
fn next_chunk<'a>(bytes: &mut &'a [u8]) -> Option<(&'a [u8; 4], &'a [u8])> {
    let (id, rest) = bytes.split_first_chunk()?;
    let (length, rest) = rest.split_first_chunk()?;
    let length = usize::try_from(u32::from_be_bytes(*length)).unwrap_or(usize::MAX);
    let (content, rest) = rest.split_at(length.min(rest.len()));
    *bytes = rest;
    Some((id, content))
}

/// Adds a channel message to its part, which it creates.
fn message_into(
    parts: &mut BTreeMap<(usize, u8), Messages>,
    key: (usize, u8),
    at: Tick,
    message: MidiMessage,
) -> Result<(), MidiFileError> {
    let controller = match message {
        MidiMessage::NoteOn { .. } | MidiMessage::NoteOff { .. } => None,
        MidiMessage::Controller { controller, value } if controller < FIRST_MODE_MESSAGE => {
            Some(Controller::Cc(controller.as_int(), value.as_int()))
        }
        MidiMessage::PitchBend { bend } => Some(Controller::Bend(bend.0.as_int())),
        MidiMessage::ChannelAftertouch { vel } => Some(Controller::Pressure(vel.as_int())),
        _ => return Ok(()),
    };
    if parts.len() >= MAX_PARTS && !parts.contains_key(&key) {
        return Err(MidiFileError::TooLarge);
    }
    let part = parts.entry(key).or_default();
    match message {
        // Even the shortest note needs a tick.
        MidiMessage::NoteOn { vel, .. } if vel > 0 && at == MAX_DOC_TICK => {
            return Err(MidiFileError::TooLong);
        }
        MidiMessage::NoteOn { key, vel } if vel > 0 => part.note_on(at, key.as_int(), vel.as_int()),
        MidiMessage::NoteOn { key, .. } | MidiMessage::NoteOff { key, .. } => {
            part.note_off(at, key.as_int());
        }
        _ => part.controllers.extend(controller.map(|c| (at, c))),
    }
    Ok(())
}

/// Gives the controllers of a file track without notes to every part with notes on its port and
/// channel, if there is one: a MIDI controller applies to the whole channel. The controllers of a
/// track with notes stay there, because many programs write independent tracks on one channel.
fn join_controllers(
    parts: &mut BTreeMap<(usize, u8), Messages>,
    ports: &[u8],
) -> Result<(), MidiFileError> {
    let route = |&(track, channel): &(usize, u8)| (ports[track], channel);
    let mut homes: BTreeMap<(u8, u8), usize> = BTreeMap::new();
    for (key, _) in parts.iter().filter(|(_, part)| !part.notes.is_empty()) {
        *homes.entry(route(key)).or_default() += 1;
    }
    let home_count = |key: &(usize, u8)| homes.get(&route(key)).copied().unwrap_or_default();
    // Checked before the copies exist: they multiply what the file holds.
    let events = parts.iter().map(|(key, part)| {
        let lone = part.notes.is_empty();
        let copies = if lone { home_count(key).max(1) } else { 1 };
        part.notes.len() + part.controllers.len() * copies
    });
    if events.sum::<usize>() > MAX_EVENTS {
        return Err(MidiFileError::TooLarge);
    }
    let mut lone: BTreeMap<(u8, u8), Vec<(Tick, Controller)>> = BTreeMap::new();
    parts.retain(|key, part| {
        let keep = !part.notes.is_empty() || home_count(key) == 0;
        if !keep {
            let shared = lone.entry(route(key)).or_default();
            shared.append(&mut part.controllers);
        }
        keep
    });
    for (key, part) in parts.iter_mut() {
        let Some(shared) = lone.get(&route(key)) else {
            continue;
        };
        part.controllers.extend(shared);
        part.controllers.sort_by_key(|(at, _)| *at);
        if let Some((last, _)) = part.controllers.last() {
            part.end = part.end.max(*last + Tick(1)).min(MAX_DOC_TICK);
        }
    }
    Ok(())
}

/// One lane per controller, in the order of their first message. CC 0–31 combine with their fine
/// halves (CC 32–63) when the part has both.
fn lanes(messages: &[(Tick, Controller)]) -> Vec<ControllerLane> {
    let mut used = [false; 128];
    for (_, message) in messages {
        if let Controller::Cc(number, _) = message {
            used[usize::from(*number)] = true;
        }
    }
    let paired = |coarse: u8| used[usize::from(coarse)] && used[usize::from(coarse) + 32];
    let mut halves = [(0u8, 0u8); 32];
    let mut lanes: Vec<ControllerLane> = Vec::new();
    for &(at, message) in messages {
        let (kind, high_resolution, value) = match message {
            Controller::Cc(number @ 0..=63, value) if paired(number % 32) => {
                let pair = &mut halves[usize::from(number % 32)];
                // MIDI 1.0: a new coarse value resets the fine one.
                *pair = if number < 32 {
                    (value, 0)
                } else {
                    (pair.0, value)
                };
                let value = u16::from(pair.0) << 7 | u16::from(pair.1);
                (ControllerKind::Cc(number % 32), true, value)
            }
            Controller::Cc(number, value) => {
                (ControllerKind::Cc(number), false, u16::from(value) << 7)
            }
            Controller::Pressure(value) => (
                ControllerKind::ChannelPressure,
                false,
                u16::from(value) << 7,
            ),
            Controller::Bend(value) => (ControllerKind::PitchBend, false, value),
        };
        let index = lanes.iter().position(|lane| lane.kind == kind);
        let index = index.unwrap_or_else(|| {
            lanes.push(ControllerLane {
                kind,
                high_resolution,
                linear: false,
                initial: None,
                points: Vec::new(),
            });
            lanes.len() - 1
        });
        match lanes[index].points.last_mut() {
            Some(last) if last.0 == at => last.1 = value,
            _ => lanes[index].points.push((at, value)),
        }
    }
    lanes
}

/// The earliest value (at one tick the last one counts) and whether another value follows.
fn first<T: Copy + PartialEq>(mut values: Vec<(u64, T)>) -> (Option<T>, bool) {
    values.sort_by_key(|(at, _)| *at);
    let Some(&(start, _)) = values.first() else {
        return (None, false);
    };
    let index = values.partition_point(|(at, _)| *at == start) - 1;
    let value = values[index].1;
    (
        Some(value),
        values[index..].iter().any(|(_, v)| *v != value),
    )
}

/// The tempo of `us` microseconds per quarter note. A file stores whole microseconds; rounding to
/// 1/1000 bpm gives back the tempo the file was written with.
fn tempo_of(us: u32) -> Tempo {
    let bpm = (60_000_000_000.0 / f64::from(us)).round() / 1000.0;
    Tempo::new(bpm.clamp(Tempo::MIN_BPM, Tempo::MAX_BPM))
}

fn meter_of((num, den): (u8, u8)) -> Option<Meter> {
    let den = 1u8.checked_shl(u32::from(den))?;
    Some(Meter { num, den }).filter(|meter| valid_meter(*meter))
}

/// UTF-8, else Latin-1 (what old files use), without control characters.
fn decode_name(text: &[u8]) -> Option<String> {
    let text = match std::str::from_utf8(text) {
        Ok(text) => text.to_owned(),
        Err(_) => text.iter().map(|&byte| char::from(byte)).collect(),
    };
    let text: String = text.chars().filter(|c| !c.is_control()).collect();
    let name: String = text.trim().chars().take(MAX_NAME_CHARS).collect();
    let name = name.trim_end();
    (!name.is_empty()).then(|| name.to_owned())
}

/// What [`write`] puts on one file track.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Performance {
    /// Track name.
    pub name: String,
    /// Notes in any order. A note ends where the next one with its pitch starts, as in playback.
    pub notes: Vec<NewNote>,
    /// Controller changes as `(tick, kind, high_resolution, value)`; the order of one tick is kept.
    pub controllers: Vec<(Tick, ControllerKind, bool, u16)>,
    /// End of the track; later notes and controllers extend it.
    pub end: Tick,
}

/// A type 1 file at 960 PPQ: a track named `name` with tempo and meter, then one track per
/// performance. Each has its own channel; the drum channel stays free, and every 15 performances take
/// the next MIDI port. `None` when the performances do not fit a MIDI file.
pub fn write(
    name: &str,
    tempo: Tempo,
    meter: Meter,
    performances: &[Performance],
) -> Option<Vec<u8>> {
    let us = (60_000_000.0 / tempo.bpm)
        .round()
        .clamp(1.0, f64::from(u24::max_value().as_int()));
    let song = [
        MetaMessage::TrackName(name.as_bytes()),
        MetaMessage::Tempo(u24::new(us as u32)),
        // Metronome click each quarter note (24 clocks), 8 thirty-seconds per quarter note.
        MetaMessage::TimeSignature(meter.num, meter.den.trailing_zeros() as u8, 24, 8),
        MetaMessage::EndOfTrack,
    ];
    let mut tracks = vec![
        song.map(|meta| event(0, TrackEventKind::Meta(meta)))
            .to_vec(),
    ];
    for (index, performance) in performances.iter().enumerate() {
        let channel = index % 15;
        let channel = channel + usize::from(channel >= DRUM_CHANNEL);
        let mut events = track(performance, u4::new(channel as u8))?;
        if index >= 15 {
            let port = u8::try_from(index / 15).ok().and_then(u7::try_from)?;
            let port = MetaMessage::MidiPort(port);
            events.insert(0, event(0, TrackEventKind::Meta(port)));
        }
        tracks.push(events);
    }
    let header = Header::new(Format::Parallel, Timing::Metrical(u15::new(PPQ as u16)));
    let mut bytes = Vec::new();
    Smf { header, tracks }.write(&mut bytes).ok()?;
    Some(bytes)
}

fn event(delta: u32, kind: TrackEventKind<'_>) -> TrackEvent<'_> {
    TrackEvent {
        delta: u28::new(delta),
        kind,
    }
}

fn track(performance: &Performance, channel: u4) -> Option<Vec<TrackEvent<'_>>> {
    // At one tick: note-offs, controllers, note-ons.
    let mut messages: Vec<(Tick, u8, MidiMessage)> = Vec::new();
    let mut notes = performance.notes.clone();
    notes.sort_by_key(|note| (note.pitch, note.start));
    for (index, note) in notes.iter().enumerate() {
        let next = notes.get(index + 1).filter(|next| next.pitch == note.pitch);
        let end = note.start + note.length;
        let end = next.map_or(end, |next| end.min(next.start));
        if end <= note.start {
            continue;
        }
        let key = u7::new(note.pitch.min(127));
        let vel = u7::new(note.velocity.clamp(1, 127));
        messages.push((note.start, 2, MidiMessage::NoteOn { key, vel }));
        let vel = u7::new(64);
        messages.push((end, 0, MidiMessage::NoteOff { key, vel }));
    }
    for &(at, kind, high_resolution, value) in &performance.controllers {
        let value = value.min(ControllerLane::MAX_VALUE);
        let coarse = u7::new((value >> 7) as u8);
        let cc = |controller: u8, value| MidiMessage::Controller {
            controller: u7::new(controller.min(127)),
            value,
        };
        match kind {
            ControllerKind::Cc(number) => {
                messages.push((at, 1, cc(number, coarse)));
                if high_resolution && number < 32 {
                    messages.push((at, 1, cc(number + 32, u7::new((value & 127) as u8))));
                }
            }
            ControllerKind::PitchBend => {
                let bend = PitchBend(u14::new(value));
                messages.push((at, 1, MidiMessage::PitchBend { bend }));
            }
            ControllerKind::ChannelPressure => {
                messages.push((at, 1, MidiMessage::ChannelAftertouch { vel: coarse }));
            }
        }
    }
    messages.sort_by_key(|&(at, rank, _)| (at, rank));

    let name = MetaMessage::TrackName(performance.name.as_bytes());
    let mut events = vec![event(0, TrackEventKind::Meta(name))];
    let mut now = Tick::ZERO;
    let mut advance = |to: Tick| {
        let delta = u32::try_from((to - now).0).ok()?;
        now = to;
        (delta <= u28::max_value().as_int()).then_some(delta)
    };
    for (at, _, message) in messages {
        let kind = TrackEventKind::Midi { channel, message };
        events.push(event(advance(at)?, kind));
    }
    let rest = advance(performance.end).unwrap_or(0);
    events.push(event(rest, TrackEventKind::Meta(MetaMessage::EndOfTrack)));
    Some(events)
}

/// The harness for hostile input: whatever parses must satisfy the document's invariants and
/// survive being written and read again. Any error is a pass.
#[doc(hidden)]
pub fn check_bytes(bytes: &[u8]) {
    let Ok(file) = MidiFile::parse(bytes) else {
        return;
    };
    assert!((1..=MAX_PARTS).contains(&file.parts.len()));
    if let Some(tempo) = file.tempo {
        assert!((Tempo::MIN_BPM..=Tempo::MAX_BPM).contains(&tempo.bpm));
    }
    assert!(file.meter.is_none_or(valid_meter));
    let mut performances = Vec::new();
    for part in &file.parts {
        assert!(part.end <= MAX_DOC_TICK);
        for note in &part.notes {
            assert!(note.start >= Tick::ZERO && note.length >= Tick(1));
            assert!(note.start + note.length <= part.end);
            assert!(note.pitch <= 127 && (1..=127).contains(&note.velocity));
        }
        crate::validate::validate_controllers(&part.controllers).expect("valid lanes");
        performances.push(Performance {
            name: part.name.clone().unwrap_or_default(),
            notes: part.notes.clone(),
            controllers: part
                .controllers
                .iter()
                .flat_map(|lane| {
                    let points = lane.points.iter();
                    points.map(|&(at, value)| (at, lane.kind, lane.high_resolution, value))
                })
                .collect(),
            end: part.end,
        });
    }
    let tempo = file.tempo.unwrap_or_default();
    let written = write("Fuzz", tempo, file.meter.unwrap_or_default(), &performances)
        .expect("an imported file can be exported");
    if written.len() <= MAX_FILE_BYTES {
        let again = MidiFile::parse(&written).expect("a written file can be read");
        assert_eq!(again.tempo, Some(tempo));
    }
}

#[cfg(test)]
mod tests;
