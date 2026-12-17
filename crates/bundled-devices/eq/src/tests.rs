//! Tests of the EQ (WP-90, WP-92): the response against the analytic curve, bit-exact flat
//! bands, parameter changes without discontinuities, the sample tap for the live spectrum (off
//! unless the UI looks and „Analyse“ is on, the EQ's mono output when it runs, no allocation, old
//! projects load with it on), the generic effect contract, the wire ids and the factory presets'
//! rendered audio.

use assert_no_alloc::assert_no_alloc;
use komponist_model::params::ParamId;
use komponist_model::{Meter, Tick, TickRange};
use komponist_processor::{ProcessContext, Processor, SampleTap, StereoIo, TransportInfo};

use std::sync::Arc;

use komponist_device_core::InternalProcessor;
use komponist_device_core::dsp::db_to_gain;
use komponist_device_core::testing::{
    Effect, RATE, assert_processor_does_not_allocate, assert_same, assert_spec_contract,
    assert_wire_ids, features, max_step, noise, play, rms, sine,
};
use komponist_device_dsp::eq_curve;

use super::{ANALYSE, BANDS, OUT, PER_BAND, SPEC, dsp};

const FX: Effect = Effect::new(&SPEC, dsp);

#[cfg(debug_assertions)]
#[global_allocator]
static A: assert_no_alloc::AllocDisabler = assert_no_alloc::AllocDisabler;

const BLOCK: usize = 256;

fn ctx(rate: f32) -> ProcessContext {
    ProcessContext {
        frames: BLOCK as u32,
        sample_rate: rate,
        transport: TransportInfo {
            playing: true,
            recording: false,
            looping: false,
            tempo_bpm: 120.0,
            meter: Meter::FOUR_FOUR,
            position_ticks: 0.0,
            loop_range: TickRange::new(Tick::ZERO, Tick::ZERO),
        },
        offline: false,
        deadline: None,
    }
}

/// An activated EQ, its tap, and a function that runs one block of the stereo ramp
/// (left 0.25, right 0.75) and returns the EQ's output.
fn eq_at(rate: f32, values: &[f64]) -> (InternalProcessor, Arc<SampleTap>) {
    let mut p = InternalProcessor::from_dsp(&SPEC, values, crate::dsp());
    p.activate(rate, BLOCK).unwrap();
    let tap = Arc::clone(p.meter().tap().expect("the EQ has a tap"));
    (p, tap)
}

fn block(p: &mut InternalProcessor, rate: f32) -> [Vec<f32>; 2] {
    let (l, r) = (vec![0.25_f32; BLOCK], vec![0.75_f32; BLOCK]);
    let mut out = [vec![0.0; BLOCK], vec![0.0; BLOCK]];
    let [ol, or] = &mut out;
    let mut io = StereoIo {
        input: [&l, &r],
        output: [ol, or],
    };
    assert_no_alloc(|| p.process(&ctx(rate), &[], &mut io));
    out
}

#[test]
fn analyse_is_the_last_parameter_and_on_by_default() {
    let params = SPEC.params();
    assert_eq!(SPEC.wire(&ParamId::new("analyse")), Some(ANALYSE as u32));
    assert_eq!(ANALYSE, params.len() - 1);
    assert_eq!(params[ANALYSE].default, 1.0);
}

#[test]
fn a_state_saved_before_the_parameter_existed_loads_with_analyse_on() {
    let state = br#"{"params": {"out": -3.0, "b1_freq": 100.0}}"#;
    let values = SPEC.decode_state(Some(state)).unwrap();
    assert_eq!(values[ANALYSE], 1.0);
    assert_eq!(values[0], -3.0);
    let (_p, tap) = eq_at(48_000.0, &values);
    assert_eq!(tap.rate(), 48_000.0);
}

#[test]
fn a_hidden_eq_copies_nothing_and_a_visible_one_taps_its_mono_output() {
    let (mut p, tap) = eq_at(44_100.0, &SPEC.defaults());
    assert_eq!(tap.rate(), 44_100.0);
    for _ in 0..4 {
        block(&mut p, 44_100.0);
    }
    assert_eq!(tap.written(), 0, "no interest, no work");

    tap.want();
    let out = block(&mut p, 44_100.0);
    assert_eq!(tap.written(), BLOCK as u64);
    let mut window = vec![0.0; 64];
    tap.read_latest(&mut window).unwrap();
    for (i, s) in window.iter().enumerate() {
        let i = BLOCK - 64 + i;
        assert_eq!(*s, 0.5 * (out[0][i] + out[1][i]));
    }
}

