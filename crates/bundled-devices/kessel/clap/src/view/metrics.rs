//! Canvas coordinates from the approved Kessel Anatomie proposal (internal notes).
pub(super) const SIZE: [u16; 2] = [476, 200];
pub(super) const COLUMNS: u8 = 7;
pub(super) const CONTROL_COLUMNS: u8 = 7;
pub(super) const GRID: f32 = 20.0;
pub(super) const GRID_OPACITY: f32 = 0.18;
pub(super) const TOOLBAR_TOP: f32 = 7.0;
pub(super) const TOOLBAR_HEIGHT: f32 = 22.0;
pub(super) const MENU: [f32; 4] = [8.0, 170.0, 175.0, 24.0];
pub(super) const POINT_RADIUS: f32 = 4.5;
pub(super) const POINT_HIT: f32 = 9.0;
pub(super) const POINT_TRAVEL: f32 = 94.0;
pub(super) const CURVE_STEPS: usize = 48;

// Split the six tom columns between the three short names and the longer circuit labels.
pub(super) const TOM_COLUMNS: u8 = 2;
// The lower row keeps the handle in the column opposite the extra circuit block.
pub(super) const CLAP_HANDLE: [f32; 2] = [132.0, 148.0];
// Align the spread caption with the envelope title in the same row.
pub(super) const CLAP_CAPTION: [f32; 2] = [CLAP_HANDLE[0] + POINT_TRAVEL * 0.5, 132.0];

// Anatomie: two rows above the part menu, four columns with space for arrowheads.
pub(super) mod circuit {
    pub const TOP: f32 = 46.0;
    pub const LOWER: f32 = 116.0;
    pub const HEIGHT: f32 = 50.0;
    pub const WIDTH: f32 = 99.0;
    pub const COLUMNS: [f32; 4] = [9.0, 129.0, 249.0, 369.0];
    pub const RIGHT: f32 = COLUMNS[3] + WIDTH;
    pub const MIX_X: f32 = COLUMNS[2] + WIDTH * 0.5;
    pub const MIX_RADIUS: f32 = 9.0;
    pub const ARROW: f32 = 5.0;
    pub const INSET: f32 = 8.0;
    pub const TITLE_Y: f32 = 12.0;
    pub const WAVE_Y: f32 = 33.0;
    pub const AMPLITUDE: f32 = 10.0;
    pub const DASH: [f32; 2] = [3.0, 3.0];
    pub const TINT: f32 = 0.09;
}
