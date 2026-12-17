//! How a group moves its children: scale, rotation and translation.

use serde::{Deserialize, Serialize};

use super::*;

/// Moves a group: first a scale around its pivot, then a rotation around `pivot`, then a
/// translation, all in the group's parent coordinates.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
pub struct Transform {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale: Option<Scale>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rotate: Option<Rotate>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub translate: Option<[Value; 2]>,
}

/// Stretches a group along each axis around `pivot` (a line that grows from a fixed end);
/// stroke widths keep their size.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct Scale {
    pub pivot: Point,
    pub x: Value,
    pub y: Value,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct Rotate {
    pub pivot: Point,
    /// Clockwise on screen.
    pub degrees: Value,
}

impl Transform {
    pub(super) fn valid(&self) -> bool {
        let factor = |f: f32| f.is_finite() && f.abs() <= 1000.0;
        self.scale.as_ref().is_none_or(|scale| {
            point(scale.pivot) && scale.x.valid(factor) && scale.y.valid(factor)
        }) && self.rotate.as_ref().is_none_or(|rotate| {
            point(rotate.pivot) && rotate.degrees.valid(|d| d.is_finite() && d.abs() <= 3600.0)
        }) && self
            .translate
            .iter()
            .flatten()
            .all(|value| value.valid(coordinate))
    }

    pub fn is_identity(&self) -> bool {
        self.scale.is_none() && self.rotate.is_none() && self.translate.is_none()
    }
}
