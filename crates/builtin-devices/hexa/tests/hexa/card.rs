//! hexa's parameters (#458): one per patch field in wire-id blocks, every `set` RT-safe, clamped
//! and sanitized, events reach the running patch like the document-side `Field::set`,
//! `param_changes` turns any factory preset into any other, and the layout validates.

use assert_no_alloc::assert_no_alloc;
use hexa_core::{EffectKind, ModSource, ModTarget, Patch, VoiceMode};
use komponist_hexa::device::{
    self, ENV_BASE, EnvField, FILTER_BASE, FX_BASE, Field, Global, LFO_BASE, LfoField, OP_BASE,
    OP_COUNT, OpField, OpParam, ROUTE_BASE, RouteField, WIRE_COUNT, layout, params,
};
use komponist_hexa::{PRESET_COUNT, default_patch, preset_patch};
use komponist_i18n::Lang;
use komponist_model::params::layout::{CellParam, ENV_OP, ENV_VIEW, Half, LFO_VIEW, validate};
use komponist_model::params::{ParamContext, ParamId, resolve};
use komponist_processor::EventKind;

use crate::common::{activated, note_on, play};

fn field(key: &str) -> Field {
    device::param(&ParamId::new(key))
        .unwrap_or_else(|| panic!("no parameter {key}"))
        .field
}

fn set(patch: &mut Patch, key: &str, v: f64) {
    field(key).set(patch, v);
}

#[test]
fn ids_are_unique_wire_ids_round_trip_and_defaults_are_in_range() {
    let params = params();
    assert_eq!(params.len(), WIRE_COUNT);
    assert_eq!(WIRE_COUNT, 507);
    let mut keys: Vec<&str> = params.iter().map(|p| p.info.id.as_str()).collect();
    keys.sort_unstable();
    keys.dedup();
    assert_eq!(keys.len(), params.len());
    for (wire, p) in params.iter().enumerate() {
        assert_eq!(p.wire, wire as u32);
        assert_eq!(Field::from_wire(p.wire), Some(p.field), "{}", p.info.id);
        assert_eq!(p.field.wire(), p.wire);
        let (min, max) = p.info.range();
        assert!((min..=max).contains(&p.info.default), "{}", p.info.id);
        assert_eq!(p.info.snap(p.info.default), p.info.default, "{}", p.info.id);
        assert!(!p.info.format(p.info.default).is_empty());
    }
    assert_eq!(Field::from_wire(WIRE_COUNT as u32), None);
    // Names and texts in both languages; ids, kinds and defaults the same.
    for (de, en) in params.iter().zip(device::params_in(Lang::En)) {
        assert_eq!(de.info.id, en.info.id);
        assert_eq!(de.info.range(), en.info.range());
        assert_eq!(de.info.steps(), en.info.steps());
        assert_eq!(de.info.default, en.info.default);
        assert!(!en.info.name.is_empty() && !de.info.name.is_empty());
    }
}

#[test]
fn wire_ids_come_in_blocks() {
    let key = |wire: u32| Field::from_wire(wire).unwrap().key();
    assert_eq!(key(0), "algorithm");
    assert_eq!(key(1), "feedback");
    assert_eq!(key(OP_BASE - 1), "voice_mode");
    assert_eq!(key(OP_BASE), "op1_pitch_mode");
    assert_eq!(key(OP_BASE + 17), "op1_to2");
    assert_eq!(key(OP_BASE + 21), "op1_to6");
    assert_eq!(key(OP_BASE + OP_COUNT as u32 + 17), "op2_to1");
    assert_eq!(key(OP_BASE + OP_COUNT as u32 + 18), "op2_to3");
    assert_eq!(key(LFO_BASE - 1), "op6_loop");
    assert_eq!(key(LFO_BASE), "lfo1_shape");
    assert_eq!(key(ENV_BASE - 1), "lfo8_amount");
    assert_eq!(key(ENV_BASE), "env1_delay");
    assert_eq!(key(ROUTE_BASE - 1), "env8_loop");
    assert_eq!(key(ROUTE_BASE), "mod1_dst");
    assert_eq!(key(FILTER_BASE - 1), "mod32_amt");
    assert_eq!(key(FILTER_BASE), "filter_type");
    assert_eq!(key(FX_BASE - 1), "filter_analyse");
    assert_eq!(key(FX_BASE), "dist_type");
    assert_eq!(key(WIRE_COUNT as u32 - 1), "fx_level");
    assert_eq!(
        (
            OP_BASE,
            LFO_BASE,
            ENV_BASE,
            ROUTE_BASE,
            FILTER_BASE,
            FX_BASE
        ),
        (10, 202, 258, 338, 466, 473)
    );
    // No operator modulates itself through a depth: its feedback does that.
    assert!(!params().iter().any(|p| p.info.id.as_str() == "op3_to3"));
}

