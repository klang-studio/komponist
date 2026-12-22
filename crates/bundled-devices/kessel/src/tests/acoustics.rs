//! The physics and the sound of every part: tuning, dynamics, articulations, loudness targets,
//! the sympathetic resonance, the factory kits and the headroom.

use super::*;
use crate::grid::{Span, cells};

#[test]
fn a_membrane_sounds_its_tuning_within_10_cents() {
    use crate::membrane::{Membrane, MembraneSpec, Stroke};
    for f0 in [55.0, 110.0, 220.0] {
        let mut m = Membrane::new(24, RATE, 7);
        m.configure(MembraneSpec {
            f0,
            modes: 24,
            pitch_drop: 0.0,
            pairs: 0,
            reso_gain: 0.0,
            coupling: 0.0,
            wires: 0.0,
            click: 0.0,
            stick: 0.0,
            ..MembraneSpec::default()
        });
        m.strike(Stroke::Hit, 0.3);
        let mut y = vec![0.0; RATE as usize];
        for c in y.chunks_mut(64) {
            m.render(&[], c, Span::cell(c.len()));
        }
        let f = peak_freq(&y[4800..], f0 * 0.9, f0 * 1.1);
        assert!(cents(f, f0).abs() < 10.0, "f0 {f0}: sounds {f} Hz");
        assert!(cents(m.fundamental(), f0).abs() < 10.0);
    }
}

#[test]
fn overlapping_snare_pulses_keep_their_strike_positions() {
    use crate::grid::GRID;
    use crate::membrane::{Membrane, MembraneSpec, Stroke};

    let render = |strikes: &[(usize, Stroke, f32)]| {
        let mut membrane = Membrane::new(32, RATE, 7);
        // Keep the membrane linear so its response is the sum of the isolated strikes.
        membrane.configure(MembraneSpec {
            f0: 205.0,
            modes: 32,
            rim: true,
            pitch_drop: 0.0,
            wires: 0.0,
            stick: 0.0,
            ..MembraneSpec::default()
        });
        let mut out = [0.0; 1024];
        assert_no_alloc::assert_no_alloc(|| {
            let mut at = 0;
            let mut events = strikes.iter().peekable();
            while at < out.len() {
                while let Some(&&(frame, stroke, velocity)) = events.peek() {
                    if frame != at {
                        break;
                    }
                    membrane.strike(stroke, velocity);
                    events.next();
                }
                let phase = at % GRID;
                let next_cell = at + GRID - phase;
                let end = events.peek().map_or(next_cell, |s| s.0.min(next_cell));
                membrane.render(&[], &mut out[at..end], Span::within(phase, end - at));
                at = end;
            }
        });
        out
    };

    for (first, second, delay) in [
        (Stroke::CrossStick, Stroke::Hit, 73),
        (Stroke::Hit, Stroke::CrossStick, 25),
        (Stroke::CrossStick, Stroke::Rimshot, 45),
        (Stroke::CrossStick, Stroke::Hit, 0),
    ] {
        let a = (0, first, 0.7);
        let b = (delay, second, 0.9);
        let combined = render(&[a, b]);
        let isolated_a = render(&[a]);
        let isolated_b = render(&[b]);
        let error = combined
            .iter()
            .zip(isolated_a.iter().zip(isolated_b))
            .map(|(mixed, (a, b))| (mixed - (a + b)).abs())
            .fold(0.0, f32::max);
        assert!(rms(&combined) > 0.01);
        assert!(
            error < 2e-5,
            "{first:?} then {second:?} at frame {delay}: peak error {error}"
        );
    }
}

