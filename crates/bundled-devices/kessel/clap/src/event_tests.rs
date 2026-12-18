//! Kessel's notes through the real CLAP event path (F24): a CLAP instance of the bundle, its
//! `process` callback with CLAP note, choke and MIDI events, so the adapter's own event loop, its
//! split of the block at each event and its key table (`apply_note`) run as in a host.

use std::ffi::c_void;
use std::ptr;

use clap_sys::audio_buffer::clap_audio_buffer;
use clap_sys::events::{
    CLAP_CORE_EVENT_SPACE_ID, CLAP_EVENT_MIDI, CLAP_EVENT_NOTE_CHOKE, CLAP_EVENT_NOTE_OFF,
    CLAP_EVENT_NOTE_ON, CLAP_EVENT_PARAM_VALUE, clap_event_header, clap_event_midi,
    clap_event_note, clap_event_param_value, clap_input_events,
};
use clap_sys::ext::params::{CLAP_EXT_PARAMS, clap_plugin_params};
use clap_sys::process::{CLAP_PROCESS_ERROR, clap_process};
use komponist_device_core::{DeviceNote, dispatch_note};
use nice_plug::wrapper::clap::Wrapper;

use super::layout_contract::Instance;
use super::*;

const RATE: f32 = 48_000.0;
const BLOCK: usize = 512;
/// The stop's fade: 10 ms.
const FADE: usize = 480;
const RIDE: u8 = 51;

/// A CLAP event at frame `at` of the whole render. Ids, channels and keys of −1 are wildcards.
#[derive(Clone, Copy, Debug)]
enum Ev {
    On {
        at: usize,
        key: i16,
        id: i32,
        ch: i16,
    },
    Off {
        at: usize,
        key: i16,
        id: i32,
        ch: i16,
    },
    Choke {
        at: usize,
        key: i16,
        id: i32,
        ch: i16,
    },
    Cc {
        at: usize,
        ch: u8,
        cc: u8,
    },
}

impl Ev {
    fn at(self) -> usize {
        match self {
            Ev::On { at, .. } | Ev::Off { at, .. } | Ev::Choke { at, .. } | Ev::Cc { at, .. } => at,
        }
    }
}

/// One block's events, in CLAP's memory layout.
enum Raw {
    Note(clap_event_note),
    Midi(clap_event_midi),
    Param(clap_event_param_value),
}

impl Raw {
    fn header(&self) -> *const clap_event_header {
        match self {
            Raw::Note(e) => &e.header,
            Raw::Midi(e) => &e.header,
            Raw::Param(e) => &e.header,
        }
    }
}

fn header<T>(time: usize, type_: u16) -> clap_event_header {
    clap_event_header {
        size: size_of::<T>() as u32,
        time: time as u32,
        space_id: CLAP_CORE_EVENT_SPACE_ID,
        type_,
        flags: 0,
    }
}

fn raw(ev: Ev, time: usize) -> Raw {
    let note = |type_, key, id, ch| {
        Raw::Note(clap_event_note {
            header: header::<clap_event_note>(time, type_),
            note_id: id,
            port_index: 0,
            channel: ch,
            key,
            velocity: 1.0,
        })
    };
    match ev {
        Ev::On { key, id, ch, .. } => note(CLAP_EVENT_NOTE_ON, key, id, ch),
        Ev::Off { key, id, ch, .. } => note(CLAP_EVENT_NOTE_OFF, key, id, ch),
        Ev::Choke { key, id, ch, .. } => note(CLAP_EVENT_NOTE_CHOKE, key, id, ch),
        Ev::Cc { ch, cc, .. } => Raw::Midi(clap_event_midi {
            header: header::<clap_event_midi>(time, CLAP_EVENT_MIDI),
            port_index: 0,
            data: [0xb0 | ch, cc, 0],
        }),
    }
}

unsafe extern "C" fn count(list: *const clap_input_events) -> u32 {
    // SAFETY: `ctx` points to the live header list of the process call.
    let headers = unsafe { &*(*list).ctx.cast::<Vec<*const clap_event_header>>() };
    headers.len() as u32
}

unsafe extern "C" fn get(list: *const clap_input_events, index: u32) -> *const clap_event_header {
    // SAFETY: `ctx` points to the live header list of the process call; `index` is in range.
    let headers = unsafe { &*(*list).ctx.cast::<Vec<*const clap_event_header>>() };
    headers[index as usize]
}