/// A value inside the knob range for `p`, `share` of the way up.
fn inside(p: &device::CardParam, share: f64) -> f64 {
    let (min, max) = p.info.range();
    p.info.snap(min + (max - min) * share)
}

#[test]
fn set_then_get_gives_the_value_keeps_the_patch_sanitized_and_ignores_nan() {
    for preset in [0, 1, 40] {
        let base = preset_patch(preset).unwrap();
        for p in params() {
            for share in [0.0, 0.37, 1.0] {
                let value = inside(p, share);
                let mut patch = base;
                p.field.set(&mut patch, value);
                assert_eq!(
                    patch,
                    patch.sanitized(),
                    "{} = {value} keeps the patch sanitized",
                    p.info.id
                );
                if !p.field.is_derived()
                    && !matches!(p.field, Field::Route(_, RouteField::Src | RouteField::Via))
                {
                    let got = p.field.get(&patch);
                    // Floats go through f32; the "off" end of a delay, hold or fade and a whole
                    // LFO phase are 0.
                    let off = got == 0.0
                        && match p.field {
                            Field::Op(_, OpField::Env(EnvField::Delay | EnvField::Hold))
                            | Field::Env(_, EnvField::Delay | EnvField::Hold)
                            | Field::Lfo(_, LfoField::Delay | LfoField::Fade) => {
                                value == device::TIME_MIN
                            }
                            Field::Lfo(_, LfoField::Phase) => value == 1.0,
                            _ => false,
                        };
                    assert!(
                        off || (got - value).abs() <= 1e-6 * value.abs().max(1.0),
                        "{}: {value} → {got}",
                        p.info.id
                    );
                }
                // Non-finite values are ignored.
                let mut same = patch;
                for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
                    p.field.set(&mut same, bad);
                }
                assert_eq!(same, patch, "{}", p.info.id);
            }
        }
    }
}

#[test]
fn set_clamps_to_the_valid_range() {
    let mut p = default_patch();
    set(&mut p, "volume", 7.0);
    set(&mut p, "op2_ratio", 99.0);
    set(&mut p, "op3_ratio", 0.1);
    set(&mut p, "unison", 40.0);
    set(&mut p, "lfo1_rate", -3.0);
    set(&mut p, "mod1_dst", 1e9);
    set(&mut p, "fx1_pos", -4.0);
    set(&mut p, "voice_mode", 2.6);
    assert_eq!(p.volume, 1.0);
    assert_eq!(p.operators[1].ratio, 32.0);
    // Below the knob, but valid: kept (a patch may hold it).
    assert_eq!(p.operators[2].ratio, 0.1);
    assert_eq!(p.unison, 8);
    assert_eq!(p.lfos[0].rate, hexa_core::lfo::MIN_LFO_RATE);
    assert_eq!(
        p.modulation[0].target,
        device::TARGETS[device::TARGET_COUNT - 1]
    );
    assert_eq!(p.effects.order[0], EffectKind::Distortion);
    assert_eq!(p.voice_mode, VoiceMode::Legato);
    assert_eq!(p, p.sanitized());
}

#[test]
fn every_set_runs_without_allocating() {
    // The test binary aborts on any allocation inside `assert_no_alloc`.
    let fields: Vec<(Field, [f64; 3])> = params()
        .iter()
        .map(|p| (p.field, [inside(p, 0.0), inside(p, 0.6), f64::NAN]))
        .collect();
    let mut patch = preset_patch(1).unwrap();
    assert_no_alloc(|| {
        for (field, values) in &fields {
            for &v in values {
                field.set(&mut patch, v);
                let _ = field.get(&patch);
            }
        }
    });
    assert_eq!(patch, patch.sanitized());
}

