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
/// Every shape of a list counts, groups and targets included.
/// Raised from 512 with [`MAX_BYTES`]: Forte's Tine page draws about 540.
const MAX_SHAPES: usize = 4096;
const MAX_POINTS: usize = 1024;
/// Nesting of groups and of conditions.
const MAX_DEPTH: usize = 8;
/// Breakpoints of a [`Live::since`] envelope.
pub const MAX_ENVELOPE: usize = 16;
/// Coordinates beyond this are rejected, whatever the canvas's view box.
const MAX_COORDINATE: f32 = 100_000.0;
/// The widest stroke, in points.
const MAX_WIDTH: f32 = 16.0;
const MAX_TEXT: usize = 32;

pub type Point = [f32; 2];

/// A key of a canvas, a label, a live channel or a target: lowercase ASCII, digits, `-` and `_`.
pub(crate) fn canvas_key(key: &str) -> bool {
    (1..=32).contains(&key.len())
        && key.as_bytes()[0].is_ascii_lowercase()
        && key.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'-' | b'_')
        })
}

fn coordinate(value: f32) -> bool {
    value.is_finite() && value.abs() <= MAX_COORDINATE
}

fn point(p: Point) -> bool {
    p.into_iter().all(coordinate)
}

fn unit(value: f32) -> bool {
    (0.0..=1.0).contains(&value)
}

/// A number the host may animate: fixed, or taken from a live channel of the canvas.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(untagged)]
pub enum Value {
    Fixed(f32),
    Live(Live),
}

impl Value {
    fn valid(&self, check: impl Fn(f32) -> bool) -> bool {
        match self {
            Self::Fixed(value) => check(*value),
            Self::Live(live) => live.valid(),
        }
    }
}

impl From<f32> for Value {
    fn from(value: f32) -> Self {
        Self::Fixed(value)
    }
}

/// A live channel's value, evaluated by the host on every frame without asking the device.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct Live {
    /// The channel, by its name in the canvas's `live` source of the layout.
    pub live: String,
    /// Treat the channel as a counter that the device advances on an event (a hammer stroke):
    /// the value is this envelope over the milliseconds since the counter last changed, as
    /// `[ms, value]` breakpoints with rising times, linear between them and held after the
    /// last. Before the first change the envelope's last value holds.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub since: Vec<[f32; 2]>,
    /// Map the value (or the envelope's value) linearly from 0…1 onto this range; without it the
    /// value is used as it is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub map: Option<[f32; 2]>,
}

impl Live {
    fn valid(&self) -> bool {
        canvas_key(&self.live)
            && self.since.len() <= MAX_ENVELOPE
            && self
                .since
                .iter()
                .all(|&[ms, value]| (0.0..=60_000.0).contains(&ms) && coordinate(value))
            && self.since.windows(2).all(|pair| pair[0][0] < pair[1][0])
            && self.map.is_none_or(point)
    }

    /// The value for the channel's `input`, whose counter changed `elapsed` ms ago (`None`: not
    /// since the host started reading it).
    pub fn evaluate(&self, input: f32, elapsed: Option<f32>) -> f32 {
        let value = if self.since.is_empty() {
            input
        } else {
            envelope(&self.since, elapsed.unwrap_or(f32::INFINITY))
        };
        match self.map {
            Some([from, to]) => from + (to - from) * value,
            None => value,
        }
    }

    /// The envelope still moves `elapsed` ms after its counter changed.
    pub fn moving(&self, elapsed: Option<f32>) -> bool {
        elapsed.is_some_and(|ms| self.since.last().is_some_and(|&[end, _]| ms < end))
    }
}

fn envelope(points: &[[f32; 2]], at: f32) -> f32 {
    let Some(next) = points.iter().position(|&[ms, _]| ms > at) else {
        return points.last().map_or(0.0, |&[_, value]| value);
    };
    if next == 0 {
        return points[0][1];
    }
    let ([t0, v0], [t1, v1]) = (points[next - 1], points[next]);
    v0 + (v1 - v0) * (at - t0) / (t1 - t0)
}

