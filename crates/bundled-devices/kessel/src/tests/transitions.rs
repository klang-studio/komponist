//! Changes over time: parameter and model changes after a strike, repeated strikes, sleep and
//! rate changes.

use super::*;

/// The kit's tuning moves every tuned part after its first hit, whether its own parameters
/// changed or not (F02): two engines play the same first hit, then one gets kit tuning +12, the
/// other kit tuning 0, and the second hit sounds an octave higher (its fundamental within
/// 50 cents), with and without a reset in between.
#[test]
fn the_kit_tuning_retunes_every_part_after_its_first_hit() {
    use crate::engine::{kick_spec, snare_spec};
    let defaults = Engine::new(RATE);
    let kick = defaults.values(crate::params::Obj::Kick as usize);
    let snare = defaults.values(crate::params::Obj::Snare as usize);
    // Part, model parameter, model, the fundamental at kit tuning 0.
    let mut parts = vec![
        (Art::Kick, "kick_model", 0.0, kick_spec(&kick, 0.0).f0),
        (Art::Kick, "kick_model", 1.0, 49.0),
        (Art::Snare, "snare_model", 0.0, snare_spec(&snare, 0.0).f0),
        (Art::Snare, "snare_model", 1.0, 185.0),
    ];
    for i in 0..3 {
        parts.push((Art::Tom(i), "toms_model", 0.0, crate::toms::NOMINAL[i]));
        parts.push((Art::Tom(i), "toms_model", 1.0, [196.0, 147.0, 98.0][i]));
    }
    let tune = SPEC.wire(&ParamId::new("kit_tune")).unwrap() as usize;
    for (art, model, m, f0) in parts {
        for reset in [true, false] {
            let set = [("kit_room", 0.0), ("kit_resonance", 0.0), (model, m)];
            let mut a = engine_with(RATE, &set);
            let mut b = engine_with(RATE, &set);
            for e in [&mut a, &mut b] {
                strike(e, art, 100, 4800);
                if reset {
                    e.reset();
                }
            }
            a.set_param(tune, 0.0);
            b.set_param(tune, 12.0);
            let ya = strike(&mut a, art, 100, 9600);
            let yb = strike(&mut b, art, 100, 9600);
            let case = format!("{art:?} model {m}, reset {reset}");
            assert!(ya != yb, "{case}: kit tuning +12 changed nothing");
            if reset {
                // After the attack, where the pitch drop has settled.
                let fa = peak_freq(&ya[2400..], 0.85 * f0, 1.18 * f0);
                let fb = peak_freq(&yb[2400..], 1.7 * f0, 2.36 * f0);
                let up = cents(fb, fa);
                assert!(
                    (up - 1200.0).abs() < 50.0,
                    "{case}: {fa} → {fb} Hz, {up} cents"
                );
            }
        }
    }
}

#[test]
fn repeated_strikes_stay_finite_without_clicks() {
    for model in [0.0, 1.0] {
        for (art, part) in [
            (Art::Snare, "snare"),
            (Art::Kick, "kick"),
            (Art::Closed, "hats"),
        ] {
            let key = format!("{part}_model");
            let mut e = engine_with(RATE, &[(key.as_str(), model)]);
            let jump = |y: &[f32]| {
                y.windows(2)
                    .map(|w| (w[1] - w[0]).abs())
                    .fold(0.0, f32::max)
            };
            let mut tail = strike(&mut e, art, 1, 1200);
            for i in 0..64 {
                let vel = 60 + (i * 7 % 67) as u8;
                // What a fresh strike at this velocity jumps by, plus the ringing it lands in.
                let mut fresh = engine_with(RATE, &[(key.as_str(), model)]);
                let alone = jump(&strike(&mut fresh, art, vel, 1200));
                let limit = 1.5 * (alone + jump(&tail[960..]));
                let y = strike(&mut e, art, vel, 1200);
                assert!(y.iter().all(|v| v.is_finite()), "{art:?}");
                assert!(
                    y.iter().all(|v| *v == 0.0 || v.abs() > 1e-30),
                    "{art:?}: a denormal"
                );
                assert!(jump(&y) <= limit, "{art:?} model {model}: a click");
                tail = y;
            }
        }
    }
}

