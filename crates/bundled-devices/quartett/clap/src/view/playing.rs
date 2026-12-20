//! Plan view. The open length runs from the nut to the bridge. Shorten it
//! by 2^(-n/12) for a stop, or touch it at 1/n for the nth partial.
use super::*;
pub(super) const NOTES: [[&str; 4]; 4] = [
    ["G", "D", "A", "E"],
    ["C", "G", "D", "A"],
    ["C", "G", "D", "A"],
    ["E", "A", "D", "G"],
];
const Y: [f32; 4] = [133., 122., 111., 100.];

pub(super) fn paint(p: &mut Painter, a: &Patch) {
    plate(p, a, false);
    // Scroll and peg box, tapered fingerboard and tailpiece.
    let scroll = [55., 118.];
    p.rectangle(
        [54., 110.],
        [NUT, 126.],
        radius::S,
        Style::fill(role("surface.3")),
    );
    for i in 0..4 {
        let x = 65. + 8. * i as f32;
        p.line(
            [x, 118.],
            [x, if i % 2 == 0 { 103. } else { 133. }],
            edge(),
            2.,
        );
    }
    p.circle(scroll, 10., Style::fill(role("surface.2")));
    p.path(
        (0..40)
            .map(|i| {
                let r = i as f32 / 4.;
                [scroll[0] + r * r.cos(), scroll[1] + r * r.sin()]
            })
            .collect(),
        dim(),
        1.,
    );
    p.polygon(
        vec![[NUT, 103.], [268., 96.], [268., 138.], [NUT, 131.]],
        Style::fill(role("surface.0")),
    );
    p.polygon(
        vec![[363., 101.], [441., 112.], [441., 123.], [363., 133.]],
        Style::fill(well()),
    );
    for (i, y) in Y.into_iter().enumerate() {
        string(p, a, i, y);
    }
    for (x, h) in [(NUT, 18.), (BRIDGE, 23.)] {
        p.line([x, AXIS - h], [x, AXIS + h], role("text.1"), 3.);
    }
    hand(p);
    for (i, y) in Y.into_iter().enumerate() {
        finger(p, i, y);
    }
    label(
        p,
        [12., 151.],
        &format!("scale{}", a.index),
        Alignment::Left,
        dim(),
    );
    bow(p, a);
    inset(p, a);
    for i in 0..crate::ART.len() {
        let mut choices = vec![range("art", i as f32 + 0.5, i as f32 + 1.5)];
        if a.art == i {
            choices.push(range("art", 0., 0.5));
        }
        visible(p, Condition::Any(choices), |p| {
            p.label(
                [12., 186.],
                format!("art{i}"),
                Alignment::Left,
                TextStyle::Small,
                ink(),
            );
            p.target(
                format!("status{i}"),
                box_at(10., 178., 78., 16.),
                format!("status{i}"),
                Action::Describe { reading: None },
            );
        });
    }
}
fn stop(n: f32) -> f32 {
    let remaining = 2f32.powf(-n.abs() / 12.);
    if n < 0. { remaining } else { 1. - remaining }
}
fn position(channel: &str, f: impl Fn(f32) -> f32) -> Value {
    curve(
        channel,
        // Include the eighth harmonic, a full octave of bend and vibrato.
        // Two-semitone sampling stays within the 64-point contract.
        (-54..=54)
            .step_by(2)
            .map(|n| [n as f32, f(stop(n as f32))])
            .collect(),
    )
}
fn hand(p: &mut Painter) {
    let pos = curve(
        "hand",
        (0..=24)
            .map(|i| [i as f32, LENGTH * stop(i.max(1) as f32)])
            .collect(),
    );
    p.group(Group::default().translate(pos, 0.), |p| {
        p.line([NUT, 92.], [NUT + 52., 92.], dim(), 2.);
        for n in 1..=15 {
            let lo = if n == 1 { 0. } else { (2 * n - 2) as f32 };
            visible(p, range("hand", lo, (2 * n) as f32), |p| {
                label(p, [NUT, 83.], &format!("hand{n}"), Alignment::Left, dim())
            });
        }
    });
}
fn string(p: &mut Painter, a: &Patch, i: usize, y: f32) {
    let name = NOTES[a.index][i];
    let level = format!("level{i}");
    let pitch = format!("pitch{i}");
    let color = ink().opacity(brightness(i));
    p.value([26., y], name, Alignment::Center, TextStyle::Small, dim());
    p.value(
        [26., y],
        name,
        Alignment::Center,
        TextStyle::Small,
        color.clone(),
    );
    let path = vec![[NUT, y], [BRIDGE, y], [434., AXIS + (y - AXIS) * 0.25]];
    p.path(path.clone(), dim().opacity(0.52), 1.);
    p.path(path, color.clone(), 1.7);
    // Vibration is drawn in slow motion. Scale from the bridge, keeping both ends fixed.
    p.group(
        Group::default().scale(
            [BRIDGE, y],
            position(&pitch, |s| 1. - s),
            live("wave", 0., 1.),
        ),
        |p| {
            p.group(
                Group::default().scale([BRIDGE, y], 1., brightness(i)),
                |p| {
                    p.path(
                        (0..=20)
                            .map(|step| {
                                let u = step as f32 / 20.;
                                [NUT + LENGTH * u, y + 3. * (std::f32::consts::PI * u).sin()]
                            })
                            .collect(),
                        color,
                        1.,
                    );
                },
            );
        },
    );
    let position = curve(
        "hand",
        (0..=24).map(|n| [n as f32, (n / 2 + 1) as f32]).collect(),
    );
    p.target(
        format!("string{i}"),
        box_at(14., y - 5., BRIDGE - 14., 10.),
        format!("string-{}", name.to_lowercase()),
        Action::Describe {
            reading: Some(position),
        },
    );
    visible(p, range(&level, 0.01, 2.), |p| {
        p.value(
            [88. + 12. * i as f32, 186.],
            name,
            Alignment::Center,
            TextStyle::Small,
            ink(),
        );
    });
}
fn finger(p: &mut Painter, i: usize, y: f32) {
    let pitch = format!("pitch{i}");
    let group = Group::default()
        .when(range(&format!("level{i}"), 0.01, 2.))
        .translate(position(&pitch, |s| s * LENGTH), 0.);
    p.group(group, |p| {
        let describe = |p: &mut Painter, key: &str| {
            p.target(
                format!("f{i}-{key}"),
                box_at(NUT - 5., y - 5., 10., 10.),
                key,
                Action::Describe { reading: None },
            )
        };
        visible(p, range(&pitch, -54., -0.01), |p| {
            p.polygon(
                vec![[NUT - 6., y], [NUT, y - 5.], [NUT + 6., y], [NUT, y + 5.]],
                Style {
                    fill: Some(well()),
                    ..Style::stroke(ink(), 1.5)
                },
            );
            describe(p, "node");
        });
        visible(p, range(&pitch, -0.01, 0.005), |p| {
            p.circle(
                [NUT, y],
                4.5,
                Style {
                    fill: Some(well()),
                    ..Style::stroke(ink(), 1.7)
                },
            );
            describe(p, "open");
        });
        visible(p, range(&pitch, 0.005, 54.), |p| {
            p.circle(
                [NUT, y],
                5.3,
                Style {
                    fill: Some(ink()),
                    ..Style::stroke(well(), 1.)
                },
            );
            for (j, [min, max]) in [[-90., 1.5], [1.5, 3.5], [3.5, 5.5], [5.5, 54.]]
                .into_iter()
                .enumerate()
            {
                let value = Value::Curve {
                    channel: pitch.clone(),
                    relative_to: Some("hand".into()),
                    history: 0,
                    points: vec![[-90., -90.], [54., 54.]],
                };
                visible(p, Condition::Range { value, min, max }, |p| {
                    p.value(
                        [NUT, y],
                        (j + 1).to_string(),
                        Alignment::Center,
                        TextStyle::ValueXxs,
                        well(),
                    );
                    describe(p, &format!("digit{}", j + 1));
                });
            }
        });
    });
}
fn bow(p: &mut Painter, a: &Patch) {
    label(p, [12., 168.], "frog", Alignment::Left, dim());
    label(p, [145., 168.], "tip", Alignment::Left, dim());
    p.line([48., 168.], [139., 168.], edge(), 2.);
    let at = |width| curve("bow", vec![[0., 0.], [1., width]]);
    p.group(Group::default().translate(at(91.), 0.), |p| {
        p.circle([48., 168.], 4., Style::fill(ink()))
    });
    for (min, max, key) in [(0.001, 2., "down"), (-2., -0.001, "up")] {
        visible(p, range("speed", min, max), |p| {
            p.label([145., 186.], key, Alignment::Left, TextStyle::Small, ink())
        });
    }
    let beta = contact(a, a.dynamics);
    let offset = curve(
        "contact",
        vec![
            [0., -beta * LENGTH],
            [0.02, -0.02 * LENGTH],
            [0.3, -0.3 * LENGTH],
        ],
    );
    p.group(Group::default().translate(offset, 0.), |p| {
        let hair = Group::default()
            .translate(0., at(120.))
            .opacity(curve("speed", vec![[-0.05, 1.], [0., 0.33], [0.05, 1.]]));
        p.group(hair, |p| {
            p.line([BRIDGE - 4., -78.], [BRIDGE - 4., 135.], dim(), 2.);
            p.line(
                [BRIDGE + 1., -78.],
                [BRIDGE + 1., 135.],
                role("text.1"),
                1.4,
            );
            p.rectangle(
                [BRIDGE - 7., 128.],
                [BRIDGE + 4., 144.],
                radius::S,
                Style {
                    fill: Some(role("surface.4")),
                    ..Style::stroke(dim(), 1.)
                },
            );
        });
        let flash = Value::Live(Live {
            live: "direction".into(),
            since: vec![[0., 1.], [150., 0.]],
            map: None,
        });
        p.circle([BRIDGE, AXIS], 7., Style::fill(ink().opacity(flash)));
        for (min, max, sign) in [
            (
                0.001,
                2.,
                vec![[8., 96.], [8., 87.], [17., 87.], [17., 96.]],
            ),
            (-2., -0.001, vec![[8., 87.], [12.5, 96.], [17., 87.]]),
        ] {
            visible(p, range("speed", min, max), |p| {
                p.path(
                    sign.into_iter().map(|[x, y]| [BRIDGE + x, y]).collect(),
                    ink(),
                    1.6,
                );
                p.circle([BRIDGE, AXIS], 2.7, Style::fill(role("text.1")));
            });
        }
    });
}
fn contact(a: &Patch, d: f32) -> f32 {
    ((0.16 - 0.105 * d) * 2f32.powf(-1.4 * a.contact)).clamp(0.02, 0.3)
}
fn inset(p: &mut Painter, a: &Patch) {
    p.rectangle(
        [6., 5.],
        [151., 76.],
        radius::S,
        Style {
            fill: Some(well()),
            ..Style::stroke(role("line.2"), 1.)
        },
    );
    label(p, [12., 14.], "bow", Alignment::Left, dim());
    label(p, [12., 67.], "bridge", Alignment::Left, dim());
    label(p, [144., 67.], "board", Alignment::Right, dim());
    let x = |beta: f32| 18. + 122. * (beta / 0.02).ln() / 15f32.ln();
    let y = |b: f32| (57. - 5.4 * (b / 0.16).ln()).clamp(23., 58.);
    let v = |d: f32| (0.08 + 0.4 * d) * [1., 1., 0.9, 0.75][a.index];
    let b = |d: f32| v(d) * 2. / contact(a, d) * (0.55 + 0.2 * d) * 2f32.powf(0.9 * a.pressure);
    let speed = v(a.dynamics);
    // In log force the Schelleng limits translate together with log speed.
    // The sign is the bow direction. At rest show the authored working point.
    let by_speed = |f: &dyn Fn(f32) -> f32| {
        curve(
            "speed",
            (-20..=20)
                .map(|i: i32| {
                    let s = i as f32 * 0.03;
                    [s, f(if i == 0 { speed } else { s.abs() })]
                })
                .collect(),
        )
    };
    let offset = by_speed(&|s| -5.4 * (s / speed).ln());
    p.group(Group::default().translate(0., offset), |p| {
        let mut region = Vec::new();
        for ratio in [0.9, 0.22] {
            let line: Vec<_> = (0..=16)
                .map(|i| {
                    let beta = 0.02 * 15f32.powf(i as f32 / 16.);
                    [x(beta), y(speed * 2. / beta * ratio)]
                })
                .collect();
            p.path(line.clone(), ink().opacity(0.55), 1.);
            if region.is_empty() {
                region = line;
            } else {
                region.extend(line.into_iter().rev());
            }
        }
        p.polygon(region, Style::fill(ink().opacity(0.16)));
    });
    dashed(
        p,
        (0..=20)
            .map(|i| {
                let d = i as f32 / 20.;
                [x(contact(a, d)), y(b(d))]
            })
            .collect(),
        dim(),
    );
    for (d, s) in [(0., "pp"), (1., "ff")] {
        p.value(
            [x(contact(a, d)), y(b(d)) + if d == 0. { 5. } else { -5. }],
            s,
            Alignment::Center,
            TextStyle::ValueXxs,
            dim(),
        );
    }
    let ratio = by_speed(&|s| {
        let d = ((s - v(0.)) / (v(1.) - v(0.))).clamp(0., 1.);
        b(d) * contact(a, d) / (2. * v(d))
    });
    for (min, max, name) in [
        (0., 0.35, "surface"),
        (0.35, 0.9, "helmholtz"),
        (0.9, 2., "crunch"),
    ] {
        visible(
            p,
            Condition::Range {
                value: ratio.clone(),
                min,
                max,
            },
            |p| label(p, [145., 14.], name, Alignment::Right, ink()),
        );
    }
    for history in (0..=3).rev() {
        let map = |name: &str, rest: f32, f: &dyn Fn(f32) -> f32| {
            let mut points = vec![[0., rest]];
            for i in 0..=28 {
                let n = 0.001 * 1.5f32.powi(i);
                points.push([n, f(n)]);
            }
            Value::Curve {
                channel: name.into(),
                relative_to: None,
                history,
                points,
            }
        };
        let group = Group::default().translate(
            map("contact", x(contact(a, a.dynamics)), &|n| {
                x(n.clamp(0.02, 0.3))
            }),
            map("force", y(b(a.dynamics)), &y),
        );
        p.group(group, |p| {
            p.circle(
                [0., 0.],
                3.4 - history as f32 * 0.55,
                Style::fill(ink().opacity(1. - 0.27 * history as f32)),
            )
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bends_move_high_stops_and_harmonic_nodes() {
        let map = position("pitch", |x| x);
        for n in [26., 36., -38., -48.] {
            assert!((map.resolve(|_| unreachable!(), |_, _| n) - stop(n)).abs() < 1e-6);
        }
    }
}
