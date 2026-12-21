use assert_no_alloc::assert_no_alloc;
use komponist_device_core::{
    InternalProcessor,
    testing::{assert_every_param_on_the_card, assert_spec_contract, features},
};
use komponist_model::params::ParamId;
use komponist_processor::Processor;

use crate::{Dsp, Pipe, SPEC, device, dsp};

#[cfg(debug_assertions)]
#[global_allocator]
static ALLOCATOR: assert_no_alloc::AllocDisabler = assert_no_alloc::AllocDisabler;

fn set(organ: &mut dyn Dsp, id: &str, value: f64) {
    organ.set_param(SPEC.wire(&ParamId::new(id)).unwrap() as usize, value);
}

fn render(organ: &mut dyn Dsp) -> [f32; 512] {
    let (mut l, mut r) = ([0.0; 512], [0.0; 512]);
    organ.process([&[]; 2], [&mut l, &mut r]);
    l
}

fn peak(samples: [f32; 512]) -> f32 {
    samples
        .into_iter()
        .fold(0.0, |peak, sample| peak.max(sample.abs()))
}

#[test]
fn bilingual_spec_layout_and_presets_keep_their_contract() {
    use komponist_i18n::Lang;
    let first_label = |lang| SPEC.params_in(lang)[0].name.as_str();
    assert_eq!(first_label(Lang::De), "Modell");
    assert_eq!(first_label(Lang::En), "Model");
    assert_spec_contract(&SPEC, 1);
    assert_every_param_on_the_card(&SPEC);
    assert_eq!(
        SPEC.presets()
            .iter()
            .map(|preset| preset.name)
            .collect::<Vec<_>>(),
        [
            "Gospel",
            "Jazz Trio",
            "Full Bars",
            "Sixties",
            "Plenum",
            "Flute Choir",
            "Cornet",
            "Trumpet Solo",
            "Chapel",
            "Musette",
            "Tango",
            "Harmonium"
        ]
    );
}

#[test]
fn private_parameter_ids_keep_reserved_blocks() {
    for (author_id, block) in [
        ("model", 0..=31),
        ("touch", 0..=31),
        ("stop_principal_8", 32..=95),
        ("stop_trombone_16", 32..=95),
        ("temperament_key", 32..=95),
        ("acc_register", 96..=159),
        ("acc_build", 96..=159),
        ("drawbar_16", 160..=223),
        ("leakage", 160..=223),
        ("tab_16", 224..=287),
        ("bass_level", 224..=287),
        ("drive", 288..=319),
        ("rotor_off", 288..=319),
    ] {
        let index = SPEC.wire(&ParamId::new(author_id)).unwrap() as usize;
        assert!(block.contains(&(device::wire(index).unwrap() as usize)));
    }
}

#[test]
fn held_notes_follow_drawbars_and_the_split() {
    let mut organ = Pipe::new();
    for (id, value) in [
        ("leakage", 0.0),
        ("rotor_off", 1.0),
        ("drawbar_16", 0.0),
        ("drawbar_5_1_3", 0.0),
        ("drawbar_8", 0.0),
    ] {
        set(&mut organ, id, value);
    }
    organ.note_on(60, 100);
    assert_eq!(peak(render(&mut organ)), 0.0);
    set(&mut organ, "drawbar_8", 8.0);
    assert!(peak(render(&mut organ)) > 0.01);
    set(&mut organ, "split", 36.0); // B4, lower division still sounds on the held key.
    set(&mut organ, "pedal_16", 0.0);
    set(&mut organ, "pedal_8", 0.0);
    for _ in 0..12 {
        render(&mut organ);
    }
    assert!(peak(render(&mut organ)) < 0.000_1);
    organ.note_off(60);
    assert!(peak(render(&mut organ)) < 0.000_1);
}

#[test]
fn all_models_use_only_the_lower_registration_below_the_split() {
    for model in [0.0, 1.0, 2.0] {
        let mut organ = Pipe::new();
        for (id, value) in [
            ("model", model),
            ("rotor_off", 1.0),
            ("leakage", 0.0),
            ("pedal_16", 0.0),
            ("pedal_8", 0.0),
            ("bass_16", 0.0),
            ("bass_8", 0.0),
            ("stop_subbass_16", 0.0),
        ] {
            set(&mut organ, id, value);
        }
        organ.activate(48_000.0);
        organ.note_on(47, 100);
        assert_eq!(peak(render(&mut organ)), 0.0);
        let (id, value) = match model as u8 {
            0 => ("pedal_8", 8.0),
            1 => ("bass_8", 1.0),
            _ => ("stop_octave_bass_8", 1.0),
        };
        set(&mut organ, id, value);
        let max = (0..24).fold(0.0_f32, |max, _| max.max(peak(render(&mut organ))));
        assert!(max > 0.005, "model {model}: {max}");
    }
}

