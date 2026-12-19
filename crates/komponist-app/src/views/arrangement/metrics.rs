//! Sizes of the arrangement that the handoff gives only in the screen data (`Screens.dc.html`
//! `arrangement()` and its markup, `ks-view.js` `arrView`, `clipView`, `Prototyp.dc.html`), with
//! their source. Sizes that are a spacing token, or a sum of them, are written that way.
//!
//! Rule 2 wants these in `komponist_ui::widgets::metrics`; WP-40 may not change that crate, so they
//! live here until the orchestrator moves them (contract change request in the WP-40 report).

use komponist_tokens::{size, space};

/// Height of the arrangement ruler and its tools (R2 decision).
pub const RULER_HEIGHT: f32 = 30.0;
/// Grid field width in the wide ruler corner (arrangement README).
pub const GRID_WIDTH: f32 = 80.0;
/// Grid field width at 180 px track columns (arrangement README).
pub const GRID_WIDTH_COMPACT: f32 = 76.0;
/// Gap between the arrangement ruler tools.
pub const TOOL_GAP: f32 = space::SPACE_2;
/// Gap between the zoom buttons (arrangement tools).
pub const ZOOM_BUTTON_GAP: f32 = space::SPACE_0_5;

/// One-pixel refusal hatch stroke (audio proposal mockup 08).
pub const AUDIO_DROP_HATCH_WIDTH: f32 = 1.0;

/// S10 empty project hint: width of the text block (`width:420px`).
pub const EMPTY_HINT_WIDTH: f32 = 420.0;
/// S10: gap between title, text and buttons (`gap:12px`).
pub const EMPTY_HINT_GAP: f32 = space::SPACE_3;
/// S10: extra space above the buttons (`margin-top:4px`).
pub const EMPTY_BUTTONS_TOP: f32 = space::SPACE_1;
/// S10: gap between the two buttons (`gap:8px`).
pub const EMPTY_BUTTON_GAP: f32 = space::SPACE_2;
/// S10: button height (`height:28px`).
pub const EMPTY_BUTTON_HEIGHT: f32 = 28.0;
/// S10: button padding (`padding:0 12px`).
pub const EMPTY_BUTTON_PADDING_X: f32 = space::SPACE_3;

/// Clip: the length is dragged within this distance of the right end (`clipDown`:
/// `x > el.offsetWidth - 8`).
pub const CLIP_EDGE_GRAB: f32 = 8.0;

/// Track header: the height is dragged within this distance of the bottom edge (an interaction
/// size, not a design value; the edge itself is the 1 px separator).
pub const HEIGHT_GRAB: f32 = 3.0;
/// Track reorder: the insert line (`ix.header` "Einfügelinie 2 px akzent").
pub const INSERT_LINE: f32 = 2.0;

/// Minimum distance in px between two drawn grid lines. Where the chosen "Raster" would crowd, the
/// grid is drawn one musical level coarser ([`komponist_ui::timeline::display_step`]). `space.2`
/// (8 px): with 1 px lines that leaves 7 px of lane between lines (6 px was still read as a hatch
/// pattern on the 1x snapshots), and it is the threshold the ruler labels already use (not a
/// design value).
pub const GRID_MIN_SPACING: f32 = space::SPACE_2;

/// A group's row (WP-103, routing proposal 05-arrangement, „Gruppe“): 36 px, the folder row. Folded
/// it is as high as a track row, with the silhouette of its members' clips drawn larger.
pub const GROUP_ROW: f32 = 36.0;
/// The part of a group's or effect bus's row height, centred, in which a dragged track header
/// sets the output to that bus; the outer quarters keep reordering (owner decision 2026-11-15).
pub const DROP_ONTO_MIDDLE: f32 = 0.5;
/// A folded group's row (`05-arrangement`: 56 px).
pub const GROUP_ROW_FOLDED: f32 = size::track::DEFAULT;
/// An effect bus's row in the „Busse“ section (`05-arrangement`: 32 px, `size.track.min`).
pub const BUS_ROW: f32 = size::track::MIN;
/// Height of the foldable pinned bus section header (overview finding 10).
pub const SECTION_LABEL: f32 = size::MENU_ROW;
/// Size of the group fold triangle's hit area.
pub const FOLD_HIT: f32 = size::ICON;
/// The group base colour's share in its header surface (overview finding 2).
pub const GROUP_TINT_SHARE: f64 = 0.38;
/// The silhouette of a group's lane: the clips' areas in `surface.3`, inset from the row's edges by
/// this much (`05-arrangement`).
pub const SILHOUETTE_INSET: f32 = space::SPACE_1;
/// A bus header's M S toggles are the track toggles; the meter at its right is the header meter.
pub const BUS_METER_GAP: f32 = space::SPACE_1;
/// Thickness of the bracket that links a group's members to the group (`05-arrangement`: 3 px in
/// the bus colour).
pub const BRACKET: f32 = 3.0;
/// Indent of a group's members in the arrangement (`05-arrangement`: 14 px).
pub const MEMBER_INDENT: f32 = space::SPACE_3 + space::SPACE_0_5;
/// Four brackets leave 168 points in a wide header, the minimum for the audio input
/// and the empty automation toggle side by side in a short row.
pub const MAX_HEADER_BRACKETS: u8 = 4;

/// Keep the nearest groups visible without pushing controls into each other.
pub fn member_indent(depth: u8) -> f32 {
    f32::from(depth.min(MAX_HEADER_BRACKETS)) * MEMBER_INDENT
}

/// Clip automation proposal mockup 04: a spline badge before the loop editing corner.
pub const CLIP_AUTOMATION_ICON: f32 = 10.0;
pub const CLIP_LOOP_ICON_INSET: f32 = 18.0;
pub const CLIP_AUTOMATION_THRESHOLD: f32 = 48.0;

/// Dash length for the audio drop preview outline.
pub const AUDIO_DROP_DASH: [f32; 2] = [3.0, 3.0];

/// Grab distance on either side of the loop band's endpoint; shared with other timeline grips.
pub const LOOP_EDGE_GRAB: f32 = space::SPACE_1;
/// Faint lane tints beneath the loop band, from the arrangement loop-range decision.
pub const LOOP_LANE_TINT_ACTIVE: f32 = 0.08;
pub const LOOP_LANE_TINT_INACTIVE: f32 = 0.045;
