//! The tine or reed with its mount and bar: what the hammer strikes and the pickup hears.

use komponist_device_sdk::display::{Group, Painter, Point, Style};
use komponist_forte::motion::channel;
use komponist_tokens::radius;

use super::super::{
    Values, active, draw_part_states, fill_and_stroke, ink, live, part_fill, quad, role,
};
use super::{Geometry, attached, rect};

/// How far the tine (15) or reed (7) end swings at most.
const TINE_FLEX: f32 = 15.0;
const REED_FLEX: f32 = 7.0;
/// How much of the tine's swing its head follows.
const TINE_HEAD: f32 = 0.58;

/// The mount, its slotted fixing screw and the two feet.
pub(super) fn draw_mount(painter: &mut Painter) {
    let steel = role("text.3");
    attached(
        painter,
        vec![[36.0, 117.0], [36.0, 76.0], [72.0, 76.0], [72.0, 117.0]],
        role("surface.3"),
        steel.clone(),
    );
    rect(
        painter,
        [22.0, 117.0, 67.0, 10.0],
        0.0,
        fill_and_stroke(role("surface.3"), steel.clone(), 0.0),
    );
    rect(
        painter,
        [41.0, 83.0, 26.0, 26.0],
        0.0,
        fill_and_stroke(role("surface.3"), steel.clone(), 0.0),
    );
    for xx in [28.0, 82.0] {
        painter.line([xx, 127.0], [xx, 132.0], steel.clone(), 0.0);
    }
    painter.circle(
        [54.0, 97.0],
        9.0,
        fill_and_stroke(role("surface.0"), steel.clone(), 1.0),
    );
    painter.line([49.0, 101.0], [59.0, 93.0], steel, 0.0);
}

/// The tine's bar: two convex fills under one uninterrupted contour.
pub(super) fn draw_tine_bar(painter: &mut Painter) {
    draw_part_states(painter, 1, |p, on| {
        let mut bar = vec![[48.0, 76.0], [48.0, 63.0]];
        for i in 1..=8 {
            let t = i as f32 / 8.0;
            bar.push([48.0 + 8.0 * t * t, 55.0 + 8.0 * (1.0 - t).powi(2)]);
        }
        let mut mount = bar.clone();
        mount.extend([[66.0, 55.0], [66.0, 76.0]]);
        p.polygon(mount, Style::fill(part_fill(on)));
        let arm = [[289.0, 55.0], [307.0, 59.0], [307.0, 67.0], [66.0, 67.0]];
        let mut taper = vec![[64.0, 55.0]];
        taper.extend(arm);
        taper.push([64.0, 67.0]);
        p.polygon(taper, Style::fill(part_fill(on)));
        bar.extend(arm);
        bar.push([66.0, 76.0]);
        p.path(bar, active(on), 0.0);
        attached(
            p,
            vec![[72.0, 91.0], [99.0, 91.0], [99.0, 107.0], [72.0, 107.0]],
            part_fill(on),
            active(on),
        );
    });
    painter.line([63.0, 59.0], [283.0, 59.0], role("text.3"), 0.0);
}

/// The tine or reed at rest from its root, bent by `dy` at its free end.
fn curve(root: f32, dy: f32) -> Vec<Point> {
    let mut points = vec![[root, 99.0]];
    points.extend(quad([root, 99.0], [240.0, 99.0], [345.0, 99.0 + dy], 48));
    points
}

/// The resonance curves around the tine or reed, glowing with the sound.
pub(super) fn draw_resonance(painter: &mut Painter, g: &Geometry, values: &Values<'_>) {
    let v = |id| values.get(id);
    let extent = if g.reed {
        6.0 + 3.5 * v("resonance")
    } else {
        11.0 + 9.0 * v("resonance")
    };
    let base = 0.07 + 0.22 * v("decay");
    for side in [-1.0_f32, -0.6, 0.6, 1.0] {
        let weight = if side.abs() == 1.0 {
            0.4 + 0.6 * v("resonance")
        } else {
            1.0
        };
        let glow = live(channel::GLOW, [base * weight, (base + 0.32) * weight]);
        painter.path(curve(g.root, extent * side), ink().opacity(glow), 1.0);
    }
}

/// The tine or reed swinging from its root, with its head and glint riding on it.
pub(super) fn draw_resonator(painter: &mut Painter, g: &Geometry, values: &Values<'_>) {
    let reed = g.reed;
    let amplitude = if reed { REED_FLEX } else { TINE_FLEX };
    let degrees = (amplitude / (345.0 - g.root)).atan().to_degrees();
    painter.group(
        Group::default().rotate([g.root, 99.0], live(channel::FLEX, [0.0, degrees])),
        |p| p.path(curve(g.root, 0.0), ink(), if reed { 5.0 } else { 2.5 }),
    );
    let glint = |p: &mut Painter, left: f32, right: f32, top: f32| {
        p.line(
            [left, top],
            [right, top],
            role("text.1").opacity(values.get("brightness")),
            1.6,
        );
    };
    let head = if reed {
        REED_FLEX
    } else {
        TINE_FLEX * TINE_HEAD
    };
    painter.group(
        Group::default().translate(0.0, live(channel::FLEX, [0.0, head])),
        |p| {
            if reed {
                draw_part_states(p, 1, |p, on| {
                    rect(
                        p,
                        [318.0, 92.0, 27.0, 14.0],
                        radius::S,
                        fill_and_stroke(part_fill(on), active(on), 0.0),
                    );
                });
                glint(p, 321.0, 342.0, 94.0);
            } else {
                draw_part_states(p, 1, |p, on| {
                    rect(
                        p,
                        [289.0, 94.0, 17.0, 10.0],
                        radius::S,
                        fill_and_stroke(part_fill(on), active(on), 0.0),
                    );
                    for xx in [293.0, 297.0, 301.0] {
                        p.line([xx, 94.0], [xx, 104.0], active(on), 0.0);
                    }
                });
                glint(p, 292.0, 303.0, 96.0);
            }
        },
    );
}
