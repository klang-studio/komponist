use super::*;
use assert_no_alloc::assert_no_alloc;
use komponist_device_core::testing::{assert_processor_does_not_allocate, assert_spec_contract};
use komponist_model::params::ParamId;
#[cfg(debug_assertions)]
#[global_allocator]
static ALLOCATOR: assert_no_alloc::AllocDisabler = assert_no_alloc::AllocDisabler;

fn set(w: &mut Wind, id: &str, value: f64) {
    let wire = SPEC.wire(&ParamId::new(id)).unwrap();
    w.set_param(wire as usize, value);
}
fn render(w: &mut Wind, n: usize) -> Vec<f32> {
    let mut a = vec![0.; n];
    let mut b = vec![0.; n];
    assert_no_alloc(|| w.process([&[]; 2], [&mut a, &mut b]));
    assert!(
        a.iter()
            .chain(&b)
            .all(|x| x.is_finite() && x.abs() <= 1. && !x.is_subnormal())
    );
    a
}
fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|x| x * x).sum::<f32>() / x.len() as f32).sqrt()
}
fn apply(w: &mut Wind, i: usize) {
    for (j, v) in SPEC.preset_values(i).unwrap().into_iter().enumerate() {
        w.set_param(j, v);
    }
    w.reset();
}
#[test]
fn contracts() {
    assert_spec_contract(&SPEC, 1);

    assert_processor_does_not_allocate(&SPEC, |values| {
        komponist_device_core::InternalProcessor::from_dsp(&SPEC, values, dsp())
    });
    assert_eq!(SPEC.params().len(), 58);
    for i in 0..40 {
        assert_eq!(
            device::wire(i).unwrap() as usize,
            if i < 31 { i + 1 } else { i + 33 }
        );
    }
    for id in [
        "voices",
        "polyphony",
        "spread",
        "source",
        "controller",
        "breath",
        "priority",
        "bend",
    ] {
        assert!(
            ["player", "room", "instrument"]
                .iter()
                .all(|g| !group_params(g).any(|s| s == id))
        );
    }
}
#[test]
fn range_register_and_folding() {
    let mut w = Wind::default();
    for (i, (lo, hi)) in [
        (50, 94),
        (56, 88),
        (49, 80),
        (44, 76),
        (37, 68),
        (58, 93),
        (34, 76),
    ]
    .into_iter()
    .enumerate()
    {
        apply(&mut w, i);
        let r = Range::from(&w.p);
        assert_eq!((r.low, r.high), (lo, hi));
        for k in 0..=127 {
            let f = w.map[k as usize];
            if (lo - 3..=hi + 3).contains(&k) {
                assert_eq!(f.note, k);
            } else {
                assert_eq!(f.note % 12, k % 12);
                assert!((lo..=hi).contains(&f.note));
            }
        }
        let edge = lo + if i == 0 { 20 } else { 12 };
        assert_eq!(w.map[edge as usize - 1].register, 1);
        assert_eq!(w.map[edge as usize].register, 2);
    }
}
#[test]
fn mono_priority_slurs_without_reset_and_retriggers() {
    for (mode, top) in [(0, 64), (1, 72), (2, 60)] {
        let mut w = Wind::default();
        set(&mut w, "priority", mode as f64);
        w.note_on(60, 85);
        render(&mut w, 8000);
        w.note_on(72, 88);
        w.note_on(64, 78);
        assert_eq!(w.motion().key, top);
        assert_eq!(w.serial, 1);
        w.note_off(top);
        assert_eq!(w.motion().key, if mode == 0 { 72 } else { 64 });
        assert_eq!(w.serial, 1);
    }
    let mut w = Wind::default();
    set(&mut w, "legato", 2.);
    w.note_on(60, 80);
    w.note_on(63, 80);
    assert_eq!(w.serial, 2);
    w.reset();
    set(&mut w, "legato", 1.);
    w.note_on(63, 80);
    render(&mut w, 3000);
    w.note_off(63);
    render(&mut w, 30);
    w.note_on(65, 80);
    assert_eq!(w.serial, 1);
}
#[test]
fn portamento_follows_the_selected_duration() {
    let mut w = Wind::default();
    set(&mut w, "glide_mode", 1.);
    set(&mut w, "glide", 100.);
    w.note_on(60, 99);
    render(&mut w, 2400);
    w.note_on(72, 100);
    let mut last = 60.;
    for _ in 0..75 {
        render(&mut w, 64);
        let n = w.slots[0].as_ref().unwrap().pitch.current;
        assert!(n >= last && n <= 72.);
        last = n;
    }
    assert_eq!(last, 72.);
}
#[test]
fn poly_stealing_exciter_changes_and_reset_do_not_allocate() {
    let mut w = Wind::default();
    set(&mut w, "voices", 1.);
    let mut l = [0.; 256];
    let mut r = [0.; 256];
    let index = SPEC.wire(&ParamId::new("ww_exciter")).unwrap() as usize;
    for sr in [8000., 44100., 48000., 96000., 384000.] {
        w.activate(sr);
        assert_no_alloc(|| {
            for i in 0..36 {
                w.note_on(37 + i, 110);
                w.set_param(index, f64::from(i % 2));
                w.controller(0, 2, 100);
                w.process([&[]; 2], [&mut l, &mut r]);
                assert!(l.iter().all(|x| x.is_finite() && x.abs() <= 1.));
                assert_eq!(w.motion().voices, (i + 1).min(8));
            }
            w.reset();
            w.process([&[]; 2], [&mut l, &mut r]);
            assert_eq!(l, [0.; 256]);
        });
    }
}
#[test]
fn automatic_breath_and_external_sources() {
    let mut w = Wind::default();
    w.note_on(60, 90);
    assert!(rms(&render(&mut w, 6000)) > 0.01);
    w.controller(0, 2, 0);
    render(&mut w, 4000);
    assert!(rms(&render(&mut w, 1024)) < 1e-6);
    w.note_off(60);
    render(&mut w, 96001);
    w.note_on(60, 90);
    assert!(rms(&render(&mut w, 6000)) > 0.01);
    w.reset();
    set(&mut w, "source", 1.);
    w.note_on(60, 88);
    assert_eq!(rms(&render(&mut w, 4000)), 0.);
    for (controller, cc) in [(0, 2), (1, 11), (2, 1)] {
        set(&mut w, "controller", controller as f64);
        w.controller(0, cc, 90);
        assert!(rms(&render(&mut w, 4000)) > 0.01);
    }
    set(&mut w, "controller", 3.);
    w.pressure(0.9);
    render(&mut w, 3000);
    assert!((w.motion().breath - 0.9).abs() < 0.001);
    set(&mut w, "source", 2.);
    set(&mut w, "breath", 0.35);
    render(&mut w, 3000);
    assert!((w.motion().breath - 0.35).abs() < 0.001);
}
#[test]
fn key_pressure_is_per_voice() {
    let mut w = Wind::default();
    set(&mut w, "voices", 1.);
    set(&mut w, "source", 1.);
    set(&mut w, "controller", 4.);
    w.note_on(60, 80);
    w.note_on(64, 80);
    w.key_pressure(60, 0.8);
    render(&mut w, 5000);
    let mut vs = w.slots.iter().flatten();
    assert!(vs.next().unwrap().air > 0.79);
    assert_eq!(vs.next().unwrap().air, 0.);
}
#[test]
fn future_events_cannot_change_auto_breath() {
    let mut a = Wind::default();
    let mut b = Wind::default();
    for w in [&mut a, &mut b] {
        w.note_on(67, 80);
    }
    let first = render(&mut a, 7951);
    a.note_off(67);
    let second = render(&mut b, 15000);
    b.note_on(72, 90);
    assert_eq!(first, second[..7951]);
}
#[test]
fn random_automation_stays_bounded() {
    let mut w = Wind::default();
    let mut seed = 619u32;
    for i in 0..240 {
        for (j, info) in SPEC.params().iter().enumerate() {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let value = info.to_plain(f64::from(seed) / f64::from(u32::MAX));
            w.set_param(j, value);
        }
        w.note_on((i % 128) as u8, 120);
        render(&mut w, 512);
    }
}
#[test]
fn clarinet_vibrato_starts_after_the_attack_and_short_notes() {
    // The feature fixtures release after 250 ms, before the vibrato starts.
    let mut preset = Wind::default();
    let mut straight = Wind::default();
    for voice in [&mut preset, &mut straight] {
        apply(voice, 0);
    }
    set(&mut straight, "vibrato", 0.);
    preset.note_on(55, 68);
    straight.note_on(55, 68);
    assert_eq!(render(&mut preset, 24_000), render(&mut straight, 24_000));
    assert_ne!(render(&mut preset, 12_000), render(&mut straight, 12_000));
    let values = SPEC.preset_values(0).unwrap();
    for (id, value) in [("vibrato", 6.), ("delay", 530.)] {
        assert_eq!(
            values[SPEC.wire(&ParamId::new(id)).unwrap() as usize],
            value
        );
    }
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
        let key = [
            65, 70, 65, 57, 48, 70, 46, 65, 65, 57, 58, 65, 60, 60, 50, 57, 34, 60, 60, 50, 50, 60,
            72, 60, 72, 60,
        ][i];
        let mut render = |block| {
            let mut out = [vec![0.; 24000], vec![0.; 24000]];
            let [l, r] = &mut out;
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

// A Hann window suppresses leakage from the octave into the fundamental
// even when the observation does not contain a whole number of periods.
fn fundamental_fraction(samples: &[f32], period: f64) -> f64 {
    let mut projection = [0.; 2];
    let mut power = 0.;
    let mut weight = 0.;
    for (i, &sample) in samples.iter().enumerate() {
        let phase = std::f64::consts::TAU * i as f64;
        let window = 1. - (phase / samples.len() as f64).cos();
        let (sin, cos) = (phase / period).sin_cos();
        let x = f64::from(sample);
        projection[0] += window * x * sin;
        projection[1] += window * x * cos;
        weight += window;
        power += window * x * x;
    }
    2. * (projection[0].powi(2) + projection[1].powi(2)) / (weight * power)
}
#[test]
fn pitch_measurement_rejects_an_isolated_octave() {
    let period = 48000. / f64::from(tuning::hz(50.));
    let sine = |harmonic: f64| {
        (0..5800)
            .map(|i| (std::f64::consts::TAU * harmonic * i as f64 / period).sin() as f32)
            .collect::<Vec<_>>()
    };
    assert_pitch(&sine(1.), 50, 5.);
    assert!(fundamental_fraction(&sine(2.), period) < 1e-5);
}
// Estimate pitch from the waveform near its expected period. Check that
// the fundamental is present so a pure octave cannot pass on correlation alone.
fn assert_pitch(samples: &[f32], note: u8, tolerance: f32) {
    let expected = 48000. / tuning::hz(note as f32);
    let n = expected.round() as usize;
    let correlation = |lag: usize| {
        let (mut sum, mut energy) = (0_f64, 0_f64);
        for (&a, &b) in samples.iter().zip(&samples[lag..]) {
            let (a, b) = (a as f64, b as f64);
            sum += 2. * a * b;
            energy += a * a + b * b;
        }
        sum / energy
    };
    let (a, b, c) = (correlation(n - 1), correlation(n), correlation(n + 1));
    let period = n as f64 + 0.5 * (a - c) / (a - 2. * b + c);
    let fraction = fundamental_fraction(samples, period);
    assert!(
        fraction > 1e-5,
        "note {note} has insufficient fundamental power {fraction}"
    );
    let cents = 1200. * (period / expected as f64).log2();
    assert!(
        b > 0.88 && cents.abs() < tolerance as f64,
        "{note} {cents} {b}"
    );
}
#[test]
fn anchors_and_seeded_geometries_track_rendered_pitch() {
    let mut w = Wind::default();
    let mut seed = 619_u32;
    let mut rnd = || {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        seed as f64 / u32::MAX as f64
    };
    for i in 0..71 {
        apply(&mut w, if i < 39 { i % 7 } else { 22 });
        if i >= 39 {
            for id in ["jet_length", "jet_offset", "coverage"] {
                set(&mut w, id, rnd());
            }
        }
        if i >= 7 {
            for id in ["ww_taper", "ww_width", "ww_colour"] {
                set(&mut w, id, rnd());
            }
            set(&mut w, "ww_size", 32. + 32. * rnd());
        }
        for id in ["intonation", "vibrato", "room", "noise"] {
            set(&mut w, id, 0.);
        }
        let r = Range::from(&w.p);
        for key in r.low..=r.high {
            w.reset();
            w.note_on(key, 84);
            let audio = render(&mut w, 20200);
            assert_pitch(&audio[14400..], key, if i < 7 { 5. } else { 10. });
        }
    }
}
#[test]
fn attacks_sustain_releases_and_silence_at_three_dynamics() {
    let mut w = Wind::default();
    for i in (0..7).chain(12..17).chain(22..24) {
        apply(&mut w, i);
        let r = Range::from(&w.p);
        for key in [r.low, (r.low + r.high) / 2, r.high] {
            let mut last = 0.;
            for velocity in [18, 78, 125] {
                w.reset();
                w.note_on(key, velocity);
                let x = render(&mut w, 16800);
                let level = rms(&x[14400..]);
                assert!(
                    rms(&x[..4000]) > 0.001 && level > last,
                    "{i} {key} {velocity} {level}"
                );
                last = level;
                w.note_off(key);
                let y = render(&mut w, 25200);
                assert!(rms(&y[..2400]) > 0.0001 && rms(&y[24000..]) == 0.);
            }
        }
    }
}
#[test]
fn zero_controller_and_threshold_do_not_leak_a_tone() {
    let mut w = Wind::default();
    set(&mut w, "source", 2.);
    set(&mut w, "breath", 0.02);
    set(&mut w, "noise", 0.);
    w.note_on(64, 100);
    assert_eq!(rms(&render(&mut w, 5000)), 0.);
    set(&mut w, "breath", 0.9);
    assert!(rms(&render(&mut w, 5000)) > 0.02);
}
#[test]
fn key_bend_and_poly_pressure_have_independent_destinations() {
    let mut w = Wind::default();
    set(&mut w, "voices", 1.);
    set(&mut w, "spread", 0.);
    set(&mut w, "controller", 4.);
    w.note_on(55, 100);
    w.note_on(67, 100);
    w.key_pressure(55, 0.);
    w.key_pressure(67, 0.75);
    w.pitch_bend(1.);
    let x = render(&mut w, 12000);
    assert_pitch(&x[6000..], 69, 5.);
    w.controller(0, 120, 0);
    assert_eq!(rms(&render(&mut w, 1000)), 0.);
}

#[test]
fn pressure_brightens_the_reeds_and_the_cylinder_suppresses_even_partials() {
    let mut w = Wind::default();
    for (i, key) in [(0, 57), (3, 55), (5, 66), (6, 44)] {
        apply(&mut w, i);
        let plan = spectrum::plan(&w.p, &w.bank, key as f32);
        let centroid = |air: f32| {
            let amplitudes = plan.get(&w.bank, 0.5, air);
            let mut sum = 0.;
            let mut even = 0.;
            let mut weighted = 0.;
            for (j, a) in amplitudes.into_iter().enumerate() {
                let energy = a * a;
                sum += energy;
                weighted += (j + 1) as f32 * energy;
                if j % 2 == 1 {
                    even += energy;
                }
            }
            if i == 0 {
                assert!(even < 0.1 * (sum - even));
            }
            weighted / sum
        };
        let (soft, loud) = (centroid(0.1), centroid(0.9));
        assert!(loud > soft, "{i}: {soft} to {loud}");
    }
}

#[test]
fn only_the_double_reed_adds_cylinder_parity_to_its_measured_spectra() {
    let mut w = Wind::default();
    // Clarinet and Klezmer Clarinet: the measured clarinet spectra carry the
    // weak even partials, so the colour must not damp them a second time.
    for preset in [0, 7] {
        apply(&mut w, preset);
        for n in [50., 58., 65., 74.] {
            for f in [400., 1000., 3000.] {
                assert_eq!(
                    bore::colour(&w.p, n, 2, f),
                    bore::colour(&w.p, n, 3, f),
                    "{preset}: note {n}, {f} Hz"
                );
            }
        }
    }
    // Reed Hybrid: a double reed, measured on conical bores, on a nearly
    // cylindrical bore.
    apply(&mut w, 10);
    assert!(bore::colour(&w.p, 50., 2, 1000.) < 0.5 * bore::colour(&w.p, 50., 3, 1000.));
}

#[test]
fn growl_automation_preserves_host_slice_independence() {
    let run = |block| {
        let mut wind = Wind::default();
        wind.note_on(57, 94);
        let mut audio = Vec::new();
        for (samples, depth) in [(183, 0.), (829, 0.7), (107, 0.), (969, 0.4)] {
            set(&mut wind, "growl", depth);
            let mut remaining = samples;
            while remaining != 0 {
                let size = usize::min(block, remaining);
                audio.extend(render(&mut wind, size));
                remaining -= size;
            }
        }
        audio
    };
    assert_eq!(run(256), run(17));
}

#[test]
fn combined_modulation_agrees_with_filtered_double_rate_render() {
    // Compare against a 96 kHz render at identical control times. Exclude the
    // deliberately uncorrelated noise and the sample-rate-dependent room path.
    let mut w = Wind::default();
    for i in [0, 5, 12, 14, 17, 18, 20, 22, 23, 24] {
        apply(&mut w, i);
        for (id, value) in [
            ("growl", 0.7),
            ("flutter", 0.8),
            ("vibrato", 30.),
            ("delay", 0.),
            ("noise", 0.),
            ("axis", 0.),
            ("room", 0.),
        ] {
            set(&mut w, id, value);
        }
        let mut run = |factor: usize| {
            w.activate(48000. * factor as f32);
            w.note_on(89, 100);
            let mut x = render(&mut w, 9600 * factor);
            w.note_on(94, 90);
            x.extend(render(&mut w, 4800 * factor));
            x
        };
        let a = run(1);
        let b = run(2);
        let kernel: Vec<f32> = (-48..=48)
            .map(|k| {
                let t = k as f32 * std::f32::consts::PI;
                if k == 0 {
                    0.5
                } else {
                    (0.5 * t).sin() / t * (0.42 + 0.5 * (t / 48.).cos() + 0.08 * (t / 24.).cos())
                }
            })
            .collect();
        let mut error = 0.;
        let mut energy = 0.;
        for (i, &sample) in a.iter().enumerate().take(a.len() - 24).skip(24) {
            let reference = kernel
                .iter()
                .zip(&b[i * 2 - 48..])
                .map(|(x, y)| x * y)
                .sum::<f32>();
            error += (sample - reference).powi(2);
            energy += sample.powi(2);
        }
        let relative_db = 10. * (error / energy).log10();
        assert!(relative_db < -65., "{i}: {relative_db} dB");
    }
}
#[test]
fn breath_vibrato_respects_a_closed_controller_gate() {
    let mut w = Wind::default();
    set(&mut w, "source", 1.);
    set(&mut w, "vib_type", 0.);
    set(&mut w, "delay", 0.);
    set(&mut w, "vibrato", 60.);
    w.note_on(61, 100);
    assert_eq!(rms(&render(&mut w, 22000)), 0.);
}
#[test]
fn slurs_and_live_geometry_are_continuous() {
    let mut w = Wind::default();
    w.note_on(64, 84);
    let mut last = *render(&mut w, 12000).last().unwrap();
    for (key, taper) in [(70, 0.1), (71, 0.25), (73, 0.6), (69, 0.7), (68, 0.95)] {
        w.note_on(key, 92);
        set(&mut w, "ww_taper", taper);
        let x = render(&mut w, 4600);
        assert!((x[0] - last).abs() < 0.05);
        assert!(rms(&x) > 0.01);
        last = *x.last().unwrap();
    }
}

#[test]
fn fourteen_bit_breath_preserves_the_original_msb() {
    let mut w = Wind::default();
    for (cc, i) in [(2, 0), (11, 1)] {
        w.controller(0, cc, 12);
        for low in [127, 5, 0, 66] {
            w.controller(0, cc + 32, low);
            assert_eq!(w.input.cc[i], (12. * 128. + low as f32) / 16383.);
        }
    }
}

#[test]
fn poly_spread_is_reproducible_and_changes_the_attack() {
    let mut w = Wind::default();
    set(&mut w, "voices", 1.);
    let mut chord = |spread: f64| {
        set(&mut w, "spread", spread);
        w.reset();
        for k in [52, 56, 59, 64] {
            w.note_on(k, 88);
        }
        render(&mut w, 4096)
    };
    let a = chord(1.);
    assert_eq!(a, chord(1.));
    assert_ne!(a, chord(0.));
}

#[test]
fn same_valves_select_harmonics_and_fourth_valve_reaches_the_pedal() {
    let mut w = Wind::default();
    apply(&mut w, 12);
    for lowering in 0..=6 {
        let start = w.map[58 - lowering];
        assert_eq!(start.register, 2);
        for harmonic in 3..=4 {
            let open = 46. + 12. * (harmonic as f32).log2();
            let f = w.map[open.round() as usize - lowering];
            // The fourth harmonic lowered five steps is already the open third.
            if harmonic == 4 && lowering >= 5 {
                assert_eq!(f.register, 3);
                assert_eq!(f.valves, w.map[58 - (lowering - 5)].valves);
                continue;
            }
            assert_eq!(f.valves, start.valves);
            assert_eq!(f.register, harmonic);
        }
    }
    apply(&mut w, 16);
    for (n, f) in w.map.iter().enumerate().take(30).skip(23) {
        assert_ne!(f.valves & 8, 0);
        let extension: u8 = [2, 1, 3, 5]
            .into_iter()
            .enumerate()
            .filter(|(i, _)| f.valves & (1 << i) != 0)
            .map(|(_, x)| x)
            .sum();
        assert_eq!(extension, 34 - n as u8);
    }
}
#[test]
fn valve_and_harmonic_change_without_a_forced_drop() {
    let mut w = Wind::default();
    apply(&mut w, 12);
    w.note_on(58, 90);
    render(&mut w, 10000);
    assert_eq!(w.motion().register, 2);
    assert_no_alloc(|| w.note_on(64, 90));
    let a = render(&mut w, 256);
    let mid = w.motion();
    assert_eq!(mid.register, 3);
    assert!((0.3..0.6).contains(&mid.valves[1]));
    assert!(rms(&a) > 0.01);
    render(&mut w, 320);
    assert_eq!(w.motion().valves, [0., 1., 0., 0.]);
    w.note_on(69, 90);
    render(&mut w, 900);
    let v = w.slots.iter().flatten().next().unwrap();
    assert!((64.0..69.).contains(&v.pitch.current));
}
#[test]
fn trombone_presets_keep_the_selected_slide_times() {
    let mut w = Wind::default();
    for (name, ms) in [
        ("Trombone", 85.),
        ("Plunger Trombone", 85.),
        ("Trombone Glissando", 115.),
    ] {
        let index = SPEC.presets().iter().position(|p| p.name == name).unwrap();
        apply(&mut w, index);
        w.note_on(46, 80);
        render(&mut w, 6000);
        w.note_on(40, 90);
        let samples = (w.sr * ms / 1000.) as usize;
        render(&mut w, samples / 2);
        assert!((w.motion().slide - 3.).abs() < 0.11, "{name}");
        render(&mut w, samples / 2);
        assert!((w.motion().slide - 6.).abs() < 0.11, "{name}");
    }
}
#[test]
fn slide_crosses_each_semitone_and_tonguing_restarts_the_voice() {
    let mut w = Wind::default();
    apply(&mut w, 14);
    w.note_on(46, 80);
    render(&mut w, 6000);
    w.note_on(40, 90);
    for i in 1..=6 {
        render(&mut w, 680);
        assert!((w.motion().slide - i as f32).abs() < 0.11);
    }
    let serial = w.serial;
    set(&mut w, "slide_mode", 1.);
    w.note_on(46, 85);
    assert_eq!(w.serial, serial + 1);
}
#[test]
fn brass_colour_and_mutes_follow_pressure_and_opening() {
    let mut w = Wind::default();
    apply(&mut w, 12);
    let gain = |w: &Wind, f| exciter::lip::colour(&w.p, 260., f);
    let low = gain(&w, 520.);
    let high = gain(&w, 3200.);
    assert_eq!(exciter::lip::edge(&w.p, 0.55), 0.);
    assert!(exciter::lip::edge(&w.p, 0.94) > 0.2);
    set(&mut w, "stop", 1.);
    assert!(gain(&w, 3200.) / high < gain(&w, 520.) / low);
    set(&mut w, "stop", 0.);
    set(&mut w, "mute", 3.);
    assert!(gain(&w, 520.) < low * 0.25);
    for mute in [3., 4.] {
        set(&mut w, "mute", mute);
        set(&mut w, "opening", 0.);
        let closed = gain(&w, 2700.);
        set(&mut w, "opening", 1.);
        assert!(gain(&w, 2700.) > closed);
    }
}
#[test]
fn brass_anchor_and_intermediate_pitch() {
    let mut w = Wind::default();
    let mut seed = 623_u32;
    let mut random = || {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        seed as f64 / u32::MAX as f64
    };
    for i in 0..37 {
        apply(&mut w, 12 + i % 5);
        if i >= 5 {
            set(&mut w, "br_size", 20. + 30. * random());
            for id in ["profile", "cup", "bell", "tension", "lips"] {
                set(&mut w, id, random());
            }
        }
        for id in ["noise", "intonation", "room", "vibrato"] {
            set(&mut w, id, 0.);
        }
        let range = Range::from(&w.p);
        for key in range.low..=range.high {
            w.reset();
            w.note_on(key, 84);
            let x = render(&mut w, 24000);
            assert_pitch(&x[14400..], key, if i < 5 { 5. } else { 10. });
        }
    }
}
#[test]
fn live_model_and_mute_changes_are_bounded_and_allocation_free() {
    let mut w = Wind::default();
    w.note_on(60, 90);
    let mut last = *render(&mut w, 16000).last().unwrap();
    for (id, value) in [
        ("model", 1.),
        ("mute", 1.),
        ("mute", 2.),
        ("mute", 3.),
        ("opening", 0.),
        ("mute", 4.),
        ("br_size", 29.),
        ("model", 0.),
        ("ww_exciter", 2.),
        ("jet_length", 0.8),
        ("jet_offset", 0.2),
        ("coverage", 0.7),
        ("air", 0.),
        ("ww_exciter", 0.),
    ] {
        let index = SPEC.wire(&ParamId::new(id)).unwrap();
        assert_no_alloc(|| w.set_param(index as usize, value));
        let x = render(&mut w, 4000);
        assert!((x[0] - last).abs() < 0.08 && rms(&x) > 0.01);
        last = *x.last().unwrap();
    }
}

#[test]
fn trumpet_and_flugelhorn_brighten_without_a_treble_spike_on_middle_c() {
    // Match the three C4 attacks in the listening study. Measure the held
    // partials through 10 kHz with a Hann window, independent of DSP plans.
    let mut w = Wind::default();
    let mut trumpet = [0.; 3];
    for i in [12, 13] {
        apply(&mut w, i);
        for id in ["room", "vibrato", "intonation", "noise"] {
            set(&mut w, id, 0.);
        }
        let mut previous = 0.;
        for (index, velocity) in [35, 78, 119].into_iter().enumerate() {
            w.reset();
            w.note_on(60, velocity);
            let audio = render(&mut w, 24000);
            let mut total = 0.;
            let mut weighted = 0.;
            let mut treble = 0.;
            for k in 1..=38 {
                let freq = f64::from(tuning::hz(60.)) * f64::from(k);
                let mut re = 0.;
                let mut im = 0.;
                for (n, x) in audio[12000..].iter().enumerate() {
                    let angle = std::f64::consts::TAU * n as f64 / 48000.;
                    let (a, b) = (angle * freq).sin_cos();
                    let sample = f64::from(*x) * (1. - (4. * angle).cos());
                    re += sample * a;
                    im += sample * b;
                }
                let power = re * re + im * im;
                total += power;
                weighted += power * freq;
                if freq > 4000. {
                    treble += power;
                }
            }
            let center = weighted / total;
            assert!(center > previous && treble < total * 0.01);
            if i == 12 {
                trumpet[index] = center;
            } else {
                assert!(center < trumpet[index]);
            }
            previous = center;
        }
    }
}
#[test]
fn automatic_key_pressure_only_overrides_the_addressed_key() {
    let mut w = Wind::default();
    set(&mut w, "voices", 1.);
    set(&mut w, "controller", 4.);
    set(&mut w, "spread", 0.);
    w.note_on(60, 80);
    w.note_on(64, 80);
    w.key_pressure(60, 0.);
    // The automatic breath of the clarinet rises within about 100 ms.
    render(&mut w, 12000);
    assert_eq!(w.slots[0].as_ref().unwrap().air, 0.);
    assert!(w.slots[1].as_ref().unwrap().air > 0.4);
    w.note_off(60);
    render(&mut w, 97000);
    assert!(w.motion().breath > 0.4);
    w.note_on(60, 80);
    render(&mut w, 12000);
    assert!(w.motion().breath > 0.4);
}
#[test]
fn mono_priority_keeps_all_keys_until_release() {
    let mut w = Wind::default();
    set(&mut w, "priority", 2.);
    assert_no_alloc(|| {
        for k in 0..=127 {
            w.note_on(k, 82);
        }
        assert_eq!(w.motion().key, 0);
        w.note_off(0);
        assert_eq!(w.motion().key, 1);
        for k in (1..=127).rev() {
            w.note_off(k);
        }
    });
    assert_eq!(w.motion().voices, 0);
    assert_eq!(rms(&render(&mut w, 18000)[15000..]), 0.);
}
#[test]
fn targeted_choke_cuts_only_matching_active_and_released_voices() {
    let mut w = Wind::default();
    set(&mut w, "voices", 1.);
    w.note_on_with_id(60, 80, Some(12), Some(2));
    w.note_on_with_id(64, 80, Some(13), Some(2));
    render(&mut w, 7000);
    w.note_off_with_id(60, Some(12), Some(2));
    w.note_on_with_id(60, 80, Some(14), Some(3));
    assert_no_alloc(|| {
        w.choke_note(Some(60), Some(12), Some(3));
        assert_eq!(w.slots.iter().flatten().count(), 3);
        w.choke_note(Some(60), Some(12), Some(2));
        assert_eq!(w.slots.iter().flatten().count(), 2);
        w.choke_note(None, None, Some(3));
        assert_eq!(w.motion().key, 64);
        assert_eq!(w.motion().voices, 1);
        w.choke_note(Some(64), None, None);
        assert!(w.slots.iter().all(Option::is_none));
    });
}
#[test]
fn interrupted_geometry_changes_start_from_the_rendered_mix() {
    let run = |elapsed, intermediate| {
        let mut w = Wind::default();
        w.note_on(65, 92);
        render(&mut w, 8400);
        set(&mut w, "ww_taper", 1.);
        render(&mut w, elapsed);
        if intermediate {
            set(&mut w, "ww_taper", 0.1);
        }
        set(&mut w, "ww_taper", 0.4);
        render(&mut w, 2400)
    };
    for elapsed in [0, 1, 640, 1439] {
        assert_eq!(run(elapsed, true), run(elapsed, false));
    }
    let mut w = Wind::default();
    w.note_on(65, 92);
    render(&mut w, 8400);
    set(&mut w, "ww_taper", 0.4);
    assert_eq!(run(0, false), render(&mut w, 2400));
}
#[test]
fn one_sample_automation_does_not_accelerate_glide() {
    let mut w = Wind::default();
    set(&mut w, "glide_mode", 1.);
    set(&mut w, "glide", 100.);
    w.note_on(60, 80);
    render(&mut w, 2400);
    w.note_on(72, 80);
    for i in 1..=4800 {
        render(&mut w, 1);
        set(&mut w, "ww_width", if i % 2 == 0 { 0.51 } else { 0.49 });
        let current = w.slots[0].as_ref().unwrap().pitch.current;
        assert!(
            (current - (60. + 12. * i as f32 / 4800.)).abs() < 0.01,
            "{i} {current}"
        );
    }
}
#[test]
fn the_last_partial_fades_at_the_cutoff() {
    let mut w = Wind::default();
    w.activate(8000.);
    for (id, value) in [
        ("ww_size", 64.),
        ("vibrato", 0.),
        ("intonation", 0.),
        ("noise", 0.),
        ("room", 0.),
        ("axis", 0.),
    ] {
        set(&mut w, id, value);
    }
    let mut at = |bend| {
        w.reset();
        w.pitch_bend(bend);
        w.note_on(104, 95);
        rms(&render(&mut w, 3200)[1600..])
    };
    let (a, b, c) = (at(-0.5), at(0.25), at(0.5));
    assert!(a > b && b > 0.001 && c < 1e-6, "{a} {b} {c}");
}

#[test]
fn same_pitch_gates_match_identity_and_wildcards() {
    let mut w = Wind::default();
    set(&mut w, "voices", 1.);
    set(&mut w, "polyphony", 2.);
    assert_no_alloc(|| {
        w.note_on_with_id(60, 80, Some(12), Some(2));
        w.note_on_with_id(60, 80, Some(14), Some(3));
        assert_eq!(w.motion().voices, 2);
        w.key_pressure(60, 0.);
        w.note_off_with_id(60, Some(12), Some(2));
        assert_eq!(w.motion().voices, 1);
        assert_eq!(w.input.keys[60], Some(0.));
        w.note_on_with_id(60, 80, Some(15), Some(3));
        w.note_on_with_id(60, 80, Some(16), Some(3));
        assert_eq!(w.motion().voices, 2);
        w.release_note_gates(None, None, Some(3));
        assert_eq!(w.motion().voices, 0);
        assert_eq!(w.input.keys[60], None);
        w.note_on(60, 80);
        w.note_on(60, 90);
        assert_eq!(w.motion().voices, 1);
    });
}

#[test]
fn mono_fallback_keeps_pressure_but_late_pressure_cannot_mute_a_new_note() {
    let mut w = Wind::default();
    set(&mut w, "controller", 4.);
    w.note_on(60, 80);
    w.key_pressure(60, 0.);
    for k in [63, 67] {
        w.note_on_with_id(k, 80, None, Some(2));
    }
    w.release_note_gates(None, None, Some(2));
    assert_eq!(w.motion().key, 60);
    assert_eq!(w.input.keys[60], Some(0.));
    w.note_off(60);
    w.key_pressure(60, 0.);
    w.note_on(60, 80);
    render(&mut w, 5000);
    assert!(w.motion().breath > 0.4);
}

#[test]
fn retrigger_glides_from_the_rendered_pitch() {
    for n in [37, 64, 4800] {
        let mut w = Wind::default();
        set(&mut w, "legato", 2.);
        set(&mut w, "glide_mode", 2.);
        set(&mut w, "glide", 100.);
        w.note_on(60, 80);
        w.note_on(72, 80);
        render(&mut w, n);
        w.note_on(67, 80);
        let voice = w.slots.iter().flatten().find(|v| v.key == 67).unwrap();
        assert!((voice.pitch.current - (60. + 12. * n as f32 / 4800.)).abs() < 0.001);
    }
}

#[test]
fn one_sample_edits_preserve_breath_and_velocity_time_constants() {
    let mut w = Wind::default();
    set(&mut w, "source", 2.);
    set(&mut w, "breath", 0.);
    w.note_on(60, 20);
    render(&mut w, 64);
    set(&mut w, "breath", 1.);
    w.note_on(62, 127);
    for i in 1..=144 {
        render(&mut w, 1);
        set(&mut w, "ww_width", if i % 2 == 0 { 0.51 } else { 0.49 });
        let v = w.slots[0].as_ref().unwrap();
        let t = i as f32 / 48000.;
        assert!((v.air - (1. - (-t / 0.003).exp())).abs() < 1e-5);
        assert!((v.velocity - (1. - 107. / 127. * (-t / 0.04).exp())).abs() < 1e-5);
    }
}

#[test]
fn flute_anchors_track_the_open_pipe_and_overblow_in_58_ms() {
    let mut w = Wind::default();
    for (index, low) in [(22, 60), (23, 48)] {
        apply(&mut w, index);
        for id in ["noise", "intonation", "room", "vibrato"] {
            set(&mut w, id, 0.);
        }
        let range = Range::from(&w.p);
        assert_eq!(range.low, low);
        if index == 22 {
            assert_eq!(range.high, 96);
        }
        for key in range.low..=range.high {
            w.reset();
            w.note_on(key, 84);
            let audio = render(&mut w, 24000);
            assert_pitch(&audio[14400..], key, 5.);
        }
        for taper in [0., 1.] {
            w.reset();
            set(&mut w, "ww_taper", taper);
            assert_eq!(w.map[low as usize + 11].register, 1);
            w.note_on(low, 80);
            render(&mut w, 9600);
            w.note_on(low + 12, 88);
            assert_eq!(w.motion().register, 2);
            render(&mut w, 1392);
            let voice = w.slots[0].as_ref().unwrap();
            assert!((voice.current_pitch() - f32::from(low) - 6.).abs() < 0.01);
            render(&mut w, 1392);
            assert!(
                (w.slots[0].as_ref().unwrap().current_pitch() - f32::from(low) - 12.).abs() < 0.01
            );
        }
    }
}

#[test]
fn below_the_jet_threshold_only_air_is_audible() {
    let mut w = Wind::default();
    apply(&mut w, 22);
    set(&mut w, "source", 2.);
    set(&mut w, "breath", 0.03);
    for air in [0., 0.5, 1.] {
        w.reset();
        set(&mut w, "air", air);
        w.note_on(72, 32);
        let x = render(&mut w, 6000);
        if air == 0. {
            assert_eq!(rms(&x), 0.);
        } else {
            assert!(rms(&x) > 0.00001);
        }
    }
    set(&mut w, "air", 0.);
    set(&mut w, "breath", 0.2);
    assert!(rms(&render(&mut w, 6000)) > 0.005);
}

#[test]
fn jet_controls_shape_the_tone_and_pressure_raises_the_centroid() {
    let mut w = Wind::default();
    for (index, key) in [(22, 72.), (23, 60.)] {
        apply(&mut w, index);
        let centroid = |w: &Wind, pressure| {
            let spectrum = spectrum::plan(&w.p, &w.bank, key).get(&w.bank, 0.5, pressure);
            let power = spectrum.iter().map(|a| a * a).sum::<f32>();
            spectrum
                .iter()
                .enumerate()
                .map(|(i, a)| (i + 1) as f32 * a * a)
                .sum::<f32>()
                / power
        };
        assert!(centroid(&w, 0.9) > centroid(&w, 0.1));
        for id in ["jet_length", "jet_offset", "coverage"] {
            set(&mut w, id, 0.);
            let a = centroid(&w, 0.6);
            set(&mut w, id, 1.);
            assert!((centroid(&w, 0.6) - a).abs() > 0.001, "{id}");
            set(&mut w, id, 0.5);
        }
    }
}

#[test]
fn range_edits_start_at_the_event_and_keep_the_retuned_pitch_after_release() {
    let mut w = Wind::default();
    apply(&mut w, 12);
    set(&mut w, "glide_mode", 2.);
    set(&mut w, "glide", 100.);
    w.note_on(72, 80);
    render(&mut w, 37);
    set(&mut w, "br_size", 22.);
    let target = f32::from(w.motion().note);
    assert_ne!(target, 72.);
    assert_eq!(w.slots[0].as_ref().unwrap().current_pitch(), 72.);
    render(&mut w, 720);
    assert!((w.slots[0].as_ref().unwrap().current_pitch() - (target + 72.) * 0.5).abs() < 0.001);
    w.note_off(72);
    render(&mut w, 24000);
    assert!(w.slots.iter().all(Option::is_none));
    w.note_on(38, 80);
    assert_eq!(w.slots[0].as_ref().unwrap().current_pitch(), target);
}

#[test]
fn timbre_edits_do_not_restart_valves_or_slide_travel() {
    let mut w = Wind::default();
    apply(&mut w, 12);
    w.note_on(58, 90);
    w.note_on(64, 90);
    render(&mut w, 288);
    set(&mut w, "mute", 1.);
    render(&mut w, 288);
    assert_eq!(w.motion().valves, [0., 1., 0., 0.]);
    apply(&mut w, 14);
    w.note_on(46, 90);
    w.note_on(40, 90);
    render(&mut w, 1020);
    set(&mut w, "bell", 0.7);
    render(&mut w, 1020);
    assert!((w.motion().slide - 3.).abs() < 0.01);
}

#[test]
fn the_monitor_tracks_the_latest_voice_and_clears_its_history() {
    let mut w = Wind::default();
    let tap = w.tap().unwrap();
    tap.want_frames(1 << 20);
    set(&mut w, "voices", 1.);
    w.note_on(60, 86);
    w.note_on(66, 106);
    let mut pose = [0.; 16];
    for _ in 0..50 {
        render(&mut w, 1024);
    }
    tap.read_latest(&mut pose).unwrap();
    assert_eq!(pose[..3], [2., 66., 1.]);
    assert!((0.0..=8.).contains(&pose[4]));
    assert!(pose[8..].iter().all(|v| *v > 1.));
    w.reset();
    render(&mut w, 64);
    tap.read_latest(&mut pose).unwrap();
    assert_eq!(pose, [0.; 16]);
    for index in [12, 14, 16, 22] {
        apply(&mut w, index);
        w.note_on(58, 100);
        render(&mut w, 4096);
        tap.read_latest(&mut pose).unwrap();
        let now = w.motion();
        assert_eq!(pose[1], f32::from(now.note));
        assert_eq!(pose[2], f32::from(now.register));
        match index {
            14 => assert_eq!(pose[4], now.slide),
            22 => assert!((0.0..=8.).contains(&pose[4])),
            _ => assert_eq!(pose[4..8], now.valves),
        }
    }
}

#[test]
#[ignore = "same-machine DSP comparison"]
fn dsp_baseline() {
    use komponist_device_core::testing::{Effect, baseline};
    let device = Effect::new(&crate::SPEC, crate::dsp);
    baseline::report(device, "Clarinet", &[60, 67]);
    baseline::report(device, "Trumpet", &[60, 67]);
    baseline::report(device, "Flute", &[60, 67]);
}

#[test]
fn instrument_output_level() {
    komponist_device_core::testing::assert_instrument_level(&crate::SPEC, crate::dsp, "Trumpet");
}

// Automatic breath, breath noise and slurs (#737). The targets are the
// measurements of the CC0 recordings in the wind-breath proposal (internal
// notes).

fn preset(name: &str) -> Wind {
    let index = SPEC.presets().iter().position(|p| p.name == name).unwrap();
    let mut w = Wind::default();
    apply(&mut w, index);
    set(&mut w, "vibrato", 0.);
    set(&mut w, "room", 0.);
    w
}
/// Level in dB of 10 ms windows every millisecond, mono.
fn envelope(w: &mut Wind, ms: usize) -> Vec<f32> {
    let x = render(w, ms * 48 + 480);
    (0..ms)
        .map(|i| 20. * rms(&x[i * 48..i * 48 + 480]).max(1e-9).log10())
        .collect()
}
/// Rise from −30 to −3 dB relative to the early sustain, in ms.
fn rise_ms(e: &[f32]) -> usize {
    let peak = e.iter().copied().fold(f32::MIN, f32::max);
    let on = e.iter().position(|&v| v > peak - 40.).unwrap();
    let mut sustain = e[on + 300..on + 1000].to_vec();
    sustain.sort_by(f32::total_cmp);
    let reference = sustain[sustain.len() / 2];
    let cross = |db: f32| e.iter().position(|&v| v > reference + db).unwrap();
    cross(-3.) - cross(-30.)
}

#[test]
fn automatic_rise_follows_the_measured_family_times() {
    // Preset, key, rise at velocity 40 and 110 in ms: proposal table for the
    // studied four, the same measurement on the other recordings.
    for (name, key, soft, loud) in [
        ("Clarinet", 58, 140, 67),
        ("Tenor Sax", 52, 52, 28),
        ("Flute", 69, 145, 60),
        ("Trumpet", 63, 43, 50),
        ("Oboe", 69, 50, 59),
        ("Bassoon", 46, 79, 38),
        ("Horn", 53, 72, 72),
        ("Trombone", 46, 65, 76),
        ("Tuba", 34, 52, 135),
    ] {
        for (velocity, target) in [(40, soft), (110, loud)] {
            let mut w = preset(name);
            w.note_on(key, velocity);
            let rise = rise_ms(&envelope(&mut w, 1400)) as f32;
            let target = target as f32;
            assert!(
                (rise - target).abs() <= 0.2 * target + 6.,
                "{name} at velocity {velocity}: {rise} ms, measured {target} ms"
            );
        }
    }
}

#[test]
fn velocity_spans_the_recorded_breath_and_dynamics_scales_it() {
    let held = |name: &str, velocity: u8, dynamics: f64| {
        let mut w = preset(name);
        set(&mut w, "breathing", 0.);
        set(&mut w, "dynamics", dynamics);
        w.note_on(60, velocity);
        render(&mut w, 24_000);
        w.motion().breath
    };
    for (name, soft, loud) in [("Clarinet", 0.25, 0.95), ("Trumpet", 0.3, 0.94)] {
        // Within the trend and the note's own level offset.
        let near = |breath: f32, target: f32| (breath / target).log10().abs() * 20. < 1.6;
        assert!(near(held(name, 40, 1.), soft), "{name} p");
        assert!(near(held(name, 20, 1.), soft), "{name} below p");
        assert!(near(held(name, 110, 1.), loud), "{name} f");
        assert!(near(held(name, 75, 1.), 0.5 * (soft + loud)), "{name} mf");
        let middle = 0.5 * (soft + loud);
        assert!(near(held(name, 40, 0.), middle) && near(held(name, 110, 0.), middle));
    }
}

#[test]
fn the_fluctuation_is_random_bounded_and_reproducible() {
    let n = 200_000;
    let at = |seed, i: usize| breath::wander(seed, i as f32 * 0.001);
    let x: Vec<f32> = (0..n).map(|i| at(7, i)).collect();
    let mean = x.iter().sum::<f32>() / n as f32;
    let sd = (x.iter().map(|v| (v - mean).powi(2)).sum::<f32>() / n as f32).sqrt();
    assert!((0.9..1.1).contains(&sd), "sd {sd}");
    assert!(x.iter().all(|v| v.abs() < 2.5));
    // Slow: neighbouring milliseconds barely differ, and nothing repeats
    // after a second the way the former two sines did.
    let step = (1..n).map(|i| (x[i] - x[i - 1]).powi(2)).sum::<f32>() / n as f32;
    assert!(step.sqrt() < 0.03);
    let lag = 1000;
    let corr = (lag..n).map(|i| x[i] * x[i - lag]).sum::<f32>() / (n - lag) as f32;
    assert!(corr.abs() < 0.1, "correlation after 1 s: {corr}");
    assert_eq!(at(7, 1234), x[1234]);
    assert_ne!(at(8, 1234), x[1234]);
    // Each note of a phrase gets its own contour; a reset repeats the phrase.
    let notes = |w: &mut Wind| {
        let mut out = Vec::new();
        for _ in 0..2 {
            w.note_on(62, 90);
            out.push(envelope(w, 800));
            w.note_off(62);
            render(w, 24_000);
        }
        out
    };
    let mut w = preset("Clarinet");
    let first = notes(&mut w);
    let spread = first[0][300..]
        .iter()
        .zip(&first[1][300..])
        .map(|(a, b)| (a - b).abs())
        .fold(0., f32::max);
    assert!(spread > 0.1, "repeated notes differ by {spread} dB");
    w.reset();
    assert_eq!(notes(&mut w), first);
}

#[test]
fn slurs_dip_the_breath_briefly_and_are_block_independent() {
    for (name, depth, length) in [
        ("Trumpet", 0.3, 45),
        ("Clarinet", 0.85, 25),
        ("Flute", 0.85, 25),
    ] {
        let mut w = preset(name);
        set(&mut w, "breathing", 0.);
        w.note_on(67, 80);
        render(&mut w, 24_000);
        let before = w.motion().breath;
        w.note_on(71, 80);
        let mut air = Vec::new();
        for _ in 0..100 {
            render(&mut w, 48);
            air.push(w.motion().breath / before);
        }
        let low = air.iter().copied().fold(f32::MAX, f32::min);
        let at = air.iter().position(|&a| a == low).unwrap();
        assert!((low - depth).abs() < 0.06, "{name}: dip to {low}");
        assert!(
            (length / 3..length).contains(&at),
            "{name}: lowest at {at} ms"
        );
        assert!(
            air[length + 15] > 0.93,
            "{name}: {} after the dip",
            air[length + 15]
        );
    }
    // A breath controller keeps its own course through the slur.
    let mut w = preset("Trumpet");
    set(&mut w, "source", 1.);
    w.controller(0, 2, 90);
    w.note_on(67, 80);
    render(&mut w, 24_000);
    w.note_on(71, 80);
    render(&mut w, 1000);
    assert!((w.motion().breath - 90. / 127.).abs() < 0.001);
    // A slurred phrase with releases renders the same for every host block.
    let phrase = |block: usize| {
        let mut w = preset("Trumpet");
        let mut out = Vec::new();
        let mut l = vec![0.; block];
        let mut r = vec![0.; block];
        for (i, key) in [60, 64, 67, 65, 62].into_iter().enumerate() {
            w.note_on(key, 70 + 8 * i as u8);
            if i > 0 {
                w.note_off([60, 64, 67, 65][i - 1]);
            }
            for _ in 0..12_000 / block {
                w.process([&[]; 2], [&mut l, &mut r]);
                out.extend_from_slice(&l);
            }
        }
        w.note_off(62);
        for _ in 0..12_000 / block {
            w.process([&[]; 2], [&mut l, &mut r]);
            out.extend_from_slice(&l);
        }
        out
    };
    assert!(phrase(48) == phrase(16));
}

#[test]
fn the_automatic_breath_fades_within_70_ms_of_the_note_off() {
    let mut w = preset("Tenor Sax");
    w.note_on(55, 90);
    render(&mut w, 24_000);
    w.note_off(55);
    render(&mut w, 48 * 35);
    let half = w.slots.iter().flatten().next().unwrap().air;
    render(&mut w, 48 * 36);
    let end: Vec<f32> = w.slots.iter().flatten().map(|v| v.air).collect();
    assert!(half > 0.1 && half < 0.4, "{half}");
    // Only the 3 ms control smoothing is left.
    assert!(end.iter().all(|&a| a < 0.005), "{end:?}");
    // A controller's breath is left to the player.
    let mut w = preset("Tenor Sax");
    set(&mut w, "source", 1.);
    w.controller(0, 2, 100);
    w.note_on(55, 90);
    render(&mut w, 24_000);
    w.note_off(55);
    render(&mut w, 48 * 71);
    let left = w.slots.iter().flatten().next().unwrap().air;
    assert!((left - 100. / 127.).abs() < 0.001);
}

/// Power (dB) of `x` averaged over DFT bins in [lo, hi) Hz.
fn band_power(x: &[f32], lo: f32, hi: f32) -> f32 {
    let n = x.len();
    let window: Vec<f32> = (0..n)
        .map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / n as f32).cos())
        .collect();
    let mut sum = 0.;
    let mut count = 0;
    let mut f = lo;
    while f < hi {
        let w = std::f64::consts::TAU * f64::from(f) / 48000.;
        let (mut re, mut im) = (0., 0.);
        for (i, (&v, &h)) in x.iter().zip(&window).enumerate() {
            let (s, c) = (w * i as f64).sin_cos();
            re += f64::from(v * h) * c;
            im += f64::from(v * h) * s;
        }
        sum += re * re + im * im;
        count += 1;
        f += (hi - lo) / 24.;
    }
    10. * (sum / f64::from(count)).log10() as f32
}

