//! Plane geometry of device canvases: the transform from canvas units to the screen, and the
//! outlines of shapes that egui cannot draw rotated or concave.

use egui::{Color32, Mesh, Pos2, Rect};
use komponist_plugin_api::device_canvas::Point;

/// An affine map `[a, b, c, d, e, f]`: `x' = a·x + c·y + e`, `y' = b·x + d·y + f`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Affine([f32; 6]);

impl Affine {
    pub(super) const IDENTITY: Self = Self([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);

    /// Canvas units into `rect`: a `view_box` fits at one scale for both axes and is centred,
    /// without one 0…1 spans the rect on each axis.
    pub(super) fn fit(rect: Rect, view_box: Option<[u16; 2]>) -> Self {
        match view_box {
            Some([w, h]) => {
                let (w, h) = (f32::from(w.max(1)), f32::from(h.max(1)));
                let scale = (rect.width() / w).min(rect.height() / h);
                let left = rect.center().x - w * scale / 2.0;
                let top = rect.center().y - h * scale / 2.0;
                Self([scale, 0.0, 0.0, scale, left, top])
            }
            None => Self([
                rect.width(),
                0.0,
                0.0,
                rect.height(),
                rect.left(),
                rect.top(),
            ]),
        }
    }

    pub(super) fn translation(x: f32, y: f32) -> Self {
        Self([1.0, 0.0, 0.0, 1.0, x, y])
    }

    /// A clockwise rotation on screen (y points down) by `degrees` around `pivot`.
    pub(super) fn rotation([px, py]: Point, degrees: f32) -> Self {
        let (sin, cos) = degrees.to_radians().sin_cos();
        Self([
            cos,
            sin,
            -sin,
            cos,
            px - cos * px + sin * py,
            py - sin * px - cos * py,
        ])
    }

    /// A stretch by `sx`, `sy` around `pivot`.
    pub(super) fn scaling([px, py]: Point, sx: f32, sy: f32) -> Self {
        Self([sx, 0.0, 0.0, sy, px - sx * px, py - sy * py])
    }

    /// `inner` first, then `self`.
    pub(super) fn then(self, inner: Self) -> Self {
        let [a, b, c, d, e, f] = self.0;
        let [ia, ib, ic, id, ie, if_] = inner.0;
        Self([
            a * ia + c * ib,
            b * ia + d * ib,
            a * ic + c * id,
            b * ic + d * id,
            a * ie + c * if_ + e,
            b * ie + d * if_ + f,
        ])
    }

    pub(super) fn apply(&self, [x, y]: Point) -> Pos2 {
        let [a, b, c, d, e, f] = self.0;
        Pos2::new(a * x + c * y + e, b * x + d * y + f)
    }

    /// The largest factor a group's map may have inside a canvas that `self` maps onto the
    /// screen: [`MAX_FACTOR`] times its scale, so a canvas without a view box, whose unit spans
    /// the whole panel, can still scale a group up.
    pub(super) fn factor_limit(&self) -> f32 {
        MAX_FACTOR * self.scale().max(1.0)
    }

    /// Whether the map is finite and stays within a sane range: every factor at most
    /// `factor_limit` ([`Self::factor_limit`] of the canvas's map) and every offset at most
    /// [`MAX_OFFSET`] points.
    pub(super) fn bounded(&self, factor_limit: f32) -> bool {
        let [a, b, c, d, e, f] = self.0;
        [a, b, c, d]
            .iter()
            .all(|v| v.is_finite() && v.abs() <= factor_limit)
            && [e, f]
                .iter()
                .all(|v| v.is_finite() && v.abs() <= MAX_OFFSET)
    }

    /// Screen points per canvas unit along each axis, while the map does not rotate.
    pub(super) fn axis_scale(&self) -> Option<[f32; 2]> {
        let [a, b, c, d, ..] = self.0;
        (b == 0.0 && c == 0.0).then_some([a, d])
    }

    /// The map's mean scale, for lengths such as a corner radius.
    pub(super) fn scale(&self) -> f32 {
        let [a, b, c, d, ..] = self.0;
        (a * d - b * c).abs().sqrt()
    }

    /// The canvas units a screen vector of `delta` points spans, ignoring rotation.
    pub(super) fn units(&self, delta: egui::Vec2) -> [f32; 2] {
        let [a, b, c, d, ..] = self.0;
        let sx = a.hypot(b).max(f32::EPSILON);
        let sy = c.hypot(d).max(f32::EPSILON);
        [delta.x / sx, delta.y / sy]
    }
}

/// The largest scale of a drawable group map relative to its canvas's map, and its largest
/// offset in points ([`Affine::bounded`]).
const MAX_FACTOR: f32 = 1.0e3;
const MAX_OFFSET: f32 = 1.0e5;

/// Segments of a full ellipse drawn as a polygon.
const ELLIPSE_SEGMENTS: usize = 48;
/// Segments of a quarter circle of a rounded corner drawn as a polygon.
const CORNER_SEGMENTS: usize = 6;

/// The outline of an ellipse in canvas units.
pub(super) fn ellipse([cx, cy]: Point, [rx, ry]: [f32; 2]) -> Vec<Point> {
    (0..ELLIPSE_SEGMENTS)
        .map(|step| {
            let angle = std::f32::consts::TAU * step as f32 / ELLIPSE_SEGMENTS as f32;
            [cx + rx * angle.cos(), cy + ry * angle.sin()]
        })
        .collect()
}

/// The outline of a rectangle with rounded corners in canvas units, clockwise on screen.
pub(super) fn rounded_rectangle(min: Point, max: Point, radius: f32) -> Vec<Point> {
    let radius = radius
        .min((max[0] - min[0]) / 2.0)
        .min((max[1] - min[1]) / 2.0)
        .max(0.0);
    if radius == 0.0 {
        return vec![min, [max[0], min[1]], max, [min[0], max[1]]];
    }
    let corners = [
        ([max[0] - radius, min[1] + radius], -90.0),
        ([max[0] - radius, max[1] - radius], 0.0),
        ([min[0] + radius, max[1] - radius], 90.0),
        ([min[0] + radius, min[1] + radius], 180.0),
    ];
    corners
        .into_iter()
        .flat_map(|([cx, cy], start): (Point, f32)| {
            (0..=CORNER_SEGMENTS).map(move |step| {
                let angle = (start + 90.0 * step as f32 / CORNER_SEGMENTS as f32).to_radians();
                [cx + radius * angle.cos(), cy + radius * angle.sin()]
            })
        })
        .collect()
}

fn cross(o: Pos2, a: Pos2, b: Pos2) -> f32 {
    (a.x - o.x) * (b.y - o.y) - (a.y - o.y) * (b.x - o.x)
}

/// Twice the signed area: positive for a clockwise polygon on screen.
fn area(points: &[Pos2]) -> f32 {
    points
        .iter()
        .zip(points.iter().cycle().skip(1))
        .map(|(a, b)| a.x * b.y - b.x * a.y)
        .sum()
}

/// Whether the polygon turns one way only, so egui can fill it with anti-aliased edges.
pub(super) fn convex(points: &[Pos2]) -> bool {
    let n = points.len();
    let mut sign = 0.0;
    for i in 0..n {
        let turn = cross(points[i], points[(i + 1) % n], points[(i + 2) % n]);
        if turn.abs() <= f32::EPSILON {
            continue;
        }
        if sign == 0.0 {
            sign = turn.signum();
        } else if turn.signum() != sign {
            return false;
        }
    }
    true
}

/// Whether `p` lies inside the polygon (even-odd rule).
pub(super) fn contains(points: &[Pos2], p: Pos2) -> bool {
    let mut inside = false;
    let n = points.len();
    for i in 0..n {
        let (a, b) = (points[i], points[(i + n - 1) % n]);
        if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x {
            inside = !inside;
        }
    }
    inside
}

/// A fill of any simple polygon, triangulated by ear clipping. Its edges are not anti-aliased.
pub(super) fn fill_mesh(points: &[Pos2], color: Color32) -> Mesh {
    let mut mesh = Mesh::default();
    for &point in points {
        mesh.colored_vertex(point, color);
    }
    let mut remaining: Vec<u32> = (0..points.len() as u32).collect();
    if area(points) < 0.0 {
        remaining.reverse();
    }
    let at = |index: u32| points[index as usize];
    while remaining.len() > 3 {
        let n = remaining.len();
        let ear = (0..n).find(|&i| {
            let (a, b, c) = (
                remaining[(i + n - 1) % n],
                remaining[i],
                remaining[(i + 1) % n],
            );
            cross(at(a), at(b), at(c)) > 0.0
                && !remaining.iter().any(|&other| {
                    other != a
                        && other != b
                        && other != c
                        && contains(&[at(a), at(b), at(c)], at(other))
                })
        });
        // A self-intersecting outline has no ear left: fill what remains as a fan.
        let Some(i) = ear else { break };
        let (a, b, c) = (
            remaining[(i + n - 1) % n],
            remaining[i],
            remaining[(i + 1) % n],
        );
        mesh.add_triangle(a, b, c);
        remaining.remove(i);
    }
    for i in 1..remaining.len().saturating_sub(1) {
        mesh.add_triangle(remaining[0], remaining[i], remaining[i + 1]);
    }
    mesh
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: Pos2, b: Pos2) -> bool {
        (a - b).length() < 1e-3
    }

