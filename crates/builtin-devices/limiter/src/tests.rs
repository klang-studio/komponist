//! Tests of the limiter (WP-90): the ceiling holds without the final clamp and for any input,
//! lookahead and its latency, the release time constant and the gain-reduction report, gain
//! changes without a click, the generic effect contract, the wire ids and the factory presets'
//! rendered audio.

use komponist_device_core::InternalProcessor;
use komponist_device_core::testing::{
    Effect, RATE, Stereo, assert_every_param_on_the_card, assert_processor_does_not_allocate,
    assert_same, assert_spec_contract, assert_wire_ids, context, features, max_step, noise, peak,
    play, silence, sine,
};
use komponist_processor::{Event, EventKind, Processor, StereoIo};

use super::*;

#[cfg(debug_assertions)]
#[global_allocator]
static ALLOC: assert_no_alloc::AllocDisabler = assert_no_alloc::AllocDisabler;

const FX: Effect = Effect::new(&SPEC, dsp);

/// The attack stage alone keeps every sample under the ceiling: the final clamp only catches
/// rounding (at most one part in a million).
#[test]
fn the_gain_found_by_the_lookahead_needs_no_clamp() {
    for lookahead in [true, false] {
        for release_ms in [10.0, 100.0, 1000.0] {
            let mut l = Limiter {
                rate: INITIAL_RATE,
                gain: Glide::new(1.0),
                glide: 0.0,
                ceiling: db_to_gain(-3.0),
                release_ms,
                release: 0.0,
                lookahead,
                delay: 0,
                lines: [Ring::default(), Ring::default()],
                min: SlidingMin::default(),
                avg: Ring::default(),
                avg_sum: 0.0,
                gr: 1.0,
                deepest: 1.0,
                countdown: 0,
                over: 0.0,
            };
            l.gain.target = db_to_gain(12.0);
            l.allocate();
            // Noise of changing loudness with the odd full-scale click.
            let mut x = noise(48_000, 99);
            for (i, s) in x[0].iter_mut().enumerate() {
                *s *= [0.05, 0.4, 1.5][(i / 3000) % 3];
                if i % 4001 == 0 {
                    *s = 1.0;
                }
            }
            let mut out = silence(48_000);
            let [ol, or] = &mut out;
            l.process([&x[0], &x[1]], [ol, or]);
            assert!(
                l.over < 1e-5,
                "lookahead {lookahead}, release {release_ms}: {} over before the clamp",
                l.over
            );
        }
    }
}

/// A huge finite input times the maximum input gain overflows to Inf; the output stays finite
/// and under the ceiling (#217).
#[test]
fn a_huge_input_at_maximum_gain_stays_finite() {
    for lookahead in [1.0, 0.0] {
        let mut l = dsp();
        l.activate(48_000.0);
        l.set_param(GAIN, 24.0);
        l.set_param(CEILING, -1.0);
        l.set_param(LOOKAHEAD, lookahead);
        let mut x = noise(4096, 7);
        for (i, s) in x[0].iter_mut().enumerate() {
            match i % 5 {
                0 => *s = f32::MAX,
                1 => *s = -f32::MAX,
                2 => *s = f32::NAN,
                3 => *s = f32::INFINITY,
                _ => {}
            }
        }
        x[1] = x[0].clone();
        let out = play(&mut *l, &x, 4096, &[]);
        let ceiling = db_to_gain(-1.0) * 1.000_001;
        for v in out.iter().flatten() {
            assert!(
                v.is_finite() && v.abs() <= ceiling,
                "lookahead {lookahead}: {v}"
            );
        }
    }
}

