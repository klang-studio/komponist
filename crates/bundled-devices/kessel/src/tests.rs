//! Kessel's tests (concept §7): the device contract, the wire table, the card, real-time safety
//! and the physics of every object.

use std::collections::BTreeMap;

use komponist_device_core::InternalProcessor;
use komponist_device_core::testing::{RATE, assert_processor_does_not_allocate};
use komponist_i18n::Lang;
use komponist_model::params::layout::{CellParam, LayoutError, validate};
use komponist_model::params::{ParamContext, ParamId};

use crate::engine::{Art, Engine};
use crate::layout::TOM_VIEW;
use crate::params::{BLOCK, Obj, routes};
use crate::{SPEC, dsp};

// ---------------------------------------------------------------------------------------------
// Contract

#[test]
fn every_parameter_has_a_unique_slot_in_its_objects_block() {
    let mut seen = BTreeMap::new();
    for (wire, (obj, slot)) in routes().into_iter().enumerate() {
        assert!(slot < BLOCK, "wire {wire}: slot {slot}");
        let concept = obj.block_start() + slot;
        if let Some(other) = seen.insert(concept, wire) {
            panic!("wires {other} and {wire} share concept number {concept}");
        }
        let id = SPEC.params()[wire].id.as_str().to_owned();
        let prefix_ok = match obj {
            Obj::Tom1 => id.starts_with("tom1_") || id == "toms_model",
            Obj::Snare => id.starts_with("snare_") || id.starts_with("clap_"),
            o => id.starts_with(&format!("{}_", o.prefix())),
        };
        assert!(prefix_ok, "{id} sits in the block of {obj:?}");
        // Slots 0–3 are model, tuning, pan, level; 4–19 acoustic; 20–33 analog.
        if id.contains("analog") {
            assert!((20..34).contains(&slot), "{id}: analog slot {slot}");
        } else if obj != Obj::Kit && slot >= 4 {
            assert!((4..20).contains(&slot), "{id}: acoustic slot {slot}");
        }
    }
}

#[test]
fn wire_ids_follow_the_table() {
    let wires: Vec<(String, usize)> = SPEC
        .params()
        .iter()
        .enumerate()
        .map(|(w, p)| (p.id.as_str().to_owned(), w))
        .collect();
    let pairs: Vec<(&str, usize)> = wires.iter().map(|(k, w)| (k.as_str(), *w)).collect();
    komponist_device_core::testing::assert_wire_ids(&SPEC, &pairs);
    assert_eq!(SPEC.params()[0].id.as_str(), "kick_model");
}

/// The device contract of `assert_spec_contract`, with the toms' switch in the context and
/// without the page limit: Kessel has a kit page and six pad tabs, which the native pad bank
/// allows (pages = pads + overview) but the generic layout check caps at five.
#[test]
fn the_spec_meets_the_device_contract() {
    let known = |p: &ParamId| SPEC.wire(p).is_some();
    for lang in [Lang::De, Lang::En] {
        for tom in ["1", "2", "3"] {
            let context = ParamContext::new().with(TOM_VIEW, tom);
            let errors: Vec<_> = validate(SPEC.layout_in(lang), &context, &known)
                .into_iter()
                .filter(|e| !matches!(e, LayoutError::TooManyPages(7)))
                .collect();
            assert!(errors.is_empty(), "{lang:?} tom {tom}: {errors:?}");
        }
    }
    let params = SPEC.params();
    for (n, p) in params.iter().enumerate() {
        assert!(params[..n].iter().all(|q| q.id != p.id), "{} twice", p.id);
        let (min, max) = p.range();
        assert!((min..=max).contains(&p.default), "{}", p.id);
        assert_eq!(p.snap(p.default), p.default, "{}", p.id);
        assert!(
            !p.name.is_empty() && !p.format(p.default).is_empty(),
            "{}",
            p.id
        );
        assert!(p.automatable, "{} is not automatable", p.id);
    }
    let defaults = SPEC.defaults();
    let state = SPEC.encode_state(&defaults);
    assert_eq!(SPEC.decode_state(Some(&state)).unwrap(), defaults);
    let json: serde_json::Value = serde_json::from_slice(&state).unwrap();
    for p in params {
        assert!(json["params"][p.id.as_str()].is_number(), "{}", p.id);
    }
    for (index, preset) in SPEC.presets().iter().enumerate() {
        let values = SPEC.preset_values(index).unwrap();
        let state = SPEC.preset_state(None, index).unwrap();
        assert_eq!(
            SPEC.decode_state(Some(&state)).unwrap(),
            values,
            "{}",
            preset.name
        );
        assert_eq!(SPEC.loaded_preset(Some(&state)), Some((index, false)));
        for model in [
            "kick_model",
            "snare_model",
            "toms_model",
            "hats_model",
            "ride_model",
            "crash_model",
        ] {
            assert!(
                preset.changes.iter().any(|(k, _)| *k == model),
                "{} does not set {model}",
                preset.name
            );
        }
    }
}

/// Every parameter is on the card exactly once: as a cell, as one side of a cell that follows
/// the model switch, or (for the toms) through the tom switch.
#[test]
fn every_parameter_is_on_the_card_once() {
    let mut shown: BTreeMap<String, usize> = BTreeMap::new();
    let mut add = |id: String| *shown.entry(id).or_default() += 1;
    for page in &SPEC.layout().pages {
        for cell in &page.cells {
            let expand = |t: &str| -> Vec<String> {
                if t.contains(&format!("{{{TOM_VIEW}}}")) {
                    (1..=3)
                        .map(|n| t.replace(&format!("{{{TOM_VIEW}}}"), &n.to_string()))
                        .collect()
                } else {
                    vec![t.to_owned()]
                }
            };
            match &cell.param {
                CellParam::Id(id) => add(id.as_str().to_owned()),
                CellParam::Template(t) => expand(t).into_iter().for_each(&mut add),
                CellParam::PerValue { ids, .. } => {
                    for id in ids.iter().flatten() {
                        expand(id).into_iter().for_each(&mut add);
                    }
                }
                _ => {}
            }
        }
    }
    for p in SPEC.params() {
        assert_eq!(shown.get(p.id.as_str()), Some(&1), "{}", p.id);
    }
    assert_eq!(shown.len(), SPEC.params().len(), "unknown ids on the card");
}