#[test]
fn analyse_off_stops_the_tap_even_while_the_ui_looks() {
    let mut values = SPEC.defaults();
    values[ANALYSE] = 0.0;
    let (mut p, tap) = eq_at(48_000.0, &values);
    tap.want();
    block(&mut p, 48_000.0);
    assert_eq!(tap.written(), 0);
    assert!(tap.is_wanted(), "the lease is not used up either");
}

/// The band setup of the response test: every type, every band on.
const EQ_BANDS: [(f64, f64, f64, f64); 6] = [
    (eq_curve::LOW_CUT as f64, 80.0, 0.0, 0.71),
    (eq_curve::LOW_SHELF as f64, 200.0, 6.0, 0.71),
    (eq_curve::BELL as f64, 1000.0, 8.0, 2.0),
    (eq_curve::HIGH_SHELF as f64, 5000.0, -5.0, 0.9),
    (eq_curve::HIGH_CUT as f64, 12_000.0, 0.0, 0.71),
    (eq_curve::BELL as f64, 3000.0, -4.0, 1.5),
];

fn eq_with_bands(rate: f32) -> Box<dyn komponist_device_core::Dsp> {
    let mut set_list: Vec<(String, f64)> = Vec::new();
    for (n, (typ, freq, gain, q)) in EQ_BANDS.iter().enumerate() {
        let n = n + 1;
        set_list.push((format!("b{n}_on"), 1.0));
        set_list.push((format!("b{n}_type"), *typ));
        set_list.push((format!("b{n}_freq"), *freq));
        set_list.push((format!("b{n}_gain"), *gain));
        set_list.push((format!("b{n}_q"), *q));
    }
    let refs: Vec<(&str, f64)> = set_list.iter().map(|(k, v)| (k.as_str(), *v)).collect();
    FX.make(rate, &refs)
}

fn eq_expected_db(hz: f64, rate: f64) -> f64 {
    EQ_BANDS
        .iter()
        .map(|(t, f, g, q)| {
            eq_curve::magnitude_db(&eq_curve::coefs(*t, *f, *g, *q, rate), hz, rate)
        })
        .sum()
}

#[test]
fn eq_response_matches_the_analytic_curve_within_a_tenth_of_a_db() {
    for rate in [44_100.0f32, 48_000.0, 96_000.0] {
        for hz in [
            40.0, 80.0, 150.0, 200.0, 400.0, 800.0, 1000.0, 1300.0, 2200.0, 3000.0, 4000.0, 5000.0,
            7000.0, 10_000.0, 12_000.0, 15_000.0,
        ] {
            let mut eq = eq_with_bands(rate);
            let frames = rate as usize;
            let x = sine(hz, 0.1, frames, rate);
            let y = play(&mut *eq, &x, 256, &[]);
            let tail = frames / 2;
            let db = 20.0 * (rms(&y[0][tail..]) / rms(&x[0][tail..])).log10();
            let want = eq_expected_db(f64::from(hz), f64::from(rate)) as f32;
            assert!(
                (db - want).abs() < 0.1,
                "{rate} Hz rate, {hz} Hz: {db:.3} dB, analytic {want:.3} dB"
            );
        }
    }
}

#[test]
fn the_graph_curve_is_the_filters_response() {
    // `graph::eq` samples `eq_curve::band_response_db` at 48 kHz: the sum of the bands equals the
    // analytic response used above.
    for hz in [100.0, 1000.0, 6000.0] {
        let sum: f64 = EQ_BANDS
            .iter()
            .map(|(t, f, g, q)| eq_curve::band_response_db(*t, *f, *g, *q, hz))
            .sum();
        assert!((sum - eq_expected_db(hz, 48_000.0)).abs() < 1e-9);
    }
}

#[test]
fn a_flat_eq_is_bit_exact_and_the_output_gain_settles_exactly() {
    let mut eq = FX.make(RATE, &[]);
    let x = noise(4096, 3);
    let y = play(&mut *eq, &x, 256, &[]);
    assert_same(&y, &x, "flat EQ");
    // The output gain glides to −6 dB and then is an exact factor.
    let y = play(&mut *eq, &x, 100, &[(0, OUT, -6.0)]);
    assert!(y[0].iter().chain(&y[1]).all(|s| s.is_finite()));
    let input = noise(48_000, 4);
    let settled = play(&mut *eq, &input, 256, &[]);
    let n = settled[0].len() - 1;
    assert_eq!(settled[0][n], input[0][n] * db_to_gain(-6.0));
}