#[test]
fn a_parameter_writes_the_patch_field_its_key_names() {
    let mut p = preset_patch(0).unwrap();
    set(&mut p, "op3_ratio", 3.5);
    set(&mut p, "op3_pitch_mode", 1.0);
    set(&mut p, "op3_semitones", -7.0);
    set(&mut p, "op4_level", 0.4);
    set(&mut p, "op5_attack", 2.0);
    set(&mut p, "op6_key_right", -12.0);
    set(&mut p, "op6_key_break", 48.0);
    set(&mut p, "op2_output", 1.0);
    set(&mut p, "op2_loop", 1.0);
    set(&mut p, "op1_hold", device::TIME_MIN);
    set(&mut p, "op1_to4", 0.3);
    set(&mut p, "op1_wave", 2.0);
    set(&mut p, "op1_fm_mode", 4.0);
    set(&mut p, "unison", 4.0);
    set(&mut p, "voice_mode", 1.0);
    set(&mut p, "balance", -0.5);
    set(&mut p, "lfo2_shape", 6.0);
    set(&mut p, "lfo2_key", 0.0);
    set(&mut p, "env3_sustain", 0.25);
    set(&mut p, "filter_type", 1.0);
    set(&mut p, "filter_cutoff", 900.0);
    set(&mut p, "reverb_mix", 0.3);
    set(&mut p, "fx_level", 0.8);
    let o = &p.operators;
    assert_eq!(o[2].ratio, 3.5);
    // The ratio no longer switches the pitch mode: each has its own parameter.
    assert_eq!(o[2].pitch_mode, hexa_core::PitchMode::Semitone);
    assert_eq!(o[2].semitones, -7.0);
    assert_eq!(o[3].level, 0.4);
    assert_eq!(o[4].envelope.attack, 2.0);
    assert_eq!(
        (o[5].key_scaling.right, o[5].key_scaling.break_point),
        (-12.0, 48.0)
    );
    assert!(o[1].output && o[1].envelope.looping);
    assert_eq!(o[0].envelope.hold, 0.0);
    assert_eq!(o[0].depths[3], 0.3);
    assert_eq!(o[0].waveform, hexa_core::Waveform::Sawtooth);
    assert_eq!(o[0].mode, hexa_core::ModulationMode::Ring);
    assert_eq!(
        (p.unison, p.voice_mode, p.balance),
        (4, VoiceMode::Mono, -0.5)
    );
    assert_eq!(p.lfos[1].waveform, hexa_core::LfoWaveform::SmoothRandom);
    assert!(!p.lfos[1].key_sync);
    assert_eq!(p.envelopes[2].sustain, 0.25);
    assert_eq!(
        (p.filters[0].kind, p.filters[0].cutoff),
        (hexa_core::FilterKind::LowPass, 900.0)
    );
    assert_eq!((p.effects.reverb.mix, p.effects.level), (0.3, 0.8));
    // Legato is a mode of its own.
    set(&mut p, "voice_mode", 2.0);
    assert_eq!(p.voice_mode, VoiceMode::Legato);
}

#[test]
fn a_route_field_never_changes_another_one() {
    let mut p = default_patch();
    let lfo1 = device::SOURCES
        .iter()
        .position(|s| *s == ModSource::Lfo(0))
        .unwrap();
    let target = |t: ModTarget| device::TARGETS.iter().position(|x| *x == t).unwrap() as f64;
    set(&mut p, "mod1_src", lfo1 as f64);
    set(&mut p, "mod1_dst", target(ModTarget::OpPitch(0)));
    set(&mut p, "mod1_amt", 0.5);
    let route = p.modulation[0];
    assert_eq!(route.source, ModSource::Lfo(0));
    // Half of the pitch's 48 semitones.
    assert_eq!(route.depth, 24.0);
    assert_eq!(field("mod1_amt").get(&p), 0.5);
    // Another target keeps the share of its largest depth: half of the cutoff's 96 semitones.
    set(&mut p, "mod1_dst", target(ModTarget::Cutoff(0)));
    assert_eq!(p.modulation[0].depth, 48.0);
    assert_eq!(field("mod1_amt").get(&p), 0.5);
    // An LFO may not modulate an LFO: the source stays, the route does nothing (#462, #467: the
    // host would not see a change of `mod1_src`).
    set(&mut p, "mod1_dst", target(ModTarget::LfoRate(1)));
    let route = p.modulation[0];
    assert_eq!(route.source, ModSource::Lfo(0));
    assert!(!route.is_active());
    assert_eq!(field("mod1_amt").get(&p), 0.5);
    assert_eq!(field("mod1_src").get(&p), lfo1 as f64);
    // Back on an operator it modulates again.
    set(&mut p, "mod1_dst", target(ModTarget::OpLevel(2)));
    assert!(p.modulation[0].is_active());
    assert_eq!(p, p.sanitized());
}

