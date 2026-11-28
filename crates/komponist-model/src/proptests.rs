//! Property tests across the crate: random edit sequences through [`Document`] (undo all restores
//! the initial project, redo all the final one, every step keeps the invariants, errors change
//! nothing), gestures and untracked edits, the save → load round trip of edited projects, and the
//! routing graph (wave 9): random routing edits never make a cycle or a dangling reference, and on
//! random raw graphs the cycle check, the topological order and the target lists agree with a
//! brute-force transitive closure.
//!
//! The edits cover MIDI, steps, devices, routing, audio clips (the overlap cut, tempo changes,
//! takes, Warp, flattening), automation lanes and clip envelopes, and track macros (#232). The
//! sessions start from the demo, an empty project or [`mixed_project`] (audio tracks in a group,
//! an effect bus, lanes, envelopes and macro mappings).
//!
//! Case counts are the defaults of [`cases`]; `PROPTEST_CASES` scales them for a longer run.

use std::path::PathBuf;
use std::sync::Arc;

use proptest::prelude::*;

use crate::audio::{AudioFile, AudioInput, AudioTake, ClipTimeMode, HardwareInput, MonitorMode};
use crate::automation::{AutomationMode, AutomationOwner, AutomationTarget, Point, Points, Shape};
use crate::document::Document;
use crate::edits::automation as auto;
use crate::edits::macros as macro_edits;
use crate::edits::tests::check_invariants;
use crate::edits::{
    self, AudioClipProp, ChannelProp, ClipProp, EditError, ExclusiveFlag, NewAudioTrack, NewBus,
    NewClip, NewClipContent, NewDevice, NewNote, NewTrack, ProjectProp, SendProp, StepClipProp,
    StepProp, StepRowProp, StepRowSpec, TrackProp, VelocityChange,
};
use crate::fixtures::{automation_project, demo_project, empty_project};
use crate::ids::{ClipId, DeviceId, LaneId, NoteId, SendId, TrackId};
use crate::macros::{MACRO_COUNT, Mapping};
use crate::params::ParamId;
use crate::persist::{from_json, to_json};
use crate::project::{
    Channel, ChannelRef, ClipContent, ClipKind, Device, DeviceRole, Hue, MidiChannelSel,
    MidiInputSel, PluginFormat, PluginRef, Project, Sidechain, Tap, Track, TrackKind, TrackOutput,
    TrackSend,
};
use crate::routing;
use crate::time::{Meter, StepResolution, Tempo, Tick, TickRange};

/// `default` cases, or `PROPTEST_CASES` when it is set (`with_cases` would ignore it).
fn cases(default: u32) -> u32 {
    std::env::var("PROPTEST_CASES")
        .ok()
        .and_then(|cases| cases.parse().ok())
        .unwrap_or(default)
}

// ------------------------------------------------------------------------------------------------
// Operations
// ------------------------------------------------------------------------------------------------

/// One edit with abstract targets; `pick` values select an existing object modulo the count (or a
/// missing one when there is none, which exercises the error paths).
#[derive(Debug, Clone)]
enum Op {
    Project(u8, i32),
    Master(u8, i32),
    AddTrack {
        instrument: u8,
        index: Option<u8>,
        arm: bool,
    },
    RemoveTrack(u16),
    MoveTracks(u16, u16, u8),
    TrackProp(u16, u8, i32),
    Exclusive(u16, bool),
    AddClip {
        track: u16,
        start: i64,
        length: i64,
        step: bool,
        notes: Vec<(i64, i64, u8, u8)>,
    },
    RemoveClip(u16),
    MoveClips(u16, u16, i64, i32),
    CopyClips(u16, u16, i64, i32),
    Duplicate(u16),
    Length(u16, i64),
    Loop(u16, Option<i64>, i64),
    Split(u16, i64),
    Mute(u16, bool),
    ClipProp(u16, u8, i32),
    AddNotes(u16, Vec<(i64, i64, u8, u8)>),
    RemoveNote(u16, u16),
    MoveNotes(u16, u16, i64, i32),
    CopyNotes(u16, u16, i64, i32),
    Resize(u16, u16, i64),
    Velocity(u16, u16, bool, i16),
    Quantize(u16, Option<u16>, u8),
    Step(u16, u8, u8, u8, u8),
    Pattern(u16, u8, u8),
    Row(u16, u8, u8, u8),
    Rows(u16, u8),
    ToMidi(u16),
    InsertDevice {
        track: u16,
        master: bool,
        index: u8,
        instrument: bool,
    },
    ReplaceInstrument(u16),
    RemoveDevice(u16),
    MoveDevice(u16, u8),
    Bypass(u16, bool),
    State(u16, Vec<u8>),
    AddTake(u16),
    SelectTake(u16, u8),
    AddBus {
        group: bool,
        index: Option<u8>,
        members: Vec<u16>,
        senders: Vec<u16>,
    },
    SetOutput(Vec<u16>, Option<u16>),
    AddSend(u16, u16),
    SetSend(u16, u8, i32, u16),
    RemoveSend(u16),
    SetSidechain(u16, Option<u16>, bool),
    DuplicateTracks(Vec<u16>),
    /// A tempo in hundredths of a bpm: retimes the Fixed audio clips (and cuts what then overlaps).
    Tempo(u32),
    AddAudioTrack(Option<u8>),
    AddAudioClip {
        track: u16,
        start: i64,
        length: i64,
        file: u8,
        offset: u64,
    },
    AudioProp(u16, u8, i32),
    /// Warp on or off; on any clip, so other kinds are refused.
    Warp(u16, bool),
    /// Left edge of an audio clip, relative to its start.
    TrimStart(u16, i64),
    AddAudioTake(u16, u8, u64),
    SelectAudioTake(u16, u8),
    /// Rename a take; `false` = an empty name (refused).
    RenameAudioTake(u16, u8, bool),
    RemoveAudioTake(u16, u8),
    RelinkAudio(u16, u8),
    Flatten(u16, i64, u8),
    AddLane(Owner, u16),
    /// Remove, clear, mode or height of a lane.
    LaneEdit(Owner, u16, u8, i32),
    RetargetLane(Owner, u16, u16),
    LanePoints(Owner, u16, Vec<RawPoint>),
    AllModes(Owner, u8),
    Shown(Owner, bool),
    PasteDeviceLanes(u16, u16),
    /// Add, remove or set the points of a clip envelope.
    ClipEnvelope(u16, u16, u8, Vec<RawPoint>),
    MacroValue(u16, u8, i16),
    /// Rename a macro; `false` = the empty name (the display fallback).
    RenameMacro(u16, u8, bool),
    AddMapping {
        track: u16,
        slot: u8,
        target: u16,
        min: i16,
        max: i16,
        invert: bool,
        bend: i16,
    },
    /// Remove, clear, range, invert or bend of a mapping.
    MappingEdit(u16, u8, u16, u8, i16, i16),
}

/// The channel of an automation edit: the master (`true`) or the picked track.
type Owner = (bool, u16);

/// A point: tick, value in hundredths (outside 0 … 1 too), shape.
type RawPoint = (i64, i16, u8);

/// Routing edits, plus the track edits that change the routing (remove, move, add).
fn routing_op() -> impl Strategy<Value = Op> {
    let pick = any::<u16>;
    let picks = || prop::collection::vec(pick(), 0..4);
    prop_oneof![
        (any::<bool>(), prop::option::of(0u8..10), picks(), picks()).prop_map(
            |(group, index, members, senders)| Op::AddBus {
                group,
                index,
                members,
                senders,
            }
        ),
        (picks(), prop::option::of(pick())).prop_map(|(t, b)| Op::SetOutput(t, b)),
        (pick(), pick()).prop_map(|(t, b)| Op::AddSend(t, b)),
        (pick(), 0u8..4, -400i32..100, pick()).prop_map(|(s, w, v, b)| Op::SetSend(s, w, v, b)),
        pick().prop_map(Op::RemoveSend),
        (pick(), prop::option::of(pick()), any::<bool>())
            .prop_map(|(d, t, pre)| Op::SetSidechain(d, t, pre)),
        picks().prop_map(Op::DuplicateTracks),
        pick().prop_map(Op::RemoveTrack),
        (pick(), pick(), 0u8..10).prop_map(|(a, b, to)| Op::MoveTracks(a, b, to)),
        (0u8..4, prop::option::of(0u8..10), any::<bool>()).prop_map(|(instrument, index, arm)| {
            Op::AddTrack {
                instrument,
                index,
                arm,
            }
        }),
        (pick(), any::<bool>(), 0u8..6).prop_map(|(track, master, index)| Op::InsertDevice {
            track,
            master,
            index,
            instrument: false,
        }),
        (pick(), 0u8..16, -200i32..400).prop_map(|(t, w, v)| Op::TrackProp(t, w, v)),
    ]
}

