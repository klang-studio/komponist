//! Forte Upright: side section of an upright piano action (Forte Upright proposal, corrected
//! side view in the hammer review; internal notes). The key lifts the wippen, the jack throws
//! the hammer and lets off, the backcheck holds the hammer while the key stays down, and the
//! damper lifts in the second half of the key travel or with the pedal.

use komponist_device_sdk::display::{Action, Group, Paint, Painter, Point, Style};
use komponist_forte::motion::{channel, upright as action};

use super::metrics::{self, upright as m};
use super::{
    PART, Selected, Values, active, button, corners, dashed, draw_part_states, fill_and_stroke,
    ink, live, part_look, quad, role, selected,
};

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
    painter.group(Group::default().translate(0.0, m::TOP), |p| side(p, values));
}

fn side(painter: &mut Painter, values: &Values<'_>) {
    let v = |id| values.get(id);
    let fg = role("text.2");
    let dim = role("text.4");
    let well = role("well.default");

    // Soundboard with its grain, bridge and the two rails.
    let body = v("body");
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

    // One string in the wound bass, two in the tenor and three above: the `bass` channel
    // counts the strings the last key lacks. Each string swings about its middle.
    let spread = v("spread");
    for s in 0..3 {
        let x = 295.0 + s as f32 * (3.0 + 3.0 * spread);
        let swing = (m::STRING_SWING * (s as f32 * 0.5).cos() / 61.0)
            .atan()
            .to_degrees();
        let looks: &[(bool, [f32; 2])] = match s {
            0 => &[(false, [3.0, 1.0]), (true, [-3.0, -1.0])],
            1 => &[(false, [3.0, 1.0])],
            _ => &[(false, [1.0, -1.0])],
        };
        for &(bass, shown) in looks {
            painter.group(Group::default().opacity(live(channel::BASS, shown)), |p| {
                draw_part_states(p, 1, |p, on| {
                    let colour = if bass { Materials::grain() } else { active(on) };
                    let width = if bass { 2.8 } else { 1.35 };
                    p.group(
                        Group::default().rotate([x, 12.0], live(channel::SWING, [0.0, -swing])),
                        |p| p.line([x, 12.0], [x, 73.0], colour.clone(), width),
                    );
                    p.group(
                        Group::default().rotate([x, 134.0], live(channel::SWING, [0.0, swing])),
                        |p| p.line([x, 73.0], [x, 134.0], colour.clone(), width),
                    );
                    p.line([x, 134.0], [x + 10.0, 154.0], colour.clone(), width);
                    p.circle(
                        [x, 11.0],
                        2.4,
                        fill_and_stroke(role("well.default"), active(on), 0.0),
                    );
                    p.circle(
                        [x + 10.0, 155.0],
                        2.0,
                        fill_and_stroke(role("well.default"), active(on), 0.0),
                    );
                });
            });
        }
    }

    // Key frame, balance rail and the key with its capstan.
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

    // Wippen about its front flange, carrying the jack.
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

    // Hammer rail with its felt.
    let (min, max) = rect(223.0, 54.0, 8.0, 11.0);
    painter.rectangle(
        min,
        max,
        0.0,
        fill_and_stroke(role("surface.4"), dim.clone(), 1.0),
    );

    // Damper: lever on the wippen's spoon; a narrow wooden head with a green felt at the wire,
    // a red felt and the white damper felt at the string. It moves off the string.
    let off = live(channel::OFF, [0.0, -m::DAMPER_OFF]);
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
        p.group(Group::default().translate(off.clone(), 0.0), |p| {
            p.path(
                vec![[266.0, 85.0], [266.0, 71.0], [281.0, 71.0]],
                colour.clone(),
                2.0,
            );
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
        });
        p.circle(
            [260.0, 89.0],
            3.0,
            fill_and_stroke(role("well.default"), colour, 0.0),
        );
    });

    // Hammer: butt, shank and the head in section. The molding runs as a tongue into a
    // teardrop of felt whose round crown meets the strings.
    let hard = v("hardness");
    let dense = m::HEAD_OPACITY[0] + (m::HEAD_OPACITY[1] - m::HEAD_OPACITY[0]) * hard;
    let [short, long] = m::FELT_ARC;
    let reach = short + (long - short) * v("felt");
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
                let crown = [282.2, 31.0];
                let mut drop = vec![[257.8, 31.0]];
                drop.extend(quad([257.8, 31.0], [266.5, 24.2], [275.7, 20.2], 6));
                let start = (20.2_f32 - 31.0).atan2(275.7 - 282.2);
                drop.extend(arc(crown, [12.6; 2], start, -start, 24).into_iter().skip(1));
                drop.extend(quad([275.7, 41.8], [266.5, 37.8], [257.8, 31.0], 6));
                drop.pop();
                // Hardness: a denser head is more opaque; its outline stays readable.
                p.polygon(
                    drop,
                    fill_and_stroke(Materials::felt().opacity(dense), head.clone(), 1.3),
                );
                // Felt: the felt line around the crown grows with it.
                p.path(
                    arc(crown, [m::FELT_RADIUS; 2], -reach, reach, 16),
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
                p.circle(
                    m::HAMMER_PIVOT,
                    5.0,
                    fill_and_stroke(role("well.default"), head, 0.0),
                );
            });
        },
    );

    // Part labels with leader lines; the drawing and its labels select the part.
    let names = ["hammer", "strings", "mute", "soundboard"];
    let leaders: [(Point, Point, [f32; 4]); 4] = [
        (
            turned([240.0, 31.0], m::HAMMER_PIVOT, action::REST),
            [146.0, 28.0],
            [226.0, 14.0, 36.0, 90.0],
        ),
        ([303.0, 26.0], [404.0, 24.0], [293.0, 8.0, 23.0, 150.0]),
        ([291.0, 71.0], [404.0, 75.0], [262.0, 56.0, 34.0, 36.0]),
        ([354.0, 123.0], [414.0, 130.0], [318.0, 2.0, 44.0, 160.0]),
    ];
    for part in [3, 1, 0, 2] {
        let (from, to, hit) = leaders[part];
        let width = m::LABEL_WIDTH[part];
        let part = part as u8;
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
        painter.group(leader, |p| {
            draw_part_states(p, part, |p, on| {
                let colour = if on { ink() } else { dim.clone() };
                p.push(komponist_device_sdk::display::Shape::Path {
                    points: vec![from, to],
                    closed: false,
                    style: dashed(colour, 1.0, 2.0),
                });
            });
        });
        let hit_group = if follows {
            Group::default().translate(off.clone(), 0.0)
        } else {
            Group::default()
        };
        let [hx, hy, hw, hh] = hit;
        painter.group(hit_group, |p| {
            p.target(
                format!("part-{part}"),
                corners(hx, hy, hw, hh),
                names[part as usize],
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
            names[part as usize],
            &target,
            Selected::When(selected(part)),
            part_look,
        );
        painter.target(
            target,
            corners(label[0], label[1], label[2], label[3]),
            names[part as usize],
            select(),
        );
    }
}
