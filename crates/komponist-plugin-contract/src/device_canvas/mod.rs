//! Bounded display lists a device draws for the canvases of its native layout (#585).
//!
//! A device builds a list on its main thread, and only when its revision changes, from its own
//! state. The host draws the list in the canvas's coordinates (the layout's `view_box`) with
//! design token colours, animates groups with live values from a signal tap, shows groups by the
//! panel's state ([`Condition`]) and turns [`Shape::Target`]s into parameter gestures and
//! selections. Nothing in a list is a colour, a font or a language: colours are token roles
//! ([`Paint`]), texts are keys of the canvas's labels or formatted numbers ([`Text`]).

use std::collections::BTreeSet;
use std::ffi::CStr;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::params::ParamInfo;

/// Plugin extension ID. The table holds `revision(plugin) -> u64` and
/// `draw(plugin, buffer, capacity) -> written`, both called on the main thread. The host calls
/// `draw` only after `revision` returned a value it has not drawn yet.
pub const EXTENSION_ID: &CStr = c"org.klang-studio.komponist.device-display";
/// Raised from 64 KiB after measuring Forte's ported drawings (decision D5 of the device-canvas
/// proposal, internal notes): its Tine page needs about 96 KB.
pub const MAX_BYTES: usize = 262_144;
/// How often the host asks a visible canvas's device for its revision while nothing else
/// repaints the panel.
pub const REFRESH: Duration = Duration::from_millis(80);
pub(crate) const MAX_CANVASES: usize = 16;
/// Breakpoints of a [`Live::since`] envelope.
pub const MAX_ENVELOPE: usize = 16;

pub type Point = [f32; 2];

mod geometry;
mod interaction;
mod live;
mod paint;
#[cfg(test)]
mod tests;
mod validation;

pub use geometry::*;
pub use interaction::*;
pub use live::*;
pub use paint::*;
pub(crate) use validation::canvas_key;
use validation::*;

fn is_zero(value: &f32) -> bool {
    *value == 0.0
}

fn one() -> Value {
    Value::Fixed(1.0)
}

fn is_one(value: &Value) -> bool {
    *value == Value::Fixed(1.0)
}

/// A display shape in the canvas's coordinates.
// A group's transform makes it the largest variant. Lists are built on the main thread when a
// parameter changes and drawn from a reference, so boxing it would only cost the authors.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Shape {
    /// A polyline, closed into a polygon (any simple polygon, convex or not) when `closed`.
    Path {
        points: Vec<Point>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        closed: bool,
        #[serde(flatten)]
        style: Style,
    },
    Rectangle {
        min: Point,
        max: Point,
        /// Corner radius in canvas units.
        #[serde(default, skip_serializing_if = "is_zero")]
        radius: f32,
        #[serde(flatten)]
        style: Style,
    },
    /// An ellipse; a circle when both radii are equal.
    Ellipse {
        center: Point,
        radius: [f32; 2],
        #[serde(flatten)]
        style: Style,
    },
    Text {
        at: Point,
        text: Text,
        #[serde(default)]
        alignment: Alignment,
        #[serde(default)]
        style: TextStyle,
        paint: Paint,
    },
    /// Shapes moved, faded and shown together, optionally clipped to a rectangle of the
    /// group's parent coordinates (`[min, max]`).
    Group {
        #[serde(default, skip_serializing_if = "Transform::is_identity")]
        transform: Transform,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        clip: Option<[Point; 2]>,
        #[serde(default = "one", skip_serializing_if = "is_one")]
        opacity: Value,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        when: Option<Condition>,
        children: Vec<Shape>,
    },
    /// An area the user can point at, click or drag. Invisible itself: groups with
    /// [`Condition::Hovered`] or [`Condition::Dragged`] draw its feedback. Its accessible name
    /// is the canvas's label `label`. Unique per canvas.
    Target {
        id: String,
        /// A closed polygon.
        points: Vec<Point>,
        label: String,
        action: Action,
    },
}

