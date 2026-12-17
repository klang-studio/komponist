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
