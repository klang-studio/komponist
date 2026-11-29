//! The callback chunker the device backends share (cpal in `backend`, JACK in `jack_backend`): a
//! device callback can be longer than the size the engine was prepared for, so it runs the engine
//! once per piece of at most that size.

use std::time::Instant;

/// One piece of a device callback.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Piece {
    /// Frames from the start of the callback to the start of this piece.
    pub(crate) offset: usize,
    /// Length in frames, at least 1 and at most the prepared size.
    pub(crate) frames: usize,
    /// The end of this piece's period. A callback covers the period before its entry, so the last
    /// piece ends at callback entry and each earlier one that many frames before.
    pub(crate) now: Instant,
}

impl Piece {
    /// The frame after this piece, relative to the start of the callback.
    pub(crate) fn end(&self) -> usize {
        self.offset + self.frames
    }
}

/// RT (no allocation). The pieces of a callback of `total` frames at `sample_rate` Hz that was
/// entered at `now`, each at most `max_frames` long (a zero `max_frames` counts as 1).
pub(crate) fn pieces(total: usize, max_frames: usize, sample_rate: u32, now: Instant) -> Pieces {
    Pieces {
        total,
        max_frames: max_frames.max(1),
        sample_rate,
        now,
        offset: 0,
    }
}

/// The iterator of [`pieces`].
pub(crate) struct Pieces {
    total: usize,
    max_frames: usize,
    sample_rate: u32,
    now: Instant,
    offset: usize,
}

impl Iterator for Pieces {
    type Item = Piece;

    fn next(&mut self) -> Option<Piece> {
        if self.offset >= self.total {
            return None;
        }
        let offset = self.offset;
        let frames = self.max_frames.min(self.total - offset);
        self.offset += frames;
        let remaining =
            crate::frames_to_duration((self.total - self.offset) as u64, self.sample_rate);
        Some(Piece {
            offset,
            frames,
            now: self.now.checked_sub(remaining).unwrap_or(self.now),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn collect(total: usize, max_frames: usize, now: Instant) -> Vec<Piece> {
        let mut out = Vec::with_capacity(16);
        assert_no_alloc::assert_no_alloc(|| {
            for piece in pieces(total, max_frames, 48_000, now) {
                out.push(piece);
            }
        });
        out
    }

    #[test]
    fn a_long_callback_is_cut_into_prepared_pieces_that_end_at_entry() {
        let now = Instant::now() + Duration::from_secs(1);
        let pieces = collect(200, 64, now);
        let frames: Vec<usize> = pieces.iter().map(|p| p.frames).collect();
        assert_eq!(frames, [64, 64, 64, 8]);
        let offsets: Vec<usize> = pieces.iter().map(|p| p.offset).collect();
        assert_eq!(offsets, [0, 64, 128, 192]);
        assert_eq!(pieces.last().unwrap().now, now);
        assert_eq!(pieces.last().unwrap().end(), 200);
        for pair in pieces.windows(2) {
            assert_eq!(pair[0].end(), pair[1].offset);
            let step = pair[1].now - pair[0].now;
            let expected = crate::frames_to_duration(pair[1].frames as u64, 48_000);
            assert!(
                step.abs_diff(expected) <= Duration::from_nanos(1),
                "{step:?}"
            );
        }
        assert_eq!(
            pieces[0].now,
            now - crate::frames_to_duration(136, 48_000),
            "the first piece ends where the remaining 136 frames begin"
        );
    }

    #[test]
    fn short_and_empty_callbacks() {
        let now = Instant::now();
        assert_eq!(
            collect(100, 256, now),
            [Piece {
                offset: 0,
                frames: 100,
                now
            }]
        );
        assert_eq!(collect(256, 256, now).len(), 1);
        assert!(collect(0, 256, now).is_empty());
        // A zero prepared size cannot stall the callback.
        assert_eq!(collect(3, 0, now).len(), 3);
    }

    #[test]
    fn a_now_too_early_to_back_date_stays_at_entry() {
        // `Instant` may not reach back a whole second on a freshly booted system: the piece then
        // keeps callback entry instead of panicking.
        let now = Instant::now();
        let long = 48_000 * 3600 * 24 * 365;
        let first = pieces(long, 64, 48_000, now).next().unwrap();
        assert!(first.now <= now);
    }
}