#[test]
fn breath_noise_has_the_measured_spectrum_and_follows_the_breath() {
    // Inter-harmonic band levels of the recordings at 0.7, 3.2, 7 and 14 kHz
    // relative to the lowest band (proposal measurements.json).
    for (name, key, recording) in [
        ("Clarinet", 58, [-50.7, -54.9, -63.5, -69.8]),
        ("Tenor Sax", 52, [-53.6, -62.6, -68.6, -77.9]),
        ("Flute", 69, [-59.0, -61.5, -69.8, -76.0]),
        ("Trumpet", 63, [-43.0, -48.7, -66.8, -80.6]),
    ] {
        // The partials do not depend on the noise, so the difference of two
        // renders is the breath noise alone.
        let held = |noise: f64| {
            let mut w = preset(name);
            set(&mut w, "noise", noise);
            w.note_on(key, 100);
            render(&mut w, 36_000)[24_000..].to_vec()
        };
        let tone = held(0.);
        let noise: Vec<f32> = held(1.).iter().zip(&tone).map(|(a, b)| a - b).collect();
        let bands = [
            (0., 2000.),
            (2000., 5000.),
            (5000., 10000.),
            (10000., 20000.),
        ]
        .map(|(lo, hi)| band_power(&noise, lo, hi));
        for i in 1..4 {
            let got = bands[i] - bands[0];
            let want = recording[i] - recording[0];
            // The recordings were measured between the partials, this is the
            // mean over each band, hence the tolerance. The former
            // differentiated noise rose with frequency, 20–40 dB off.
            assert!(
                (got - want).abs() < 5.,
                "{name} band {i}: {got} dB, measured {want} dB"
            );
        }
        // Noise = 1 is the measured level: well below the tone, clearly there.
        let ratio = 20. * (rms(&noise) / rms(&tone)).log10();
        assert!(
            (-45.0..-20.).contains(&ratio),
            "{name}: noise {ratio} dB re tone"
        );
        // Half the breath, half the noise.
        let mut w = preset(name);
        set(&mut w, "source", 2.);
        let level = |w: &mut Wind, breath: f64| {
            set(w, "breath", breath);
            set(w, "noise", 0.);
            w.reset();
            w.note_on(key, 100);
            let a = render(w, 24_000);
            set(w, "noise", 1.);
            w.reset();
            w.note_on(key, 100);
            let b = render(w, 24_000);
            let d: Vec<f32> = a.iter().zip(&b).map(|(a, b)| a - b).collect();
            rms(&d[12_000..])
        };
        let ratio = level(&mut w, 0.4) / level(&mut w, 0.8);
        assert!((ratio - 0.5).abs() < 0.03, "{name}: {ratio}");
    }
}