#[test]
fn processing_and_reset_do_not_allocate() {
    assert_processor_does_not_allocate(&SPEC, |values| {
        InternalProcessor::from_dsp(&SPEC, values, dsp())
    });
}

// ---------------------------------------------------------------------------------------------
// Helpers

/// An engine at `rate` with `set` applied (model id, plain value).
pub(crate) fn engine_with(rate: f32, set: &[(&str, f64)]) -> Engine {
    let mut e = Engine::new(rate);
    for (key, value) in set {
        let wire = SPEC
            .wire(&ParamId::new(*key))
            .unwrap_or_else(|| panic!("no {key}")) as usize;
        e.set_param(wire, SPEC.params()[wire].snap(*value));
    }
    e
}

/// Renders `frames` of stereo output, inside `assert_no_alloc`.
pub(crate) fn render(e: &mut Engine, frames: usize) -> [Vec<f32>; 2] {
    let mut l = vec![0.0; frames];
    let mut r = vec![0.0; frames];
    assert_no_alloc::assert_no_alloc(|| {
        let mut at = 0;
        while at < frames {
            let n = (frames - at).min(256);
            e.process([&mut l[at..at + n], &mut r[at..at + n]]);
            at += n;
        }
    });
    [l, r]
}

/// The mono sum.
pub(crate) fn mono(x: &[Vec<f32>; 2]) -> Vec<f32> {
    x[0].iter().zip(&x[1]).map(|(a, b)| 0.5 * (a + b)).collect()
}

pub(crate) fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
}

/// A strike of `art` at MIDI velocity `vel`, then `frames` of output (mono).
pub(crate) fn strike(e: &mut Engine, art: Art, vel: u8, frames: usize) -> Vec<f32> {
    assert_no_alloc::assert_no_alloc(|| e.strike(art, vel));
    mono(&render(e, frames))
}

#[test]
fn every_note_of_the_map_sounds_in_both_models_and_others_do_not() {
    let models = ["kick", "snare", "toms", "hats", "ride", "crash"];
    for model in [0.0, 1.0] {
        let set: Vec<(String, f64)> = std::iter::once(("kit_room".to_owned(), 0.0))
            .chain(models.iter().map(|m| (format!("{m}_model"), model)))
            .collect();
        let set: Vec<(&str, f64)> = set.iter().map(|(k, v)| (k.as_str(), *v)).collect();
        for key in 0..128u8 {
            if let Some(art) = crate::engine::art_of(key) {
                let mut e = engine_with(RATE, &set);
                let y = strike(&mut e, art, 100, 9600);
                assert!(
                    rms(&y) > 1e-4,
                    "model {model}: key {key} ({art:?}) is silent"
                );
            }
        }
    }
    let mut d = dsp();
    d.activate(RATE);
    for key in (0..128u8).filter(|k| crate::engine::art_of(*k).is_none()) {
        d.note_on(key, 100);
    }
    let mut out = [vec![0.0; 4800], vec![0.0; 4800]];
    let [l, r] = &mut out;
    d.process([&[], &[]], [l, r]);
    assert!(out[0].iter().all(|v| *v == 0.0), "an unmapped note sounded");
}

// ---------------------------------------------------------------------------------------------
// Analysis helpers

/// Magnitude spectrum (Blackman–Harris window) of `x`, padded to a power of two.
fn spectrum(x: &[f32]) -> Vec<f32> {
    let n = x.len().next_power_of_two();
    let mut buf = vec![0.0f32; n];
    let m = x.len() as f32;
    for (i, (b, v)) in buf.iter_mut().zip(x).enumerate() {
        let t = 2.0 * std::f32::consts::PI * i as f32 / m;
        let w = 0.35875 - 0.48829 * t.cos() + 0.14128 * (2.0 * t).cos() - 0.01168 * (3.0 * t).cos();
        *b = v * w;
    }
    let fft = realfft::RealFftPlanner::<f32>::new().plan_fft_forward(n);
    let mut out = fft.make_output_vec();
    fft.process(&mut buf, &mut out).unwrap();
    out.iter().map(|c| c.norm()).collect()
}

/// Spectral centroid (Hz) of `x` at `RATE`.
fn centroid(x: &[f32]) -> f32 {
    let s = spectrum(x);
    let bin = RATE / (2 * (s.len() - 1)) as f32;
    let (mut a, mut b) = (0.0, 0.0);
    for (k, m) in s.iter().enumerate() {
        a += k as f32 * bin * m * m;
        b += m * m;
    }
    a / b.max(1e-30)
}

/// RMS of 10 ms windows, in dB.
fn envelope_db(x: &[f32]) -> Vec<f32> {
    x.chunks((RATE / 100.0) as usize)
        .map(|c| 20.0 * rms(c).max(1e-12).log10())
        .collect()
}

/// The frequency of the strongest component between `lo` and `hi` (Hz), by a fine Goertzel scan.
fn peak_freq(x: &[f32], lo: f32, hi: f32) -> f32 {
    let mut best = (0.0, lo);
    let mut f = lo;
    while f <= hi {
        let w = 2.0 * std::f64::consts::PI * f64::from(f) / f64::from(RATE);
        let (mut re, mut im) = (0.0f64, 0.0f64);
        for (i, v) in x.iter().enumerate() {
            let a = w * i as f64;
            re += f64::from(*v) * a.cos();
            im += f64::from(*v) * a.sin();
        }
        let p = re * re + im * im;
        if p > best.0 {
            best = (p, f);
        }
        f *= 2f32.powf(0.5 / 1200.0);
    }
    best.1
}

