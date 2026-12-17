//! The soundboard with its grain, the bridge and the two rails.

use komponist_device_sdk::display::Painter;

use super::super::{Values, active, draw_part_states, fill_and_stroke, quad, role};
use super::{Materials, rect};

pub(super) fn draw_soundboard(painter: &mut Painter, values: &Values<'_>) {
    let body = values.get("body");
    draw_part_states(painter, 3, |p, on| {
        let (min, max) = rect(331.0, 9.0, 23.0, 145.0);
        p.rectangle(
            min,
            max,
            0.0,
            fill_and_stroke(Materials::board(), active(on), 1.0),
        );
        for g in 0..5 {
            let x = 335.0 + g as f32 * 3.6;
            let mut points = vec![[x, 13.0]];
            points.extend(quad([x, 13.0], [x - 2.0, 51.0], [x, 89.0], 8));
            points.extend(quad([x, 89.0], [x + 2.0, 127.0], [x, 150.0], 8));
            p.path(points, Materials::grain().opacity(0.6), 0.5 + 0.45 * body);
        }
        p.polygon(
            vec![
                [331.0, 120.0],
                [308.0, 120.0],
                [294.0, 135.0],
                [331.0, 135.0],
            ],
            fill_and_stroke(Materials::bridge(), active(on), 1.2),
        );
        for y in [4.0, 154.0] {
            let (min, max) = rect(325.0, y, 35.0, 6.0);
            p.rectangle(
                min,
                max,
                0.0,
                fill_and_stroke(role("surface.3"), active(on), 1.0),
            );
        }
    });
}
