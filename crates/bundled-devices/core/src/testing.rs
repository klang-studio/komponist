//! Test kit for the built-in devices (dev-only: feature `testing`, enabled by the device crates'
//! dev-dependency on this crate).
//!
//! - Signals and measurements: [`sine`], [`noise`], [`impulse`], [`silence`], [`rms`], [`peak`],
//!   [`max_step`], [`assert_same`].
//! - [`Effect`]: a device's [`Spec`] with its [`Dsp`] constructor; builds activated DSPs with
//!   parameters by model id ([`Effect::make`]), plays them block by block inside
//!   `assert_no_alloc` ([`play`]) and runs the contract every audio effect meets (block-size
//!   independence, NaN safety, extreme values, sample rates, no subnormal tail, valid presets).
//! - [`assert_wire_ids`]: the hand-written wire-ID constants of a device against its parameter
//!   table, so reordering a parameter cannot route a knob to the wrong DSP field.
//! - [`assert_spec_contract`], [`assert_every_param_on_the_card`]: parameters, layout, state codec
//!   and preset states of any device's spec; [`assert_processor_does_not_allocate`]: `process` and
//!   `reset` of its [`crate::InternalProcessor`] with every parameter moved.
//! - [`features`]: tolerance-based rendered-audio regression of factory presets against committed
//!   reference features.
//!
//! [`play`] and [`assert_processor_does_not_allocate`] only check allocations when the test binary
//! installs
//! `assert_no_alloc::AllocDisabler` as its global allocator.

use std::collections::BTreeSet;
use std::ops::Range;

use assert_no_alloc::assert_no_alloc;
use komponist_i18n::Lang;
use komponist_model::params::layout::{
    CellParam, DeviceLayout, PageLimit, validate_with_page_limit,
};
use komponist_model::params::{ParamContext, ParamId, resolve};
use komponist_processor::{Event, EventKind, ProcessContext, Processor, StereoIo, TransportInfo};

use crate::{Dsp, Spec};

pub mod baseline;
pub mod features;

/// The sample rate of most tests.
pub const RATE: f32 = 48_000.0;

/// Left and right channel.
pub type Stereo = [Vec<f32>; 2];

/// Asserts that every `(model id, wire id)` pair names the parameter at that wire id of `spec`,
/// and that no key or wire id appears twice in `expected`.
pub fn assert_wire_ids(spec: &'static Spec, expected: &[(&str, usize)]) {
    let params = spec.params();
    let mut problems = Vec::new();
    for (n, (key, wire)) in expected.iter().enumerate() {
        match spec.wire(&ParamId::new(*key)) {
            Some(actual) if actual as usize == *wire => {}
            Some(actual) => problems.push(format!(
                "{key}: the constant says wire {wire}, the parameter table has it at {actual}"
            )),
            None => problems.push(format!("{key}: no such parameter")),
        }
        if let Some(info) = params.get(*wire)
            && info.id.as_str() != *key
        {
            problems.push(format!("wire {wire} is {}, not {key}", info.id.as_str()));
        }
        if expected[..n].iter().any(|(k, w)| k == key || w == wire) {
            problems.push(format!("{key} / wire {wire} is listed twice"));
        }
    }
    assert!(
        problems.is_empty(),
        "{}: wire ids differ from the parameter table:\n{}",
        spec.catalog.id,
        problems.join("\n")
    );
}

/// The contract of a device's [`Spec`], whatever the device is: unique parameter ids with
/// defaults inside their range and on their steps, names and value texts; a layout that validates
/// for the first `selections` bands, pads and operator views; a state that round-trips through
/// [`Spec::encode_state`] / [`Spec::decode_state`] as readable JSON keyed by parameter id; and
/// factory presets whose stored state decodes to their values and names them unchanged.
pub fn assert_spec_contract(spec: &'static Spec, selections: usize) {
    use komponist_model::params::layout::{BAND, ENV_VIEW, LFO_VIEW, OSC_VIEW, SEL};

    let contexts = (1..=selections).map(|n| {
        // `sel` is a sampler's selected pad, `band` the EQ's band.
        let context = ParamContext::new()
            .with(BAND, n)
            .with(SEL, n)
            .with(ENV_VIEW, "amp")
            .with(LFO_VIEW, "1")
            .with(OSC_VIEW, if n.is_multiple_of(2) { "b" } else { "a" });
        (Lang::De, context)
    });
    assert_spec_contract_with_contexts(spec, PageLimit::Standard, contexts);
}