    #[test]
    fn view_boxes_fit_centred_at_one_scale() {
        let rect = Rect::from_min_size(Pos2::new(10.0, 20.0), egui::vec2(200.0, 50.0));
        let map = Affine::fit(rect, Some([100, 50]));
        assert_eq!(map.axis_scale(), Some([1.0, 1.0]));
        assert!(close(map.apply([0.0, 0.0]), Pos2::new(60.0, 20.0)));
        assert!(close(map.apply([100.0, 50.0]), Pos2::new(160.0, 70.0)));
        let stretched = Affine::fit(rect, None);
        assert!(close(stretched.apply([1.0, 1.0]), rect.max));
    }

    #[test]
    fn runaway_maps_are_not_drawn() {
        let mut map = Affine::IDENTITY;
        for _ in 0..4 {
            map = map.then(Affine::scaling([0.0, 0.0], 100.0, 100.0));
        }
        let limit = Affine::IDENTITY.factor_limit();
        assert!(!map.bounded(limit));
        assert!(!Affine::translation(f32::NAN, 0.0).bounded(limit));
        assert!(Affine::scaling([10.0, 10.0], 0.0, 2.0).bounded(limit));
        // A canvas without a view box spans the panel with one unit: a group in it may still
        // zoom in (sixth review: it vanished).
        let canvas = Affine::fit(
            Rect::from_min_size(Pos2::ZERO, egui::vec2(1200.0, 300.0)),
            None,
        );
        let zoomed = canvas.then(Affine::scaling([0.5, 0.5], 4.0, 4.0));
        assert!(zoomed.bounded(canvas.factor_limit()));
        assert!(!zoomed.bounded(limit));
    }

