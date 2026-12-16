//! The hammer: butt, shank and the head in section. The molding runs as a tongue into a
//! teardrop of felt whose round crown meets the strings.

use komponist_device_sdk::display::{Group, Paint, Painter, Point, Style};
use komponist_forte::motion::{channel, upright as action};

use super::super::metrics::upright as m;
use super::super::{Values, active, draw_part_states, fill_and_stroke, live, quad, role};
use super::{Materials, arc};

/// Centre of the round crown of the hammer head.
const CROWN: Point = [282.2, 31.0];

pub(super) fn draw_hammer(painter: &mut Painter, values: &Values<'_>) {
    let hardness = values.get("hardness");
    let dense = m::HEAD_OPACITY[0] + (m::HEAD_OPACITY[1] - m::HEAD_OPACITY[0]) * hardness;
    let [short, long] = m::FELT_ARC;
    let reach = short + (long - short) * values.get("felt");
    painter.group(
        Group::default().rotate(
            m::HAMMER_PIVOT,
            live(channel::HAMMER, [action::REST, action::REST + 1.0]),
        ),
        |p| {
            draw_part_states(p, 0, |p, on| {
                let head = active(on);
                p.polygon(
                    vec![[231.0, 98.0], [242.0, 82.0], [252.0, 82.0], [256.0, 98.0]],
                    fill_and_stroke(role("surface.3"), head.clone(), 1.4),
                );
                p.line([248.0, 82.0], [248.0, 35.0], head.clone(), 5.0);
                p.line([248.0, 82.0], [248.0, 35.0], role("well.default"), 2.2);
                draw_head(p, &head, dense, reach);
                p.circle(
                    m::HAMMER_PIVOT,
                    5.0,
                    fill_and_stroke(role("well.default"), head, 0.0),
                );
            });
        },
    );
}

/// The head: felt teardrop, felt line, underfelt and molding. `dense` is the opacity of the
/// felt (hardness), `reach` the half angle of the felt line (felt).
fn draw_head(p: &mut Painter, head: &Paint, dense: f32, reach: f32) {
    let mut drop = vec![[257.8, 31.0]];
    drop.extend(quad([257.8, 31.0], [266.5, 24.2], [275.7, 20.2], 6));
    let start = (20.2_f32 - 31.0).atan2(275.7 - 282.2);
    drop.extend(arc(CROWN, [12.6; 2], start, -start, 24).into_iter().skip(1));
    drop.extend(quad([275.7, 41.8], [266.5, 37.8], [257.8, 31.0], 6));
    drop.pop();
    // Hardness: a denser head is more opaque; its outline stays readable.
    p.polygon(
        drop,
        fill_and_stroke(Materials::felt().opacity(dense), head.clone(), 1.3),
    );
    // Felt: the felt line around the crown grows with it.
    p.path(
        arc(CROWN, [m::FELT_RADIUS; 2], -reach, reach, 16),
        Materials::grain().opacity(dense),
        0.9,
    );
    p.ellipse(
        [276.5, 31.0],
        [9.5, 4.6],
        Style::fill(Materials::underfelt().opacity(dense)),
    );
    let mut tongue = vec![[254.5, 28.6], [281.5, 28.6]];
    tongue.extend(quad([281.5, 28.6], [284.0, 28.6], [284.0, 31.0], 3));
    tongue.extend(quad([284.0, 31.0], [284.0, 33.4], [281.5, 33.4], 3));
    tongue.push([254.5, 33.4]);
    let mut molding = vec![[238.0, 27.0], [251.4, 27.0]];
    molding.extend(tongue[..tongue.len() - 1].iter().copied());
    molding.extend([[254.5, 33.4], [251.4, 35.0], [238.0, 35.0]]);
    p.polygon(
        molding,
        fill_and_stroke(Materials::molding().opacity(dense), head.clone(), 1.1),
    );
}