#[test]
fn realtime_controls_and_model_changes_do_not_allocate() {
    let mut organ = Pipe::new();
    let indexes = ["drawbar_4", "rotor_speed", "model", "split", "rotor_off"]
        .map(|id| SPEC.wire(&ParamId::new(id)).unwrap() as usize);
    for rate in [8_000.0, 44_100.0, 48_000.0, 96_000.0, 384_000.0] {
        organ.activate(rate);
        assert_no_alloc(|| {
            organ.note_on(42, 100);
            organ.note_on(60, 100);
            assert!(render(&mut organ).into_iter().all(f32::is_finite));
            for (index, value) in indexes.into_iter().zip([8.0, 2.0, 1.0, 0.0, 1.0]) {
                organ.set_param(index, value);
                assert!(render(&mut organ).into_iter().all(f32::is_finite));
            }
            organ.controller(0, 11, 64);
            organ.controller(0, 1, 0);
            organ.note_off(42);
            organ.note_off(60);
            assert!(render(&mut organ).into_iter().all(f32::is_finite));
            organ.reset();
        });
        set(&mut organ, "model", 0.0);
    }
}

#[test]
fn model_switch_keeps_held_notes_and_latches_the_outgoing_sample() {
    let mut organ = Pipe::new();
    set(&mut organ, "rotor_off", 1.0);
    organ.note_on(64, 100);
    let last = render(&mut organ)[511];
    set(&mut organ, "model", 1.0);
    assert_eq!(render(&mut organ)[0], last);
    for _ in 0..3 {
        render(&mut organ);
    }
    assert!(peak(render(&mut organ)) > 0.01);
    organ.note_off(64);
    for _ in 0..8 {
        render(&mut organ);
    }
    assert!(peak(render(&mut organ)) < 0.001);
}

#[test]
fn preset_features_match_the_reference() {
    const RATE: f32 = 48_000.0;
    let actual = SPEC
        .presets()
        .iter()
        .enumerate()
        .map(|(index, preset)| {
            let values = SPEC.preset_values(index).unwrap();
            let mut processor = InternalProcessor::from_dsp(&SPEC, &values, dsp());
            processor.activate(RATE, 512).unwrap();
            (
                preset.name.to_owned(),
                features::instrument_features(&mut processor, RATE),
            )
        })
        .collect();
    features::check(
        env!("CARGO_PKG_NAME"),
        &features::reference(env!("CARGO_MANIFEST_DIR")),
        actual,
    );
}

#[test]
fn the_model_tail_uses_outgoing_pcm_and_ends_at_twenty_milliseconds() {
    let mut fade = crate::ModelFade::new(8_000.0);
    for i in 0..800 {
        let wave = if i % 2 == 0 { 0.5 } else { -0.5 };
        fade.mix([wave, -wave]);
    }
    assert_no_alloc(|| {
        fade.start();
        assert_eq!(fade.mix([0.0; 2]), [-0.5, 0.5]);
        let interrupted = fade.mix([0.0; 2]);
        assert!(interrupted[0] > 0.0);
        fade.start();
        assert_eq!(fade.mix([0.0; 2]), interrupted);
        for _ in 1..160 {
            fade.mix([0.0; 2]);
        }
        assert_eq!(fade.mix([0.2, 0.3]), [0.2, 0.3]);
    });
}

#[test]
fn live_cc11_and_cc1_reach_the_electric_output_stage() {
    let mut organ = Pipe::new();
    set(&mut organ, "rotor_off", 1.0);
    organ.note_on(60, 127);
    for _ in 0..5 {
        render(&mut organ);
    }
    let full = peak(render(&mut organ));
    organ.controller(0, 11, 0);
    organ.controller(0, 1, 127);
    for _ in 0..10 {
        render(&mut organ);
    }
    assert!(peak(render(&mut organ)) < full / 4.0);
    assert_eq!(organ.rotor_settings().speed, crate::Speed::Fast);
    organ.controller(0, 1, 0);
    assert_eq!(organ.rotor_settings().speed, crate::Speed::Slow);
    set(&mut organ, "rotor_speed", 0.0);
    assert_eq!(organ.rotor_settings().speed, crate::Speed::Stop);
}

fn reed_organ() -> Pipe {
    let mut organ = Pipe::new();
    set(
        &mut organ,
        "model",
        f64::from(device::ACCORDION_MODEL_INDEX),
    );
    set(&mut organ, "acc_key_noise", 0.0);
    set(&mut organ, "acc_breathing", 0.0);
    set(&mut organ, "acc_air", 0.0);
    organ.activate(48_000.0);
    organ
}