    #[test]
    fn rotations_turn_clockwise_around_their_pivot() {
        let turn = Affine::rotation([1.0, 1.0], 90.0);
        assert!(close(turn.apply([1.0, 1.0]), Pos2::new(1.0, 1.0)));
        assert!(close(turn.apply([2.0, 1.0]), Pos2::new(1.0, 2.0)));
        let moved = Affine::translation(10.0, 0.0).then(turn);
        assert!(close(moved.apply([2.0, 1.0]), Pos2::new(11.0, 2.0)));
        assert_eq!(moved.axis_scale(), None);
        assert!((moved.scale() - 1.0).abs() < 1e-5);
    }

    #[test]
    fn concave_outlines_fill_without_spilling() {
        // An L: the notch at the top right stays empty.
        let points = [
            [0.0, 0.0],
            [1.0, 0.0],
            [1.0, 1.0],
            [2.0, 1.0],
            [2.0, 2.0],
            [0.0, 2.0],
        ]
        .map(|[x, y]| Pos2::new(x, y));
        assert!(!convex(&points));
        let mesh = fill_mesh(&points, Color32::WHITE);
        assert_eq!(mesh.indices.len(), 3 * (points.len() - 2));
        let covered = |p: Pos2| {
            mesh.indices.chunks(3).any(|triangle| {
                let corners = [0, 1, 2].map(|k| mesh.vertices[triangle[k] as usize].pos);
                contains(&corners, p)
            })
        };
        assert!(covered(Pos2::new(0.5, 1.5)));
        assert!(covered(Pos2::new(1.5, 1.5)));
        assert!(!covered(Pos2::new(1.5, 0.5)));
        let mut reversed = points;
        reversed.reverse();
        assert_eq!(fill_mesh(&reversed, Color32::WHITE).indices.len(), 12);
    }

    #[test]
    fn outlines_close_on_their_bounds() {
        let rounded = rounded_rectangle([0.0, 0.0], [10.0, 4.0], 2.0);
        assert!(
            rounded
                .iter()
                .all(|&[x, y]| (0.0..=10.0).contains(&x) && (-1e-4..=4.0001).contains(&y))
        );
        assert!(convex(
            &rounded
                .iter()
                .map(|&[x, y]| Pos2::new(x, y))
                .collect::<Vec<_>>()
        ));
        assert_eq!(rounded_rectangle([0.0, 0.0], [1.0, 1.0], 0.0).len(), 4);
        let circle = ellipse([0.0, 0.0], [2.0, 1.0]);
        assert!(circle.iter().all(|&[x, y]| (x / 2.0).hypot(y) < 1.0001));
    }
}