#[test]
fn clarinet_slurs_cross_the_register_break_without_a_hole() {
    // Register 2 starts at B♭4 (70) on the Clarinet preset.
    for (from, to) in [(69, 72), (72, 70), (70, 69)] {
        let mut w = preset("Clarinet");
        set(&mut w, "breathing", 0.);
        w.note_on(65, 80);
        render(&mut w, 12_000);
        w.note_on(from, 80);
        w.note_off(65);
        let e = envelope(&mut w, 500);
        w.note_on(to, 80);
        w.note_off(from);
        let mut pitch = Vec::new();
        let mut after = Vec::new();
        for _ in 0..200 {
            after.push(20. * rms(&render(&mut w, 48)).max(1e-9).log10());
            pitch.push(
                w.slots
                    .iter()
                    .flatten()
                    .find(|v| v.release.is_none())
                    .unwrap()
                    .current_pitch(),
            );
        }
        let level = e[380..480].iter().sum::<f32>() / 100.;
        // Five-millisecond RMS around the slur, as transitions.py measures it.
        let dip = after
            .chunks(5)
            .take(20)
            .map(|c| c.iter().sum::<f32>() / 5.)
            .fold(f32::MAX, f32::min)
            - level;
        assert!(dip > -3., "{from}→{to}: dip {dip} dB");
        let settled = pitch
            .iter()
            .position(|&p| (p - to as f32).abs() < 0.2)
            .unwrap();
        assert!(settled <= 60, "{from}→{to}: pitch after {settled} ms");
    }
}
