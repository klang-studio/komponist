//! The action below the hammer: key frame and key, the wippen with its jack, the hammer rail.

use komponist_device_sdk::display::{Group, Painter};
use komponist_forte::motion::channel;

use super::super::metrics::upright as m;
use super::super::{fill_and_stroke, live, role};
use super::rect;

/// Key frame, balance rail and the key with its capstan.
pub(super) fn draw_key(painter: &mut Painter) {
    let fg = role("text.2");
    let dim = role("text.4");
    let well = role("well.default");
    painter.line([28.0, 148.0], [265.0, 148.0], dim.clone(), 1.3);
    painter.polygon(
        vec![[113.0, 148.0], [121.0, 133.0], [130.0, 148.0]],
        fill_and_stroke(role("surface.3"), dim.clone(), 1.3),
    );
    painter.group(
        Group::default().rotate([121.0, 135.0], live(channel::KEY, [0.0, m::KEY])),
        |p| {
            let (min, max) = rect(27.0, 126.0, 219.0, 9.0);
            p.rectangle(
                min,
                max,
                0.0,
                fill_and_stroke(role("surface.4"), fg.clone(), 1.1),
            );
            let (min, max) = rect(26.0, 121.0, 82.0, 9.0);
            p.rectangle(
                min,
                max,
                0.0,
                fill_and_stroke(role("canvas.white-key"), role("canvas.white-key-edge"), 1.0),
            );
            let (min, max) = rect(217.0, 110.0, 11.0, 16.0);
            p.rectangle(
                min,
                max,
                0.0,
                fill_and_stroke(role("surface.3"), fg.clone(), 1.0),
            );
            p.circle(
                [121.0, 135.0],
                3.0,
                fill_and_stroke(well.clone(), fg.clone(), 0.0),
            );
        },
    );
}

/// Wippen about its front flange, carrying the jack.
pub(super) fn draw_wippen(painter: &mut Painter) {
    let fg = role("text.2");
    let well = role("well.default");
    painter.group(
        Group::default().rotate([153.0, 96.0], live(channel::KEY, [0.0, m::WIPPEN])),
        |p| {
            p.polygon(
                vec![
                    [150.0, 91.0],
                    [180.0, 89.0],
                    [209.0, 99.0],
                    [248.0, 99.0],
                    [248.0, 109.0],
                    [205.0, 110.0],
                    [179.0, 100.0],
                    [150.0, 100.0],
                ],
                fill_and_stroke(role("surface.3"), fg.clone(), 1.1),
            );
            draw_jack(p);
            p.circle(
                [153.0, 96.0],
                3.0,
                fill_and_stroke(well.clone(), fg.clone(), 0.0),
            );
            p.circle(
                [214.0, 100.0],
                2.5,
                fill_and_stroke(well.clone(), fg.clone(), 0.0),
            );
        },
    );
}

/// The jack on the wippen, turning about its flange as it lets off.
fn draw_jack(p: &mut Painter) {
    let fg = role("text.2");
    p.group(
        Group::default().rotate([214.0, 100.0], live(channel::LETOFF, [0.0, m::LETOFF])),
        |p| {
            p.polygon(
                vec![
                    [210.0, 99.0],
                    [221.0, 79.0],
                    [233.0, 79.0],
                    [234.0, 85.0],
                    [226.0, 86.0],
                    [219.0, 100.0],
                ],
                fill_and_stroke(role("surface.3"), fg.clone(), 1.0),
            );
        },
    );
}

/// Hammer rail with its felt.
pub(super) fn draw_hammer_rail(painter: &mut Painter) {
    let (min, max) = rect(223.0, 54.0, 8.0, 11.0);
    painter.rectangle(
        min,
        max,
        0.0,
        fill_and_stroke(role("surface.4"), role("text.4"), 1.0),
    );
}
