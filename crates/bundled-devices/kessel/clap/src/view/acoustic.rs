//! Acoustic shells, clappers and cymbals drawn in cross-section.

use super::*;

pub(super) fn kit(p: &mut Painter, values: &Values<'_>) {
    let area = [93.0, 10.0, 292.0, 180.0];
    let border = Style {
        dash: Some([3.0, 3.0]),
        ..Style::stroke(role("surface.4"), 1.0)
    };
    box_at(p, area, border);
    for [x, y] in [[151.0, 25.0], [324.0, 25.0]] {
        box_at(
            p,
            [x - 8.0, y - 3.0, 16.0, 6.0],
            outlined(role("surface.2"), role("text.2"), 1.0),
        );
    }
    for (drum, variation, label_key, [x, y], radius) in [
        (Drum::Crash, 0, "crash", [151.0, 57.0], 31.0),
        (Drum::Ride, 0, "ride", [330.0, 79.0], 37.0),
        (Drum::Hats, 0, "hats", [134.0, 122.0], 23.0),
        (Drum::Snare, 0, "snare", [176.0, 157.0], 23.0),
        (Drum::Kick, 0, "kick", [240.0, 143.0], 28.0),
        (Drum::Toms, 0, "tom1", [208.0, 79.0], 17.0),
        (Drum::Toms, 1, "tom2", [264.0, 79.0], 17.0),
        (Drum::Toms, 2, "tom3", [307.0, 148.0], 24.0),
    ] {
        let model = drum.model(values);
        let rect = [x - radius, y - radius, 2.0 * radius, 2.0 * radius];
        let shape = |p: &mut Painter, style| {
            if model == 0 && drum != Drum::Kick {
                p.circle([x, y], radius, style);
            } else {
                box_at(p, rect, style);
            }
        };
        shape(p, outlined(role("surface.2"), role("text.2"), 1.0));
        glow(p, drum.energy(variation), |p| {
            shape(p, outlined(ink().opacity(0.18), ink(), 1.5))
        });
        if drum == Drum::Snare {
            glow(p, "clap", |p| shape(p, Style::stroke(ink(), 1.5)));
        }
        if model == 0 && drum != Drum::Kick {
            p.circle([x, y], radius - 4.0, Style::stroke(role("surface.4"), 1.0));
        }
        p.label(
            [x, y],
            label_key,
            Alignment::Center,
            TextStyle::Small,
            role("text.1"),
        );
        if model == 2 {
            label(p, [x, y - 12.0], "fm", ink());
        }
        let pad = Drum::ALL
            .iter()
            .position(|&part| part == drum)
            .expect("a pad") as u8;
        p.target(
            label_key,
            corners(rect),
            label_key,
            Action::SelectPad {
                pad,
                selection: (drum == Drum::Toms).then(|| {
                    komponist_device_sdk::display::PadSelection {
                        selector: "tom".into(),
                        option: variation as u8,
                    }
                }),
            },
        );
    }
}

pub(super) fn part(p: &mut Painter, v: &Values<'_>, voice: Voice) {
    let Voice {
        drum,
        prefix,
        energy,
        key,
    } = voice;
    if voice.clap() {
        hands(p, v, energy, key);
    } else if matches!(drum, Drum::Kick | Drum::Snare | Drum::Toms) {
        shell(p, v, drum, prefix, energy, key);
    } else {
        metal(p, v, drum, prefix, energy, key);
    }
}

fn shell(p: &mut Painter, v: &Values<'_>, drum: Drum, prefix: &str, energy: &str, note: u8) {
    let kick = drum == Drum::Kick;
    let [x, y, w, h] = match drum {
        Drum::Kick => [161.0, 56.0, 206.0, 104.0],
        Drum::Snare => [107.0, 88.0, 263.0, 49.0],
        _ => [139.0, 67.0, 209.0, 90.0],
    };
    box_at(
        p,
        [x, y, w, h],
        outlined(role("surface.2"), role("text.3"), 1.0),
    );
    for offset in [0.0, h] {
        p.line([x, y + offset], [x + w, y + offset], role("text.2"), 2.0);
    }
    for i in 1..=5 {
        let lug = x + w * i as f32 / 6.0;
        box_at(
            p,
            [lug - 3.0, y + 5.0, 6.0, h - 10.0],
            outlined(role("surface.3"), role("surface.4"), 1.0),
        );
    }
    if drum == Drum::Snare {
        let wire: Vec<_> = (0..=48)
            .map(|i| {
                [
                    x + 8.0 + (w - 16.0) * i as f32 / 48.0,
                    y + h + 5.0 + (i % 2) as f32 * 3.0,
                ]
            })
            .collect();
        p.path(wire, role("text.2"), 1.0);
    }
    let head = if kick {
        [x, y + h * 0.5]
    } else {
        [x + w * 0.4, y]
    };
    let rest = if kick {
        [head[0] - 34.0, head[1] + 35.0]
    } else {
        [head[0] + 142.0, head[1] - 38.0]
    };
    p.line(head, rest, role("text.2"), 3.0);
    // The short travel at a strike is painted separately, so reduced motion rests at the pose.
    glow(p, energy, |p| {
        p.line([head[0], head[1] + 4.0], rest, ink(), 3.0)
    });
    glow(p, energy, |p| {
        p.line(
            if kick { [x, y] } else { head },
            if kick { [x, y + h] } else { [x + w, y] },
            ink(),
            2.0,
        );
        p.circle(head, 11.0, Style::stroke(ink(), 1.0));
    });
    let groups = if kick {
        ["beater", "head", "shell"]
    } else {
        ["stick", "head", "shell"]
    };
    for (index, (key, at)) in groups
        .into_iter()
        .zip([[85.0, 62.0], [219.0, 45.0], [394.0, 117.0]])
        .enumerate()
    {
        detail(p, drum.detail(), key, at, index, note);
    }
    handle(p, v, &format!("{prefix}_strike"), [x + 13.0, y], note);
}