/// Audio track and clip edits; most of them go through the overlap-cut rule.
fn audio_op() -> impl Strategy<Value = Op> {
    let pick = any::<u16>;
    prop_oneof![
        (3000u32..26_000).prop_map(Op::Tempo),
        prop::option::of(0u8..10).prop_map(Op::AddAudioTrack),
        (
            pick(),
            -500i64..30_000,
            -10i64..30_000,
            any::<u8>(),
            0u64..500_000
        )
            .prop_map(|(track, start, length, file, offset)| Op::AddAudioClip {
                track,
                start,
                length,
                file,
                offset,
            }),
        (pick(), 0u8..7, -500i32..30_000).prop_map(|(c, w, v)| Op::AudioProp(c, w, v)),
        (pick(), any::<bool>()).prop_map(|(c, on)| Op::Warp(c, on)),
        (pick(), -20_000i64..8000).prop_map(|(c, d)| Op::TrimStart(c, d)),
        (pick(), any::<u8>(), 0u64..500_000).prop_map(|(c, f, o)| Op::AddAudioTake(c, f, o)),
        (pick(), 0u8..4).prop_map(|(c, t)| Op::SelectAudioTake(c, t)),
        (pick(), 0u8..4, any::<bool>()).prop_map(|(c, t, n)| Op::RenameAudioTake(c, t, n)),
        (pick(), 0u8..4).prop_map(|(c, t)| Op::RemoveAudioTake(c, t)),
        (pick(), any::<u8>()).prop_map(|(c, f)| Op::RelinkAudio(c, f)),
        (pick(), -100i64..20_000, any::<u8>()).prop_map(|(t, s, f)| Op::Flatten(t, s, f)),
        // The clip edits that cut audio clips below them.
        (pick(), pick(), -8000i64..8000, -3i32..3)
            .prop_map(|(a, b, d, t)| Op::MoveClips(a, b, d, t)),
        (pick(), pick(), -8000i64..8000, -3i32..3)
            .prop_map(|(a, b, d, t)| Op::CopyClips(a, b, d, t)),
        pick().prop_map(Op::Duplicate),
        (pick(), -10i64..20_000).prop_map(|(c, l)| Op::Length(c, l)),
        (pick(), -100i64..8000).prop_map(|(c, offset)| Op::Split(c, offset)),
    ]
}

fn points_strategy() -> impl Strategy<Value = Vec<RawPoint>> {
    prop::collection::vec((-500i64..8000, -20i16..120, 0u8..4), 0..6)
}

/// A value in hundredths, mostly around 0 … 1, sometimes NaN (`i16::MIN`).
fn unit() -> impl Strategy<Value = i16> {
    prop_oneof![12 => -50i16..150, 1 => Just(i16::MIN)]
}

/// Automation lanes (track and master) and clip envelopes.
fn automation_op() -> impl Strategy<Value = Op> {
    let pick = any::<u16>;
    let owner = move || (prop::bool::weighted(0.2), pick());
    prop_oneof![
        (owner(), pick()).prop_map(|(o, t)| Op::AddLane(o, t)),
        (owner(), pick(), 0u8..4, 0i32..400).prop_map(|(o, l, w, v)| Op::LaneEdit(o, l, w, v)),
        (owner(), pick(), pick()).prop_map(|(o, l, t)| Op::RetargetLane(o, l, t)),
        (owner(), pick(), points_strategy()).prop_map(|(o, l, p)| Op::LanePoints(o, l, p)),
        (owner(), 0u8..4).prop_map(|(o, m)| Op::AllModes(o, m)),
        (owner(), any::<bool>()).prop_map(|(o, s)| Op::Shown(o, s)),
        (pick(), pick()).prop_map(|(a, b)| Op::PasteDeviceLanes(a, b)),
        (pick(), pick(), 0u8..3, points_strategy())
            .prop_map(|(c, t, w, p)| Op::ClipEnvelope(c, t, w, p)),
    ]
}

/// Track macro slots and their mappings (slot 8 does not exist).
fn macro_op() -> impl Strategy<Value = Op> {
    let pick = any::<u16>;
    let slot = || 0u8..=MACRO_COUNT as u8;
    prop_oneof![
        (pick(), slot(), unit()).prop_map(|(t, s, v)| Op::MacroValue(t, s, v)),
        (pick(), slot(), any::<bool>()).prop_map(|(t, s, n)| Op::RenameMacro(t, s, n)),
        (
            pick(),
            slot(),
            pick(),
            (unit(), unit()),
            any::<bool>(),
            unit()
        )
            .prop_map(
                |(track, slot, target, (min, max), invert, bend)| Op::AddMapping {
                    track,
                    slot,
                    target,
                    min,
                    max,
                    invert,
                    bend,
                }
            ),
        (pick(), slot(), pick(), 0u8..5, unit(), unit())
            .prop_map(|(t, s, m, w, a, b)| Op::MappingEdit(t, s, m, w, a, b)),
    ]
}

fn notes_strategy() -> impl Strategy<Value = Vec<(i64, i64, u8, u8)>> {
    prop::collection::vec((-100i64..8000, -10i64..4000, 0u8..=255, 0u8..=255), 0..6)
}

fn op() -> impl Strategy<Value = Op> {
    let pick = any::<u16>;
    prop_oneof![
        (0u8..7, -100i32..300).prop_map(|(w, v)| Op::Project(w, v)),
        (0u8..4, -100i32..100).prop_map(|(w, v)| Op::Master(w, v)),
        (0u8..4, prop::option::of(0u8..8), any::<bool>()).prop_map(|(instrument, index, arm)| {
            Op::AddTrack {
                instrument,
                index,
                arm,
            }
        }),
        pick().prop_map(Op::RemoveTrack),
        (pick(), pick(), 0u8..8).prop_map(|(a, b, to)| Op::MoveTracks(a, b, to)),
        (pick(), 0u8..16, -200i32..400).prop_map(|(t, w, v)| Op::TrackProp(t, w, v)),
        (pick(), any::<bool>()).prop_map(|(t, arm)| Op::Exclusive(t, arm)),
        (
            pick(),
            -500i64..20_000,
            -10i64..8000,
            any::<bool>(),
            notes_strategy()
        )
            .prop_map(|(track, start, length, step, notes)| Op::AddClip {
                track,
                start,
                length,
                step,
                notes,
            }),
        pick().prop_map(Op::RemoveClip),
        (pick(), pick(), -8000i64..8000, -3i32..3)
            .prop_map(|(a, b, d, t)| Op::MoveClips(a, b, d, t)),
        (pick(), pick(), -8000i64..8000, -3i32..3)
            .prop_map(|(a, b, d, t)| Op::CopyClips(a, b, d, t)),
        pick().prop_map(Op::Duplicate),
        (pick(), -10i64..20_000).prop_map(|(c, l)| Op::Length(c, l)),
        (pick(), prop::option::of(-10i64..8000), -10i64..20_000)
            .prop_map(|(c, l, len)| Op::Loop(c, l, len)),
        (pick(), -100i64..8000).prop_map(|(c, offset)| Op::Split(c, offset)),
        (pick(), any::<bool>()).prop_map(|(c, m)| Op::Mute(c, m)),
        (pick(), 0u8..4, -200i32..20_000).prop_map(|(c, w, v)| Op::ClipProp(c, w, v)),
        (pick(), notes_strategy()).prop_map(|(c, n)| Op::AddNotes(c, n)),
        (pick(), pick()).prop_map(|(c, n)| Op::RemoveNote(c, n)),
        (pick(), pick(), -4000i64..4000, -40i32..40)
            .prop_map(|(c, n, d, p)| Op::MoveNotes(c, n, d, p)),
        (pick(), pick(), -4000i64..4000, -40i32..40)
            .prop_map(|(c, n, d, p)| Op::CopyNotes(c, n, d, p)),
        (pick(), pick(), -2000i64..2000).prop_map(|(c, n, d)| Op::Resize(c, n, d)),
        (pick(), pick(), any::<bool>(), -300i16..300)
            .prop_map(|(c, n, set, v)| Op::Velocity(c, n, set, v)),
        (pick(), prop::option::of(pick()), 0u8..6).prop_map(|(c, n, g)| Op::Quantize(c, n, g)),
        (pick(), 0u8..10, 0u8..34, 0u8..4, any::<u8>())
            .prop_map(|(c, r, s, w, v)| Op::Step(c, r, s, w, v)),
        (pick(), 0u8..3, any::<u8>()).prop_map(|(c, w, v)| Op::Pattern(c, w, v)),
        (pick(), 0u8..10, 0u8..4, any::<u8>()).prop_map(|(c, r, w, v)| Op::Row(c, r, w, v)),
        (pick(), 0u8..12).prop_map(|(c, n)| Op::Rows(c, n)),
        pick().prop_map(Op::ToMidi),
        (pick(), any::<bool>(), 0u8..6, any::<bool>()).prop_map(
            |(track, master, index, instrument)| Op::InsertDevice {
                track,
                master,
                index,
                instrument,
            }
        ),
        pick().prop_map(Op::ReplaceInstrument),
        pick().prop_map(Op::RemoveDevice),
        (pick(), 0u8..6).prop_map(|(d, to)| Op::MoveDevice(d, to)),
        (pick(), any::<bool>()).prop_map(|(d, b)| Op::Bypass(d, b)),
        (pick(), prop::collection::vec(any::<u8>(), 0..16)).prop_map(|(d, s)| Op::State(d, s)),
        pick().prop_map(Op::AddTake),
        (pick(), 0u8..4).prop_map(|(c, t)| Op::SelectTake(c, t)),
        routing_op(),
        audio_op(),
        automation_op(),
        macro_op(),
    ]
}

