//! The electric action of the Tine and Reed models (Forte mechanism proposal, internal notes):
//! hammer, tine or reed, damper and pickup, each part a target that selects it, and the pickup
//! a handle that moves it.

use komponist_device_sdk::display::{Action, Axis, Condition, Group, Painter, Point, Style};
use komponist_forte::motion::channel;
use komponist_tokens::radius;

use super::metrics::{self, tine_coil};
use super::{
    PART, Selected, Values, active, both, button, corners, dashed, hovered, ink, live, not,
    part_fill, part_look, parted, quad, role, selected,
};

/// How far the tine (15) or reed (7) end swings at most.
const TINE_FLEX: f32 = 15.0;
const REED_FLEX: f32 = 7.0;
/// How much of the tine's swing its head follows.
const TINE_HEAD: f32 = 0.58;

/// A filled outline whose last edge it shares with a neighbour: filled, outlined open.
fn attached(painter: &mut Painter, points: Vec<Point>, fill: super::Paint, stroke: super::Paint) {
    painter.polygon(points.clone(), Style::fill(fill));
    painter.path(points, stroke, 0.0);
}

fn rect(painter: &mut Painter, [x, y, w, h]: [f32; 4], radius: f32, style: Style) {
    painter.rectangle([x, y], [x + w, y + h], radius, style);
}

