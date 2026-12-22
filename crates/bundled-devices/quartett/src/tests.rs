use super::*;
use assert_no_alloc::assert_no_alloc;

#[cfg(debug_assertions)]
#[global_allocator]
static ALLOCATOR: assert_no_alloc::AllocDisabler = assert_no_alloc::AllocDisabler;

#[test]
fn all_instruments_render_without_heap_activity() {
    for (model, key) in [
        (Model::Violin, 69),
        (Model::Viola, 62),
        (Model::Cello, 50),
        (Model::Bass, 38),
    ] {
        for art in Articulation::SWITCHES {
            let mut voice = Quartett::new(model, art, StringType::Synthetic, false);
            let mut buffer = [[0.; 2]; 128];
            let mut peak = 0_f32;
            assert_no_alloc(|| {
                voice.controller(11, 92);
                voice.note_on(key, 94);
                for i in 0..180 {
                    match i {
                        60 => voice.expression(32, 0.25),
                        80 => voice.controller(64, 127),
                        90 => voice.note_off(key),
                        100 => voice.note_on(key + 2, 30),
                        110 => voice.controller(64, 0),
                        130 => voice.controller(123, 0),
                        _ => {}
                    }
                    voice.process(&mut buffer);
                    for &value in buffer.iter().flatten() {
                        assert!(value.is_finite());
                        peak = peak.max(value.abs());
                    }
                }
            });
            assert!(peak > 1e-6, "{model:?} {art:?}");
        }
    }
}

#[test]
fn block_boundaries_do_not_change_a_chord() {
    let render = |size| {
        let mut voice = Quartett::new(Model::Cello, Articulation::Arco, StringType::Gut, false);
        let mut output = vec![[0.; 2]; 12000];
        assert_no_alloc(|| {
            for key in [36, 43, 50, 57] {
                voice.note_on(key, 80);
                voice.process(&mut []);
            }
            for block in output.chunks_mut(size) {
                voice.process(block);
            }
        });
        output
    };
    let expected = render(256);
    assert!(expected.iter().flatten().any(|v| v.abs() > 1e-6));
    assert_eq!(expected, render(73));
}

#[test]
fn last_dynamics_controller_wins() {
    let render = |first, second| {
        let mut voice = Quartett::new(Model::Violin, Articulation::Arco, StringType::Steel, false);
        let mut output = vec![[0.; 2]; 8000];
        voice.controller(first, 20);
        voice.controller(second, 100);
        voice.note_on(71, 82);
        voice.process(&mut output);
        output
    };
    assert_eq!(render(1, 11), render(11, 1));
}

#[test]
fn reset_replays_the_same_attack_and_silences_all_sound_immediately() {
    for model in [Model::Violin, Model::Bass] {
        let mut q = Quartett::new(model, Articulation::Arco, StringType::Steel, true);
        let mut first = vec![[0.; 2]; 6001];
        let mut next = first.clone();
        assert_no_alloc(|| {
            q.note_on(57, 95);
            q.process(&mut first);
            q.expression(90, -12.);
            q.controller(64, 127);
            q.controller(11, 45);
            q.note_off(57);
            q.process(&mut next);
            q.controller(120, 0);
            q.process(&mut next);
            assert!(next.iter().flatten().all(|&x| x == 0.));
            q.note_on(59, 90);
            q.reset();
            q.note_on(57, 95);
            q.process(&mut next);
        });
        assert!(first.iter().flatten().any(|x| x.abs() > 1e-5));
        assert_eq!(first, next);
    }
}

#[test]
fn pitch_limits_remain_finite_at_both_ends_of_each_instrument() {
    for model in [Model::Violin, Model::Viola, Model::Cello, Model::Bass] {
        let mut q = Quartett::new(model, Articulation::Arco, StringType::Synthetic, false);
        let mut frames = vec![[0.; 2]; 8000];
        let m = instruments::model(model);
        assert_no_alloc(|| {
            for key in [m.lo, m.hi] {
                q.note_on(key, 127);
                for bend in [-f32::MAX, f32::MAX, f32::NAN] {
                    q.expression(255, bend);
                    q.process(&mut frames);
                    assert!(frames.iter().flatten().all(|v| v.is_finite()));
                }
                q.note_off(key);
            }
        });
    }
}

