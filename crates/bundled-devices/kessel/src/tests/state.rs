//! State a hit, a configuration or a host action latches, and what may not reach it later
//! (review of PR #631).

use super::*;
use crate::grid::cells;

/// Renders `frames` of `f` in cells of the control grid.
fn cells_of(frames: usize, mut f: impl FnMut(crate::grid::Span, &mut [f32])) -> Vec<f32> {
    let mut y = vec![0.0; frames];
    cells(&mut y, |s, c| f(s, c));
    y
}

/// An analog ride bell keeps the pitch of its strike: a tune written for a later strike of the
/// other model does not move the ringing bell (its cluster keeps the old pitch too).
#[test]
fn a_ringing_analog_bell_keeps_its_pitch() {
    use crate::circuit::{Hit, Metal, MetalKind};
    let play = |retune: bool| {
        let mut m = Metal::new(MetalKind::Ride, RATE, 9);
        m.bell = 1.0;
        m.strike(Hit::Bell, 1.0);
        let mut y = cells_of(2400, |s, c| m.render(c, s));
        if retune {
            m.tune = 7.0;
        }
        y.extend(cells_of(4800, |s, c| m.render(c, s)));
        y
    };
    let (kept, retuned) = (play(false), play(true));
    assert_eq!(
        kept.iter().zip(&retuned).position(|(a, b)| a != b),
        None,
        "the bell follows a tune it was not struck with"
    );
}

/// A cross-stick strikes only the rim: it leaves the decay of a rimshot's noise and the tuning
/// of the ringing body as the rimshot set them.
#[test]
fn a_cross_stick_leaves_a_rimshot_tail_alone() {
    use crate::circuit::{AnalogSnare, Hit};
    let play = |cross: bool| {
        let mut s = AnalogSnare::new(RATE, 5);
        s.strike(Hit::Rimshot, 1.0);
        let mut y = cells_of(480, |sp, c| s.render(c, sp));
        if cross {
            s.strike(Hit::CrossStick, 0.3);
        }
        y.extend(cells_of(9600, |sp, c| s.render(c, sp)));
        y
    };
    let (plain, crossed) = (play(false), play(true));
    // The cross-stick adds its short rim click (0.6 ms resonators, gone after 100 ms); the
    // rimshot's noise and body ring on unchanged.
    let from = 480 + 4800;
    let tail = |y: &[f32]| rms(&y[from..]);
    let diff: Vec<f32> = plain[from..]
        .iter()
        .zip(&crossed[from..])
        .map(|(a, b)| a - b)
        .collect();
    assert!(
        rms(&diff) <= 1e-3 * tail(&plain),
        "the rimshot's tail changed by {} (tail {})",
        rms(&diff),
        tail(&plain)
    );
}

/// An acoustic clap whose recordings did not load stays silent and idle after a strike, instead
/// of waiting forever for clappers it cannot play.
#[test]
fn a_clap_without_recordings_stays_idle() {
    use crate::clap::ClapEnsemble;
    let mut c = ClapEnsemble::without_recordings(RATE, 9);
    c.strike(1.0, 0.0);
    let y = cells_of(RATE as usize, |s, o| c.render(o, s));
    assert!(y.iter().all(|v| *v == 0.0));
    assert!(c.idle(), "a clap without recordings stays busy");
}

/// An engine that got `set` just before a reset in the middle of a cell, and one that got it long
/// before: after the reset both render `then` the same.
fn reset_after_a_late_write(set: &[(&str, f64)], then: impl Fn(&mut Engine) -> Vec<f32>) {
    let play = |late: bool| {
        let base = [("kit_resonance", 1.0), ("kit_overheads", 0.0)];
        let mut e = engine_with(RATE, &base);
        let write = |e: &mut Engine| {
            for (id, v) in set {
                let index = SPEC.wire(&ParamId::new(*id)).unwrap() as usize;
                e.set_param(index, SPEC.params()[index].snap(*v));
            }
        };
        if !late {
            write(&mut e);
        }
        // Mid-cell: a reset keeps the grid's phase.
        render(&mut e, 4800 + 16);
        if late {
            write(&mut e);
        }
        e.reset();
        then(&mut e)
    };
    let (late, early) = (play(true), play(false));
    assert_eq!(
        late.iter().zip(&early).position(|(a, b)| a != b),
        None,
        "{set:?} written just before the reset does not hold at once"
    );
}