#[test]
fn silent_objects_sleep() {
    for model in [0.0, 1.0] {
        let models = ["kick", "snare", "toms", "hats", "ride", "crash"];
        let set: Vec<String> = models.iter().map(|m| format!("{m}_model")).collect();
        let set: Vec<(&str, f64)> = set.iter().map(|k| (k.as_str(), model)).collect();
        let mut e = engine_with(RATE, &set);
        assert!(e.idle());
        for art in [Art::Kick, Art::Snare, Art::Tom(0), Art::Closed, Art::Clap] {
            e.strike(art, 100);
        }
        assert!(!e.idle());
        render(&mut e, 8 * RATE as usize);
        assert!(e.idle(), "model {model}: still awake after 8 s");
    }
}

#[test]
fn a_model_switch_in_the_tail_does_not_click() {
    for (part, art) in [
        ("kick", Art::Kick),
        ("snare", Art::Snare),
        ("hats", Art::Open),
    ] {
        let key = format!("{part}_model");
        let mut e = engine_with(RATE, &[(key.as_str(), 0.0), ("kit_room", 0.0)]);
        let tail = strike(&mut e, art, 120, 4800);
        let jump = |y: &[f32]| {
            y.windows(2)
                .map(|w| (w[1] - w[0]).abs())
                .fold(0.0, f32::max)
        };
        let before = jump(&tail[2400..]);
        let wire = SPEC.wire(&ParamId::new(key.as_str())).unwrap() as usize;
        e.set_param(wire, 1.0);
        // The next strike latches the model; a soft one keeps the new transient small.
        let y = strike(&mut e, art, 1, 960);
        let peak = tail[2400..].iter().fold(0.0f32, |a, v| a.max(v.abs()));
        assert!(
            jump(&y[..480]) <= 2.0 * before + 0.02 * peak.max(1e-3),
            "{part}"
        );
    }
}

#[test]
fn strikes_across_sleep_and_rate_changes_do_not_allocate() {
    let mut d = dsp();
    let mut l = vec![0.0; 512];
    let mut r = vec![0.0; 512];
    for rate in [44_100.0, 96_000.0, 48_000.0] {
        d.activate(rate);
        for round in 0..3 {
            assert_no_alloc::assert_no_alloc(|| {
                for key in [36, 38, 42, 46, 44, 51, 53, 49, 39, 48] {
                    d.note_on(key, 100);
                }
                d.process([&[], &[]], [&mut l, &mut r]);
                // Long enough to fall asleep, then wake with the next round.
                for _ in 0..(round * 400) {
                    d.process([&[], &[]], [&mut l, &mut r]);
                }
                d.choke_note(None, None, None);
            });
        }
    }
}

/// The ride's rivets belong to its acoustic model (F14): after a switch to the analog model they
/// fade and stop with the plate. A full-force bow with the rivets on and off, 100 ms, then the
/// switch and a quiet analog bow: from 1024 frames after the switch both renders are the same.
#[test]
fn ride_rivets_stay_silent_after_model_fade() {
    let model = SPEC.wire(&ParamId::new("ride_model")).unwrap() as usize;
    let render_with = |rivets: f64| {
        let mut e = engine_with(
            RATE,
            &[
                ("ride_rivets", rivets),
                ("kit_room", 0.0),
                ("kit_resonance", 0.0),
            ],
        );
        strike(&mut e, Art::Bow, 127, 4800);
        e.set_param(model, 1.0);
        strike(&mut e, Art::Bow, 1, 9600)
    };
    let on = render_with(1.0);
    let off = render_with(0.0);
    let after = on[1024..]
        .iter()
        .zip(&off[1024..])
        .map(|(a, b)| (a - b).abs())
        .fold(0.0, f32::max);
    assert_eq!(after, 0.0, "the rivets ring on after the fade: {after}");
}

/// Every key of the note map.
const EVERY_KEY: [u8; 14] = [36, 38, 40, 37, 39, 48, 45, 43, 42, 46, 44, 51, 53, 49];

/// The model parameters of every part, all set to `model`.
fn every_model(model: f64) -> Vec<(&'static str, f64)> {
    [
        "kick_model",
        "snare_model",
        "toms_model",
        "hats_model",
        "ride_model",
        "crash_model",
    ]
    .map(|key| (key, model))
    .to_vec()
}