/// The role of the device's track colour in a [`Paint`].
pub const INK: &str = "ink";

/// A colour: a host colour token or the device's track colour, optionally mixed towards the
/// track colour (or another role) and faded.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct Paint {
    /// A colour token without `color.` („surface.3“, „text.2“, „canvas.white-key“), or
    /// [`INK`] for the track colour.
    pub role: String,
    /// How far towards `toward`, 0…1.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub mix: f32,
    /// The role `mix` moves towards: the track colour unless named (wood: a surface towards
    /// `meter.loud`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub toward: Option<String>,
    /// 0…1.
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub opacity: Value,
}

fn is_zero(value: &f32) -> bool {
    *value == 0.0
}

fn one() -> Value {
    Value::Fixed(1.0)
}

fn is_one(value: &Value) -> bool {
    *value == Value::Fixed(1.0)
}

impl Paint {
    /// The colour role `role`, fully opaque and unmixed.
    pub fn role(role: impl Into<String>) -> Self {
        Self {
            role: role.into(),
            mix: 0.0,
            toward: None,
            opacity: one(),
        }
    }

    /// The same colour mixed `mix` towards the track colour.
    pub fn mix(mut self, mix: f32) -> Self {
        self.mix = mix;
        self
    }

    /// The same colour mixed `mix` towards the role `toward`.
    pub fn blend(mut self, toward: impl Into<String>, mix: f32) -> Self {
        self.toward = Some(toward.into());
        self.mix = mix;
        self
    }

    /// The same colour faded to `opacity`.
    pub fn opacity(mut self, opacity: impl Into<Value>) -> Self {
        self.opacity = opacity.into();
        self
    }

    fn valid(&self) -> bool {
        let role = |role: &str| role == INK || komponist_tokens::color::by_name(role).is_some();
        role(&self.role)
            && self.toward.as_deref().is_none_or(role)
            && unit(self.mix)
            && self.opacity.valid(unit)
    }
}

/// Fill and outline of a closed shape, or the stroke of an open one.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
pub struct Style {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill: Option<Paint>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stroke: Option<Paint>,
    /// The stroke's width in points, independent of the canvas's scale; 0 for one physical
    /// pixel.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub width: f32,
    /// Dash and gap lengths in canvas units: the stroke is dashed along the outline.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dash: Option<[f32; 2]>,
}

impl Style {
    /// Filled with `paint`, without an outline.
    pub fn fill(paint: Paint) -> Self {
        Self {
            fill: Some(paint),
            ..Self::default()
        }
    }

    /// Outlined with `paint`, `width` points wide (0: one physical pixel).
    pub fn stroke(paint: Paint, width: f32) -> Self {
        Self {
            stroke: Some(paint),
            width,
            ..Self::default()
        }
    }

    fn valid(&self) -> bool {
        (self.fill.is_some() || self.stroke.is_some())
            && self.fill.as_ref().is_none_or(Paint::valid)
            && self.stroke.as_ref().is_none_or(Paint::valid)
            && (0.0..=MAX_WIDTH).contains(&self.width)
            && self.dash.is_none_or(|dash| {
                self.stroke.is_some() && dash.into_iter().all(|d| coordinate(d) && d > 0.0)
            })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Alignment {
    Left,
    #[default]
    Center,
    Right,
}

/// The host type styles a canvas text may use.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TextStyle {
    #[default]
    Label,
    Ui,
    Small,
    ValueXs,
    ValueXxs,
    GraphTitle,
}

/// What a text shows.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Text {
    /// A key of the canvas's labels, shown in the panel's language.
    Label(String),
    /// A number with its unit as the device formats it („1.2 s“, „−6 dB“): no words, which
    /// belong in the labels.
    Value(String),
}

