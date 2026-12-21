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

// Anatomie cross-sections leave the top row for articulation and model switches.
pub(super) mod shell {
    pub const KICK: [f32; 4] = [160.0, 61.0, 201.0, 99.0];
    pub const SNARE: [f32; 4] = [100.0, 91.0, 262.0, 48.0];
    pub const TOM: [f32; 4] = [128.0, 80.0, 219.0, 79.0];
    pub const KICK_LABELS: [[f32; 2]; 3] = [[66.0, 55.0], [160.0, 45.0], [286.0, 45.0]];
    pub const DRUM_LABELS: [[f32; 2]; 3] = [[396.0, 48.0], [140.0, 48.0], [407.0, 119.0]];
    pub const LABEL_SIZE: [f32; 2] = [76.0, 20.0];
    // Allow room for the English “Batter head” label inside the selection border.
    pub const HEAD_WIDTH: f32 = 94.0;
    pub const LUG: [f32; 2] = [7.0, 12.0];
    pub const PIVOT: [f32; 2] = [119.0, 160.0];
    pub const BEATER_RADIUS: f32 = 9.0;
    pub const BEATER_GAP: f32 = 26.0;
    pub const STICK_END: [f32; 2] = [344.0, 44.0];
    pub const MIC_RANGE: [f32; 2] = [384.0, 438.0];
    pub const HIT_RADIUS: f32 = 11.0;
    pub const STICK_WIDTH: f32 = 3.0;
    pub const RIM_WIDTH: f32 = 2.0;
    pub const OUTLINE: f32 = 1.0;
}

// Anatomie cymbal sections: keep the profile, stick and stand clear of both overlays.
pub(super) mod metal {
    pub const CENTER: f32 = 226.0;
    pub const SHOULDER: f32 = 105.0;
    // Radius, height at the rim relative to the shoulder, bell radius and rise.
    pub const RIDE: [f32; 4] = [190.0, 15.0, 36.0, 23.0];
    pub const CRASH: [f32; 4] = [171.0, 23.0, 17.0, 11.0];
    pub const HATS: [f32; 4] = [122.0, 9.0, 18.0, 7.0];
    pub const LIFT: f32 = 19.0;
    pub const GAP: f32 = 5.0;
    pub const STAND_BASE: f32 = 183.0;
    pub const GRIP: [f32; 2] = [448.0, 65.0];
    pub const STICK: [f32; 2] = [383.0, 48.0];
    pub const PLATE: [f32; 2] = [121.0, 149.0];
    pub const OPENING: [f32; 2] = [409.0, 112.0];
    pub const BELL: [f32; 2] = [226.0, 52.0];
    pub const BRIGHTNESS: [f32; 2] = [136.0, 61.0];
    pub const BRIGHTNESS_WIDTH: f32 = 96.0;
    pub const PIN: f32 = 3.0;
    pub const BOW_STEPS: usize = 20;
    pub const BELL_STEPS: usize = 16;
    pub const GUIDE: [f32; 2] = [2.0, 3.0];
}
