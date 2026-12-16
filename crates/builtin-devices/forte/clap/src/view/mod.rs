//! Forte's drawings (#585): the mechanism of the three models and the stereo combo, drawn as
//! display lists in the device's own 476 × 200 space. The lists change only with a parameter;
//! everything that moves while a note sounds follows the `action` tap's live channels
//! (`komponist_forte::motion`).

mod combo;
mod electric;
mod metrics;
mod panel;
mod upright;

use komponist_device_adapter::Parameters;
use komponist_device_sdk::display::{
    Alignment, Condition, Display, Group, INK, Live, Paint, Painter, Point, Style, TextStyle, Value,
};
use komponist_forte::motion::CHANNELS;

pub(crate) use panel::{canvases, option_variants, slider_lists};

/// The canvas keys and the selector the part tabs and the drawing share.
pub(crate) const MECHANISM: &str = "mechanism";
pub(crate) const COMBO: &str = "combo";
pub(crate) const PART: &str = "part";
/// The live tap both canvases read.
pub(crate) const TAP: &str = "action";

/// Draws both canvases from the current parameters.
pub(crate) fn paint(params: &Parameters, display: &mut Display) {
    let value = |id: &str| params.plain_value_by_id(id).unwrap_or_default() as f32;
    let wire = |id: &str| params.wire_id(id);
    draw(
        &Values {
            value: &value,
            wire: &wire,
        },
        display,
    );
}

fn draw(values: &Values<'_>, display: &mut Display) {
    display.canvas(MECHANISM, |painter| {
        background(painter);
        buttons(painter, values);
        response(painter, values);
        if values.model() == 2 {
            upright::paint(painter, values);
        } else {
            electric::paint(painter, values);
        }
    });
    display.canvas(COMBO, |painter| combo::paint(painter, values));
}

/// The parameter values the drawings follow, and the parameters' CLAP IDs.
pub(crate) struct Values<'a> {
    value: &'a dyn Fn(&str) -> f32,
    wire: &'a dyn Fn(&str) -> Option<u32>,
}

impl Values<'_> {
    pub(crate) fn get(&self, id: &str) -> f32 {
        (self.value)(id)
    }

    /// 0 Tine, 1 Reed, 2 Upright.
    pub(crate) fn model(&self) -> u8 {
        self.get("model").round().clamp(0.0, 2.0) as u8
    }

    /// The CLAP ID of parameter `id`, for targets and conditions.
    pub(crate) fn wire(&self, id: &str) -> u32 {
        (self.wire)(id).unwrap_or_else(|| panic!("Forte declares {id}"))
    }
}

/// The live channel `index` of [`CHANNELS`], mapped from 0…1 onto `map`.
pub(crate) fn live(index: usize, map: [f32; 2]) -> Value {
    Value::Live(Live {
        live: CHANNELS[index].to_owned(),
        since: Vec::new(),
        map: Some(map),
    })
}

pub(crate) fn role(role: &str) -> Paint {
    Paint::role(role)
}

pub(crate) fn ink() -> Paint {
    Paint::role(INK)
}

/// The colour of a part's lines: the track colour while it is selected.
pub(crate) fn active(selected: bool) -> Paint {
    if selected { ink() } else { role("text.2") }
}

/// The fill of a part, tinted while it is selected.
pub(crate) fn part_fill(selected: bool) -> Paint {
    if selected {
        role("surface.3").mix(0.12)
    } else {
        role("surface.3")
    }
}

/// Filled and outlined; a `width` of 0 is one physical pixel.
pub(crate) fn fill_and_stroke(fill: Paint, stroke: Paint, width: f32) -> Style {
    Style {
        fill: Some(fill),
        stroke: Some(stroke),
        width,
        dash: None,
    }
}

pub(crate) fn dashed(stroke: Paint, width: f32, dash: f32) -> Style {
    Style {
        dash: Some([dash, dash]),
        ..Style::stroke(stroke, width)
    }
}

/// The corners of the rectangle at `[x, y]` of size `[w, h]`.
pub(crate) fn corners(x: f32, y: f32, w: f32, h: f32) -> Vec<Point> {
    vec![[x, y], [x + w, y], [x + w, y + h], [x, y + h]]
}