/// Sets Kessel's parameters `values` (plain, by id) on the inactive instance.
fn flush(instance: &Instance, values: &[(&str, f64)]) {
    let plugin = instance.0;
    let spec = Kessel::SPEC;
    let mut events: Vec<Raw> = values
        .iter()
        .map(|&(id, plain)| {
            let info = &spec.params()[spec.wire(&ParamId::new(id)).unwrap() as usize];
            Raw::Param(clap_event_param_value {
                header: header::<clap_event_param_value>(0, CLAP_EVENT_PARAM_VALUE),
                // SAFETY: The plugin is a live instance of `KesselPlugin`.
                param_id: unsafe { Wrapper::<KesselPlugin>::custom_extension_param_id(plugin, id) }
                    .unwrap(),
                cookie: ptr::null_mut(),
                note_id: -1,
                port_index: -1,
                channel: -1,
                key: -1,
                // The CLAP wrapper's stepped values count steps from zero.
                value: info.to_normalized(plain) * f64::from(info.steps().max(1)),
            })
        })
        .collect();
    let mut headers: Vec<_> = events.iter_mut().map(|e| e.header()).collect();
    let list = clap_input_events {
        ctx: (&mut headers as *mut Vec<*const clap_event_header>).cast::<c_void>(),
        size: Some(count),
        get: Some(get),
    };
    // SAFETY: The plugin is initialized and inactive; the list and its events outlive the call.
    unsafe {
        let params = ((*plugin).get_extension.unwrap())(plugin, CLAP_EXT_PARAMS.as_ptr())
            .cast::<clap_plugin_params>();
        ((*params).flush.unwrap())(plugin, &list, ptr::null());
    }
}

/// `frames` (mono sum) of a fresh CLAP instance with `values`, playing `events` (sorted by frame)
/// in blocks of [`BLOCK`].
fn play(values: &[(&str, f64)], events: &[Ev], frames: usize) -> Vec<f32> {
    let instance = Instance::new::<KesselPlugin>();
    flush(&instance, values);
    let plugin = instance.0;
    let mut out = Vec::with_capacity(frames);
    // SAFETY: This test exclusively owns the initialized plugin and every event and audio buffer;
    // each block provides two distinct output channels and the events outlive the call.
    unsafe {
        assert!(((*plugin).activate.unwrap())(
            plugin,
            f64::from(RATE),
            1,
            BLOCK as u32
        ));
        assert!(((*plugin).start_processing.unwrap())(plugin));
        for (index, at) in (0..frames).step_by(BLOCK).enumerate() {
            let n = BLOCK.min(frames - at);
            let mut raws: Vec<Raw> = events
                .iter()
                .filter(|e| (at..at + n).contains(&e.at()))
                .map(|&e| raw(e, e.at() - at))
                .collect();
            let mut headers: Vec<_> = raws.iter_mut().map(|e| e.header()).collect();
            let list = clap_input_events {
                ctx: (&mut headers as *mut Vec<*const clap_event_header>).cast::<c_void>(),
                size: Some(count),
                get: Some(get),
            };
            let mut block = [vec![0.0f32; n], vec![0.0f32; n]];
            let mut channels = block.each_mut().map(|s| s.as_mut_ptr());
            let mut port = clap_audio_buffer {
                data32: channels.as_mut_ptr(),
                data64: ptr::null_mut(),
                channel_count: 2,
                latency: 0,
                constant_mask: 0,
            };
            let process = clap_process {
                steady_time: (index * BLOCK) as i64,
                frames_count: n as u32,
                transport: ptr::null(),
                audio_inputs: ptr::null(),
                audio_outputs: &mut port,
                audio_inputs_count: 0,
                audio_outputs_count: 1,
                in_events: &list,
                out_events: ptr::null(),
            };
            assert_ne!(
                ((*plugin).process.unwrap())(plugin, &process),
                CLAP_PROCESS_ERROR
            );
            out.extend(block[0].iter().zip(&block[1]).map(|(l, r)| l + r));
        }
        ((*plugin).stop_processing.unwrap())(plugin);
        ((*plugin).deactivate.unwrap())(plugin);
    }
    out
}

/// Room and overheads off: a targeted choke leaves those ringing.
const DRY: [(&str, f64); 2] = [("kit_room", 0.0), ("kit_overheads", -24.0)];

fn peak(y: &[f32]) -> f32 {
    y.iter().fold(0.0, |m, v| m.max(v.abs()))
}

