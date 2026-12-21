//! Pick design B. The 476 × 200 drawing spans eight columns and three rows.
//! Coordinates follow the approved front elevation, with 7 px course spacing.
mod body;
mod controls;
mod neck;
mod panel;
use komponist_device_adapter::Parameters;
use komponist_device_sdk::display::*;
use komponist_pick::fretboard::{Build, Neck, Tuning};
use komponist_tokens::radius;
pub(super) use panel::configure;
const SIZE: [u16; 2] = [476, 200];
// Room for the parked capo and its drag target to the left of the nut.
const NUT: f32 = 16.;
const Y: f32 = 100.;
const GAP: f32 = 7.;
const HAIR: f32 = 1.;
const BUTTON: f32 = 22.;
fn dim() -> Paint {
    Paint::role("text.2")
}
fn edge() -> Paint {
    dim().opacity(0.55)
}
fn ink() -> Paint {
    Paint::role(INK)
}
fn well() -> Paint {
    Paint::role("well.default")
}
// Catmull–Rom interpolation keeps the contour on its design landmarks.
fn spline(a: f32, b: f32, c: f32, d: f32, t: f32) -> f32 {
    b + 0.5 * t * (c - a + t * (2. * a - 5. * b + 4. * c - d + t * (3. * (b - c) + d - a)))
}
fn perimeter(knots: &[Point]) -> Vec<Point> {
    let n = knots.len();
    let mut path = Vec::with_capacity(n * 4);
    for i in 0..n {
        let [a, b, c, d] = [n - 1, 0, 1, 2].map(|offset| knots[(i + offset) % n]);
        for k in 0..4 {
            let t = k as f32 * 0.25;
            path.push(std::array::from_fn(|j| spline(a[j], b[j], c[j], d[j], t)));
        }
    }
    path
}
fn rect(x: f32, y: f32, w: f32, h: f32) -> Vec<Point> {
    vec![[x, y], [x + w, y], [x + w, y + h], [x, y + h]]
}
fn label(p: &mut Painter, x: f32, y: f32, key: &str, color: Paint) {
    p.label([x, y], key, Alignment::Center, TextStyle::Small, color);
}
fn target(p: &mut Painter, key: &str, area: Vec<Point>, caption: &str, action: Action) {
    p.group(
        Group::default().when(Condition::Hovered { target: key.into() }),
        |p| p.rectangle(area[0], area[2], radius::S, Style::stroke(ink(), HAIR)),
    );
    p.target(key, area, caption, action);
}
fn part(p: &mut Painter, i: u8, area: Vec<Point>) {
    let id = format!("part{i}");
    p.group(
        Group::default().when(Condition::Selected {
            selector: "part".into(),
            option: i,
        }),
        |p| p.line(area[3], area[2], ink(), HAIR),
    );
    target(
        p,
        &id,
        area,
        &id,
        Action::Select {
            selector: "part".into(),
            option: i,
        },
    );
}
struct Scene<'a> {
    params: &'a Parameters,
    model: usize,
    neck: Neck,
    bridge: f32,
}
impl Scene<'_> {
    fn get(&self, key: &str) -> f32 {
        self.params.plain_value_by_id(key).unwrap() as f32
    }
    fn wire(&self, key: &str) -> u32 {
        self.params.wire_id(key).unwrap()
    }
    fn choice(&self, key: &str) -> String {
        format!("{key}{}", self.get(key) as usize)
    }
    fn mm(&self, point: f32) -> f32 {
        self.bridge - (self.bridge - NUT) * point / self.neck.scale_mm()
    }
    fn fret(&self, n: f32) -> f32 {
        self.bridge - (self.bridge - NUT) * (-n / 12.).exp2()
    }
    fn header(&self, p: &mut Painter) {
        for i in 0..3 {
            let key = format!("model{i}");
            let area = rect(270. + i as f32 * 66., 7., 66., BUTTON);
            p.rectangle(
                area[0],
                area[2],
                radius::S,
                Style::fill(Paint::role(if i == self.model {
                    "surface.4"
                } else {
                    "surface.1"
                })),
            );
            label(
                p,
                area[0][0] + 33.,
                18.,
                &key,
                if i == self.model {
                    Paint::role("text.1")
                } else {
                    dim()
                },
            );
            target(
                p,
                &key,
                area,
                &key,
                Action::Set {
                    param_id: self.wire("model"),
                    value: i as f64,
                },
            );
        }
        for (id, key, x, on, action) in [
            (
                "strum",
                "strum",
                150.,
                self.get("strum") > 0.,
                Action::Toggle {
                    param_id: self.wire("strum"),
                },
            ),
            (
                "open",
                "empty",
                8.,
                self.get("open_strings") > 0.,
                Action::Toggle {
                    param_id: self.wire("open_strings"),
                },
            ),
            (
                "enabled",
                "cap",
                79.,
                self.get("capo_on") > 0.,
                Action::Toggle {
                    param_id: self.wire("capo_on"),
                },
            ),
        ] {
            if id == "enabled" && self.model == 2 {
                continue;
            }
            let area = rect(x, 7., 66., BUTTON);
            p.rectangle(
                area[0],
                area[2],
                radius::S,
                Style::fill(Paint::role("surface.1")),
            );
            p.circle(
                [x + 10., 18.],
                3.,
                Style::fill(if on { ink() } else { edge() }),
            );
            label(p, x + 38., 18., key, dim());
            target(p, &format!("switch{id}"), area, id, action);
        }
    }
}
pub(super) fn paint(params: &Parameters, display: &mut Display) {
    let get = |key| params.plain_value_by_id(key).unwrap() as usize;
    let model = get("model");
    let build = match model {
        0 => [Build::Classical, Build::Steel, Build::Twelve][get("build")],
        1 => Build::Electric,
        _ => Build::Bass {
            five: get("bass_build") == 1,
        },
    };
    use Tuning::*;
    let neck = Neck::new(
        build,
        [Standard, DropD, Dadgad, OpenG, OpenD, HalfDown][get("string_tuning")],
        get("capo") as u8,
    );
    let scene = Scene {
        params,
        model,
        neck,
        bridge: [394., 350., 364.][model],
    };
    display.canvas("instrument", |p| {
        p.rectangle(
            [0., 0.],
            SIZE.map(f32::from),
            radius::M,
            Style::fill(well()),
        );
        scene.header(p);
        scene.body(p);
        scene.neck(p);
        scene.controls(p);
    });
}
