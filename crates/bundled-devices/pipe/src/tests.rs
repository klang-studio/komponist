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
            "Chapel"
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