/// Like [`assert_spec_contract`], with an explicit page limit and localized layout contexts.
pub fn assert_spec_contract_with_contexts(
    spec: &'static Spec,
    page_limit: PageLimit,
    contexts: impl IntoIterator<Item = (Lang, ParamContext)>,
) {
    let id = spec.catalog.id;
    let params = spec.params();
    assert!(!params.is_empty(), "{id}: no parameters");
    for (n, p) in params.iter().enumerate() {
        assert!(
            params[..n].iter().all(|q| q.id != p.id),
            "{id}: {} twice",
            p.id
        );
        let (min, max) = p.range();
        assert!(
            (min..=max).contains(&p.default),
            "{id} {}: default {} outside {min}..{max}",
            p.id,
            p.default
        );
        assert_eq!(
            p.snap(p.default),
            p.default,
            "{id} {}: default off its steps",
            p.id
        );
        assert!(!p.name.is_empty(), "{id} {}: no name", p.id);
        assert!(
            !p.format(p.default).is_empty(),
            "{id} {}: no value text",
            p.id
        );
    }

    let known = |p: &ParamId| spec.wire(p).is_some();
    for (lang, context) in contexts {
        let errors = validate_with_page_limit(spec.layout_in(lang), page_limit, &context, &known);
        assert!(errors.is_empty(), "{id}, {lang:?}, {context:?}: {errors:?}");
    }

    let defaults = spec.defaults();
    assert_eq!(spec.decode_state(None).unwrap(), defaults, "{id}: no state");
    let state = spec.encode_state(&defaults);
    assert_eq!(spec.decode_state(Some(&state)).unwrap(), defaults, "{id}");
    let json: serde_json::Value = serde_json::from_slice(&state).unwrap();
    for p in params {
        assert!(
            json["params"][p.id.as_str()].is_number(),
            "{id}: {} is not in the state",
            p.id
        );
    }

    let presets = spec.presets();
    for (index, preset) in presets.iter().enumerate() {
        let values = spec.preset_values(index).unwrap();
        assert_eq!(values.len(), params.len(), "{id} / {}", preset.name);
        let state = spec.preset_state(None, index).unwrap();
        assert_eq!(
            spec.decode_state(Some(&state)).unwrap(),
            values,
            "{id} / {}: the stored state",
            preset.name
        );
        assert_eq!(
            spec.loaded_preset(Some(&state)),
            Some((index, false)),
            "{id} / {}: the state names its preset",
            preset.name
        );
    }
    assert!(spec.preset_values(presets.len()).is_none());
    assert!(spec.preset_state(None, presets.len()).is_none());
}

/// Every parameter of `spec` is editable from its core card layout. For layouts with selector
/// templates or supplemental controls, see [`assert_every_param_on_the_card_with_layout`].
pub fn assert_every_param_on_the_card(spec: &'static Spec) {
    assert_every_param_on_the_card_with_layout(
        spec,
        spec.layout(),
        &[ParamContext::new()],
        std::iter::empty(),
    );
}

/// Every parameter of `spec` is editable in at least one of the layout's selection `contexts`.
///
/// Supply the contexts that the layout uses to resolve its templates. All populated variants of
/// a value-dependent control count. `additional_bindings` are editable parameters supplied
/// outside the core layout, such as authored slider-list rows. Coverage requires an editable
/// control for each parameter.
pub fn assert_every_param_on_the_card_with_layout<'a>(
    spec: &'static Spec,
    layout: &DeviceLayout,
    contexts: &[ParamContext],
    additional_bindings: impl IntoIterator<Item = &'a ParamId>,
) {
    let mut shown: BTreeSet<ParamId> = additional_bindings.into_iter().cloned().collect();
    for cell in layout.pages.iter().flat_map(|page| &page.cells) {
        match &cell.param {
            CellParam::Id(id) => {
                shown.insert(id.clone());
            }
            CellParam::Template(template) => {
                add_template_bindings(spec, template, contexts, &mut shown);
            }
            CellParam::PerValue { ids, .. } => {
                for template in ids.iter().flatten() {
                    add_template_bindings(spec, template, contexts, &mut shown);
                }
            }
            CellParam::Graph(graph) => {
                for (_, template) in &graph.bind {
                    add_template_bindings(spec, template, contexts, &mut shown);
                }
            }
            CellParam::PerOption { ids, .. } => {
                shown.extend(ids.iter().filter_map(|(_, id)| id.clone()));
            }
            CellParam::List(list) => shown.extend(list.rows.iter().flatten().cloned()),
            CellParam::Grid(grid) => shown.extend(grid.params().cloned()),
            CellParam::Select { .. }
            | CellParam::Choice { .. }
            | CellParam::Actions { .. }
            | CellParam::None => {}
        }
    }
    for p in spec.params() {
        assert!(
            shown.contains(&p.id),
            "{}: {} is not on the card",
            spec.catalog.id,
            p.id
        );
    }
}