fn metal(p: &mut Painter, v: &Values<'_>, drum: Drum, prefix: &str, energy: &str, note: u8) {
    let hats = drum == Drum::Hats;
    let y = 110.0;
    let profile = vec![
        [76.0, y + 18.0],
        [204.0, y + 3.0],
        [217.0, y - 9.0],
        [231.0, y - 12.0],
        [246.0, y - 8.0],
        [258.0, y + 3.0],
        [402.0, y + 18.0],
    ];
    p.line([236.0, 73.0], [236.0, 174.0], role("text.3"), 1.5);
    p.path(profile.clone(), role("text.2"), 2.0);
    if hats {
        let lower: Vec<_> = profile.iter().map(|[x, y]| [*x, y + 6.0]).collect();
        p.path(lower, role("text.3"), 1.5);
        let opening = Value::Live(komponist_device_sdk::display::Live {
            map: Some([0.0, -12.0]),
            ..live("opening")
        });
        p.group(Group::default().translate(0.0, opening), |p| {
            p.path(profile.clone(), role("text.2"), 1.5)
        });
        p.line([209.0, 174.0], [264.0, 174.0], role("text.3"), 2.0);
    }
    glow(p, energy, |p| p.path(profile, ink(), 2.5));
    p.line([321.0, y - 4.0], [430.0, 60.0], role("text.2"), 3.0);
    detail(p, drum.detail(), "stick", [375.0, 65.0], 0, note);
    detail(p, drum.detail(), "plate", [132.0, 91.0], 1, note);
    detail(
        p,
        drum.detail(),
        if hats { "opening" } else { "bell" },
        [287.0, 77.0],
        2,
        note,
    );
    handle(
        p,
        v,
        &format!("{prefix}_{}", if hats { "opening" } else { "decay" }),
        [269.0, y + 14.0],
        note,
    );
}

fn hands(p: &mut Painter, v: &Values<'_>, energy: &str, note: u8) {
    let layers = (v.get("clap_hands") as usize).saturating_sub(1).min(3);
    for layer in 1..=layers {
        let shift = layer as f32 * 7.0;
        for x in [166.0 - shift, 298.0 + shift] {
            p.ellipse(
                [x, 99.0 + 0.25 * shift],
                [23.0, 39.0],
                Style::stroke(role("surface.4"), 1.0),
            );
        }
    }
    for (x, y, angle) in [(167.0, 96.0, 32.0), (298.0, 96.0, -32.0)] {
        let palm = |p: &mut Painter, style| p.ellipse([x, y], [24.0, 40.0], style);
        p.group(Group::default().rotate([x, y], angle), |p| {
            palm(p, outlined(role("surface.3"), role("text.2"), 1.5));
            for i in 0..4 {
                p.line(
                    [x - 15.0 + i as f32 * 10.0, y - 39.0],
                    [x - 15.0 + i as f32 * 10.0, y - 56.0],
                    role("text.2"),
                    3.0,
                );
            }
            glow(p, energy, |p| palm(p, Style::stroke(ink(), 2.0)));
        });
    }
    p.ellipse(
        [233.0, 91.0],
        [35.0, 20.0],
        Style {
            dash: Some([3.0, 3.0]),
            ..Style::stroke(role("text.3"), 1.0)
        },
    );
    detail(p, Drum::Snare.detail(), "clap", [233.0, 91.0], 3, note);
    p.line([180.0, 151.0], [332.0, 151.0], role("text.3"), 1.0);
    let spread = v.norm("clap_spread");
    for i in 0..4 {
        let x = 185.0 + i as f32 * (6.0 + 25.0 * spread);
        p.line([x, 142.0], [x, 151.0], ink(), 1.0);
    }
    handle(p, v, "clap_spread", [188.0, 151.0], note);
}

fn detail(p: &mut Painter, selector: &str, key: &str, [x, y]: Point, index: usize, note: u8) {
    let rect = [x - 36.0, y - 10.0, 72.0, 20.0];
    let on = selected(selector, index);
    p.group(Group::default().when(on.clone()), |p| {
        button(p, key, rect, true)
    });
    p.group(Group::default().when(Condition::Not(Box::new(on))), |p| {
        button(p, key, rect, false)
    });
    p.target(
        format!("{key}-{note}"),
        corners(rect),
        key,
        Action::Select {
            selector: selector.into(),
            option: index as u8,
        },
    );
}
