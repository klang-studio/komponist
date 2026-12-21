//! Acoustic cymbals in section. The bow, bell and handle use the same profile.
use super::*;
use komponist_device_sdk::display::{Live, Shape};
use metrics::metal::*;
use metrics::shell::{OUTLINE, RIM_WIDTH, STICK_WIDTH};

struct Profile {
    radius: f32,
    drop: f32,
    bell: f32,
    rise: f32,
}

impl Profile {
    fn new(drum: Drum) -> Self {
        let [radius, drop, bell, rise] = match drum {
            Drum::Hats => HATS,
            Drum::Ride => RIDE,
            Drum::Crash => CRASH,
            _ => unreachable!("acoustic cymbal"),
        };
        Self {
            radius,
            drop,
            bell,
            rise,
        }
    }

    fn height(&self, x: f32) -> f32 {
        let t = ((x - CENTER).abs() - self.bell) / (self.radius - self.bell);
        SHOULDER + self.drop * t * (0.65 + 0.35 * t)
    }

    fn wing(&self, side: f32) -> Vec<Point> {
        (0..=BOW_STEPS)
            .map(|i| {
                let x = CENTER
                    + side * (self.bell + (self.radius - self.bell) * i as f32 / BOW_STEPS as f32);
                [x, self.height(x)]
            })
            .collect()
    }

    fn dome(&self) -> Vec<Point> {
        (0..=BELL_STEPS)
            .map(|i| {
                let a = std::f32::consts::PI * i as f32 / BELL_STEPS as f32;
                [CENTER - self.bell * a.cos(), SHOULDER - self.rise * a.sin()]
            })
            .collect()
    }
}

fn guide(p: &mut Painter, points: Vec<Point>, color: Paint) {
    p.push(Shape::Path {
        points,
        closed: false,
        style: Style {
            dash: Some(GUIDE),
            ..Style::stroke(color, OUTLINE)
        },
    });
}

fn live_offset(channel: &str, amount: f32) -> Value {
    Value::Live(Live {
        map: Some([0.0, amount]),
        ..live(channel)
    })
}

