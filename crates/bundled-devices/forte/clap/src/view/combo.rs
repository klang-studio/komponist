//! The stereo combo in the same drawing space as the mechanism (Forte amplifier proposal,
//! internal notes): cabinet, grille, the two drivers that pulse with the tremolo, and the centre
//! display that shows the tremolo, or the drive or tone curve while its slider moves.

use std::f32::consts::TAU;

use komponist_device_sdk::display::{
    Alignment, Condition, Group, Painter, Point, Style, TextStyle,
};
use komponist_forte::motion::{self, Patch, REST_PHASE, channel};
use komponist_tokens::radius;

use super::metrics::combo as m;
use super::{Values, fill_and_stroke, ink, live, not, role};

// The amp mixes the high-pass residual of its 850 Hz one-pole filter into the dry signal. Plot
// the continuous response on a log frequency axis.
fn tone_db(tone: f32, hz: f32) -> f32 {
    let high = 1.0 + (tone - 0.5) * 1.8;
    let ratio = (hz / 850.0).powi(2);
    10.0 * ((1.0 + high * high * ratio) / (1.0 + ratio)).log10()
}

fn transfer(drive: f32, x: f32) -> f32 {
    x * (1.0 + 2.0 * drive) / (1.0 + 6.0 * drive * x.abs())
}

fn area([x, y, w, h]: [f32; 4]) -> (Point, Point) {
    ([x, y], [x + w, y + h])
}

fn editing(values: &Values<'_>, id: &str) -> Condition {
    Condition::Editing {
        param_id: values.wire(id),
    }
}