/// A reset takes a pending snare tuning at once: the kick's sympathetic excitation right after
/// it reaches the snare at its new tuning.
#[test]
fn a_reset_tunes_the_snare_at_once() {
    reset_after_a_late_write(&[("snare_tune", 5.0)], |e| strike(e, Art::Kick, 120, 4800));
}

/// A reset places the overheads at once: a width or perspective written before it does not
/// crossfade from the old placement at the next strike.
#[test]
fn a_reset_places_the_overheads_at_once() {
    for set in [("kit_perspective", 1.0), ("kit_width", 0.0)] {
        reset_after_a_late_write(&[set], |e| strike(e, Art::Tom(2), 120, 4800));
    }
}

/// A stop clears a tom's voice back to its base pitch: a sympathetic excitation after a reset
/// in the middle of the strike's pitch glide rings at the pitch it rings at once the glide has
/// ended.
#[test]
fn a_cleared_tom_voice_resonates_at_its_base_pitch() {
    use crate::resynth::{Controls, Voice};
    let store = crate::sampler::store().expect("the recordings");
    let input: Vec<f32> = (0..64).map(|i| if i == 3 { 0.1 } else { 0.0 }).collect();
    let play = |glide_over: bool| {
        let mut v = Voice::new(store.toms[2].as_ref().unwrap(), RATE);
        v.strike(1.0, 1.0, Controls::default());
        let frames = if glide_over { 5 * RATE as usize } else { 480 };
        cells_of(frames, |s, o| v.render(o, s));
        v.reset();
        let mut y = Vec::new();
        for _ in 0..75 {
            let mut o = [0.0f32; 64];
            v.render_with(&input, &mut o, crate::grid::Span::cell(64));
            y.extend(o);
        }
        y
    };
    let (early, late) = (play(false), play(true));
    assert_eq!(
        early.iter().zip(&late).position(|(a, b)| a != b),
        None,
        "the tom resonates at the pitch its last strike's glide had reached"
    );
}

/// The felt beater's longest contact (velocity 0.01, about 20 ms) keeps its length at every
/// supported rate up to 384 kHz.
#[test]
fn the_longest_contact_fits_at_high_rates() {
    use crate::exciter::{Contact, PulseBuf};
    let felt = Contact::new(2.5, 0.0028);
    for fs in [48_000.0f32, 192_000.0, 384_000.0] {
        let mut p = PulseBuf::new(fs);
        p.strike(felt, 0.01, 1.0, fs, 0);
        let mut y = vec![0.0; (0.05 * fs) as usize];
        p.read(&mut y);
        let len = y.iter().rposition(|v| *v != 0.0).map_or(0, |i| i + 1);
        let want = (felt.time(0.01) * fs).round() as usize;
        assert_eq!(
            len, want,
            "{fs} Hz: the contact is {len} frames, not {want}"
        );
    }
}

/// A contact pulse has the area its strike asks for at every length, down to a single frame
/// (the resynthesis contact at 8 kHz), as the resynthesis' calibration assumes.
#[test]
fn a_contact_pulse_has_the_requested_area() {
    use crate::exciter::{Contact, PulseBuf};
    for (contact, fs) in [
        (Contact::new(1.5, 0.000_12), 8_000.0f32),
        (Contact::new(1.5, 0.000_12), 48_000.0),
        (Contact::new(2.5, 0.0028), 48_000.0),
    ] {
        let mut p = PulseBuf::new(fs);
        p.strike(contact, 0.8, 1.5, fs, 0);
        let mut y = vec![0.0; 4096];
        p.read(&mut y);
        let area: f32 = y.iter().sum();
        assert!(
            (area - 1.2).abs() < 1e-5,
            "{contact:?} at {fs} Hz: area {area}, not 1.2"
        );
    }
}

