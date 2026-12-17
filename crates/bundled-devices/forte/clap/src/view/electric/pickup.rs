//! The pickup: the Tine's magnet with its coil, or the Reed's two plates, each a handle that
//! moves it.

use komponist_device_sdk::display::{Action, Axis, Condition, Group, Paint, Painter, Point};

use super::super::metrics::tine_coil;
use super::super::{
    Values, active, corners, draw_part_states, fill_and_stroke, hovered, ink, not, part_fill, role,
    selected,
};
use super::{Geometry, attached, rect};

/// The Reed pickup's frame: the plates' arms and the lead to the amplifier.
pub(super) fn draw_reed_frame(painter: &mut Painter, g: &Geometry) {
    let Geometry { x, y, space, .. } = *g;
    draw_part_states(painter, 3, |p, on| {
        for side in [-1.0, 1.0] {
            let cy = y + side * (space + 4.0);
            p.path(
                vec![[x + 18.0, cy], [x + 32.0, cy], [x + 32.0, y]],
                active(on),
                0.0,
            );
        }
        p.line([x + 32.0, y], [x + 64.0, y], active(on), 0.0);
    });
}

/// The pickup's handles: the Reed's two plates or the Tine's magnet, with their drag targets.
pub(super) fn draw_pickup(painter: &mut Painter, g: &Geometry, values: &Values<'_>) {
    let Geometry {
        x,
        y,
        space,
        lower_plate,
        magnet,
        ..
    } = *g;
    let distance = values.wire("distance");
    let position = values.wire("position");
    if g.reed {
        for (id, cy, side) in [
            ("upper-handle", y - space - 4.0, -1.0),
            ("lower-handle", lower_plate, 1.0),
        ] {
            let plate = [x - 86.0, cy - 4.0, 104.0, 8.0];
            draw_pickup_states(painter, id, &|p, surface, outline| {
                rect(p, plate, 0.0, fill_and_stroke(surface, outline, 0.0));
            });
            painter.target(
                id,
                corners(plate[0], plate[1], plate[2], plate[3]),
                id,
                Action::Drag {
                    x: Some(Axis {
                        param_id: position,
                        per_unit: 1.0 / 28.0,
                    }),
                    y: Some(Axis {
                        param_id: distance,
                        per_unit: side / 18.0,
                    }),
                },
            );
        }
    } else {
        draw_part_states(painter, 3, |p, on| {
            p.line([x + 54.0, y], [x + 82.0, y], active(on), 0.0);
        });
        draw_pickup_states(painter, "handle", &|p, surface, outline| {
            // The magnetic pole tapers towards the free end of the tine.
            attached(
                p,
                vec![[x + 13.0, y + 6.0], [x, y], [x + 13.0, y - 6.0]],
                surface.clone(),
                outline.clone(),
            );
            attached(
                p,
                vec![
                    [x + 46.0, y - 3.0],
                    [x + 54.0, y - 3.0],
                    [x + 54.0, y + 3.0],
                    [x + 46.0, y + 3.0],
                ],
                surface.clone(),
                outline.clone(),
            );
            draw_coil(p, [x + 29.5, y], surface, outline);
        });
        let [mx, my, mw, mh] = magnet;
        painter.target(
            "handle",
            corners(mx, my, mw, mh),
            "handle",
            Action::Drag {
                x: Some(Axis {
                    param_id: distance,
                    per_unit: 1.0 / 44.0,
                }),
                y: Some(Axis {
                    param_id: position,
                    per_unit: 1.0 / 24.0,
                }),
            },
        );
    }
}

/// Under the pointer or dragged: handle `id` is hot.
fn hot(id: &str) -> Condition {
    Condition::Any(vec![
        hovered(id),
        Condition::Dragged {
            target: id.to_owned(),
        },
    ])
}

/// Draws handle `id` four times with `draw(painter, surface, outline)`: hot or not, with the
/// pickup selected or not.
fn draw_pickup_states(painter: &mut Painter, id: &str, draw: &dyn Fn(&mut Painter, Paint, Paint)) {
    for (is_hot, on) in [(true, true), (true, false), (false, true), (false, false)] {
        let when = Condition::All(vec![
            if is_hot { hot(id) } else { not(hot(id)) },
            if on { selected(3) } else { not(selected(3)) },
        ]);
        let (surface, outline) = if is_hot {
            let mix = if on { 1.0 - 0.88 * 0.58 } else { 0.42 };
            (role("surface.3").mix(mix), ink())
        } else {
            (part_fill(on), active(on))
        };
        painter.group(Group::default().when(when), |p| {
            draw(p, surface.clone(), outline.clone())
        });
    }
}

/// The tine pickup's coil around `centre`: seven turns whose return disappears behind the core.
fn draw_coil(painter: &mut Painter, centre: Point, surface: Paint, outline: Paint) {
    use tine_coil::*;
    let pitch = SPAN / (TURNS - 1) as f32;
    let straight = HALF_HEIGHT - BEND;
    let run = LEAN * BEND / (2.0 * straight);
    let rear = outline.clone().opacity(REAR_OPACITY);
    let mut fronts = Vec::with_capacity(TURNS);
    for j in 0..TURNS {
        let c = [centre[0] + pitch * j as f32 - SPAN * 0.5, centre[1]];
        let mut front = Vec::with_capacity(10);
        for side in [-1.0_f32, 1.0] {
            let at = |dx: f32, dy: f32| [c[0] + (LEAN * 0.5 + dx) * side, c[1] + dy * side];
            let bend = at(1.45, -HALF_HEIGHT);
            let control = at(run, -HALF_HEIGHT);
            let end = at(0.0, -straight);
            let back = at(2.95, -HALF_HEIGHT);
            let curve = |a: Point, b: Point, c: Point, t: f32| {
                komponist_device_sdk::display::quadratic(a, b, c, t)
            };
            let mut hidden = Vec::with_capacity(6);
            for step in 0..=4 {
                let t = step as f32 / 4.0;
                front.push(curve(
                    bend,
                    control,
                    end,
                    if side < 0.0 { t } else { 1.0 - t },
                ));
                hidden.push(curve(bend, back, at(2.65, -straight), t));
            }
            hidden.push(at(2.35, -CORE_HEIGHT * 0.5 + 1.0));
            painter.path(hidden, rear.clone(), 0.0);
        }
        fronts.push(front);
    }
    painter.rectangle(
        [centre[0] - CORE_WIDTH * 0.5, centre[1] - CORE_HEIGHT * 0.5],
        [centre[0] + CORE_WIDTH * 0.5, centre[1] + CORE_HEIGHT * 0.5],
        CORE_RADIUS,
        fill_and_stroke(surface, outline.clone(), 0.0),
    );
    for front in fronts {
        painter.path(front, outline.clone(), WIRE_WIDTH);
    }
}
