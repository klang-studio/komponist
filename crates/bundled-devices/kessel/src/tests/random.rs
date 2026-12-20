//! Seeded randomized state transitions: strikes on every articulation, model switches, parameter
//! writes (same-value and mixer-only ones too), panics, targeted chokes, resets and room-size
//! changes at random frames, rendered in random blocks. The invariants: the output stays finite;
//! from the end of a panic's fade to the next strike it is exactly silent; outside a strike's
//! attack, a mix write's ramp and a reset, no step between samples exceeds 2.5 times the largest
//! of the 10 ms before it; and writes that cannot change the sound (same-value writes, mixer writes
//! taken back in the same frame, writes to the model a part does not play) leave it bit-identical
//! against a twin engine without them; two independent block partitions of the same
//! sequence render bit-identically; once a panic's fade has ended, every part feeds the
//! overheads and room again. Equivalences: a reset after a random history renders like a reset
//! after the same parameter writes alone, and switching a silent part's model away and back
//! before its first strike changes nothing.
//!
//! A failure names its seed; rerun one with
//! `KESSEL_SEED=<seed> cargo test -p komponist-kessel random::`. The normal run covers 1000
//! sequences, `--ignored` 15000 more.

use super::*;
use crate::filter::Rng;
use crate::grid::GRID;
use crate::params::Effect;

const FADE: usize = 480;
/// Frames after a strike that the step bound leaves out: the onset and the early attack, which
/// rise by nature (the sympathetic resonance of the toms and the snare too); the clap's last
/// burst comes about 54 ms after its strike.
const ONSET: usize = 2400;
const CLAP_ONSET: usize = 4800;
/// Frames after a mix write (levels, pans, room, overheads, width, perspective) that the step
/// bound leaves out: the levels follow it with a time constant of 5 ms, so the signal may grow
/// fast.
const MIX_RAMP: usize = 960;
/// Frames before a step whose largest step bounds it.
const WINDOW: usize = 480;
/// How far a step may exceed the largest of the [`WINDOW`] before it: a ringing or noisy tail
/// changes its steps slowly, a click (a revived tail, a jump of a gain or a filter) at once.
const STEP_RATIO: f32 = 2.5;

#[derive(Clone, Copy, Debug)]
enum Action {
    Strike(Art, u8),
    Set(usize, f64),
    Panic,
    Choke(Art),
    ChokeCrash,
    Reset,
}

/// Every articulation, by the note map.
fn arts() -> Vec<Art> {
    EVERY_KEY
        .iter()
        .map(|k| crate::engine::art_of(*k).unwrap())
        .collect()
}

fn wire(id: &str) -> usize {
    SPEC.wire(&ParamId::new(id)).unwrap() as usize
}

/// A random plain value of parameter `index`.
fn random_value(rng: &mut Rng, index: usize) -> f64 {
    let info = &SPEC.params()[index];
    info.snap(info.to_plain(f64::from(rng.uni())))
}

/// The seeds of a run: `KESSEL_SEED` alone, or `count` from `first`.
fn seeds(first: u32, count: u32) -> Vec<u32> {
    match std::env::var("KESSEL_SEED") {
        Ok(seed) => vec![seed.parse().expect("KESSEL_SEED is a number")],
        Err(_) => (first..first + count).collect(),
    }
}

/// Renders `frames` from frame `at` into `out`, in random blocks that end at `at + frames`.
fn render_into(e: &mut Engine, rng: &mut Rng, frames: usize, out: &mut [Vec<f32>; 2]) {
    let start = out[0].len();
    out[0].resize(start + frames, 0.0);
    out[1].resize(start + frames, 0.0);
    let mut done = 0;
    while done < frames {
        let n = match rng.next_u32() % 4 {
            0 => 1 + (rng.next_u32() % 8) as usize,
            1 => 64,
            _ => 1 + (rng.next_u32() % 600) as usize,
        }
        .min(frames - done);
        let [l, r] = out;
        let (a, b) = (start + done, start + done + n);
        assert_no_alloc::assert_no_alloc(|| e.process([&mut l[a..b], &mut r[a..b]]));
        done += n;
    }
}