fn cents(a: f32, b: f32) -> f32 {
    1200.0 * (a / b).log2()
}

/// Two renders of the same strikes, with one parameter changed in the second.
fn differs(base: &[(&str, f64)], change: (&str, f64), art: Art) -> f32 {
    let mut a = engine_with(RATE, base);
    let mut changed: Vec<(&str, f64)> = base.to_vec();
    changed.push(change);
    let mut b = engine_with(RATE, &changed);
    let ya = strike(&mut a, art, 110, 24_000);
    let yb = strike(&mut b, art, 110, 24_000);
    ya.iter()
        .zip(&yb)
        .map(|(p, q)| (p - q).abs())
        .fold(0.0, f32::max)
}

// ---------------------------------------------------------------------------------------------
// Physics

#[test]
fn a_membrane_sounds_its_tuning_within_10_cents() {
    use crate::membrane::{Membrane, MembraneSpec, Stroke};
    for f0 in [55.0, 110.0, 220.0] {
        let mut m = Membrane::new(24, RATE, 7);
        m.configure(MembraneSpec {
            f0,
            modes: 24,
            pitch_drop: 0.0,
            pairs: 0,
            reso_gain: 0.0,
            coupling: 0.0,
            wires: 0.0,
            click: 0.0,
            stick: 0.0,
            ..MembraneSpec::default()
        });
        m.strike(Stroke::Hit, 0.3);
        let mut y = vec![0.0; RATE as usize];
        for c in y.chunks_mut(64) {
            m.render(&[], c);
        }
        let f = peak_freq(&y[4800..], f0 * 0.9, f0 * 1.1);
        assert!(cents(f, f0).abs() < 10.0, "f0 {f0}: sounds {f} Hz");
        assert!(cents(m.fundamental(), f0).abs() < 10.0);
    }
}

/// The kit's tuning moves every tuned part after its first hit, whether its own parameters
/// changed or not (F02): two engines play the same first hit, then one gets kit tuning +12, the
/// other kit tuning 0, and the second hit sounds an octave higher (its fundamental within
/// 50 cents), with and without a reset in between.
#[test]
fn the_kit_tuning_retunes_every_part_after_its_first_hit() {
    use crate::engine::{kick_spec, snare_spec};
    let defaults = Engine::new(RATE);
    let kick = defaults.values(crate::params::Obj::Kick as usize);
    let snare = defaults.values(crate::params::Obj::Snare as usize);
    // Part, model parameter, model, the fundamental at kit tuning 0.
    let mut parts = vec![
        (Art::Kick, "kick_model", 0.0, kick_spec(&kick, 0.0).f0),
        (Art::Kick, "kick_model", 1.0, 49.0),
        (Art::Snare, "snare_model", 0.0, snare_spec(&snare, 0.0).f0),
        (Art::Snare, "snare_model", 1.0, 185.0),
    ];
    for i in 0..3 {
        parts.push((Art::Tom(i), "toms_model", 0.0, crate::toms::NOMINAL[i]));
        parts.push((Art::Tom(i), "toms_model", 1.0, [196.0, 147.0, 98.0][i]));
    }
    let tune = SPEC.wire(&ParamId::new("kit_tune")).unwrap() as usize;
    for (art, model, m, f0) in parts {
        for reset in [true, false] {
            let set = [("kit_room", 0.0), ("kit_resonance", 0.0), (model, m)];
            let mut a = engine_with(RATE, &set);
            let mut b = engine_with(RATE, &set);
            for e in [&mut a, &mut b] {
                strike(e, art, 100, 4800);
                if reset {
                    e.reset();
                }
            }
            a.set_param(tune, 0.0);
            b.set_param(tune, 12.0);
            let ya = strike(&mut a, art, 100, 9600);
            let yb = strike(&mut b, art, 100, 9600);
            let case = format!("{art:?} model {m}, reset {reset}");
            assert!(ya != yb, "{case}: kit tuning +12 changed nothing");
            if reset {
                // After the attack, where the pitch drop has settled.
                let fa = peak_freq(&ya[2400..], 0.85 * f0, 1.18 * f0);
                let fb = peak_freq(&yb[2400..], 1.7 * f0, 2.36 * f0);
                let up = cents(fb, fa);
                assert!(
                    (up - 1200.0).abs() < 50.0,
                    "{case}: {fa} → {fb} Hz, {up} cents"
                );
            }
        }
    }
}

#[test]
fn velocity_raises_the_spectral_centroid() {
    use crate::membrane::{Membrane, Stroke};
    // The snare's membrane, as the spike measured it: 0.5 s after strikes of rising force.
    let e = Engine::new(RATE);
    let spec = crate::engine::snare_spec(&e.values(Obj::Snare as usize), 0.0);
    let c: Vec<f32> = [0.2f32, 0.6, 1.0]
        .iter()
        .map(|&v| {
            let mut m = Membrane::new(80, RATE, 3);
            m.configure(spec);
            m.strike(Stroke::Hit, v);
            let mut y = vec![0.0; 24_000];
            for ch in y.chunks_mut(64) {
                m.render(&[], ch);
            }
            centroid(&y)
        })
        .collect();
    assert!(c[0] < c[1] && c[1] < c[2], "snare: {c:?}");
    // The recorded and resynthesized cymbals through the engine (the toms follow their
    // recordings, whose centroid hardly moves with force: 92/89/95 Hz on the 18″, spike round 5).
    for art in [Art::Closed, Art::Bow, Art::Crash] {
        let c = |vel| {
            let mut e = engine_with(RATE, &[("kit_room", 0.0), ("kit_overheads", -24.0)]);
            centroid(&strike(&mut e, art, vel, 4800))
        };
        let (soft, hard) = (c(30), c(127));
        assert!(
            hard > soft * 1.05,
            "{art:?}: {soft} Hz soft, {hard} Hz hard"
        );
    }
}