pub(super) fn paint(painter: &mut Painter, values: &Values<'_>) {
    let reed = values.model() == 1;
    let v = |id| values.get(id);
    let hard = v("hardness");
    let rest = 128.0 - 8.0 * hard;
    let strike = if reed { 102.0 } else { 101.0 };
    let throw = strike - rest;
    let heel = rest + 31.0;
    let damping = v("damper");
    // At rest the felt touches the underside of the tine (2.5 wide) or reed (5 wide).
    let damper = 99.0 + 0.5 * if reed { 5.0 } else { 2.5 };
    let drop = 14.0 + 6.0 * damping;
    // Keep the release cue on the stem, clear of the lower Reed plate.
    let stem_end = damper + 17.0 + 10.0 * v("release");
    let gap = v("distance");
    let location = v("position");
    let (x, y) = if reed {
        (365.0 + 28.0 * location, 99.0)
    } else {
        (356.0 + 44.0 * gap, 87.0 + 24.0 * location)
    };
    let space = 14.0 + 18.0 * gap;
    let lower_plate = y + space + 4.0;
    let magnet = [x, y - 17.0, 54.0, 34.0];
    let steel = role("text.3");

    // Leader pins from the part labels; the hammer's and the damper's follow their part.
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
            parted(p, part, |p, on| {
                let colour = if on { ink() } else { role("text.4") };
                p.push(komponist_device_sdk::display::Shape::Path {
                    points: points.clone(),
                    closed: false,
                    style: dashed(colour, 1.0, 2.0),
                });
            });
        });
    }

    // Mount, slotted fixing screw and the two feet.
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
        both(role("surface.3"), steel.clone(), 0.0),
    );
    rect(
        painter,
        [41.0, 83.0, 26.0, 26.0],
        0.0,
        both(role("surface.3"), steel.clone(), 0.0),
    );
    for xx in [28.0, 82.0] {
        painter.line([xx, 127.0], [xx, 132.0], steel.clone(), 0.0);
    }
    painter.circle(
        [54.0, 97.0],
        9.0,
        both(role("surface.0"), steel.clone(), 1.0),
    );
    painter.line([49.0, 101.0], [59.0, 93.0], steel.clone(), 0.0);

    if !reed {
        // The tine's bar: two convex fills under one uninterrupted contour.
        parted(painter, 1, |p, on| {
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
        painter.line([63.0, 59.0], [283.0, 59.0], steel.clone(), 0.0);
    }

    // The resonance curves glow with the sound.
    let start = if reed { 72.0 } else { 99.0 };
    let extent = if reed {
        6.0 + 3.5 * v("resonance")
    } else {
        11.0 + 9.0 * v("resonance")
    };
    let curve = |dy: f32| -> Vec<Point> {
        let mut points = vec![[start, 99.0]];
        points.extend(quad([start, 99.0], [240.0, 99.0], [345.0, 99.0 + dy], 48));
        points
    };
    let base = 0.07 + 0.22 * v("decay");
    for side in [-1.0_f32, -0.6, 0.6, 1.0] {
        let weight = if side.abs() == 1.0 {
            0.4 + 0.6 * v("resonance")
        } else {
            1.0
        };
        let glow = live(channel::GLOW, [base * weight, (base + 0.32) * weight]);
        painter.path(curve(extent * side), ink().opacity(glow), 1.0);
    }

    // The tine or reed swings from its root; its head and glint ride on it.
    let amplitude = if reed { REED_FLEX } else { TINE_FLEX };
    let degrees = (amplitude / (345.0 - start)).atan().to_degrees();
    painter.group(
        Group::default().rotate([start, 99.0], live(channel::FLEX, [0.0, degrees])),
        |p| p.path(curve(0.0), ink(), if reed { 5.0 } else { 2.5 }),
    );
    let glint = |p: &mut Painter, left: f32, right: f32, top: f32| {
        p.line(
            [left, top],
            [right, top],
            role("text.1").opacity(v("brightness")),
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
                parted(p, 1, |p, on| {
                    rect(
                        p,
                        [318.0, 92.0, 27.0, 14.0],
                        radius::S,
                        both(part_fill(on), active(on), 0.0),
                    );
                });
                glint(p, 321.0, 342.0, 94.0);
            } else {
                parted(p, 1, |p, on| {
                    rect(
                        p,
                        [289.0, 94.0, 17.0, 10.0],
                        radius::S,
                        both(part_fill(on), active(on), 0.0),
                    );
                    for xx in [293.0, 297.0, 301.0] {
                        p.line([xx, 94.0], [xx, 104.0], active(on), 0.0);
                    }
                });
                glint(p, 292.0, 303.0, 96.0);
            }
        },
    );

    // Hammer: the shank turns about its pivot while the head rises with the throw.
    let turn = (throw / 89.0).atan().to_degrees();
    painter.group(
        Group::default().rotate([44.0, 159.0], live(channel::LIFT, [0.0, turn])),
        |p| {
            parted(p, 0, |p, on| {
                p.polygon(
                    vec![
                        [44.0, 155.0],
                        [133.0, rest + 15.0],
                        [133.0, rest + 22.0],
                        [44.0, 163.0],
                    ],
                    both(part_fill(on), active(on), 0.0),
                );
            });
        },
    );
    parted(painter, 0, |p, on| {
        p.circle(
            [44.0, 159.0],
            metrics::HANDLE,
            both(part_fill(on), active(on), 1.0),
        );
    });
    let wood = v("wood");
    painter.group(
        Group::default().translate(0.0, live(channel::LIFT, [0.0, throw])),
        |p| {
            // Soft felt has a deep rounded crown. Hard tips are flatter and denser.
            let seam = rest + 13.0 - 9.0 * hard;
            parted(p, 0, |p, on| {
                p.polygon(
                    vec![
                        [123.0, seam],
                        [143.0, seam],
                        [143.0, heel - 3.0],
                        [140.0, heel],
                        [126.0, heel],
                        [123.0, heel - 3.0],
                    ],
                    both(part_fill(on), active(on), 0.0),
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
                        let tip = [133.0 + side * 4.0 * hard, rest];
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
                let toward = 0.28 + 0.65 * hard;
                let fill = if on {
                    role("surface.3").mix(1.0 - 0.88 * (1.0 - toward))
                } else {
                    role("surface.3").blend("text.2", toward)
                };
                p.polygon(crown, both(fill, active(on), 0.0));
            });
            let base = heel - 3.0;
            let height = (base - seam - 1.0) * wood;
            if height > 0.0 {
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
        },
    );
    // The velocity cue between hammer and tine shows while the hammer rests below it.
    let shown = (rest - 114.0) / (rest - strike);
    let bend = (v("curve") - 0.5) * 12.0;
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
                    p.path(points, ink(), 0.8 + 1.5 * v("dynamics"));
                },
            );
            for xx in [129.0, 137.0] {
                p.line([xx, 110.0], [133.0, 105.0], ink(), 0.0);
            }
        },
    );

    // Damper: stem, felt holder and felt drop away from the tine as it opens.
    let half = 14.0 + 12.0 * damping;
    let felt = 2.0 + 5.0 * damping;
    let left = 224.0 - half;
    let right = 224.0 + half;
    let marks = (10.0 * v("noise")).round() as usize;
    painter.group(
        Group::default().translate(0.0, live(channel::DAMPER, [0.0, drop])),
        |p| {
            parted(p, 2, |p, on| {
                attached(
                    p,
                    vec![
                        [219.0, damper + 11.0],
                        [219.0, stem_end],
                        [229.0, stem_end],
                        [229.0, damper + 11.0],
                    ],
                    part_fill(on),
                    active(on),
                );
                p.polygon(
                    vec![
                        [left - 6.0, damper + 11.0],
                        [left, damper + felt],
                        [right, damper + felt],
                        [right + 6.0, damper + 11.0],
                    ],
                    both(part_fill(on), active(on), 0.0),
                );
                let pad = if on {
                    role("surface.3").mix(1.0 - 0.88 * 0.28)
                } else {
                    role("surface.3").blend("text.2", 0.72)
                };
                rect(
                    p,
                    [left, damper, half * 2.0, felt],
                    0.0,
                    both(pad, active(on), 0.0),
                );
                for i in 0..marks {
                    let mx = left + half * 2.0 * (i as f32 + 0.5) / marks as f32;
                    p.line(
                        [mx + 0.5, damper + 0.5],
                        [mx - 0.5, damper + felt - 0.5],
                        part_fill(on),
                        0.0,
                    );
                }
            });
        },
    );
    if reed {
        parted(painter, 3, |p, on| {
            for side in [-1.0, 1.0] {
                let cy = y + side * (space + 4.0);
                p.path(
                    vec![[x + 18.0, cy], [x + 32.0, cy], [x + 32.0, y]],
                    active(on),
                    0.0,
                );
            }
            p.line([x + 32.0, y], [x + 64.0, y], active(on), 0.0);
        });
    }

    // Part labels, and the parts themselves, select a part.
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
        [left - 6.0, 104.0, 2.0 * half + 12.0, 54.0],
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

    // The pickup: the tine's magnet or the reed's two plates, each a handle.
    let hot = |id: &str| {
        Condition::Any(vec![
            hovered(id),
            Condition::Dragged {
                target: id.to_owned(),
            },
        ])
    };
    let looks = |painter: &mut Painter,
                 id: &str,
                 draw: &dyn Fn(&mut Painter, super::Paint, super::Paint)| {
        for (is_hot, on) in [(true, true), (true, false), (false, true), (false, false)] {
            let when = Condition::All(vec![
                if is_hot { hot(id) } else { not(hot(id)) },
                if on { selected(3) } else { not(selected(3)) },
            ]);
            let (surface, outline) = if is_hot {
                let mix = if on { 1.0 - 0.88 * 0.58 } else { 0.42 };
                (role("surface.3").mix(mix), ink())
            } else {
                (part_fill(on), active(on))
            };
            painter.group(Group::default().when(when), |p| {
                draw(p, surface.clone(), outline.clone())
            });
        }
    };
    let distance = values.wire("distance");
    let position = values.wire("position");
    if reed {
        for (id, cy, side) in [
            ("upper-handle", y - space - 4.0, -1.0),
            ("lower-handle", lower_plate, 1.0),
        ] {
            let plate = [x - 86.0, cy - 4.0, 104.0, 8.0];
            looks(painter, id, &|p, surface, outline| {
                rect(p, plate, 0.0, both(surface, outline, 0.0));
            });
            painter.target(
                id,
                corners(plate[0], plate[1], plate[2], plate[3]),
                id,
                Action::Drag {
                    x: Some(Axis {
                        param_id: position,
                        per_unit: 1.0 / 28.0,
                    }),
                    y: Some(Axis {
                        param_id: distance,
                        per_unit: side / 18.0,
                    }),
                },
            );
        }
    } else {
        parted(painter, 3, |p, on| {
            p.line([x + 54.0, y], [x + 82.0, y], active(on), 0.0);
        });
        looks(painter, "handle", &|p, surface, outline| {
            // The magnetic pole tapers towards the free end of the tine.
            attached(
                p,
                vec![[x + 13.0, y + 6.0], [x, y], [x + 13.0, y - 6.0]],
                surface.clone(),
                outline.clone(),
            );
            attached(
                p,
                vec![
                    [x + 46.0, y - 3.0],
                    [x + 54.0, y - 3.0],
                    [x + 54.0, y + 3.0],
                    [x + 46.0, y + 3.0],
                ],
                surface.clone(),
                outline.clone(),
            );
            coil(p, [x + 29.5, y], surface, outline);
        });
        let [mx, my, mw, mh] = magnet;
        painter.target(
            "handle",
            corners(mx, my, mw, mh),
            "handle",
            Action::Drag {
                x: Some(Axis {
                    param_id: distance,
                    per_unit: 1.0 / 44.0,
                }),
                y: Some(Axis {
                    param_id: position,
                    per_unit: 1.0 / 24.0,
                }),
            },
        );
    }
}

