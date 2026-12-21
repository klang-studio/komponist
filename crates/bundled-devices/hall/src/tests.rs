//! Tests of the reverb (WP-90): the decay time against the decay parameter, damping and the rooms,
//! freeze and „nur Hall“, the level, stereo and width, the generic effect contract, the wire ids
//! and the factory presets' rendered audio.

use komponist_device_core::InternalProcessor;
use komponist_device_core::testing::{
    Effect, RATE, Stereo, assert_every_param_on_the_card, assert_processor_does_not_allocate,
    assert_spec_contract, assert_wire_ids, features, impulse, noise, play, rms,
};

use super::*;

#[cfg(debug_assertions)]
#[global_allocator]
static ALLOC: assert_no_alloc::AllocDisabler = assert_no_alloc::AllocDisabler;

const FX: Effect = Effect::new(&SPEC, dsp);

/// The impulse response with `set` on top of a plain wet setting (no damping, no modulation).
fn hall_ir(set: &[(&str, f64)], seconds: usize) -> Stereo {
    let plain = [
        ("mix", 1.0),
        ("wet_only", 1.0),
        ("damping", 20_000.0),
        ("modulation", 0.0),
    ];
    let mut d = FX.make(RATE, &[&plain[..], set].concat());
    play(&mut *d, &impulse(48_000 * seconds), 256, &[])
}

/// RT60 in seconds from the Schroeder backward integral, extrapolated from −5 … −35 dB.
fn rt60(impulse_response: &[f32], rate: f32) -> f32 {
    let mut energy: Vec<f64> = impulse_response
        .iter()
        .map(|s| f64::from(*s).powi(2))
        .collect();
    for i in (0..energy.len() - 1).rev() {
        energy[i] += energy[i + 1];
    }
    let total = energy[0];
    let db = |i: usize| 10.0 * (energy[i] / total).log10();
    let at = |level: f64| {
        (0..energy.len())
            .find(|i| db(*i) <= level)
            .unwrap_or(energy.len() - 1)
    };
    let (a, b) = (at(-5.0), at(-35.0));
    (b - a) as f32 / rate * 2.0
}

#[test]
fn the_reverb_is_stereo_and_width_zero_is_mono() {
    let wide = hall_ir(&[("width", 1.0)], 2);
    let diff: f32 = wide[0]
        .iter()
        .zip(&wide[1])
        .map(|(a, b)| (a - b).abs())
        .sum();
    assert!(diff > 1.0, "{diff}");
    let mono = hall_ir(&[("width", 0.0)], 2);
    assert!(
        mono[0]
            .iter()
            .zip(&mono[1])
            .all(|(a, b)| (a - b).abs() < 1e-7)
    );
}

#[test]
fn the_reverb_decays_in_the_time_the_decay_parameter_says() {
    for decay in [0.8, 2.0, 4.0] {
        for room in [0.0, 1.0, 2.0] {
            let ir = hall_ir(&[("decay", decay), ("room", room)], 14);
            let t = rt60(&ir[0], RATE);
            let want = decay as f32;
            assert!(
                (t / want - 1.0).abs() < 0.25,
                "decay {decay}, room {room}: RT60 {t:.2} s"
            );
        }
    }
    // The size changes the room, not the decay time.
    for size in [6.0, 28.0, 55.0] {
        let t = rt60(&hall_ir(&[("decay", 2.0), ("size", size)], 10)[0], RATE);
        assert!((t / 2.0 - 1.0).abs() < 0.25, "size {size}: RT60 {t:.2} s");
    }
}

#[test]
fn damping_shortens_the_tail_and_the_rooms_differ_in_their_onset() {
    // The decay of the highs: the second difference of the response (+12 dB/octave) hides the
    // lows, which decay at the decay time whatever the damping.
    let highs = |ir: &[f32]| -> Vec<f32> {
        (2..ir.len())
            .map(|i| ir[i] - 2.0 * ir[i - 1] + ir[i - 2])
            .collect()
    };
    let open = rt60(&highs(&hall_ir(&[("decay", 3.0)], 12)[0]), RATE);
    let dark = rt60(
        &highs(&hall_ir(&[("decay", 3.0), ("damping", 800.0)], 12)[0]),
        RATE,
    );
    assert!(dark < open * 0.5, "{dark} vs {open}");
    // First energy after the pre-delay: Zimmer (small) before Kirche (large).
    let onset = |room: f64| {
        let ir = hall_ir(&[("room", room), ("predelay", 0.0), ("diffusion", 0.0)], 1);
        ir[0].iter().position(|s| s.abs() > 1e-3).unwrap()
    };
    assert!(onset(0.0) < onset(2.0), "{} {}", onset(0.0), onset(2.0));
}