/// One random sequence: the actions at their frames, then a final panic and a silent tail.
fn sequence(rng: &mut Rng, with_models: bool) -> (Vec<(usize, Action)>, usize) {
    let arts = arts();
    let bindings = &engine_parameters().bindings;
    let count = SPEC.params().len();
    let models: Vec<usize> = (0..count)
        .filter(|i| bindings[*i].effect == Effect::Model)
        .collect();
    let mixer: Vec<usize> = (0..count)
        .filter(|i| bindings[*i].effect == Effect::Mix)
        .collect();
    let room_size = wire("kit_room_size");
    let mut at = 0;
    let mut actions = Vec::new();
    for _ in 0..(8 + rng.next_u32() % 24) {
        at += match rng.next_u32() % 4 {
            0 => (rng.next_u32() % 8) as usize,
            1 => (rng.next_u32() % 600) as usize,
            _ => (rng.next_u32() % 3000) as usize,
        };
        let action = match rng.next_u32() % 20 {
            0..=7 => Action::Strike(
                arts[(rng.next_u32() as usize) % arts.len()],
                1 + (rng.next_u32() % 127) as u8,
            ),
            8 | 9 if with_models => {
                let index = models[(rng.next_u32() as usize) % models.len()];
                Action::Set(index, f64::from(rng.next_u32() % 2))
            }
            10 | 11 => {
                let index = mixer[(rng.next_u32() as usize) % mixer.len()];
                Action::Set(index, random_value(rng, index))
            }
            12 => Action::Set(room_size, random_value(rng, room_size)),
            13 | 14 => {
                let index = (rng.next_u32() as usize) % count;
                if bindings[index].effect == Effect::Model && !with_models {
                    continue;
                }
                Action::Set(index, random_value(rng, index))
            }
            15 => Action::Panic,
            16 => Action::Choke(arts[(rng.next_u32() as usize) % arts.len()]),
            17 => Action::ChokeCrash,
            18 => Action::Reset,
            _ => continue,
        };
        actions.push((at, action));
    }
    actions.push((at, Action::Panic));
    (actions, at + FADE + 2400)
}

fn apply(e: &mut Engine, action: Action) {
    assert_no_alloc::assert_no_alloc(|| match action {
        Action::Strike(art, vel) => e.strike(art, vel),
        Action::Set(index, value) => e.set_param(index, value),
        Action::Panic => e.stop_all(),
        Action::Choke(art) => e.stop(art),
        Action::ChokeCrash => e.choke_crash(),
        Action::Reset => e.reset(),
    });
}