/// The matrix's menus (#462): every source and target once, in its parameter's value order, with
/// the texts of the CLAP enumeration, in submenus at most three deep.
#[test]
fn the_value_tables_name_every_source_and_target_in_menus() {
    use komponist_model::params::{ParamKind, Unit};
    for t in Lang::ALL {
        let layout = device::layout_in(t);
        let [sources, targets] = &layout.value_tables[..] else {
            panic!("two value tables");
        };
        for (table, key, count) in [
            (sources, "mod1_src", device::SOURCE_COUNT),
            (sources, "mod32_via", device::SOURCE_COUNT),
            (targets, "mod5_dst", device::TARGET_COUNT),
        ] {
            assert!(table.is_valid(), "{}", table.key);
            assert_eq!(layout.value_table(&ParamId::new(key)), Some(table));
            let info = &device::param_in(t, &ParamId::new(key)).unwrap().info;
            let ParamKind::Enum(names) = &info.kind else {
                panic!("{key} is an enumeration");
            };
            let labels: Vec<_> = table.entries.iter().map(|e| e.label.clone()).collect();
            assert_eq!(&labels, names, "{key} in {t:?}");
            assert_eq!(labels.len(), count);
        }
        let index = |target: ModTarget| device::TARGETS.iter().position(|x| *x == target).unwrap();
        // Op 2 › Hüllkurve › Attack, LFO 1–8 › LFO 3 › Rate.
        let attack = index(ModTarget::OpEnvelope(1, 2));
        let path: Vec<_> = targets
            .path(attack)
            .into_iter()
            .map(|g| targets.groups[g].label.clone())
            .collect();
        assert_eq!(
            path,
            [t.label_hexa_op(2), t.label_hexa_op_envelope().into()]
        );
        assert_eq!(
            targets
                .prefix(attack)
                .map(|p| p.to_owned() + targets.menu_label(attack).unwrap()),
            Some(targets.entries[attack].label.clone()),
            "the full text is the prefix and the menu text"
        );
        let rate = index(ModTarget::LfoRate(2));
        assert_eq!(targets.path(rate).len(), 2);
        let unit = |target| targets.unit(index(target)).map(|u| (u.max, u.unit));
        assert_eq!(unit(ModTarget::Tune), Some((48.0, Unit::Semitones)));
        assert_eq!(unit(ModTarget::Cutoff(0)), Some((96.0, Unit::Semitones)));
        assert_eq!(unit(ModTarget::LfoRate(2)), Some((8.0, Unit::Octaves)));
        assert_eq!(unit(ModTarget::OpLevel(0)), None);
        assert_eq!(targets.menu_label(0), Some(t.choice_hexa_none_menu()));
        let lfo = device::SOURCES
            .iter()
            .position(|s| *s == ModSource::Lfo(4))
            .unwrap();
        assert_eq!(sources.path(lfo), [0]);
        assert!(sources.path(device::SOURCE_COUNT - 1).is_empty());
    }
}

#[test]
fn an_effect_position_swaps_with_the_effect_there() {
    let mut p = default_patch();
    assert_eq!(p.effects.order, EffectKind::ALL);
    // Reverb (fx6) to position 1: distortion takes the reverb's place.
    set(&mut p, "fx6_pos", 1.0);
    assert_eq!(p.effects.order[0], EffectKind::Reverb);
    assert_eq!(p.effects.order[5], EffectKind::Distortion);
    assert_eq!(field("fx6_pos").get(&p), 1.0);
    assert_eq!(field("fx1_pos").get(&p), 6.0);
    assert_eq!(p, p.sanitized());
}

#[test]
fn the_derived_algorithm_and_feedback_write_the_routing() {
    for number in 1..=32 {
        let mut patch = default_patch();
        set(&mut patch, "algorithm", f64::from(number));
        for (op, operator) in patch.operators.iter().enumerate() {
            assert_eq!(
                operator.output,
                device::is_carrier(number as usize, op),
                "algorithm {number}, operator {}",
                op + 1
            );
        }
        // The routing is the operators' `to` parameters.
        let algorithm = &komponist_hexa::algorithms::ALGORITHMS[number as usize - 1];
        for (op, modulates) in algorithm.modulates.iter().enumerate() {
            for to in (0..6).filter(|&to| to != op) {
                let on = field(&format!("op{}_to{}", op + 1, to + 1)).get(&patch) > 0.0;
                assert_eq!(on, modulates & (1 << to) != 0);
            }
        }
    }
    // Feedback goes to the operator with the most; the others with feedback scale along.
    let mut patch = default_patch();
    for op in &mut patch.operators {
        op.feedback = 0.0;
    }
    patch.operators[2].feedback = 0.4;
    patch.operators[4].feedback = 0.2;
    set(&mut patch, "feedback", 0.8);
    assert_eq!(patch.operators[2].feedback, 0.8);
    assert_eq!(patch.operators[4].feedback, 0.4);
    assert_eq!(field("feedback").get(&patch), f64::from(0.8f32));
}

