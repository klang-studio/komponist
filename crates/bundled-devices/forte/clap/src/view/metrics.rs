//! Geometry of Forte's drawings, in the 476 × 200 drawing space of the approved cards (Forte
//! mechanism, Upright and amplifier proposals, internal notes).

/// The view box of both canvases.
pub const SIZE: [u16; 2] = [476, 200];
/// The background grid of the mechanism.
pub const GRID: f32 = 24.0;
/// Height of a button and of a part label.
pub const LABEL: f32 = 20.0;
/// The response curve shown while a velocity or decay slider moves: `[x, y, w, h]`.
pub const RESPONSE: [f32; 4] = [186.0, 5.0, 90.0, 35.0];
/// Radius of the hammer's pivot in the electric mechanism.
pub const HANDLE: f32 = 5.0;
/// The strike button's play mark and the response curve's inset.
pub const THUMB: f32 = 4.0;
/// Opacity of the background grid over the well.
pub const GRID_OPACITY: f32 = 0.45;

/// The tine pickup's coil.
pub mod tine_coil {
    pub const CORE_HEIGHT: f32 = 21.0;
    pub const CORE_WIDTH: f32 = 33.0;
    pub const CORE_RADIUS: f32 = 1.5;
    pub const TURNS: usize = 7;
    pub const SPAN: f32 = 25.0;
    pub const LEAN: f32 = 3.5;
    pub const HALF_HEIGHT: f32 = 14.3;
    pub const BEND: f32 = 2.4;
    pub const WIRE_WIDTH: f32 = 1.22;
    /// Opacity of the turns' return behind the core.
    pub const REAR_OPACITY: f32 = 0.43;
}

/// The Upright side section, drawn in its 476 × 164 space below the buttons (corrected side
/// view in the Forte Upright hammer review, internal notes).
pub mod upright {
    /// Offset of the drawing below the model and strike buttons.
    pub const TOP: f32 = 34.0;
    pub const HAMMER_PIVOT: [f32; 2] = [248.0, 101.0];
    /// Fill opacity of the hammer head at hardness 0 and 1 (owner, 2026-12-15).
    pub const HEAD_OPACITY: [f32; 2] = [0.3, 1.0];
    /// Felt line around the crown: radius, and its half angle in radians at felt 0 and 1 (owner,
    /// 2026-12-15).
    pub const FELT_RADIUS: f32 = 10.9;
    pub const FELT_ARC: [f32; 2] = [0.2, 1.35];
    /// Part labels: hammer, strings, damper and soundboard.
    pub const LABEL_WIDTH: [f32; 4] = [62.0, 56.0, 64.0, 104.0];
    /// The wippen lifts the jack by up to `101 · sin 3°` over its 69-unit arm: its angle at a
    /// fully pressed key, in degrees.
    pub const WIPPEN: f32 = -4.381;
    /// The key's angle at a fully pressed key, in degrees.
    pub const KEY: f32 = -3.0;
    /// How far the jack turns at let-off and the damper moves off the string, at most.
    pub const LETOFF: f32 = 8.0;
    pub const DAMPER_OFF: f32 = 10.0;
    /// How far the middle of a string swings at most.
    pub const STRING_SWING: f32 = 4.5;
}

/// The stereo combo.
pub mod combo {
    /// Cabinet, grille and centre display.
    pub const CASE: [f32; 4] = [40.0, 43.0, 396.0, 136.0];
    pub const GRILLE: [f32; 4] = [51.0, 54.0, 374.0, 114.0];
    pub const DISPLAY: [f32; 4] = [188.0, 64.0, 100.0, 94.0];
    /// Position and outer radius of the two drivers.
    pub const SPEAKERS: [f32; 2] = [124.0, 352.0];
    pub const RADIUS: f32 = 51.0;
    /// The grille's perforation: rows, columns, their pitch and the first hole's centre.
    pub const HOLES: [usize; 2] = [22, 74];
    pub const PITCH: f32 = 5.0;
    pub const FIRST_HOLE: [f32; 2] = [55.0, 58.0];
    /// Segments of a speaker's level arc.
    pub const ARC_SEGMENTS: usize = 16;
}
