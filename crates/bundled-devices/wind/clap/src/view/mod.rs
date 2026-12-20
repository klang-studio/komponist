//! Design B. Redraw geometry on edits and evaluate motion on the host's UI clock.
mod instrument;
mod metrics;
mod panel;
mod player;
#[cfg(test)]
mod tests;
use komponist_device_adapter::Parameters;
use komponist_device_sdk::display::*;
use komponist_tokens::radius;
use metrics::*;
pub(super) use panel::{ANCHORS, configure};

pub(super) fn paint(params: &Parameters, display: &mut Display) {
    draw(
        params,
        |id| params.plain_value_by_id(id).expect("declared control") as f32,
        display,
    );
}
fn draw(params: &Parameters, get: impl Fn(&str) -> f32, display: &mut Display) {
    let (low, high, threshold) = komponist_wind::motion::geometry(&get);
    for (key, size) in [("player", PLAYER), ("instrument", INSTRUMENT)] {
        display.canvas(key, |p| {
            p.rectangle(
                [0., 0.],
                size.map(f32::from),
                radius::M,
                Style::fill(well()),
            );
            if key == "player" {
                player::paint(
                    p,
                    threshold,
                    get("breath"),
                    get("source") == 2.,
                    params.wire_id("breath").unwrap(),
                );
                segment(
                    p,
                    "source",
                    params.wire_id("source").unwrap(),
                    get("source") as usize,
                    3,
                    48.,
                    SOURCE_WIDTH,
                );
            } else {
                instrument::paint(p, &get, low, high);
                segment(
                    p,
                    "model",
                    params.wire_id("model").unwrap(),
                    get("model") as usize,
                    2,
                    384.,
                    MODEL_WIDTH,
                );
            }
        });
    }
}
fn segment(p: &mut Painter, id: &str, wire: u32, current: usize, count: usize, start: f32, w: f32) {
    for i in 0..count {
        let key = format!("{id}{i}");
        let x = start + i as f32 * w;
        let rect = box_at(x, 6., w, SEGMENT);
        p.rectangle(
            rect[0],
            rect[2],
            radius::S,
            Style::fill(role(if i == current {
                "surface.4"
            } else {
                "surface.1"
            })),
        );
        visible(
            p,
            Condition::Hovered {
                target: key.clone(),
            },
            |p| p.rectangle(rect[0], rect[2], radius::S, Style::stroke(ink(), 1.)),
        );
        p.label(
            [x + w / 2., 17.],
            &key,
            Alignment::Center,
            TextStyle::Small,
            role(if i == current { "text.1" } else { "text.2" }),
        );
        p.target(
            &key,
            rect,
            &key,
            Action::Set {
                param_id: wire,
                value: i as f64,
            },
        );
    }
}
fn number(p: &mut Painter, at: Point, text: impl Into<String>) {
    p.value(
        at,
        text,
        Alignment::Left,
        TextStyle::ValueXxs,
        role("text.1"),
    );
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
