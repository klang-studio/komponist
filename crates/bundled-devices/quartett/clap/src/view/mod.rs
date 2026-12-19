//! Approved design C, in the mockup's 476 × 200 drawing coordinates.
//! Shapes and label keys are static until a parameter changes. Live groups
//! read a single coherent frame for both pages.
mod body;
mod metrics;
mod panel;
mod playing;
use komponist_device_adapter::Parameters;
use komponist_device_sdk::display::*;
use komponist_quartett::{InstrumentModel, Model, model};
use komponist_tokens::radius;
use metrics::*;
pub(super) use panel::configure;

struct Patch {
    index: usize,
    model: InstrumentModel,
    model_wire: u32,
    art: usize,
    dynamics: f32,
    pressure: f32,
    contact: f32,
    mute: bool,
    perspective: usize,
    tilt: f32,
    resonance: f32,
    wolf: f32,
    tuning: f32,
}
pub(super) fn paint(params: &Parameters, display: &mut Display) {
    draw(
        |id| params.plain_value_by_id(id).expect("declared control") as f32,
        params.wire_id("model").unwrap(),
        display,
    );
}
fn draw(get: impl Fn(&str) -> f32, model_wire: u32, display: &mut Display) {
    let index = get("model") as usize;
    let a = Patch {
        index,
        model: model([Model::Violin, Model::Viola, Model::Cello, Model::Bass][index]),
        model_wire,
        art: get("articulation") as usize,
        dynamics: get("dynamics"),
        pressure: get("pressure"),
        contact: get("contact_point"),
        mute: get("mute") > 0.5,
        perspective: get("perspective") as usize,
        tilt: get("body"),
        resonance: get("resonance"),
        wolf: get("wolf"),
        tuning: get("tuning"),
    };
    for key in ["playing", "body"] {
        display.canvas(key, |p| {
            p.rectangle(
                [0., 0.],
                SIZE.map(f32::from),
                radius::M,
                Style::fill(well()),
            );
            if key == "playing" {
                playing::paint(p, &a);
            } else {
                body::paint(p, &a);
            }
            models(p, &a);
        });
    }
}
fn models(p: &mut Painter, a: &Patch) {
    let mut x = MODEL_X;
    for (i, w) in MODEL_WIDTHS.into_iter().enumerate() {
        let key = format!("model{i}");
        let hot = Condition::Hovered {
            target: key.clone(),
        };
        let rect = box_at(x, 5., w, 21.);
        p.rectangle(
            rect[0],
            rect[2],
            radius::S,
            Style::fill(role(if i == a.index {
                "surface.4"
            } else {
                "surface.1"
            })),
        );
        p.group(Group::default().when(hot), |p| {
            p.rectangle(rect[0], rect[2], radius::S, Style::stroke(ink(), 1.))
        });
        p.label(
            [x + w / 2., 15.5],
            &key,
            Alignment::Center,
            TextStyle::Small,
            role(if i == a.index { "text.1" } else { "text.2" }),
        );
        p.target(
            &key,
            rect,
            &key,
            Action::Set {
                param_id: a.model_wire,
                value: i as f64,
            },
        );
        x += w;
    }
}
fn role(key: &str) -> Paint {
    Paint::role(key)
}
fn ink() -> Paint {
    role(INK)
}
fn well() -> Paint {
    role("well.default")
}
fn dim() -> Paint {
    role("text.2")
}
fn edge() -> Paint {
    dim().opacity(0.6)
}
fn box_at(x: f32, y: f32, w: f32, h: f32) -> Vec<Point> {
    vec![[x, y], [x + w, y], [x + w, y + h], [x, y + h]]
}
fn label(p: &mut Painter, at: Point, key: &str, align: Alignment, color: Paint) {
    p.label(at, key, align, TextStyle::ValueXxs, color);
}
fn live(name: &str, from: f32, to: f32) -> Value {
    Value::Live(Live {
        live: name.into(),
        since: vec![],
        map: Some([from, to]),
    })
}
fn curve(channel: &str, points: Vec<Point>) -> Value {
    Value::Curve {
        channel: channel.into(),
        relative_to: None,
        history: 0,
        points,
    }
}
fn range(channel: &str, min: f32, max: f32) -> Condition {
    Condition::Range {
        value: live(channel, 0., 1.),
        min,
        max,
    }
}
fn visible(p: &mut Painter, when: Condition, draw: impl FnOnce(&mut Painter)) {
    p.group(Group::default().when(when), draw);
}
fn brightness(index: usize) -> Value {
    curve(
        &format!("level{index}"),
        vec![[-1., 0.36], [0., 0.], [0.35, 0.78], [1., 1.]],
    )
}
fn dashed(p: &mut Painter, points: Vec<Point>, color: Paint) {
    p.push(Shape::Path {
        points,
        closed: false,
        style: Style {
            dash: Some([3., 3.]),
            ..Style::stroke(color, 1.)
        },
    });
}
/// Half the top plate from the neck to the endpin. Mirror the outline and
/// rotate its axes for the overhead view. Bass shoulders taper into the neck.
fn plate(p: &mut Painter, a: &Patch, front: bool) {
    let [shoulder, waist, hip] = BOUTS[a.index];
    let path = PathBuilder::new([0., 0.], 12);
    let path = if a.index == 3 {
        path.cubic_to([0.06, 0.24], [0.15, 0.38], [0.22, shoulder])
    } else {
        path.cubic_to([0., shoulder * 0.76], [0.065, shoulder], [0.20, shoulder])
    };
    let side = path
        .cubic_to(
            [0.33, shoulder],
            [0.36, shoulder * 0.94],
            [0.395, waist + 0.07],
        )
        .cubic_to(
            [0.415, waist - 0.04],
            [0.59, waist - 0.04],
            [0.61, waist + 0.07],
        )
        .cubic_to([0.65, hip * 0.92], [0.70, hip], [0.81, hip])
        .cubic_to([0.94, hip], [1., hip * 0.77], [1., 0.])
        .points();
    let map = |[x, y]: Point| {
        if front {
            [65. + y * 49., 24. + x * 160.]
        } else {
            [198. + x * 268., 117. + y * 76.]
        }
    };
    let outline: Vec<_> = side
        .iter()
        .copied()
        .chain(side.iter().rev().skip(1).map(|[x, y]| [*x, -y]))
        .map(map)
        .collect();
    p.polygon(
        outline,
        Style {
            fill: Some(role("surface.2")),
            ..Style::stroke(edge(), 1.)
        },
    );
    for sign in [-1., 1.] {
        let f = PathBuilder::new([0.405, sign * 0.41], 8)
            .cubic_to(
                [0.45, sign * 0.48],
                [0.56, sign * 0.33],
                [0.645, sign * 0.43],
            )
            .points();
        let f: Vec<_> = f.into_iter().map(map).collect();
        for pt in [f[0], *f.last().unwrap()] {
            p.circle(pt, 1.8, Style::fill(edge()));
        }
        p.path(f, edge(), 1.3);
    }
}
#[cfg(test)]
mod tests;
