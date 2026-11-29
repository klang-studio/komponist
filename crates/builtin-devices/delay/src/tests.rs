//! Tests of the delay (WP-90): delay time free and synced, gliding time and tempo changes, ping-pong
//! and width, the cuts in the loop, feedback that dies out, the generic effect contract, the wire
//! ids and the factory presets' rendered audio.

#![allow(clippy::needless_range_loop)]

use komponist_device_core::InternalProcessor;
use komponist_device_core::testing::{
    Effect, RATE, assert_every_param_on_the_card, assert_processor_does_not_allocate,
    assert_spec_contract, assert_wire_ids, context, features, impulse, max_step, noise, play, rms,
    silence, sine,
};
use komponist_processor::{Processor, StereoIo};

use super::*;

#[cfg(debug_assertions)]
#[global_allocator]
static ALLOC: assert_no_alloc::AllocDisabler = assert_no_alloc::AllocDisabler;

const FX: Effect = Effect::new(&SPEC, dsp);

#[test]
fn the_delay_time_is_exact_free_and_synced() {
    let frames = 60_000;
    let echo_at = |set_list: &[(&str, f64)], bpm: f64| -> (usize, f32) {
        let mut values = SPEC.defaults();
        for (key, value) in set_list {
            values[FX.wire(key)] = FX.snap(key, *value);
        }
        let mut delay = dsp();
        for (i, value) in values.iter().enumerate() {
            delay.set_param(i, *value);
        }
        // Activation snaps the time to the current tempo.
        delay.set_tempo(bpm);
        delay.activate(RATE);
        let mut input = silence(frames);
        input[0][0] = 1.0;
        input[1][0] = 1.0;
        let out = play(&mut *delay, &input, 256, &[]);
        let left = &out[0];
        let at = (0..frames)
            .max_by(|a, b| left[*a].abs().total_cmp(&left[*b].abs()))
            .unwrap();
        (at, left[at])
    };
    let base = [
        ("mix", 1.0),
        ("feedback", 0.0),
        ("ping_pong", 0.0),
        ("width", 1.0),
    ];
    let with = |extra: &[(&'static str, f64)]| [&base[..], extra].concat();
    // Free: 100 ms and 123.4 ms.
    assert_eq!(echo_at(&with(&[("time", 100.0)]), 120.0), (4800, 1.0));
    let (at, v) = echo_at(&with(&[("time", 123.4)]), 120.0);
    assert!((at as i64 - 5923).abs() <= 1 && v > 0.5, "{at} {v}");
    // Sync at 120 BPM: 1/8 = 250 ms, 1/4 = 500 ms, 1/8. = 375 ms, 1/4T = 333.3 ms.
    for (note, ms) in [
        (5.0, 250.0),
        (8.0, 500.0),
        (6.0, 375.0),
        (7.0, 333.333),
        (2.0, 125.0),
    ] {
        let (at, v) = echo_at(&with(&[("sync", 1.0), ("note", note)]), 120.0);
        let want = (ms * 48.0f64).round() as i64;
        assert!(
            (at as i64 - want).abs() <= 1 && v > 0.5,
            "note {note}: {at} vs {want}"
        );
    }
    // Other tempos: 1/4 at 90 BPM = 666.7 ms, at 60 BPM = 1 s.
    for (bpm, ms) in [(90.0, 666.667), (60.0, 1000.0)] {
        let (at, _) = echo_at(&with(&[("sync", 1.0), ("note", 8.0)]), bpm);
        assert!(
            (at as i64 - (ms * 48.0f64).round() as i64).abs() <= 1,
            "{bpm}: {at}"
        );
    }
}

#[test]
fn the_synced_delay_follows_a_tempo_change_by_gliding() {
    let mut d = FX.make(
        RATE,
        &[
            ("sync", 1.0),
            ("note", 8.0),
            ("mix", 1.0),
            ("feedback", 0.0),
            ("ping_pong", 0.0),
        ],
    );
    d.set_tempo(120.0);
    let x = sine(440.0, 0.5, 96_000, RATE);
    let a = play(&mut *d, &x, 256, &[]);
    d.set_tempo(60.0);
    let b = play(&mut *d, &x, 256, &[]);
    // 500 ms now, 1 s afterwards, arriving without a jump.
    let steady = max_step(&a[0][60_000..]);
    assert!(
        max_step(&b[0]) < steady * 1.6,
        "{} vs {steady}",
        max_step(&b[0])
    );
    // After the glide (≤ 1 s at the slew limit) the new time holds: an impulse echoes at 1 s.
    let mut quiet = silence(100_000);
    quiet[0][0] = 1.0;
    let c = play(&mut *d, &quiet, 256, &[]);
    assert!(c[0][48_000].abs() > 0.5, "{}", c[0][48_000]);
}

#[test]
fn a_free_time_change_glides_without_a_click() {
    // No feedback: with it, the repeats at different delays beat against each other and the level
    // moves by itself; a click would still be several times the sine's own step.
    let mut d = FX.make(
        RATE,
        &[
            ("mix", 1.0),
            ("feedback", 0.0),
            ("ping_pong", 1.0),
            ("time", 300.0),
        ],
    );
    let x = sine(1000.0, 0.5, 96_000, RATE);
    let time = FX.wire("time");
    let y = play(
        &mut *d,
        &x,
        256,
        &[(48_000, time, 420.0), (72_000, time, 150.0)],
    );
    let steady = max_step(&y[0][30_000..40_000]).max(max_step(&y[1][30_000..40_000]));
    for c in 0..2 {
        let worst = max_step(&y[c][48_000..]);
        assert!(worst < steady * 1.7, "channel {c}: {worst} vs {steady}");
    }
}

#[test]
fn the_delay_ping_pongs_and_the_width_collapses_to_mono() {
    let t = 4800;
    let set = [
        ("time", 100.0),
        ("mix", 1.0),
        ("feedback", 0.8),
        ("ping_pong", 1.0),
    ];
    let mut d = FX.make(RATE, &set);
    let mut x = silence(20_000);
    x[0][0] = 1.0;
    let y = play(&mut *d, &x, 256, &[]);
    // Left, right, left, right ... and the input is a mono sum (0.5 of a left-only click).
    assert!((y[0][t] - 0.5).abs() < 1e-6 && y[1][t].abs() < 1e-6);
    assert!(y[1][2 * t].abs() > 0.2 && y[0][2 * t].abs() < 1e-6);
    assert!(y[0][3 * t].abs() > 0.1 && y[1][3 * t].abs() < 1e-6);
    // Width 0: both channels carry the same wet signal.
    let mut d = FX.make(RATE, &[&set[..], &[("width", 0.0)]].concat());
    let y = play(&mut *d, &x, 256, &[]);
    assert!(y[0].iter().zip(&y[1]).all(|(a, b)| (a - b).abs() < 1e-6));
    assert!((y[0][t] - 0.25).abs() < 1e-6);
}

#[test]
fn the_cuts_in_the_loop_shape_the_repeats() {
    // A burst of 100 Hz and of 8 kHz; compare the third repeat with the first.
    let repeats = |hz: f32, set_list: &[(&str, f64)]| -> (f32, f32) {
        let base = [
            ("time", 50.0),
            ("mix", 1.0),
            ("feedback", 0.9),
            ("ping_pong", 0.0),
        ];
        let mut d = FX.make(RATE, &[&base[..], set_list].concat());
        let mut x = sine(hz, 0.5, 2400, RATE);
        x[0].resize(30_000, 0.0);
        x[1].resize(30_000, 0.0);
        let y = play(&mut *d, &x, 256, &[]);
        let t = 2400;
        (rms(&y[0][t..2 * t]), rms(&y[0][3 * t..4 * t]))
    };
    let (first, third) = repeats(8000.0, &[("high_cut", 1000.0)]);
    assert!(
        third < first * 0.05,
        "8 kHz through a 1 kHz high cut: {first} -> {third}"
    );
    let (first, third) = repeats(8000.0, &[]);
    assert!(third > first * 0.5, "{first} -> {third}");
    let (first, third) = repeats(100.0, &[("low_cut", 1000.0)]);
    assert!(
        third < first * 0.05,
        "100 Hz through a 1 kHz low cut: {first} -> {third}"
    );
    let (first, third) = repeats(100.0, &[]);
    assert!(third > first * 0.5, "{first} -> {third}");
}

#[test]
fn the_feedback_always_dies_out_and_is_never_nan() {
    let mut d = FX.make(
        RATE,
        &[
            ("time", 20.0),
            ("feedback", 0.95),
            ("mix", 1.0),
            ("ping_pong", 1.0),
        ],
    );
    let _ = play(&mut *d, &noise(4800, 5), 256, &[]);
    let tail = play(&mut *d, &silence(48_000 * 20), 480, &[]);
    assert!(tail[0].iter().chain(&tail[1]).all(|s| s.is_finite()));
    let last = rms(&tail[0][48_000 * 19..]);
    assert!(last < 1e-4, "{last}");
}

#[test]
fn through_the_processor_the_first_tempo_arrives_at_once() {
    let mut values = SPEC.defaults();
    for (key, value) in [
        ("sync", 1.0),
        ("note", 5.0),
        ("mix", 1.0),
        ("feedback", 0.0),
        ("ping_pong", 0.0),
    ] {
        values[FX.wire(key)] = value;
    }
    let mut p = InternalProcessor::from_dsp(&SPEC, &values, dsp());
    let frames = 4096;
    p.activate(RATE, frames).unwrap();
    let mut input = impulse(frames);
    input[1][0] = 0.0;
    let mut out = silence(frames);
    let [ol, or] = &mut out;
    let mut io = StereoIo {
        input: [&input[0], &input[1]],
        output: [ol, or],
    };
    let ctx = context(frames, RATE, 480.0);
    assert_no_alloc::assert_no_alloc(|| p.process(&ctx, &[], &mut io));
    // 1/8 at 480 BPM is 62.5 ms = 3000 frames; the 120 BPM the device started with would give
    // 250 ms. The first tempo is taken at once, so the echo is exactly there.
    assert_eq!(out[0].iter().position(|s| s.abs() > 0.5), Some(3000));
}

#[test]
fn the_wire_ids_match_the_parameter_table() {
    assert_wire_ids(
        &SPEC,
        &[
            ("time", TIME),
            ("feedback", FEEDBACK),
            ("ping_pong", PING_PONG),
            ("mix", MIX),
            ("sync", SYNC),
            ("note", NOTE),
            ("low_cut", LOW_CUT),
            ("high_cut", HIGH_CUT),
            ("width", WIDTH),
        ],
    );
    assert_eq!(SPEC.params().len(), 9, "every parameter has a constant");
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

#[test]
fn activation_checks_the_sample_rate_and_the_delay_keeps_its_time() {
    let mut p = InternalProcessor::from_dsp(&SPEC, &SPEC.defaults(), dsp());
    assert!(p.activate(100.0, 256).is_err());
    p.activate(96_000.0, 256).unwrap();
    assert_eq!(p.sample_rate(), 96_000.0);
    assert_eq!(p.latency(), 0);
    // A different rate keeps the time in milliseconds: the default 375 ms are 36 000 frames at
    // 96 kHz.
    assert_eq!(SPEC.params()[TIME].default, 375.0);
    let mut values = SPEC.defaults();
    values[MIX] = 1.0;
    values[FEEDBACK] = 0.0;
    values[PING_PONG] = 0.0;
    let frames = 40_000;
    let mut p = InternalProcessor::from_dsp(&SPEC, &values, dsp());
    p.activate(96_000.0, frames).unwrap();
    let input = impulse(frames);
    let mut out = silence(frames);
    let [ol, or] = &mut out;
    let mut io = StereoIo {
        input: [&input[0], &input[1]],
        output: [ol, or],
    };
    let ctx = context(frames, 96_000.0, 120.0);
    assert_no_alloc::assert_no_alloc(|| p.process(&ctx, &[], &mut io));
    assert!((out[0][36_000] - 1.0).abs() < 1e-6, "{}", out[0][36_000]);
}

/// A knob turn keeps the loaded preset's name and marks the state changed; turning it back makes
/// it match again.
#[test]
fn a_loaded_preset_is_changed_once_a_value_differs_and_plain_again_when_it_matches() {
    let state = SPEC.preset_state(None, 1).unwrap();
    assert_eq!(SPEC.loaded_preset(Some(&state)), Some((1, false)));
    let original = SPEC.decode_state(Some(&state)).unwrap()[MIX];
    let turned = SPEC.with_value(Some(&state), MIX as u32, 0.9).unwrap();
    assert_eq!(SPEC.loaded_preset(Some(&turned)), Some((1, true)));
    let back = SPEC
        .with_value(Some(&turned), MIX as u32, original)
        .unwrap();
    assert_eq!(SPEC.loaded_preset(Some(&back)), Some((1, false)));
}

#[test]
fn preset_features_match_the_reference() {
    features::check(
        env!("CARGO_PKG_NAME"),
        &features::reference(env!("CARGO_MANIFEST_DIR")),
        FX.preset_features(),
    );
}

/// `cargo test --release -p komponist-delay --lib cpu_ -- --ignored --nocapture`
/// (docs/PERFORMANCE.md).
#[test]
#[ignore = "timing; run in release"]
fn cpu_per_effect() {
    FX.print_cpu(
        "Delay, ping-pong, feedback 0.6",
        &[("feedback", 0.6), ("mix", 0.5)],
    );
}