#[test]
fn a_card_event_reaches_the_running_patch_like_the_document_side_set() {
    let patch = preset_patch(1).unwrap();
    let changes: Vec<(&str, f64)> = vec![
        ("op1_ratio", 2.0),
        ("op2_level", 0.3),
        ("op1_decay", 1.5),
        ("op3_key_right", 6.0),
        ("volume", 0.4),
        ("unison", 3.0),
        ("voice_mode", 2.0),
        ("algorithm", 12.0),
        ("mod2_src", 2.0),
        ("lfo2_rate", 3.0),
        ("fx3_pos", 6.0),
    ];
    let mut expected = patch;
    let mut events = Vec::new();
    for (i, (key, v)) in changes.iter().enumerate() {
        let p = device::param(&ParamId::new(*key)).unwrap();
        p.field.set(&mut expected, *v);
        events.push((
            i * 10,
            EventKind::Param {
                id: p.wire,
                value: *v,
            },
        ));
    }
    events.push((200, note_on(60)));
    let mut proc = activated(patch);
    let _ = play(&mut proc, 512, 256, &events);
    assert_eq!(*proc.patch(), expected);
}

/// Plays `changes` into a processor running `from` and returns its patch afterwards.
fn applied(from: Patch, changes: &[(u32, f64)]) -> Patch {
    let events: Vec<_> = changes
        .iter()
        .map(|&(id, value)| (0, EventKind::Param { id, value }))
        .collect();
    let mut proc = activated(from);
    let _ = play(&mut proc, 256, 256, &events);
    *proc.patch()
}

/// `changes` applied with `Field::set` in order.
fn set_all(from: Patch, changes: &[(u32, f64)]) -> Patch {
    let mut patch = from;
    for &(wire, value) in changes {
        Field::from_wire(wire).unwrap().set(&mut patch, value);
    }
    patch
}

#[test]
fn param_changes_turn_every_factory_preset_into_every_other() {
    let presets: Vec<Patch> = (0..PRESET_COUNT)
        .map(|i| preset_patch(i).unwrap().sanitized())
        .collect();
    for (a, from) in presets.iter().enumerate() {
        for (b, to) in presets.iter().enumerate() {
            let changes = device::param_changes(from, to)
                .unwrap_or_else(|| panic!("preset {a} → {b} has no parameter changes"));
            assert_eq!(set_all(*from, &changes), *to, "preset {a} → {b}");
            if a == b {
                assert!(changes.is_empty());
            }
            // The derived controls are never sent.
            assert!(
                changes
                    .iter()
                    .all(|&(wire, _)| !Field::from_wire(wire).unwrap().is_derived())
            );
        }
    }
    // Through the processor too, for a few pairs.
    for (a, b) in [(0, 1), (1, 0), (5, 77), (PRESET_COUNT - 1, 3)] {
        let changes = device::param_changes(&presets[a], &presets[b]).unwrap();
        assert_eq!(applied(presets[a], &changes), presets[b], "{a} → {b}");
    }
}

#[test]
fn param_changes_of_a_knob_turn_is_that_knob() {
    // #19: undo and redo of a knob turn reach a running hexa as one parameter each.
    let init = default_patch().sanitized();
    assert_eq!(device::param_changes(&init, &init), Some(vec![]));
    let mut turned = init;
    let ratio = device::param(&ParamId::new("op2_ratio")).unwrap();
    ratio.field.set(&mut turned, 3.5);
    assert_eq!(
        device::param_changes(&init, &turned),
        Some(vec![(ratio.wire, 3.5)])
    );
    assert_eq!(
        device::param_changes(&turned, &init),
        Some(vec![(ratio.wire, ratio.field.get(&init))])
    );
    // A patch that is not sanitized cannot be reached.
    let mut wild = init;
    wild.volume = 3.0;
    assert_eq!(device::param_changes(&init, &wild), None);
}

