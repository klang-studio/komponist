use super::*;
use assert_no_alloc::assert_no_alloc;
use komponist_model::{Meter, Tick, TickRange};
use komponist_processor::TransportInfo;

#[cfg(debug_assertions)]
#[global_allocator]
static ALLOC: assert_no_alloc::AllocDisabler = assert_no_alloc::AllocDisabler;

fn event(offset: u32, kind: EventKind) -> Event {
    Event { offset, kind }
}
fn on(key: u8, id: u32) -> EventKind {
    EventKind::NoteOn {
        channel: 0,
        key,
        velocity: 103,
        note_id: id,
    }
}
fn off(key: u8, id: u32) -> EventKind {
    EventKind::NoteOff {
        channel: 0,
        key,
        note_id: id,
    }
}
fn cc(n: u8, v: u8) -> EventKind {
    EventKind::Midi([0xb0, n, v])
}
fn context(frames: usize, rate: f32) -> ProcessContext {
    ProcessContext {
        frames: frames as u32,
        sample_rate: rate,
        offline: false,
        deadline: None,
        transport: TransportInfo {
            playing: true,
            recording: false,
            looping: false,
            tempo_bpm: 120.,
            meter: Meter::FOUR_FOUR,
            position_ticks: 0.,
            loop_range: TickRange::new(Tick::ZERO, Tick::ZERO),
        },
    }
}
fn play(p: &mut ForteProcessor, len: usize, events: &[Event]) -> Vec<f32> {
    let ctx = context(len, p.rate as f32);
    let input = vec![0.9; len];
    let mut left = vec![f32::NAN; len];
    let mut right = vec![f32::NAN; len];
    let mut io = StereoIo {
        input: [&input, &input],
        output: [&mut left, &mut right],
    };
    assert_eq!(
        assert_no_alloc(|| p.process(&ctx, events, &mut io)),
        ProcessStatus::Continue
    );
    assert_eq!(left, right);
    assert!(left.iter().all(|v| v.abs() <= 1.));
    left
}

#[test]
fn approved_pickups_at_48_khz() {
    // A3, velocity 103, 250 ms gate. Samples of the approved sound (electric
    // review and Reed calibration, internal notes), with the fixed processor
    // gain. The first probe sits past the decimator's 16-frame delay.
    for (patch, reference) in [
        (
            Patch {
                hardness: 0.94,
                wood: 1.,
                ..Patch::default()
            },
            [
                0.18681352,
                -0.010939909,
                -0.1535522,
                -0.009694728,
                -0.017490758,
                0.10908561,
                -0.116117254,
                0.061876953,
            ],
        ),
        (
            Patch {
                model: Model::Reed,
                distance: 0.44,
                position: 0.36,
                ..Patch::default()
            },
            [
                0.039978564,
                0.1936319,
                -0.08118998,
                0.06296166,
                0.06845343,
                0.010733019,
                -0.0053532305,
                -0.055761665,
            ],
        ),
    ] {
        let mut p = ForteProcessor::new(patch);
        let y = play(
            &mut p,
            32000,
            &[event(0, on(57, 1)), event(12000, off(57, 1))],
        );
        for (i, want) in [28, 69, 137, 629, 1382, 3750, 11906, 12900]
            .into_iter()
            .zip(reference)
        {
            assert!(
                (y[i] - want).abs() < 2e-6,
                "{:?} at {i}: {} vs {want}",
                patch.model,
                y[i]
            );
        }
    }
}

#[test]
fn offsets_and_output_do_not_depend_on_block_size() {
    let events = [
        event(7, on(48, 1)),
        event(42, cc(64, 127)),
        event(81, off(48, 1)),
        event(128, on(48, 2)),
        event(
            130,
            EventKind::Param {
                id: param::MODEL,
                value: 1.,
            },
        ),
        event(130, on(55, 3)),
        event(232, off(48, 2)),
        event(333, cc(64, 0)),
        event(1023, EventKind::AllNotesOff),
    ];
    let expected = play(&mut ForteProcessor::default(), 24000, &events);
    assert!(expected[..7].iter().all(|&x| x == 0.));
    assert!(expected[7..128].iter().any(|&x| x != 0.));
    for size in [63, 128, 511] {
        let mut p = ForteProcessor::default();
        p.activate(48000., size).unwrap();
        let mut actual = vec![];
        while actual.len() < expected.len() {
            let start = actual.len();
            let end = (start + size).min(expected.len());
            let local: Vec<_> = events
                .iter()
                .filter(|e| (start..end).contains(&(e.offset as usize)))
                .map(|e| event(e.offset - start as u32, e.kind))
                .collect();
            actual.extend(play(&mut p, end - start, &local));
        }
        assert_eq!(actual, expected);
        assert_eq!(p.active_voices(), 0);
    }
}