/// A DSP activated at `RATE` with `set` applied (model id, plain value).
fn dsp_with(set: &[(&str, f64)]) -> Box<dyn komponist_device_core::Dsp> {
    let mut d = dsp();
    for (key, value) in set {
        let index = SPEC.wire(&ParamId::new(*key)).unwrap() as usize;
        d.set_param(index, SPEC.params()[index].snap(*value));
    }
    d.activate(RATE);
    d
}

/// `frames` of a DSP's output (mono), inside `assert_no_alloc`.
fn run(d: &mut dyn komponist_device_core::Dsp, frames: usize) -> Vec<f32> {
    let mut l = vec![0.0; frames];
    let mut r = vec![0.0; frames];
    assert_no_alloc::assert_no_alloc(|| {
        for (l, r) in l.chunks_mut(256).zip(r.chunks_mut(256)) {
            d.process([&[], &[]], [l, r]);
        }
    });
    mono(&[l, r])
}

/// The largest step between neighbouring samples.
fn largest_step(y: &[f32]) -> f32 {
    y.windows(2)
        .map(|w| (w[1] - w[0]).abs())
        .fold(0.0, f32::max)
}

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

/// A DSP with `set` applied before its activation at `rate` and a reset, as the host does.
fn activated_at(rate: f32, set: &[(&str, f64)]) -> Box<dyn komponist_device_core::Dsp> {
    let mut d = dsp();
    for (key, value) in set {
        let index = SPEC.wire(&ParamId::new(*key)).unwrap() as usize;
        d.set_param(index, SPEC.params()[index].snap(*value));
    }
    d.activate(rate);
    d.reset();
    d
}

/// `frames` of a DSP's stereo output.
fn run_stereo(d: &mut dyn komponist_device_core::Dsp, frames: usize) -> [Vec<f32>; 2] {
    let mut l = vec![0.0; frames];
    let mut r = vec![0.0; frames];
    for (l, r) in l.chunks_mut(256).zip(r.chunks_mut(256)) {
        d.process([&[], &[]], [l, r]);
    }
    [l, r]
}

/// The dry kit: no room, overheads or sympathetic resonance.
const DRY: [(&str, f64); 3] = [
    ("kit_room", 0.0),
    ("kit_overheads", -24.0),
    ("kit_resonance", 0.0),
];

/// A kit muted before its activation is silent from the first frame at every rate (F11): the
/// levels set before an activation or a reset apply at once, not smoothed from the defaults.
#[test]
fn muted_kit_is_silent_from_the_first_frame() {
    for rate in [44_100.0, 48_000.0, 96_000.0] {
        let mut set = DRY.to_vec();
        set.push(("kit_volume", -24.0));
        let mut d = activated_at(rate, &set);
        d.note_on(36, 127);
        let [l, r] = run_stereo(d.as_mut(), 4800);
        let peak = l.iter().chain(&r).fold(0.0f32, |a, v| a.max(v.abs()));
        assert_eq!(peak, 0.0, "{rate} Hz: the muted kit sounds");
    }
}

/// A part's level and pan set before the activation hold from the first frame at every rate
/// (F11): the kick at −12 dB is 12 dB below the kick at 0 dB over its first 512 frames, panned
/// hard right it leaves the left channel silent. Running automation stays smoothed: a level
/// change after the activation ramps.
#[test]
fn activation_applies_initial_mix_at_every_rate() {
    for rate in [44_100.0, 48_000.0, 96_000.0] {
        let first = |set: &[(&str, f64)]| {
            let mut set = set.to_vec();
            set.extend(DRY);
            let mut d = activated_at(rate, &set);
            d.note_on(36, 127);
            run_stereo(d.as_mut(), 512)
        };
        let full = mono(&first(&[]));
        let low = mono(&first(&[("kick_level", -12.0)]));
        let ratio = rms(&low) / rms(&full);
        let want = 10f32.powf(-12.0 / 20.0);
        assert!(
            (ratio / want - 1.0).abs() < 0.01,
            "{rate} Hz: kick at −12 dB plays at {} dB",
            20.0 * ratio.log10()
        );
        let [l, r] = first(&[("kick_pan", 1.0)]);
        let peak = |x: &[f32]| x.iter().fold(0.0f32, |a, v| a.max(v.abs()));
        assert!(
            peak(&l) <= 1e-6 * peak(&r),
            "{rate} Hz: the kick panned right sounds left ({} of {})",
            peak(&l),
            peak(&r)
        );
    }
    // Automation after the activation: the level ramps (the step to −24 dB, muted, takes a few
    // milliseconds instead of cutting the kick off).
    let mut d = activated_at(RATE, &DRY);
    d.note_on(36, 127);
    let before = run_stereo(d.as_mut(), 256);
    let level = SPEC.wire(&ParamId::new("kick_level")).unwrap() as usize;
    d.set_param(level, -24.0);
    let after = mono(&run_stereo(d.as_mut(), 9600));
    assert!(mono(&before).iter().any(|v| *v != 0.0));
    assert!(
        after[..64].iter().any(|v| *v != 0.0),
        "the level cut at once"
    );
    assert!(
        after[6000..].iter().all(|v| *v == 0.0),
        "the level never arrived"
    );
}