#[test]
fn a_closed_hit_brings_the_open_hat_down_40_db_within_60_ms() {
    use crate::circuit::{Hit, Metal, MetalKind};
    use crate::sampler::{Controls, Cymbal};
    let ms = |t: f32| (t * RATE / 1000.0) as usize;
    // Acoustic: the open recordings alone, closed by a hit of zero loudness.
    let mut c = Cymbal::new(RATE);
    assert!(c.loaded(), "the recordings are missing (git lfs pull)");
    c.hat_open(0.8, 1.0, 1.0, Controls::default());
    let mut y = vec![0.0; ms(400.0)];
    c.render(&mut y[..ms(200.0)]);
    c.hat_closed(0.0, 0.5, 0.0, 1.0, Controls::default());
    c.render(&mut y[ms(200.0)..]);
    let before = rms(&y[ms(190.0)..ms(200.0)]);
    let after = rms(&y[ms(255.0)..ms(265.0)]);
    assert!(
        20.0 * (before / after.max(1e-12)).log10() >= 40.0,
        "acoustic: {before} → {after}"
    );
    // Analog: the engine closes the plates with a strike of force 0.
    let mut m = Metal::new(MetalKind::Hats, RATE, 3);
    m.strike(Hit::Open, 0.8);
    let mut y = vec![0.0; ms(400.0)];
    m.render(&mut y[..ms(200.0)]);
    m.strike(Hit::Closed, 0.0);
    m.render(&mut y[ms(200.0)..]);
    let before = rms(&y[ms(190.0)..ms(200.0)]);
    let after = rms(&y[ms(255.0)..ms(265.0)]);
    assert!(
        20.0 * (before / after.max(1e-12)).log10() >= 40.0,
        "analog: {before} → {after}"
    );
}

#[test]
fn repeated_strikes_stay_finite_without_clicks() {
    for model in [0.0, 1.0] {
        for (art, part) in [
            (Art::Snare, "snare"),
            (Art::Kick, "kick"),
            (Art::Closed, "hats"),
        ] {
            let key = format!("{part}_model");
            let mut e = engine_with(RATE, &[(key.as_str(), model)]);
            let jump = |y: &[f32]| {
                y.windows(2)
                    .map(|w| (w[1] - w[0]).abs())
                    .fold(0.0, f32::max)
            };
            let mut tail = strike(&mut e, art, 1, 1200);
            for i in 0..64 {
                let vel = 60 + (i * 7 % 67) as u8;
                // What a fresh strike at this velocity jumps by, plus the ringing it lands in.
                let mut fresh = engine_with(RATE, &[(key.as_str(), model)]);
                let alone = jump(&strike(&mut fresh, art, vel, 1200));
                let limit = 1.5 * (alone + jump(&tail[960..]));
                let y = strike(&mut e, art, vel, 1200);
                assert!(y.iter().all(|v| v.is_finite()), "{art:?}");
                assert!(
                    y.iter().all(|v| *v == 0.0 || v.abs() > 1e-30),
                    "{art:?}: a denormal"
                );
                assert!(jump(&y) <= limit, "{art:?} model {model}: a click");
                tail = y;
            }
        }
    }
}

#[test]
fn without_resonance_the_snare_stays_silent_under_the_kick() {
    let base = [("kit_room", 0.0), ("kit_resonance", 0.0)];
    assert_eq!(differs(&base, ("snare_level", -24.0), Art::Kick), 0.0);
    let base = [("kit_room", 0.0), ("kit_resonance", 1.0)];
    assert!(differs(&base, ("snare_level", -24.0), Art::Kick) > 0.0);
}

#[test]
fn the_rivets_sizzle_on_the_ride() {
    assert!(differs(&[("kit_room", 0.0)], ("ride_rivets", 1.0), Art::Bow) > 1e-3);
}

#[test]
fn silent_objects_sleep() {
    for model in [0.0, 1.0] {
        let models = ["kick", "snare", "toms", "hats", "ride", "crash"];
        let set: Vec<String> = models.iter().map(|m| format!("{m}_model")).collect();
        let set: Vec<(&str, f64)> = set.iter().map(|k| (k.as_str(), model)).collect();
        let mut e = engine_with(RATE, &set);
        assert!(e.idle());
        for art in [Art::Kick, Art::Snare, Art::Tom(0), Art::Closed, Art::Clap] {
            e.strike(art, 100);
        }
        assert!(!e.idle());
        render(&mut e, 8 * RATE as usize);
        assert!(e.idle(), "model {model}: still awake after 8 s");
    }
}

#[test]
fn the_analog_hat_cluster_does_not_alias_above_minus_90_db() {
    use crate::circuit::{Hit, Metal, MetalKind};
    let fs = 48_000.0;
    for tune in [0.0, 12.0] {
        let mut m = Metal::new(MetalKind::Hats, fs, 5);
        m.tune = tune;
        m.strike(Hit::Open, 1.0);
        let mut y = vec![0.0; 1 << 16];
        m.raw(&mut y);
        let s = spectrum(&y);
        let bin = fs / (2 * (s.len() - 1)) as f32;
        let top = s.iter().copied().fold(0.0, f32::max);
        let mut expected = vec![false; s.len()];
        for f in m.freqs() {
            let mut h = f;
            while h < fs / 2.0 {
                let k = (h / bin).round() as isize;
                for j in (k - 8).max(0)..(k + 9).min(s.len() as isize) {
                    expected[j as usize] = true;
                }
                h += 2.0 * f;
            }
        }
        let worst = s
            .iter()
            .zip(&expected)
            .filter(|(_, e)| !**e)
            .map(|(m, _)| *m)
            .fold(0.0, f32::max);
        let db = 20.0 * (worst / top).log10();
        assert!(db < -90.0, "tune {tune}: alias at {db} dB");
    }
}