#[test]
fn pedal_latches_only_released_keys_on_its_channel() {
    let mut p = ForteProcessor::default();
    let other = EventKind::NoteOn {
        key: 60,
        channel: 1,
        note_id: 2,
        velocity: 80,
    };
    let other_off = EventKind::NoteOff {
        key: 60,
        channel: 1,
        note_id: 2,
    };
    let y = play(
        &mut p,
        22000,
        &[
            event(0, on(60, 1)),
            event(0, other),
            event(40, cc(64, 64)),
            event(400, off(60, 1)),
            event(400, other_off),
        ],
    );
    assert!(y[21000..].iter().any(|x| x.abs() > 0.001));
    assert_eq!(p.active_voices(), 1);
    assert_eq!(p.keys[0].channel, 0);
    play(&mut p, 22000, &[event(0, on(62, 3)), event(8, cc(64, 63))]);
    assert_eq!(p.active_voices(), 1);
    assert_eq!(p.keys[0].key, 62);
    play(
        &mut p,
        22000,
        &[event(0, cc(64, 127)), event(8, cc(123, 0))],
    );
    assert_eq!(p.active_voices(), 0);
    assert!(!p.pedals[0]);
}

#[test]
fn restrike_preserves_motion_and_supersedes_the_previous_id() {
    for model in [Model::Tine, Model::Reed] {
        let mut p = ForteProcessor::new(Patch {
            model,
            ..Patch::default()
        });
        let before = play(
            &mut p,
            2400,
            &[event(0, on(57, 1)), event(2200, off(57, 1))],
        );
        let after = play(&mut p, 24000, &[event(0, on(57, 2)), event(1, off(57, 1))]);
        assert!((before[2399] - after[0]).abs() < 0.03);
        assert!(after[0].abs() > 0.001);
        assert_eq!(p.active_voices(), 1);
        assert!(after[23000..].iter().any(|x| x.abs() > 0.01));
        play(&mut p, 22000, &[event(0, off(57, 2))]);
        assert_eq!(p.active_voices(), 0);
    }
}

#[test]
fn stealing_prefers_damped_then_pedal_then_oldest_and_stays_bounded() {
    let mut p = ForteProcessor::default();
    let mut events: Vec<_> = (0..64).map(|k| event(0, on(k, NOTE_ID_NONE))).collect();
    events.extend([
        event(50, off(42, NOTE_ID_NONE)),
        event(51, cc(64, 127)),
        event(52, off(40, NOTE_ID_NONE)),
    ]);
    play(&mut p, 128, &events);
    for (new, stolen) in [(64, 42), (65, 40), (66, 0)] {
        play(&mut p, 128, &[event(0, on(new, NOTE_ID_NONE))]);
        assert_eq!(p.active_voices(), POLYPHONY);
        assert!(!p.keys.iter().any(|v| v.key == stolen));
    }
    let y = play(&mut p, 128, &[event(15, cc(120, 0))]);
    assert!(y[15..].iter().all(|&v| v == 0.));
    assert_no_alloc(|| p.reset());
    assert_eq!(p.active_voices(), 0);
    assert!(!p.pedals[0]);
}

#[test]
fn activation_reset_and_patch_validation() {
    let mut p = ForteProcessor::default();
    for rate in [f32::NAN, 0., 7999., 384001.] {
        assert!(p.activate(rate, 256).is_err());
    }
    for model in [Model::Tine, Model::Reed] {
        p.replace_patch(Patch {
            model,
            hardness: f64::NAN,
            wood: 1.5,
            distance: -1.,
            position: 1.2,
            ..Patch::default()
        });
        assert_eq!(p.patch().hardness, 0.46);
        assert_eq!(p.patch().wood, 1.);
        assert_eq!(p.patch().distance, 0.);
        for rate in [8000., 44100., 48000., 96000., 192000., 384000.] {
            p.activate(rate, 4096).unwrap();
            assert_eq!(p.active_voices(), 0);
            let out = play(
                &mut p,
                4096,
                &[
                    event(0, on(0, 1)),
                    event(0, on(57, 2)),
                    event(0, on(127, 3)),
                ],
            );
            assert!(out.iter().any(|x| x.abs() > 0.001));
            assert_no_alloc(|| p.reset());
            assert!(play(&mut p, 32, &[]).iter().all(|&x| x == 0.));
            assert_eq!(p.patch().model, model);
        }
    }
}