/// Runs a 1 kHz sine through the EQ, making `changes` at frame 24 000, and returns the biggest
/// step between samples after the change relative to the biggest step of the sine at the louder
/// of the two steady levels.
fn eq_change_step_ratio(setup: &[(&str, f64)], changes: &[(&str, f64)]) -> f32 {
    let mut eq = FX.make(RATE, setup);
    let x = sine(1000.0, 0.4, 48_000, RATE);
    let changes: Vec<(usize, usize, f64)> = changes
        .iter()
        .map(|(k, v)| (24_000, FX.wire(k), FX.snap(k, *v)))
        .collect();
    let y = play(&mut *eq, &x, 256, &changes);
    let before = max_step(&y[0][12_000..24_000]);
    let after = max_step(&y[0][24_000..]);
    after / before.max(max_step(&y[0][40_000..]))
}

#[test]
fn eq_parameter_changes_make_no_discontinuity() {
    let bell = [
        ("b3_on", 1.0),
        ("b3_type", 2.0),
        ("b3_freq", 1000.0),
        ("b3_gain", 0.0),
        ("b3_q", 2.0),
    ];
    // Gain jump, frequency jump, Q jump, type change, switching on and off.
    type Settings<'a> = Vec<(&'a str, f64)>;
    let cases: Vec<(&str, Settings, Settings)> = vec![
        ("gain", bell.to_vec(), vec![("b3_gain", 12.0)]),
        (
            "gain down",
            [&bell[..3], &[("b3_gain", 12.0), ("b3_q", 2.0)]].concat(),
            vec![("b3_gain", -12.0)],
        ),
        (
            "freq",
            [&bell[..3], &[("b3_gain", 12.0), ("b3_q", 2.0)]].concat(),
            vec![("b3_freq", 4000.0)],
        ),
        (
            "q",
            [&bell[..3], &[("b3_gain", 12.0), ("b3_q", 0.5)]].concat(),
            vec![("b3_q", 12.0)],
        ),
        (
            "type",
            [&bell[..3], &[("b3_gain", 9.0), ("b3_q", 1.0)]].concat(),
            vec![("b3_type", 3.0)],
        ),
        (
            "cut type",
            [&bell[..3], &[("b3_gain", 0.0), ("b3_q", 1.0)]].concat(),
            vec![("b3_type", 0.0), ("b3_freq", 900.0)],
        ),
        (
            "off",
            [&bell[..3], &[("b3_gain", 12.0), ("b3_q", 1.0)]].concat(),
            vec![("b3_on", 0.0)],
        ),
        (
            "on",
            [("b3_on", 0.0), ("b3_gain", 12.0), ("b3_freq", 1000.0)].to_vec(),
            vec![("b3_on", 1.0)],
        ),
        ("out gain", vec![], vec![("out", 12.0)]),
    ];
    for (name, setup, changes) in cases {
        let ratio = eq_change_step_ratio(&setup, &changes);
        assert!(ratio < 1.15, "{name}: step ratio {ratio}");
    }
}

#[test]
fn the_wire_ids_match_the_parameter_table() {
    let keys: Vec<(String, usize)> = (0..BANDS)
        .flat_map(|band| {
            ["on", "type", "freq", "gain", "q"]
                .into_iter()
                .enumerate()
                .map(move |(field, what)| {
                    (format!("b{}_{what}", band + 1), 1 + band * PER_BAND + field)
                })
        })
        .chain([("out".into(), OUT), ("analyse".into(), ANALYSE)])
        .collect();
    let keys: Vec<(&str, usize)> = keys.iter().map(|(k, w)| (k.as_str(), *w)).collect();
    assert_wire_ids(&SPEC, &keys);
    assert_eq!(
        keys.len(),
        SPEC.params().len(),
        "every parameter is covered"
    );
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
    // All six bands at +24 dB on top of each other are +144 dB at 20 kHz: finite is the bar.
    FX.assert_extremes_bounded(1e12);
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
    assert_spec_contract(&SPEC, BANDS);
    assert!((3..=6).contains(&SPEC.presets().len()), "the starter set");
}