/// The CLAP adapter exposes the third kick model and forwards its FM controls and note 36.
#[test]
fn fm_kick_model_and_modulation_reach_the_clap_audio_output() {
    let events = [Ev::On {
        at: 41,
        key: 36,
        id: 2,
        ch: 0,
    }];
    let fm = |index| {
        play(
            &[
                DRY[0],
                DRY[1],
                ("kick_model", 2.0),
                ("kick_fm_index", index),
            ],
            &events,
            4 * BLOCK,
        )
    };
    let unmodulated = fm(0.0);
    let modulated = fm(6.0);
    let analog = play(&[DRY[0], DRY[1], ("kick_model", 1.0)], &events, 4 * BLOCK);
    assert!(modulated[..41].iter().all(|v| *v == 0.0));
    assert!(modulated.iter().all(|v| v.is_finite()));
    assert!(peak(&modulated) > 0.03);
    assert!(peak(&modulated) < 1.0);
    let difference = |other: &[f32]| {
        modulated
            .iter()
            .zip(other)
            .map(|(a, b)| (a - b).abs())
            .fold(0.0_f32, f32::max)
    };
    assert!(difference(&unmodulated) > 0.02);
    assert!(difference(&analog) > 0.02);
}

/// Every FM channel of the Digital kit reaches the bundle through CLAP's parameter and note APIs.
#[test]
fn digital_factory_kit_sounds_through_clap() {
    let spec = Kessel::SPEC;
    let preset = spec
        .presets()
        .iter()
        .position(|p| p.name == "Digital")
        .unwrap();
    let values = spec.preset_values(preset).unwrap();
    let set: Vec<_> = spec
        .params()
        .iter()
        .zip(values)
        .map(|(p, value)| (p.id.as_str(), value))
        .collect();
    for (key, selector) in [
        (36, "kick_model"),
        (38, "snare_model"),
        (43, "toms_model"),
        (42, "hats_model"),
        (51, "ride_model"),
        (49, "crash_model"),
    ] {
        let events = [Ev::On {
            at: 41,
            key,
            id: 2,
            ch: 0,
        }];
        let digital = play(&set, &events, 4 * BLOCK);
        let mut analog = set.clone();
        analog.iter_mut().find(|(id, _)| *id == selector).unwrap().1 = 1.0;
        let analog = play(&analog, &events, 4 * BLOCK);
        assert!(digital[..41].iter().all(|v| *v == 0.0), "key {key}");
        assert!(digital.iter().all(|v| v.is_finite()), "key {key}");
        assert!(peak(&digital) > 0.015, "key {key} is silent");
        assert_ne!(digital, analog, "key {key} fell back to the analog model");
    }
}

/// A note-on with a voice id and a channel, inside a block, sounds from its frame on and exactly
/// as the device does when it gets the same note directly at that frame.
#[test]
fn a_note_with_a_voice_id_sounds_from_its_frame() {
    let at = 100;
    let y = play(
        &DRY,
        &[Ev::On {
            at,
            key: RIDE as i16,
            id: 7,
            ch: 9,
        }],
        4 * BLOCK,
    );
    assert!(y[..at].iter().all(|v| *v == 0.0), "sound before the note");
    let mut dsp = komponist_kessel::dsp();
    for (id, value) in DRY {
        dsp.set_param(
            Kessel::SPEC.wire(&ParamId::new(id)).unwrap() as usize,
            value,
        );
    }
    dsp.activate(RATE);
    let mut l = vec![0.0; 4 * BLOCK];
    let mut r = vec![0.0; 4 * BLOCK];
    dsp.process([&[], &[]], [&mut l[..at], &mut r[..at]]);
    dispatch_note(
        dsp.as_mut(),
        DeviceNote::On {
            key: RIDE,
            velocity: 127,
            note_id: Some(7),
            channel: Some(9),
        },
    );
    dsp.process([&[], &[]], [&mut l[at..BLOCK], &mut r[at..BLOCK]]);
    for (l, r) in l[BLOCK..]
        .chunks_mut(BLOCK)
        .zip(r[BLOCK..].chunks_mut(BLOCK))
    {
        dsp.process([&[], &[]], [l, r]);
    }
    let direct: Vec<f32> = l.iter().zip(&r).map(|(a, b)| a + b).collect();
    assert!(peak(&direct) > 0.1);
    let diff = y
        .iter()
        .zip(&direct)
        .map(|(a, b)| (a - b).abs())
        .fold(0.0, f32::max);
    assert!(diff <= 1e-6, "differs from the direct note by {diff}");
}

/// A note-off leaves a drum ringing; a choke of the same note after it, addressed by key and
/// voice id or by the voice id alone, stops the part within the fade.
#[test]
fn a_choke_after_a_note_off_stops_the_part() {
    let on = Ev::On {
        at: 0,
        key: RIDE as i16,
        id: 7,
        ch: 9,
    };
    let off = Ev::Off {
        at: 1000,
        key: RIDE as i16,
        id: 7,
        ch: 9,
    };
    let ringing = play(&DRY, &[on], 8 * BLOCK);
    let released = play(&DRY, &[on, off], 8 * BLOCK);
    assert_eq!(ringing, released, "a note-off changed the drum");
    let at = 3000;
    for (key, ch) in [(RIDE as i16, 9), (-1, 9), (-1, -1)] {
        let choke = Ev::Choke { at, key, id: 7, ch };
        let y = play(&DRY, &[on, off, choke], 8 * BLOCK);
        assert!(peak(&y[at - 100..at]) > 1e-3);
        assert_eq!(
            peak(&y[at + FADE..]),
            0.0,
            "choke key {key} channel {ch}: rings on"
        );
    }
}

