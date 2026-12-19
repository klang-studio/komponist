//! Device-drawn canvases for nice-plug devices (#585): shapes in the canvas's own coordinates,
//! colours as host token roles, groups the host moves with live values and shows by the panel's
//! state, and targets the user can click or drag.

use std::ffi::{CStr, c_void};
use std::ptr;

use clap_sys::plugin::clap_plugin;
use nice_plug::prelude::ClapPlugin;
use nice_plug::wrapper::clap::Wrapper;

pub use komponist_plugin_contract::device_canvas::{
    Action, Alignment, Axis, Condition, DisplayList, EXTENSION_ID, FmFrame, Frame, INK, Live,
    MAX_FM_OPERATORS, PadSelection, Paint, Point, Rotate, Scale, Shape, Style, Text, TextStyle,
    Transform, Value,
};

/// Collects a canvas's shapes in painter order.
#[derive(Default)]
pub struct Painter(Vec<Shape>);

impl Painter {
    /// Add a complete shape.
    pub fn push(&mut self, shape: Shape) {
        self.0.push(shape);
    }

    /// An open polyline.
    pub fn path(&mut self, points: Vec<Point>, stroke: Paint, width: f32) {
        self.push(Shape::Path {
            points,
            closed: false,
            style: Style::stroke(stroke, width),
        });
    }

    /// A straight line.
    pub fn line(&mut self, from: Point, to: Point, stroke: Paint, width: f32) {
        self.path(vec![from, to], stroke, width);
    }

    /// A closed polygon, convex or not.
    pub fn polygon(&mut self, points: Vec<Point>, style: Style) {
        self.push(Shape::Path {
            points,
            closed: true,
            style,
        });
    }

    /// A rectangle with corners of `radius` canvas units.
    pub fn rectangle(&mut self, min: Point, max: Point, radius: f32, style: Style) {
        self.push(Shape::Rectangle {
            min,
            max,
            radius,
            style,
        });
    }

    /// An ellipse with radii `[x, y]` in canvas units.
    pub fn ellipse(&mut self, center: Point, radius: [f32; 2], style: Style) {
        self.push(Shape::Ellipse {
            center,
            radius,
            style,
        });
    }

    /// A circle of `radius` canvas units.
    pub fn circle(&mut self, center: Point, radius: f32, style: Style) {
        self.ellipse(center, [radius; 2], style);
    }

    /// The canvas label `key`, in the panel's language.
    pub fn label(
        &mut self,
        at: Point,
        key: impl Into<String>,
        alignment: Alignment,
        style: TextStyle,
        paint: Paint,
    ) {
        self.push(Shape::Text {
            at,
            text: Text::Label(key.into()),
            alignment,
            style,
            paint,
        });
    }

    /// A formatted number with its unit („1.2 s“).
    pub fn value(
        &mut self,
        at: Point,
        text: impl Into<String>,
        alignment: Alignment,
        style: TextStyle,
        paint: Paint,
    ) {
        self.push(Shape::Text {
            at,
            text: Text::Value(text.into()),
            alignment,
            style,
            paint,
        });
    }

    /// Shapes drawn by `paint`, moved, faded and shown together as `group` says.
    pub fn group(&mut self, group: Group, paint: impl FnOnce(&mut Painter)) {
        let mut inner = Painter::default();
        paint(&mut inner);
        self.push(Shape::Group {
            transform: group.transform,
            clip: group.clip,
            opacity: group.opacity,
            when: group.when,
            children: inner.0,
        });
    }

    /// An area the user can point at, with the canvas label `label` as its accessible name.
    /// Use [`Action::Toggle`] with the wire ID of a writable Boolean to expose a checkbox.
    pub fn target(
        &mut self,
        id: impl Into<String>,
        points: Vec<Point>,
        label: impl Into<String>,
        action: Action,
    ) {
        self.push(Shape::Target {
            id: id.into(),
            points,
            label: label.into(),
            action,
        });
    }
}

/// How a [`Painter::group`] moves, fades and shows its shapes.
#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    /// Scale, rotation and translation, in the parent's coordinates.
    pub transform: Transform,
    /// The rectangle (`[min, max]` in the parent's coordinates) the children are clipped to.
    pub clip: Option<[Point; 2]>,
    /// 0…1, multiplied into every paint of the group.
    pub opacity: Value,
    /// The panel state under which the group shows; always without one.
    pub when: Option<Condition>,
}

impl Default for Group {
    fn default() -> Self {
        Self {
            transform: Transform::default(),
            clip: None,
            opacity: Value::Fixed(1.0),
            when: None,
        }
    }
}

impl Group {
    /// Rotated clockwise by `degrees` around `pivot`.
    pub fn rotate(mut self, pivot: Point, degrees: impl Into<Value>) -> Self {
        self.transform.rotate = Some(Rotate {
            pivot,
            degrees: degrees.into(),
        });
        self
    }

    /// Stretched by `x`, `y` around `pivot`, before any rotation; strokes keep their width.
    pub fn scale(mut self, pivot: Point, x: impl Into<Value>, y: impl Into<Value>) -> Self {
        self.transform.scale = Some(Scale {
            pivot,
            x: x.into(),
            y: y.into(),
        });
        self
    }