#[test]
fn the_layout_validates_for_every_operator_envelope_and_lfo() {
    let known = |id: &ParamId| device::param(id).is_some();
    let contexts = || {
        (0..device::ENVELOPE_VIEWS.len()).map(|i| {
            ParamContext::new()
                .with(ENV_OP, i % 6 + 1)
                .with(ENV_VIEW, device::ENVELOPE_VIEWS[i])
                .with(LFO_VIEW, device::LFO_VIEWS[i % device::LFO_VIEWS.len()])
        })
    };
    for t in Lang::ALL {
        let layout = device::layout_in(t);
        assert_eq!(layout.pages.len(), 5);
        for ctx in contexts() {
            assert_eq!(validate(&layout, &ctx, &known), vec![], "{ctx:?}");
        }
    }
    assert_eq!(
        layout()
            .pages
            .iter()
            .map(|p| (p.name.as_str(), p.cols))
            .collect::<Vec<_>>(),
        [
            ("Operatoren", 11),
            ("Klang", 11),
            ("Hüllkurven", 12),
            ("Matrix", 12),
            ("Effekte", 12)
        ]
    );
    // The two dropdowns reach every stage of every envelope and every LFO parameter.
    let mut reached = std::collections::BTreeSet::new();
    for ctx in contexts().chain(
        device::LFO_VIEWS
            .iter()
            .map(|n| ParamContext::new().with(ENV_VIEW, "op1").with(LFO_VIEW, n)),
    ) {
        for cell in &layout().pages[2].cells {
            if let CellParam::Template(template) = &cell.param {
                reached.insert(resolve(template, &ctx).unwrap());
            }
        }
    }
    for p in params() {
        if matches!(
            p.field,
            Field::Env(..) | Field::Lfo(..) | Field::Op(_, OpField::Env(_))
        ) {
            assert!(
                reached.contains(&p.info.id),
                "{} is not on the page",
                p.info.id
            );
        }
    }
}

#[test]
fn the_envelope_dropdown_lists_the_operators_then_the_modulation_envelopes() {
    for (t, operators, modulation) in [
        (Lang::De, "Operatoren", "Modulation"),
        (Lang::En, "Operators", "Modulation"),
    ] {
        let layout = device::layout_in(t);
        let choices: Vec<_> = layout.pages[2]
            .cells
            .iter()
            .filter_map(|cell| match &cell.param {
                CellParam::Choice {
                    key,
                    options,
                    headings,
                    mirrors,
                    ..
                } => Some((*key, options.clone(), headings.clone(), *mirrors)),
                _ => None,
            })
            .collect();
        let [
            (env_key, envs, env_headings, env_mirrors),
            (lfo_key, lfos, lfo_headings, _),
        ] = &choices[..]
        else {
            panic!("two dropdowns: {choices:?}");
        };
        assert_eq!(*env_key, ENV_VIEW);
        let labels: Vec<_> = envs.iter().map(|(_, label)| *label).collect();
        assert_eq!(labels[..2], ["Op 1", "Op 2"]);
        assert_eq!(
            labels[6..],
            [
                "Mod 1", "Mod 2", "Mod 3", "Mod 4", "Mod 5", "Mod 6", "Mod 7", "Mod 8"
            ]
        );
        assert_eq!(*env_headings, [(0, operators), (6, modulation)]);
        assert_eq!(*env_mirrors, Some(ENV_OP));
        assert_eq!(*lfo_key, LFO_VIEW);
        assert_eq!(lfos[7], ("8", "LFO 8"));
        assert!(lfo_headings.is_empty());
    }
}

#[test]
fn the_envelope_page_names_its_controls_without_the_number() {
    let label = |t: Lang, key: &str| device::page_label(t, field(key));
    assert_eq!(label(Lang::De, "op2_attack").as_deref(), Some("Attack"));
    assert_eq!(
        label(Lang::De, "env3_attack_curve").as_deref(),
        Some("Kurve A")
    );
    assert_eq!(label(Lang::De, "lfo4_delay").as_deref(), Some("LFO-Delay"));
    assert_eq!(label(Lang::En, "lfo4_rate").as_deref(), Some("LFO Rate"));
    // „LFO Amount“ does not fit under a knob.
    assert_eq!(label(Lang::En, "lfo4_amount").as_deref(), Some("LFO Depth"));
    assert_eq!(label(Lang::De, "lfo4_amount").as_deref(), Some("LFO-Menge"));
    assert_eq!(label(Lang::De, "op2_ratio"), None);
    assert_eq!(label(Lang::De, "mod1_amt"), None);
}

