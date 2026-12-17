//! The part labels with their leader pins, and the targets that select a part.

use komponist_device_sdk::display::{Action, Group, Painter, Shape};
use komponist_forte::motion::channel;

use super::super::metrics::{self, tine_coil};
use super::super::{
    PART, Selected, button, corners, dashed, draw_part_states, ink, live, part_look, role, selected,
};
use super::Geometry;

/// The dashed leader pins from the part labels; the hammer's and the damper's stretch with
/// their part's motion.
pub(super) fn draw_leaders(painter: &mut Painter, g: &Geometry) {
    let Geometry {
        reed,
        rest,
        strike,
        heel,
        stem_end,
        drop,
        x,
        y,
        lower_plate,
        ..
    } = *g;
    for (part, points, stretch) in [
        (
            0,
            vec![[133.0, 171.0], [133.0, heel]],
            Some((
                [133.0, 171.0],
                channel::LIFT,
                (140.0 - strike) / (140.0 - rest),
            )),
        ),
        (
            1,
            vec![[262.0, 45.0], [262.0, if reed { 84.0 } else { 55.0 }]],
            None,
        ),
        (
            2,
            vec![[224.0, 171.0], [224.0, stem_end]],
            Some((
                [224.0, 171.0],
                channel::DAMPER,
                (171.0 - stem_end - drop) / (171.0 - stem_end),
            )),
        ),
        (
            3,
            vec![
                [407.0, 157.0],
                [407.0, if reed { 147.0 } else { 139.0 }],
                if reed {
                    [x + 32.0, lower_plate]
                } else {
                    [x + 18.0, y + tine_coil::HALF_HEIGHT]
                },
            ],
            None,
        ),
    ] {
        let group = match stretch {
            Some((pivot, index, end)) => {
                Group::default().scale(pivot, 1.0, live(index, [1.0, end]))
            }
            None => Group::default(),
        };
        painter.group(group, |p| {
            draw_part_states(p, part, |p, on| {
                let colour = if on { ink() } else { role("text.4") };
                p.push(Shape::Path {
                    points: points.clone(),
                    closed: false,
                    style: dashed(colour, 1.0, 2.0),
                });
            });
        });
    }
}

/// The part labels and the parts themselves: each selects its part.
pub(super) fn draw_part_selectors(painter: &mut Painter, g: &Geometry) {
    let Geometry {
        reed,
        damper_left,
        damper_half_width,
        y,
        x,
        space,
        magnet,
        ..
    } = *g;
    let names = [
        "hammer",
        if reed { "reed" } else { "bar" },
        "mute",
        "pickup",
    ];
    let hits = [
        [36.0, 120.0, 120.0, 46.0],
        if reed {
            [72.0, 90.0, 274.0, 18.0]
        } else {
            [48.0, 54.0, 298.0, 54.0]
        },
        [
            damper_left - 6.0,
            104.0,
            2.0 * damper_half_width + 12.0,
            54.0,
        ],
        if reed {
            [346.0, y - space - 8.0, x + 44.0 - 346.0, 2.0 * space + 16.0]
        } else {
            magnet
        },
    ];
    let labels = [
        (133.0, 171.0, 62.0),
        (262.0, 25.0, 70.0),
        (224.0, 171.0, 64.0),
        (407.0, 157.0, 90.0),
    ];
    for (part, ((name, hit), (cx, top, width))) in
        names.into_iter().zip(hits).zip(labels).enumerate()
    {
        let part = part as u8;
        let select = || Action::Select {
            selector: PART.to_owned(),
            option: part,
        };
        let [hx, hy, hw, hh] = hit;
        painter.target(
            format!("part-{part}"),
            corners(hx, hy, hw, hh),
            name,
            select(),
        );
        let label = [cx - width * 0.5, top, width, metrics::LABEL];
        let target = format!("label-{part}");
        button(
            painter,
            label,
            name,
            &target,
            Selected::When(selected(part)),
            part_look,
        );
        painter.target(
            target,
            corners(label[0], label[1], label[2], label[3]),
            name,
            select(),
        );
    }
}