// ------------------------------------------------------------------------------------------------
// Resolving and applying
// ------------------------------------------------------------------------------------------------

/// The `pick`-th of `items`, or `missing` when there are none.
fn choose<T: Copy>(items: &[T], pick: u16, missing: T) -> T {
    if items.is_empty() {
        missing
    } else {
        items[usize::from(pick) % items.len()]
    }
}

fn tracks(p: &Project) -> Vec<TrackId> {
    p.tracks.iter().map(|t| t.id).collect()
}

fn clips(p: &Project, kind: Option<ClipKind>) -> Vec<ClipId> {
    p.tracks
        .iter()
        .flat_map(|t| t.clips.iter())
        .filter(|c| kind.is_none_or(|k| c.kind() == k))
        .map(|c| c.id)
        .collect()
}

fn notes_of(p: &Project, clip: ClipId) -> Vec<NoteId> {
    match p.find_clip(clip).map(|(_, c)| &c.content) {
        Some(ClipContent::Midi(m)) => m.active().notes.iter().map(|n| n.id).collect(),
        _ => Vec::new(),
    }
}

fn devices(p: &Project) -> Vec<DeviceId> {
    p.tracks
        .iter()
        .flat_map(|t| t.channel.devices.iter())
        .chain(p.master.devices.iter())
        .map(|d| d.id)
        .collect()
}

fn buses(p: &Project) -> Vec<TrackId> {
    p.tracks
        .iter()
        .filter(|t| t.is_bus())
        .map(|t| t.id)
        .collect()
}

fn sends(p: &Project) -> Vec<SendId> {
    p.tracks
        .iter()
        .flat_map(|t| t.sends.iter().map(|s| s.id))
        .collect()
}

const NO_TRACK: TrackId = TrackId(u64::MAX);
const NO_SEND: SendId = SendId(u64::MAX);
const NO_CLIP: ClipId = ClipId(u64::MAX);
const NO_NOTE: NoteId = NoteId(u64::MAX);
const NO_DEVICE: DeviceId = DeviceId(u64::MAX);
const NO_LANE: LaneId = LaneId(u64::MAX);

/// Parameters the targets of a device are made of (the model does not know a plugin's list).
const PARAMS: [&str; 3] = ["cutoff", "feedback", "mix"];

/// The automation targets of a channel: volume, pan, the parameters of its devices, and on a track
/// its sends and macros. Last a target no channel has (a ninth macro), for the error paths.
fn targets(p: &Project, owner: AutomationOwner) -> Vec<AutomationTarget> {
    let mut out = vec![AutomationTarget::Volume, AutomationTarget::Pan];
    let (devices, track) = match owner {
        AutomationOwner::Master => (p.master.devices.as_slice(), None),
        AutomationOwner::Track(id) => match p.track(id) {
            Some(t) => (t.channel.devices.as_slice(), Some(t)),
            None => (&[][..], None),
        },
    };
    for d in devices {
        for param in PARAMS {
            out.push(AutomationTarget::Param {
                device: d.id,
                param: ParamId::new(param),
            });
        }
    }
    if let Some(t) = track {
        out.extend(
            t.sends
                .iter()
                .map(|s| AutomationTarget::Send { send: s.id }),
        );
        out.extend((0..MACRO_COUNT as u8).map(|index| AutomationTarget::Macro { index }));
    }
    out.push(AutomationTarget::Macro {
        index: MACRO_COUNT as u8,
    });
    out
}

/// The `pick`-th of `items` (a clone), or `missing` when there are none.
fn choose_target(
    items: &[AutomationTarget],
    pick: u16,
    missing: AutomationTarget,
) -> AutomationTarget {
    if items.is_empty() {
        missing
    } else {
        items[usize::from(pick) % items.len()].clone()
    }
}

fn lane_ids(p: &Project, owner: AutomationOwner) -> Vec<LaneId> {
    auto::lanes(p, owner).map_or_else(
        |_| Vec::new(),
        |a| a.lanes.iter().map(|lane| lane.id).collect(),
    )
}

/// Three files: 10 s stereo at 48 kHz, 8 s mono at 44.1 kHz, 1 s stereo at 96 kHz.
fn audio_file(n: u8) -> AudioFile {
    let (name, frames, sample_rate, channels) = match n % 3 {
        0 => ("loop.wav", 480_000, 48_000, 2),
        1 => ("take.wav", 352_800, 44_100, 1),
        _ => ("hit.wav", 96_000, 96_000, 2),
    };
    AudioFile {
        abs: PathBuf::from("/t").join(name),
        rel: PathBuf::from(name),
        frames,
        sample_rate,
        channels,
    }
}

/// Hundredths to a value; `i16::MIN` is NaN.
fn unit_value(v: i16) -> f32 {
    if v == i16::MIN {
        f32::NAN
    } else {
        f32::from(v) / 100.0
    }
}

fn points(raw: &[RawPoint]) -> Points {
    Points::new(
        raw.iter()
            .map(|&(tick, value, shape)| Point {
                tick: Tick(tick),
                value: f32::from(value) / 100.0,
                shape: match shape {
                    0 => Shape::Linear,
                    1 => Shape::Hold,
                    _ => Shape::Curve {
                        tension: f32::from(value) / 60.0 - 1.0,
                    },
                },
            })
            .collect(),
    )
}

const MODES: [AutomationMode; 4] = [
    AutomationMode::Off,
    AutomationMode::Read,
    AutomationMode::Touch,
    AutomationMode::Latch,
];

fn plugin(n: u8) -> PluginRef {
    let (format, id, name) = match n % 4 {
        0 => (PluginFormat::Clap, "Hexa", "Hexa"),
        1 => (PluginFormat::Clap, "klopfer", "klopfer"),
        2 => (PluginFormat::Clap, "test.synth", "Synth"),
        _ => (
            PluginFormat::Vst3,
            "0123456789ABCDEF0123456789ABCDEF",
            "Effekt",
        ),
    };
    PluginRef {
        format,
        id: id.to_owned(),
        name: name.to_owned(),
        vendor: "Test".to_owned(),
        version: "1".to_owned(),
        module: Box::default(),
    }
}

fn new_notes(notes: &[(i64, i64, u8, u8)]) -> Vec<NewNote> {
    notes
        .iter()
        .map(|&(start, length, pitch, velocity)| NewNote {
            start: Tick(start),
            length: Tick(length),
            pitch,
            velocity,
        })
        .collect()
}

const GRIDS: [i64; 6] = [3840, 960, 480, 240, 160, 120];