/// The invariants of one sequence; `Err` describes the first broken one.
fn check(seed: u32) -> Result<(), String> {
    let mut rng = Rng::new(seed);
    let bindings = &engine_parameters().bindings;
    let (actions, total) = sequence(&mut rng, true);
    let mut e = Engine::new(RATE);
    let mut out = [Vec::new(), Vec::new()];
    // Frames the step bound leaves out, and the frames from which silence is due.
    let mut free = vec![false; total];
    let mut silent = vec![false; total];
    let mut panic_at: Option<usize> = None;
    let mut i = 0;
    while i < actions.len() {
        let at = actions[i].0;
        if at > out[0].len() {
            render_into(&mut e, &mut rng, at - out[0].len(), &mut out);
        }
        // A stop that has ended leaves every part feeding the bus again (F28).
        if panic_at.is_some_and(|p| p + FADE + GRID <= at) && !e.sends_on() {
            return Err(format!(
                "a part feeds no overheads and room at frame {at}, after the panic at {panic_at:?}"
            ));
        }
        while i < actions.len() && actions[i].0 == at {
            let action = actions[i].1;
            apply(&mut e, action);
            match action {
                Action::Strike(art, _) => {
                    let onset = if art == Art::Clap { CLAP_ONSET } else { ONSET };
                    free[at..(at + onset).min(total)].fill(true);
                    panic_at = None;
                }
                Action::Set(index, _) if bindings[index].effect == Effect::Mix => {
                    free[at..(at + MIX_RAMP).min(total)].fill(true);
                }
                Action::Panic => panic_at = panic_at.or(Some(at)),
                // A host reset clears every tail at once.
                Action::Reset => free[at..(at + 1).min(total)].fill(true),
                _ => {}
            }
            i += 1;
        }
        let next = actions.get(i).map_or(total, |a| a.0);
        if let Some(p) = panic_at.filter(|p| p + FADE < next) {
            silent[p + FADE..next].fill(true);
        }
    }
    render_into(&mut e, &mut rng, total - out[0].len(), &mut out);
    let describe = |frame: usize| {
        let near: Vec<_> = actions
            .iter()
            .filter(|(at, _)| *at + 6000 >= frame && *at <= frame)
            .collect();
        format!("frame {frame}, actions before it: {near:?}")
    };
    for y in &out {
        if let Some(f) = y.iter().position(|v| !v.is_finite()) {
            return Err(format!("not finite at {}", describe(f)));
        }
        if let Some(f) = (0..total).find(|f| silent[*f] && y[*f] != 0.0) {
            return Err(format!(
                "sounds after a panic ({}) at {}",
                y[f],
                describe(f)
            ));
        }
        for f in WINDOW..total {
            if free[f] || free[f - 1] {
                continue;
            }
            let step = (y[f] - y[f - 1]).abs();
            let usual = largest_step(&y[f - WINDOW..f]);
            if step > STEP_RATIO * usual + 1e-6 {
                return Err(format!(
                    "step {step} after steps of at most {usual} at {}",
                    describe(f)
                ));
            }
        }
    }
    Ok(())
}