#[test]
fn bilingual_layout_state_and_wire_ids() {
    use komponist_device_core::testing::assert_spec_contract;
    assert_spec_contract(&SPEC, 1);
    // Parameter coverage includes canvas targets and slider rows, tested in the CLAP crate.
    assert_eq!(SPEC.presets().len(), 12);
    let expected = [
        ("model", 0),
        ("volume", 1),
        ("dynamics", 2),
        ("auto_dynamics", 3),
        ("tuning", 4),
        ("players", 5),
        ("width", 6),
        ("articulation", 64),
        ("key_switches", 65),
        ("string_auto", 66),
        ("open_strings", 67),
        ("portamento_threshold", 68),
        ("portamento_time", 69),
        ("bend_range", 70),
        ("vibrato", 71),
        ("vibrato_rate", 72),
        ("vibrato_onset", 73),
        ("tremolo_rate", 74),
        ("tremolo_sync", 75),
        ("spiccato_length", 76),
        ("release", 77),
        ("pressure", 128),
        ("contact_point", 129),
        ("bow_noise", 130),
        ("attack", 131),
        ("strings", 192),
        ("pluck_position", 193),
        ("snap", 194),
        ("mute", 195),
        ("resonance", 196),
        ("wolf", 197),
        ("body", 198),
        ("perspective", 199),
    ];
    for (index, (id, section)) in expected.into_iter().enumerate() {
        assert_eq!(SPEC.params()[index].id.as_str(), id);
        assert_eq!(device::wire(index).unwrap() as u16, section);
    }
}

#[test]
fn internal_processor_does_not_allocate() {
    use komponist_device_core::{InternalProcessor, testing::assert_processor_does_not_allocate};
    assert_processor_does_not_allocate(&SPEC, |values| {
        InternalProcessor::from_dsp(&SPEC, values, dsp())
    });
}

#[test]
fn preset_features_and_block_independence() {
    use komponist_device_core::testing::features;
    let mut synth = dsp();
    synth.activate(48000.);
    let mut measured = Vec::new();
    for (i, preset) in SPEC.presets().iter().enumerate() {
        let values = SPEC.preset_values(i).unwrap();
        for (index, value) in values.iter().copied().enumerate() {
            synth.set_param(index, value);
        }
        let mut render = |block| {
            let mut out = [vec![0.; 24000], vec![0.; 24000]];
            let [l, r] = &mut out;
            // Each model gets a playable note. Cello G3 is the octave touch
            // on its G string for the harmonic preset.
            let key = [69, 62, 55, 38][values[0] as usize];
            assert_no_alloc(|| {
                synth.reset();
                synth.note_on(key, 94);
                for (left, right) in l[..12000]
                    .chunks_mut(block)
                    .zip(r[..12000].chunks_mut(block))
                {
                    synth.process([&[]; 2], [left, right]);
                }
                synth.note_off(key);
                for (left, right) in l[12000..]
                    .chunks_mut(block)
                    .zip(r[12000..].chunks_mut(block))
                {
                    synth.process([&[]; 2], [left, right]);
                }
            });
            out
        };
        let audio = render(256);
        assert!(
            audio.iter().flatten().any(|v| v.abs() > 1e-6),
            "{}",
            preset.name
        );
        assert!(
            audio.iter().flatten().all(|v| v.abs() < 1.),
            "{} overloads the output",
            preset.name
        );
        let other = render(73);
        assert!(audio == other, "{} depends on host block size", preset.name);
        let windows = [
            ("attack", 0..4800),
            ("body", 4800..12000),
            ("release", 12000..24000),
        ];
        measured.push((
            preset.name.to_owned(),
            features::instrument_measure(&audio, 48000., &windows),
        ));
    }
    features::check(
        env!("CARGO_PKG_NAME"),
        &features::reference(env!("CARGO_MANIFEST_DIR")),
        measured,
    );
}

#[test]
fn resampled_ensemble_ignores_host_partitions() {
    use komponist_device_core::testing::{Effect, baseline};
    baseline::assert_partition(
        Effect::new(&SPEC, dsp),
        "Quartet Desk",
        &[43, 50, 57],
        44_100.,
        0.,
    );
}

#[test]
#[ignore = "same-machine DSP comparison in release mode"]
fn dsp_baseline() {
    use komponist_device_core::testing::{Effect, baseline};
    let instrument = Effect::new(&SPEC, dsp);
    baseline::report(instrument, "Violin Solo", &[69, 71]);
    baseline::report(instrument, "Quartet Desk", &[43, 50, 57]);
}

#[test]
fn instrument_output_level() {
    komponist_device_core::testing::assert_instrument_level(
        &crate::SPEC,
        crate::dsp,
        "Violin Solo",
    );
}