#[test]
fn the_acoustic_snare_processes_overlaps_without_allocations() {
    let events = [
        (0, Art::CrossStick),
        (37, Art::Snare),
        (49, Art::Rimshot),
        (105, Art::CrossStick),
    ];
    let run = |block: usize| {
        let mut e = engine_with(
            RATE,
            &[
                ("snare_model", 0.0),
                ("kit_resonance", 0.0),
                ("kit_room", 0.0),
            ],
        );
        let mut left = [0.0; 512];
        let mut right = [0.0; 512];
        assert_no_alloc::assert_no_alloc(|| {
            let mut at = 0;
            let strikes = events.into_iter().map(|(frame, art)| (frame, Some(art)));
            for (end, art) in strikes.chain([(left.len(), None)]) {
                while at < end {
                    let next = (at + block).min(end);
                    e.process([&mut left[at..next], &mut right[at..next]]);
                    at = next;
                }
                if let Some(art) = art {
                    e.strike(art, 110);
                }
            }
        });
        [left, right]
    };
    let whole = run(64);
    assert!(rms(&whole[0][105..]) > 1e-4);
    assert_eq!(whole, run(17));
}

#[test]
fn strike_force_has_fixed_endpoints_and_monotonic_dynamics() {
    use crate::engine::force;

    let mut previous = [1.0; 127];
    for percent in 0..=100 {
        let dynamics = percent as f32 / 100.0;
        let mut softer = 0.0;
        for (index, last) in previous.iter_mut().enumerate() {
            let velocity = (index + 1) as u8;
            let hit = force(velocity, dynamics);
            assert!(
                hit >= softer && hit <= *last,
                "velocity {velocity}, dynamics {dynamics}: {hit}, previous velocity {softer}, previous dynamics {last}"
            );
            *last = hit;
            softer = hit;
        }
        assert_eq!(force(127, dynamics), 1.0);
    }
    for velocity in 1..=127 {
        assert_eq!(force(velocity, 0.0), 1.0);
        assert_eq!(force(velocity, -0.5), 1.0);
        assert_eq!(force(velocity, 1.5), force(velocity, 1.0));
    }
    assert!(force(1, 0.01) > 0.85, "spread grows gradually from zero");
    assert!((force(1, 1.0) - (1.0_f32 / 127.0).powf(2.15)).abs() < 1e-8);
}

#[test]
fn zero_dynamics_renders_both_velocity_extremes_identically() {
    let render_kick = |dynamics, velocity| {
        let mut d = dsp_with(&[("kit_dynamics", dynamics)]);
        assert_no_alloc::assert_no_alloc(|| d.note_on(36, velocity));
        run(d.as_mut(), 4096)
    };

    let flat = render_kick(0.0, 1);
    assert!(rms(&flat) > 0.01);
    let full_velocity = render_kick(0.0, 127);
    for (frame, (soft, hard)) in flat.iter().zip(&full_velocity).enumerate() {
        assert_eq!(soft.to_bits(), hard.to_bits(), "frame {frame}");
    }
    assert!(rms(&render_kick(1.0, 1)) < rms(&render_kick(1.0, 127)));
}

#[test]
fn velocity_raises_the_spectral_centroid() {
    use crate::membrane::{Membrane, Stroke};
    // The snare's membrane, as the spike measured it: 0.5 s after strikes of rising force.
    let e = Engine::new(RATE);
    let spec = crate::engine::snare_spec(&e.values(Obj::Snare as usize), 0.0);
    let c: Vec<f32> = [0.2f32, 0.6, 1.0]
        .iter()
        .map(|&v| {
            let mut m = Membrane::new(80, RATE, 3);
            m.configure(spec);
            m.strike(Stroke::Hit, v);
            let mut y = vec![0.0; 24_000];
            for ch in y.chunks_mut(64) {
                m.render(&[], ch, Span::cell(ch.len()));
            }
            centroid(&y)
        })
        .collect();
    assert!(c[0] < c[1] && c[1] < c[2], "snare: {c:?}");
    // The recorded and resynthesized cymbals through the engine (the toms follow their
    // recordings, whose centroid hardly moves with force: 92/89/95 Hz on the 18″, spike round 5).
    for art in [Art::Closed, Art::Bow, Art::Crash] {
        let c = |vel| {
            let mut e = engine_with(RATE, &[("kit_room", 0.0), ("kit_overheads", -24.0)]);
            centroid(&strike(&mut e, art, vel, 4800))
        };
        let (soft, hard) = (c(30), c(127));
        assert!(
            hard > soft * 1.05,
            "{art:?}: {soft} Hz soft, {hard} Hz hard"
        );
    }
}

