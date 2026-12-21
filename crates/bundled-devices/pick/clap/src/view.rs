//! Compact read-only fretboard for the generic panel.
use crate::labels;
use komponist_device_sdk::{Canvas, LiveSource, Panel, display::*};
use komponist_i18n::Lang;

// Six columns by two rows of the standard device grid, including inner gutters.
const SIZE: [u16; 2] = [356, 132];
// Leave a half-course margin top and bottom, with a nut and a stroke lane.
const GAP: f32 = 20.;
const NUT: f32 = 16.;
const END: f32 = 326.;
const DOT: f32 = 4.;
const HAIR: f32 = 1.;
const STROKE: f32 = 342.;

pub fn configure(panel: &mut Panel) {
    panel.canvases.insert(
        (1, 0),
        Canvas {
            key: "neck".into(),
            name: labels(Lang::pick_strings),
            description: labels(Lang::pick_position),
            show_title: false,
            horizontal_viewport: false,
            fm_topology: None,
            view_box: Some(SIZE),
            labels: Default::default(),
            live: Some(LiveSource {
                tap: "performance".into(),
                channels: [
                    "f0", "f1", "f2", "f3", "f4", "f5", "s0", "s1", "s2", "s3", "s4", "s5",
                    "stroke", "age",
                ]
                .map(str::to_owned)
                .to_vec(),
            }),
        },
    );
}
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
pub fn paint(params: &komponist_device_adapter::Parameters, display: &mut Display) {
    let count = if params.plain_value_by_id("model") == Some(2.) {
        4 + usize::from(params.plain_value_by_id("bass_build") == Some(1.))
    } else {
        6
    };
    let last = (count - 1) as f32;
    display.canvas("neck", |p| {
        let dim = || Paint::role("text.2");
        let ink = || Paint::role(INK);
        let y = |c: f32| SIZE[1] as f32 * 0.5 + (last * 0.5 - c) * GAP;
        let fret = |f: f32| NUT + (END - NUT) * (1. - (-f / 12.).exp2()) / 0.75;
        for i in 0..=24 {
            let x = fret(i as f32);
            p.line(
                [x, y(0.)],
                [x, y(last)],
                dim().opacity(if i == 0 { 1. } else { 0.35 }),
                HAIR,
            );
        }
        for i in 0..count {
            let h = y(i as f32);
            p.line([NUT, h], [END, h], dim(), HAIR);
            p.group(
                Group::default().when(range(&format!("s{i}"), 0.00001, 1.)),
                |p| p.line([NUT, h], [END, h], ink(), HAIR),
            );
            let name = format!("f{i}");
            let offset = Value::Curve {
                channel: name.clone(),
                history: 0,
                relative_to: None,
                points: (0..=24)
                    .map(|j| [j as f32 + 1., fret(j as f32 - 0.5)])
                    .collect(),
            };
            p.group(
                Group::default()
                    .when(range(&name, 1., 25.))
                    .translate(offset, 0.),
                |p| p.circle([0., h], DOT, Style::fill(ink())),
            );
        }
        let pos = Value::Curve {
            channel: "stroke".into(),
            history: 0,
            relative_to: None,
            points: vec![[1., y(0.)], [count as f32, y(last)]],
        };
        p.group(
            Group::default()
                .when(range("age", 0., 0.15))
                .translate(0., pos),
            |p| {
                p.group(
                    Group::default().when(range("stroke", 1., count as f32)),
                    |p| p.circle([STROKE, 0.], DOT, Style::fill(ink())),
                );
            },
        );
    });
}
