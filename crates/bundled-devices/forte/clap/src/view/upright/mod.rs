//! Forte Upright: side section of an upright piano action (Forte Upright proposal, corrected
//! side view in the hammer review; internal notes). The key lifts the wippen, the jack throws
//! the hammer and lets off, the backcheck holds the hammer while the key stays down, and the
//! damper lifts in the second half of the key travel or with the pedal.

mod action;
mod board;
mod damper;
mod hammer;
mod labels;
mod strings;

use komponist_device_sdk::display::{Group, Paint, Painter, Point, Value};
use komponist_forte::motion::channel;

use super::metrics::upright as m;
use super::{Values, live, role};

/// Materials, mixed from the palette the way the Tine drawing mixes its wood.
struct Materials;

impl Materials {
    fn warm(base: &str, amount: f32) -> Paint {
        role(base).blend("meter.loud", amount)
    }
    fn wood() -> Paint {
        Self::warm("surface.4", 0.45)
    }
    fn molding() -> Paint {
        Self::warm("surface.3", 0.3)
    }
    fn felt() -> Paint {
        Self::warm("surface.3", 0.45)
    }
    fn underfelt() -> Paint {
        Self::warm("surface.4", 0.6)
    }
    fn grain() -> Paint {
        Self::warm("text.2", 0.5)
    }
    fn board() -> Paint {
        Self::warm("surface.3", 0.12)
    }
    fn bridge() -> Paint {
        Self::warm("surface.3", 0.25)
    }
    fn red_felt() -> Paint {
        role("state.record").blend("surface.3", 0.3)
    }
    fn green_felt() -> Paint {
        role("meter.ok").blend("surface.3", 0.55)
    }
}

/// Points of the elliptic arc around `centre` from angle `from` to `to` (radians).
fn arc(centre: Point, radius: [f32; 2], from: f32, to: f32, steps: usize) -> Vec<Point> {
    (0..=steps)
        .map(|i| {
            let a = from + (to - from) * i as f32 / steps as f32;
            [
                centre[0] + radius[0] * a.cos(),
                centre[1] + radius[1] * a.sin(),
            ]
        })
        .collect()
}

/// `point` turned clockwise by `degrees` about `pivot`.
fn turned(point: Point, pivot: Point, degrees: f32) -> Point {
    let (s, c) = degrees.to_radians().sin_cos();
    let [dx, dy] = [point[0] - pivot[0], point[1] - pivot[1]];
    [pivot[0] + dx * c - dy * s, pivot[1] + dx * s + dy * c]
}

fn rect(x: f32, y: f32, w: f32, h: f32) -> (Point, Point) {
    ([x, y], [x + w, y + h])
}

pub(super) fn paint(painter: &mut Painter, values: &Values<'_>) {
    painter.group(Group::default().translate(0.0, m::TOP), |p| {
        draw_upright_mechanism(p, values);
    });
}

/// Draws the side section back to front: soundboard, strings, key, wippen with the jack, hammer
/// rail, damper, hammer, and the part labels on top.
fn draw_upright_mechanism(painter: &mut Painter, values: &Values<'_>) {
    board::draw_soundboard(painter, values);
    strings::draw_strings(painter, values);
    action::draw_key(painter);
    action::draw_wippen(painter);
    action::draw_hammer_rail(painter);
    damper::draw_damper(painter);
    hammer::draw_hammer(painter, values);
    labels::draw_part_labels(painter);
}

/// How far the damper and its label's hit area move off the string.
fn damper_offset() -> Value {
    live(channel::OFF, [0.0, -m::DAMPER_OFF])
}
