//! The analog circuits and FM operators as signal-flow drawings.

use super::*;

#[derive(Clone, Copy)]
enum Curve {
    Impulse,
    Wave,
    Noise,
    Envelope,
    Filter,
}

use Curve::*;

#[derive(Clone, Copy)]
struct Block {
    label: &'static str,
    curve: Curve,
    control: Option<&'static str>,
    slot: Option<u8>,
}

fn adjustable(label: &'static str, curve: Curve, control: &'static str, slot: u8) -> Block {
    Block {
        label,
        curve,
        control: Some(control),
        slot: Some(slot),
    }
}

fn passive(label: &'static str, curve: Curve) -> Block {
    Block {
        label,
        curve,
        control: None,
        slot: None,
    }
}

pub(super) fn part(p: &mut Painter, v: &Values<'_>, voice: Voice, fm: bool) {
    let Voice {
        drum,
        prefix,
        energy,
        key,
    } = voice;
    let clap = voice.clap();
    let (a, b, c, extra, feedback, handle_id) = if clap {
        (
            passive("noise", Noise),
            adjustable("filter", Filter, "clap_analog_bright", 3),
            passive("vca", Envelope),
            Some(adjustable("envelope", Envelope, "clap_analog_decay", 3)),
            false,
            "clap_analog_spread",
        )
    } else if fm {
        let metallic = matches!(drum, Drum::Hats | Drum::Ride | Drum::Crash);
        let a = adjustable("modulator", Wave, "fm_index", 0);
        let b = if metallic {
            passive("carrier", Wave)
        } else {
            adjustable("carrier", Wave, "fm_decay", 1)
        };
        let c = match drum {
            Drum::Hats => adjustable("filter", Filter, "fm_bright", 1),
            Drum::Ride | Drum::Crash => adjustable("envelope", Envelope, "fm_decay", 1),
            _ => passive("mixer", Wave),
        };
        let extra = match drum {
            Drum::Kick | Drum::Toms => adjustable("pitch", Envelope, "fm_depth", 2),
            Drum::Snare | Drum::Crash => adjustable("noise", Noise, "fm_noise", 2),
            Drum::Hats => adjustable(
                "envelope",
                Envelope,
                if key == 46 { "fm_open" } else { "fm_closed" },
                2,
            ),
            Drum::Ride => adjustable("bell", Wave, "fm_bell", 2),
        };
        (
            a,
            b,
            c,
            Some(extra),
            metallic,
            if drum == Drum::Hats {
                if key == 46 { "fm_open" } else { "fm_closed" }
            } else {
                "fm_decay"
            },
        )
    } else {
        let (a, b, c, extra, handle) = match drum {
            Drum::Kick => (
                adjustable("trigger", Impulse, "analog_click", 0),
                adjustable("resonator", Wave, "analog_decay", 1),
                adjustable("saturation", Wave, "analog_drive", 2),
                adjustable("pitch", Envelope, "analog_depth", 1),
                "analog_decay",
            ),
            Drum::Snare => (
                passive("trigger", Impulse),
                adjustable("resonator", Wave, "analog_interval", 1),
                adjustable("filter", Filter, "analog_bright", 2),
                adjustable("noise", Noise, "analog_noise", 0),
                "analog_decay",
            ),
            Drum::Toms => (
                adjustable("trigger", Noise, "analog_noise", 0),
                adjustable("resonator", Wave, "analog_decay", 1),
                passive("mixer", Wave),
                adjustable("pitch", Envelope, "analog_depth", 2),
                "analog_decay",
            ),
            Drum::Hats => (
                adjustable("oscillators", Wave, "analog_spread", 0),
                adjustable("filter", Filter, "analog_bright", 1),
                adjustable(
                    "envelope",
                    Envelope,
                    if key == 46 {
                        "analog_open"
                    } else {
                        "analog_closed"
                    },
                    2,
                ),
                passive("vca", Envelope),
                if key == 46 {
                    "analog_open"
                } else {
                    "analog_closed"
                },
            ),
            Drum::Ride => (
                adjustable("oscillators", Wave, "analog_spread", 0),
                adjustable("filter", Filter, "analog_bright", 1),
                adjustable("envelope", Envelope, "analog_decay", 2),
                adjustable("bell", Wave, "analog_bell", 2),
                "analog_decay",
            ),
            Drum::Crash => (
                adjustable("oscillators", Wave, "analog_spread", 0),
                adjustable("filter", Filter, "analog_bright", 1),
                adjustable("envelope", Envelope, "analog_decay", 2),
                adjustable("noise", Noise, "analog_noise", 2),
                "analog_decay",
            ),
        };
        (a, b, c, Some(extra), false, handle)
    };
    let output = passive("output", Wave);
    let positions = [12.0, 132.0, 252.0, 372.0];
    for x in positions.into_iter().take(3) {
        wire(p, vec![[x + 92.0, 80.0], [x + 117.0, 80.0]], energy);
    }
    if feedback {
        wire(
            p,
            vec![
                [104.0, 70.0],
                [115.0, 70.0],
                [115.0, 40.0],
                [57.0, 40.0],
                [57.0, 51.0],
            ],
            energy,
        );
    }
    for (index, (block, x)) in [a, b, c, output].into_iter().zip(positions).enumerate() {
        draw_block(p, v, block, voice, [x, 52.0], index);
    }
    if let Some(extra) = extra {
        let x = if clap { 252.0 } else { 132.0 };
        wire(p, vec![[x + 46.0, 120.0], [x + 46.0, 107.0]], energy);
        draw_block(p, v, extra, voice, [x, 120.0], 4);
    }
    if drum == Drum::Kick && !fm {
        wire(
            p,
            vec![
                [337.0, 108.0],
                [337.0, 112.0],
                [419.0, 112.0],
                [419.0, 120.0],
            ],
            energy,
        );
        draw_block(
            p,
            v,
            adjustable("tone", Filter, "analog_tone", 2),
            voice,
            [372.0, 120.0],
            5,
        );
    }
    let id = parameter(prefix, handle_id);
    let start = if clap {
        label(p, metrics::CLAP_CAPTION, "spread", role("text.2"));
        metrics::CLAP_HANDLE
    } else {
        metrics::CIRCUIT_HANDLE
    };
    p.line(
        start,
        [start[0] + metrics::POINT_TRAVEL, start[1]],
        role("text.3"),
        1.0,
    );
    handle(p, v, &id, start, key);
}