#[test]
fn a_closed_hit_brings_the_open_hat_down_40_db_within_60_ms() {
    use crate::circuit::{Hit, Metal, MetalKind};
    use crate::sampler::{Controls, Cymbal, Set};
    let ms = |t: f32| (t * RATE / 1000.0) as usize;
    // Acoustic: the open recordings alone, closed by a hit of zero loudness.
    let mut c = Cymbal::new(RATE);
    assert!(
        c.loaded(Set::Open),
        "the recordings are missing (git lfs pull)"
    );
    c.hat_open(0.8, 1.0, 1.0, Controls::default());
    let mut y = vec![0.0; ms(400.0)];
    c.render(&mut y[..ms(200.0)]);
    c.hat_closed(0.0, 0.5, 0.0, 1.0, Controls::default());
    c.render(&mut y[ms(200.0)..]);
    let before = rms(&y[ms(190.0)..ms(200.0)]);
    let after = rms(&y[ms(255.0)..ms(265.0)]);
    assert!(
        20.0 * (before / after.max(1e-12)).log10() >= 40.0,
        "acoustic: {before} → {after}"
    );
    // Analog: the engine closes the plates with a strike of force 0.
    let mut m = Metal::new(MetalKind::Hats, RATE, 3);
    m.strike(Hit::Open, 0.8);
    let mut y = vec![0.0; ms(400.0)];
    cells(&mut y[..ms(200.0)], |s, c| m.render(c, s));
    m.strike(Hit::Closed, 0.0);
    cells(&mut y[ms(200.0)..], |s, c| m.render(c, s));
    let before = rms(&y[ms(190.0)..ms(200.0)]);
    let after = rms(&y[ms(255.0)..ms(265.0)]);
    assert!(
        20.0 * (before / after.max(1e-12)).log10() >= 40.0,
        "analog: {before} → {after}"
    );
}

#[test]
fn the_rivets_sizzle_on_the_ride() {
    assert!(differs(&[("kit_room", 0.0)], ("ride_rivets", 1.0), Art::Bow) > 1e-3);
}

#[test]
fn the_analog_hat_cluster_does_not_alias_above_minus_90_db() {
    use crate::circuit::{Hit, Metal, MetalKind};
    let fs = 48_000.0;
    for tune in [0.0, 12.0] {
        let mut m = Metal::new(MetalKind::Hats, fs, 5);
        m.tune = tune;
        m.strike(Hit::Open, 1.0);
        let mut y = vec![0.0; 1 << 16];
        m.raw(&mut y);
        let s = spectrum(&y);
        let bin = fs / (2 * (s.len() - 1)) as f32;
        let top = s.iter().copied().fold(0.0, f32::max);
        let mut expected = vec![false; s.len()];
        for f in m.freqs() {
            let mut h = f;
            while h < fs / 2.0 {
                let k = (h / bin).round() as isize;
                for j in (k - 8).max(0)..(k + 9).min(s.len() as isize) {
                    expected[j as usize] = true;
                }
                h += 2.0 * f;
            }
        }
        let worst = s
            .iter()
            .zip(&expected)
            .filter(|(_, e)| !**e)
            .map(|(m, _)| *m)
            .fold(0.0, f32::max);
        let db = 20.0 * (worst / top).log10();
        assert!(db < -90.0, "tune {tune}: alias at {db} dB");
    }
}