impl Text {
    fn valid(&self) -> bool {
        match self {
            Self::Label(key) => canvas_key(key),
            Self::Value(text) => {
                text.chars().count() <= MAX_TEXT
                    && !text.chars().any(char::is_control)
                    && text.chars().filter(|c| c.is_alphabetic()).count() <= 3
            }
        }
    }
}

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
    fn valid(&self) -> bool {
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

/// The panel state under which a group shows, evaluated by the host on every frame.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Condition {
    /// A selector of the page has this option (zero-based).
    Selected {
        selector: String,
        option: u8,
    },
    /// The pointer is over this target, or it has the keyboard focus.
    Hovered {
        target: String,
    },
    /// This target is being dragged.
    Dragged {
        target: String,
    },
    /// A gesture on this parameter is in progress on the device's card (a control held or
    /// dragged, a target dragged).
    Editing {
        param_id: u32,
    },
    Not(Box<Condition>),
    All(Vec<Condition>),
    Any(Vec<Condition>),
}

impl Condition {
    fn valid(&self, depth: usize) -> bool {
        depth < MAX_DEPTH
            && match self {
                Self::Selected { selector, .. } => canvas_key(selector),
                Self::Hovered { target } | Self::Dragged { target } => canvas_key(target),
                Self::Editing { .. } => true,
                Self::Not(inner) => inner.valid(depth + 1),
                Self::All(all) | Self::Any(all) => {
                    (1..=8).contains(&all.len()) && all.iter().all(|c| c.valid(depth + 1))
                }
            }
    }

    /// Whether the condition holds for the state `state` answers.
    pub fn holds(&self, state: &impl PanelState) -> bool {
        match self {
            Self::Selected { selector, option } => state.selected(selector) == Some(*option),
            Self::Hovered { target } => state.hovered(target),
            Self::Dragged { target } => state.dragged(target),
            Self::Editing { param_id } => state.editing(*param_id),
            Self::Not(inner) => !inner.holds(state),
            Self::All(all) => all.iter().all(|c| c.holds(state)),
            Self::Any(any) => any.iter().any(|c| c.holds(state)),
        }
    }
}

/// The host's answers for [`Condition::holds`].
pub trait PanelState {
    fn selected(&self, selector: &str) -> Option<u8>;
    fn hovered(&self, target: &str) -> bool;
    fn dragged(&self, target: &str) -> bool;
    fn editing(&self, param_id: u32) -> bool;
}

/// One axis of a drag on a target.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize, Serialize)]
pub struct Axis {
    pub param_id: u32,
    /// The change of the parameter's normalized value per canvas unit the pointer moves right
    /// (`x`) or down (`y`); negative to invert.
    pub per_unit: f32,
}

/// What a target does.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    /// A click picks this option of a selector of the page.
    Select { selector: String, option: u8 },
    /// A click sets a parameter to this CLAP plain value, one undo step; the target reads as
    /// selected while the parameter has it.
    Set { param_id: u32, value: f64 },
    /// A click plays this MIDI key on the device, as the browser's audition does.
    Audition { key: u8 },
    /// A drag edits one or two parameters as one gesture and one undo step; the arrow keys
    /// step them while the target has the keyboard focus.
    Drag {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        x: Option<Axis>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        y: Option<Axis>,
    },
}

impl Action {
    fn valid(&self) -> bool {
        let axis = |axis: &Option<Axis>| {
            axis.is_none_or(|axis| {
                axis.per_unit.is_finite() && axis.per_unit != 0.0 && axis.per_unit.abs() <= 1000.0
            })
        };
        match self {
            Self::Select { selector, .. } => canvas_key(selector),
            Self::Set { value, .. } => value.is_finite(),
            Self::Audition { key } => *key <= 127,
            Self::Drag { x, y } => (x.is_some() || y.is_some()) && axis(x) && axis(y),
        }
    }

    /// The parameters the action edits.
    pub fn parameter_ids(&self) -> impl Iterator<Item = u32> {
        let ids = match self {
            Self::Select { .. } | Self::Audition { .. } => [None, None],
            Self::Set { param_id, .. } => [Some(*param_id), None],
            Self::Drag { x, y } => [x.map(|axis| axis.param_id), y.map(|axis| axis.param_id)],
        };
        ids.into_iter().flatten()
    }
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
                canvas_key(id)
                    && targets.insert(id.clone())
                    && path(points, true)
                    && canvas_key(label)
                    && action.valid()
            }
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
    /// The device gave no valid list now (`draw` may fail for a while): the host keeps what it
    /// drew and asks again on its next poll.
    Unavailable,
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