#[test]
fn a_model_switch_in_the_tail_does_not_click() {
    for (part, art) in [
        ("kick", Art::Kick),
        ("snare", Art::Snare),
        ("hats", Art::Open),
    ] {
        let key = format!("{part}_model");
        let mut e = engine_with(RATE, &[(key.as_str(), 0.0), ("kit_room", 0.0)]);
        let tail = strike(&mut e, art, 120, 4800);
        let jump = |y: &[f32]| {
            y.windows(2)
                .map(|w| (w[1] - w[0]).abs())
                .fold(0.0, f32::max)
        };
        let before = jump(&tail[2400..]);
        let wire = SPEC.wire(&ParamId::new(key.as_str())).unwrap() as usize;
        e.set_param(wire, 1.0);
        // The next strike latches the model; a soft one keeps the new transient small.
        let y = strike(&mut e, art, 1, 960);
        let peak = tail[2400..].iter().fold(0.0f32, |a, v| a.max(v.abs()));
        assert!(
            jump(&y[..480]) <= 2.0 * before + 0.02 * peak.max(1e-3),
            "{part}"
        );
    }
}

#[test]
fn analog_parts_send_nothing_to_overheads_or_resonance() {
    for (part, art) in [
        ("kick", Art::Kick),
        ("toms", Art::Tom(0)),
        ("snare", Art::Snare),
    ] {
        let key = format!("{part}_model");
        let base = [(key.as_str(), 1.0), ("kit_room", 0.0)];
        assert_eq!(differs(&base, ("kit_overheads", -24.0), art), 0.0, "{part}");
        let base = [(key.as_str(), 0.0), ("kit_room", 0.0)];
        assert!(
            differs(&base, ("kit_overheads", -24.0), art) > 0.0,
            "{part}"
        );
    }
    let base = [
        ("kick_model", 1.0),
        ("toms_model", 1.0),
        ("kit_room", 0.0),
        ("kit_resonance", 1.0),
    ];
    assert_eq!(differs(&base, ("snare_level", -24.0), Art::Kick), 0.0);
}

#[test]
fn clap_onsets_follow_the_spread() {
    use crate::clap::ClapEnsemble;
    let mut last = 0.0;
    for spread_ms in [10.0, 30.0, 60.0, 120.0] {
        let mut c = ClapEnsemble::new(RATE, 9);
        c.hands = 8;
        c.spread = spread_ms / 1000.0;
        c.strike(0.8, 0.0);
        let span = c.onsets.iter().copied().fold(0.0, f32::max);
        assert!(span <= spread_ms / 1000.0, "{spread_ms} ms: {span}");
        assert!(span > last, "the span grows with the spread");
        last = span;
    }
    // The default ensemble: every clapper within 30 ms of the spread window's end.
    let mut c = ClapEnsemble::new(RATE, 9);
    c.strike(0.8, 0.0);
    let mut y = vec![0.0; RATE as usize / 4];
    c.render(&mut y);
    let env = envelope_db(&y);
    let top = env.iter().copied().fold(-200.0, f32::max);
    let on = env.iter().rposition(|e| *e > top - 6.0).unwrap();
    assert!((on as f32) * 0.01 <= c.spread + 0.03, "a burst at {on}0 ms");
}

#[test]
fn the_analog_clap_retriggers_three_or_four_times() {
    use crate::circuit::AnalogClap;
    for spread in [0.006, 0.010, 0.016] {
        let mut c = AnalogClap::new(RATE, 4);
        c.spread = spread;
        c.strike(0.9, 0.0);
        let mut y = vec![0.0; RATE as usize / 10];
        c.render(&mut y);
        // Bursts: the 1 ms envelope crosses half its peak upwards, after falling below a fifth.
        let env: Vec<f32> = y.chunks(48).map(rms).collect();
        let top = env.iter().copied().fold(0.0, f32::max);
        let mut bursts = 0;
        let mut armed = true;
        for e in &env {
            if armed && *e > 0.5 * top {
                bursts += 1;
                armed = false;
            } else if *e < 0.2 * top {
                armed = true;
            }
        }
        assert!(
            (3..=4).contains(&bursts),
            "spread {spread}: {bursts} bursts"
        );
    }
}

#[test]
fn strikes_across_sleep_and_rate_changes_do_not_allocate() {
    let mut d = dsp();
    let mut l = vec![0.0; 512];
    let mut r = vec![0.0; 512];
    for rate in [44_100.0, 96_000.0, 48_000.0] {
        d.activate(rate);
        for round in 0..3 {
            assert_no_alloc::assert_no_alloc(|| {
                for key in [36, 38, 42, 46, 44, 51, 53, 49, 39, 48] {
                    d.note_on(key, 100);
                }
                d.process([&[], &[]], [&mut l, &mut r]);
                // Long enough to fall asleep, then wake with the next round.
                for _ in 0..(round * 400) {
                    d.process([&[], &[]], [&mut l, &mut r]);
                }
                d.choke_note(None, None, None);
            });
        }
    }
}

#[test]
fn the_recordings_load_once_for_every_instance() {
    let instances: Vec<_> = (0..3)
        .map(|_| {
            let mut d = dsp();
            d.activate(RATE);
            d
        })
        .collect();
    assert_eq!(instances.len(), 3);
    assert!(crate::sampler::store().is_ok());
    assert_eq!(crate::sampler::loads(), 1);
}