#[test]
fn the_effects_page_names_each_effect_on_its_position_field() {
    let label = |t: Lang, key: &str| device::page_label(t, field(key));
    assert_eq!(label(Lang::De, "fx5_pos").as_deref(), Some("Delay"));
    assert_eq!(label(Lang::De, "fx6_pos").as_deref(), Some("Hall"));
    assert_eq!(label(Lang::En, "fx6_pos").as_deref(), Some("Reverb"));
    assert_eq!(
        label(Lang::De, "reverb_damping").as_deref(),
        Some("Dämpfung")
    );
    assert_eq!(label(Lang::En, "chorus_depth").as_deref(), Some("Depth"));
    assert_eq!(label(Lang::De, "eq_mid_q").as_deref(), Some("Q"));
    // The level after all effects belongs to none of them and keeps its name.
    assert_eq!(label(Lang::De, "fx_level"), None);
    // The page holds every effect parameter once, the position fields at the head of the
    // effects' columns in the default order.
    let page = &layout().pages[4];
    let mut keys: Vec<_> = page
        .cells
        .iter()
        .map(|cell| match &cell.param {
            CellParam::Id(id) => id.as_str().to_owned(),
            other => panic!("{other:?}"),
        })
        .collect();
    let heads: Vec<_> = page
        .cells
        .iter()
        .filter(|cell| cell.row == 0 && cell.half == Some(Half::Top) && cell.col % 2 == 0)
        .map(|cell| (cell.col, cell.param.clone()))
        .collect();
    assert_eq!(
        heads,
        (0..6)
            .map(|k| (
                2 * k as u8,
                CellParam::Id(ParamId::new(format!("fx{}_pos", k + 1)))
            ))
            .collect::<Vec<_>>()
    );
    keys.sort();
    let mut expected: Vec<_> = params()
        .iter()
        .filter(|p| matches!(p.field, Field::Fx(_)))
        .map(|p| p.info.id.as_str().to_owned())
        .collect();
    expected.sort();
    assert_eq!(keys, expected);
}

#[test]
fn names_follow_the_blocks() {
    let name = |t: Lang, key: &str| {
        device::param_in(t, &ParamId::new(key))
            .unwrap()
            .info
            .name
            .clone()
    };
    assert_eq!(name(Lang::De, "op3_ratio"), "Ratio 3");
    assert_eq!(name(Lang::De, "op3_key_right"), "Key R 3");
    assert_eq!(name(Lang::De, "op2_to1"), "Op 2 → Op 1");
    assert_eq!(name(Lang::De, "lfo4_rate"), "Rate LFO 4");
    assert_eq!(name(Lang::En, "env2_attack_curve"), "Curve A Mod 2");
    assert_eq!(name(Lang::De, "mod7_src"), "Quelle Route 7");
    assert_eq!(name(Lang::En, "mod7_amt"), "Depth Route 7");
    assert_eq!(name(Lang::De, "filter_cutoff"), "Filter Cutoff");
    assert_eq!(name(Lang::En, "reverb_time"), "Reverb Time");
    assert_eq!(name(Lang::De, "fx5_pos"), "Delay Position");
    assert_eq!(name(Lang::En, "fx_level"), "FX Level");
    let text = |t: Lang, key: &str, v: f64| {
        device::param_in(t, &ParamId::new(key))
            .unwrap()
            .info
            .format(v)
    };
    assert_eq!(text(Lang::De, "algorithm", 0.0), "Frei");
    assert_eq!(text(Lang::En, "voice_mode", 2.0), "Legato");
    assert_eq!(text(Lang::De, "fx2_pos", 3.0), "Pos. 3");
    // The chorus's slow rate keeps its decimals.
    assert_eq!(text(Lang::De, "chorus_rate", 0.6), "0.60 Hz");
    assert_eq!(text(Lang::En, "chorus_rate", 4.5), "4.5 Hz");
    assert_eq!(text(Lang::En, "op1_key_break", 60.0), "C4");
    assert_eq!(text(Lang::De, "op1_delay", device::TIME_MIN), "Aus");
    let dst = |t: Lang, target: ModTarget| {
        let i = device::TARGETS.iter().position(|x| *x == target).unwrap();
        text(t, "mod1_dst", i as f64)
    };
    assert_eq!(dst(Lang::De, ModTarget::OpLevel(1)), "Op 2 · Level");
    assert_eq!(
        dst(Lang::En, ModTarget::OpDepth(1, 0)),
        "Op 2 · Depth → Op 1"
    );
    assert_eq!(
        dst(Lang::En, ModTarget::ModEnvelope(0, 4)),
        "Envelope 1 · Sustain"
    );
    assert_eq!(dst(Lang::De, ModTarget::Volume), "Lautstärke");
    // Every target and source is in the menus once.
    for (i, target) in device::TARGETS.iter().enumerate() {
        assert!(!device::TARGETS[i + 1..].contains(target), "{target:?}");
    }
    for (i, source) in device::SOURCES.iter().enumerate() {
        assert!(!device::SOURCES[i + 1..].contains(source), "{source:?}");
    }
    let field = Field::Op(0, OpField::Param(OpParam::Output));
    assert_eq!(field.key(), "op1_output");
    assert_eq!(Field::Global(Global::VoiceMode).key(), "voice_mode");
}