pub(super) fn paint(painter: &mut Painter, values: &Values<'_>) {
    let v = |id| values.get(id);
    let fg = role("text.2");
    let dim = role("text.3");
    let edge = role("line.2");
    let well = role("well.default");
    let body = role("surface.2");
    let panel =
        |p: &mut Painter, rect: [f32; 4], corner: f32, fill: &str, border: &super::Paint| {
            let (min, max) = area(rect);
            p.rectangle(
                min,
                max,
                corner,
                fill_and_stroke(role(fill), border.clone(), 1.0),
            );
        };
    painter.label(
        [10.0, 17.0],
        "combo",
        Alignment::Left,
        TextStyle::Small,
        fg.clone(),
    );
    panel(
        painter,
        [201.0, 31.0, 74.0, 17.0],
        radius::M,
        "surface.2",
        &dim,
    );
    panel(
        painter,
        [207.0, 37.0, 62.0, 11.0],
        radius::S,
        "well.default",
        &dim,
    );
    for x in [62.0, 381.0] {
        panel(
            painter,
            [x, 176.0, 33.0, 8.0],
            radius::S,
            "well.default",
            &dim,
        );
    }
    panel(painter, m::CASE, radius::L, "surface.3", &fg);
    let [cx, cy, cw, ch] = m::CASE;
    panel(
        painter,
        [cx + 6.0, cy + 6.0, cw - 12.0, ch - 12.0],
        radius::M,
        "well.default",
        &edge,
    );
    panel(painter, m::GRILLE, radius::S, "surface.2", &edge);
    // The perforation: one dotted line per row, the dots one unit square.
    let [rows, cols] = m::HOLES;
    let [hx, hy] = m::FIRST_HOLE;
    for row in 0..rows {
        let y = hy + row as f32 * m::PITCH;
        painter.push(komponist_device_sdk::display::Shape::Path {
            points: vec![[hx - 0.5, y], [hx + (cols - 1) as f32 * m::PITCH + 0.5, y]],
            closed: false,
            style: komponist_device_sdk::display::Style {
                dash: Some([1.0, m::PITCH - 1.0]),
                ..Style::stroke(edge.clone(), 1.0)
            },
        });
    }
    for x in [55.0, 421.0] {
        for y in [58.0, 164.0] {
            painter.circle([x, y], 1.5, Style::fill(dim.clone()));
        }
    }

    let patch = Patch {
        depth: v("depth"),
        stereo: v("stereo"),
        volume: v("volume"),
        ..Patch::default()
    };
    let drive = v("drive");
    let tone = v("tone");
    let rate = v("rate");
    panel(painter, m::DISPLAY, radius::M, "well.default", &dim);
    let curve = Condition::Any(vec![editing(values, "drive"), editing(values, "tone")]);
    for (when, key) in [
        (editing(values, "drive"), "drive"),
        (
            Condition::All(vec![editing(values, "tone"), not(editing(values, "drive"))]),
            "tone",
        ),
        (not(curve.clone()), "forte"),
    ] {
        painter.group(Group::default().when(when), |p| {
            p.label(
                [238.0, 77.0],
                key,
                Alignment::Center,
                TextStyle::Small,
                role("text.1"),
            );
        });
    }
    for (index, x) in m::SPEAKERS.into_iter().enumerate() {
        let (colour, label, offset, level_channel) = if index == 0 {
            (ink(), "left", 0.0, channel::LEVEL_LEFT)
        } else {
            (
                fg.clone(),
                "right",
                motion::stereo_offset(&patch),
                channel::LEVEL_RIGHT,
            )
        };
        // The level at rest; the live channel adds the difference while it sounds.
        let rest = motion::speaker_level(&patch, REST_PHASE, offset, 0.0);
        let centre = [x, 111.0];
        // A ring whose radius is `base + growth · level`.
        let ring = |p: &mut Painter, base: f32, growth: f32, style: Style| {
            let radius = base + growth * rest;
            if growth == 0.0 {
                p.circle(centre, radius, style);
            } else {
                let factor = live(level_channel, [1.0, 1.0 + growth / radius]);
                p.group(
                    Group::default().scale(centre, factor.clone(), factor),
                    |p| {
                        p.circle(centre, radius, style);
                    },
                );
            }
        };
        ring(
            painter,
            m::RADIUS,
            0.0,
            fill_and_stroke(well.clone(), dim.clone(), 1.0),
        );
        ring(
            painter,
            46.0,
            0.0,
            fill_and_stroke(role("surface.3"), edge.clone(), 1.0),
        );
        ring(
            painter,
            42.0,
            0.0,
            fill_and_stroke(body.clone(), dim.clone(), 1.0),
        );
        for j in 0..8 {
            let a = TAU * (j as f32 + 0.5) / 8.0;
            painter.circle(
                [x + 48.5 * a.cos(), 111.0 + 48.5 * a.sin()],
                1.2,
                Style::fill(dim.clone()),
            );
        }
        for j in 0..4 {
            ring(
                painter,
                28.0 + j as f32 * 3.4,
                1.6,
                Style::stroke(edge.clone(), 1.0),
            );
        }
        ring(
            painter,
            19.0,
            5.0,
            fill_and_stroke(well.clone(), colour.clone(), 1.0),
        );
        ring(
            painter,
            16.0,
            5.0,
            fill_and_stroke(role("surface.3"), edge.clone(), 1.0),
        );
        painter.label(
            centre,
            label,
            Alignment::Center,
            TextStyle::Small,
            colour.clone(),
        );
        // The level arc fills segment by segment.
        let segments = m::ARC_SEGMENTS as f32;
        for j in 0..m::ARC_SEGMENTS {
            let from = TAU * 0.94 * j as f32 / segments;
            let to = TAU * 0.94 * (j + 1) as f32 / segments;
            let points = (0..=5)
                .map(|k| {
                    let a = from + (to - from) * k as f32 / 5.0;
                    [x - 42.0 * a.cos(), 111.0 - 42.0 * a.sin()]
                })
                .collect();
            let shown = segments * rest - j as f32;
            painter.group(
                Group::default().opacity(live(level_channel, [shown, shown + segments])),
                |p| p.path(points, colour.clone(), 2.4),
            );
        }
        // While it sounds the driver sends out two rings.
        for j in [1.0, 2.0] {
            ring(
                painter,
                m::RADIUS,
                6.0 * j,
                Style::stroke(
                    colour.clone().opacity(live(channel::ENERGY, [0.0, 0.6])),
                    1.0,
                ),
            );
        }
        // The tremolo of this speaker, scrolling with its phase.
        let y = 102.0 + 27.0 * index as f32;
        let period = 80.0 / (0.45 * rate.max(0.01));
        let length = 80.0 + period;
        let step = (length / 400.0).max(1.0);
        let wave = |u: f32| ((REST_PHASE + offset + u * rate) * TAU).sin();
        let points: Vec<Point> = (0..=(length / step) as usize)
            .map(|j| {
                let dx = j as f32 * step;
                [198.0 + dx, y - 10.0 * patch.depth * wave(dx * 0.45 / 80.0)]
            })
            .collect();
        painter.group(Group::default().when(not(curve.clone())), |p| {
            p.line([197.0, y], [279.0, y], edge.clone(), 1.0);
            p.group(
                Group::default()
                    .clip([197.0, y - 12.0], [279.0, y + 12.0])
                    .translate(live(channel::PHASE, [0.0, -period]), 0.0),
                |p| p.path(points, colour.clone(), 1.5),
            );
        });
    }
    // The drive or tone curve while its slider moves.
    for drive_curve in [true, false] {
        let when = if drive_curve {
            editing(values, "drive")
        } else {
            Condition::All(vec![editing(values, "tone"), not(editing(values, "drive"))])
        };
        painter.group(Group::default().when(when), |p| {
            let zero = if drive_curve { 113.0 } else { 102.0 };
            p.line([198.0, zero], [278.0, zero], edge.clone(), 1.0);
            if drive_curve {
                p.line([238.0, 89.0], [238.0, 137.0], edge.clone(), 1.0);
                p.line([198.0, 137.0], [278.0, 89.0], dim.clone(), 1.0);
            }
            let points = (0..=80)
                .map(|j| {
                    let u = j as f32 / 80.0;
                    let y = if drive_curve {
                        zero - 48.0 * transfer(drive, u - 0.5)
                    } else {
                        zero - 1.8 * tone_db(tone, 20.0 * 1000_f32.powf(u))
                    };
                    [198.0 + j as f32, y]
                })
                .collect();
            p.path(points, ink(), 1.8);
        });
    }
    super::strike(painter);
    for i in 0..13 {
        let on = (i as f32) < (drive * 0.65 + tone * 0.35) * 13.0;
        let (min, max) = area([201.0 + i as f32 * 5.8, 144.0, 3.6, 5.0]);
        painter.rectangle(
            min,
            max,
            radius::S * 0.25,
            Style::fill(if on { role("meter.loud") } else { edge.clone() }),
        );
    }
}
