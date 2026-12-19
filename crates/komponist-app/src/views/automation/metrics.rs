//! Automation proposal §9 and mockups 01–06.

use komponist_tokens::space;

/// Diameter of a visible point and its accessible hit area.
pub const POINT: f32 = 7.0;
pub const POINT_HIT: f32 = 10.0;
/// Diameter of the hollow diamond between control points.
pub const HANDLE: f32 = 5.0;
/// Width of the painted curve.
pub const CURVE_WIDTH: f32 = 1.5;
/// Clip envelopes need a stronger stroke against the piano roll and step sequencer grids.
pub const CLIP_CURVE_WIDTH: f32 = 2.5;
/// Keep the endpoint circles inside the clip plot, including at 0% and 100%.
pub const CLIP_VALUE_INSET: f32 = POINT / 2.0 + 1.0;
/// Dense points collapse into their pixel column.
pub const POINT_DENSITY: f32 = 3.0;
/// Chooser width, including the hints to the right of a parameter.
pub const CHOOSER_WIDTH: f32 = 280.0;
pub const CHOOSER_HEIGHT: f32 = 320.0;
/// Height of the compact mode chip.
pub const CHIP_HEIGHT: f32 = 20.0;
/// The header's automation toggle (automation-toggle proposal, variant B, owner 2026-12-11,
/// internal notes): the spline icon, 12 px like the former button's icon.
pub const TOGGLE_ICON: f32 = 12.0;
/// Height of the toggle's hover and record ground, `space.1` beside the icon.
pub const TOGGLE_HEIGHT: f32 = 16.0;
pub const TOGGLE_PAD: f32 = space::SPACE_1;
/// The plus before the icon of an owner without lanes (on hover), `space.0.5` from it.
pub const TOGGLE_PLUS: f32 = 10.0;
pub const TOGGLE_PLUS_GAP: f32 = space::SPACE_0_5;
/// The toggle's width, and with the plus.
pub const TOGGLE_WIDTH: f32 = TOGGLE_PAD + TOGGLE_ICON + TOGGLE_PAD;
pub const TOGGLE_WIDTH_EMPTY: f32 = TOGGLE_WIDTH + TOGGLE_PLUS + TOGGLE_PLUS_GAP;
/// How far the toggle sits below the centre of a track header's second line, so it keeps a gap
/// to the buttons above (the owner asked for more room twice in the mockups).
pub const TOGGLE_DROP: f32 = space::SPACE_1;
/// The least gap between the buttons and the toggle below them; with less room the toggle moves
/// to the name line.
pub const TOGGLE_BELOW_GAP: f32 = space::SPACE_0_5;
/// The gap before M where the toggle sits on the name line (groups, buses, master, short rows).
pub const TOGGLE_LINE_GAP: f32 = space::SPACE_3;
/// The number of recently moved targets in the chooser.
pub const RECENT_TARGETS: usize = 3;

/// Clip lane height and chooser width (automation proposal §9.2, mockup 04).
pub const CLIP_HEIGHT_MIN: f32 = 48.0;
pub const CLIP_HEIGHT_DEFAULT: f32 = 96.0;
pub const CLIP_HEIGHT_MAX: f32 = 200.0;
pub const CLIP_CHOOSER_WIDTH: f32 = 142.0;

/// Alpha of the record-preview fill under a freshly written curve: the curve fill, lighter than
/// the stroke, so the grid stays readable through it.
pub const RECORD_FILL_ALPHA: f32 = 0.22;
/// Alpha of the marquee rectangle's fill; the accent border carries the shape.
pub const MARQUEE_FILL_ALPHA: f32 = 0.15;
/// Value change of one Up/Down key press or one accessibility increment: 1 % of the range.
pub const VALUE_STEP: f32 = 0.01;
/// Value change of Shift+Up/Down: 0.1 % of the range, a tenth of [`VALUE_STEP`].
pub const VALUE_STEP_FINE: f32 = 0.001;
/// Factor on the vertical movement of a point drag while Shift is held (fine adjustment).
pub const FINE_DRAG_FACTOR: f32 = 0.1;
