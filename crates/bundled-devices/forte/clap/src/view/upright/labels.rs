//! Part labels with leader lines; the drawing and its labels select the part.

use komponist_device_sdk::display::{Action, Group, Painter, Point, Shape};
use komponist_forte::motion::{channel, upright as action};

use super::super::metrics::{self, upright as m};
use super::super::{
    PART, Selected, button, corners, dashed, draw_part_states, ink, live, part_look, role, selected,
};
use super::{damper_offset, turned};

/// The parts' names, by part index.
const NAMES: [&str; 4] = ["hammer", "strings", "mute", "soundboard"];

/// Per part: where its leader starts on the drawing, where its label sits, and the drawing's
/// hit area `[x, y, w, h]`.
fn leaders() -> [(Point, Point, [f32; 4]); 4] {
    [
        (
            turned([240.0, 31.0], m::HAMMER_PIVOT, action::REST),
            [146.0, 28.0],
            [226.0, 14.0, 36.0, 90.0],
        ),
        ([303.0, 26.0], [404.0, 24.0], [293.0, 8.0, 23.0, 150.0]),
        ([291.0, 71.0], [404.0, 75.0], [262.0, 56.0, 34.0, 36.0]),
        ([354.0, 123.0], [414.0, 130.0], [318.0, 2.0, 44.0, 160.0]),
    ]
}

pub(super) fn draw_part_labels(painter: &mut Painter) {
    let leaders = leaders();
    for part in [3, 1, 0, 2] {
        let (from, to, hit) = leaders[part];
        draw_part_label(painter, part as u8, from, to, hit);
    }
}

/// One part's leader line, its hit area on the drawing and its label button.
fn draw_part_label(painter: &mut Painter, part: u8, from: Point, to: Point, hit: [f32; 4]) {
    let name = NAMES[part as usize];
    let width = m::LABEL_WIDTH[part as usize];
    let select = || Action::Select {
        selector: PART.to_owned(),
        option: part,
    };
    // The damper's leader and hit area follow it off the string.
    let follows = part == 2;
    let leader = if follows {
        Group::default().scale(
            to,
            live(
                channel::OFF,
                [1.0, (to[0] - from[0] + m::DAMPER_OFF) / (to[0] - from[0])],
            ),
            1.0,
        )
    } else {
        Group::default()
    };
    let dim = role("text.4");
    painter.group(leader, |p| {
        draw_part_states(p, part, |p, on| {
            let colour = if on { ink() } else { dim.clone() };
            p.push(Shape::Path {
                points: vec![from, to],
                closed: false,
                style: dashed(colour, 1.0, 2.0),
            });
        });
    });
    let hit_group = if follows {
        Group::default().translate(damper_offset(), 0.0)
    } else {
        Group::default()
    };
    let [hx, hy, hw, hh] = hit;
    painter.group(hit_group, |p| {
        p.target(
            format!("part-{part}"),
            corners(hx, hy, hw, hh),
            name,
            select(),
        );
    });
    let label = [
        to[0] - width * 0.5,
        to[1] - metrics::LABEL * 0.5,
        width,
        metrics::LABEL,
    ];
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
