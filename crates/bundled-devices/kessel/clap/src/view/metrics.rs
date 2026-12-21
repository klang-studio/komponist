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
pub(super) const CURVE_STEPS: usize = 32;

// Split the six tom columns between the three short names and the longer circuit labels.
pub(super) const TOM_COLUMNS: u8 = 2;
// The lower row keeps the handle in the column opposite the extra circuit block.
pub(super) const CIRCUIT_HANDLE: [f32; 2] = [269.0, 148.0];
pub(super) const CLAP_HANDLE: [f32; 2] = [132.0, 148.0];
// Align the spread caption with the envelope title in the same row.
pub(super) const CLAP_CAPTION: [f32; 2] = [CLAP_HANDLE[0] + POINT_TRAVEL * 0.5, 132.0];
