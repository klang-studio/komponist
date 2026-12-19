//! View-box geometry from Quartett.html, approved Spiel + Korpus drawing.
//! All four instruments fill the same well. Bout widths are relative to the
//! maximum half-width of the plate, in bass-to-treble drawing order.
pub const SIZE: [u16; 2] = [476, 200];
pub const BOUTS: [[f32; 3]; 4] = [
    [0.74, 0.51, 1.],
    [0.77, 0.53, 1.],
    [0.81, 0.52, 1.],
    [0.84, 0.49, 1.],
];
pub const MODEL_X: f32 = 231.;
pub const MODEL_WIDTHS: [f32; 4] = [53., 58., 43., 85.];
pub const NUT: f32 = 99.;
pub const BRIDGE: f32 = 346.;
pub const LENGTH: f32 = BRIDGE - NUT;
pub const AXIS: f32 = 117.;
pub const LEFT: f32 = 176.;
pub const RIGHT: f32 = 466.;
pub const FLOOR: f32 = 166.;
pub const SCALE: [u16; 4] = [328, 380, 690, 1050];
