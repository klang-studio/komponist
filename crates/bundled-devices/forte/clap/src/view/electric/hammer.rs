//! The hammer: shank, pivot and head, and the velocity cue between hammer and tine.

use komponist_device_sdk::display::{Group, Painter, Point, Style};
use komponist_forte::motion::channel;

use super::super::{
    Values, active, draw_part_states, fill_and_stroke, ink, live, metrics, part_fill, role,
};
use super::{Geometry, rect};

/// The hammer: the shank turns about its pivot while the head rises with the throw.
pub(super) fn draw_hammer(painter: &mut Painter, g: &Geometry, values: &Values<'_>) {
    let Geometry {
        hardness,
        rest,
        throw,
        heel,
        ..
    } = *g;
    let turn = (throw / 89.0).atan().to_degrees();
    painter.group(
        Group::default().rotate([44.0, 159.0], live(channel::LIFT, [0.0, turn])),
        |p| {
            draw_part_states(p, 0, |p, on| {
                p.polygon(
                    vec![
                        [44.0, 155.0],
                        [133.0, rest + 15.0],
                        [133.0, rest + 22.0],
                        [44.0, 163.0],
                    ],
                    fill_and_stroke(part_fill(on), active(on), 0.0),
                );
            });
        },
    );
    draw_part_states(painter, 0, |p, on| {
        p.circle(
            [44.0, 159.0],
            metrics::HANDLE,
            fill_and_stroke(part_fill(on), active(on), 1.0),
        );
    });
    let wood = values.get("wood");
    painter.group(
        Group::default().translate(0.0, live(channel::LIFT, [0.0, throw])),
        |p| {
            // Soft felt has a deep rounded crown. Hard tips are flatter and denser.
            let seam = rest + 13.0 - 9.0 * hardness;
            draw_part_states(p, 0, |p, on| draw_head(p, g, seam, on));
            let base = heel - 3.0;
            let height = (base - seam - 1.0) * wood;
            if height > 0.0 {
                draw_wood(p, base, height);
            }
        },
    );
}

/// The hammer head below `seam` and its felt crown, in the selected look while `on`.
fn draw_head(p: &mut Painter, g: &Geometry, seam: f32, on: bool) {
    let Geometry {
        hardness,
        rest,
        heel,
        ..
    } = *g;
    p.polygon(
        vec![
            [123.0, seam],
            [143.0, seam],
            [143.0, heel - 3.0],
            [140.0, heel],
            [126.0, heel],
            [123.0, heel - 3.0],
        ],
        fill_and_stroke(part_fill(on), active(on), 0.0),
    );
    let mut crown: Vec<Point> = Vec::with_capacity(18);
    for side in [-1.0_f32, 1.0] {
        for step in 0..=8 {
            let u = if side < 0.0 {
                step as f32 / 8.0
            } else {
                1.0 - step as f32 / 8.0
            };
            let edge = [133.0 + side * 10.0, seam];
            let tip = [133.0 + side * 4.0 * hardness, rest];
            let control = [edge[0], tip[1]];
            let k = 2.0 * u * (1.0 - u);
            crown.push([
                edge[0] + (control[0] - edge[0]) * k + (tip[0] - edge[0]) * u * u,
                edge[1] + (control[1] - edge[1]) * k + (tip[1] - edge[1]) * u * u,
            ]);
        }
    }
    crown.dedup();
    // The crown's fill moves towards its part's line colour with the hardness.
    let toward = 0.28 + 0.65 * hardness;
    let fill = if on {
        role("surface.3").mix(1.0 - 0.88 * (1.0 - toward))
    } else {
        role("surface.3").blend("text.2", toward)
    };
    p.polygon(crown, fill_and_stroke(fill, active(on), 0.0));
}

/// The wooden core showing through the felt, `height` tall above `base`, with its grain.
fn draw_wood(p: &mut Painter, base: f32, height: f32) {
    rect(
        p,
        [124.0, base - height, 18.0, height],
        0.0,
        Style::fill(role("surface.3").blend("meter.loud", 0.66)),
    );
    if height > 2.0 {
        // The grain: the wood darkened towards the well.
        let grain = role("well.default").blend("meter.loud", 0.29);
        for gx in [126.0, 130.0, 134.0, 138.0] {
            let points = (0..=8)
                .map(|j| {
                    let u = j as f32 / 8.0;
                    [
                        gx + 1.6 * (u * std::f32::consts::PI).sin(),
                        base - 1.0 - u * (height - 2.0),
                    ]
                })
                .collect();
            p.path(points, grain.clone(), 0.0);
        }
    }
}

/// The velocity cue between hammer and tine, shown while the hammer rests below it.
pub(super) fn draw_velocity_cue(painter: &mut Painter, g: &Geometry, values: &Values<'_>) {
    let Geometry { rest, strike, .. } = *g;
    let shown = (rest - 114.0) / (rest - strike);
    let bend = (values.get("curve") - 0.5) * 12.0;
    painter.group(
        Group::default().opacity(live(
            channel::LIFT,
            [1000.0 * shown, 1000.0 * (shown - 1.0)],
        )),
        |p| {
            p.group(
                Group::default().scale(
                    [133.0, 105.0],
                    1.0,
                    live(channel::LIFT, [1.0, (strike - 109.0) / (rest - 109.0)]),
                ),
                |p| {
                    let points = (0..=12)
                        .map(|i| {
                            let u = i as f32 / 12.0;
                            [
                                133.0 + 2.0 * bend * u * (1.0 - u),
                                105.0 + (rest - 109.0) * u,
                            ]
                        })
                        .collect();
                    p.path(points, ink(), 0.8 + 1.5 * values.get("dynamics"));
                },
            );
            for xx in [129.0, 137.0] {
                p.line([xx, 110.0], [133.0, 105.0], ink(), 0.0);
            }
        },
    );
}