/// Every part that plays the recordings sounds through its close signal alone in the acoustic
/// model: room, resonance and overheads off, so a silent store cannot hide behind them (F01).
#[test]
fn every_recorded_part_sounds_on_its_own_in_the_acoustic_model() {
    let dry = [
        ("kit_room", 0.0),
        ("kit_resonance", 0.0),
        ("kit_overheads", -24.0),
        ("snare_model", 0.0),
        ("toms_model", 0.0),
        ("hats_model", 0.0),
        ("ride_model", 0.0),
        ("crash_model", 0.0),
    ];
    assert!(crate::sampler::store().is_ok());
    let parts = [
        Art::Closed,
        Art::Open,
        Art::Pedal,
        Art::Bow,
        Art::Bell,
        Art::Crash,
        Art::Tom(0),
        Art::Tom(1),
        Art::Tom(2),
        Art::Clap,
    ];
    for art in parts {
        let mut e = engine_with(RATE, &dry);
        let y = strike(&mut e, art, 100, 9600);
        assert!(rms(&y) > 1e-4, "{art:?} is silent: {}", rms(&y));
    }
}

/// BS.1770 K-weighted loudness (48 kHz) of `x`, ungated (dB).
fn k_loudness(x: &[f32]) -> f32 {
    use crate::filter::Biquad;
    let mut s1 = Biquad::raw(
        [1.535_124_9, -2.691_696_2, 1.198_392_8],
        [-1.690_659_3, 0.732_480_8],
    );
    let mut s2 = Biquad::raw([1.0, -2.0, 1.0], [-1.990_047_5, 0.990_072_25]);
    let acc: f64 = x
        .iter()
        .map(|v| f64::from(s2.run(s1.run(*v))).powi(2))
        .sum();
    (-0.691 + 10.0 * (acc / x.len().max(1) as f64).max(1e-20).log10()) as f32
}

/// The reference strikes of the spike: part, articulation, window (s), target (dB, before the
/// output gain).
const REFERENCE: [(&str, Art, f32, f32); 7] = [
    ("kick", Art::Kick, 1.0, -14.0),
    ("snare", Art::Snare, 1.0, -15.0),
    ("snare", Art::Clap, 1.0, -17.0),
    ("toms", Art::Tom(1), 1.0, -16.0),
    ("hats", Art::Closed, 0.5, -23.0),
    ("ride", Art::Bow, 2.0, -18.0),
    ("crash", Art::Crash, 3.0, -18.0),
];

/// The loudness of a reference strike (velocity 102, about 0.8) with its overheads, without the
/// room and the sympathetic resonance of the other drums, before the output gain.
fn reference_loudness(part: &str, art: Art, window: f32, model: f64) -> f32 {
    let key = format!("{part}_model");
    let mut e = engine_with(
        RATE,
        &[
            (key.as_str(), model),
            ("kit_room", 0.0),
            ("kit_resonance", 0.0),
        ],
    );
    e.strike(art, 102);
    let y = render(&mut e, (window * RATE) as usize);
    let x: Vec<f32> = y[0]
        .iter()
        .zip(&y[1])
        .map(|(l, r)| (l + r) * std::f32::consts::FRAC_1_SQRT_2)
        .collect();
    k_loudness(&x) - 20.0 * crate::engine::OUTPUT.log10()
}

#[test]
fn every_part_meets_its_loudness_target_in_both_models() {
    for (part, art, window, target) in REFERENCE {
        for model in [0.0, 1.0] {
            let l = reference_loudness(part, art, window, model);
            assert!(
                (l - target).abs() < 1.5,
                "{art:?} model {model}: {l:.1} dB, target {target}"
            );
        }
    }
}

/// Prints the trims that meet the targets (`cargo test -p komponist-kessel print_trims --
/// --ignored --nocapture`), to copy into `engine::trim`.
#[test]
#[ignore]
fn print_trims() {
    for (part, art, window, target) in REFERENCE {
        let g: Vec<String> = [0.0, 1.0]
            .iter()
            .map(|&m| {
                let l = reference_loudness(part, art, window, m);
                format!("{:.3}", crate::filter::undb(target - l))
            })
            .collect();
        eprintln!(
            "{art:?}: [{}] (relative to the current trims)",
            g.join(", ")
        );
    }
}

#[test]
fn the_sympathetic_resonance_colours_without_taking_over() {
    for (art, part) in [(Art::Kick, "kick"), (Art::Tom(2), "toms")] {
        let key = format!("{part}_model");
        let level = |res: f64| {
            let mut e = engine_with(
                RATE,
                &[
                    (key.as_str(), 0.0),
                    ("kit_room", 0.0),
                    ("kit_overheads", -24.0),
                    ("kit_resonance", res),
                ],
            );
            e.strike(art, 102);
            k_loudness(&mono(&render(&mut e, RATE as usize)))
        };
        let (dry, wet, full) = (level(0.0), level(0.35), level(1.0));
        eprintln!("{art:?}: dry {dry:.2} default {wet:.2} full {full:.2}");
        assert!(
            wet - dry > 0.02 && wet - dry < 1.0,
            "{art:?}: {dry:.1} → {wet:.1} dB"
        );
        assert!(
            full - dry < 3.0,
            "{art:?}: {dry:.1} → {full:.1} dB at full resonance"
        );
    }
}