#[test]
fn freeze_holds_the_tail_and_nur_hall_removes_the_dry_signal() {
    let short = [
        ("decay", 0.5),
        ("mix", 1.0),
        ("wet_only", 1.0),
        ("predelay", 0.0),
    ];
    let mut x = noise(48_000, 7);
    x[0].resize(48_000 * 6, 0.0);
    x[1].resize(48_000 * 6, 0.0);
    let mut d = FX.make(RATE, &short);
    let y = play(&mut *d, &x, 256, &[(48_000, FX.wire("freeze"), 1.0)]);
    let at = |s: f64| (s * 48_000.0) as usize;
    let early = rms(&y[0][at(1.3)..at(1.4)]);
    let late = rms(&y[0][at(5.5)..at(5.6)]);
    assert!(early > 1e-3 && late > early * 0.5, "{early} -> {late}");
    // Without freeze the same tail is gone.
    let mut d = FX.make(RATE, &short);
    let y = play(&mut *d, &x, 256, &[]);
    assert!(rms(&y[0][at(5.5)..at(5.6)]) < early * 0.01);
    // Wet only: nothing before the pre-delay; with the dry signal on, the input shows at once.
    let mut d = FX.make(
        RATE,
        &[("predelay", 100.0), ("mix", 0.5), ("wet_only", 1.0)],
    );
    let y = play(&mut *d, &impulse(8000), 256, &[]);
    assert!(y[0][..4700].iter().all(|s| *s == 0.0));
    assert!(y[0][4800..].iter().any(|s| s.abs() > 1e-4));
    let mut d = FX.make(
        RATE,
        &[("predelay", 100.0), ("mix", 0.5), ("wet_only", 0.0)],
    );
    let y = play(&mut *d, &impulse(8000), 256, &[]);
    assert!((y[0][0] - 0.5).abs() < 1e-6);
}

#[test]
fn the_reverb_level_is_in_the_range_of_the_dry_signal() {
    let mut d = FX.make(RATE, &[("mix", 1.0), ("wet_only", 1.0), ("decay", 2.4)]);
    let x = noise(48_000 * 4, 9);
    let y = play(&mut *d, &x, 256, &[]);
    let ratio = rms(&y[0][48_000 * 3..]) / rms(&x[0][48_000 * 3..]);
    assert!(ratio > 0.3 && ratio < 3.0, "wet/dry {ratio}");
}

#[test]
fn the_wire_ids_match_the_parameter_table() {
    assert_wire_ids(
        &SPEC,
        &[
            ("size", SIZE),
            ("decay", DECAY),
            ("predelay", PREDELAY),
            ("damping", DAMPING),
            ("diffusion", DIFFUSION),
            ("width", WIDTH),
            ("modulation", MODULATION),
            ("mix", MIX),
            ("room", ROOM),
            ("freeze", FREEZE),
            ("wet_only", WET_ONLY),
        ],
    );
    assert_eq!(SPEC.params().len(), 11, "every parameter has a constant");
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

/// No state, a state of parameters only, a preset name that does not exist, a name of the wrong
/// type and a broken state name no preset; the parameters still load.
#[test]
fn states_without_a_known_preset_report_none() {
    assert_eq!(SPEC.loaded_preset(None), None);
    let params_only = SPEC.encode_state(&SPEC.defaults());
    assert_eq!(SPEC.loaded_preset(Some(&params_only)), None);
    let gone = br#"{"params":{},"preset":"Gibt es nicht"}"#;
    assert_eq!(SPEC.loaded_preset(Some(gone)), None);
    assert_eq!(SPEC.decode_state(Some(gone)).unwrap(), SPEC.defaults());
    assert_eq!(
        SPEC.loaded_preset(Some(br#"{"params":{},"preset":3}"#)),
        None
    );
    assert_eq!(SPEC.loaded_preset(Some(b"nope")), None);
}

#[test]
fn preset_features_match_the_reference() {
    features::check(
        env!("CARGO_PKG_NAME"),
        &features::reference(env!("CARGO_MANIFEST_DIR")),
        FX.preset_features(),
    );
}

/// `cargo test --release -p komponist-hall --lib cpu_ -- --ignored --nocapture`
/// (docs/PERFORMANCE.md).
#[test]
#[ignore = "timing; run in release"]
fn cpu_per_effect() {
    FX.print_cpu("Hall, defaults", &[]);
    FX.print_cpu(
        "Hall, Kirche, modulation 1",
        &[("room", 2.0), ("modulation", 1.0)],
    );
}

#[test]
#[ignore = "same-machine DSP comparison"]
fn dsp_baseline() {
    use komponist_device_core::testing::{Effect, baseline};
    let device = Effect::new(&crate::SPEC, crate::dsp);
    baseline::report_impulse(device, "Large Hall");
}