fn parameter(prefix: &str, id: &str) -> String {
    if id.starts_with("clap_") {
        id.into()
    } else {
        format!("{prefix}_{id}")
    }
}

fn wire(p: &mut Painter, points: Vec<Point>, energy: &str) {
    p.path(points.clone(), role("text.3"), 1.0);
    glow(p, energy, |p| p.path(points, ink(), 2.0));
}

fn draw_block(
    p: &mut Painter,
    v: &Values<'_>,
    block: Block,
    voice: Voice,
    [x, y]: Point,
    index: usize,
) {
    let Voice {
        drum,
        prefix,
        energy,
        key,
    } = voice;
    let selector = drum.detail();
    let rect = [x, y, 92.0, 54.0];
    let draw = |p: &mut Painter, active: bool| {
        let color = if active { ink() } else { role("text.2") };
        let mut style = outlined(role("surface.1"), color.clone(), 1.0);
        if block.slot.is_none() {
            style.dash = Some([3.0, 3.0]);
        }
        box_at(p, rect, style);
        label(p, [x + 46.0, y + 12.0], block.label, color.clone());
        let value = block.control.map_or_else(
            || {
                if block.label == "output" {
                    v.norm(&format!("{prefix}_level"))
                } else {
                    0.4
                }
            },
            |id| v.norm(&parameter(prefix, id)),
        );
        let steps = metrics::CURVE_STEPS;
        let points: Vec<_> = (0..=steps)
            .map(|i| {
                let t = i as f32 / steps as f32;
                let fall = (-(1.4 + (1.0 - value) * 8.0) * t).exp();
                let amplitude = match block.curve {
                    Impulse => {
                        if i == 3 {
                            1.0
                        } else {
                            0.0
                        }
                    }
                    Wave => (t * (18.0 + 26.0 * value)).sin() * fall,
                    Noise => ((i * 13 % 19) as f32 / 9.0 - 1.0) * fall,
                    Envelope => fall,
                    Filter => 0.5 + 0.5 * ((t - value) * 6.0).tanh(),
                };
                [x + 7.0 + t * 78.0, y + 35.0 - amplitude * 13.0]
            })
            .collect();
        p.path(points.clone(), color, 1.0);
        if block.label == "output" {
            glow(p, energy, |p| p.path(points, ink(), 2.0));
        }
    };
    if let Some(slot) = block.slot {
        let active = selected(selector, usize::from(slot));
        p.group(Group::default().when(active.clone()), |p| draw(p, true));
        p.group(
            Group::default().when(Condition::Not(Box::new(active))),
            |p| draw(p, false),
        );
        p.target(
            format!("block-{key}-{index}"),
            corners(rect),
            block.label,
            Action::Select {
                selector: selector.into(),
                option: slot,
            },
        );
    } else {
        draw(p, false);
    }
}
