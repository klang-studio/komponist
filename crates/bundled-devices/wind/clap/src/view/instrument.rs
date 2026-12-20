use super::*;
use std::f32::consts::PI;

fn note(n: u8) -> String {
    let name = [
        "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
    ][usize::from(n % 12)];
    format!("{name}{}", i16::from(n / 12) - 1)
}
fn part(p: &mut Painter, i: u8, x: f32, end: f32, y: f32, name: &str) {
    let key = format!("part{i}");
    let center = [(x + end) * 0.5, y];
    label(p, center, name, Alignment::Center, dim());
    visible(
        p,
        Condition::Any(vec![
            Condition::Selected {
                selector: "part".into(),
                option: i,
            },
            Condition::Hovered {
                target: key.clone(),
            },
        ]),
        |p| {
            label(p, center, name, Alignment::Center, ink());
            p.line([x + 4., y + 10.], [end - 4., y + 10.], ink(), 1.);
        },
    );
    p.target(
        &key,
        box_at(x, 48., end - x, 130.),
        &key,
        Action::Select {
            selector: "part".into(),
            option: i,
        },
    );
}
pub(super) fn paint(p: &mut Painter, get: &impl Fn(&str) -> f32, low: u8, high: u8) {
    let brass = get("model") > 0.;
    let y = BORE_Y;
    let end = if brass {
        414. - (get("br_size") - 20.) * 2.
    } else {
        413. - (get("ww_size") - 32.) * 3.
    };
    label(p, [PAD, 15.], "range", Alignment::Left, dim());
    number(p, [66., 15.], format!("{}–{}", note(low), note(high)));
    visible(p, range("voices", 0.5, 13.), |p| {
        for n in low.saturating_sub(3)..=high.saturating_add(3) {
            let pitch = f32::from(n);
            visible(p, range("note", pitch - 0.5, pitch + 0.5), |p| {
                number(p, [PAD, 31.], note(n))
            });
        }
        label(
            p,
            [53., 31.],
            if brass { "harmonic" } else { "register" },
            Alignment::Left,
            dim(),
        );
        label(
            p,
            [149., 31.],
            if !brass {
                "holes"
            } else if get("valves") == 2. {
                "slide"
            } else {
                "part3"
            },
            Alignment::Left,
            dim(),
        );
        for n in 1..=24 {
            let mode = n as f32;
            visible(p, range("register", mode - 0.5, mode + 0.5), |p| {
                number(p, [119., 31.], n.to_string());
                let points = (0..=96)
                    .map(|i| {
                        let t = i as f32 / 96.;
                        [START + (end - START) * t, y + 8. * (t * PI * mode).sin()]
                    })
                    .collect();
                p.group(
                    Group::default().scale([START, y], 1., live("wave", 0., 1.)),
                    |p| p.path(points, ink(), 1.5),
                );
            });
        }
    });
    if get("voices") > 0. {
        for i in 0..get("polyphony") as usize {
            let at = [292. + 10. * i as f32, 16.];
            p.circle(at, 3., Style::stroke(edge(), 1.));
            visible(p, range("voices", i as f32 + 0.5, 13.), |p| {
                p.circle(at, 3., Style::fill(ink()))
            });
        }
    }
    if brass {
        metal(p, get, end);
    } else {
        wood(p, get, end);
    }
    let x = MIC + get("distance") * 12.;
    let top = 62. + get("axis") * 28.;
    p.rectangle(
        [x - 4., top],
        [x + 4., top + 18.],
        radius::M,
        Style::stroke(edge(), 1.4),
    );
    p.line([x, top + 18.], [x, 110.], edge(), 1.);
    p.line([x - 7., 110.], [x + 7., 110.], edge(), 1.);
    for r in [12., 17., 22.] {
        p.path(
            (-8..=8)
                .map(|i| {
                    let a = i as f32 * 0.11;
                    [x - r * a.cos(), top + 9. + r * a.sin()]
                })
                .collect(),
            edge().opacity(0.2 + 0.7 * get("room")),
            1.,
        );
    }
    part(p, 6, 423., 474., 123., "part6");
}
fn wood(p: &mut Painter, get: &impl Fn(&str) -> f32, end: f32) {
    let y = BORE_Y;
    let taper = get("ww_taper");
    let width = 6. + 9. * get("ww_width");
    let half = |t: f32| width * (1. + t * taper * 0.7) + t.powi(15) * 20. * taper.powi(3);
    for sign in [-1., 1.] {
        p.path(
            (0..=48)
                .map(|i| {
                    let t = i as f32 / 48.;
                    [START + t * (end - START), y + sign * half(t)]
                })
                .collect(),
            edge(),
            1.4,
        );
    }
    for (x, h) in [(START, width), (end, half(1.))] {
        p.line([x, y - h], [x, y + h], edge(), 1.);
    }
    let exciter = get("ww_exciter") as usize;
    if exciter == 2 {
        let tip = 22. + get("jet_length") * 32.;
        p.path(
            vec![
                [PAD, y + width],
                [START, y + width],
                [START, y - width],
                [tip, y - width],
                [tip + 7., y - 2.],
            ],
            dim(),
            1.5,
        );
        p.group(Group::default().translate(0., live("wave", 0., 4.)), |p| {
            for i in 0..3 {
                let h = y - 14. + i as f32 * 3.;
                p.line(
                    [PAD, h],
                    [tip + 14., h + get("jet_offset") * 12.],
                    ink(),
                    1.,
                );
            }
        });
    } else {
        for sign in [-1., 1.] {
            let tip = if exciter == 0 && sign < 0. {
                9.
            } else {
                1. + get("ww_opening") * 6.
            };
            let reed = exciter == 1 || sign > 0.;
            let wave = if reed { sign * 2. } else { 0. };
            p.group(
                Group::default().translate(0., live("wave", 0., wave)),
                |p| {
                    p.path(
                        vec![
                            [PAD, y + sign * tip],
                            [35., y + sign * (tip + width) * 0.5],
                            [START, y + sign * width],
                        ],
                        if reed { ink() } else { dim() },
                        if reed { 1.5 + get("ww_reed") } else { 1. },
                    );
                },
            );
        }
        p.rectangle(
            [49., y - width - 3.],
            [57., y + width + 3.],
            radius::S,
            Style::stroke(edge(), 1.),
        );
    }
    let h = y - width - 10.;
    p.rectangle(
        [113., h],
        [126., h + 5.],
        radius::S,
        Style::stroke(edge(), 1.),
    );
    visible(p, range("register", 1.5, 33.), |p| {
        p.rectangle([113., h], [126., h + 5.], radius::S, Style::fill(ink()))
    });
    for i in 0..8 {
        let t = 0.36 + i as f32 * 0.072;
        let at = [START + t * (end - START), y - half(t)];
        p.circle(at, 5., Style::fill(well()));
        p.circle(at, 5., Style::stroke(dim(), 1.));
        visible(p, range("key0", i as f32 + 0.5, 9.), |p| {
            p.circle(at, 4., Style::fill(ink()));
            p.circle([214. + i as f32 * 8., 31.], 2.5, Style::fill(ink()));
        });
    }
    part(p, 0, 2., START, 143., ["reed", "double", "jet"][exciter]);
    part(p, 1, START, end, 150., "part1");
}
fn metal(p: &mut Painter, get: &impl Fn(&str) -> f32, end: f32) {
    let y = BORE_Y;
    let flare = end - 106.;
    let cup = 7. + 10. * get("cup");
    let bell = 23. + 19. * get("bell");
    let profile = get("profile") * 8.;
    let rim = 3. + profile + bell;
    for sign in [-1., 1.] {
        p.group(
            Group::default().translate(0., live("wave", 0., sign * 2.)),
            |p| {
                let at = [14., y + sign * (4. + 4. * get("lips"))];
                p.circle(at, 4. + get("lips") * 2., Style::fill(ink().opacity(0.35)));
                p.circle(at, 4. + get("lips") * 2., Style::stroke(ink(), 1.));
            },
        );
        p.path(
            vec![
                [23., y],
                [23., y + sign * cup],
                [35., y + sign * cup * 0.72],
                [57., y + sign * 3.],
            ],
            edge(),
            1.5,
        );
        p.path(
            (0..=72)
                .map(|i| {
                    let t = i as f32 / 72.;
                    let x = 57. + t * (end - 57.);
                    let r = 3. + t * profile + bell * ((x - flare) / 106.).max(0.).powi(3);
                    [x, y + sign * r]
                })
                .collect(),
            edge(),
            1.4,
        );
    }
    p.line([end, y - rim], [end, y + rim], ink(), 2.);
    let slide = get("valves") == 2.;
    if slide {
        for sign in [-1., 1.] {
            p.line([101., y + sign * 13.], [184., y + sign * 13.], edge(), 3.);
        }
        p.group(Group::default().translate(live("key0", 0., 10.), 0.), |p| {
            p.path(
                vec![
                    [114., y - 13.],
                    [164., y - 13.],
                    [173., y - 7.],
                    [173., y + 7.],
                    [164., y + 13.],
                    [114., y + 13.],
                ],
                ink(),
                2.,
            );
        });
        for i in 0..=6 {
            visible(p, range("key0", i as f32 - 0.5, i as f32 + 0.5), |p| {
                number(p, [216., 31.], (i + 1).to_string())
            });
        }
    } else {
        for i in 0..(3 + get("valves") as usize) {
            let x = 119. + 23. * i as f32;
            let key = format!("key{i}");
            number(p, [x - 3., 58.], (i + 1).to_string());
            p.group(Group::default().translate(0., live(&key, 0., 9.)), |p| {
                p.line([x, 72.], [x, 135. + i as f32 * 2.], edge(), 5.);
                p.rectangle([x - 7., 69.], [x + 7., 74.], radius::S, Style::fill(dim()));
            });
            p.rectangle(
                [x - 6., 78.],
                [x + 6., 128.],
                radius::S,
                Style::fill(role("surface.1")),
            );
            p.rectangle(
                [x - 6., 78.],
                [x + 6., 128.],
                radius::S,
                Style::stroke(edge(), 1.),
            );
            visible(p, range(&key, 0.5, 1.1), |p| {
                p.rectangle(
                    [x - 6., 78.],
                    [x + 6., 128.],
                    radius::S,
                    Style::stroke(ink(), 1.5),
                );
                number(p, [214. + 12. * i as f32, 31.], (i + 1).to_string());
            });
        }
    }
    let mute = get("mute") as usize;
    if mute > 0 {
        let r = [0., 9., 16., 12., 22.][mute];
        let x = end + get("opening") * 12.;
        let inset = [0., 33., 24., 16., 4.][mute];
        p.polygon(
            vec![
                [x - inset, y - 4.],
                [x, y - r],
                [x + 5., y - r],
                [x + 5., y + r],
                [x, y + r],
                [x - inset, y + 4.],
            ],
            Style::fill(dim()),
        );
    }
    if get("stop") > 0. {
        let x = end - 30. * get("stop");
        for i in 0..4 {
            let h = y + 4. * i as f32;
            p.line([x + i as f32 * 2., h], [end + 9., h + 9.], ink(), 3.);
        }
    }
    part(p, 2, 2., 78., 139., "part2");
    part(p, 3, 78., 229., 161., if slide { "slide" } else { "part3" });
    part(p, 4, 229., flare + 45., 78., "part4");
    part(p, 5, flare + 45., 423., 161., "part5");
}