/// The level in dB of the voice filters' output (the signal Hexa taps for the spectrum under the
/// filter curve) for a sine operator fixed at `hz`, with the filter `filter`. Renders through
/// [`komponist_hexa::HexaProcessor::render_events_tapped`] inside `assert_no_alloc`.
fn tapped_level_db(filter: hexa_core::FilterParams, hz: f32) -> f64 {
    let mut patch = Patch::default();
    // Operator 1 alone, a sine at `hz` whatever the note.
    patch.operators[1].level = 0.0;
    patch.operators[0].pitch_mode = hexa_core::PitchMode::Frequency;
    patch.operators[0].frequency = hz;
    patch.filters[0] = filter;
    let mut p = activated(patch);
    let n = crate::common::frames(0.4);
    let (mut l, mut r) = (vec![0.0; n], vec![0.0; n]);
    let mut tapped = Vec::with_capacity(n);
    let start = komponist_processor::Event {
        offset: 0,
        kind: note_on(60),
    };
    assert_no_alloc(|| {
        p.render_events_tapped(&[start], [&mut l, &mut r], &mut |l, r| {
            tapped.extend(l.iter().zip(r).map(|(l, r)| 0.5 * (l + r)));
        });
    });
    assert_eq!(tapped.len(), n);
    // The last 0.2 s: the attack is over, the filter settled.
    let tail = &tapped[n / 2..];
    let power = tail.iter().map(|&x| f64::from(x).powi(2)).sum::<f64>() / tail.len() as f64;
    10.0 * power.max(1e-30).log10()
}

#[test]
fn the_filter_curve_follows_the_voice_filter() {
    use hexa_core::{FilterKind, FilterParams, FilterSlope};
    use komponist_device_dsp::svf_curve;
    const HZ: [f32; 7] = [125.0, 300.0, 700.0, 1000.0, 1500.0, 3000.0, 8000.0];
    let off = FilterParams::DEFAULT;
    let reference = HZ.map(|hz| tapped_level_db(off, hz));
    // Off: the engine passes the voices unchanged, the curve is flat.
    for (hz, level) in HZ.into_iter().zip(reference) {
        assert_eq!(
            svf_curve::response_db(f64::from(hz), 1000.0, 0.0, 0.0, 1.0),
            0.0
        );
        assert!(level > -30.0, "{hz} Hz is audible");
    }
    let cases = [
        (FilterKind::LowPass, FilterSlope::Db12, 0.0),
        (FilterKind::LowPass, FilterSlope::Db24, 0.35),
        (FilterKind::BandPass, FilterSlope::Db12, 0.5),
        (FilterKind::BandPass, FilterSlope::Db24, 0.2),
        (FilterKind::HighPass, FilterSlope::Db12, 0.6),
        (FilterKind::HighPass, FilterSlope::Db24, 0.0),
        (FilterKind::Notch, FilterSlope::Db12, 0.0),
        (FilterKind::Notch, FilterSlope::Db24, 0.3),
    ];
    for (kind, slope, resonance) in cases {
        let filter = FilterParams {
            kind,
            slope,
            cutoff: 1000.0,
            resonance,
            ..FilterParams::DEFAULT
        };
        // The graph's slots as the card binds them: the parameters' values.
        let mut patch = Patch::default();
        patch.filters[0] = filter;
        let slot = |key: &str| field(key).get(&patch);
        for (hz, level) in HZ.into_iter().zip(reference) {
            let engine = tapped_level_db(filter, hz) - level;
            let curve = svf_curve::response_db(
                f64::from(hz),
                slot("filter_cutoff"),
                slot("filter_resonance"),
                slot("filter_type"),
                slot("filter_slope"),
            );
            // Below the graph's floor (−36 dB) both only need to be deep.
            let close = (engine - curve).abs() < 1.0 || engine < -40.0 && curve < -40.0;
            assert!(
                close,
                "{kind:?} {slope:?} at {hz} Hz: engine {engine:.2} dB, curve {curve:.2} dB"
            );
        }
    }
}