/// Loud, nasty material: noise, a clipped sweep, full-scale clicks, DC steps.
fn stress(frames: usize) -> Stereo {
    let mut x = noise(frames, 21);
    for channel in &mut x {
        for (i, s) in channel.iter_mut().enumerate() {
            let sweep = (std::f32::consts::TAU * (50.0 + i as f32 * 0.05) * i as f32 / RATE).sin();
            *s = match (i / 4800) % 5 {
                0 => *s * 3.0,
                1 => sweep * 4.0,
                2 if i % 997 == 0 => 8.0,
                3 => 2.5,
                _ => *s * 0.05,
            };
        }
    }
    x[1].rotate_left(13);
    x
}

#[test]
fn the_limiter_never_exceeds_the_ceiling() {
    for lookahead in [1.0, 0.0] {
        for (ceiling, release, gain) in
            [(-0.3, 100.0, 0.0), (-6.0, 10.0, 12.0), (-1.0, 1000.0, 24.0)]
        {
            let mut d = FX.make(
                RATE,
                &[
                    ("ceiling", ceiling),
                    ("release", release),
                    ("gain", gain),
                    ("lookahead", lookahead),
                ],
            );
            let x = stress(48_000 * 3);
            for chunk in [1, 37, 256] {
                d.reset();
                let y = play(&mut *d, &x, chunk, &[]);
                let limit = db_to_gain(ceiling as f32);
                let top = peak(&y[0]).max(peak(&y[1]));
                assert!(
                    top <= limit,
                    "lookahead {lookahead}, ceiling {ceiling}: {top} > {limit}"
                );
                // It limits, it does not mute: the loud parts get through at about the ceiling.
                assert!(top > limit * 0.9);
            }
        }
    }
}

#[test]
fn a_step_to_four_times_the_ceiling_arrives_attenuated_and_under_it() {
    // The gain is down before the loud audio leaves the delay line (that no overs are found
    // without the final clamp is checked above).
    let mut d = FX.make(
        RATE,
        &[("ceiling", -6.0), ("release", 100.0), ("lookahead", 1.0)],
    );
    let ceiling = db_to_gain(-6.0);
    let mut x = silence(4800);
    for channel in &mut x {
        channel[2000..].fill(2.0);
    }
    let y = play(&mut *d, &x, 256, &[]);
    let delay = d.latency() as usize;
    assert!(y[0][2000 + delay - 1] == 0.0);
    assert!(
        (y[0][2000 + delay] - ceiling).abs() < 1e-5,
        "{}",
        y[0][2000 + delay]
    );
    assert!(y[0][2000 + delay..].iter().all(|s| *s <= ceiling));
}

#[test]
fn lookahead_reports_its_delay_as_latency_and_delays_the_audio_by_it() {
    let mut d = FX.make(RATE, &[("lookahead", 1.0), ("ceiling", -0.3)]);
    assert_eq!(d.latency(), 96, "2 ms at 48 kHz");
    let x = noise(2000, 31).map(|c| c.iter().map(|s| s * 0.5).collect::<Vec<f32>>());
    let y = play(&mut *d, &x, 256, &[]);
    assert!(y[0][..96].iter().all(|s| *s == 0.0));
    assert_eq!(
        &y[0][96..],
        &x[0][..2000 - 96],
        "bit-exact copy, 96 frames late"
    );
    let d96 = FX.make(96_000.0, &[("lookahead", 1.0)]);
    assert_eq!(d96.latency(), 192);
    let mut off = FX.make(RATE, &[("lookahead", 0.0)]);
    assert_eq!(off.latency(), 0);
    let y = play(&mut *off, &x, 256, &[]);
    assert_same(&y, &x, "below the ceiling without lookahead");
    // Switching at run time changes the reported latency.
    off.set_param(FX.wire("lookahead"), 1.0);
    assert_eq!(off.latency(), 96);
}