/// The edit `op` stands for, resolved against `p`.
fn run(p: &Project, op: &Op) -> Result<Project, EditError> {
    let track = |pick| choose(&tracks(p), pick, NO_TRACK);
    let clip = |pick| choose(&clips(p, None), pick, NO_CLIP);
    let midi = |pick| choose(&clips(p, Some(ClipKind::Midi)), pick, NO_CLIP);
    let step = |pick| choose(&clips(p, Some(ClipKind::Step)), pick, NO_CLIP);
    let device = |pick| choose(&devices(p), pick, NO_DEVICE);
    let note = |clip, pick| choose(&notes_of(p, clip), pick, NO_NOTE);
    match op.clone() {
        Op::Project(which, v) => {
            let prop = match which {
                0 => ProjectProp::Name(format!("Projekt {v}")),
                1 => ProjectProp::Tempo(Tempo::new(f64::from(v))),
                2 => ProjectProp::Meter(Meter {
                    num: v.rem_euclid(40) as u8,
                    den: 1 << v.rem_euclid(6),
                }),
                3 => ProjectProp::LoopRange(TickRange::new(Tick(i64::from(v) * 100), Tick(9000))),
                4 => ProjectProp::LoopOn(v % 2 == 0),
                5 => ProjectProp::Metronome(v % 2 == 0),
                _ => ProjectProp::CountInBars(v.rem_euclid(10) as u8),
            };
            edits::set_project_prop(p, prop)
        }
        Op::Master(which, v) => edits::set_master_prop(p, channel_prop(which, v)),
        Op::AddTrack {
            instrument,
            index,
            arm,
        } => {
            let spec = NewTrack {
                name: None,
                hue: None,
                instrument: (instrument < 3).then(|| plugin(instrument)),
                index: index.map(usize::from),
                arm_exclusive: arm,
            };
            edits::add_track(p, spec).map(|(p, _)| p)
        }
        Op::RemoveTrack(t) => edits::remove_tracks(p, &[track(t)]),
        Op::MoveTracks(a, b, to) => edits::move_tracks(p, &[track(a), track(b)], usize::from(to)),
        Op::TrackProp(t, which, v) => {
            let prop = match which {
                0 => TrackProp::Name(format!("Spur {v}")),
                1 => TrackProp::Hue(Hue(v.rem_euclid(360) as u16)),
                2 => TrackProp::Hue(Hue::ALL[v.rem_euclid(14) as usize]),
                3 => TrackProp::Arm(v % 2 == 0),
                4 => TrackProp::Monitor(v % 2 == 0),
                5 => TrackProp::Height(v.clamp(0, 400) as u16),
                6 => TrackProp::MidiChannel(crate::MidiChannelSel::Channel(v.rem_euclid(20) as u8)),
                7 => TrackProp::Input(crate::MidiInputSel::Device(format!("Port {v}"))),
                8 => TrackProp::Folded(v % 2 == 0),
                13 => TrackProp::AudioInput(match v.rem_euclid(3) {
                    0 => AudioInput::None,
                    1 => AudioInput::Hardware(HardwareInput {
                        first: v.rem_euclid(4) as u16,
                        stereo: v % 2 == 0,
                    }),
                    _ => AudioInput::Bus(choose(&buses(p), v as u16, NO_TRACK)),
                }),
                14 => TrackProp::MonitorMode(
                    [MonitorMode::Off, MonitorMode::Auto, MonitorMode::On]
                        [v.rem_euclid(3) as usize],
                ),
                15 => TrackProp::InputGain(v as i16 * 2),
                w => TrackProp::Channel(channel_prop(w - 9, v)),
            };
            edits::set_track_prop(p, &[track(t)], prop)
        }
        Op::Exclusive(t, arm) => {
            let flag = if arm {
                ExclusiveFlag::Arm
            } else {
                ExclusiveFlag::Solo
            };
            edits::set_exclusive(p, track(t), flag)
        }
        Op::AddClip {
            track: t,
            start,
            length,
            step,
            notes,
        } => {
            let content = if step {
                NewClipContent::Step { rows: Vec::new() }
            } else {
                NewClipContent::Midi {
                    notes: new_notes(&notes),
                    take_name: String::new(),
                }
            };
            let spec = NewClip {
                start: Tick(start),
                length: Tick(length),
                name: "Clip".to_owned(),
                content,
            };
            edits::add_clip(p, track(t), spec).map(|(p, _)| p)
        }
        Op::RemoveClip(c) => edits::remove_clips(p, &[clip(c)]),
        Op::MoveClips(a, b, d, t) => edits::move_clips(p, &[clip(a), clip(b)], Tick(d), t),
        Op::CopyClips(a, b, d, t) => {
            edits::copy_clips(p, &[clip(a), clip(b)], Tick(d), t).map(|(p, _)| p)
        }
        Op::Duplicate(c) => edits::duplicate_clips(p, &[clip(c)]).map(|(p, _)| p),
        Op::Length(c, l) => edits::set_clip_length(p, clip(c), Tick(l)),
        Op::Loop(c, l, len) => edits::set_clip_loop(p, clip(c), l.map(Tick), Tick(len)),
        Op::Split(c, offset) => {
            // Relative to the clip start, so most splits hit the clip.
            let c = clip(c);
            let start = p.find_clip(c).map_or(Tick::ZERO, |(_, c)| c.start);
            edits::split_clips(p, &[c], start + Tick(offset)).map(|(p, _)| p)
        }
        Op::Mute(c, m) => edits::set_clips_muted(p, &[clip(c)], m),
        Op::ClipProp(c, which, v) => {
            let prop = match which {
                0 => ClipProp::Name(format!("Clip {v}")),
                1 => ClipProp::Start(Tick(i64::from(v))),
                2 => ClipProp::Transpose(v.clamp(-128, 127) as i8),
                _ => ClipProp::VelocityPct(v.clamp(-128, 127) as i8),
            };
            edits::set_clip_prop(p, clip(c), prop)
        }
        Op::AddNotes(c, notes) => edits::add_notes(p, midi(c), &new_notes(&notes)).map(|(p, _)| p),
        Op::RemoveNote(c, n) => {
            let c = midi(c);
            edits::remove_notes(p, c, &[note(c, n)])
        }
        Op::MoveNotes(c, n, d, pitch) => {
            let c = midi(c);
            edits::move_notes(p, c, &[note(c, n), note(c, n / 2)], Tick(d), pitch)
        }
        Op::CopyNotes(c, n, d, pitch) => {
            let c = midi(c);
            edits::copy_notes(p, c, &[note(c, n)], Tick(d), pitch).map(|(p, _)| p)
        }
        Op::Resize(c, n, d) => {
            let c = midi(c);
            edits::resize_notes(p, c, &[note(c, n)], Tick(d))
        }
        Op::Velocity(c, n, set, v) => {
            let c = midi(c);
            let change = if set {
                VelocityChange::Set(v.clamp(0, 255) as u8)
            } else {
                VelocityChange::Offset(v)
            };
            edits::set_notes_velocity(p, c, &[note(c, n)], change)
        }
        Op::Quantize(c, n, g) => {
            let c = midi(c);
            let selection = n.map(|n| vec![note(c, n)]);
            edits::quantize_notes(p, c, selection.as_deref(), Tick(GRIDS[usize::from(g)]))
        }
        Op::Step(c, row, s, which, v) => {
            let prop = match which {
                0 => StepProp::On(v.is_multiple_of(2)),
                1 => StepProp::Velocity(v),
                2 => StepProp::Probability(v),
                _ => StepProp::Ratchet(v % 6),
            };
            edits::set_step(p, step(c), usize::from(row), usize::from(s), prop)
        }
        Op::Pattern(c, which, v) => {
            let prop = match which {
                0 => StepClipProp::LengthSteps(v % 40),
                1 => StepClipProp::Resolution(
                    [
                        StepResolution::Eighth,
                        StepResolution::Sixteenth,
                        StepResolution::ThirtySecond,
                        StepResolution::EighthTriplet,
                        StepResolution::SixteenthTriplet,
                    ][usize::from(v % 5)],
                ),
                _ => StepClipProp::Swing(f32::from(v) / 200.0),
            };
            edits::set_step_clip_prop(p, step(c), prop)
        }
        Op::Row(c, row, which, v) => {
            let prop = match which {
                0 => StepRowProp::Name(format!("Pad {v}")),
                1 => StepRowProp::Note(v),
                2 => StepRowProp::Mute(v.is_multiple_of(2)),
                _ => StepRowProp::Solo(v.is_multiple_of(2)),
            };
            edits::set_step_row(p, step(c), usize::from(row), prop)
        }
        Op::Rows(c, count) => {
            let rows: Vec<StepRowSpec> = (0..count)
                .map(|i| StepRowSpec {
                    name: format!("Pad {}", i + 1),
                    note: 36 + i,
                })
                .collect();
            edits::set_step_rows(p, step(c), &rows)
        }
        Op::ToMidi(c) => edits::step_clip_to_midi(p, step(c)),
        Op::InsertDevice {
            track: t,
            master,
            index,
            instrument,
        } => {
            let channel = if master {
                ChannelRef::Master
            } else {
                ChannelRef::Track(track(t))
            };
            let spec = NewDevice {
                role: if instrument {
                    DeviceRole::Instrument
                } else {
                    DeviceRole::Effect
                },
                plugin: plugin(index),
                state: None,
                sidechain: None,
                preset: None,
            };
            edits::insert_device(p, channel, usize::from(index), spec).map(|(p, _)| p)
        }
        Op::ReplaceInstrument(t) => {
            edits::replace_instrument(p, track(t), plugin(t as u8)).map(|(p, _)| p)
        }
        Op::RemoveDevice(d) => edits::remove_device(p, device(d)),
        Op::MoveDevice(d, to) => edits::move_device(p, device(d), usize::from(to)),
        Op::Bypass(d, b) => edits::set_device_bypass(p, device(d), b),
        Op::State(d, bytes) => {
            let state = (!bytes.is_empty()).then(|| Arc::from(bytes));
            edits::set_device_state(p, device(d), state)
        }
        Op::AddTake(c) => edits::add_take(p, midi(c), format!("Take {c}")).map(|(p, _)| p),
        Op::SelectTake(c, t) => edits::select_take(p, midi(c), usize::from(t)),
        Op::AddBus {
            group,
            index,
            members,
            senders,
        } => {
            let spec = NewBus {
                group,
                index: index.map(usize::from),
                members: members.into_iter().map(track).collect(),
                senders: senders.into_iter().map(track).collect(),
                ..NewBus::default()
            };
            edits::add_bus(p, spec).map(|(p, _)| p)
        }
        Op::SetOutput(tracks, target) => {
            let output = match target {
                None => TrackOutput::Master,
                Some(b) => TrackOutput::Bus(choose(&buses(p), b, NO_TRACK)),
            };
            let tracks: Vec<TrackId> = tracks.into_iter().map(track).collect();
            edits::set_output(p, &tracks, output)
        }
        Op::AddSend(t, b) => {
            edits::add_send(p, track(t), choose(&buses(p), b, NO_TRACK)).map(|(p, _)| p)
        }
        Op::SetSend(s, which, v, b) => {
            let prop = match which {
                0 => SendProp::LevelDb(v as f32 / 4.0),
                1 => SendProp::Tap(if v % 2 == 0 { Tap::Pre } else { Tap::Post }),
                2 => SendProp::Enabled(v % 2 == 0),
                _ => SendProp::Target(choose(&buses(p), b, NO_TRACK)),
            };
            edits::set_send(p, choose(&sends(p), s, NO_SEND), prop)
        }
        Op::RemoveSend(s) => edits::remove_send(p, choose(&sends(p), s, NO_SEND)),
        Op::SetSidechain(d, source, pre) => {
            let sidechain = source.map(|t| Sidechain {
                source: track(t),
                tap: if pre { Tap::Pre } else { Tap::Post },
            });
            edits::set_sidechain(p, device(d), sidechain)
        }
        Op::DuplicateTracks(tracks) => {
            let tracks: Vec<TrackId> = tracks.into_iter().map(track).collect();
            edits::duplicate_tracks(p, &tracks).map(|(p, _)| p)
        }
        Op::Tempo(hundredths) => edits::set_project_prop(
            p,
            ProjectProp::Tempo(Tempo::new(f64::from(hundredths) / 100.0)),
        ),
        op => run_audio(p, &op)
            .or_else(|| run_automation(p, &op))
            .unwrap_or_else(|| run_macro(p, &op)),
    }
}