/// The tine pickup's coil around `centre`: seven turns whose return disappears behind the core.
fn coil(painter: &mut Painter, centre: Point, surface: super::Paint, outline: super::Paint) {
    use tine_coil::*;
    let pitch = SPAN / (TURNS - 1) as f32;
    let straight = HALF_HEIGHT - BEND;
    let run = LEAN * BEND / (2.0 * straight);
    let rear = outline.clone().opacity(REAR_OPACITY);
    let mut fronts = Vec::with_capacity(TURNS);
    for j in 0..TURNS {
        let c = [centre[0] + pitch * j as f32 - SPAN * 0.5, centre[1]];
        let mut front = Vec::with_capacity(10);
        for side in [-1.0_f32, 1.0] {
            let at = |dx: f32, dy: f32| [c[0] + (LEAN * 0.5 + dx) * side, c[1] + dy * side];
            let bend = at(1.45, -HALF_HEIGHT);
            let control = at(run, -HALF_HEIGHT);
            let end = at(0.0, -straight);
            let back = at(2.95, -HALF_HEIGHT);
            let curve = |a: Point, b: Point, c: Point, t: f32| {
                komponist_device_sdk::display::quadratic(a, b, c, t)
            };
            let mut hidden = Vec::with_capacity(6);
            for step in 0..=4 {
                let t = step as f32 / 4.0;
                front.push(curve(
                    bend,
                    control,
                    end,
                    if side < 0.0 { t } else { 1.0 - t },
                ));
                hidden.push(curve(bend, back, at(2.65, -straight), t));
            }
            hidden.push(at(2.35, -CORE_HEIGHT * 0.5 + 1.0));
            painter.path(hidden, rear.clone(), 0.0);
        }
        fronts.push(front);
    }
    painter.rectangle(
        [centre[0] - CORE_WIDTH * 0.5, centre[1] - CORE_HEIGHT * 0.5],
        [centre[0] + CORE_WIDTH * 0.5, centre[1] + CORE_HEIGHT * 0.5],
        CORE_RADIUS,
        both(surface, outline.clone(), 0.0),
    );
    for front in fronts {
        painter.path(front, outline.clone(), WIRE_WIDTH);
    }
}
