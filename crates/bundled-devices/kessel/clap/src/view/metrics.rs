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