fn run_audio(p: &Project, op: &Op) -> Option<Result<Project, EditError>> {
    let track = |pick| choose(&tracks(p), pick, NO_TRACK);
    let clip = |pick| choose(&clips(p, None), pick, NO_CLIP);
    let audio = |pick| choose(&clips(p, Some(ClipKind::Audio)), pick, NO_CLIP);
    Some(match *op {
        Op::AddAudioTrack(index) => {
            let spec = NewAudioTrack {
                index: index.map(usize::from),
                ..NewAudioTrack::default()
            };
            edits::add_audio_track(p, spec).map(|(p, _)| p)
        }
        Op::AddAudioClip {
            track: t,
            start,
            length,
            file,
            offset,
        } => {
            let spec = NewClip {
                start: Tick(start),
                length: Tick(length),
                name: "Audio".to_owned(),
                content: NewClipContent::Audio {
                    file: audio_file(file),
                    offset,
                },
            };
            edits::add_clip(p, track(t), spec).map(|(p, _)| p)
        }
        Op::AudioProp(c, which, v) => {
            let prop = match which {
                0 => AudioClipProp::GainDb(v as f32 / 100.0),
                1 => AudioClipProp::SourceOffset(v.max(0) as u64 * 16),
                2 => AudioClipProp::FadeIn(Tick(i64::from(v))),
                3 => AudioClipProp::FadeOut(Tick(i64::from(v))),
                4 => AudioClipProp::TimeMode(if v % 2 == 0 {
                    ClipTimeMode::Fixed
                } else {
                    ClipTimeMode::RePitch
                }),
                5 => AudioClipProp::OriginalTempo(Tempo::new(f64::from(v) / 100.0)),
                _ => AudioClipProp::GainDb(f32::NAN),
            };
            edits::set_audio_clip_prop(p, audio(c), prop)
        }
        Op::Warp(c, on) => edits::set_audio_clip_warp(p, clip(c), on),
        Op::TrimStart(c, delta) => {
            let c = audio(c);
            let start = p.find_clip(c).map_or(Tick::ZERO, |(_, c)| c.start);
            edits::trim_audio_clip_start(p, c, start + Tick(delta))
        }
        Op::AddAudioTake(c, file, offset) => {
            let take = AudioTake {
                name: format!("Take {file}"),
                file: audio_file(file),
                offset,
            };
            edits::add_audio_take(p, audio(c), take).map(|(p, _)| p)
        }
        Op::SelectAudioTake(c, t) => edits::select_audio_take(p, audio(c), usize::from(t)),
        Op::RenameAudioTake(c, t, named) => {
            let name = if named {
                format!("Take {t}")
            } else {
                " ".into()
            };
            edits::rename_audio_take(p, audio(c), usize::from(t), name)
        }
        Op::RemoveAudioTake(c, t) => edits::remove_audio_take(p, audio(c), usize::from(t)),
        Op::RelinkAudio(c, file) => edits::set_audio_clip_file(p, audio(c), audio_file(file)),
        Op::Flatten(t, start, file) => {
            edits::flatten_midi_track(p, track(t), Tick(start), audio_file(file)).map(|(p, _)| p)
        }
        _ => return None,
    })
}

fn owner_of(p: &Project, (master, pick): Owner) -> AutomationOwner {
    if master {
        AutomationOwner::Master
    } else {
        AutomationOwner::Track(choose(&tracks(p), pick, NO_TRACK))
    }
}

fn run_automation(p: &Project, op: &Op) -> Option<Result<Project, EditError>> {
    let lane = |owner, pick| choose(&lane_ids(p, owner), pick, NO_LANE);
    let target = |owner, pick| choose_target(&targets(p, owner), pick, AutomationTarget::Volume);
    let device = |pick| choose(&devices(p), pick, NO_DEVICE);
    Some(match op {
        Op::AddLane(o, t) => {
            let owner = owner_of(p, *o);
            auto::add_lane(p, owner, target(owner, *t), format!("Lane {t}")).map(|(p, _)| p)
        }
        Op::LaneEdit(o, l, which, v) => {
            let owner = owner_of(p, *o);
            let lane = lane(owner, *l);
            match which {
                0 => auto::remove_lane(p, owner, lane),
                1 => auto::clear_lane(p, owner, lane),
                2 => auto::set_lane_mode(p, owner, lane, MODES[v.rem_euclid(4) as usize]),
                _ => auto::set_lane_height(p, owner, lane, *v as u16),
            }
        }
        Op::RetargetLane(o, l, t) => {
            let owner = owner_of(p, *o);
            let label = format!("Lane {t}");
            auto::retarget_lane(p, owner, lane(owner, *l), target(owner, *t), label)
        }
        Op::LanePoints(o, l, raw) => {
            let owner = owner_of(p, *o);
            auto::set_lane_points(p, owner, lane(owner, *l), points(raw))
        }
        Op::AllModes(o, m) => auto::set_all_modes(p, owner_of(p, *o), MODES[usize::from(*m % 4)]),
        Op::Shown(o, shown) => auto::set_shown(p, owner_of(p, *o), *shown),
        Op::PasteDeviceLanes(from, to) => {
            let source = auto::device_lanes(p, device(*from));
            auto::paste_device_lanes(p, device(*to), &source)
        }
        Op::ClipEnvelope(c, t, which, raw) => {
            let c = choose(&clips(p, None), *c, NO_CLIP);
            // The clip's own envelopes first, then everything its track could automate.
            let mut candidates = Vec::new();
            if let Some((track, clip)) = p.find_clip(c) {
                candidates.extend(clip.automation.iter().map(|e| e.target.clone()));
                candidates.extend(targets(p, AutomationOwner::Track(track.id)));
            }
            let target = choose_target(&candidates, *t, AutomationTarget::Pan);
            match which {
                0 => auto::add_clip_automation(p, c, target, format!("Envelope {t}")),
                1 => auto::remove_clip_automation(p, c, &target),
                _ => auto::set_clip_points(p, c, &target, points(raw)),
            }
        }
        _ => return None,
    })
}

fn run_macro(p: &Project, op: &Op) -> Result<Project, EditError> {
    let track = |pick| choose(&tracks(p), pick, NO_TRACK);
    // The slot's own mappings first, then everything the track could map.
    let mapping_target = |id: TrackId, slot: u8, pick: u16| {
        let mut candidates: Vec<AutomationTarget> = p
            .track(id)
            .and_then(|t| t.macros.0.get(usize::from(slot)))
            .map(|s| s.mappings.iter().map(|m| m.target.clone()).collect())
            .unwrap_or_default();
        candidates.extend(targets(p, AutomationOwner::Track(id)));
        choose_target(&candidates, pick, AutomationTarget::Volume)
    };
    match *op {
        Op::MacroValue(t, slot, v) => {
            macro_edits::set_macro_value(p, track(t), slot, unit_value(v))
        }
        Op::RenameMacro(t, slot, named) => {
            let name = if named {
                format!("Makro {slot}")
            } else {
                String::new()
            };
            macro_edits::rename_macro(p, track(t), slot, name)
        }
        Op::AddMapping {
            track: t,
            slot,
            target,
            min,
            max,
            invert,
            bend,
        } => {
            let id = track(t);
            let mapping = Mapping {
                target: mapping_target(id, slot, target),
                label: format!("Mapping {target}"),
                min: unit_value(min),
                max: unit_value(max),
                invert,
                bend: unit_value(bend) * 2.0 - 1.0,
            };
            macro_edits::add_mapping(p, id, slot, mapping)
        }
        Op::MappingEdit(t, slot, m, which, a, b) => {
            let id = track(t);
            let target = mapping_target(id, slot, m);
            match which {
                0 => macro_edits::remove_mapping(p, id, slot, &target),
                1 => macro_edits::clear_macro(p, id, slot),
                2 => macro_edits::set_mapping_range(
                    p,
                    id,
                    slot,
                    &target,
                    unit_value(a),
                    unit_value(b),
                ),
                3 => macro_edits::set_mapping_invert(p, id, slot, &target, a > 50),
                _ => macro_edits::set_mapping_bend(p, id, slot, &target, unit_value(a) * 2.0 - 1.0),
            }
        }
        _ => unreachable!("every other edit has its own arm: {op:?}"),
    }
}

fn channel_prop(which: u8, v: i32) -> ChannelProp {
    match which {
        0 => ChannelProp::VolumeDb(v as f32 / 4.0),
        1 => ChannelProp::Pan(v as f32 / 60.0),
        2 => ChannelProp::Mute(v % 2 == 0),
        _ => ChannelProp::Solo(v % 2 == 0),
    }
}

