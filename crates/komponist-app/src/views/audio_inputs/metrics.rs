//! Layout metrics for the audio input chooser and monitors.

/// Approved D9B input chooser width, with equal source and channel columns.
pub const WIDTH: f32 = 380.0;
/// Header input meter in mockup 06, and the parallel thin input meter in mockup 06's strip.
pub const INPUT_BAR: f32 = 3.0;
/// Width of the header's input bar (mockup 06: x 12 through 106).
pub const HEADER_INPUT_WIDTH: f32 = 94.0;
/// Small A marker in the monitoring button (audio proposal §5).
pub const AUTO_MARK: f32 = 8.0;
/// Header input line disappears below this row height (audio proposal §5).
pub const INPUT_LINE_MIN: f32 = 44.0;
/// Keep D9 within the viewport while allowing longer channel/device inventories to scroll.
pub(crate) const MAX_ROWS: usize = 10;
