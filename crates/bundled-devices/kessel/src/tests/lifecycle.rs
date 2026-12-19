//! The DSP's lifecycle: activation, reset, sample-rate changes and sleep.

use super::*;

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

/// A reset clears the acoustic clap's whole state (F27): an eight-hand clap at full force or at
/// velocity 1, 64 frames, a reset and a second of silence, then a clap at velocity 1 renders
/// bit-identically either way.
#[test]
fn a_reset_clears_the_clap() {
    let play = |first: u8| {
        let mut e = engine_with(RATE, &[("snare_model", 0.0), ("clap_hands", 8.0)]);
        e.strike(Art::Clap, first);
        render(&mut e, 64);
        e.reset();
        render(&mut e, 48_000);
        strike(&mut e, Art::Clap, 1, 9600)
    };
    let (loud, quiet) = (play(127), play(1));
    assert!(rms(&quiet) > 1e-5, "silent");
    let diff = loud
        .iter()
        .zip(&quiet)
        .map(|(a, b)| (a - b).abs())
        .fold(0.0, f32::max);
    assert_eq!(
        diff, 0.0,
        "the loud clap before the reset changed the next one"
    );
}

/// A reset removes every trace of what played before (F27 audit): each articulation struck at
/// full force or at velocity 1, 1, 64 or 2400 frames, a reset and 100 ms of silence, then the
/// articulation again renders bit-identically either way, for both models, with full resonance.
#[test]
fn a_reset_forgets_a_loud_history() {
    let mut failures = Vec::new();
    for model in [0.0, 1.0] {
        let mut set = every_model(model);
        set.push(("kit_resonance", 1.0));
        for key in EVERY_KEY {
            let art = crate::engine::art_of(key).unwrap();
            for after in [1, 64, 2400] {
                let play = |vel: u8| {
                    let mut e = engine_with(RATE, &set);
                    e.strike(art, vel);
                    render(&mut e, after);
                    e.reset();
                    render(&mut e, 4800);
                    strike(&mut e, art, 64, 24_000)
                };
                let (loud, quiet) = (play(127), play(1));
                if let Some(f) = loud.iter().zip(&quiet).position(|(a, b)| a != b) {
                    failures.push(format!(
                        "model {model} {art:?} after {after}: from frame {f}"
                    ));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// A reset forgets which parts sounded (R6, found by the random reset property): each
/// articulation struck at full force, 2400 frames, a reset, against an engine that rendered the
/// same frames in silence; then every articulation in turn renders bit-identically, for both
/// models, with full resonance. A rimshot or cross-stick left the snare's input at its place
/// for the sympathetic resonance, a struck acoustic tom resonated with its strike's velocity
/// until the next cell, and the analog hats, ride and crash kept the phases their oscillators
/// had reached.
#[test]
fn a_reset_forgets_which_parts_sounded() {
    let mut failures = Vec::new();
    for model in [0.0, 1.0] {
        let mut set = every_model(model);
        set.push(("kit_resonance", 1.0));
        for key in EVERY_KEY {
            let art = crate::engine::art_of(key).unwrap();
            let play = |sounded: bool| {
                let mut e = engine_with(RATE, &set);
                if sounded {
                    e.strike(art, 127);
                }
                render(&mut e, 2400);
                e.reset();
                let mut out = Vec::new();
                for key in EVERY_KEY {
                    e.strike(crate::engine::art_of(key).unwrap(), 100);
                    out.extend(mono(&render(&mut e, 2400)));
                }
                out
            };
            let (sounded, silent) = (play(true), play(false));
            if let Some(f) = sounded.iter().zip(&silent).position(|(a, b)| a != b) {
                failures.push(format!(
                    "model {model} {art:?}: from frame {f} (key {})",
                    EVERY_KEY[f / 2400]
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