#[test]
fn the_limiter_releases_with_its_time_constant_and_reports_the_gain_reduction() {
    let gain_after = |release: f64, ms_after: f64| -> f32 {
        let mut d = FX.make(
            RATE,
            &[("ceiling", -6.0), ("release", release), ("lookahead", 0.0)],
        );
        let mut x = silence(48_000);
        for channel in &mut x {
            channel[..2400].fill(1.0);
            channel[2400..].fill(0.1);
        }
        let y = play(&mut *d, &x, 256, &[]);
        y[0][2400 + (ms_after * 48.0) as usize] / 0.1
    };
    // Right after the burst the gain is 0.5; one time constant later it has covered 63 % of the
    // way up to 1 (±0.05 for the smoothing of the attack).
    assert!((gain_after(100.0, 1.0) - 0.5).abs() < 0.05);
    let tau = gain_after(100.0, 100.0);
    assert!((tau - (0.5 + 0.5 * 0.632)).abs() < 0.05, "{tau}");
    assert!(gain_after(10.0, 100.0) > 0.99);
    assert!(gain_after(1000.0, 100.0) < 0.6);
    // The gain-reduction hook: about −6 dB for the burst, then back to 0 once released.
    let mut d = FX.make(
        RATE,
        &[("ceiling", -6.0), ("lookahead", 1.0), ("release", 50.0)],
    );
    let mut x = silence(4800);
    x[0][1000] = 1.0;
    x[1][1000] = 1.0;
    let _ = play(&mut *d, &x, 256, &[]);
    let gr = d.take_reduction_db();
    assert!((gr - 6.0).abs() < 0.2, "{gr}");
    let _ = play(&mut *d, &silence(48_000), 256, &[]);
    let _ = d.take_reduction_db();
    let _ = play(&mut *d, &silence(48_000), 256, &[]);
    assert!(d.take_reduction_db() < 0.1);
}

#[test]
fn the_limiter_input_gain_changes_without_a_click() {
    let mut d = FX.make(RATE, &[("ceiling", 0.0), ("lookahead", 1.0), ("gain", 0.0)]);
    let x = sine(1000.0, 0.2, 48_000, RATE);
    let y = play(&mut *d, &x, 256, &[(24_000, FX.wire("gain"), 12.0)]);
    let steady = max_step(&y[0][30_000..40_000]);
    assert!(max_step(&y[0][24_000..]) < steady * 1.05);
}

#[test]
fn through_the_processor_the_latency_arrives() {
    let mut p = InternalProcessor::from_dsp(&SPEC, &SPEC.defaults(), dsp());
    p.activate(RATE, 256).unwrap();
    assert_eq!(p.latency(), 96);
    assert_eq!(p.meter().latency(), 96);
}

#[test]
fn the_wire_ids_match_the_parameter_table() {
    assert_wire_ids(
        &SPEC,
        &[
            ("gain", GAIN),
            ("ceiling", CEILING),
            ("release", RELEASE),
            ("lookahead", LOOKAHEAD),
        ],
    );
    assert_eq!(SPEC.params().len(), 4, "every parameter has a constant");
    assert!(!SPEC.catalog.sidechain);
}

#[test]
fn the_output_does_not_depend_on_how_the_host_splits_the_blocks() {
    FX.assert_block_split_independent();
}

#[test]
fn nan_and_infinity_in_never_come_out_and_do_not_poison_the_state() {
    FX.assert_nan_safe();
}

#[test]
fn extreme_parameter_values_stay_finite_and_bounded() {
    FX.assert_extremes_bounded(1000.0);
}

#[test]
fn sample_rates_from_8_to_192_khz_work() {
    FX.assert_sample_rates_work();
}

#[test]
fn the_tail_never_goes_subnormal() {
    FX.assert_tail_never_subnormal();
}

#[test]
fn the_presets_are_valid_and_play() {
    FX.assert_presets_valid_and_play();
}

#[test]
fn the_spec_meets_the_device_contract() {
    assert_spec_contract(&SPEC, 1);
    assert_every_param_on_the_card(&SPEC);
    assert!((3..=6).contains(&SPEC.presets().len()), "the starter set");
}

