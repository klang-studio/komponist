//! The control grid: the engine's running frame count in cells of [`GRID`] frames. Audio runs per
//! sample; control state (smoothers and level ramps, pitch glides, noise envelopes, energy
//! followers, denormal flushes, sleep checks) moves only at the cells' edges: a value is computed
//! at a cell's start and held or ramped across the cell, a sleep check or a flush runs at its
//! end. The engine renders a cell in one call when nothing interrupts it; an event (a strike, a
//! parameter write, an ignored MIDI event, the end of the host's block) splits it, and a split
//! changes no control state. So any partition of the same events renders the same samples.
//!
//! An event that changes what a model plays (a strike, a choke) recomputes that model's control
//! values for the rest of the cell at once; a parameter write reaches a sounding model at the
//! next cell (within 1.3 ms at 48 kHz).

use crate::modal::MAX_BLOCK;

/// Frames of one cell.
pub const GRID: usize = MAX_BLOCK;

/// The frames one render call covers, within one cell of the grid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    /// The first frame's place in its cell.
    pub phase: usize,
    /// Frames (`phase + len ≤ GRID`).
    pub len: usize,
    /// Whether the span ends its cell.
    pub last: bool,
}

impl Span {
    /// A cell of its own, `len ≤ GRID` frames: how a model renders outside the engine (its tests).
    #[cfg(test)]
    pub const fn cell(len: usize) -> Span {
        Span {
            phase: 0,
            len,
            last: true,
        }
    }

    /// Frames `phase .. phase + len` of a cell of [`GRID`] frames.
    pub const fn within(phase: usize, len: usize) -> Span {
        Span {
            phase,
            len,
            last: phase + len == GRID,
        }
    }

    /// Whether the span starts its cell.
    pub const fn first(self) -> bool {
        self.phase == 0
    }

    /// Frames from the span's start to its cell's end.
    pub const fn rest(self) -> usize {
        if self.last {
            self.len
        } else {
            GRID - self.phase
        }
    }

    /// The span cut after `at ≤ len` frames into a head and a tail; the one that holds the
    /// span's last frame ends the cell if the span does.
    pub const fn split(self, at: usize) -> (Span, Span) {
        let head = Span {
            phase: self.phase,
            len: at,
            last: self.last && at == self.len,
        };
        let tail = Span {
            phase: self.phase + at,
            len: self.len - at,
            last: self.last && at < self.len,
        };
        (head, tail)
    }
}

/// Renders `out` with `render` as cells of their own, at most [`GRID`] frames each: how a model
/// renders outside the engine.
#[cfg(test)]
pub fn cells(out: &mut [f32], mut render: impl FnMut(Span, &mut [f32])) {
    for chunk in out.chunks_mut(GRID) {
        render(Span::cell(chunk.len()), chunk);
    }
}
