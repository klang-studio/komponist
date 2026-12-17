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

/// A panic right after a kick leaves no sympathetic resonance behind (F20): the acoustic kick
/// at full force, all notes off after 0 … 2400 frames, at resonance 30 % and 100 %, room and
/// overheads off. From the end of the stop's fade on, the output is exactly silent; a kick after
/// the panic sounds (with its resonance) as on a fresh kit, within a thousandth of its peak.
#[test]
fn an_early_panic_leaves_no_resonance() {
    let fade = (0.010 * RATE) as usize;
    for resonance in [0.3, 1.0] {
        let mut set = every_model(0.0);
        set.extend([
            ("kit_room", 0.0),
            ("kit_overheads", -24.0),
            ("kit_resonance", resonance),
        ]);
        for at in [0, 1, 16, 64, 128, 2400] {
            let mut e = engine_with(RATE, &set);
            e.strike(Art::Kick, 127);
            render(&mut e, at);
            e.stop_all();
            let y = mono(&render(&mut e, 9600));
            let left = y[fade..].iter().fold(0.0f32, |a, v| a.max(v.abs()));
            assert_eq!(
                left, 0.0,
                "resonance {resonance}, panic after {at}: rings on"
            );
        }
        // A kick after the panic resonates as on a fresh kit.
        let mut panicked = engine_with(RATE, &set);
        panicked.strike(Art::Kick, 127);
        render(&mut panicked, 16);
        panicked.stop_all();
        render(&mut panicked, 9600);
        // The fresh kit's room and overheads levels settle at their values first; its kick comes
        // at the same place on the control grid (`crate::grid`) as the panicked one's.
        let mut fresh = engine_with(RATE, &set);
        render(&mut fresh, 4800 + 16);
        let a = strike(&mut panicked, Art::Kick, 100, 9600);
        let b = strike(&mut fresh, Art::Kick, 100, 9600);
        let diff = a
            .iter()
            .zip(&b)
            .map(|(x, y)| (x - y).abs())
            .fold(0.0, f32::max);
        let peak = b.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        assert!(
            diff <= 1e-3 * peak,
            "resonance {resonance}: {diff} of {peak}"
        );
    }
}

/// A strike during a panic's fade takes none of the stopped parts' sound into the room or the
/// overheads it starts afresh (F21): the ride, 2400 frames, all notes off, 64 frames, a kick,
/// with room 0 and 100 %, overheads off and on. From the end of the ride's fade on, the render
/// equals the same kick after a panic without the ride.
#[test]
fn a_strike_during_a_panic_takes_no_old_sound_into_the_bus() {
    let fade = (0.010 * RATE) as usize;
    for room in [0.0, 1.0] {
        for overheads in [-24.0, 0.0] {
            let set = [
                ("kit_room", room),
                ("kit_overheads", overheads),
                ("kit_resonance", 0.0),
            ];
            let play = |ride: bool| {
                let mut e = engine_with(RATE, &set);
                if ride {
                    e.strike(Art::Bow, 127);
                }
                render(&mut e, 2400);
                e.stop_all();
                let mut y = mono(&render(&mut e, 64));
                y.extend(strike(&mut e, Art::Kick, 120, 9600));
                y
            };
            let (a, b) = (play(true), play(false));
            let diff = a[fade + 64..]
                .iter()
                .zip(&b[fade + 64..])
                .map(|(x, y)| (x - y).abs())
                .fold(0.0, f32::max);
            assert_eq!(diff, 0.0, "room {room}, overheads {overheads}: old sound");
        }
    }
}

/// A part whose sends a restarted bus switched off feeds the bus again once its stop has faded
/// (F28): the snare, a panic after 2400 frames, a closed hi-hat 64 frames later (the bus restarts
/// while the snare still fades) or 480 frames later (after the fade), then two seconds on a kick
/// that excites the snare sympathetically. From the kick on, both render the same: the snare's
/// resonance reaches the overheads either way.
#[test]
fn a_finished_stop_leaves_the_sends_on() {
    let set = [
        ("snare_model", 0.0),
        ("kit_room", 0.0),
        ("kit_overheads", 0.0),
        ("kit_resonance", 1.0),
    ];
    let play = |restart: usize| {
        let mut e = engine_with(RATE, &set);
        e.strike(Art::Snare, 120);
        render(&mut e, 2400);
        e.stop_all();
        render(&mut e, restart);
        e.strike(Art::Closed, 100);
        render(&mut e, 96_000 - restart);
        strike(&mut e, Art::Kick, 127, 24_000)
    };
    let (early, late) = (play(64), play(480));
    assert!(rms(&late) > 1e-3);
    let diff = early
        .iter()
        .zip(&late)
        .map(|(a, b)| (a - b).abs())
        .fold(0.0, f32::max);
    assert_eq!(diff, 0.0, "the early restart left the snare's sends off");
}