/// Applies `op` as one undo step and checks the outcome: on success the invariants hold and a
/// changed project is one step (an equal one is no step, #220; returns `false`), on error the
/// document is unchanged.
fn apply(doc: &mut Document, op: &Op) -> Result<bool, TestCaseError> {
    let before = Arc::clone(doc.project());
    let revision = doc.revision();
    let label = doc.undo_label().map(str::to_owned);
    match doc.apply("Test", |p| run(p, op)) {
        Ok(()) if **doc.project() == *before => {
            prop_assert!(Arc::ptr_eq(doc.project(), &before));
            prop_assert_eq!(doc.revision(), revision);
            prop_assert_eq!(doc.undo_label().map(str::to_owned), label);
            Ok(false)
        }
        Ok(()) => {
            check_invariants(doc.project());
            prop_assert!(!Arc::ptr_eq(doc.project(), &before));
            prop_assert_eq!(doc.undo_label(), Some("Test"));
            Ok(true)
        }
        Err(_) => {
            prop_assert!(Arc::ptr_eq(doc.project(), &before));
            prop_assert_eq!(doc.revision(), revision);
            Ok(false)
        }
    }
}

/// Undoes everything and compares with `history` (oldest first), then redoes everything.
fn check_history(doc: &mut Document, history: &[Arc<Project>]) -> Result<(), TestCaseError> {
    for expected in history.iter().rev().skip(1) {
        prop_assert!(doc.undo());
        prop_assert_eq!(&**doc.project(), &**expected);
    }
    prop_assert!(!doc.undo());
    for expected in history.iter().skip(1) {
        prop_assert!(doc.redo());
        prop_assert_eq!(&**doc.project(), &**expected);
    }
    prop_assert!(!doc.redo());
    Ok(())
}

/// A session: applies `ops` to `initial` one by one and checks each step ([`apply`], with
/// `after_each`), then undo all and redo all, and the save → load round trip of the result.
fn session(
    initial: Project,
    ops: &[Op],
    mut after_each: impl FnMut(&Project) -> Result<(), TestCaseError>,
) -> Result<(), TestCaseError> {
    let mut doc = Document::new(initial.clone());
    let mut history = vec![Arc::clone(doc.project())];
    for op in ops {
        if apply(&mut doc, op)? {
            history.push(Arc::clone(doc.project()));
        }
        after_each(doc.project())?;
    }
    let last = Arc::clone(doc.project());
    check_history(&mut doc, &history)?;
    prop_assert_eq!(&*history[0], &initial);
    prop_assert!(Arc::ptr_eq(doc.project(), &last));
    let loaded = from_json(&to_json(&last).unwrap()).unwrap();
    prop_assert_eq!(&loaded, &*last);
    Ok(())
}

/// A project with everything the newer edits work on (#232): the automation fixture (lanes,
/// envelopes, an effect bus, a macro lane) plus two audio tracks in a group, one recording from
/// the effect bus; Fixed, Re-Pitch and warped clips, one with a second take at another rate; lanes
/// on an audio track and on a master effect; macro mappings on a MIDI and an audio track.
pub(crate) fn mixed_project() -> Project {
    let p = automation_project();
    let lead = p.tracks[2].id;
    let hexa = p.tracks[2].channel.instrument().unwrap().1.id;
    let bus = p.tracks.iter().find(|t| t.is_bus()).unwrap().id;
    let audio_track = |p: &Project, name: &str| {
        let spec = NewAudioTrack {
            name: Some(name.into()),
            ..NewAudioTrack::default()
        };
        edits::add_audio_track(p, spec).unwrap()
    };
    let (p, loops) = audio_track(&p, "Loops");
    let (p, vox) = audio_track(&p, "Vox");
    let (p, _) = edits::add_bus(&p, NewBus::group(vec![loops, vox])).unwrap();
    let p = edits::set_track_prop(&p, &[vox], TrackProp::AudioInput(AudioInput::Bus(bus))).unwrap();
    let clip = |p: &Project, track, start, length, file, offset| {
        let spec = NewClip {
            start: Tick(start),
            length: Tick(length),
            name: "Audio".into(),
            content: NewClipContent::Audio {
                file: audio_file(file),
                offset,
            },
        };
        edits::add_clip(p, track, spec).unwrap()
    };
    let (p, _) = clip(&p, loops, 0, 7680, 0, 0);
    let (p, warped) = clip(&p, loops, 9600, 7680, 0, 4800);
    let take = AudioTake {
        name: "Take 2".into(),
        file: audio_file(1),
        offset: 441,
    };
    let (p, _) = edits::add_audio_take(&p, warped, take).unwrap();
    let p =
        edits::set_audio_clip_prop(&p, warped, AudioClipProp::OriginalTempo(Tempo::new(123.45)))
            .unwrap();
    let p = edits::set_audio_clip_warp(&p, warped, true).unwrap();
    let (p, repitch) = clip(&p, vox, 3840, 15_360, 0, 1000);
    let mut p = p;
    for prop in [
        AudioClipProp::TimeMode(ClipTimeMode::RePitch),
        AudioClipProp::FadeIn(Tick(480)),
        AudioClipProp::GainDb(-3.0),
    ] {
        p = edits::set_audio_clip_prop(&p, repitch, prop).unwrap();
    }
    let (p, _) = clip(&p, vox, 20_000, 3840, 2, 0);
    // A master effect, and lanes on it and on the audio track.
    let spec = NewDevice {
        role: DeviceRole::Effect,
        plugin: plugin(3),
        state: None,
        sidechain: None,
        preset: None,
    };
    let (p, limiter) = edits::insert_device(&p, ChannelRef::Master, 0, spec).unwrap();
    let mut p = p;
    for (owner, target) in [
        (
            AutomationOwner::Master,
            AutomationTarget::Param {
                device: limiter,
                param: ParamId::new("mix"),
            },
        ),
        (AutomationOwner::Track(loops), AutomationTarget::Volume),
        (
            AutomationOwner::Track(loops),
            AutomationTarget::Macro { index: 0 },
        ),
    ] {
        let (next, lane) = auto::add_lane(&p, owner, target, "Lane".into()).unwrap();
        p = auto::set_lane_points(&next, owner, lane, points(&[(0, 20, 0), (3840, 80, 2)]))
            .unwrap();
    }
    // Macro mappings: a parameter and a send of the lead track, the volume of the audio track.
    let mapping = |target| Mapping {
        target,
        label: "Mapping".into(),
        min: 0.2,
        max: 0.8,
        invert: false,
        bend: 0.3,
    };
    let send = p.track(lead).unwrap().sends[0].id;
    for (track, slot, target) in [
        (
            lead,
            1,
            AutomationTarget::Param {
                device: hexa,
                param: ParamId::new("cutoff"),
            },
        ),
        (lead, 1, AutomationTarget::Send { send }),
        (loops, 0, AutomationTarget::Volume),
    ] {
        p = macro_edits::add_mapping(&p, track, slot, mapping(target)).unwrap();
    }
    p = macro_edits::set_macro_value(&p, lead, 1, 0.4).unwrap();
    check_invariants(&p);
    p
}

/// The start of a session: the demo, an empty project or [`mixed_project`].
fn initial(which: u8) -> Project {
    match which % 3 {
        0 => demo_project(),
        1 => empty_project(),
        _ => mixed_project(),
    }
}

/// An entry of a session: a single edit, a gesture of edits, or an untracked transport change.
#[derive(Debug, Clone)]
enum Entry {
    Single(Op),
    Gesture { ops: Vec<Op>, cancel: bool },
    Untracked(u8, u8),
}

fn entry() -> impl Strategy<Value = Entry> {
    prop_oneof![
        3 => op().prop_map(Entry::Single),
        2 => (prop::collection::vec(op(), 0..5), any::<bool>())
            .prop_map(|(ops, cancel)| Entry::Gesture { ops, cancel }),
        1 => (0u8..3, any::<u8>()).prop_map(|(w, v)| Entry::Untracked(w, v)),
    ]
}

fn untracked(which: u8, v: u8) -> impl Fn(&Project) -> Result<Project, EditError> {
    move |p| {
        let prop = match which {
            0 => ProjectProp::LoopOn(v.is_multiple_of(2)),
            1 => ProjectProp::Metronome(v.is_multiple_of(2)),
            _ => ProjectProp::CountInBars(v % 6),
        };
        edits::set_project_prop(p, prop)
    }
}

// ------------------------------------------------------------------------------------------------
// Raw routing graphs
// ------------------------------------------------------------------------------------------------

/// A raw graph: per node `(is bus, group view, output pick (None = master), send picks,
/// sidechain pick on its one effect, muted, soloed)`. Picks select a bus (outputs, sends) or any
/// node (sidechains) modulo the count, so cycles and self-references happen; in DAG mode
/// (`raw_project`'s `forward`) every pick only reaches later nodes, so the graph is acyclic.
type RawNode = (bool, bool, Option<u8>, Vec<u8>, Option<u8>, bool, bool);

fn raw_graph() -> impl Strategy<Value = (Vec<RawNode>, Option<u8>, bool)> {
    let node = (
        any::<bool>(),
        any::<bool>(),
        prop::option::of(any::<u8>()),
        prop::collection::vec(any::<u8>(), 0..3),
        prop::option::of(any::<u8>()),
        prop::bool::weighted(0.15),
        prop::bool::weighted(0.15),
    );
    (
        prop::collection::vec(node, 1..9),
        prop::option::of(any::<u8>()),
        any::<bool>(),
    )
}

