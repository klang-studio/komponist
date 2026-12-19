//! The damper: lever on the wippen's spoon; a narrow wooden head with a green felt at the wire,
//! a red felt and the white damper felt at the string. It moves off the string.

use komponist_device_sdk::display::{Group, Paint, Painter, Style};
use komponist_forte::motion::channel;

use super::super::metrics::upright as m;
use super::super::{active, draw_part_states, fill_and_stroke, live, role};
use super::{Materials, damper_offset, rect};

pub(super) fn draw_damper(painter: &mut Painter) {
    draw_part_states(painter, 2, |p, on| {
        let colour = active(on);
        p.group(
            Group::default().scale(
                [245.0, 100.0],
                live(channel::OFF, [1.0, (21.0 - m::DAMPER_OFF) / 21.0]),
                1.0,
            ),
            |p| p.line([245.0, 100.0], [266.0, 85.0], colour.clone(), 2.0),
        );
        p.group(Group::default().translate(damper_offset(), 0.0), |p| {
            p.path(
                vec![[266.0, 85.0], [266.0, 71.0], [281.0, 71.0]],
                colour.clone(),
                2.0,
            );
            draw_damper_head(p, &colour);
        });
        p.circle(
            [260.0, 89.0],
            3.0,
            fill_and_stroke(role("well.default"), colour, 0.0),
        );
    });
}

/// The head at the end of the wire: green felt, wood, red felt and the white damper felt.
fn draw_damper_head(p: &mut Painter, colour: &Paint) {
    let piece = |p: &mut Painter, x: f32, y: f32, w: f32, h: f32, style: Style| {
        let (min, max) = rect(x, y, w, h);
        p.rectangle(min, max, 0.0, style);
    };
    piece(
        p,
        280.5,
        67.0,
        2.5,
        8.0,
        Style::fill(Materials::green_felt()),
    );
    piece(
        p,
        283.0,
        59.0,
        3.0,
        24.0,
        fill_and_stroke(Materials::wood(), colour.clone(), 1.0),
    );
    piece(
        p,
        286.0,
        59.0,
        1.2,
        24.0,
        Style::fill(Materials::red_felt()),
    );
    piece(
        p,
        287.2,
        60.0,
        7.8,
        22.0,
        fill_and_stroke(role("canvas.white-key"), colour.clone(), 1.0),
    );
    for l in 0..3 {
        let x = 289.0 + 2.0 * l as f32;
        p.line([x, 62.0], [x, 80.0], role("text.3"), 0.6);
    }
}
