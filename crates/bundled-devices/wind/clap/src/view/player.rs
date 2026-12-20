use super::*;

pub(super) fn paint(p: &mut Painter, threshold: f32, breath: f32, manual: bool, wire: u32) {
    label(p, [PAD, 17.], "breath", Alignment::Left, dim());
    let width = f32::from(PLAYER[0]) - 2. * PAD;
    let y = FLOOR - HEIGHT * threshold;
    dashed(p, vec![[PAD, y], [PAD + width, y]], edge());
    label(
        p,
        [PAD + width, y - 8.],
        "threshold",
        Alignment::Right,
        dim(),
    );
    p.line([PAD, FLOOR], [PAD + width, FLOOR], edge(), 1.);
    history(p, width);
    if manual {
        let y = FLOOR - HEIGHT * breath;
        p.line([PAD, y], [PAD + width, y], ink(), 1.);
        p.circle([PAD, y], 3., Style::fill(ink()));
        number(p, [307., 17.], format!("{:.0} %", 100. * breath));
        p.target(
            "breath",
            box_at(PAD, FLOOR - HEIGHT, width, HEIGHT),
            "breath",
            Action::Drag {
                x: None,
                y: Some(Axis {
                    param_id: wire,
                    per_unit: -1. / HEIGHT,
                }),
            },
        );
    }
}

// Each tap is four sample periods apart. The three prior UI frames fill
// the interval between taps. Live transforms interpolate adjacent heights
// without asking the audio thread to construct a display list.
fn sample(index: u8, points: Vec<Point>) -> Value {
    Value::Curve {
        channel: format!("air{}", index / 4),
        history: 3 - index % 4,
        relative_to: None,
        points,
    }
}
fn offset(index: u8, weight: f32) -> Value {
    let peak = -HEIGHT * weight;
    sample(index, vec![[1., 0.], [2., peak], [3., 0.], [4., peak]])
}
fn history(p: &mut Painter, width: f32) {
    let step = width / 32.;
    for i in 0..32 {
        let x = PAD + step * f32::from(i);
        let value = sample(i, vec![[0., 0.], [4., 4.]]);
        for (min, max, opacity) in [(1., 2.5, 0.6), (2.5, 4.5, 0.95)] {
            visible(
                p,
                Condition::Range {
                    value: value.clone(),
                    min,
                    max,
                },
                |p| p.line([x, 121.], [x + step, 121.], ink().opacity(opacity), 4.),
            );
        }
    }
    p.group(
        Group::default().clip([PAD, FLOOR - HEIGHT - 1.], [PAD + width, FLOOR - 1.]),
        |p| {
            for i in 0..32 {
                let x = PAD + step * f32::from(i);
                let strip = step / 3.;
                for j in 0..3 {
                    let t = j as f32 / 3.;
                    let left = x + step * t;
                    p.group(Group::default().translate(0., offset(i, 1. - t)), |p| {
                        p.group(
                            Group::default().translate(0., offset((i + 1).min(31), t)),
                            |p| {
                                p.rectangle(
                                    [left, FLOOR],
                                    [left + strip, FLOOR + HEIGHT],
                                    0.,
                                    Style::fill(ink().opacity(0.16)),
                                );
                                p.line([left, FLOOR], [left + strip, FLOOR], ink(), 1.5);
                            },
                        );
                    });
                }
            }
        },
    );
}
