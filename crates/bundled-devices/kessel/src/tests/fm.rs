//! FM articulations and the Digital factory kit.

use super::*;

const DRY: [(&str, f64); 3] = [
    ("kit_room", 0.0),
    ("kit_resonance", 0.0),
    ("kit_overheads", -24.0),
];

#[test]
fn fm_articulations_are_distinct_and_the_electronic_clap_is_shared() {
    let patch = |model| {
        let mut set = every_model(model);
        set.extend(DRY);
        engine_with(RATE, &set)
    };
    for key in EVERY_KEY {
        let art = crate::engine::art_of(key).unwrap();
        let analog = strike(&mut patch(1.0), art, 110, 4800);
        let fm = strike(&mut patch(2.0), art, 110, 4800);
        if art == Art::Clap {
            assert_eq!(fm, analog);
        } else {
            assert_ne!(fm, analog, "{art:?}");
        }
    }
    for (a, b) in [
        (Art::Snare, Art::Rimshot),
        (Art::Snare, Art::CrossStick),
        (Art::Open, Art::Closed),
        (Art::Closed, Art::Pedal),
        (Art::Bow, Art::Bell),
        (Art::Tom(0), Art::Tom(1)),
        (Art::Tom(1), Art::Tom(2)),
    ] {
        assert_ne!(
            strike(&mut patch(2.0), a, 110, 4800),
            strike(&mut patch(2.0), b, 110, 4800),
            "{a:?} and {b:?}"
        );
    }
}

#[test]
fn closing_the_fm_hat_damps_its_open_tail_in_each_model() {
    let index = SPEC.wire(&ParamId::new("hats_model")).unwrap() as usize;
    for model in [0.0, 1.0, 2.0] {
        let mut set = Vec::from(DRY);
        set.push(("hats_model", 2.0));
        let mut ringing = engine_with(RATE, &set);
        let mut closed_only = engine_with(RATE, &set);
        let tail = strike(&mut ringing, Art::Open, 110, 9600);
        for engine in [&mut ringing, &mut closed_only] {
            engine.set_param(index, model);
        }
        let mixed = strike(&mut ringing, Art::Closed, 1, 4800);
        let closed = strike(&mut closed_only, Art::Closed, 1, 4800);
        let residual: Vec<_> = mixed[2640..3120]
            .iter()
            .zip(&closed[2640..3120])
            .map(|(mixed, closed)| mixed - closed)
            .collect();
        let before = rms(&tail[9120..]);
        let after = rms(&residual);
        assert!(after <= before * 0.01, "model {model}: {before} → {after}");
    }
}

#[test]
fn digital_factory_state_selects_fm_and_preserves_its_part_settings() {
    let index = SPEC
        .presets()
        .iter()
        .position(|p| p.name == "Digital")
        .unwrap();
    let values = SPEC.preset_values(index).unwrap();
    let state = SPEC.preset_state(None, index).unwrap();
    assert_eq!(SPEC.decode_state(Some(&state)).unwrap(), values);
    assert_eq!(SPEC.loaded_preset(Some(&state)), Some((index, false)));
    for (key, expected) in every_model(2.0).into_iter().chain([
        ("kick_fm_index", 3.2),
        ("snare_fm_noise", 0.65),
        ("hats_fm_feedback", 0.75),
        ("ride_fm_bell", 0.65),
    ]) {
        let wire = SPEC.wire(&ParamId::new(key)).unwrap() as usize;
        assert_eq!(values[wire], expected, "{key}");
    }
}

#[test]
fn the_cymbal_ratio_control_is_audible_at_both_ends_of_its_range() {
    for (part, art) in [
        ("hats", Art::Open),
        ("ride", Art::Bow),
        ("crash", Art::Crash),
    ] {
        let model = format!("{part}_model");
        let ratio = format!("{part}_fm_ratio");
        let mut set = Vec::from(DRY);
        set.push((&model, 2.0));
        set.push((&ratio, 0.5));
        assert!(differs(&set, (&ratio, 4.0), art) > 1e-3, "{part}");
    }
}