impl Shape {
    /// `rotated`: a group around this shape rotates. A clip inside one is invalid: the host
    /// clips to axis-aligned rectangles, and a rotated one would clip to its bounding box.
    fn valid(
        &self,
        depth: usize,
        rotated: bool,
        count: &mut usize,
        targets: &mut BTreeSet<String>,
    ) -> bool {
        *count += 1;
        if *count > MAX_SHAPES || depth >= MAX_DEPTH {
            return false;
        }
        let path = |points: &[Point], closed: bool| {
            (if closed { 3 } else { 2 }..=MAX_POINTS).contains(&points.len())
                && points.iter().copied().all(point)
        };
        match self {
            Self::Path {
                points,
                closed,
                style,
            } => path(points, *closed) && style.valid() && (*closed || style.fill.is_none()),
            Self::Rectangle {
                min,
                max,
                radius,
                style,
            } => {
                point(*min)
                    && point(*max)
                    && min[0] <= max[0]
                    && min[1] <= max[1]
                    && coordinate(*radius)
                    && *radius >= 0.0
                    && style.valid()
            }
            Self::Ellipse {
                center,
                radius,
                style,
            } => {
                point(*center)
                    && radius.iter().all(|r| coordinate(*r) && *r >= 0.0)
                    && style.valid()
            }
            Self::Text {
                at, text, paint, ..
            } => point(*at) && text.valid() && paint.valid(),
            Self::Group {
                transform,
                clip,
                opacity,
                when,
                children,
            } => {
                clip.is_none_or(|[min, max]| {
                    !rotated && point(min) && point(max) && min[0] <= max[0] && min[1] <= max[1]
                }) && transform.valid()
                    && opacity.valid(unit)
                    && when.as_ref().is_none_or(|when| when.valid(0))
                    && children.iter().all(|child| {
                        let rotated = rotated || transform.rotate.is_some();
                        child.valid(depth + 1, rotated, count, targets)
                    })
            }
            Self::Target {
                id,
                points,
                label,
                action,
            } => {
                (!matches!(action, Action::PartMenu) || depth == 0)
                    && canvas_key(id)
                    && targets.insert(id.clone())
                    && path(points, true)
                    && canvas_key(label)
                    && action.valid()
            }
        }
    }

    fn collect_toggle_parameter_ids(&self, ids: &mut BTreeSet<u32>) {
        match self {
            Self::Group { children, .. } => {
                for child in children {
                    child.collect_toggle_parameter_ids(ids);
                }
            }
            Self::Target {
                action: Action::Toggle { param_id },
                ..
            } => {
                ids.insert(*param_id);
            }
            _ => {}
        }
    }

    fn visit_actions(&self, visit: &mut impl FnMut(&Action)) {
        match self {
            Self::Group { children, .. } => {
                for child in children {
                    child.visit_actions(visit);
                }
            }
            Self::Target { action, .. } => visit(action),
            _ => {}
        }
    }

    /// This shape and every shape inside it, depth first.
    pub fn walk(&self) -> Box<dyn Iterator<Item = &Shape> + '_> {
        match self {
            Self::Group { children, .. } => Box::new(
                std::iter::once(self).chain(children.iter().flat_map(|child| child.walk())),
            ),
            _ => Box::new(std::iter::once(self)),
        }
    }
}