    /// Clipped to the rectangle from `min` to `max`.
    pub fn clip(mut self, min: Point, max: Point) -> Self {
        self.clip = Some([min, max]);
        self
    }

    /// Moved by `x`, `y` canvas units, after any rotation.
    pub fn translate(mut self, x: impl Into<Value>, y: impl Into<Value>) -> Self {
        self.transform.translate = Some([x.into(), y.into()]);
        self
    }

    /// Faded to `opacity`, 0…1.
    pub fn opacity(mut self, opacity: impl Into<Value>) -> Self {
        self.opacity = opacity.into();
        self
    }

    /// Shown only while `condition` holds.
    pub fn when(mut self, condition: Condition) -> Self {
        self.when = Some(condition);
        self
    }
}

/// The live channel `channel` as it is.
pub fn live(channel: impl Into<String>) -> Live {
    Live {
        live: channel.into(),
        since: Vec::new(),
        map: None,
    }
}

/// Builds a polyline from straight and curved segments, flattening each curve into a fixed
/// number of lines.
#[derive(Clone, Debug)]
pub struct PathBuilder {
    points: Vec<Point>,
    segments: usize,
}

impl PathBuilder {
    /// A path from `start`, flattening each curve into `segments` lines.
    pub fn new(start: Point, segments: usize) -> Self {
        Self {
            points: vec![start],
            segments: segments.max(1),
        }
    }

    fn last(&self) -> Point {
        *self.points.last().expect("a path has its start")
    }

    /// A straight line to `to`.
    pub fn line_to(mut self, to: Point) -> Self {
        self.points.push(to);
        self
    }

    /// A quadratic Bézier curve through `control` to `to`.
    pub fn quad_to(mut self, control: Point, to: Point) -> Self {
        let from = self.last();
        for step in 1..=self.segments {
            let t = step as f32 / self.segments as f32;
            self.points.push(quadratic(from, control, to, t));
        }
        self
    }

    /// A cubic Bézier curve through `c1` and `c2` to `to`.
    pub fn cubic_to(mut self, c1: Point, c2: Point, to: Point) -> Self {
        let from = self.last();
        for step in 1..=self.segments {
            let t = step as f32 / self.segments as f32;
            self.points.push(cubic(from, c1, c2, to, t));
        }
        self
    }

    /// An elliptic arc around `center` from `start` to `end` degrees (clockwise on screen, 0
    /// pointing right), joined to the path with a straight line.
    pub fn arc(mut self, center: Point, radius: [f32; 2], start: f32, end: f32) -> Self {
        self.points
            .extend(arc(center, radius, start, end, self.segments));
        self
    }

    /// The flattened path.
    pub fn points(self) -> Vec<Point> {
        self.points
    }
}

fn lerp([ax, ay]: Point, [bx, by]: Point, t: f32) -> Point {
    [ax + (bx - ax) * t, ay + (by - ay) * t]
}

/// The point at `t` of the quadratic Bézier curve from `a` through `b` to `c`.
pub fn quadratic(a: Point, b: Point, c: Point, t: f32) -> Point {
    lerp(lerp(a, b, t), lerp(b, c, t), t)
}

/// The point at `t` of the cubic Bézier curve from `a` through `b` and `c` to `d`.
pub fn cubic(a: Point, b: Point, c: Point, d: Point, t: f32) -> Point {
    lerp(quadratic(a, b, c, t), quadratic(b, c, d, t), t)
}

/// `segments + 1` points of an elliptic arc from `start` to `end` degrees, clockwise on screen
/// with 0 pointing right.
pub fn arc(center: Point, [rx, ry]: [f32; 2], start: f32, end: f32, segments: usize) -> Vec<Point> {
    let segments = segments.max(1);
    (0..=segments)
        .map(|step| {
            let degrees = start + (end - start) * step as f32 / segments as f32;
            let (sin, cos) = degrees.to_radians().sin_cos();
            [center[0] + rx * cos, center[1] + ry * sin]
        })
        .collect()
}

/// Collects the display lists of an instance's canvases.
#[derive(Default)]
pub struct Display {
    frames: Vec<Frame>,
    fm_topologies: Vec<FmFrame>,
}

impl Display {
    /// Record one canvas declared in the device layout.
    pub fn canvas(&mut self, key: impl Into<String>, paint: impl FnOnce(&mut Painter)) {
        let mut painter = Painter::default();
        paint(&mut painter);
        self.frames.push(Frame {
            key: key.into(),
            shapes: painter.0,
        });
    }

    /// Publish the current topology of a host-rendered FM diagram.
    pub fn fm_topology(&mut self, topology: FmFrame) {
        self.fm_topologies.push(topology);
    }

    /// Finish the frame for the public transfer format.
    pub fn finish(self) -> DisplayList {
        DisplayList {
            frames: self.frames,
            fm_topologies: self.fm_topologies,
        }
    }
}