/// Writes `id` = `v` into `e` (snapped).
fn write(e: &mut Engine, id: &str, v: f64) {
    let index = SPEC.wire(&ParamId::new(id)).unwrap() as usize;
    e.set_param(index, SPEC.params()[index].snap(v));
}

/// A reconfiguration of a ringing snare keeps its shell's ringing: with the wires off, a new wire
/// tension (which the resonance takes at the next cell) leaves the sound bit-identical.
#[test]
fn a_reconfigured_snare_keeps_its_shell_ringing() {
    let play = |retension: bool| {
        let mut e = engine_with(
            RATE,
            &[
                ("kit_resonance", 1.0),
                ("snare_wires", 0.0),
                ("kit_room", 0.0),
            ],
        );
        e.strike(Art::Snare, 120);
        let mut y = mono(&render(&mut e, 2400));
        if retension {
            write(&mut e, "snare_wire_tension", 0.9);
        }
        y.extend(mono(&render(&mut e, 4800)));
        y
    };
    let (kept, changed) = (play(false), play(true));
    assert_eq!(
        kept.iter().zip(&changed).position(|(a, b)| a != b),
        None,
        "an unchanged shell lost its ringing"
    );
}

/// Turning the wires off during a snare's tail clears their rattle: the snare falls silent and
/// idle instead of keeping a frozen rattle.
#[test]
fn wires_turned_off_let_the_snare_fall_asleep() {
    let mut e = engine_with(
        RATE,
        &[
            ("kit_resonance", 0.0),
            ("snare_wires", 1.0),
            ("kit_room", 0.0),
        ],
    );
    e.strike(Art::Snare, 127);
    render(&mut e, 2400);
    write(&mut e, "snare_wires", 0.0);
    e.strike(Art::Snare, 20);
    render(&mut e, 10 * RATE as usize);
    assert!(
        e.idle(),
        "the snare keeps its rattle after the wires were turned off"
    );
}

/// The 44.1 → 48 kHz resampling of the analysis keeps a unit cosine in the top bin at unit
/// amplitude: for an odd length that bin is an ordinary one, for an even length the Nyquist bin
/// (split between both signs).
#[test]
fn the_resampling_keeps_the_top_bin_of_odd_lengths() {
    use crate::resynth::to_48k;
    for (n, k) in [(147usize, 73usize), (294, 147)] {
        let x: Vec<f32> = (0..n)
            .map(|i| (2.0 * std::f64::consts::PI * k as f64 * i as f64 / n as f64).cos() as f32)
            .collect();
        let y = to_48k(&x);
        assert!(
            (y[0] - 1.0).abs() < 1e-4,
            "{n} samples, bin {k}: {} instead of 1",
            y[0]
        );
    }
}

/// Per-hit state of a resynthesized voice (the crash), against a later hit: `first` latches
/// the first hit, 4800 frames (a whole number of cells) ring, then `second` strikes a second
/// time at a negligible gain or not at all; `after` frames follow. Returns the voice.
fn crash_hits(
    first: crate::resynth::Controls,
    between: impl Fn(&mut crate::resynth::Voice),
    second: Option<crate::resynth::Controls>,
    after: usize,
) -> Box<crate::resynth::Voice> {
    use crate::resynth::Voice;
    let store = crate::sampler::store().expect("the recordings");
    let mut v = Voice::new(store.crash.as_ref().unwrap(), RATE);
    v.strike(1.0, 1.0, first);
    cells_of(4800, |s, o| v.render(o, s));
    between(&mut v);
    if let Some(c) = second {
        v.strike(0.5, 1e-9, c);
    }
    cells_of(after, |s, o| v.render(o, s));
    v
}

