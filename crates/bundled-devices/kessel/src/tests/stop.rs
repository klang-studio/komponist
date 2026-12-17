//! Stops: all notes off, MIDI CC 120 and 123, global and targeted chokes.

use super::*;

/// All notes off, a global choke and MIDI CC 120 and 123 stop every part and the kit's
/// overheads and room (F10): every key at full force in either model, 50 ms, then the stop.
/// Within 10 ms the output fades out without a click and is exactly silent after that, and the
/// engine sleeps. The same through the in-process processor's events.
#[test]
fn all_sound_off_silences_every_part() {
    use komponist_device_core::{DeviceNote, Dsp, dispatch_note};
    let fade = (0.010 * RATE) as usize;
    type StopFn = fn(&mut dyn Dsp);
    let stops: [(&str, StopFn); 5] = [
        ("all notes off", |d| d.all_notes_off()),
        ("global choke", |d| d.choke_note(None, None, None)),
        ("CC 120", |d| {
            dispatch_note(d, DeviceNote::Midi([0xB0, 120, 0]))
        }),
        ("CC 123", |d| {
            dispatch_note(d, DeviceNote::Midi([0xB3, 123, 0]))
        }),
        ("note event", |d| dispatch_note(d, DeviceNote::AllNotesOff)),
    ];
    for model in [0.0, 1.0] {
        for (name, stop) in stops {
            let mut d = dsp_with(&every_model(model));
            for key in EVERY_KEY {
                d.note_on(key, 127);
            }
            let before = run(d.as_mut(), 2400);
            assert_no_alloc::assert_no_alloc(|| stop(d.as_mut()));
            let after = run(d.as_mut(), 9600);
            let case = format!("model {model}, {name}");
            let peak = before.iter().fold(0.0f32, |a, v| a.max(v.abs()));
            assert!(peak > 1e-3, "{case}: nothing sounded");
            let left = after[fade..].iter().fold(0.0f32, |a, v| a.max(v.abs()));
            assert_eq!(left, 0.0, "{case}: still sounding after the stop's fade");
            assert!(
                largest_step(&after[..fade]) <= 1.1 * largest_step(&before[1200..]) + peak / 100.0,
                "{case}: the stop clicks"
            );
        }
    }

    // The in-process processor: MIDI CC 120 and 123 and its all-notes-off event.
    use komponist_device_core::testing::render_processor;
    use komponist_processor::{EventKind, Processor};
    let on = |key| EventKind::NoteOn {
        key,
        velocity: 127,
        channel: 0,
        note_id: komponist_processor::NOTE_ID_NONE,
    };
    for stop in [
        EventKind::Midi([0xB0, 120, 0]),
        EventKind::Midi([0xB0, 123, 0]),
        EventKind::AllNotesOff,
    ] {
        let mut events: Vec<(u32, EventKind)> = EVERY_KEY.iter().map(|k| (0, on(*k))).collect();
        events.push((2400, stop));
        let values: Vec<f64> = SPEC.params().iter().map(|p| p.default).collect();
        let mut p = InternalProcessor::from_dsp(&SPEC, &values, dsp());
        p.activate(RATE, 512).unwrap();
        let out = mono(&render_processor(&mut p, RATE, 12_000, 512, &events));
        let left = out[2400 + fade..]
            .iter()
            .fold(0.0f32, |a, v| a.max(v.abs()));
        assert_eq!(left, 0.0, "{stop:?}: still sounding after the stop's fade");
    }
}

/// A choke of one key stops the part it plays and nothing else (F10): the part with the kick
/// (or, for the kick, the ride) in either model, 50 ms, then a choke of the part's key; with
/// room, overheads and resonance off, from the end of the fade on the render equals the other
/// part alone. A choke of the crash's key stays the hand on its edge: it damps the crash
/// without cutting it.
#[test]
fn targeted_choke_stops_the_addressed_part() {
    let fade = (0.010 * RATE) as usize;
    let dry = [
        ("kit_room", 0.0),
        ("kit_overheads", -24.0),
        ("kit_resonance", 0.0),
    ];
    for model in [0.0, 1.0] {
        let mut set = every_model(model);
        set.extend(dry);
        for key in [36u8, 38, 40, 37, 39, 48, 45, 43, 42, 46, 44, 51, 53] {
            let other = if key == 36 { 51 } else { 36 };
            let mut both = dsp_with(&set);
            both.note_on(key, 127);
            both.note_on(other, 127);
            let mut alone = dsp_with(&set);
            alone.note_on(other, 127);
            let a = run(both.as_mut(), 2400);
            let b = run(alone.as_mut(), 2400);
            let case = format!("model {model}, key {key}");
            assert!(a != b, "{case}: the part did not sound");
            both.choke_note(Some(key), None, None);
            let a = run(both.as_mut(), 9600);
            let b = run(alone.as_mut(), 9600);
            let diff = a[fade..]
                .iter()
                .zip(&b[fade..])
                .map(|(x, y)| (x - y).abs())
                .fold(0.0, f32::max);
            assert_eq!(diff, 0.0, "{case}: the choked part rings on");
            assert!(b[fade..].iter().any(|v| *v != 0.0), "{case}: other part");
        }
        // The crash: damped, not cut.
        let mut choked = dsp_with(&set);
        let mut free = dsp_with(&set);
        for d in [&mut choked, &mut free] {
            d.note_on(49, 127);
            run(d.as_mut(), 2400);
        }
        choked.choke_note(Some(49), None, None);
        let c = run(choked.as_mut(), 9600);
        let f = run(free.as_mut(), 9600);
        assert!(rms(&c[fade..2 * fade]) > 0.0, "model {model}: crash cut");
        assert!(
            rms(&c[4800..]) < 0.7 * rms(&f[4800..]),
            "model {model}: crash not damped"
        );
    }
}