fn steady(organ: &mut Pipe) -> [f32; 512] {
    for _ in 0..55 {
        render(organ);
    }
    render(organ)
}

#[test]
fn reed_expression_drives_response_level_and_brightness() {
    fn steady_a(expression: f64) -> [f32; 512] {
        let mut organ = reed_organ();
        set(&mut organ, "expression", expression);
        organ.note_on(69, 100);
        steady(&mut organ)
    }
    fn centroid(samples: [f32; 512]) -> f32 {
        // Windowed magnitudes around the fundamental and its first harmonics.
        let mut sum = 0.0;
        let mut weighted = 0.0;
        for harmonic in 1..=16 {
            let frequency = 440.0 * harmonic as f32;
            let (mut real, mut imag) = (0.0, 0.0);
            for (i, sample) in samples.iter().copied().enumerate() {
                let t = i as f32 * std::f32::consts::TAU;
                let window = 0.5 - 0.5 * (t / 511.0).cos();
                let (sine, cosine) = (t * frequency / 48_000.0).sin_cos();
                real += sample * window * cosine;
                imag += sample * window * sine;
            }
            let magnitude = real.hypot(imag);
            sum += magnitude;
            weighted += frequency * magnitude;
        }
        weighted / sum
    }

    assert_eq!(peak(steady_a(0.10)), 0.0);
    let soft = steady_a(0.31);
    let strong = steady_a(0.62);
    assert!(peak(soft) > 0.001);
    assert!(peak(strong) > peak(soft) * 1.3);
    assert!(centroid(strong) > centroid(soft) * 1.03);
}

#[test]
fn reed_split_routes_to_bass_or_the_lower_harmonium_stops() {
    let mut organ = reed_organ();
    set(&mut organ, "acc_bass_level", 0.0);
    set(&mut organ, "acc_register", 8.0);
    organ.note_on(43, 100);
    assert!(peak(steady(&mut organ)) < 1e-5);

    set(&mut organ, "acc_bass_level", 1.0);
    assert!(peak(steady(&mut organ)) > 0.005);
    set(&mut organ, "acc_bass_level", 0.0);
    set(&mut organ, "acc_build", 1.0);
    assert!(peak(steady(&mut organ)) > 0.005);

    // In the lower division the piccolo setting opens no lower stops.
    set(&mut organ, "acc_register", 2.0);
    for _ in 0..140 {
        render(&mut organ);
    }
    assert!(peak(render(&mut organ)) < 1e-5);
}

#[test]
fn reed_output_is_independent_of_host_block_boundaries() {
    const FRAMES: usize = 3_073;
    let case = || {
        let mut pipe = reed_organ();
        set(&mut pipe, "acc_register", 7.0);
        set(&mut pipe, "acc_reversal", 1.0);
        pipe.activate(48_000.0);
        for note in [36, 48, 55, 60, 64, 69, 72] {
            pipe.note_on(note, 100);
        }
        pipe
    };
    let mut whole = case();
    let mut split = case();

    for held in [true, false] {
        if !held {
            for note in [36, 48, 55, 60, 64, 69, 72] {
                whole.note_off(note);
                split.note_off(note);
            }
        }
        let mut expected = [[0.0; FRAMES]; 2];
        let mut actual = [[0.0; FRAMES]; 2];
        let [left, right] = &mut expected;
        whole.process([&[]; 2], [left, right]);
        let [left, right] = &mut actual;
        for (left, right) in left.chunks_mut(37).zip(right.chunks_mut(37)) {
            split.process([&[]; 2], [left, right]);
        }
        for (expected, actual) in expected.iter().flatten().zip(actual.iter().flatten()) {
            assert_eq!(expected.to_bits(), actual.to_bits());
        }
    }
}

#[test]
fn reed_registration_and_build_changes_while_held_are_realtime_safe() {
    let ids = [
        "acc_register",
        "acc_bass_register",
        "acc_build",
        "acc_reversal",
        "temperament",
        "temperament_key",
        "split",
        "model",
    ];
    let indexes = ids.map(|id| SPEC.wire(&ParamId::new(id)).unwrap() as usize);
    let mut organ = reed_organ();
    for rate in [8_000.0, 44_100.0, 48_000.0, 96_000.0, 384_000.0] {
        set(
            &mut organ,
            "model",
            f64::from(device::ACCORDION_MODEL_INDEX),
        );
        organ.activate(rate);
        set(&mut organ, "acc_register", 7.0);
        assert_no_alloc(|| {
            for note in [43, 55, 60, 67, 69, 72, 96] {
                organ.note_on(note, 100);
            }
            for _ in 0..12 {
                assert!(render(&mut organ).into_iter().all(f32::is_finite));
            }
            for (index, value) in indexes
                .into_iter()
                .zip([8.0, 2.0, 1.0, 1.0, 2.0, 4.0, 0.0, 1.0])
            {
                organ.set_param(index, value);
                for _ in 0..5 {
                    assert!(render(&mut organ).into_iter().all(f32::is_finite));
                }
            }
            organ.all_notes_off();
        });
        set(&mut organ, "acc_build", 0.0);
        set(&mut organ, "split", 13.0);
    }
}