/// Mixer-only writes taken back in the same frame, same-value writes and writes to the model a
/// part does not play leave the sound bit-identical: a twin engine without them, in the same
/// blocks, renders the same. The sequences keep every part on its model.
fn check_twin(seed: u32) -> Result<(), String> {
    let mut rng = Rng::new(seed);
    let bindings = &engine_parameters().bindings;
    let count = SPEC.params().len();
    let models: Vec<(&str, f64)> = every_model(0.0)
        .into_iter()
        .map(|(id, _)| (id, f64::from(rng.next_u32() % 2)))
        .collect();
    let model_of = |obj: Obj| {
        let id = match obj {
            Obj::Kick => "kick_model",
            Obj::Snare => "snare_model",
            Obj::Tom1 | Obj::Tom2 | Obj::Tom3 => "toms_model",
            Obj::Hats => "hats_model",
            Obj::Ride => "ride_model",
            Obj::Crash => "crash_model",
            Obj::Kit => return None,
        };
        models.iter().find(|(m, _)| *m == id).map(|(_, v)| *v)
    };
    let inactive: Vec<usize> = (0..count)
        .filter(
            |i| match (bindings[*i].effect, model_of(bindings[*i].object)) {
                (Effect::Acoustic, Some(m)) => m == 1.0,
                (Effect::Analog, Some(m)) => m == 0.0,
                _ => false,
            },
        )
        .collect();
    let mixer: Vec<usize> = (0..count)
        .filter(|i| bindings[*i].effect == Effect::Mix)
        .collect();
    let (shared, total) = sequence(&mut rng, false);
    let mut a = engine_with(RATE, &models);
    let mut b = engine_with(RATE, &models);
    let mut values: Vec<f64> = SPEC.defaults();
    for (id, v) in &models {
        values[wire(id)] = *v;
    }
    // The extra writes A gets, at random frames between the shared actions.
    let mut extra: Vec<(usize, Vec<(usize, f64)>)> = Vec::new();
    for _ in 0..(4 + rng.next_u32() % 12) {
        let at = (rng.next_u32() as usize) % total.max(1);
        extra.push((at, Vec::new()));
    }
    extra.sort_by_key(|(at, _)| *at);
    let mut out_a = [Vec::new(), Vec::new()];
    let mut out_b = [Vec::new(), Vec::new()];
    let mut frames: Vec<usize> = shared
        .iter()
        .map(|(at, _)| *at)
        .chain(extra.iter().map(|(at, _)| *at))
        .collect();
    frames.sort_unstable();
    frames.dedup();
    let mut shared_i = 0;
    let mut extra_i = 0;
    let mut log = Vec::new();
    for at in frames {
        let n = at - out_a[0].len();
        let block_seed = rng.next_u32();
        render_into(&mut a, &mut Rng::new(block_seed), n, &mut out_a);
        render_into(&mut b, &mut Rng::new(block_seed), n, &mut out_b);
        while shared_i < shared.len() && shared[shared_i].0 == at {
            let action = shared[shared_i].1;
            if let Action::Set(index, v) = action {
                values[index] = v;
            }
            apply(&mut a, action);
            apply(&mut b, action);
            shared_i += 1;
        }
        while extra_i < extra.len() && extra[extra_i].0 == at {
            let (index, writes) = match rng.next_u32() % 3 {
                0 => {
                    let index = (rng.next_u32() as usize) % count;
                    (index, vec![values[index]])
                }
                1 => {
                    let index = mixer[(rng.next_u32() as usize) % mixer.len()];
                    (index, vec![random_value(&mut rng, index), values[index]])
                }
                _ if !inactive.is_empty() => {
                    let index = inactive[(rng.next_u32() as usize) % inactive.len()];
                    (index, vec![random_value(&mut rng, index)])
                }
                _ => continue,
            };
            for v in writes {
                log.push((at, SPEC.params()[index].id.as_str(), v));
                apply(&mut a, Action::Set(index, v));
            }
            extra_i += 1;
        }
    }
    let block_seed = rng.next_u32();
    let n = total - out_a[0].len();
    render_into(&mut a, &mut Rng::new(block_seed), n, &mut out_a);
    render_into(&mut b, &mut Rng::new(block_seed), n, &mut out_b);
    for (a, b) in out_a.iter().zip(&out_b) {
        if let Some(f) = (0..total).find(|f| a[*f] != b[*f]) {
            let writes: Vec<_> = log.iter().filter(|w| w.0 <= f).collect();
            return Err(format!(
                "differs at frame {f} ({} vs {}), models {models:?}, extra writes before it: {writes:?}",
                a[f], b[f]
            ));
        }
    }
    Ok(())
}

/// The same sequence at the same frames in two independent random block partitions renders
/// bit-identically: block sizes and extra splits change nothing (F30, F31).
fn check_partition(seed: u32) -> Result<(), String> {
    let mut rng = Rng::new(seed);
    let (actions, total) = sequence(&mut rng, true);
    let mut a = Engine::new(RATE);
    let mut b = Engine::new(RATE);
    let mut blocks_a = Rng::new(rng.next_u32());
    let mut blocks_b = Rng::new(rng.next_u32());
    let mut out_a = [Vec::new(), Vec::new()];
    let mut out_b = [Vec::new(), Vec::new()];
    for &(at, action) in &actions {
        let n = at - out_a[0].len();
        render_into(&mut a, &mut blocks_a, n, &mut out_a);
        render_into(&mut b, &mut blocks_b, n, &mut out_b);
        apply(&mut a, action);
        apply(&mut b, action);
    }
    let n = total - out_a[0].len();
    render_into(&mut a, &mut blocks_a, n, &mut out_a);
    render_into(&mut b, &mut blocks_b, n, &mut out_b);
    for (a, b) in out_a.iter().zip(&out_b) {
        if let Some(f) = (0..total).find(|f| a[*f] != b[*f]) {
            let near: Vec<_> = actions
                .iter()
                .filter(|(at, _)| *at + 6000 >= f && *at <= f)
                .collect();
            return Err(format!(
                "differs at frame {f} ({} vs {}), actions before it: {near:?}",
                a[f], b[f]
            ));
        }
    }
    Ok(())
}