/// A reset latches the model every part's parameters select (F12): an engine that played its
/// snare, clap, toms and cymbals in the analog model and then gets the acoustic models back and a
/// reset plays like a fresh engine with the same values and a reset. The phrase plays only the
/// kick (deterministic, never struck before), with the acoustic snare and toms resonating.
#[test]
fn reset_synchronizes_the_selected_models() {
    let preset = SPEC.preset_values(0).unwrap();
    let acoustic = every_model(0.0);
    let analog = every_model(1.0);
    let load = |e: &mut Engine, models: &[(&str, f64)]| {
        for (wire, value) in preset.iter().enumerate() {
            e.set_param(wire, *value);
        }
        for (key, value) in models.iter().chain(&[("kit_resonance", 1.0)]) {
            e.set_param(SPEC.wire(&ParamId::new(*key)).unwrap() as usize, *value);
        }
    };
    let mut used = Engine::new(RATE);
    load(&mut used, &analog);
    for art in [
        Art::Snare,
        Art::Clap,
        Art::Tom(0),
        Art::Tom(1),
        Art::Tom(2),
        Art::Closed,
        Art::Bow,
        Art::Crash,
    ] {
        used.strike(art, 110);
    }
    render(&mut used, 4800);
    load(&mut used, &acoustic);
    used.reset();
    let mut fresh = Engine::new(RATE);
    load(&mut fresh, &acoustic);
    fresh.reset();
    let phrase = |e: &mut Engine| {
        let mut out = Vec::new();
        for vel in [120, 90, 127, 70] {
            out.extend(strike(e, Art::Kick, vel, 12_000));
        }
        out
    };
    let a = phrase(&mut used);
    let b = phrase(&mut fresh);
    let diff = a
        .iter()
        .zip(&b)
        .map(|(x, y)| (x - y).abs())
        .fold(0.0, f32::max);
    assert_eq!(diff, 0.0, "the used engine kept a model through the reset");
}

/// Only tom 1 can be heard, resonating with the kick: every other part's level at −24 dB (muted;
/// the kick still excites the toms before its level), no room or overheads, full resonance, all
/// models acoustic.
fn tom1_resonating(tune: f64) -> Engine {
    let mut set = every_model(0.0);
    set.extend([
        ("kit_room", 0.0),
        ("kit_overheads", -24.0),
        ("kit_resonance", 1.0),
        ("kick_level", -24.0),
        ("snare_level", -24.0),
        ("tom2_level", -24.0),
        ("tom3_level", -24.0),
        ("tom1_tune", tune),
    ]);
    engine_with(RATE, &set)
}

/// A kick-only phrase: four hits, 250 ms apart (mono).
fn kick_phrase(e: &mut Engine) -> Vec<f32> {
    let mut out = Vec::new();
    for vel in [120, 90, 127, 70] {
        out.extend(strike(e, Art::Kick, vel, 12_000));
    }
    out
}