/// How much a sympathetic receiver adds to a strike of `art`: two engines with `set`, one with
/// the receiver muted by `mute`, each first plays `prep` (latching the receivers' models) and
/// rings out, then strikes `art`; the largest difference of 24 000 frames.
fn through_receiver(set: &[(&str, f64)], mute: &[(&str, f64)], prep: &[Art], art: Art) -> f32 {
    let muted: Vec<(&str, f64)> = set.iter().chain(mute).copied().collect();
    let [ya, yb] = [set, muted.as_slice()].map(|set| {
        let mut e = engine_with(RATE, set);
        for &p in prep {
            strike(&mut e, p, 110, 96_000);
            render(&mut e, 8192);
        }
        strike(&mut e, art, 110, 24_000)
    });
    ya.iter()
        .zip(&yb)
        .map(|(p, q)| (p - q).abs())
        .fold(0.0, f32::max)
}

/// The sympathetic resonance excites only receivers that play their acoustic model (F04): kick →
/// toms, kick → snare and toms → snare, each with an acoustic receiver (it resonates) and an
/// analog one after its switch has completed or before its first strike (it stays silent).
#[test]
fn only_acoustic_receivers_resonate() {
    let dry = [
        ("kit_resonance", 1.0),
        ("kit_room", 0.0),
        ("kit_overheads", -24.0),
        ("kick_model", 0.0),
    ];
    let toms_muted = [
        ("tom1_level", -24.0),
        ("tom2_level", -24.0),
        ("tom3_level", -24.0),
    ];
    let snare_muted = [("snare_level", -24.0)];
    let toms = [Art::Tom(0), Art::Tom(1), Art::Tom(2)];
    // Receiver, its model parameter, the receiver's mute, the strikes that latch it, the sender.
    type Case<'a> = (&'a str, &'a str, &'a [(&'a str, f64)], &'a [Art], Art);
    let cases: [Case; 3] = [
        ("kick → toms", "toms_model", &toms_muted, &toms, Art::Kick),
        (
            "kick → snare",
            "snare_model",
            &snare_muted,
            &[Art::Snare],
            Art::Kick,
        ),
        (
            "toms → snare",
            "snare_model",
            &snare_muted,
            &[Art::Snare],
            Art::Tom(1),
        ),
    ];
    for (name, model, mute, prep, art) in cases {
        let with = |m: f64| -> Vec<(&str, f64)> {
            dry.iter()
                .copied()
                .chain([
                    (model, m),
                    ("toms_model", if model == "toms_model" { m } else { 0.0 }),
                ])
                .collect()
        };
        let acoustic = through_receiver(&with(0.0), mute, prep, art);
        assert!(acoustic > 1e-6, "{name}: the acoustic receiver is silent");
        let analog = through_receiver(&with(1.0), mute, prep, art);
        assert_eq!(analog, 0.0, "{name}: the analog receiver resonates");
        let unstruck = through_receiver(&with(1.0), mute, &[], art);
        assert_eq!(
            unstruck, 0.0,
            "{name}: the analog receiver resonates before its first strike"
        );
    }
}

/// The snare resonates with its own configuration before its first hit (F05): the first kick
/// already sounds the snare's wires, and after a preset change the next kick sounds the
/// preset's; at resonance 0 the wires change nothing.
#[test]
fn the_snare_resonates_with_its_own_wires_before_its_first_hit() {
    let dry = [
        ("kit_resonance", 1.0),
        ("kit_room", 0.0),
        ("kit_overheads", -24.0),
        ("kick_model", 0.0),
        ("snare_model", 0.0),
    ];
    let largest = |a: &[f32], b: &[f32]| {
        a.iter()
            .zip(b)
            .map(|(p, q)| (p - q).abs())
            .fold(0.0, f32::max)
    };
    let first_kick = |res: f64, wires: f64| {
        let set: Vec<(&str, f64)> = dry
            .iter()
            .copied()
            .chain([("kit_resonance", res), ("snare_wires", wires)])
            .collect();
        let mut e = engine_with(RATE, &set);
        strike(&mut e, Art::Kick, 110, 24_000)
    };
    let wired = largest(&first_kick(1.0, 0.0), &first_kick(1.0, 1.0));
    assert!(
        wired > 1e-6,
        "the first kick does not sound the snare's wires"
    );
    assert_eq!(largest(&first_kick(0.0, 0.0), &first_kick(0.0, 1.0)), 0.0);

    let preset = SPEC
        .presets()
        .iter()
        .position(|p| p.name == "Club Jazz")
        .unwrap();
    let values = SPEC.preset_values(preset).unwrap();
    let wires = SPEC.wire(&ParamId::new("snare_wires")).unwrap() as usize;
    assert!(values[wires] > 0.0);
    let [a, b] = [values[wires], 0.0].map(|w| {
        let mut e = engine_with(RATE, &dry);
        strike(&mut e, Art::Kick, 110, 24_000);
        render(&mut e, 96_000);
        for (wire, value) in values.iter().enumerate() {
            e.set_param(wire, *value);
        }
        for (key, value) in dry {
            e.set_param(SPEC.wire(&ParamId::new(key)).unwrap() as usize, value);
        }
        e.set_param(wires, w);
        strike(&mut e, Art::Kick, 110, 24_000)
    });
    assert!(
        largest(&a, &b) > 1e-6,
        "the kick after the preset ignores its wires"
    );
}

/// A groove over every articulation (the instrument phrase of the other devices plays notes
/// Kessel ignores): kick, snare, hats, a tom fill, ride, crash and clap in one second.
fn kit_phrase() -> Vec<(u32, komponist_processor::EventKind)> {
    let at = |s: f64| komponist_device_core::testing::frames(s, RATE) as u32;
    let on = |key, velocity| komponist_processor::EventKind::NoteOn {
        key,
        velocity,
        channel: 0,
        note_id: komponist_processor::NOTE_ID_NONE,
    };
    vec![
        (0, on(36, 110)),
        (0, on(42, 90)),
        (0, on(49, 100)),
        (at(0.125), on(42, 70)),
        (at(0.25), on(38, 105)),
        (at(0.25), on(46, 85)),
        (at(0.375), on(44, 70)),
        (at(0.375), on(51, 80)),
        (at(0.5), on(48, 100)),
        (at(0.5625), on(45, 100)),
        (at(0.625), on(43, 100)),
        (at(0.6875), on(39, 100)),
        (at(0.75), on(36, 120)),
        (at(0.75), on(53, 90)),
        (at(0.875), on(40, 110)),
    ]
}

#[test]
fn preset_features_match_the_reference() {
    use komponist_device_core::testing::{features, render_processor, window};
    use komponist_processor::Processor;
    let actual = SPEC
        .presets()
        .iter()
        .enumerate()
        .map(|(i, preset)| {
            let values = SPEC.preset_values(i).unwrap();
            let mut p = InternalProcessor::from_dsp(&SPEC, &values, dsp());
            p.activate(RATE, 512).unwrap();
            let out = render_processor(&mut p, RATE, RATE as usize * 2, 512, &kit_phrase());
            let f = features::measure(
                &out,
                RATE,
                &[
                    ("groove", window(0.0, 1.0, RATE)),
                    ("tail", window(1.0, 2.0, RATE)),
                ],
            );
            assert!(f["groove.peak"] < -1.0, "{}: no headroom", preset.name);
            (preset.name.to_owned(), f)
        })
        .collect();
    features::check(
        env!("CARGO_PKG_NAME"),
        &features::reference(env!("CARGO_MANIFEST_DIR")),
        actual,
    );
}

#[test]
fn every_articulation_leaves_headroom() {
    let peak = |y: &[Vec<f32>; 2]| {
        20.0 * y[0]
            .iter()
            .chain(&y[1])
            .fold(0.0f32, |a, v| a.max(v.abs()))
            .log10()
    };
    for model in [0.0, 1.0] {
        let models = ["kick", "snare", "toms", "hats", "ride", "crash"];
        let set: Vec<String> = models.iter().map(|m| format!("{m}_model")).collect();
        let set: Vec<(&str, f64)> = set.iter().map(|k| (k.as_str(), model)).collect();
        for key in (0..128u8).filter(|k| crate::engine::art_of(*k).is_some()) {
            let art = crate::engine::art_of(key).unwrap();
            let mut e = engine_with(RATE, &set);
            e.strike(art, 127);
            let p = peak(&render(&mut e, RATE as usize));
            assert!(p < -1.0, "model {model}: {art:?} peaks at {p:.1} dBFS");
            // The acoustic kick's beater transient is the kit's highest peak (the analog one,
            // nearly a sine, peaks some 12 dB lower at the same loudness).
            if art == Art::Kick && model == 0.0 {
                assert!(p > -9.0, "the kick peaks at {p:.1} dBFS");
            }
        }
    }
}

/// CPU of a dense pattern (concept §7; spike 3.5 % of a core, scalar): two bars at 120 BPM
/// repeated for 20 s, 16th hats with open hats and pedal, kick and snare with ghost notes,
/// a tom fill, 8th ride with bells, a crash per bar and claps, in 256-frame blocks at 48 kHz.
/// `cargo test --release -p komponist-kessel dense_pattern -- --ignored --nocapture`.
#[test]
#[ignore = "timing: run in release with --ignored --nocapture"]
fn dense_pattern_stays_under_5_percent_of_a_core() {
    use std::time::Instant;
    let step = (RATE * 0.125) as usize; // a 16th at 120 BPM
    let mut events: Vec<(usize, u8, u8)> = Vec::new();
    for s in 0..32usize {
        let at = s * step;
        events.push((
            at,
            if s % 8 == 6 { 46 } else { 42 },
            70 + (s % 4 == 0) as u8 * 30,
        ));
        if s % 8 == 4 {
            events.push((at, 44, 60));
        }
        if [0, 6, 10, 16, 22, 26].contains(&s) {
            events.push((at, 36, 115));
        }
        if s % 8 == 4 {
            events.push((at, 38, 110));
            events.push((at, 39, 90));
        } else if s % 4 == 3 {
            events.push((at, 38, 35));
        }
        if s % 2 == 0 {
            events.push((at, if s % 8 == 2 { 53 } else { 51 }, 80));
        }
        if s % 16 == 0 {
            events.push((at, 49, 105));
        }
        if s >= 28 {
            events.push((at, [48, 45, 43, 43][s - 28], 100));
        }
    }
    let pattern = 32 * step;
    let started = Instant::now();
    let store = crate::sampler::store().expect("the recordings");
    eprintln!(
        "Kessel recordings: {:.1} MiB FLAC embedded, {:.1} MiB decoded, loaded in {:?} (or earlier)",
        crate::sampler::embedded_bytes() as f64 / 1048576.0,
        store.bytes as f64 / 1048576.0,
        started.elapsed()
    );
    for (name, preset) in [("Studio", 0), ("Circuit", 6)] {
        let values = SPEC.preset_values(preset).unwrap();
        let mut d = dsp();
        for (wire, v) in values.iter().enumerate() {
            d.set_param(wire, *v);
        }
        d.activate(RATE);
        let mut l = vec![0.0; 256];
        let mut r = vec![0.0; 256];
        let total = 20 * RATE as usize;
        let started = Instant::now();
        let mut at = 0;
        while at < total {
            let pos = at % pattern;
            for &(t, key, vel) in &events {
                if t >= pos && t < pos + 256 {
                    d.note_on(key, vel);
                }
            }
            d.process([&[], &[]], [&mut l, &mut r]);
            at += 256;
        }
        let load = started.elapsed().as_secs_f64() / 20.0 * 100.0;
        eprintln!("Kessel dense pattern, {name}: {load:.2} % of a core");
        if !cfg!(debug_assertions) {
            assert!(load < 5.0, "{name}: {load:.2} % of a core");
        }
    }
}