#[cfg(test)]
mod tests {
    use super::*;

    fn rectangle() -> Shape {
        Shape::Rectangle {
            min: [10.0, 20.0],
            max: [40.0, 30.0],
            radius: 2.0,
            style: Style {
                fill: Some(Paint::role("surface.3").mix(0.5)),
                stroke: Some(Paint::role(INK)),
                width: 1.0,
                dash: None,
            },
        }
    }

    fn list(shapes: Vec<Shape>) -> DisplayList {
        DisplayList {
            frames: vec![Frame {
                key: "mechanism".to_owned(),
                shapes,
            }],
            fm_topologies: vec![],
        }
    }

    fn rejects(shape: Shape) {
        let list = list(vec![shape]);
        assert!(list.encode().is_none(), "{list:?}");
        let wire = serde_json::to_vec(&list).unwrap();
        assert!(DisplayList::decode(&wire).is_none(), "{list:?}");
    }

    fn group(when: Option<Condition>, children: Vec<Shape>) -> Shape {
        Shape::Group {
            transform: Transform::default(),
            clip: None,
            opacity: 1.0.into(),
            when,
            children,
        }
    }

    #[test]
    fn every_shape_round_trips() {
        let hammer = Shape::Group {
            transform: Transform {
                scale: Some(Scale {
                    pivot: [133.0, 171.0],
                    x: 1.0.into(),
                    y: Value::Live(Live {
                        live: "lift".to_owned(),
                        since: vec![],
                        map: Some([1.0, 0.6]),
                    }),
                }),
                rotate: Some(Rotate {
                    pivot: [248.0, 101.0],
                    degrees: Value::Live(Live {
                        live: "attack".to_owned(),
                        since: vec![[0.0, 0.0], [12.0, 1.0], [90.0, 0.0]],
                        map: Some([-23.0, 0.0]),
                    }),
                }),
                translate: Some([Value::Fixed(0.0), 2.0.into()]),
            },
            clip: Some([[0.0, 0.0], [476.0, 200.0]]),
            opacity: 0.75.into(),
            when: Some(Condition::Not(Box::new(Condition::All(vec![
                Condition::Selected {
                    selector: "part".to_owned(),
                    option: 1,
                },
                Condition::Any(vec![
                    Condition::Hovered {
                        target: "pickup".to_owned(),
                    },
                    Condition::Dragged {
                        target: "pickup".to_owned(),
                    },
                    Condition::Editing { param_id: 7 },
                ]),
            ])))),
            children: vec![
                rectangle(),
                Shape::Path {
                    points: vec![[0.0, 0.0], [10.0, 0.0], [5.0, 8.0]],
                    closed: true,
                    style: Style::fill(
                        Paint::role("canvas.white-key")
                            .blend("meter.loud", 0.3)
                            .opacity(Value::Live(Live {
                                live: "energy".to_owned(),
                                since: vec![],
                                map: None,
                            })),
                    ),
                },
                Shape::Ellipse {
                    center: [5.0, 5.0],
                    radius: [3.0, 2.0],
                    style: Style {
                        dash: Some([2.0, 2.0]),
                        ..Style::stroke(Paint::role("line.2"), 0.0)
                    },
                },
                Shape::Text {
                    at: [1.0, 1.0],
                    text: Text::Label("hammer".to_owned()),
                    alignment: Alignment::Left,
                    style: TextStyle::Ui,
                    paint: Paint::role("text.2"),
                },
                Shape::Text {
                    at: [1.0, 9.0],
                    text: Text::Value("−6.0 dB".to_owned()),
                    alignment: Alignment::Right,
                    style: TextStyle::ValueXs,
                    paint: Paint::role(INK),
                },
                Shape::Target {
                    id: "pickup".to_owned(),
                    points: vec![[300.0, 88.0], [404.0, 88.0], [404.0, 96.0]],
                    label: "pickup_handle".to_owned(),
                    action: Action::Drag {
                        x: Some(Axis {
                            param_id: 3,
                            per_unit: 0.0357,
                        }),
                        y: Some(Axis {
                            param_id: 4,
                            per_unit: -0.0556,
                        }),
                    },
                },
                Shape::Target {
                    id: "bar".to_owned(),
                    points: vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]],
                    label: "bar".to_owned(),
                    action: Action::Select {
                        selector: "part".to_owned(),
                        option: 1,
                    },
                },
                Shape::Target {
                    id: "reed".to_owned(),
                    points: vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]],
                    label: "reed".to_owned(),
                    action: Action::Set {
                        param_id: 0,
                        value: 1.0,
                    },
                },
                Shape::Target {
                    id: "strike".to_owned(),
                    points: vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]],
                    label: "strike".to_owned(),
                    action: Action::Audition { key: 60 },
                },
            ],
        };
        let list = list(vec![hammer]);
        assert_eq!(
            DisplayList::decode(&list.encode().unwrap()),
            Some(list.clone())
        );
        assert_eq!(list.frames[0].walk().count(), 10);
        let wire = String::from_utf8(list.encode().unwrap()).unwrap();
        assert!(
            wire.contains(r#""fill":{"role":"surface.3","mix":0.5}"#),
            "{wire}"
        );
    }

    #[test]
    fn short_forms_decode_with_their_defaults() {
        let wire = br#"{"frames":[{"key":"scope","shapes":[
            {"kind":"path","points":[[0,0],[1,1]],"stroke":{"role":"ink"}},
            {"kind":"text","at":[0.5,0.5],"text":{"label":"title"},"paint":{"role":"text.1"}}
        ]}]}"#;
        let list = DisplayList::decode(wire).unwrap();
        let Shape::Path { closed, style, .. } = &list.frames[0].shapes[0] else {
            panic!("{list:?}")
        };
        assert!(!closed);
        assert_eq!(style.width, 0.0);
        assert_eq!(style.stroke.as_ref().unwrap().opacity, Value::Fixed(1.0));
        let Shape::Text {
            alignment, style, ..
        } = &list.frames[0].shapes[1]
        else {
            panic!("{list:?}")
        };
        assert_eq!(*alignment, Alignment::Center);
        assert_eq!(*style, TextStyle::Label);
    }

    #[test]
    fn malformed_shapes_are_rejected() {
        let path = |points: Vec<Point>, closed, style| Shape::Path {
            points,
            closed,
            style,
        };
        let line = vec![[0.0, 0.0], [1.0, 1.0]];
        let stroke = |role: &str| Style::stroke(Paint::role(role), 0.0);
        rejects(path(vec![[0.0, f32::NAN], [1.0, 1.0]], false, stroke(INK)));
        rejects(path(vec![[0.0, 1e6], [1.0, 1.0]], false, stroke(INK)));
        rejects(path(vec![[0.0, 0.0]], false, stroke(INK)));
        rejects(path(line.clone(), true, stroke(INK)));
        rejects(path(line.clone(), false, Style::default()));
        let dashed = |dash| Style {
            dash: Some(dash),
            ..stroke(INK)
        };
        rejects(path(line.clone(), false, dashed([0.0, 2.0])));
        rejects(path(line.clone(), false, dashed([2.0, f32::INFINITY])));
        rejects(path(
            line.clone(),
            true,
            Style {
                dash: Some([2.0, 2.0]),
                ..Style::fill(Paint::role(INK))
            },
        ));
        rejects(path(line.clone(), false, stroke("purple")));
        rejects(path(line.clone(), false, stroke("color.text.1")));
        rejects(path(
            line.clone(),
            false,
            Style::stroke(Paint::role("text.1").blend("purple", 0.5), 0.0),
        ));
        let mut filled = stroke("text.1");
        filled.fill = Some(Paint::role(INK));
        rejects(path(line.clone(), false, filled));
        rejects(path(
            line.clone(),
            false,
            Style::stroke(Paint::role(INK), 17.0),
        ));
        let paint = |paint: Paint| Style::stroke(paint, 0.0);
        rejects(path(
            line.clone(),
            false,
            paint(Paint::role("text.1").mix(1.5)),
        ));
        rejects(path(
            line.clone(),
            false,
            paint(Paint::role("text.1").opacity(-0.25)),
        ));
        let backwards = Live {
            live: "attack".to_owned(),
            since: vec![[10.0, 0.0], [5.0, 1.0]],
            map: None,
        };
        rejects(path(
            line.clone(),
            false,
            paint(Paint::role("text.1").opacity(Value::Live(backwards))),
        ));
        rejects(Shape::Rectangle {
            min: [2.0, 0.0],
            max: [1.0, 1.0],
            radius: 0.0,
            style: stroke(INK),
        });
        for text in [
            Text::Value("Hammer".to_owned()),
            Text::Label("Hammer".to_owned()),
        ] {
            rejects(Shape::Text {
                at: [0.0, 0.0],
                text,
                alignment: Alignment::Left,
                style: TextStyle::Label,
                paint: Paint::role(INK),
            });
        }
        let target = |id: &str, action| Shape::Target {
            id: id.to_owned(),
            points: vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]],
            label: "handle".to_owned(),
            action,
        };
        rejects(target("pickup", Action::Drag { x: None, y: None }));
        rejects(target(
            "pickup",
            Action::Drag {
                x: Some(Axis {
                    param_id: 1,
                    per_unit: 0.0,
                }),
                y: None,
            },
        ));
        rejects(target("strike", Action::Audition { key: 128 }));
        rejects(target(
            "model",
            Action::Set {
                param_id: 0,
                value: f64::NAN,
            },
        ));
        let mut clipped = group(None, vec![rectangle()]);
        if let Shape::Group { clip, .. } = &mut clipped {
            *clip = Some([[10.0, 0.0], [0.0, 10.0]]);
        }
        rejects(clipped);
        // A clip inside a rotating group would be its bounding box: rejected, at any depth. A
        // group's own rotation is fine, its clip is in the parent's coordinates.
        let clip_in = |rotate_outer: bool, rotate_own: bool| {
            let mut inner = group(None, vec![rectangle()]);
            if let Shape::Group {
                clip, transform, ..
            } = &mut inner
            {
                *clip = Some([[0.0, 0.0], [10.0, 10.0]]);
                transform.rotate = rotate_own.then_some(Rotate {
                    pivot: [0.0, 0.0],
                    degrees: Value::Fixed(30.0),
                });
            }
            let mut outer = group(None, vec![group(None, vec![inner])]);
            if let Shape::Group { transform, .. } = &mut outer {
                transform.rotate = rotate_outer.then_some(Rotate {
                    pivot: [0.0, 0.0],
                    degrees: Value::Fixed(30.0),
                });
            }
            outer
        };
        rejects(clip_in(true, false));
        assert!(list(vec![clip_in(false, true)]).encode().is_some());
        let mut stretched = group(None, vec![rectangle()]);
        if let Shape::Group { transform, .. } = &mut stretched {
            transform.scale = Some(Scale {
                pivot: [0.0, 0.0],
                x: f32::INFINITY.into(),
                y: 1.0.into(),
            });
        }
        rejects(stretched);
        let select = Action::Select {
            selector: "part".to_owned(),
            option: 0,
        };
        rejects(group(
            None,
            vec![target("pickup", select.clone()), target("pickup", select)],
        ));
        let mut deep = rectangle();
        for _ in 0..MAX_DEPTH {
            deep = group(None, vec![deep]);
        }
        rejects(deep);
        let mut condition = Condition::Editing { param_id: 1 };
        for _ in 0..MAX_DEPTH {
            condition = Condition::Not(Box::new(condition));
        }
        rejects(group(Some(condition), vec![rectangle()]));
        let short = path(line, false, stroke(INK));
        // The shape limit holds whatever the bytes; encoding adds the byte limit.
        assert!(list(vec![short.clone(); MAX_SHAPES]).valid());
        assert!(!list(vec![short; MAX_SHAPES + 1]).valid());
        let shapeless = br#"{"frames":[{"key":"scope"}]}"#;
        assert!(DisplayList::decode(shapeless).is_none());
        assert!(DisplayList::decode(&vec![b' '; MAX_BYTES + 1]).is_none());
        let mut twice = list(vec![rectangle()]);
        twice.frames.push(twice.frames[0].clone());
        assert!(twice.encode().is_none());
    }

    #[test]
    fn live_values_follow_their_envelope_and_range() {
        let live = Live {
            live: "attack".to_owned(),
            since: vec![[0.0, 0.0], [10.0, 1.0], [30.0, 0.5]],
            map: Some([-20.0, 0.0]),
        };
        assert_eq!(live.evaluate(9.0, Some(0.0)), -20.0);
        assert_eq!(live.evaluate(9.0, Some(5.0)), -10.0);
        assert_eq!(live.evaluate(9.0, Some(20.0)), -5.0);
        assert_eq!(live.evaluate(9.0, Some(1000.0)), -10.0);
        assert_eq!(live.evaluate(9.0, None), -10.0);
        assert!(live.moving(Some(20.0)));
        assert!(!live.moving(Some(30.0)));
        assert!(!live.moving(None));
        let raw = Live {
            live: "damper".to_owned(),
            since: vec![],
            map: None,
        };
        assert_eq!(raw.evaluate(0.25, None), 0.25);
        assert!(!raw.moving(Some(0.0)));
    }

    #[test]
    fn conditions_combine() {
        struct State;
        impl PanelState for State {
            fn selected(&self, selector: &str) -> Option<u8> {
                (selector == "part").then_some(2)
            }
            fn hovered(&self, target: &str) -> bool {
                target == "pickup"
            }
            fn dragged(&self, _: &str) -> bool {
                false
            }
            fn editing(&self, param_id: u32) -> bool {
                param_id == 9
            }
        }
        let selected = |option| Condition::Selected {
            selector: "part".to_owned(),
            option,
        };
        assert!(selected(2).holds(&State));
        assert!(!selected(1).holds(&State));
        let hovered = Condition::Hovered {
            target: "pickup".to_owned(),
        };
        let all = Condition::All(vec![
            selected(2),
            hovered,
            Condition::Editing { param_id: 9 },
        ]);
        assert!(all.holds(&State));
        let dragged = Condition::Dragged {
            target: "pickup".to_owned(),
        };
        let any = Condition::Any(vec![dragged, Condition::Not(Box::new(selected(2)))]);
        assert!(!any.holds(&State));
    }

    #[test]
    fn fm_routing_round_trips_and_rejects_malformed_operator_masks() {
        let mut list = DisplayList::decode(br#"{"frames":[]}"#).unwrap();
        assert!(list.fm_topologies.is_empty());
        list.fm_topologies.push(FmFrame {
            key: "routing".to_owned(),
            algorithm: None,
            modulates: vec![2, 1, 0],
            outputs: 5,
            feedback: Some(1),
        });
        assert_eq!(
            DisplayList::decode(&list.encode().unwrap()),
            Some(list.clone())
        );
        let frame = &list.fm_topologies[0];
        assert!(frame.is_carrier(0));
        assert!(!frame.is_carrier(1));
        assert!(frame.is_carrier(2));
        assert!(!frame.is_carrier(3));

        for fields in [
            r#""modulates":[],"outputs":0"#,
            r#""modulates":[0,0,0,0,0,0,0,0,0],"outputs":0"#,
            r#""modulates":[0,0],"outputs":4"#,
            r#""modulates":[4,0],"outputs":2"#,
            r#""modulates":[1,0],"outputs":2"#,
            r#""modulates":[0,0],"outputs":2,"feedback":2"#,
            r#""modulates":[0,0],"outputs":2,"algorithm":0"#,
        ] {
            let wire = format!(r#"{{"frames":[],"fm_topologies":[{{"key":"routing",{fields}}}]}}"#);
            assert!(DisplayList::decode(wire.as_bytes()).is_none(), "{wire}");
        }

        list.frames.push(Frame {
            key: "routing".into(),
            shapes: vec![],
        });
        assert!(list.encode().is_none());
    }
}
