//! Layout metrics for the shared track macro card and controls.

use komponist_tokens::device;

/// Width of the expanded device card (the proposal's four-column card).
pub(super) const CARD_WIDTH: f32 =
    device::grid::PADDING * 2.0 + 4.0 * device::grid::CELL[0] + 3.0 * device::grid::GAP;
/// Badge square from Track Macros proposal §8.
pub(super) const BADGE: f32 = 12.0;
/// Badge inset from Track Macros proposal §8.
pub(super) const BADGE_INSET: f32 = 1.0;
/// Mapping warning dot from Track Macros proposal §8.
pub(super) const ERROR_DOT: f32 = 6.0;