/// A tom that was never struck resonates at its current tuning (F13): tom 1 at 0 and at +12
/// semitones, excited only by the kick, rings an octave apart (its fundamental, 95.5 Hz at 0,
/// within 50 cents).
#[test]
fn tom_resonance_uses_current_tuning_before_first_hit() {
    let f0 = crate::toms::NOMINAL[0];
    let low = kick_phrase(&mut tom1_resonating(0.0));
    let high = kick_phrase(&mut tom1_resonating(12.0));
    assert!(rms(&low) > 1e-6, "tom 1 does not resonate");
    let fl = peak_freq(&low[..24_000], 0.8 * f0, 2.5 * f0);
    let fh = peak_freq(&high[..24_000], 0.8 * f0, 2.5 * f0);
    let up = cents(fh, fl);
    assert!(
        (up - 1200.0).abs() < 50.0,
        "tom 1 at 0 and +12 resonates at {fl} and {fh} Hz ({up} cents)"
    );
}

/// A reset leaves no tom configuration of earlier strikes behind (F13): tom 1 struck hard at its
/// tuning, or struck at +7 and then set back, then reset, resonates with a kick-only phrase like
/// a tom that was never struck.
#[test]
fn reset_discards_previous_tom_configuration() {
    let tune = SPEC.wire(&ParamId::new("tom1_tune")).unwrap() as usize;
    let mut fresh = tom1_resonating(0.0);
    render(&mut fresh, 9600);
    fresh.reset();
    let want = kick_phrase(&mut fresh);
    for first in [0.0, 7.0] {
        let mut used = tom1_resonating(first);
        strike(&mut used, Art::Tom(0), 127, 9600);
        used.set_param(tune, 0.0);
        used.reset();
        let got = kick_phrase(&mut used);
        let diff = got
            .iter()
            .zip(&want)
            .map(|(a, b)| (a - b).abs())
            .fold(0.0, f32::max);
        assert_eq!(
            diff, 0.0,
            "struck at {first:+}: the reset kept its configuration"
        );
    }
}

/// The room alone: a kick and a snare with full room, rendered in 64-frame blocks while
/// `size(block)` sets the room size before each block, minus the same render without room (the
/// room only adds to the close signals and overheads).
fn room_only(size: impl Fn(usize) -> f64, frames: usize) -> Vec<f32> {
    let index = SPEC.wire(&ParamId::new("kit_room_size")).unwrap() as usize;
    let play = |room: f64| {
        let mut e = engine_with(RATE, &[("kit_room", room), ("kit_resonance", 0.0)]);
        e.strike(Art::Kick, 120);
        e.strike(Art::Snare, 110);
        let mut out = Vec::new();
        for block in 0..frames / 64 {
            e.set_param(index, size(block));
            out.extend(mono(&render(&mut e, 64)));
        }
        out
    };
    let wet = play(1.0);
    let dry = play(0.0);
    wet.iter().zip(&dry).map(|(w, d)| w - d).collect()
}

/// A room-size change too small to move any delay line leaves the room's lines where they are
/// (F15): 0.475 → 0.47511 (every line keeps its length in frames) after 2000 frames changes the
/// room's tail by no more than the change of its decay (a thousandth of its peak), instead of
/// jumping to other positions in the lines.
#[test]
fn unchanged_delay_lengths_preserve_ring_positions() {
    let frames = 24_000;
    let steady = room_only(|_| 0.475, frames);
    let nudged = room_only(|b| if b < 2000 / 64 { 0.475 } else { 0.47511 }, frames);
    let peak = steady.iter().fold(0.0f32, |a, v| a.max(v.abs()));
    let diff = steady
        .iter()
        .zip(&nudged)
        .map(|(a, b)| (a - b).abs())
        .fold(0.0, f32::max);
    assert!(peak > 1e-3, "no room");
    assert!(
        diff < 1e-3 * peak,
        "the nudge moved the room: {diff} (peak {peak})"
    );
}

/// A slow sweep of the room size (0.3 → 0.7 over 2 s, and back) moves the room's lines without
/// discontinuities: its largest step between samples stays within twice the largest of the
/// room at a fixed size.
#[test]
fn a_slow_room_size_sweep_does_not_click() {
    let frames = 2 * RATE as usize;
    let blocks = (frames / 64) as f64;
    let steady = room_only(|_| 0.5, frames);
    let a = largest_step(&steady);
    for (from, to) in [(0.3, 0.7), (0.7, 0.3)] {
        let swept = room_only(|b| from + (to - from) * b as f64 / blocks, frames);
        let b = largest_step(&swept);
        assert!(
            b <= 2.0 * a,
            "{from} → {to}: the sweep clicks: {b} (fixed size: {a})"
        );
    }
}