#[test]
fn clap_onsets_follow_the_spread() {
    use crate::clap::ClapEnsemble;
    let mut last = 0.0;
    for spread_ms in [10.0, 30.0, 60.0, 120.0] {
        let mut c = ClapEnsemble::new(RATE, 9);
        c.hands = 8;
        c.spread = spread_ms / 1000.0;
        c.strike(0.8, 0.0);
        let span = c.onsets.iter().copied().fold(0.0, f32::max);
        assert!(span <= spread_ms / 1000.0, "{spread_ms} ms: {span}");
        assert!(span > last, "the span grows with the spread");
        last = span;
    }
    // The default ensemble: every clapper within 30 ms of the spread window's end.
    let mut c = ClapEnsemble::new(RATE, 9);
    c.strike(0.8, 0.0);
    let mut y = vec![0.0; RATE as usize / 4];
    cells(&mut y, |s, x| c.render(x, s));
    let env = envelope_db(&y);
    let top = env.iter().copied().fold(-200.0, f32::max);
    let on = env.iter().rposition(|e| *e > top - 6.0).unwrap();
    assert!((on as f32) * 0.01 <= c.spread + 0.03, "a burst at {on}0 ms");
}

#[test]
fn the_analog_clap_retriggers_three_or_four_times() {
    use crate::circuit::AnalogClap;
    for spread in [0.006, 0.010, 0.016] {
        let mut c = AnalogClap::new(RATE, 4);
        c.spread = spread;
        c.strike(0.9, 0.0);
        let mut y = vec![0.0; RATE as usize / 10];
        cells(&mut y, |s, x| c.render(x, s));
        // Bursts: the 1 ms envelope crosses half its peak upwards, after falling below a fifth.
        let env: Vec<f32> = y.chunks(48).map(rms).collect();
        let top = env.iter().copied().fold(0.0, f32::max);
        let mut bursts = 0;
        let mut armed = true;
        for e in &env {
            if armed && *e > 0.5 * top {
                bursts += 1;
                armed = false;
            } else if *e < 0.2 * top {
                armed = true;
            }
        }
        assert!(
            (3..=4).contains(&bursts),
            "spread {spread}: {bursts} bursts"
        );
    }
}

/// The reference strikes of the spike: part, articulation, window (s), target (dB, before the
/// output gain).
const REFERENCE: [(&str, Art, f32, f32); 7] = [
    ("kick", Art::Kick, 1.0, -14.0),
    ("snare", Art::Snare, 1.0, -15.0),
    ("snare", Art::Clap, 1.0, -17.0),
    ("toms", Art::Tom(1), 1.0, -16.0),
    ("hats", Art::Closed, 0.5, -23.0),
    ("ride", Art::Bow, 2.0, -18.0),
    ("crash", Art::Crash, 3.0, -18.0),
];

/// The loudness of a reference strike (velocity 102, about 0.8) with its overheads, without the
/// room and the sympathetic resonance of the other drums, before the output gain.
fn reference_loudness(part: &str, art: Art, window: f32, model: f64) -> f32 {
    let key = format!("{part}_model");
    let mut e = engine_with(
        RATE,
        &[
            (key.as_str(), model),
            ("kit_room", 0.0),
            ("kit_resonance", 0.0),
        ],
    );
    e.strike(art, 102);
    let y = render(&mut e, (window * RATE) as usize);
    let x: Vec<f32> = y[0]
        .iter()
        .zip(&y[1])
        .map(|(l, r)| (l + r) * std::f32::consts::FRAC_1_SQRT_2)
        .collect();
    k_loudness(&x) - 20.0 * crate::engine::OUTPUT.log10()
}

#[test]
fn every_part_meets_its_loudness_target_in_each_available_model() {
    for (part, art, window, target) in REFERENCE {
        for model in [0.0, 1.0, 2.0] {
            let l = reference_loudness(part, art, window, model);
            assert!(
                (l - target).abs() < 1.5,
                "{art:?} model {model}: {l:.1} dB, target {target}"
            );
        }
    }
}

/// Prints the trims that meet the targets (`cargo test -p komponist-kessel print_trims --
/// --ignored --nocapture`), to copy into `engine::trim`.
#[test]
#[ignore]
fn print_trims() {
    for (part, art, window, target) in REFERENCE {
        let g: Vec<String> = [0.0, 1.0, 2.0]
            .iter()
            .map(|&m| {
                let l = reference_loudness(part, art, window, m);
                format!("{:.3}", crate::filter::undb(target - l))
            })
            .collect();
        eprintln!(
            "{art:?}: [{}] (relative to the current trims)",
            g.join(", ")
        );
    }
}