/// Renders `actions` (frames relative to `from`) into `e` and its output from frame `from` on,
/// in blocks from `blocks`, until frame `from + total`.
fn play(
    e: &mut Engine,
    blocks: &mut Rng,
    actions: &[(usize, Action)],
    from: usize,
    total: usize,
    out: &mut [Vec<f32>; 2],
) {
    for &(at, action) in actions {
        let n = from + at - out[0].len();
        render_into(e, blocks, n, out);
        apply(e, action);
    }
    let n = from + total - out[0].len();
    render_into(e, blocks, n, out);
}

/// The first frame from `from` on where `a` and `b` differ, with both values.
fn first_difference(a: &[Vec<f32>; 2], b: &[Vec<f32>; 2], from: usize) -> Option<String> {
    a.iter().zip(b).find_map(|(a, b)| {
        (from..a.len())
            .find(|f| a[*f] != b[*f])
            .map(|f| format!("frame {f} ({} vs {})", a[f], b[f]))
    })
}

/// A reset forgets everything but the parameters: an engine with a random history (strikes,
/// switches, panics, chokes, resets) and one that only got the same parameter writes, reset at
/// the same frame, render the same afterwards for the same random sequence.
fn check_reset(seed: u32) -> Result<(), String> {
    let mut rng = Rng::new(seed);
    let (mut history, _) = sequence(&mut rng, true);
    history.pop(); // the final panic
    let reset_at = history.last().map_or(0, |a| a.0) + (rng.next_u32() % 3000) as usize;
    let (after, total) = sequence(&mut rng, true);
    let blocks = rng.next_u32();
    reset_difference(&history, reset_at, &after, total, blocks)
}

/// For [`check_reset`].
fn reset_difference(
    history: &[(usize, Action)],
    reset_at: usize,
    after: &[(usize, Action)],
    total: usize,
    blocks: u32,
) -> Result<(), String> {
    let writes: Vec<(usize, Action)> = history
        .iter()
        .filter(|(_, a)| matches!(a, Action::Set(..)))
        .copied()
        .collect();
    let mut loud = Engine::new(RATE);
    let mut quiet = Engine::new(RATE);
    let mut out_loud = [Vec::new(), Vec::new()];
    let mut out_quiet = [Vec::new(), Vec::new()];
    let mut blocks_loud = Rng::new(blocks);
    let mut blocks_quiet = Rng::new(blocks);
    play(
        &mut loud,
        &mut blocks_loud,
        history,
        0,
        reset_at,
        &mut out_loud,
    );
    play(
        &mut quiet,
        &mut blocks_quiet,
        &writes,
        0,
        reset_at,
        &mut out_quiet,
    );
    loud.reset();
    quiet.reset();
    play(
        &mut loud,
        &mut blocks_loud,
        after,
        reset_at,
        total,
        &mut out_loud,
    );
    play(
        &mut quiet,
        &mut blocks_quiet,
        after,
        reset_at,
        total,
        &mut out_quiet,
    );
    match first_difference(&out_loud, &out_quiet, reset_at) {
        Some(at) => Err(format!(
            "differs after the reset at {reset_at}: {at}; history {history:?}; after it {after:?}"
        )),
        None => Ok(()),
    }
}

/// The model parameter that selects the model of `art`'s part.
fn model_of_art(art: Art) -> &'static str {
    match art {
        Art::Kick => "kick_model",
        Art::Snare | Art::Rimshot | Art::CrossStick | Art::Clap => "snare_model",
        Art::Tom(_) => "toms_model",
        Art::Closed | Art::Open | Art::Pedal => "hats_model",
        Art::Bow | Art::Bell => "ride_model",
        Art::Crash => "crash_model",
    }
}

