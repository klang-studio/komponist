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
    use metrics::shell::*;
    let kick = drum == Drum::Kick;
    let [x, y, w, h] = match drum {
        Drum::Kick => KICK,
        Drum::Snare => SNARE,
        _ => TOM,
    };
    let right = x + w;
    let bottom = y + h;
    let selected_part = |index| Group::default().when(selected(drum.detail(), index));
    let frame = |p: &mut Painter, color: Paint| {
        for edge in [y, bottom] {
            p.line([x, edge], [right, edge], color.clone(), RIM_WIDTH);
        }
    };
    box_at(p, [x, y, w, h], Style::fill(role("surface.2")));
    frame(p, role("text.3"));
    p.group(selected_part(2), |p| frame(p, ink()));
    let [lw, lh] = LUG;
    let lug = |p: &mut Painter, center: Point, width: f32, height: f32| {
        box_at(
            p,
            [
                center[0] - width * 0.5,
                center[1] - height * 0.5,
                width,
                height,
            ],
            outlined(role("surface.3"), role("text.3"), OUTLINE),
        );
    };
    for edge in [x, right] {
        for rim in [y, bottom] {
            lug(p, [edge, rim], lw, lh);
        }
    }
    let param = format!("{prefix}_strike");
    let (start, travel, labels) = if kick {
        for edge in [y, bottom] {
            for i in 1..4 {
                lug(p, [x + w * i as f32 / 4.0, edge], lh, lw);
            }
        }
        let mid = y + h * 0.5;
        let port = match v.get("kick_reso_head") as u8 {
            0 => 0.0,
            1 => h * 0.14,
            _ => h * 0.5,
        };
        if port < h * 0.5 {
            p.line([right, y], [right, mid - port], role("text.2"), RIM_WIDTH);
            p.line(
                [right, mid + port],
                [right, bottom],
                role("text.2"),
                RIM_WIDTH,
            );
        }
        let pad = (lh + lw * v.norm("kick_damping")) * 0.5;
        p.ellipse(
            [x + w * 0.32, bottom - pad],
            [w * 0.19, pad],
            outlined(role("surface.3"), role("text.3"), OUTLINE),
        );
        let [near, far] = MIC_RANGE;
        let mic = near + (far - near) * v.norm("kick_mic");
        p.line([mic, mid], [mic, bottom], role("text.3"), OUTLINE);
        lug(p, [mic, mid], lh * 2.0, lw);
        p.line(
            [mic - lw, mid - lw * 0.5],
            [mic - lw, mid + lw * 0.5],
            role("text.2"),
            OUTLINE,
        );
        // From the centre towards the upper rim, matching the membrane's strike radius.
        ([x, mid - h * 0.025], [0.0, -h * 0.275], KICK_LABELS)
    } else {
        for i in 1..=5 {
            lug(p, [x + w * i as f32 / 6.0, y + h * 0.5], lw, h - 2.0 * lh);
        }
        for edge in [x, right] {
            p.line(
                [edge, y + lh * 0.5],
                [edge, bottom - lh * 0.5],
                role("text.3"),
                OUTLINE,
            );
        }
        if drum == Drum::Snare {
            let wires = v.norm("snare_wires");
            let wire = (0..=48)
                .map(|i| {
                    [
                        x + lw + (w - 2.0 * lw) * i as f32 / 48.0,
                        bottom + lw + (i % 2) as f32 * lw * 0.5,
                    ]
                })
                .collect();
            p.path(wire, role("text.2").opacity(wires), OUTLINE);
        }
        ([x + w * 0.475, y], [-w * 0.325, 0.0], DRUM_LABELS)
    };
    let strike = v.norm(&param);
    let hit = [start[0] + strike * travel[0], start[1] + strike * travel[1]];
    let head = |p: &mut Painter, color: Paint| {
        p.line(
            [x, y],
            if kick { [x, bottom] } else { [right, y] },
            color,
            RIM_WIDTH,
        );
    };
    head(p, role("text.2"));
    p.group(selected_part(1), |p| head(p, ink()));
    let tool = |p: &mut Painter, color: Paint| {
        if kick {
            let center = [x - BEATER_GAP, hit[1]];
            p.line(PIVOT, center, color.clone(), RIM_WIDTH);
            p.circle(
                center,
                BEATER_RADIUS,
                outlined(role("surface.3"), color, RIM_WIDTH),
            );
        } else {
            let tip = [hit[0] + lw, hit[1] - lw];
            p.line(tip, STICK_END, color.clone(), STICK_WIDTH);
            p.circle(tip, STICK_WIDTH, Style::fill(color));
        }
    };
    if kick {
        p.line(
            [PIVOT[0] - 4.0 * lh, PIVOT[1] + lw],
            PIVOT,
            role("text.2"),
            RIM_WIDTH,
        );
        p.circle(PIVOT, STICK_WIDTH, Style::fill(role("text.2")));
    }
    // Swing about the pedal hinge or the drummer's grip, leaving the hit target fixed.
    let (pivot, angle) = if kick {
        let reach = BEATER_GAP - BEATER_RADIUS;
        (PIVOT, reach.atan2(PIVOT[1] - hit[1]).to_degrees())
    } else {
        (STICK_END, -lw.atan2(STICK_END[0] - hit[0]).to_degrees())
    };
    let swing = Value::Live(komponist_device_sdk::display::Live {
        map: Some([0.0, angle]),
        ..live(energy)
    });
    p.group(Group::default().rotate(pivot, swing), |p| {
        tool(p, role("text.2"));
        p.group(selected_part(0), |p| tool(p, ink()));
    });
    glow(p, energy, |p| {
        head(p, ink());
        p.circle(hit, HIT_RADIUS, Style::stroke(ink(), OUTLINE));
    });
    let groups = [if kick { "beater" } else { "stick" }, "head", "shell"];
    for (index, (key, at)) in groups.into_iter().zip(labels).enumerate() {
        detail(p, drum, key, at, index, note);
    }
    axis_handle(p, v, &param, start, travel, note);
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
    detail(p, drum, "stick", [375.0, 65.0], 0, note);
    detail(p, drum, "plate", [132.0, 91.0], 1, note);
    detail(
        p,
        drum,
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
    detail(p, Drum::Snare, "clap", [233.0, 91.0], 3, note);
    p.line([180.0, 151.0], [332.0, 151.0], role("text.3"), 1.0);
    let spread = v.norm("clap_spread");
    for i in 0..4 {
        let x = 185.0 + i as f32 * (6.0 + 25.0 * spread);
        p.line([x, 142.0], [x, 151.0], ink(), 1.0);
    }
    handle(p, v, "clap_spread", [188.0, 151.0], note);
}

fn detail(p: &mut Painter, drum: Drum, key: &str, [x, y]: Point, index: usize, note: u8) {
    let selector = drum.detail();
    let shell = matches!(drum, Drum::Kick | Drum::Snare | Drum::Toms) && note != 39;
    let [w, h] = if key == "head" {
        [metrics::shell::HEAD_WIDTH, metrics::shell::LABEL_SIZE[1]]
    } else if shell {
        metrics::shell::LABEL_SIZE
    } else {
        [72.0, 20.0]
    };
    let rect = [x - w * 0.5, y - h * 0.5, w, h];
    let on = selected(selector, index);
    p.group(Group::default().when(on.clone()), |p| {
        if shell {
            box_at(
                p,
                rect,
                outlined(role("surface.2"), ink(), metrics::shell::OUTLINE),
            );
            label(p, [x, y], key, ink());
        } else {
            button(p, key, rect, true)
        }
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