pub(crate) fn selected(part: u8) -> Condition {
    Condition::Selected {
        selector: PART.to_owned(),
        option: part,
    }
}

pub(crate) fn hovered(target: &str) -> Condition {
    Condition::Hovered {
        target: target.to_owned(),
    }
}

pub(crate) fn not(condition: Condition) -> Condition {
    Condition::Not(Box::new(condition))
}

/// Draws `draw` twice: in the selected look while part `part` is selected, else plain.
pub(crate) fn draw_part_states(painter: &mut Painter, part: u8, draw: impl Fn(&mut Painter, bool)) {
    painter.group(Group::default().when(selected(part)), |p| draw(p, true));
    painter.group(Group::default().when(not(selected(part))), |p| {
        draw(p, false)
    });
}

/// The quadratic Bézier curve from `a` through `b` to `c`, `steps` points after `a`.
pub(crate) fn quad(a: Point, b: Point, c: Point, steps: usize) -> impl Iterator<Item = Point> {
    (1..=steps)
        .map(move |i| komponist_device_sdk::display::quadratic(a, b, c, i as f32 / steps as f32))
}

/// The well with its grid behind the mechanism.
fn background(painter: &mut Painter) {
    let [w, h] = metrics::SIZE.map(f32::from);
    painter.rectangle(
        [0.0, 0.0],
        [w, h],
        komponist_tokens::radius::M,
        Style::fill(role("well.default")),
    );
    let grid = role("line.1").opacity(metrics::GRID_OPACITY);
    for i in 1..20 {
        let x = i as f32 * metrics::GRID;
        painter.line([x, 0.0], [x, h], grid.clone(), 0.0);
    }
    for i in 1..=(h / metrics::GRID) as usize {
        let y = i as f32 * metrics::GRID;
        painter.line([0.0, y], [w, y], grid.clone(), 0.0);
    }
}

/// How a button looks while selected and while under the pointer: fill, outline, text.
pub(crate) type Look = fn(bool, bool) -> (Paint, Option<Paint>, Paint);

/// A part label (Forte proposal): dark and outlined in the track colour while selected.
pub(crate) fn part_look(selected: bool, hot: bool) -> (Paint, Option<Paint>, Paint) {
    let fill = if selected {
        role("surface.0")
    } else if hot {
        role("surface.4")
    } else {
        role("surface.2")
    };
    let bright = selected || hot;
    let outline = if bright { ink() } else { role("surface.4") };
    (
        fill,
        Some(outline),
        if bright { ink() } else { role("text.2") },
    )
}

/// A model button: raised while selected or under the pointer, outlined under it.
fn model_look(selected: bool, hot: bool) -> (Paint, Option<Paint>, Paint) {
    let bright = selected || hot;
    (
        role(if bright { "surface.4" } else { "surface.2" }),
        hot.then(|| role("text.1")),
        role(if bright { "text.1" } else { "text.2" }),
    )
}

/// Whether a button shows selected: known when the list is drawn, or by a condition.
pub(crate) enum Selected {
    Is(bool),
    When(Condition),
}

/// A button at `[x, y, w, h]` labelled `label`, under the pointer while target `target` is.
pub(crate) fn button(
    painter: &mut Painter,
    [x, y, w, h]: [f32; 4],
    label: &str,
    target: &str,
    selected: Selected,
    look: Look,
) {
    let states: Vec<(bool, Option<Condition>)> = match selected {
        Selected::Is(on) => vec![(on, None)],
        Selected::When(condition) => vec![
            (true, Some(condition.clone())),
            (false, Some(not(condition))),
        ],
    };
    for (on, when) in states {
        for hot in [true, false] {
            let pointer = if hot {
                hovered(target)
            } else {
                not(hovered(target))
            };
            let when = match &when {
                Some(condition) => Condition::All(vec![condition.clone(), pointer]),
                None => pointer,
            };
            let (fill, outline, text) = look(on, hot);
            painter.group(Group::default().when(when), |p| {
                let style = match outline {
                    Some(outline) => fill_and_stroke(fill, outline, 0.0),
                    None => Style::fill(fill),
                };
                p.rectangle([x, y], [x + w, y + h], komponist_tokens::radius::S, style);
                p.label(
                    [x + w * 0.5, y + h * 0.5],
                    label,
                    Alignment::Center,
                    TextStyle::Small,
                    text,
                );
            });
        }
    }
}