#[test]
fn processing_and_reset_do_not_allocate() {
    assert_processor_does_not_allocate(&SPEC, |values| {
        InternalProcessor::from_dsp(&SPEC, values, dsp())
    });
}

const BLOCK: usize = 256;

/// One block of `input` through `p` inside `assert_no_alloc`.
fn run(p: &mut InternalProcessor, events: &[Event], input: &Stereo) -> Stereo {
    let frames = input[0].len();
    let mut out = silence(frames);
    let [ol, or] = &mut out;
    let mut io = StereoIo {
        input: [&input[0], &input[1]],
        output: [ol, or],
    };
    let ctx = context(frames, RATE, 120.0);
    assert_no_alloc::assert_no_alloc(|| p.process(&ctx, events, &mut io));
    out
}

fn limiter() -> InternalProcessor {
    let mut p = InternalProcessor::from_dsp(&SPEC, &SPEC.defaults(), dsp());
    p.activate(RATE, BLOCK).unwrap();
    p
}

#[test]
fn the_meter_feed_reports_input_reduction_and_output_without_allocating() {
    let mut p = limiter();
    let meter = p.meter();
    // Quiet signal: no reduction, the output equals the input.
    let quiet: Stereo = [vec![0.25; BLOCK], vec![0.1; BLOCK]];
    run(&mut p, &[], &quiet);
    assert_eq!(meter.take(), (0.25, 0.0, 0.25));
    // Taken: the next take is empty.
    assert_eq!(meter.take(), (0.0, 0.0, 0.0));
    // Twice the ceiling is about 6 dB over it.
    let ceiling = db_to_gain(-0.3);
    let loud: Stereo = [vec![2.0 * ceiling; BLOCK], vec![0.0; BLOCK]];
    let out = run(&mut p, &[], &loud);
    let (input, reduction, output) = meter.take();
    assert!((input - 2.0 * ceiling).abs() < 1e-6, "{input}");
    assert!((reduction - 6.02).abs() < 0.01, "{reduction}");
    assert!((output - ceiling).abs() < 1e-6 && out[0][0] <= ceiling + 1e-6);
}

/// Typical limiting is 1–6 dB, so the limiter's bar is full at 12 dB (the default is 24 dB).
#[test]
fn the_limiter_meter_is_full_at_12_db() {
    assert_eq!(limiter().meter().gr_range_db(), 12.0);
}

#[test]
fn a_param_that_changes_the_latency_publishes_it_in_the_meter() {
    let mut p = limiter();
    let meter = p.meter();
    let on = meter.latency();
    assert!(on > 0 && on == p.latency());
    let param = |value| Event {
        offset: 0,
        kind: EventKind::Param {
            id: LOOKAHEAD as u32,
            value,
        },
    };
    let silent = silence(BLOCK);
    run(&mut p, &[param(0.0)], &silent);
    assert_eq!(meter.latency(), 0);
    run(&mut p, &[param(1.0)], &silent);
    assert_eq!(meter.latency(), on);
}

#[test]
fn loading_a_preset_keeps_the_other_keys_of_the_state() {
    let old = br#"{"params":{},"links":[1,2]}"#;
    let state = SPEC.preset_state(Some(old), 0).unwrap();
    let json: serde_json::Value = serde_json::from_slice(&state).unwrap();
    assert_eq!(json["links"], serde_json::json!([1, 2]));
    assert_eq!(json["preset"], SPEC.presets()[0].name);
}

#[test]
fn preset_features_match_the_reference() {
    features::check(
        env!("CARGO_PKG_NAME"),
        &features::reference(env!("CARGO_MANIFEST_DIR")),
        FX.preset_features(),
    );
}

/// `cargo test --release -p komponist-limiter --lib cpu_ -- --ignored --nocapture`
/// (docs/PERFORMANCE.md).
#[test]
#[ignore = "timing; run in release"]
fn cpu_per_effect() {
    FX.print_cpu("Limiter, lookahead", &[("gain", 12.0)]);
}
