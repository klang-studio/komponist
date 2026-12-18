//! The kit bus's room and overheads: size and level changes.

use super::*;

/// The room alone: a kick and a snare with full room, rendered in 64-frame blocks while
/// `size(block)` sets the room size before each block, minus the same render without room (the
/// room only adds to the close signals and overheads).
fn room_only(size: impl Fn(usize) -> f64, frames: usize) -> Vec<f32> {
    let index = SPEC.wire(&ParamId::new("kit_room_size")).unwrap() as usize;
    let play = |room: f64| {
        let mut e = engine_with(RATE, &[("kit_room", room), ("kit_resonance", 0.0)]);
        e.strike(Art::Kick, 120);
        e.strike(Art::Snare, 110);
        let mut out = Vec::new();
        for block in 0..frames / 64 {
            e.set_param(index, size(block));
            out.extend(mono(&render(&mut e, 64)));
        }
        out
    };
    let wet = play(1.0);
    let dry = play(0.0);
    wet.iter().zip(&dry).map(|(w, d)| w - d).collect()
}

/// A room-size change too small to move any delay line leaves the room's lines where they are
/// (F15): 0.475 → 0.47511 (every line keeps its length in frames) after 2000 frames changes the
/// room's tail by no more than the change of its decay (a thousandth of its peak), instead of
/// jumping to other positions in the lines.
#[test]
fn unchanged_delay_lengths_preserve_ring_positions() {
    let frames = 24_000;
    let steady = room_only(|_| 0.475, frames);
    let nudged = room_only(|b| if b < 2000 / 64 { 0.475 } else { 0.47511 }, frames);
    let peak = steady.iter().fold(0.0f32, |a, v| a.max(v.abs()));
    let diff = steady
        .iter()
        .zip(&nudged)
        .map(|(a, b)| (a - b).abs())
        .fold(0.0, f32::max);
    assert!(peak > 1e-3, "no room");
    assert!(
        diff < 1e-3 * peak,
        "the nudge moved the room: {diff} (peak {peak})"
    );
}

/// A slow sweep of the room size (0.3 → 0.7 over 2 s, and back) moves the room's lines without
/// discontinuities: its largest step between samples stays within twice the largest of the
/// room at a fixed size.
#[test]
fn a_slow_room_size_sweep_does_not_click() {
    let frames = 2 * RATE as usize;
    let blocks = (frames / 64) as f64;
    let steady = room_only(|_| 0.5, frames);
    let a = largest_step(&steady);
    for (from, to) in [(0.3, 0.7), (0.7, 0.3)] {
        let swept = room_only(|b| from + (to - from) * b as f64 / blocks, frames);
        let b = largest_step(&swept);
        assert!(
            b <= 2.0 * a,
            "{from} → {to}: the sweep clicks: {b} (fixed size: {a})"
        );
    }
}

/// A sudden room-size change crossfades the room to its new lines instead of jumping (F28, found
/// by the random sequences): 0.3 → 0.9 (and back) at frame 4800, while the room rings. The change
/// of the room's output starts from 0: within its first 4 frames it stays below a twentieth of
/// its peak.
#[test]
fn a_sudden_room_size_change_does_not_click() {
    let at = 4800;
    for (from, to) in [(0.3, 0.9), (0.9, 0.3)] {
        let steady = room_only(|_| from, 12_000);
        let jumped = room_only(|b| if b < at / 64 { from } else { to }, 12_000);
        let change: Vec<f32> = jumped.iter().zip(&steady).map(|(j, s)| j - s).collect();
        assert!(change[..at].iter().all(|d| *d == 0.0));
        let peak = change.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        let first = change[at..at + 4]
            .iter()
            .fold(0.0f32, |m, v| m.max(v.abs()));
        assert!(peak > 1e-3, "{from} → {to}: no change");
        assert!(
            first <= 0.05 * peak,
            "{from} → {to}: the room jumps by {first} (peak of the change {peak})"
        );
    }
}