/// A device's answer to the host's display poll.
#[derive(Clone, Debug, PartialEq)]
pub enum DisplayPoll {
    /// The device still shows the revision the host drew last.
    Unchanged,
    /// A new revision and its list.
    Updated { revision: u64, list: DisplayList },
    /// The device has no list available yet; the host keeps what it drew and tries again.
    Unavailable,
    /// This revision uses an invalid or incompatible display list. Wait for a new revision.
    Rejected { revision: u64 },
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct Frame {
    pub key: String,
    pub shapes: Vec<Shape>,
}

impl Frame {
    /// Every shape of the frame, depth first.
    pub fn walk(&self) -> impl Iterator<Item = &Shape> {
        self.shapes.iter().flat_map(Shape::walk)
    }
}

/// The widest routing the host FM diagram can represent.
pub const MAX_FM_OPERATORS: usize = 8;

/// A plugin's current FM routing for one named host-rendered diagram.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Deserialize, Serialize)]
pub struct FmFrame {
    pub key: String,
    /// A numbered algorithm, or `None` for free routing.
    pub algorithm: Option<u8>,
    /// One mask per operator. Bit `n` marks an edge to operator index `n`.
    pub modulates: Vec<u8>,
    /// Bit mask of the operators sent to the output, independent of modulation edges.
    pub outputs: u8,
    /// The operator with the feedback loop, if any, as a zero-based index.
    pub feedback: Option<u8>,
}

impl FmFrame {
    /// An operator contributes to the audible output.
    pub fn is_carrier(&self, index: usize) -> bool {
        index < self.modulates.len().min(MAX_FM_OPERATORS) && self.outputs & (1 << index) != 0
    }

    fn valid(&self) -> bool {
        let count = self.modulates.len();
        if !(1..=MAX_FM_OPERATORS).contains(&count) {
            return false;
        }
        let outside = !(u8::MAX >> (MAX_FM_OPERATORS - count));
        self.algorithm != Some(0)
            && self.feedback.is_none_or(|index| usize::from(index) < count)
            && self.outputs & outside == 0
            && self
                .modulates
                .iter()
                .enumerate()
                .all(|(index, &mask)| mask & (outside | (1 << index)) == 0)
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct DisplayList {
    pub frames: Vec<Frame>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fm_topologies: Vec<FmFrame>,
}

impl DisplayList {
    /// Validate limits after decoding plugin or bridge output.
    pub fn decode(bytes: &[u8]) -> Option<Self> {
        if bytes.is_empty() || bytes.len() > MAX_BYTES {
            return None;
        }
        let list: Self = serde_json::from_slice(bytes).ok()?;
        list.valid().then_some(list)
    }

    /// The Boolean parameters edited by targets, including those without a native layout cell.
    pub fn toggle_parameter_ids(&self) -> BTreeSet<u32> {
        let mut ids = BTreeSet::new();
        for shape in self.frames.iter().flat_map(|frame| &frame.shapes) {
            shape.collect_toggle_parameter_ids(&mut ids);
        }
        ids
    }

    /// Every toggle must edit an existing, writable Boolean parameter. The host reads the
    /// parameter inventory only when a display list contains a toggle.
    pub fn valid_toggle_parameters(&self, inventory: impl FnOnce() -> Vec<ParamInfo>) -> bool {
        let ids = self.toggle_parameter_ids();
        if ids.is_empty() {
            return true;
        }
        let params = inventory();
        ids.into_iter().all(|id| {
            params
                .iter()
                .any(|param| param.id == id && param.is_writable_toggle())
        })
    }

    /// Visit each interactive action without allocating during traversal.
    pub fn visit_actions(&self, mut visit: impl FnMut(&Action)) {
        for frame in &self.frames {
            for shape in &frame.shapes {
                shape.visit_actions(&mut visit);
            }
        }
    }

    /// Serialize a valid list using the public wire format.
    pub fn encode(&self) -> Option<Vec<u8>> {
        if !self.valid() {
            return None;
        }
        let bytes = serde_json::to_vec(self).ok()?;
        (bytes.len() <= MAX_BYTES).then_some(bytes)
    }

    fn valid(&self) -> bool {
        let mut keys = BTreeSet::new();
        let mut count = 0;
        self.frames.len().saturating_add(self.fm_topologies.len()) <= MAX_CANVASES
            && self.frames.iter().all(|frame| {
                let mut targets = BTreeSet::new();
                canvas_key(&frame.key)
                    && keys.insert(&frame.key)
                    && frame
                        .shapes
                        .iter()
                        .all(|shape| shape.valid(0, false, &mut count, &mut targets))
            })
            && self
                .fm_topologies
                .iter()
                .all(|frame| canvas_key(&frame.key) && keys.insert(&frame.key) && frame.valid())
    }
}