pub(super) fn draw(p: &mut Painter, v: &Values<'_>, voice: Voice) {
    let Voice {
        drum,
        prefix,
        energy,
        key,
    } = voice;
    let profile = Profile::new(drum);
    let hats = drum == Drum::Hats;
    let active = |slot| Group::default().when(selected(drum.detail(), slot));
    let top = SHOULDER - profile.rise;
    let stem = if hats { BELL[1] } else { top - PIN * 2.0 };
    p.line(
        [CENTER, stem],
        [CENTER, STAND_BASE],
        role("text.3"),
        OUTLINE,
    );
    if hats {
        stand(p, &profile);
    } else {
        p.circle(
            [CENTER, SHOULDER],
            PIN,
            outlined(role("surface.2"), role("text.2"), OUTLINE),
        );
    }
    let third = match drum {
        Drum::Hats => ("opening", OPENING),
        Drum::Ride => ("bell", BELL),
        _ => ("brightness", BRIGHTNESS),
    };
    let lift = if key == 46 {
        LIFT * v.norm("hats_opening")
    } else {
        0.0
    };
    // Preview the open articulation even at rest. Other articulations follow the live pedal.
    let motion = if hats && key != 46 {
        Group::default().translate(0.0, live_offset("opening", -LIFT))
    } else {
        Group::default().translate(0.0, -lift)
    };
    p.group(motion, |p| {
        let wings = [profile.wing(-1.0), profile.wing(1.0)];
        let dome = profile.dome();
        let plate = |p: &mut Painter, color: Paint| {
            for wing in &wings {
                p.path(wing.clone(), color.clone(), RIM_WIDTH);
            }
        };
        plate(p, role("text.2"));
        p.path(dome.clone(), role("text.2"), RIM_WIDTH);
        p.group(active(1), |p| plate(p, ink()));
        if hats {
            let clutch = |p: &mut Painter, color: Paint| {
                box_at(
                    p,
                    [CENTER - 2.0 * PIN, top - 3.0 * PIN, 4.0 * PIN, 2.0 * PIN],
                    outlined(role("surface.2"), color, OUTLINE),
                )
            };
            clutch(p, role("text.2"));
            p.group(active(2), |p| clutch(p, ink()));
        } else if drum == Drum::Ride {
            p.group(active(2), |p| p.path(dome.clone(), ink(), RIM_WIDTH));
            let amount = v.norm("ride_rivets");
            for offset in [0.58, 0.68, 0.78] {
                let x = CENTER - offset * profile.radius;
                p.circle(
                    [x, profile.height(x)],
                    PIN,
                    Style::fill(role("text.1").opacity(amount)),
                );
            }
        } else {
            // The fan follows the spectral tilt, the crash's third detail.
            let brightness = v.norm("crash_bright");
            let fan = |p: &mut Painter, color: Paint| {
                for layer in [1.0, 2.0] {
                    let points = wings[0]
                        .iter()
                        .enumerate()
                        .map(|(i, &[x, y])| {
                            let t = i as f32 / BOW_STEPS as f32;
                            [x, y - layer * (PIN + brightness * GAP) * t]
                        })
                        .collect();
                    guide(p, points, color.clone());
                }
            };
            fan(p, role("text.3"));
            p.group(active(2), |p| fan(p, ink()));
        }
        glow(p, energy, |p| {
            plate(p, ink());
            p.path(dome, ink(), RIM_WIDTH);
        });
        let (param, start, travel) = if hats {
            (
                "hats_opening".to_owned(),
                CENTER - profile.radius + 4.0 * PIN,
                profile.radius - profile.bell - 8.0 * PIN,
            )
        } else {
            (
                format!("{prefix}_decay"),
                CENTER + profile.bell + 4.0 * PIN,
                metrics::POINT_TRAVEL,
            )
        };
        let x = start + travel * v.norm(&param);
        drag_point(p, v, &param, [start, profile.height(x)], travel, key);
    });

    let tip_x = match key {
        53 => CENTER,
        49 => CENTER + profile.radius - 3.0 * PIN,
        _ => CENTER + profile.radius * 0.72,
    };
    let tip_y = if key == 53 {
        top
    } else {
        profile.height(tip_x) - lift
    };
    if key != 44 {
        let tip = [tip_x, tip_y - 4.0 * PIN];
        let angle = -(4.0 * PIN).atan2(GRIP[0] - tip_x).to_degrees();
        let stick = |p: &mut Painter, color: Paint| {
            p.line(tip, GRIP, color.clone(), STICK_WIDTH);
            p.circle(tip, PIN, Style::fill(color));
        };
        p.group(
            Group::default().rotate(GRIP, live_offset(energy, angle)),
            |p| {
                stick(p, role("text.2"));
                p.group(active(0), |p| stick(p, ink()));
            },
        );
    }
    let guide_color = role("text.3");
    let left = CENTER - profile.radius * 0.55;
    guide(
        p,
        vec![PLATE, [left, PLATE[1]], [left, profile.height(left) + GAP]],
        guide_color.clone(),
    );
    let anchor = match drum {
        Drum::Hats => [CENTER + profile.radius + PIN, SHOULDER + profile.drop],
        Drum::Ride => [CENTER, top - PIN],
        _ => [BRIGHTNESS[0], profile.height(BRIGHTNESS[0]) - LIFT],
    };
    guide(p, vec![third.1, anchor], guide_color);
    for (i, (name, at)) in [("stick", STICK), ("plate", PLATE), third]
        .into_iter()
        .enumerate()
    {
        detail(p, drum, name, at, i, key);
    }
}

fn stand(p: &mut Painter, profile: &Profile) {
    let rim = SHOULDER + profile.drop + GAP;
    let mut lower = profile.wing(-1.0);
    lower.reverse();
    lower.extend(profile.dome().into_iter().skip(1));
    lower.extend(profile.wing(1.0).into_iter().skip(1));
    for point in &mut lower {
        point[1] = rim + (rim - GAP - point[1]) * 0.6;
    }
    p.path(lower, role("text.3"), RIM_WIDTH);
    for side in [-1.0, 1.0] {
        p.line(
            [CENTER, STAND_BASE - 4.0 * PIN],
            [CENTER + side * 10.0 * PIN, STAND_BASE],
            role("text.3"),
            OUTLINE,
        );
    }
    let pedal = [CENTER + 12.0 * PIN, STAND_BASE];
    p.group(
        Group::default().rotate(pedal, live_offset("hats", 6.0)),
        |p| {
            p.line(
                pedal,
                [pedal[0] + 12.0 * PIN, pedal[1] - 3.0 * PIN],
                role("text.2"),
                STICK_WIDTH,
            )
        },
    );
}