/// Builds a project from a raw graph, bypassing the edits (so it may break the invariants). Every
/// node gets one effect (id `100 + i`); `master_sidechain` puts a limiter with a sidechain on the
/// master. `forward`: outputs and sends only go to later buses and sidechains only come from
/// earlier nodes (a DAG). Group members are put behind their groups.
fn raw_project(nodes: &[RawNode], master_sidechain: Option<u8>, forward: bool) -> Project {
    let n = nodes.len();
    let ids: Vec<TrackId> = (0..n).map(|i| TrackId(1 + i as u64)).collect();
    let pick_bus = |from: usize, pick: u8| {
        let buses: Vec<usize> = (0..n)
            .filter(|&j| nodes[j].0 && (!forward || j > from))
            .collect();
        (!buses.is_empty()).then(|| ids[buses[usize::from(pick) % buses.len()]])
    };
    let device = |id: u64, holder: usize, source: Option<u8>| {
        let sources = if forward { holder } else { n };
        Arc::new(Device {
            id: DeviceId(id),
            role: DeviceRole::Effect,
            plugin: plugin(3),
            bypass: false,
            parameter_bases: Default::default(),
            asset_links: Default::default(),
            state: None,
            sidechain: source.filter(|_| sources > 0).map(|s| Sidechain {
                source: ids[usize::from(s) % sources],
                tap: Tap::Pre,
            }),
            preset: None,
        })
    };
    let mut p = Project::new("Graph");
    let mut next_send = 1000;
    for (i, (bus, folder, output, sends, sidechain, mute, solo)) in nodes.iter().enumerate() {
        let mut targets = Vec::new();
        for &s in sends {
            if let Some(b) = pick_bus(i, s)
                && !targets.contains(&b)
            {
                targets.push(b);
            }
        }
        p.tracks.push(Arc::new(Track {
            id: ids[i],
            name: format!("N{i}"),
            hue: Hue::RED,
            kind: if *bus {
                TrackKind::Bus
            } else {
                TrackKind::Midi
            },
            channel: Channel {
                mute: *mute,
                solo: *solo,
                devices: vec![device(100 + i as u64, i, *sidechain)],
                ..Channel::default()
            },
            arm: false,
            monitor: false,
            input: MidiInputSel::All,
            midi_channel: MidiChannelSel::Omni,
            audio: crate::AudioIo::default(),
            height: 56,
            clips: Vec::new(),
            output: output
                .and_then(|o| pick_bus(i, o))
                .map_or(TrackOutput::Master, TrackOutput::Bus),
            sends: targets
                .into_iter()
                .map(|target| {
                    next_send += 1;
                    TrackSend {
                        id: SendId(next_send),
                        target,
                        level_db: 0.0,
                        tap: Tap::Post,
                        enabled: true,
                    }
                })
                .collect(),
            folder: *bus && *folder,
            folded: false,
            automation: Default::default(),
            macros: Default::default(),
        }));
    }
    if let Some(s) = master_sidechain {
        Arc::make_mut(&mut p.master)
            .devices
            .push(device(99, n, Some(s)));
    }
    p.next_id = 2000;
    routing::normalize_groups(&mut p);
    p
}

/// Node index for the closure: tracks by display index, the master last.
fn node_index(p: &Project, node: ChannelRef) -> usize {
    match node {
        ChannelRef::Track(id) => p.track_index(id).unwrap(),
        ChannelRef::Master => p.tracks.len(),
    }
}

/// `closure[a][b]`: a path of one or more edges leads from `a` to `b` (Floyd–Warshall).
fn closure(p: &Project) -> Vec<Vec<bool>> {
    let n = p.tracks.len() + 1;
    let mut c = vec![vec![false; n]; n];
    for e in routing::edges(p) {
        c[node_index(p, e.from)][node_index(p, e.to)] = true;
    }
    for k in 0..n {
        let via = c[k].clone();
        for row in &mut c {
            if row[k] {
                for (cell, &reach) in row.iter_mut().zip(&via) {
                    *cell |= reach;
                }
            }
        }
    }
    c
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(cases(256)))]

    /// On random graphs (cycles included) the cycle check, the topological order and the lists of
    /// valid targets agree with the transitive closure.
    #[test]
    fn routing_queries_match_the_closure((nodes, master_sc, forward) in raw_graph()) {
        let p = raw_project(&nodes, master_sc, forward);
        let c = closure(&p);
        let n = p.tracks.len();
        let cyclic = (0..=n).any(|i| c[i][i]);
        prop_assert!(!(forward && cyclic), "forward graphs are acyclic");
        let check = routing::check(&p);
        prop_assert_eq!(check.is_ok(), !cyclic, "{:?}", check);
        if cyclic {
            prop_assert!(matches!(
                check,
                Err(routing::RoutingIssue::Cycle | routing::RoutingIssue::SelfReference(_))
            ));
            prop_assert!(routing::topo_order(&p).is_err());
            return Ok(());
        }
        // Topological order: every node once, every edge forwards, the master last.
        let order = routing::topo_order(&p).unwrap();
        prop_assert_eq!(order.len(), n + 1);
        prop_assert_eq!(order.last(), Some(&ChannelRef::Master));
        let pos = |node: ChannelRef| order.iter().position(|o| *o == node).unwrap();
        for e in routing::edges(&p) {
            prop_assert!(pos(e.from) < pos(e.to), "{:?}", e);
        }
        // Valid targets: exactly the buses that close no cycle.
        for (i, t) in p.tracks.iter().enumerate() {
            let acyclic: Vec<TrackId> = p
                .tracks
                .iter()
                .enumerate()
                .filter(|&(j, b)| b.is_bus() && j != i && !c[j][i])
                .map(|(_, b)| b.id)
                .collect();
            let outputs: Vec<TrackOutput> = std::iter::once(TrackOutput::Master)
                .chain(acyclic.iter().map(|&b| TrackOutput::Bus(b)))
                .collect();
            prop_assert_eq!(routing::output_targets(&p, t.id), outputs);
            let sendable: Vec<TrackId> = acyclic
                .iter()
                .copied()
                .filter(|b| t.send_to(*b).is_none())
                .collect();
            prop_assert_eq!(routing::send_targets(&p, t.id), sendable);
            // Each valid output really is acyclic after the edit.
            for output in routing::output_targets(&p, t.id) {
                let q = edits::set_output(&p, &[t.id], output).unwrap();
                prop_assert!(routing::check(&q).is_ok());
            }
            let device = t.channel.devices[0].id;
            let sources: Vec<TrackId> = p
                .tracks
                .iter()
                .enumerate()
                .filter(|&(j, _)| j != i && !c[i][j])
                .map(|(_, s)| s.id)
                .collect();
            prop_assert_eq!(routing::sidechain_sources(&p, device), sources);
        }
        if master_sc.is_some() {
            let all: Vec<TrackId> = p.tracks.iter().map(|t| t.id).collect();
            prop_assert_eq!(routing::sidechain_sources(&p, DeviceId(99)), all);
        }
        // Gates: mute closes, and without solo nothing else does.
        let gates = routing::gates(&p);
        let any_solo = p.any_solo();
        for t in &p.tracks {
            let g = gates.output(t.id);
            prop_assert_eq!(g.muted, t.channel.mute);
            if !any_solo {
                prop_assert!(!g.solo_muted);
            }
            if t.channel.solo {
                prop_assert!(!g.solo_muted, "a soloed node is never solo-muted");
            }
        }
    }

    /// Random routing edits (and the track edits that touch routing) through the document: every
    /// step keeps all invariants (acyclic, no dangling reference, groups in blocks), undo and redo
    /// restore every state, and the result survives save and load.
    #[test]
    fn routing_edits_keep_the_graph_valid(
        fixture in 0u8..3,
        ops in prop::collection::vec(
            prop_oneof![3 => routing_op(), 1 => op()],
            1..40,
        ),
    ) {
        session(initial(fixture), &ops, |p| {
            prop_assert!(routing::topo_order(p).is_ok());
            for e in routing::edges(p) {
                if let ChannelRef::Track(id) = e.from {
                    prop_assert!(p.track(id).is_some(), "dangling source {:?}", e);
                }
                if let ChannelRef::Track(id) = e.to {
                    prop_assert!(p.track(id).is_some(), "dangling target {:?}", e);
                }
            }
            Ok(())
        })?;
    }

    /// Random edit sequences: undo all = initial project, redo all = final project.
    #[test]
    fn undo_all_and_redo_all(fixture in 0u8..3, ops in prop::collection::vec(op(), 1..40)) {
        session(initial(fixture), &ops, |_| Ok(()))?;
    }

    /// Audio clip edits (the overlap cut, tempo changes, takes, Warp, flattening), automation lanes
    /// and envelopes and track macros, mixed with the other edits (#232): every step keeps the
    /// invariants (no overlapping audio clips, lanes and mappings only for targets on their
    /// channel, …), errors change nothing, undo and redo restore every state, and the result
    /// survives save and load.
    #[test]
    fn audio_automation_and_macro_edits_keep_the_invariants(
        fixture in 0u8..3,
        ops in prop::collection::vec(
            prop_oneof![2 => audio_op(), 2 => automation_op(), 2 => macro_op(), 1 => op()],
            1..40,
        ),
    ) {
        session(initial(fixture), &ops, |_| Ok(()))?;
    }

    /// Gestures push one step (or none when cancelled or empty); untracked changes reach every
    /// snapshot and survive undo and redo.
    #[test]
    fn gestures_and_untracked_edits(
        fixture in 0u8..3,
        entries in prop::collection::vec(entry(), 1..20),
    ) {
        let mut doc = Document::new(initial(fixture));
        let mut history = vec![Arc::clone(doc.project())];
        for entry in &entries {
            match entry {
                Entry::Single(op) => {
                    if apply(&mut doc, op)? {
                        history.push(Arc::clone(doc.project()));
                    }
                }
                Entry::Gesture { ops, cancel } => {
                    let before = Arc::clone(doc.project());
                    doc.begin_gesture("Ziehen");
                    for op in ops {
                        // During a gesture, `apply` replaces the root without pushing.
                        let _ = doc.apply("ignored", |p| run(p, op));
                        check_invariants(doc.project());
                    }
                    if *cancel {
                        doc.cancel_gesture();
                        prop_assert!(Arc::ptr_eq(doc.project(), &before));
                    } else {
                        let changed = **doc.project() != *before;
                        doc.end_gesture();
                        if changed {
                            prop_assert_eq!(doc.undo_label(), Some("Ziehen"));
                            history.push(Arc::clone(doc.project()));
                        }
                    }
                }
                Entry::Untracked(which, v) => {
                    let edit = untracked(*which, *v);
                    doc.apply_untracked(&edit).unwrap();
                    for state in &mut history {
                        *state = Arc::new(edit(state).unwrap());
                    }
                    prop_assert_eq!(&**doc.project(), &**history.last().unwrap());
                }
            }
        }
        check_history(&mut doc, &history)?;
    }

    /// Total-delta drags: each update starts from the gesture start, so the result equals one
    /// edit with the last delta, and ids allocated by copies are the same on every update.
    #[test]
    fn drags_apply_the_total_delta(
        deltas in prop::collection::vec((-8000i64..8000, -3i32..3), 1..8),
        copy in any::<bool>(),
    ) {
        let start = demo_project();
        let lead_a = start.tracks[2].clips[0].id;
        let mut doc = Document::new(start.clone());
        doc.begin_gesture("Clip verschieben");
        let mut copies = Vec::new();
        for &(delta, tracks) in &deltas {
            if copy {
                let ids = doc
                    .apply_in_gesture_with(|p| edits::copy_clips(p, &[lead_a], Tick(delta), tracks))
                    .unwrap();
                copies.push(ids);
            } else {
                doc.apply_in_gesture(|p| edits::move_clips(p, &[lead_a], Tick(delta), tracks))
                    .unwrap();
            }
        }
        doc.end_gesture();
        let (delta, tracks) = *deltas.last().unwrap();
        let expected = if copy {
            edits::copy_clips(&start, &[lead_a], Tick(delta), tracks).unwrap().0
        } else {
            edits::move_clips(&start, &[lead_a], Tick(delta), tracks).unwrap()
        };
        prop_assert_eq!(&**doc.project(), &expected);
        prop_assert!(copies.windows(2).all(|w| w[0] == w[1]));
        // A drag can end back at its starting position, so it may leave no undo step.
        prop_assert_eq!(doc.undo(), expected != start);
        prop_assert_eq!(&**doc.project(), &start);
        prop_assert!(!doc.undo());
    }
}

