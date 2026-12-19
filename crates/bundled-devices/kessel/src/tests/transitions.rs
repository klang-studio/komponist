//! Changes over time: model switches in a tail, parameter changes after a strike, repeated
//! strikes.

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

/// Renders `frames` of an engine (mono) in blocks of the sizes `blocks` cycles through.
fn render_blocks(e: &mut Engine, frames: usize, blocks: &[usize]) -> Vec<f32> {
    let mut out = Vec::new();
    for &n in blocks.iter().cycle() {
        if out.len() >= frames {
            break;
        }
        let n = n.min(frames - out.len());
        out.extend(mono(&render(e, n)));
    }
    out
}

/// A switch back during a model fade continues from the faded level instead of reviving the
/// old model (F23): the acoustic ride at full force, 100 ms, a soft analog hit (the switch),
/// then at every frame of the 10 ms fade a soft acoustic hit (the switch back), in blocks of 1,
/// 64 and irregular ones. The two steps across the switch back stay within twice the largest
/// step of the 32 frames before it plus the steps soft hits of both models make alone.
#[test]
fn a_switch_back_during_the_fade_does_not_revive_the_old_model() {
    let model = SPEC.wire(&ParamId::new("ride_model")).unwrap() as usize;
    let dry = [("kit_room", 0.0), ("kit_resonance", 0.0)];
    let onset = |m: f64| {
        let mut alone = engine_with(RATE, &[dry[0], dry[1], ("ride_model", m)]);
        largest_step(&strike(&mut alone, Art::Bow, 1, 512))
    };
    let onsets = onset(0.0) + onset(1.0);
    let fade = (0.010 * RATE) as usize;
    let irregular = [7, 64, 3, 50, 1, 33, 17, 2];
    for blocks in [&[1][..], &[64], &irregular] {
        for offset in 0..=fade {
            let mut e = engine_with(RATE, &dry);
            let mut y = strike(&mut e, Art::Bow, 127, 4800);
            e.set_param(model, 1.0);
            e.strike(Art::Bow, 1);
            y.extend(render_blocks(&mut e, offset, blocks));
            let at = y.len();
            e.set_param(model, 0.0);
            e.strike(Art::Bow, 1);
            y.extend(render_blocks(&mut e, 64, blocks));
            let bound = 2.0 * largest_step(&y[at - 32..at]) + onsets;
            let step = largest_step(&y[at - 1..at + 2]);
            assert!(
                step <= bound,
                "blocks {blocks:?}, back after {offset}: step {step} > {bound}"
            );
        }
    }
}

/// A model that never sounded starts its first strike at full level, even when a switch to the
/// other model and back happens within the fade (F29): acoustic kick selected, a switch to analog
/// before any hit, an analog kick at velocity 1, the switch back after 1, 240 or 479 frames and an
/// acoustic kick at 127. Its peak is the peak of the same kick on a fresh engine, within the soft
/// analog hit's peak. (A model whose tail still rings continues its fade instead:
/// [`a_switch_back_during_the_fade_does_not_revive_the_old_model`].) Every engine first lets its
/// mix levels settle (100 ms of silence).
#[test]
fn a_model_that_never_sounded_starts_at_full_level() {
    let model = SPEC.wire(&ParamId::new("kick_model")).unwrap() as usize;
    let dry = [
        ("kit_room", 0.0),
        ("kit_overheads", -24.0),
        ("kit_resonance", 0.0),
    ];
    let settled = || {
        let mut e = engine_with(RATE, &dry);
        render(&mut e, 4800);
        e
    };
    let peak = |y: &[f32]| y.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    let fresh = peak(&strike(&mut settled(), Art::Kick, 127, 2400));
    let mut analog = settled();
    analog.set_param(model, 1.0);
    let soft = peak(&strike(&mut analog, Art::Kick, 1, 2400));
    for after in [1, 240, 479] {
        let mut e = settled();
        e.set_param(model, 1.0);
        strike(&mut e, Art::Kick, 1, after);
        e.set_param(model, 0.0);
        let p = peak(&strike(&mut e, Art::Kick, 127, 2400));
        assert!(
            (p - fresh).abs() <= soft + 1e-4 * fresh,
            "back after {after}: peak {p}, fresh {fresh}"
        );
    }
}

#[test]
fn saturated_acoustic_ride_processes_without_allocations() {
    let ride = |blocks: &[usize]| {
        let mut e = engine_with(
            RATE,
            &[
                ("ride_model", 0.0),
                ("kit_room", 0.0),
                ("kit_resonance", 0.0),
            ],
        );
        let mut output = Vec::new();
        // Keep the attacks closer than the 5 ms release, also filling the fade reserve.
        for note in 0..24 {
            let art = if note % 2 == 0 { Art::Bow } else { Art::Bell };
            assert_no_alloc::assert_no_alloc(|| e.strike(art, 110));
            output.extend(render_blocks(&mut e, 64, blocks));
        }
        output.extend(render_blocks(&mut e, 512, blocks));
        output
    };
    let whole = ride(&[64]);
    let split = ride(&[7, 17, 3, 32]);
    assert!(rms(&whole[12 * 64..]) > 1e-4);
    assert_eq!(whole, split);
}
