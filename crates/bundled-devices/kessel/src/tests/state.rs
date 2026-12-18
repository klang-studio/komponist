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
