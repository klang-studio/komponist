fn value(name: &str) -> Value {
    Value::Live(Live {
        live: name.into(),
        since: vec![],
        map: None,
    })
}
fn range(name: &str, min: f32, max: f32) -> Condition {
    Condition::Range {
        value: value(name),
        min,
        max,
    }
}
use super::*;
const DOT: f32 = 3.35;
const GRIP: f32 = 14.;
impl Scene<'_> {
    pub(super) fn neck(&self, p: &mut Painter) {
        let count = self.neck.courses();
        let last = (count - 1) as f32;
        let y = |c: f32| Y + (last * 0.5 - c) * GAP;
        let top = y(last) - 3.;
        let bottom = y(0.) + 3.;
        let end = if self.model == 1 { 24 } else { 20 };
        let stop = self.fret(end as f32);
        p.polygon(
            vec![
                [NUT, top],
                [10., top - 6.],
                [10., bottom + 6.],
                [NUT, bottom],
            ],
            Style::stroke(edge(), HAIR),
        );
        p.rectangle(
            [NUT, top],
            [stop, bottom],
            radius::S,
            Style::fill(Paint::role("surface.1")),
        );
        for i in 0..=end {
            let x = self.fret(i as f32);
            p.line(
                [x, top],
                [x, bottom],
                if i == 0 { dim() } else { edge() },
                if i == 0 { 2. } else { HAIR },
            );
            let cx = self.fret(i as f32 - 0.5);
            if [3, 5, 7, 9, 15, 17, 19, 21].contains(&i) {
                p.circle([cx, Y], 1.7, Style::fill(edge()));
            }
            if i == 12 || i == 24 {
                for v in [-GAP, GAP] {
                    p.circle([cx, Y + v], 1.7, Style::fill(edge()));
                }
            }
        }
        part(p, 1, rect(NUT + 6., top, stop - NUT - 6., bottom - top));
        let point = self.mm(self.get("point"));
        for (i, key) in self.neck.open_keys().iter().enumerate() {
            let h = y(i as f32);
            let sy = format!("s{i}");
            let name = format!("f{i}");
            let double = self.model == 0 && self.get("build") == 2.;
            let thickness = if i < 2 { 1.25 } else { 0.85 };
            p.line([NUT, h], [self.bridge, h], dim().opacity(0.75), thickness);
            if double {
                p.line([NUT, h + 2.], [self.bridge, h + 2.], edge(), HAIR);
            }
            p.circle([18. + (i % 2) as f32 * 9., h], 2., Style::fill(edge()));
            let pitch = Value::Curve {
                channel: name.clone(),
                history: 0,
                relative_to: None,
                points: vec![[1., 0.], [25., 24.]],
            };
            p.target(
                format!("string{i}"),
                rect(NUT, h - GAP / 2., stop - NUT, GAP),
                format!("note{}", key % 12),
                Action::Describe {
                    reading: Some(pitch),
                },
            );
            let offset = Value::Curve {
                channel: name.clone(),
                history: 0,
                relative_to: None,
                points: (0..=24)
                    .map(|j| [j as f32 + 1., self.fret(j as f32 - 0.5)])
                    .collect(),
            };
            p.group(
                Group::default()
                    .when(range(&name, 1., 26.))
                    .translate(offset, 0.),
                |p| {
                    p.circle([0., h], DOT + 0.5, Style::fill(well()));
                    p.circle([0., h], DOT, Style::fill(ink()));
                },
            );
            let amplitude = Value::Curve {
                channel: sy.clone(),
                history: 0,
                relative_to: None,
                points: vec![[0., 0.01], [0.001, 0.5], [0.04, 2.4]],
            };
            p.group(
                Group::default()
                    .when(range(&sy, 0.00001, 10.))
                    .scale([NUT, h], 1., amplitude),
                |p| {
                    for sign in [-1., 1.] {
                        p.path(
                            (0..=16)
                                .map(|k| {
                                    let a = k as f32 / 16.;
                                    [
                                        NUT + (self.bridge - NUT) * a,
                                        h + sign * (std::f32::consts::PI * a).sin(),
                                    ]
                                })
                                .collect(),
                            ink().opacity(0.8),
                            HAIR,
                        );
                    }
                },
            );
        }
        if self.model != 2 {
            let n = if self.get("capo_on") > 0. {
                self.get("capo")
            } else {
                0.
            };
            let x = if n == 0. {
                NUT - 8.
            } else {
                self.fret(n - 0.25)
            };
            p.rectangle(
                [x - 2., top - 5.],
                [x + 2., bottom + 5.],
                radius::S,
                Style::fill(if n > 0. { ink() } else { edge() }),
            );
            p.circle([x, top - 5.], 3.5, Style::fill(dim()));
            target(
                p,
                "capo",
                rect(x - GRIP / 2., top - 10., GRIP, bottom - top + 20.),
                "capo",
                Action::Drag {
                    x: Some(Axis {
                        param_id: self.wire("capo"),
                        per_unit: 1. / (self.fret(12.) - self.fret(1.)),
                    }),
                    y: None,
                },
            );
        }
        label(p, point, 49., &self.choice("pluck"), dim());
        part(p, 2, rect(point - 31., 38., 62., 20.));
        p.line([point, 65.], [point, bottom + 4.], dim(), HAIR);
        p.circle([point, 66.], 4.5, Style::fill(Paint::role("text.1")));
        let pos = Value::Curve {
            channel: "stroke".into(),
            history: 0,
            relative_to: None,
            points: vec![[1., y(0.)], [count as f32, y(last)]],
        };
        p.group(
            Group::default()
                .when(Condition::All(vec![
                    range("age", 0., 0.15),
                    range("stroke", 1., 7.),
                ]))
                .translate(0., pos),
            |p| p.circle([point, 0.], DOT, Style::fill(ink())),
        );
        target(
            p,
            "point",
            rect(point - GRIP / 2., 59., GRIP, bottom - 54.),
            "point",
            Action::Drag {
                x: Some(Axis {
                    param_id: self.wire("point"),
                    per_unit: -1. / (self.mm(20.) - self.mm(200.)),
                }),
                y: None,
            },
        );
    }
}