fn add_template_bindings(
    spec: &'static Spec,
    template: &str,
    contexts: &[ParamContext],
    shown: &mut BTreeSet<ParamId>,
) {
    for context in contexts {
        let id = resolve(template, context).unwrap_or_else(|error| {
            panic!(
                "{}: cannot resolve {template} in {context:?}: {error}",
                spec.catalog.id
            )
        });
        shown.insert(id);
    }
}

/// A processor of `spec` made by `make` (from plain values by wire id) does not allocate in
/// `process` and `reset`: activated at [`RATE`], every parameter goes to its maximum by an event
/// spread over the first block, four blocks of a signal that is never 0 play, the processor is
/// reset and plays once more. Every output sample is finite.
pub fn assert_processor_does_not_allocate(
    spec: &'static Spec,
    make: impl Fn(&[f64]) -> crate::InternalProcessor,
) {
    const BLOCK: usize = 256;
    let signal = |offset: usize| -> Stereo {
        let wave = |phase: f32| {
            (0..BLOCK)
                .map(|i| 0.1 + 0.8 * ((i + offset) as f32 * phase).sin().abs())
                .collect()
        };
        [wave(0.031), wave(0.047)]
    };
    let run = |p: &mut crate::InternalProcessor, events: &[Event], input: &Stereo| -> Stereo {
        let mut out = silence(BLOCK);
        let [ol, or] = &mut out;
        let mut io = StereoIo {
            input: [&input[0], &input[1]],
            output: [ol, or],
        };
        let ctx = context(BLOCK, RATE, 120.0);
        assert_no_alloc(|| p.process(&ctx, events, &mut io));
        out
    };
    let mut p = make(&spec.defaults());
    p.activate(RATE, BLOCK).unwrap();
    let mut events: Vec<Event> = spec
        .params()
        .iter()
        .enumerate()
        .map(|(wire, info)| Event {
            offset: (wire % BLOCK) as u32,
            kind: EventKind::Param {
                id: wire as u32,
                value: info.range().1,
            },
        })
        .collect();
    events.sort_by_key(|event| event.offset);
    for round in 0..4 {
        let out = run(
            &mut p,
            if round == 0 { &events } else { &[] },
            &signal(round * BLOCK),
        );
        assert!(
            out.iter().flatten().all(|s| s.is_finite()),
            "{}: round {round}",
            spec.catalog.id
        );
    }
    assert_no_alloc(|| p.reset());
    let out = run(&mut p, &[], &signal(0));
    assert!(
        out.iter().flatten().all(|s| s.is_finite()),
        "{}: after reset",
        spec.catalog.id
    );
}

/// An audio effect under test: its spec and a constructor of its DSP.
#[derive(Clone, Copy)]
pub struct Effect {
    /// The device's spec (parameters, presets).
    pub spec: &'static Spec,
    /// A fresh, not yet activated DSP.
    pub dsp: fn() -> Box<dyn Dsp>,
}

impl Effect {
    /// The effect of `spec` with DSPs from `dsp`.
    pub const fn new(spec: &'static Spec, dsp: fn() -> Box<dyn Dsp>) -> Self {
        Self { spec, dsp }
    }

    /// The wire id of parameter `key`; panics for an unknown key.
    pub fn wire(self, key: &str) -> usize {
        self.spec
            .wire(&ParamId::new(key))
            .unwrap_or_else(|| panic!("{} has no parameter {key}", self.spec.catalog.id))
            as usize
    }

    /// Whether the device has parameter `key`.
    pub fn has(self, key: &str) -> bool {
        self.spec.wire(&ParamId::new(key)).is_some()
    }