#[test]
fn the_violin_register_renders_the_calibrated_musette_beating() {
    const WINDOW: usize = 512;
    const WINDOWS: usize = 200;
    let mut organ = reed_organ();
    set(&mut organ, "acc_register", 5.0);
    set(&mut organ, "acc_musette", 14.0);
    set(&mut organ, "expression", 0.625);
    organ.note_on(69, 100);
    steady(&mut organ);

    let envelope: [f32; WINDOWS] = std::array::from_fn(|_| {
        (render(&mut organ)
            .into_iter()
            .map(|sample| sample * sample)
            .sum::<f32>()
            / WINDOW as f32)
            .sqrt()
    });
    let mean = envelope.iter().sum::<f32>() / WINDOWS as f32;
    let mut strongest = (0.0, 0.0);
    for step in 0..=120 {
        let frequency = 3.0 + step as f32 * 0.075;
        let increment = std::f32::consts::TAU * frequency * WINDOW as f32 / 48_000.0;
        let (mut real, mut imag) = (0.0, 0.0);
        for (i, sample) in envelope.iter().enumerate() {
            let (sine, cosine) = (increment * i as f32).sin_cos();
            real += (sample - mean) * cosine;
            imag += (sample - mean) * sine;
        }
        let power = real.hypot(imag);
        if power > strongest.1 {
            strongest = (frequency, power);
        }
    }
    assert!(strongest.1 > 0.01, "no rendered beating: {strongest:?}");
    assert!(
        (4.3..=9.0).contains(&strongest.0),
        "unexpected beat frequency: {strongest:?}"
    );
}

#[test]
fn the_acoustic_models_share_tuning_and_switch_held_notes_to_electric_in_realtime() {
    let ids = ["model", "tuning", "temperament", "temperament_key"];
    let [model, tuning, temperament, tonic] =
        ids.map(|id| SPEC.wire(&ParamId::new(id)).unwrap() as usize);
    let mut organ = Pipe::new();
    organ.activate(48_000.0);
    organ.set_param(model, 2.0);
    assert_no_alloc(|| {
        organ.note_on(69, 100);
        organ.set_param(tuning, 432.0);
        organ.set_param(temperament, 2.0);
        organ.set_param(tonic, 2.0);
        let pipes = steady(&mut organ);
        assert!(pipes.iter().all(|sample| sample.is_finite()));
        assert!(peak(pipes) > 0.001);
        assert_eq!(organ.acoustic_tuning.frequency(69), 432.0);
        let harmonic = organ.acoustic_tuning.frequency(66) / organ.acoustic_tuning.frequency(62);
        assert!((harmonic - 1.25).abs() < 1e-5);

        organ.set_param(model, f64::from(device::ACCORDION_MODEL_INDEX));
        let accordion = steady(&mut organ);
        assert!(accordion.iter().all(|sample| sample.is_finite()));
        assert!(peak(accordion) > 0.001);
        assert_eq!(organ.acoustic_tuning.frequency(69), 432.0);

        organ.set_param(model, 0.0);
        let electric = steady(&mut organ);
        assert!(electric.iter().all(|sample| sample.is_finite()));
        assert!(peak(electric) > 0.001);
        organ.note_off(69);
        organ.reset();
    });
}

#[test]
fn pipe_chord_ignores_host_partitions() {
    use komponist_device_core::testing::{Effect, baseline};
    baseline::assert_partition(
        Effect::new(&SPEC, dsp),
        "Plenum",
        &[60, 64, 67, 72],
        44_100.,
        // The unmodified Plenum render differs by 1.94e-7 across host
        // partitions on arm64. Identical partitions still require exact bits.
        5e-7,
    );
}

#[test]
#[ignore = "same-machine DSP comparison in release mode"]
fn dsp_baseline() {
    use komponist_device_core::testing::{Effect, baseline};
    for name in ["Gospel", "Flute Choir", "Trumpet Solo", "Musette"] {
        baseline::report(Effect::new(&SPEC, dsp), name, &[60, 64, 67, 72]);
    }
}

#[test]
fn instrument_output_level() {
    komponist_device_core::testing::assert_instrument_level(&crate::SPEC, crate::dsp, "Gospel");
    komponist_device_core::testing::assert_instrument_level(&crate::SPEC, crate::dsp, "Plenum");
}
