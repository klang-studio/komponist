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