#[test]
fn processing_and_reset_do_not_allocate() {
    assert_processor_does_not_allocate(&SPEC, |values| {
        InternalProcessor::from_dsp(&SPEC, values, dsp())
    });
}

/// A changed value survives the state; a missing id gets its default, an unknown one is ignored, a
/// value outside the range is clamped, a stepped one snapped; an unreadable state is refused, so
/// the stored bytes are not overwritten with defaults.
#[test]
fn the_state_tolerates_missing_unknown_and_wild_values() {
    let freq = SPEC.wire(&ParamId::new("b3_freq")).unwrap() as usize;
    let on = SPEC.wire(&ParamId::new("b6_on")).unwrap() as usize;
    let mut values = SPEC.defaults();
    values[freq] = 1234.0;
    let state = SPEC.encode_state(&values);
    assert_eq!(SPEC.decode_state(Some(&state)).unwrap()[freq], 1234.0);
    let loaded = SPEC
        .decode_state(Some(
            br#"{"params": {"b3_freq": 99999, "b6_on": 0.7, "gone": 1}}"#,
        ))
        .unwrap();
    assert_eq!(loaded[freq], 20_000.0);
    assert_eq!(loaded[on], 1.0);
    assert_eq!(loaded[0], SPEC.defaults()[0]);
    assert!(SPEC.decode_state(Some(b"{\"params\": ")).is_err());
    assert!(SPEC.decode_state(Some(b"[1]")).is_err());
    assert!(SPEC.decode_state(Some(b"{}")).is_err());
    // `with_value` edits one value and snaps it.
    let state = SPEC.with_value(None, freq as u32, 500.0).unwrap();
    assert_eq!(SPEC.decode_state(Some(&state)).unwrap()[freq], 500.0);
    let state = SPEC.with_value(Some(&state), on as u32, 0.2).unwrap();
    let values = SPEC.decode_state(Some(&state)).unwrap();
    assert_eq!((values[freq], values[on]), (500.0, 0.0));
    assert_eq!(SPEC.with_value(None, 999, 1.0), None);
    // A state without `params` (sample links only) counts as the defaults plus the change …
    let state = SPEC
        .with_value(Some(br#"{"samples":{}}"#), freq as u32, 700.0)
        .unwrap();
    assert_eq!(SPEC.decode_state(Some(&state)).unwrap()[freq], 700.0);
    // … but an unreadable one is refused.
    for bad in [&b"junk"[..], b"[1]", br#"{"params": 3, "future": true}"#] {
        assert!(SPEC.state_error(Some(bad)).is_some());
        assert_eq!(SPEC.with_value(Some(bad), freq as u32, 700.0), None);
    }
    assert!(SPEC.state_error(None).is_none() && SPEC.state_error(Some(b"{}")).is_none());
}

/// A device that does not reduce feeds its meter its own peaks and 0 dB of reduction, and its gain
/// reduction bar keeps the default range of 24 dB.
#[test]
fn the_meter_feed_reports_the_peaks_and_no_reduction() {
    let mut p = InternalProcessor::from_dsp(&SPEC, &SPEC.defaults(), dsp());
    p.activate(RATE, BLOCK).unwrap();
    let meter = p.meter();
    assert_eq!(meter.gr_range_db(), 24.0);
    let _ = block(&mut p, RATE);
    let (input, reduction, _) = meter.take();
    assert_eq!((input, reduction), (0.75, 0.0));
}

#[test]
fn preset_features_match_the_reference() {
    features::check(
        env!("CARGO_PKG_NAME"),
        &features::reference(env!("CARGO_MANIFEST_DIR")),
        FX.preset_features(),
    );
}

/// `cargo test --release -p komponist-eq --lib cpu_ -- --ignored --nocapture`
/// (docs/PERFORMANCE.md).
#[test]
#[ignore = "timing; run in release"]
fn cpu_per_effect() {
    let all: Vec<(String, f64)> = (1..=6)
        .flat_map(|n| {
            [
                (format!("b{n}_on"), 1.0),
                (format!("b{n}_type"), [0.0, 1.0, 2.0, 2.0, 3.0, 4.0][n - 1]),
                (format!("b{n}_gain"), 6.0),
                (format!("b{n}_freq"), 100.0 * 3.0f64.powi(n as i32)),
            ]
        })
        .collect();
    let all: Vec<(&str, f64)> = all.iter().map(|(k, v)| (k.as_str(), *v)).collect();
    FX.print_cpu("EQ, 6 bands active", &all);
}