    /// `value` snapped to parameter `key`'s range and steps.
    pub fn snap(self, key: &str, value: f64) -> f64 {
        self.spec.params()[self.wire(key)].snap(value)
    }

    /// A DSP at `rate` with every parameter at its default except `set` (model id, plain value,
    /// snapped), activated. Panics for an unknown key.
    pub fn make(self, rate: f32, set: &[(&str, f64)]) -> Box<dyn Dsp> {
        let mut values = self.spec.defaults();
        for (key, value) in set {
            values[self.wire(key)] = self.snap(key, *value);
        }
        self.with_values(rate, &values)
    }

    /// [`Effect::make`] with only those keys of `set` the device has, so one list serves several
    /// devices in the generic checks.
    fn make_with_known(self, rate: f32, set: &[(&str, f64)]) -> Box<dyn Dsp> {
        let known: Vec<(&str, f64)> = set.iter().copied().filter(|(k, _)| self.has(k)).collect();
        self.make(rate, &known)
    }

    /// A DSP with plain `values` by wire id, activated at `rate`.
    pub fn with_values(self, rate: f32, values: &[f64]) -> Box<dyn Dsp> {
        let mut d = (self.dsp)();
        for (wire, value) in values.iter().enumerate() {
            d.set_param(wire, *value);
        }
        d.activate(rate);
        d
    }

    /// A DSP with factory preset `index`, activated at `rate`.
    pub fn preset(self, rate: f32, index: usize) -> Box<dyn Dsp> {
        let values = self.spec.preset_values(index).expect("a preset");
        self.with_values(rate, &values)
    }