#[test]
fn without_resonance_the_snare_stays_silent_under_the_kick() {
    let base = [("kit_room", 0.0), ("kit_resonance", 0.0)];
    assert_eq!(differs(&base, ("snare_level", -24.0), Art::Kick), 0.0);
    let base = [("kit_room", 0.0), ("kit_resonance", 1.0)];
    assert!(differs(&base, ("snare_level", -24.0), Art::Kick) > 0.0);
}

#[test]
fn analog_parts_send_nothing_to_overheads_or_resonance() {
    for (part, art) in [
        ("kick", Art::Kick),
        ("toms", Art::Tom(0)),
        ("snare", Art::Snare),
    ] {
        let key = format!("{part}_model");
        let base = [(key.as_str(), 1.0), ("kit_room", 0.0)];
        assert_eq!(differs(&base, ("kit_overheads", -24.0), art), 0.0, "{part}");
        let base = [(key.as_str(), 0.0), ("kit_room", 0.0)];
        assert!(
            differs(&base, ("kit_overheads", -24.0), art) > 0.0,
            "{part}"
        );
    }
    let base = [
        ("kick_model", 1.0),
        ("toms_model", 1.0),
        ("kit_room", 0.0),
        ("kit_resonance", 1.0),
    ];
    assert_eq!(differs(&base, ("snare_level", -24.0), Art::Kick), 0.0);
}

#[test]
fn the_fm_kick_feeds_the_room_but_neither_overheads_nor_resonance() {
    let base = [
        ("kick_model", 2.0),
        ("kit_room", 0.0),
        ("kit_resonance", 0.0),
    ];
    assert_eq!(differs(&base, ("kit_overheads", -24.0), Art::Kick), 0.0);
    assert_eq!(differs(&base, ("kit_resonance", 1.0), Art::Kick), 0.0);
    assert!(differs(&base, ("kit_room", 1.0), Art::Kick) > 1e-4);
}

#[test]
fn the_sympathetic_resonance_colours_without_taking_over() {
    for (art, part) in [(Art::Kick, "kick"), (Art::Tom(2), "toms")] {
        let key = format!("{part}_model");
        let level = |res: f64| {
            let mut e = engine_with(
                RATE,
                &[
                    (key.as_str(), 0.0),
                    ("kit_room", 0.0),
                    ("kit_overheads", -24.0),
                    ("kit_resonance", res),
                ],
            );
            e.strike(art, 102);
            k_loudness(&mono(&render(&mut e, RATE as usize)))
        };
        let (dry, wet, full) = (level(0.0), level(0.35), level(1.0));
        eprintln!("{art:?}: dry {dry:.2} default {wet:.2} full {full:.2}");
        assert!(
            wet - dry > 0.02 && wet - dry < 1.0,
            "{art:?}: {dry:.1} → {wet:.1} dB"
        );
        assert!(
            full - dry < 3.0,
            "{art:?}: {dry:.1} → {full:.1} dB at full resonance"
        );
    }
}

/// How much a sympathetic receiver adds to a strike of `art`: two engines with `set`, one with
/// the receiver muted by `mute`, each first plays `prep` (latching the receivers' models) and
/// rings out, then strikes `art`; the largest difference of 24 000 frames.
fn through_receiver(set: &[(&str, f64)], mute: &[(&str, f64)], prep: &[Art], art: Art) -> f32 {
    let muted: Vec<(&str, f64)> = set.iter().chain(mute).copied().collect();
    let [ya, yb] = [set, muted.as_slice()].map(|set| {
        let mut e = engine_with(RATE, set);
        for &p in prep {
            strike(&mut e, p, 110, 96_000);
            render(&mut e, 8192);
        }
        strike(&mut e, art, 110, 24_000)
    });
    ya.iter()
        .zip(&yb)
        .map(|(p, q)| (p - q).abs())
        .fold(0.0, f32::max)
}