/// The largest ratio between two sets of band gains (both present).
fn gain_ratio(a: Option<[f32; crate::resynth::NB]>, b: Option<[f32; crate::resynth::NB]>) -> f32 {
    let (a, b) = (a.expect("gains"), b.expect("gains"));
    a.iter()
        .zip(&b)
        .filter(|(x, y)| **x > 0.0 || **y > 0.0)
        .map(|(x, y)| (x / y).max(y / x))
        .fold(1.0, f32::max)
}

/// A crash's residual keeps the decay of its own hit: a later hit at another decay leaves the
/// earlier residual's band gains where they are.
#[test]
fn a_residual_keeps_its_hit_decay() {
    use crate::resynth::Controls;
    let long = Controls {
        decay: 1.5,
        ..Controls::default()
    };
    let short = Controls {
        decay: 0.25,
        ..Controls::default()
    };
    let alone = crash_hits(long, |_| {}, None, 9600);
    let followed = crash_hits(long, |_| {}, Some(short), 9600);
    let r = gain_ratio(alone.noise_gains_now(), followed.noise_gains_now());
    assert!(r < 1.001, "the later hit's decay moved the residual by {r}");
}

/// A crash struck again after a choke does not revive the choked residual: its gains right after
/// the new hit stay at most where the choke had brought them.
#[test]
fn a_new_hit_does_not_revive_a_choked_residual() {
    use crate::resynth::Controls;
    let choke = |v: &mut crate::resynth::Voice| {
        v.choke(0.1);
        cells_of(2368, |s, o| v.render(o, s));
    };
    let choked = crash_hits(Controls::default(), choke, None, 0);
    let struck = crash_hits(Controls::default(), choke, Some(Controls::default()), 64);
    let before = choked.noise_gains_now().expect("gains");
    let after = struck.noise_gains_now().expect("gains");
    let worst = after
        .iter()
        .zip(&before)
        .filter(|(_, b)| **b > 0.0)
        .map(|(a, b)| a / b)
        .fold(0.0, f32::max);
    assert!(
        worst < 1.1,
        "the new hit revived the choked residual by {worst}"
    );
}

/// A recorded attack keeps its playback rate: a later hit at another tuning leaves the earlier
/// transient's read position where it would be alone.
#[test]
fn a_transient_keeps_its_playback_rate() {
    use crate::resynth::Controls;
    let up = Controls {
        tune: 12.0,
        ..Controls::default()
    };
    let store = crate::sampler::store().expect("the recordings");
    let play = |second: bool| {
        let mut v = crate::resynth::Voice::new(store.crash.as_ref().unwrap(), RATE);
        v.strike(1.0, 1.0, Controls::default());
        cells_of(64, |s, o| v.render(o, s));
        if second {
            v.strike(0.5, 1e-9, up);
        }
        cells_of(64, |s, o| v.render(o, s));
        v.transient_positions()
    };
    let (alone, followed) = (play(false), play(true));
    assert_eq!(
        alone.first(),
        followed.first(),
        "the later hit's tuning moved the first attack"
    );
}

/// Every velocity layer of a recorded cymbal alternates its own round robins: ride bows
/// alternating between the softest and the loudest layer play both takes of each.
#[test]
fn each_velocity_layer_keeps_its_round_robin() {
    use crate::sampler::{Controls, Cymbal, Set};
    let mut c = Cymbal::new(RATE);
    assert!(
        c.loaded(Set::Bow),
        "the recordings are missing (git lfs pull)"
    );
    let mut takes = BTreeMap::new();
    for v in [0.125, 1.0, 0.125, 1.0] {
        c.play(Set::Bow, v, 1.0, Controls::default());
        let started = c.started();
        assert_eq!(started.len(), 1);
        let (layer, take) = started[0];
        takes.entry(layer).or_insert_with(Vec::new).push(take);
        let mut y = vec![0.0; 64];
        c.render(&mut y);
    }
    for (layer, t) in &takes {
        assert_eq!(t, &vec![0, 1], "layer {layer} plays takes {t:?}");
    }
}