/// The instance data returned by the plugin's `clap_custom_extension_data`.
pub trait DisplaySource: Send + Sync + 'static {
    /// A number that changes whenever [`paint`](Self::paint) would draw something else. The
    /// host asks for it every frame, so it must be cheap.
    fn revision(&self) -> u64;

    /// Read a snapshot and draw it on the main thread.
    fn paint(&self, display: &mut Display);
}

#[repr(C)]
struct Extension {
    revision: unsafe extern "C" fn(*const clap_plugin) -> u64,
    draw: unsafe extern "C" fn(*const clap_plugin, *mut u8, u32) -> u32,
}

/// Register the display callbacks for a plugin with custom data of type `D`.
pub fn extension<P: ClapPlugin, D: DisplaySource>(id: &CStr) -> *const c_void {
    if id != EXTENSION_ID {
        return ptr::null();
    }
    let table: &'static Extension = &Extension {
        revision: revision::<P, D>,
        draw: draw::<P, D>,
    };
    ptr::from_ref(table).cast()
}

unsafe extern "C" fn revision<P: ClapPlugin, D: DisplaySource>(plugin: *const clap_plugin) -> u64 {
    if plugin.is_null() {
        return 0;
    }
    // SAFETY: This table is registered for the initialized instance of Wrapper<P>.
    unsafe { Wrapper::<P>::with_custom_extension_data::<D, _>(plugin, |data| data.revision()) }
        .unwrap_or(0)
}

unsafe extern "C" fn draw<P: ClapPlugin, D: DisplaySource>(
    plugin: *const clap_plugin,
    destination: *mut u8,
    capacity: u32,
) -> u32 {
    if plugin.is_null() || destination.is_null() {
        return 0;
    }
    // SAFETY: This table is registered for the initialized instance of Wrapper<P>.
    let encoded = unsafe {
        Wrapper::<P>::with_custom_extension_data::<D, _>(plugin, |data| {
            let mut display = Display::default();
            data.paint(&mut display);
            display.finish().encode()
        })
    }
    .flatten();
    let Some(bytes) = encoded.filter(|bytes| bytes.len() <= capacity as usize) else {
        return 0;
    };
    // SAFETY: The destination is writable for capacity bytes and the source is host-independent.
    unsafe { ptr::copy_nonoverlapping(bytes.as_ptr(), destination, bytes.len()) };
    bytes.len() as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: Point, b: Point) -> bool {
        (a[0] - b[0]).abs() < 1e-4 && (a[1] - b[1]).abs() < 1e-4
    }

    #[test]
    fn curves_flatten_through_their_end_points() {
        let points = PathBuilder::new([0.0, 0.0], 4)
            .quad_to([5.0, 10.0], [10.0, 0.0])
            .line_to([10.0, 5.0])
            .cubic_to([10.0, 10.0], [0.0, 10.0], [0.0, 5.0])
            .points();
        assert_eq!(points.len(), 1 + 4 + 1 + 4);
        assert!(close(points[2], [5.0, 5.0]));
        assert!(close(points[4], [10.0, 0.0]));
        assert!(close(points[9], [0.0, 5.0]));
        let quarter = arc([0.0, 0.0], [2.0, 1.0], 0.0, 90.0, 2);
        assert_eq!(quarter.len(), 3);
        assert!(close(quarter[0], [2.0, 0.0]));
        assert!(close(quarter[2], [0.0, 1.0]));
    }

    #[test]
    fn painters_build_valid_lists() {
        let mut display = Display::default();
        display.canvas("mechanism", |painter| {
            painter.rectangle(
                [0.0, 0.0],
                [476.0, 200.0],
                4.0,
                Style::fill(Paint::role("surface.1")),
            );
            let stroke = Live {
                since: vec![[0.0, 0.0], [12.0, 1.0], [90.0, 0.0]],
                map: Some([-23.0, 0.0]),
                ..live("attack")
            };
            let group = Group::default()
                .rotate([248.0, 101.0], Value::Live(stroke))
                .opacity(Value::Live(live("energy")))
                .when(Condition::Selected {
                    selector: "part".into(),
                    option: 0,
                });
            painter.group(group, |painter| {
                painter.circle([248.0, 101.0], 6.0, Style::stroke(Paint::role(INK), 1.5));
                painter.label(
                    [240.0, 90.0],
                    "hammer",
                    Alignment::Right,
                    TextStyle::Ui,
                    Paint::role("text.2"),
                );
            });
            painter.target(
                "pickup",
                vec![[300.0, 88.0], [404.0, 88.0], [404.0, 96.0], [300.0, 96.0]],
                "pickup",
                Action::Drag {
                    x: Some(Axis {
                        param_id: 3,
                        per_unit: 0.01,
                    }),
                    y: None,
                },
            );
            painter.target(
                "mute",
                vec![
                    [300.0, 110.0],
                    [350.0, 110.0],
                    [350.0, 124.0],
                    [300.0, 124.0],
                ],
                "mute",
                Action::Toggle { param_id: 7 },
            );
        });
        let list = display.finish();
        assert_eq!(DisplayList::decode(&list.encode().unwrap()), Some(list));
    }
}