    /// Parameter changes at fixed frames, for every parameter in turn (to 70 % of its range).
    pub fn param_script(self) -> Vec<(usize, usize, f64)> {
        self.spec
            .params()
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let (lo, hi) = p.range();
                (2000 + i * 900, i, p.snap(lo + (hi - lo) * 0.7))
            })
            .collect()
    }

    /// The output does not depend on how the host splits the blocks, with a parameter change of
    /// every parameter on the way and a tempo.
    pub fn assert_block_split_independent(self) {
        let x = noise(30_000, 41);
        let run = |chunk| {
            let mut d = self.make_with_known(RATE, &[("mix", 0.6)]);
            d.set_tempo(133.0);
            play(&mut *d, &x, chunk, &self.param_script())
        };
        let reference = run(30_000);
        for chunk in [1, 31, 32, 33, 256, 1000] {
            assert_same(
                &run(chunk),
                &reference,
                &format!("{}, chunk {chunk}", self.spec.catalog.id),
            );
        }
    }

    /// NaN and infinity in never come out, and after `reset` the DSP plays like a fresh one.
    pub fn assert_nan_safe(self) {
        let id = self.spec.catalog.id;
        let set = [("mix", 1.0), ("feedback", 0.9)];
        let mut d = self.make_with_known(RATE, &set);
        let mut x = noise(2000, 51);
        for i in (0..2000).step_by(7) {
            x[0][i] = f32::NAN;
            x[1][i] = f32::INFINITY;
            x[0][i + 1] = f32::NEG_INFINITY;
        }
        let y = play(&mut *d, &x, 256, &[]);
        assert!(y[0].iter().chain(&y[1]).all(|s| s.is_finite()), "{id}");
        d.reset();
        let clean = noise(3000, 52);
        let a = play(&mut *d, &clean, 256, &[]);
        let mut fresh = self.make_with_known(RATE, &set);
        let b = play(&mut *fresh, &clean, 256, &[]);
        assert!(a[0].iter().all(|s| s.is_finite()), "{id}");
        assert_same(&a, &b, &format!("{id}: reset restores a fresh state"));
    }

    /// Every parameter at its minimum, then every one at its maximum: the output stays finite and
    /// below `bound`.
    pub fn assert_extremes_bounded(self, bound: f32) {
        for pick in [0usize, 1] {
            let mut d = self.make(RATE, &[]);
            for (i, p) in self.spec.params().iter().enumerate() {
                let (lo, hi) = p.range();
                d.set_param(i, p.snap(if pick == 0 { lo } else { hi }));
            }
            let y = play(&mut *d, &noise(48_000, 61), 256, &[]);
            // `peak` skips NaN (`f32::max`), so finiteness is checked sample by sample.
            assert!(
                y[0].iter().chain(&y[1]).all(|s| s.is_finite()),
                "{} pick {pick}: non-finite output",
                self.spec.catalog.id
            );
            let top = peak(&y[0]).max(peak(&y[1]));
            assert!(
                top.is_finite() && top < bound,
                "{} pick {pick}: {top}",
                self.spec.catalog.id
            );
        }
    }

    /// Sample rates from 8 to 192 kHz give a finite, sane output.
    pub fn assert_sample_rates_work(self) {
        for rate in [8_000.0f32, 22_050.0, 44_100.0, 96_000.0, 192_000.0] {
            let mut d = self.make_with_known(rate, &[("mix", 0.5)]);
            let y = play(&mut *d, &noise(rate as usize / 2, 71), 256, &[]);
            assert!(
                y[0].iter()
                    .chain(&y[1])
                    .all(|s| s.is_finite() && s.abs() < 50.0),
                "{} at {rate}",
                self.spec.catalog.id
            );
        }
    }

    /// 30 s of silence after a burst of noise contain no subnormal number.
    pub fn assert_tail_never_subnormal(self) {
        let mut d = self.make_with_known(RATE, &[("mix", 1.0)]);
        let _ = play(&mut *d, &noise(4800, 11), 256, &[]);
        let tail = play(&mut *d, &silence(48_000 * 30), 4800, &[]);
        let sub = tail[0]
            .iter()
            .chain(&tail[1])
            .filter(|s| s.is_subnormal())
            .count();
        assert_eq!(sub, 0, "{}", self.spec.catalog.id);
    }

    /// Every factory preset names known parameters, stays in range and plays a finite output; the
    /// names are unique.
    pub fn assert_presets_valid_and_play(self) {
        let list = self.spec.params();
        let presets = self.spec.presets();
        for (i, preset) in presets.iter().enumerate() {
            let name = preset.name;
            assert!(presets[..i].iter().all(|p| p.name != name), "{name} twice");
            for (key, _) in preset.changes {
                assert!(
                    list.iter().any(|p| p.id.as_str() == *key),
                    "{name}: unknown parameter {key}"
                );
            }
            let values = self.spec.preset_values(i).expect("a preset");
            assert_eq!(values.len(), list.len());
            for (v, p) in values.iter().zip(list) {
                let (lo, hi) = p.range();
                assert!((lo..=hi).contains(v), "{name}: {} = {v}", p.id.as_str());
            }
            let mut d = self.preset(RATE, i);
            let out = play(&mut *d, &noise(4800, 3 + i as u32), 256, &[]);
            assert!(
                out[0].iter().chain(&out[1]).all(|s| s.is_finite()),
                "{name}"
            );
        }
        assert!(self.spec.preset_values(presets.len()).is_none());
    }

    /// The rendered-audio features of every factory preset (see [`features`]): the standard input
    /// [`features::effect_input`] at 120 BPM, measured in its body and its tail.
    pub fn preset_features(self) -> Vec<(String, features::Features)> {
        let x = features::effect_input(RATE);
        (0..self.spec.presets().len())
            .map(|i| {
                let mut d = self.preset(RATE, i);
                d.set_tempo(120.0);
                let y = play(&mut *d, &x, 256, &[]);
                (
                    self.spec.presets()[i].name.to_owned(),
                    features::measure(&y, RATE, &features::effect_windows(RATE)),
                )
            })
            .collect()
    }

    /// Mean and worst time of one 256-frame call in microseconds for `instances` instances (called
    /// one after the other, as a single engine thread would), over 10 s of noise. For the
    /// `--release --ignored` CPU tests (`docs/PERFORMANCE.md`).
    pub fn cpu_us(self, instances: usize, set: &[(&str, f64)]) -> (f64, f64) {
        let mut dsps: Vec<Box<dyn Dsp>> = (0..instances).map(|_| self.make(RATE, set)).collect();
        let x = noise(48_000 * 10, 77);
        let blocks = x[0].len() / 256;
        let mut out = silence(256);
        let (mut total, mut worst) = (0.0f64, 0.0f64);
        for b in 0..blocks + 100 {
            let at = (b % blocks) * 256;
            let t = std::time::Instant::now();
            for d in &mut dsps {
                let [ol, or] = &mut out;
                d.process(
                    [&x[0][at..at + 256], &x[1][at..at + 256]],
                    [&mut ol[..], &mut or[..]],
                );
            }
            let us = t.elapsed().as_secs_f64() * 1e6;
            if b >= 100 {
                total += us;
                worst = worst.max(us);
            }
        }
        (total / blocks as f64, worst)
    }

    /// Prints [`Effect::cpu_us`] for one and for 16 instances with `set` as case `name`.
    pub fn print_cpu(self, name: &str, set: &[(&str, f64)]) {
        let period = 256.0 / f64::from(RATE) * 1e6;
        let (one, one_worst) = self.cpu_us(1, set);
        let (sixteen, sixteen_worst) = self.cpu_us(16, set);
        println!(
            "{name}: 1× mean {one:.1} µs ({:.3} % of the period), worst {one_worst:.0} µs; \
             16× mean {sixteen:.1} µs ({:.2} %), worst {sixteen_worst:.0} µs",
            one / period * 100.0,
            sixteen / period * 100.0
        );
    }
}

