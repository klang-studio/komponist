//! The coordinates the parts of the electric action share, derived from the parameters.

use super::super::Values;

/// Where the parts of the Tine or Reed action sit, in the canvas's 476 × 200 space. Every part
/// draws from these, so a parameter moves all parts that touch it together.
pub(super) struct Geometry {
    /// The Reed model; otherwise the Tine.
    pub(super) reed: bool,
    /// The hammer tip's hardness, 0 … 1.
    pub(super) hardness: f32,
    /// The hammer tip's height at rest.
    pub(super) rest: f32,
    /// The hammer tip's height where it strikes the tine or reed.
    pub(super) strike: f32,
    /// How far the hammer head rises from rest to the strike (negative: upwards).
    pub(super) throw: f32,
    /// The bottom of the hammer head at rest.
    pub(super) heel: f32,
    /// Where the tine or reed leaves its mount; it swings about this x.
    pub(super) root: f32,
    /// The top of the damper felt at rest, touching the underside of the tine or reed.
    pub(super) damper: f32,
    /// How far the damper drops when it opens.
    pub(super) drop: f32,
    /// The lower end of the damper's stem.
    pub(super) stem_end: f32,
    /// Half the width of the damper felt, and its left and right edges.
    pub(super) damper_half_width: f32,
    pub(super) damper_left: f32,
    pub(super) damper_right: f32,
    /// The height of the damper felt.
    pub(super) felt: f32,
    /// The pickup's anchor: the tip of the Tine's magnet, or the gap between the Reed's plates.
    pub(super) x: f32,
    pub(super) y: f32,
    /// The pickup's distance from the tine or reed; the Reed's plates sit 4 beyond it.
    pub(super) space: f32,
    /// The centre line of the Reed's lower plate.
    pub(super) lower_plate: f32,
    /// The Tine's magnet assembly as `[x, y, w, h]`: its handle and its target.
    pub(super) magnet: [f32; 4],
}

impl Geometry {
    pub(super) fn from_values(values: &Values<'_>) -> Self {
        let reed = values.model() == 1;
        let v = |id| values.get(id);
        let hardness = v("hardness");
        let rest = 128.0 - 8.0 * hardness;
        let strike = if reed { 102.0 } else { 101.0 };
        let damping = v("damper");
        // At rest the felt touches the underside of the tine (2.5 wide) or reed (5 wide).
        let damper = 99.0 + 0.5 * if reed { 5.0 } else { 2.5 };
        let damper_half_width = 14.0 + 12.0 * damping;
        let gap = v("distance");
        let location = v("position");
        let (x, y) = if reed {
            (365.0 + 28.0 * location, 99.0)
        } else {
            (356.0 + 44.0 * gap, 87.0 + 24.0 * location)
        };
        let space = 14.0 + 18.0 * gap;
        Self {
            reed,
            hardness,
            rest,
            strike,
            throw: strike - rest,
            heel: rest + 31.0,
            root: if reed { 72.0 } else { 99.0 },
            damper,
            drop: 14.0 + 6.0 * damping,
            // Keep the release cue on the stem, clear of the lower Reed plate.
            stem_end: damper + 17.0 + 10.0 * v("release"),
            damper_half_width,
            damper_left: 224.0 - damper_half_width,
            damper_right: 224.0 + damper_half_width,
            felt: 2.0 + 5.0 * damping,
            x,
            y,
            space,
            lower_plate: y + space + 4.0,
            magnet: [x, y - 17.0, 54.0, 34.0],
        }
    }
}