/// A change of the room's or the overheads' level follows over 5 ms like the other mix levels
/// instead of jumping at the next block (F29, found by the random sequences): the ride and the
/// snare ringing, each level switched on and off at frame 4800. The change of the output starts
/// from 0: within its first 4 frames it stays below a twentieth of its peak.
#[test]
fn room_and_overhead_levels_do_not_jump() {
    let at = 4800;
    for (id, from, to) in [
        ("kit_room", 1.0, 0.0),
        ("kit_room", 0.0, 1.0),
        ("kit_overheads", 0.0, -24.0),
        ("kit_overheads", -24.0, 0.0),
    ] {
        let index = SPEC.wire(&ParamId::new(id)).unwrap() as usize;
        let play = |switch: bool| {
            let mut e = engine_with(RATE, &[("kit_resonance", 0.0), (id, from)]);
            e.strike(Art::Bow, 127);
            e.strike(Art::Snare, 100);
            let mut y = mono(&render(&mut e, at));
            if switch {
                e.set_param(index, SPEC.params()[index].snap(to));
            }
            y.extend(mono(&render(&mut e, 4800)));
            y
        };
        let change: Vec<f32> = play(true)
            .iter()
            .zip(&play(false))
            .map(|(a, b)| a - b)
            .collect();
        let peak = change.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        let first = change[at..at + 4]
            .iter()
            .fold(0.0f32, |m, v| m.max(v.abs()));
        assert!(peak > 1e-3, "{id} {from} → {to}: no change");
        assert!(
            first <= 0.05 * peak,
            "{id} {from} → {to}: jumps by {first} (peak of the change {peak})"
        );
    }
}

/// A change of the kit's width or perspective moves the overheads' placement (their delays and
/// side gains) by a crossfade instead of jumping (F35), which left a gap or a doubled stretch of
/// a few frames in the overheads: the floor tom ringing (a smooth, low signal) with the overheads
/// at full level, the change at frame 4800. In the 20 ms after it no step between samples
/// exceeds twice the largest of the same render without the change.
#[test]
fn width_and_perspective_move_the_overheads_smoothly() {
    let at = 4800;
    for (id, from, to) in [
        ("kit_width", 0.7, 0.0),
        ("kit_width", 0.0, 1.0),
        ("kit_perspective", 0.0, 1.0),
        ("kit_perspective", 1.0, 0.0),
    ] {
        let index = SPEC.wire(&ParamId::new(id)).unwrap() as usize;
        let play = |switch: bool| {
            let mut e = engine_with(
                RATE,
                &[
                    ("kit_resonance", 0.0),
                    ("kit_room", 0.0),
                    ("kit_overheads", 0.0),
                    (id, from),
                ],
            );
            e.strike(Art::Tom(2), 127);
            let mut y = render(&mut e, at);
            if switch {
                e.set_param(index, SPEC.params()[index].snap(to));
            }
            let rest = render(&mut e, 960);
            for (y, rest) in y.iter_mut().zip(rest) {
                y.extend(rest);
            }
            y
        };
        let (moved, steady) = (play(true), play(false));
        assert_ne!(moved, steady, "{id} {from} → {to}: no change");
        for (ch, (moved, steady)) in moved.iter().zip(&steady).enumerate() {
            let a = largest_step(&steady[at..]);
            let b = largest_step(&moved[at..]);
            assert!(
                b <= 2.0 * a,
                "{id} {from} → {to}, channel {ch}: a step of {b} (without the change {a})"
            );
        }
    }
}

/// Room-size automation faster than the room's crossfade (F32): a size change crossfades the
/// room's lines over 10 ms and one during the crossfade waits for its end and the next cell of
/// the control grid, so the room follows in steps of 10–11.3 ms whatever the block sizes. A sweep
/// 0.2 → 0.9 in 100 ms (a new value every 64 frames) does not click and the room ends at 0.9
/// one crossfade and a cell after the last write.
#[test]
fn a_fast_room_size_sweep_reaches_its_end_without_clicks() {
    let frames = RATE as usize;
    let sweep = (0.1 * RATE) as usize / 64;
    let size = |b: usize| {
        if b < sweep {
            0.2 + 0.7 * b as f64 / sweep as f64
        } else {
            0.9
        }
    };
    let a =
        largest_step(&room_only(|_| 0.2, frames)).max(largest_step(&room_only(|_| 0.9, frames)));
    let b = largest_step(&room_only(size, frames));
    assert!(b <= 2.0 * a, "the sweep clicks: {b} (fixed sizes: {a})");
    let index = SPEC.wire(&ParamId::new("kit_room_size")).unwrap() as usize;
    let snap = |v: f64| SPEC.params()[index].snap(v);
    let mut e = engine_with(RATE, &[("kit_room", 1.0), ("kit_resonance", 0.0)]);
    e.strike(Art::Snare, 110);
    for block in 0..=sweep {
        e.set_param(index, snap(size(block)));
        // Blocks off the grid: the room follows the same steps.
        render(&mut e, 64 + block % 3);
    }
    assert_ne!(e.room_size(), snap(0.9) as f32, "already at the end");
    render(&mut e, (0.010 * RATE) as usize + 64);
    assert_eq!(e.room_size(), snap(0.9) as f32);
}