/// The model buttons and the strike button above both drawings.
fn buttons(painter: &mut Painter, values: &Values<'_>) {
    let model = values.model();
    for (index, key) in ["model-tine", "model-reed", "model-upright"]
        .into_iter()
        .enumerate()
    {
        let x = 8.0 + 57.0 * index as f32;
        // The device knows its model, so the selected look needs no condition.
        let on = model == index as u8;
        button(
            painter,
            [x, 8.0, 56.0, metrics::LABEL],
            key,
            key,
            Selected::Is(on),
            model_look,
        );
        painter.target(
            key,
            corners(x, 8.0, 56.0, metrics::LABEL),
            key,
            komponist_device_sdk::display::Action::Set {
                param_id: values.wire("model"),
                value: f64::from(index as u8),
            },
        );
    }
    strike(painter);
}

/// Strike: a raised button with a play mark, auditioning middle C, on both pages.
pub(crate) fn strike(painter: &mut Painter) {
    let [x, y, w, h] = [378.0, 8.0, 90.0, metrics::LABEL];
    let r = metrics::THUMB;
    painter.rectangle(
        [x, y],
        [x + w, y + h],
        komponist_tokens::radius::S,
        Style::fill(role("surface.3")),
    );
    painter.group(Group::default().when(hovered("strike")), |p| {
        p.rectangle(
            [x, y],
            [x + w, y + h],
            komponist_tokens::radius::S,
            Style::stroke(role("text.1"), 0.0),
        );
    });
    let (mx, my) = (x + 3.0 * r, y + h * 0.5);
    painter.polygon(
        vec![[mx - r, my - r], [mx + r, my], [mx - r, my + r]],
        Style::stroke(role("text.1"), 0.0),
    );
    painter.label(
        [x + w * 0.5 + 1.5 * r, my],
        "strike",
        Alignment::Center,
        TextStyle::Small,
        role("text.1"),
    );
    painter.target(
        "strike",
        corners(x, y, w, h),
        "strike",
        komponist_device_sdk::display::Action::Audition { key: 60 },
    );
}

/// The velocity response while a dynamics or curve slider moves, the decay while the decay
/// slider moves: normalized, independent of pitch and the sounding notes.
fn response(painter: &mut Painter, values: &Values<'_>) {
    use komponist_forte::motion::{decay_time, response_level};
    let [x, y, w, h] = metrics::RESPONSE;
    let inset = metrics::THUMB;
    let (left, right, top, bottom) = (x + inset, x + w - inset, y + inset, y + h - inset);
    let editing = |id: &str| Condition::Editing {
        param_id: values.wire(id),
    };
    let (dynamics, curve, decay) = (
        values.get("dynamics"),
        values.get("curve"),
        decay_time(values.get("decay")),
    );
    let velocity = Condition::Any(vec![editing("dynamics"), editing("curve")]);
    let fading = Condition::All(vec![editing("decay"), not(velocity.clone())]);
    for (when, level) in [
        (
            velocity,
            &(|u: f32| response_level(u, dynamics, curve)) as &dyn Fn(f32) -> f32,
        ),
        (fading, &|u: f32| (-3.2 * u / decay).exp()),
    ] {
        painter.group(Group::default().when(when), |p| {
            p.rectangle(
                [x, y],
                [x + w, y + h],
                komponist_tokens::radius::S,
                Style::fill(role("surface.2")),
            );
            p.line([left, bottom], [right, bottom], role("line.2"), 0.0);
            let points = (0..=80)
                .map(|i| {
                    let u = i as f32 / 80.0;
                    [
                        left + u * (right - left),
                        bottom - level(u) * (bottom - top),
                    ]
                })
                .collect();
            p.path(points, ink(), 1.5);
        });
    }
}

#[cfg(test)]
mod tests;