/// Runs `input` through `d` in calls of `chunk` frames, inside `assert_no_alloc`. `changes` are
/// parameter changes `(frame, wire, value)` applied at their frame (calls are split there, as
/// `InternalProcessor` does).
pub fn play(
    d: &mut dyn Dsp,
    input: &Stereo,
    chunk: usize,
    changes: &[(usize, usize, f64)],
) -> Stereo {
    let frames = input[0].len();
    let mut out = [vec![0.0; frames], vec![0.0; frames]];
    let mut cuts: Vec<usize> = changes.iter().map(|c| c.0).collect();
    cuts.extend((0..frames).step_by(chunk.max(1)));
    cuts.push(frames);
    cuts.sort_unstable();
    cuts.dedup();
    for w in cuts.windows(2) {
        let (a, b) = (w[0], w[1]);
        for c in changes.iter().filter(|c| c.0 == a) {
            d.set_param(c.1, c.2);
        }
        let [ol, or] = &mut out;
        assert_no_alloc(|| {
            d.process(
                [&input[0][a..b], &input[1][a..b]],
                [&mut ol[a..b], &mut or[a..b]],
            )
        });
    }
    out
}

/// [`play`] with a sidechain signal, in calls of `chunk` frames.
pub fn play_sidechain(d: &mut dyn Dsp, input: &Stereo, sidechain: &Stereo, chunk: usize) -> Stereo {
    let frames = input[0].len();
    let mut out = [vec![0.0; frames], vec![0.0; frames]];
    for a in (0..frames).step_by(chunk) {
        let b = (a + chunk).min(frames);
        let [ol, or] = &mut out;
        assert_no_alloc(|| {
            d.process_sidechain(
                [&input[0][a..b], &input[1][a..b]],
                [&sidechain[0][a..b], &sidechain[1][a..b]],
                [&mut ol[a..b], &mut or[a..b]],
            )
        });
    }
    out
}

/// A transport context of `frames` at `rate` and `bpm`, playing.
pub fn context(frames: usize, rate: f32, bpm: f64) -> ProcessContext {
    ProcessContext {
        frames: frames as u32,
        sample_rate: rate,
        transport: TransportInfo {
            playing: true,
            recording: false,
            looping: false,
            tempo_bpm: bpm,
            meter: komponist_model::Meter::FOUR_FOUR,
            position_ticks: 0.0,
            loop_range: komponist_model::TickRange::new(
                komponist_model::Tick::ZERO,
                komponist_model::Tick::ZERO,
            ),
        },
        offline: false,
        deadline: None,
    }
}

/// Renders `frames` of an activated processor with silent input in calls of at most `block`
/// frames at 120 BPM; `events` are `(frame, event)` and are cut at the call borders.
pub fn render_processor(
    p: &mut dyn Processor,
    rate: f32,
    frames: usize,
    block: usize,
    events: &[(u32, EventKind)],
) -> Stereo {
    let input = silence(block);
    let mut out = silence(frames);
    let mut done = 0;
    while done < frames {
        let n = block.min(frames - done);
        let here: Vec<Event> = events
            .iter()
            .filter(|(o, _)| (done..done + n).contains(&(*o as usize)))
            .map(|(o, kind)| Event {
                offset: *o - done as u32,
                kind: *kind,
            })
            .collect();
        let [ol, or] = &mut out;
        let mut io = StereoIo {
            input: [&input[0][..n], &input[1][..n]],
            output: [&mut ol[done..done + n], &mut or[done..done + n]],
        };
        let ctx = context(n, rate, 120.0);
        assert_no_alloc(|| p.process(&ctx, &here, &mut io));
        done += n;
    }
    out
}