/// A fully wildcard choke stops every part, the room and the overheads within the fade.
#[test]
fn a_wildcard_choke_stops_every_part() {
    let mut events: Vec<Ev> = [36, 38, 39, 48, 45, 43, 42, 46, 51, 53, 49]
        .into_iter()
        .enumerate()
        .map(|(i, key)| Ev::On {
            at: 0,
            key,
            id: i as i32,
            ch: 9,
        })
        .collect();
    let at = 2400;
    events.push(Ev::Choke {
        at,
        key: -1,
        id: -1,
        ch: -1,
    });
    let y = play(&[], &events, 20 * BLOCK);
    assert!(peak(&y[..at]) > 0.1);
    assert_eq!(peak(&y[at + FADE..]), 0.0, "rings on after the choke");
}

/// Repeated hits of one key with new voice ids: a choke of an earlier id leaves the latest hit
/// alone (the key table holds the latest), a choke of the latest stops it.
#[test]
fn a_choke_addresses_the_latest_hit_of_a_key() {
    let hits = [0, 700, 1400].map(|at| Ev::On {
        at,
        key: RIDE as i16,
        id: at as i32 + 1,
        ch: 9,
    });
    let alone = play(&DRY, &hits, 8 * BLOCK);
    let at = 3000;
    for old in [1, 701] {
        let mut events = hits.to_vec();
        events.push(Ev::Choke {
            at,
            key: RIDE as i16,
            id: old,
            ch: 9,
        });
        assert_eq!(play(&DRY, &events, 8 * BLOCK), alone, "choke of {old}");
    }
    let mut events = hits.to_vec();
    events.push(Ev::Choke {
        at,
        key: RIDE as i16,
        id: 1401,
        ch: 9,
    });
    let y = play(&DRY, &events, 8 * BLOCK);
    assert_eq!(peak(&y[at + FADE..]), 0.0, "the latest hit rings on");
}

/// MIDI CC 120 (all sound off) and 123 (all notes off), on any channel, stop every part, the room
/// and the overheads within the fade, and a note after them sounds as on a fresh instance.
#[test]
fn all_sound_off_and_all_notes_off_stop_everything() {
    let hits: Vec<Ev> = [36, 38, 42, 51, 49]
        .into_iter()
        .map(|key| Ev::On {
            at: 0,
            key,
            id: key as i32,
            ch: 9,
        })
        .collect();
    let at = 2400;
    let later = 6000;
    let kick = Ev::On {
        at: later,
        key: 36,
        id: 99,
        ch: 9,
    };
    let fresh = play(&[], &[kick], 24 * BLOCK);
    for (ch, cc) in [(9, 120), (0, 120), (9, 123), (3, 123)] {
        let mut events = hits.clone();
        events.push(Ev::Cc { at, ch, cc });
        let y = play(&[], &events, 24 * BLOCK);
        assert!(peak(&y[..at]) > 0.1);
        assert_eq!(peak(&y[at + FADE..]), 0.0, "CC {cc} on {ch}: rings on");
        events.push(kick);
        let y = play(&[], &events, 24 * BLOCK);
        let diff = y[later..]
            .iter()
            .zip(&fresh[later..])
            .map(|(a, b)| (a - b).abs())
            .fold(0.0, f32::max);
        assert!(
            diff <= 1e-3 * peak(&fresh),
            "CC {cc} on {ch}: the next note differs by {diff}"
        );
    }
}

/// An ignored note splits the host's block where it lies, which changes nothing (F30): a snare
/// with its wires full sounds the same with note 80 at frame 64, at frame 65 or without it.
#[test]
fn an_ignored_note_does_not_change_the_sound() {
    let values = [DRY[0], DRY[1], ("snare_wires", 1.0)];
    let snare = Ev::On {
        at: 0,
        key: 38,
        id: -1,
        ch: 0,
    };
    let ignored = |at| Ev::On {
        at,
        key: 80,
        id: -1,
        ch: 0,
    };
    let alone = play(&values, &[snare], 4 * BLOCK);
    assert!(peak(&alone) > 0.1);
    for at in [64, 65] {
        let y = play(&values, &[snare, ignored(at)], 4 * BLOCK);
        let first = y.iter().zip(&alone).position(|(a, b)| a != b);
        assert_eq!(first, None, "note 80 at {at} changes frame {first:?}");
    }
}
