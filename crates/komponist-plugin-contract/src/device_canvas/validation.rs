//! The limits a display list must keep and the checks its parts share.

use super::Point;

/// Every shape of a list counts, groups and targets included.
/// Raised from 512 with [`MAX_BYTES`](super::MAX_BYTES): Forte's Tine page draws about 540.
pub(super) const MAX_SHAPES: usize = 4096;
pub(super) const MAX_POINTS: usize = 1024;
/// Nesting of groups and of conditions.
pub(super) const MAX_DEPTH: usize = 8;
/// Coordinates beyond this are rejected, whatever the canvas's view box.
pub(super) const MAX_COORDINATE: f32 = 100_000.0;
/// The widest stroke, in points.
pub(super) const MAX_WIDTH: f32 = 16.0;
pub(super) const MAX_TEXT: usize = 32;

/// A key of a canvas, a label, a live channel or a target: lowercase ASCII, digits, `-` and `_`.
pub(crate) fn canvas_key(key: &str) -> bool {
    (1..=32).contains(&key.len())
        && key.as_bytes()[0].is_ascii_lowercase()
        && key.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'-' | b'_')
        })
}

pub(super) fn coordinate(value: f32) -> bool {
    value.is_finite() && value.abs() <= MAX_COORDINATE
}

pub(super) fn point(p: Point) -> bool {
    p.into_iter().all(coordinate)
}

pub(super) fn unit(value: f32) -> bool {
    (0.0..=1.0).contains(&value)
}