// ------------------------------------------------------------------------------------------------
// Loading damaged files (#209)
// ------------------------------------------------------------------------------------------------

/// A saved project of the fixtures: the demo (steps, MIDI, devices), the automation project (lanes,
/// envelopes, a bus, macros), an audio project or [`mixed_project`], as the JSON value of its file.
fn saved_project(which: u8) -> serde_json::Value {
    use crate::edits::add_audio_track;
    let project = match which % 4 {
        0 => demo_project(),
        1 => automation_project(),
        3 => mixed_project(),
        _ => {
            let (p, track) =
                add_audio_track(&Project::new("Audio"), NewAudioTrack::default()).unwrap();
            let file = AudioFile {
                abs: "/t/take.wav".into(),
                rel: "take.wav".into(),
                frames: 480_000,
                sample_rate: 48_000,
                channels: 2,
            };
            edits::add_clip(
                &p,
                track,
                NewClip {
                    name: "take".into(),
                    start: Tick(3840),
                    length: Tick(7680),
                    content: NewClipContent::Audio { file, offset: 1000 },
                },
            )
            .unwrap()
            .0
        }
    };
    serde_json::from_str(&to_json(&project).unwrap()).unwrap()
}

/// Every JSON pointer below the root of `value`, containers and leaves.
fn pointers(value: &serde_json::Value, at: &mut String, out: &mut Vec<String>) {
    use serde_json::Value;
    let keep = at.len();
    match value {
        Value::Array(items) => {
            for (i, item) in items.iter().enumerate() {
                at.push_str(&format!("/{i}"));
                out.push(at.clone());
                pointers(item, at, out);
                at.truncate(keep);
            }
        }
        Value::Object(map) => {
            for (key, item) in map {
                at.push_str(&format!("/{key}"));
                out.push(at.clone());
                pointers(item, at, out);
                at.truncate(keep);
            }
        }
        _ => {}
    }
}

/// One random damage to a file: the value at some place becomes an extreme or a wrong type, goes
/// away, is repeated (ids too) or replaced by another value of the file.
#[derive(Debug, Clone)]
struct Damage {
    at: u32,
    kind: u8,
    pick: u8,
    from: u32,
}

fn damage() -> impl Strategy<Value = Damage> {
    (any::<u32>(), 0u8..12, any::<u8>(), any::<u32>()).prop_map(|(at, kind, pick, from)| Damage {
        at,
        kind,
        pick,
        from,
    })
}

const BAD_INTS: [i64; 16] = [
    0,
    1,
    -1,
    127,
    128,
    200,
    255,
    256,
    65_535,
    1 << 26,
    (1 << 26) + 1,
    1_000_000_000_000_000,
    9_000_000_000_000_000_000,
    i64::MAX,
    i64::MIN,
    -9_000_000_000_000_000_000,
];
const BAD_FLOATS: [f64; 8] = [0.0, -0.0, 0.5, -0.5, 1.5, 1e30, -1e30, 1e-30];

fn apply_damage(root: &mut serde_json::Value, pointers: &[String], d: &Damage) {
    use serde_json::Value;
    let Some(at) = pointers.get(d.at as usize % pointers.len().max(1)) else {
        return;
    };
    let (parent, key) = at.rsplit_once('/').expect("a pointer below the root");
    let source = pointers
        .get(d.from as usize % pointers.len())
        .and_then(|p| root.pointer(p))
        .cloned();
    let Some(target) = root.pointer_mut(at) else {
        return;
    };
    match d.kind {
        // A number becomes an extreme of its own kind, other leaves flip or change type.
        0..=7 => {
            let new = match &*target {
                Value::Number(n) if n.is_f64() => {
                    serde_json::Number::from_f64(BAD_FLOATS[usize::from(d.pick) % 8])
                        .map_or(Value::Null, Value::Number)
                }
                Value::Number(_) => BAD_INTS[usize::from(d.pick) % 16].into(),
                Value::Bool(b) => Value::Bool(!*b),
                Value::String(_) => {
                    Value::String(["", "x", "master"][usize::from(d.pick) % 3].into())
                }
                other => other.clone(),
            };
            *target = new;
        }
        8 => *target = Value::Null,
        9 | 10 => {
            let copy = target.clone();
            let Some(parent) = root.pointer_mut(parent) else {
                return;
            };
            match parent {
                Value::Array(items) => {
                    let index: usize = key.parse().unwrap_or(0);
                    if d.kind == 9 {
                        items.remove(index);
                    } else {
                        items.insert(index, copy);
                    }
                }
                Value::Object(map) if d.kind == 9 => {
                    map.remove(key);
                }
                _ => {}
            }
        }
        _ => {
            if let Some(source) = source {
                *target = source;
            }
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(cases(512)))]

    /// Random damage to a saved project never makes `from_json` panic (or run out of memory), and
    /// every project it accepts passes `validate`, saves, and loads again unchanged and unrepaired.
    #[test]
    fn damaged_files_never_panic_and_load_valid(
        which in any::<u8>(),
        damages in prop::collection::vec(damage(), 1..6),
    ) {
        let mut value = saved_project(which);
        let mut places = Vec::new();
        pointers(&value["project"], &mut String::new(), &mut places);
        let places: Vec<String> = places.into_iter().map(|p| format!("/project{p}")).collect();
        for d in &damages {
            apply_damage(&mut value, &places, d);
        }
        if let Ok(loaded) = crate::persist::load(&value.to_string()) {
            prop_assert!(loaded.project.validate().is_ok(), "{:?}", loaded.project.validate());
            let again = crate::persist::load(&to_json(&loaded.project).unwrap()).unwrap();
            prop_assert_eq!(&again.project, &loaded.project);
            prop_assert!(again.repairs.is_empty(), "{}", again.repairs);
        }
    }
}