#[test]
#[ignore = "release performance measurement"]
fn cpu_per_block() {
    use std::{hint::black_box, time::Instant};
    // Idle (no voice: what a silent Forte costs) and 16 or 64 voices of each model.
    for model in [Model::Tine, Model::Reed, Model::Upright] {
        for count in [0, 16, 64] {
            let mut p = ForteProcessor::new(Patch {
                model,
                ..Patch::default()
            });
            let events: Vec<_> = (0..count)
                .map(|k| event(0, on(k + 32, NOTE_ID_NONE)))
                .collect();
            let mut l = [0.; 128];
            let mut r = [0.; 128];
            // The Upright is stereo: no `play`, which checks for the electric models' mono.
            p.render_events(&events, [&mut l, &mut r]);
            let start = Instant::now();
            for _ in 0..750 {
                p.render_events(&[], [&mut l, &mut r]);
                black_box(&l);
            }
            let us = start.elapsed().as_secs_f64() * 1e6 / 750.;
            println!(
                "{model:?}, {count} voices, {us:.1} µs/block ({:.1}% of one core)",
                us * 0.0375
            );
        }
    }
}

#[test]
fn parameter_order_selects_the_model_for_each_strike() {
    use std::num::NonZeroU32;
    let mut p = ForteProcessor::default();
    let events = [
        event(0, on(60, 1)),
        event(
            0,
            EventKind::ParamEdit {
                id: param::MODEL,
                value: 1.,
                serial: NonZeroU32::MIN,
            },
        ),
        event(
            0,
            EventKind::Param {
                id: param::WOOD,
                value: 0.25,
            },
        ),
        event(0, on(61, 2)),
    ];
    assert_no_alloc(|| p.render_events(&events, [&mut [], &mut []]));
    assert_eq!(p.keys[0].model, Model::Tine);
    assert_eq!(p.keys[1].model, Model::Reed);
    assert_eq!(p.patch().wood, 0.25);
    play(&mut p, 128, &[event(0, on(60, 3)), event(1, off(60, 1))]);
    assert_eq!(p.active_voices(), 2);
    assert!(
        p.keys
            .iter()
            .all(|v| v.model == Model::Reed && v.gate == Gate::Held)
    );
}

#[test]
fn offline_and_live_include_the_same_pedal_restrike() {
    for model in [Model::Tine, Model::Reed] {
        let patch = Patch {
            model,
            wood: 0.25,
            ..Patch::default()
        };
        let mut live = ForteProcessor::new(patch);
        let mut offline = ForteProcessor::new(patch);
        let events = [
            event(0, on(62, 1)),
            event(400, cc(64, 127)),
            event(520, off(62, 1)),
            event(880, on(62, 2)),
            event(999, off(62, 2)),
            event(1333, cc(64, 0)),
        ];
        let expected = play(&mut live, 4096, &events);
        let mut ctx = context(4096, 48000.);
        ctx.offline = true;
        let mut l = [0.; 4096];
        let mut r = [0.; 4096];
        let mut io = StereoIo {
            input: [&[0.; 4096]; 2],
            output: [&mut l, &mut r],
        };
        assert_no_alloc(|| offline.process(&ctx, &events, &mut io));
        assert_eq!(&l[..], expected);
        assert_eq!(l, r);
        assert_eq!(live.active_voices(), 1);
        assert!(live.keys[0].gate == Gate::Damped);
    }
}