/// A model choice that never sounded changes nothing: before a part's first strike, switching
/// its model away and back (the sympathetic resonance off, so the part is silent) leaves the
/// sound bit-identical against a twin without the switches, the first attack included (F29).
fn check_unsounded_model(seed: u32) -> Result<(), String> {
    let mut rng = Rng::new(seed);
    let models: Vec<(&str, f64)> = every_model(0.0)
        .into_iter()
        .map(|(id, _)| (id, f64::from(rng.next_u32() % 2)))
        .collect();
    let (id, model) = models[(rng.next_u32() as usize) % models.len()];
    let resonance = wire("kit_resonance");
    let (mut shared, total) = sequence(&mut rng, false);
    shared.retain(|(_, a)| !matches!(a, Action::Set(i, _) if *i == resonance));
    let first = shared
        .iter()
        .find(|(_, a)| matches!(a, Action::Strike(art, _) if model_of_art(*art) == id))
        .map_or(total, |a| a.0);
    if first == 0 {
        return Ok(());
    }
    // Away at one frame, back at the next one drawn (or the same), all before the first strike.
    let mut frames: Vec<usize> = (0..2 * (1 + rng.next_u32() % 3))
        .map(|_| (rng.next_u32() as usize) % first)
        .collect();
    frames.sort_unstable();
    let index = wire(id);
    let mut switches: Vec<(usize, Action)> = frames
        .chunks(2)
        .flat_map(|pair| {
            [
                (pair[0], Action::Set(index, 1.0 - model)),
                (pair[1], Action::Set(index, model)),
            ]
        })
        .chain(shared.iter().copied())
        .collect();
    switches.sort_by_key(|(at, _)| *at);
    let set = [models.as_slice(), &[("kit_resonance", 0.0)]].concat();
    let blocks = rng.next_u32();
    let mut a = engine_with(RATE, &set);
    let mut b = engine_with(RATE, &set);
    let mut out_a = [Vec::new(), Vec::new()];
    let mut out_b = [Vec::new(), Vec::new()];
    play(
        &mut a,
        &mut Rng::new(blocks),
        &switches,
        0,
        total,
        &mut out_a,
    );
    play(&mut b, &mut Rng::new(blocks), &shared, 0, total, &mut out_b);
    match first_difference(&out_a, &out_b, 0) {
        Some(at) => Err(format!(
            "{id} away from {model} before frame {first} changes {at}; switches at {frames:?}"
        )),
        None => Ok(()),
    }
}

fn run_seeds(check: fn(u32) -> Result<(), String>, first: u32, count: u32) {
    let failures: Vec<String> = seeds(first, count)
        .into_iter()
        .filter_map(|seed| check(seed).err().map(|e| format!("seed {seed}: {e}")))
        .collect();
    assert!(
        failures.is_empty(),
        "{} of {count} sequences failed:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

#[test]
fn random_transitions_keep_the_invariants() {
    run_seeds(check, 1, 200);
}

#[test]
fn random_neutral_writes_leave_the_sound_unchanged() {
    run_seeds(check_twin, 1, 200);
}

#[test]
fn random_block_partitions_render_the_same() {
    run_seeds(check_partition, 1, 200);
}

#[test]
fn random_resets_forget_the_history() {
    run_seeds(check_reset, 1, 200);
}

#[test]
#[ignore = "long: thousands of random sequences"]
fn random_resets_forget_the_history_long() {
    run_seeds(check_reset, 1000, 3000);
}

#[test]
fn random_unsounded_model_choices_change_nothing() {
    run_seeds(check_unsounded_model, 1, 200);
}

#[test]
#[ignore = "long: thousands of random sequences"]
fn random_unsounded_model_choices_change_nothing_long() {
    run_seeds(check_unsounded_model, 1000, 3000);
}

#[test]
#[ignore = "long: thousands of random sequences"]
fn random_block_partitions_render_the_same_long() {
    run_seeds(check_partition, 1000, 3000);
}

#[test]
#[ignore = "long: thousands of random sequences"]
fn random_transitions_keep_the_invariants_long() {
    run_seeds(check, 1000, 3000);
}

#[test]
#[ignore = "long: thousands of random sequences"]
fn random_neutral_writes_leave_the_sound_unchanged_long() {
    run_seeds(check_twin, 1000, 3000);
}