/// The sympathetic resonance excites only receivers that play their acoustic model (F04): kick →
/// toms, kick → snare and toms → snare, each with an acoustic receiver (it resonates) and an
/// analog one after its switch has completed or before its first strike (it stays silent).
#[test]
fn only_acoustic_receivers_resonate() {
    let dry = [
        ("kit_resonance", 1.0),
        ("kit_room", 0.0),
        ("kit_overheads", -24.0),
        ("kick_model", 0.0),
    ];
    let toms_muted = [
        ("tom1_level", -24.0),
        ("tom2_level", -24.0),
        ("tom3_level", -24.0),
    ];
    let snare_muted = [("snare_level", -24.0)];
    let toms = [Art::Tom(0), Art::Tom(1), Art::Tom(2)];
    // Receiver, its model parameter, the receiver's mute, the strikes that latch it, the sender.
    type Case<'a> = (&'a str, &'a str, &'a [(&'a str, f64)], &'a [Art], Art);
    let cases: [Case; 3] = [
        ("kick → toms", "toms_model", &toms_muted, &toms, Art::Kick),
        (
            "kick → snare",
            "snare_model",
            &snare_muted,
            &[Art::Snare],
            Art::Kick,
        ),
        (
            "toms → snare",
            "snare_model",
            &snare_muted,
            &[Art::Snare],
            Art::Tom(1),
        ),
    ];
    for (name, model, mute, prep, art) in cases {
        let with = |m: f64| -> Vec<(&str, f64)> {
            dry.iter()
                .copied()
                .chain([
                    (model, m),
                    ("toms_model", if model == "toms_model" { m } else { 0.0 }),
                ])
                .collect()
        };
        let acoustic = through_receiver(&with(0.0), mute, prep, art);
        assert!(acoustic > 1e-6, "{name}: the acoustic receiver is silent");
        let analog = through_receiver(&with(1.0), mute, prep, art);
        assert_eq!(analog, 0.0, "{name}: the analog receiver resonates");
        let unstruck = through_receiver(&with(1.0), mute, &[], art);
        assert_eq!(
            unstruck, 0.0,
            "{name}: the analog receiver resonates before its first strike"
        );
    }
}

/// The snare resonates with its own configuration before its first hit (F05): the first kick
/// already sounds the snare's wires, and after a preset change the next kick sounds the
/// preset's; at resonance 0 the wires change nothing.
#[test]
fn the_snare_resonates_with_its_own_wires_before_its_first_hit() {
    let dry = [
        ("kit_resonance", 1.0),
        ("kit_room", 0.0),
        ("kit_overheads", -24.0),
        ("kick_model", 0.0),
        ("snare_model", 0.0),
    ];
    let largest = |a: &[f32], b: &[f32]| {
        a.iter()
            .zip(b)
            .map(|(p, q)| (p - q).abs())
            .fold(0.0, f32::max)
    };
    let first_kick = |res: f64, wires: f64| {
        let set: Vec<(&str, f64)> = dry
            .iter()
            .copied()
            .chain([("kit_resonance", res), ("snare_wires", wires)])
            .collect();
        let mut e = engine_with(RATE, &set);
        strike(&mut e, Art::Kick, 110, 24_000)
    };
    let wired = largest(&first_kick(1.0, 0.0), &first_kick(1.0, 1.0));
    assert!(
        wired > 1e-6,
        "the first kick does not sound the snare's wires"
    );
    assert_eq!(largest(&first_kick(0.0, 0.0), &first_kick(0.0, 1.0)), 0.0);

    let preset = SPEC
        .presets()
        .iter()
        .position(|p| p.name == "Club Jazz")
        .unwrap();
    let values = SPEC.preset_values(preset).unwrap();
    let wires = SPEC.wire(&ParamId::new("snare_wires")).unwrap() as usize;
    assert!(values[wires] > 0.0);
    let [a, b] = [values[wires], 0.0].map(|w| {
        let mut e = engine_with(RATE, &dry);
        strike(&mut e, Art::Kick, 110, 24_000);
        render(&mut e, 96_000);
        for (wire, value) in values.iter().enumerate() {
            e.set_param(wire, *value);
        }
        for (key, value) in dry {
            e.set_param(SPEC.wire(&ParamId::new(key)).unwrap() as usize, value);
        }
        e.set_param(wires, w);
        strike(&mut e, Art::Kick, 110, 24_000)
    });
    assert!(
        largest(&a, &b) > 1e-6,
        "the kick after the preset ignores its wires"
    );
}

/// A groove over every articulation (the instrument phrase of the other devices plays notes
/// Kessel ignores): kick, snare, hats, a tom fill, ride, crash and clap in one second.
fn kit_phrase() -> Vec<(u32, komponist_processor::EventKind)> {
    let at = |s: f64| komponist_device_core::testing::frames(s, RATE) as u32;
    let on = |key, velocity| komponist_processor::EventKind::NoteOn {
        key,
        velocity,
        channel: 0,
        note_id: komponist_processor::NOTE_ID_NONE,
    };
    vec![
        (0, on(36, 110)),
        (0, on(42, 90)),
        (0, on(49, 100)),
        (at(0.125), on(42, 70)),
        (at(0.25), on(38, 105)),
        (at(0.25), on(46, 85)),
        (at(0.375), on(44, 70)),
        (at(0.375), on(51, 80)),
        (at(0.5), on(48, 100)),
        (at(0.5625), on(45, 100)),
        (at(0.625), on(43, 100)),
        (at(0.6875), on(39, 100)),
        (at(0.75), on(36, 120)),
        (at(0.75), on(53, 90)),
        (at(0.875), on(40, 110)),
    ]
}

#[test]
fn preset_features_match_the_reference() {
    use komponist_device_core::testing::{features, render_processor, window};
    use komponist_processor::Processor;
    let actual = SPEC
        .presets()
        .iter()
        .enumerate()
        .map(|(i, preset)| {
            let values = SPEC.preset_values(i).unwrap();
            let mut p = InternalProcessor::from_dsp(&SPEC, &values, dsp());
            p.activate(RATE, 512).unwrap();
            let out = render_processor(&mut p, RATE, RATE as usize * 2, 512, &kit_phrase());
            let f = features::instrument_measure(
                &out,
                RATE,
                &[
                    ("groove", window(0.0, 1.0, RATE)),
                    ("tail", window(1.0, 2.0, RATE)),
                ],
            );
            assert!(f["groove.peak"] < -1.0, "{}: no headroom", preset.name);
            (preset.name.to_owned(), f)
        })
        .collect();
    features::check(
        env!("CARGO_PKG_NAME"),
        &features::reference(env!("CARGO_MANIFEST_DIR")),
        actual,
    );
}

#[test]
fn every_articulation_leaves_headroom() {
    let peak = |y: &[Vec<f32>; 2]| {
        20.0 * y[0]
            .iter()
            .chain(&y[1])
            .fold(0.0f32, |a, v| a.max(v.abs()))
            .log10()
    };
    for model in [0.0, 1.0, 2.0] {
        let models = ["kick", "snare", "toms", "hats", "ride", "crash"];
        let set: Vec<String> = models.iter().map(|m| format!("{m}_model")).collect();
        let set: Vec<(&str, f64)> = set.iter().map(|k| (k.as_str(), model)).collect();
        for key in (0..128u8).filter(|k| crate::engine::art_of(*k).is_some()) {
            let art = crate::engine::art_of(key).unwrap();
            let mut e = engine_with(RATE, &set);
            e.strike(art, 127);
            let p = peak(&render(&mut e, RATE as usize));
            assert!(p < -1.0, "model {model}: {art:?} peaks at {p:.1} dBFS");
            // The acoustic kick's beater transient is the kit's highest peak (the analog one,
            // nearly a sine, peaks some 12 dB lower at the same loudness).
            if art == Art::Kick && model == 0.0 {
                assert!(p > -9.0, "the kick peaks at {p:.1} dBFS");
            }
        }
    }
}