/// A sine of `freq` and amplitude `amp` on both channels.
pub fn sine(freq: f32, amp: f32, frames: usize, rate: f32) -> Stereo {
    let v: Vec<f32> = (0..frames)
        .map(|i| amp * (std::f32::consts::TAU * freq * i as f32 / rate).sin())
        .collect();
    [v.clone(), v]
}

/// Silence on both channels.
pub fn silence(frames: usize) -> Stereo {
    [vec![0.0; frames], vec![0.0; frames]]
}

/// A full-scale click at frame 0 on both channels.
pub fn impulse(frames: usize) -> Stereo {
    let mut s = silence(frames);
    s[0][0] = 1.0;
    s[1][0] = 1.0;
    s
}

/// Deterministic noise in −1 ..= 1 (xorshift), different on the two channels.
pub fn noise(frames: usize, seed: u32) -> Stereo {
    let mut x = seed.max(1);
    let mut next = || {
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        (x as f32 / u32::MAX as f32) * 2.0 - 1.0
    };
    [
        (0..frames).map(|_| next()).collect(),
        (0..frames).map(|_| next()).collect(),
    ]
}

/// Root mean square.
pub fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|s| f64::from(*s).powi(2)).sum::<f64>() / x.len().max(1) as f64).sqrt() as f32
}

/// Largest absolute sample.
pub fn peak(x: &[f32]) -> f32 {
    x.iter().fold(0.0, |m, s| m.max(s.abs()))
}

/// Largest difference between neighbouring samples.
pub fn max_step(x: &[f32]) -> f32 {
    x.windows(2).fold(0.0, |m, w| m.max((w[1] - w[0]).abs()))
}

/// Asserts two outputs are bit-identical, naming the first difference instead of printing both.
pub fn assert_same(a: &Stereo, b: &Stereo, what: &str) {
    let bits = |s: &Stereo| -> Vec<u32> { s[0].iter().chain(&s[1]).map(|x| x.to_bits()).collect() };
    let (x, y) = (bits(a), bits(b));
    assert_eq!(x.len(), y.len(), "{what}: length");
    if let Some(i) = x.iter().zip(&y).position(|(p, q)| p != q) {
        panic!(
            "{what}: first difference at index {i}: {} vs {}",
            f32::from_bits(x[i]),
            f32::from_bits(y[i])
        );
    }
}

/// The frames of `seconds` at `rate`.
pub fn frames(seconds: f64, rate: f32) -> usize {
    (seconds * f64::from(rate)).round() as usize
}

/// A window from `from` to `to` seconds at `rate`.
pub fn window(from: f64, to: f64, rate: f32) -> Range<usize> {
    frames(from, rate)..frames(to, rate)
}

/// Check a representative pitched preset against the same half-second E4
/// and full-velocity triad. Short attacks and slow bows need different crest
/// factors, so compare stereo RMS over the whole note, not just its peak.
pub fn assert_instrument_level(spec: &'static Spec, dsp: fn() -> Box<dyn Dsp>, name: &str) {
    let index = spec.presets().iter().position(|p| p.name == name).unwrap();
    let mut instrument = Effect::new(spec, dsp).preset(RATE, index);
    let mut render = |keys: &[u8], velocity| {
        let [mut left, mut right] = silence(frames(0.5, RATE));
        assert_no_alloc(|| {
            instrument.reset();
            for &key in keys {
                instrument.note_on(key, velocity);
            }
            for (l, r) in left.chunks_mut(256).zip(right.chunks_mut(256)) {
                instrument.process([&[]; 2], [l, r]);
            }
        });
        assert!(
            left.iter().chain(&right).all(|x| x.abs() < 1.0),
            "{name} overload"
        );
        10.0 * ((rms(&left).powi(2) + rms(&right).powi(2)) * 0.5).log10()
    };
    let solo = render(&[64], 100);
    assert!((-27.0..=-18.0).contains(&solo), "{name}: {solo} dBFS RMS");
    let chord = render(&[60, 64, 67], 127);
    assert!(chord.is_finite(), "{name}: silent chord");
}