#[test]
fn preset_features_match_the_reference() {
    use komponist_device_core::{InternalProcessor, testing::features};
    const RATE: f32 = 48000.;
    let actual = SPEC
        .presets()
        .iter()
        .enumerate()
        .map(|(i, preset)| {
            let values = SPEC.preset_values(i).unwrap();
            let mut p = InternalProcessor::from_dsp(&SPEC, &values, crate::dsp());
            p.activate(RATE, 512).unwrap();
            (
                preset.name.to_owned(),
                features::instrument_features(&mut p, RATE),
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
fn the_parameter_indices_name_the_spec_parameters() {
    use crate::param::*;
    let ids: Vec<&str> = SPEC.params().iter().map(|p| p.id.as_str()).collect();
    for (index, id) in [
        (MODEL, "model"),
        (HARDNESS, "hardness"),
        (WOOD, "wood"),
        (DISTANCE, "distance"),
        (POSITION, "position"),
        (CHARACTER, "character"),
        (AGE, "age"),
        (DYNAMICS, "dynamics"),
        (CURVE, "curve"),
        (DECAY, "decay"),
        (BRIGHTNESS, "brightness"),
        (RESONANCE, "resonance"),
        (DAMPER, "damper"),
        (NOISE, "noise"),
        (RELEASE, "release"),
        (DRIVE, "drive"),
        (TONE, "tone"),
        (DEPTH, "depth"),
        (STEREO, "stereo"),
        (RATE, "rate"),
        (VOLUME, "volume"),
        (FELT, "felt"),
        (SPREAD, "spread"),
        (STIFFNESS, "stiffness"),
        (COUPLING, "coupling"),
        (BODY, "body"),
        (WARMTH, "warmth"),
        (WIDTH, "width"),
        (TAIL, "tail"),
    ] {
        assert_eq!(ids[index as usize], id, "parameter {index}");
    }
    assert_eq!(ids.len(), 29, "every parameter has its constant");
}

#[test]
fn the_spec_meets_the_device_contract() {
    // Most parameters sit in the CLAP crate's slider lists and canvas targets, which this layout
    // only places; that crate checks that every parameter is on the card.
    komponist_device_core::testing::assert_spec_contract(&SPEC, 1);
}

#[test]
fn upright_defaults_play_the_calibrated_piano() {
    let calibrated = upright::UprightOptions::default();
    let neutral = Patch::default().upright();
    assert!((neutral.unison_cents - calibrated.unison_cents).abs() < 1e-6);
    assert_eq!(
        neutral,
        upright::UprightOptions {
            gain: UPRIGHT_GAIN,
            unison_cents: neutral.unison_cents,
            ..calibrated
        }
    );
    let mut patch = Patch::default();
    patch.set(param::MODEL, 2.);
    assert_eq!(patch.model, Model::Upright);
    patch.set(param::MODEL, 1.);
    assert_eq!(patch.model, Model::Reed);
    patch.set(param::FELT, 1.);
    patch.set(param::TAIL, 1.);
    let o = patch.upright();
    assert_eq!((o.felt, o.tail), (1., 2. * calibrated.tail));
}

fn stereo(p: &mut ForteProcessor, len: usize, events: &[Event]) -> (Vec<f32>, Vec<f32>) {
    let ctx = context(len, p.rate as f32);
    let input = vec![0.; len];
    let (mut left, mut right) = (vec![f32::NAN; len], vec![f32::NAN; len]);
    let mut io = StereoIo {
        input: [&input, &input],
        output: [&mut left, &mut right],
    };
    assert_no_alloc(|| p.process(&ctx, events, &mut io));
    (left, right)
}

#[test]
fn upright_strikes_latch_their_model_and_respect_channels_and_ids() {
    let mut p = ForteProcessor::new(Patch {
        model: Model::Upright,
        ..Patch::default()
    });
    p.activate(48000., 512).unwrap();
    let (l, r) = stereo(&mut p, 4800, &[event(0, on(48, 7))]);
    assert!(p.keys.is_empty());
    assert_eq!(p.upright.active_voices(), 1);
    assert!(l.iter().chain(&r).all(|x| x.is_finite()));
    assert!(l.iter().any(|x| x.abs() > 1e-3));
    assert_ne!(l, r, "the upright is stereo");
    // A model change only affects new strikes; the upright tail rings on.
    let (l, _) = stereo(
        &mut p,
        2400,
        &[
            event(
                0,
                EventKind::Param {
                    id: param::MODEL,
                    value: 0.,
                },
            ),
            event(0, on(60, 8)),
        ],
    );
    assert_eq!((p.keys.len(), p.upright.active_voices()), (1, 1));
    assert!(l.iter().all(|x| x.is_finite()));
    // A release for another note ID or channel leaves the key held.
    stereo(&mut p, 64, &[event(0, off(48, 9))]);
    assert!(p.upright.state().held);
    stereo(
        &mut p,
        64,
        &[event(
            0,
            EventKind::NoteOff {
                channel: 1,
                key: 48,
                note_id: NOTE_ID_NONE,
            },
        )],
    );
    assert!(p.upright.state().held);
    // The pedal on channel 0 keeps the released string open.
    stereo(&mut p, 64, &[event(0, cc(64, 127)), event(1, off(48, 7))]);
    let state = p.upright.state();
    assert!(!state.held && state.open && state.pedal && state.key == 48);
    stereo(&mut p, 64, &[event(0, cc(64, 0))]);
    assert!(!p.upright.state().open);
    stereo(&mut p, 64, &[event(0, cc(120, 0))]);
    stereo(&mut p, 512, &[]);
    assert_eq!(p.active_voices(), 0, "all sound off silences both engines");
}

#[test]
#[ignore = "same-machine DSP comparison"]
fn dsp_baseline() {
    use komponist_device_core::testing::{Effect, baseline};
    let device = Effect::new(&crate::SPEC, crate::dsp);
    baseline::report(device, "Stage", &[48, 55, 64, 69]);
    baseline::report(device, "Upright", &[48, 55, 64, 69]);
}

#[test]
fn instrument_output_level() {
    komponist_device_core::testing::assert_instrument_level(&crate::SPEC, crate::dsp, "Velvet");
}
