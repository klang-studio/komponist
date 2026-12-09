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

/// Mapping range track (Track Macros proposal §8.1).
pub(super) const MACRO_RANGE_TRACK: f32 = 4.0;
/// Mapping range current-value marker (Track Macros proposal §8.1).
pub(super) const MACRO_RANGE_MARK: [f32; 2] = [2.0, 8.0];
/// Mapping range handle (Track Macros proposal §8.1).
pub(super) const MACRO_RANGE_HANDLE: [f32; 2] = [6.0, 12.0];
/// Mapping curve glyph (Track Macros proposal §8.1).
pub(super) const MACRO_CURVE_SIZE: [f32; 2] = [28.0, 18.0];
/// Leave room for the signed value and the standard NumberField text-entry padding.
pub(super) const MACRO_CURVE_ENTRY_WIDTH: f32 = 56.0;

/// Width of the mapping editor before the card redesign, keeping its controls on one row.
pub(super) const MAPPINGS_WIDTH: f32 = komponist_tokens::device::grid::PADDING * 2.0
    + 4.0 * komponist_tokens::device::grid::CELL[0]
    + 3.0 * komponist_tokens::device::grid::GAP;
/// Space for several mapping rows in the compact window.
pub(super) const MAPPINGS_MAX_HEIGHT: f32 = komponist_tokens::device::frame::TOTAL_H;
