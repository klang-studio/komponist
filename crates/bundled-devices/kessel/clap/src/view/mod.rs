//! The Kessel Anatomie card. The CLAP bundle owns geometry, interaction and the live channels.

mod acoustic;
mod circuit;
mod metrics;
mod panel;

use komponist_device_adapter::Parameters;
use komponist_device_sdk::display::{
    Action, Alignment, Axis, Condition, Display, Group, INK, Paint, Painter, Point, Style,
    TextStyle, Value, live,
};
use komponist_kessel::SPEC;

pub(super) fn install(panel: &mut komponist_device_sdk::Panel) {
    panel.grid = panel::layout(panel, komponist_i18n::Lang::En);
    use komponist_model::params::layout::CellParam;
    panel.card_labels.retain(|id, _| {
        let matches = |key: &str| {
            key == id.as_str()
                || ["1", "2", "3"]
                    .iter()
                    .any(|tom| key.replace("{tom}", tom) == id.as_str())
        };
        panel
            .grid
            .pages
            .iter()
            .flat_map(|page| &page.cells)
            .any(|cell| match &cell.param {
                CellParam::Id(param) => param == id,
                CellParam::Template(key) => matches(key),
                CellParam::PerValue { ids, .. } => ids.iter().flatten().any(|key| matches(key)),
                _ => false,
            })
    });
    panel::declare(panel);
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Drum {
    Kick,
    Snare,
    Hats,
    Toms,
    Ride,
    Crash,
}

impl Drum {
    const ALL: [Self; 6] = [
        Self::Kick,
        Self::Snare,
        Self::Hats,
        Self::Toms,
        Self::Ride,
        Self::Crash,
    ];

    fn key(self) -> &'static str {
        match self {
            Self::Kick => "kick",
            Self::Snare => "snare",
            Self::Hats => "hats",
            Self::Toms => "toms",
            Self::Ride => "ride",
            Self::Crash => "crash",
        }
    }

    fn detail(self) -> &'static str {
        match self {
            Self::Kick => "kick-detail",
            Self::Snare => "snare-detail",
            Self::Hats => "hat-detail",
            Self::Toms => "tom-detail",
            Self::Ride => "ride-detail",
            Self::Crash => "crash-detail",
        }
    }

    fn model(self, values: &Values<'_>) -> u8 {
        values.get(&format!("{}_model", self.key())) as u8
    }

    fn variants(self) -> (&'static str, &'static [(&'static str, u8)]) {
        match self {
            Self::Kick => ("articulation", &[("kick", 36)]),
            Self::Snare => (
                "snare-articulation",
                &[
                    ("hit", 38),
                    ("rimshot", 40),
                    ("crossstick", 37),
                    ("clap", 39),
                ],
            ),
            Self::Hats => (
                "hat-articulation",
                &[("closed", 42), ("open", 46), ("pedal", 44)],
            ),
            Self::Toms => ("tom", &[("tom1", 48), ("tom2", 45), ("tom3", 43)]),
            Self::Ride => ("ride-articulation", &[("bow", 51), ("bell", 53)]),
            Self::Crash => ("articulation", &[("crash", 49)]),
        }
    }

    fn energy(self, variation: usize) -> &'static str {
        match self {
            Self::Toms => ["tom1", "tom2", "tom3"][variation],
            Self::Snare if variation == 3 => "clap",
            other => other.key(),
        }
    }
}

#[derive(Clone, Copy)]
struct Voice {
    drum: Drum,
    prefix: &'static str,
    energy: &'static str,
    key: u8,
}

impl Voice {
    fn clap(self) -> bool {
        self.key == 39
    }
}

struct Values<'a> {
    get: &'a dyn Fn(&str) -> f64,
    wire: &'a dyn Fn(&str) -> Option<u32>,
}

impl Values<'_> {
    fn get(&self, id: &str) -> f32 {
        (self.get)(id) as f32
    }

    fn norm(&self, id: &str) -> f32 {
        SPEC.wire(&komponist_model::params::ParamId::new(id))
            .map_or(0.0, |index| {
                SPEC.params()[index as usize].to_normalized((self.get)(id)) as f32
            })
    }

    fn wire(&self, id: &str) -> u32 {
        (self.wire)(id).unwrap_or_else(|| panic!("Kessel declares {id}"))
    }
}

pub(super) fn paint(params: &Parameters, display: &mut Display) {
    draw(
        &Values {
            get: &|id| params.plain_value_by_id(id).unwrap_or_default(),
            wire: &|id| params.wire_id(id),
        },
        display,
    );
}

fn draw(values: &Values<'_>, display: &mut Display) {
    display.canvas("kit", |p| {
        background(p);
        acoustic::kit(p, values);
        menu(p);
    });
    for drum in Drum::ALL {
        let model = drum.model(values);
        display.canvas(drum.key(), |p| {
            background(p);
            let (selector, variants) = drum.variants();
            for (index, &(_, key)) in variants.iter().enumerate() {
                let draw = |p: &mut Painter| {
                    let voice = Voice {
                        drum,
                        prefix: if drum == Drum::Toms {
                            ["tom1", "tom2", "tom3"][index]
                        } else {
                            drum.key()
                        },
                        energy: drum.energy(index),
                        key,
                    };
                    if model == 0 {
                        acoustic::part(p, values, voice);
                    } else {
                        circuit::part(p, values, voice, model == 2);
                    }
                    audition(p, key);
                };
                if variants.len() == 1 {
                    draw(p);
                } else {
                    p.group(Group::default().when(selected(selector, index)), draw);
                }
            }
            toolbar(p, drum, values, model);
            menu(p);
        });
    }
}

fn selected(selector: &str, index: usize) -> Condition {
    Condition::Selected {
        selector: selector.into(),
        option: index as u8,
    }
}

fn role(role: &str) -> Paint {
    Paint::role(role)
}

fn ink() -> Paint {
    role(INK)
}

fn outlined(fill: Paint, stroke: Paint, width: f32) -> Style {
    Style {
        fill: Some(fill),
        stroke: Some(stroke),
        width,
        dash: None,
    }
}

fn corners([x, y, w, h]: [f32; 4]) -> Vec<Point> {
    vec![[x, y], [x + w, y], [x + w, y + h], [x, y + h]]
}

fn box_at(p: &mut Painter, [x, y, w, h]: [f32; 4], style: Style) {
    p.rectangle([x, y], [x + w, y + h], komponist_tokens::radius::S, style);
}

fn label(p: &mut Painter, at: Point, key: &str, paint: Paint) {
    p.label(at, key, Alignment::Center, TextStyle::Ui, paint);
}

fn glow(p: &mut Painter, energy: &str, draw: impl FnOnce(&mut Painter)) {
    p.group(Group::default().opacity(Value::Live(live(energy))), draw);
}

fn background(p: &mut Painter) {
    let [w, h] = metrics::SIZE.map(f32::from);
    box_at(p, [0.0, 0.0, w, h], Style::fill(role("well.default")));
    let grid = role("line.1").opacity(metrics::GRID_OPACITY);
    let step = metrics::GRID;
    for i in 1..(w / step) as u16 {
        let x = f32::from(i) * step;
        p.line([x, 0.0], [x, h], grid.clone(), 0.0);
    }
    for i in 1..(h / step) as u16 {
        let y = f32::from(i) * step;
        p.line([0.0, y], [w, y], grid.clone(), 0.0);
    }
}

fn menu(p: &mut Painter) {
    p.target(
        "part-menu",
        corners(metrics::MENU),
        "part-menu",
        Action::PartMenu,
    );
}

fn audition(p: &mut Painter, key: u8) {
    let y = metrics::TOOLBAR_TOP;
    let h = metrics::TOOLBAR_HEIGHT;
    box_at(p, [8.0, y, h, h], Style::fill(role("surface.3")));
    p.polygon(
        vec![[16.0, y + 6.0], [23.0, y + 11.0], [16.0, y + 16.0]],
        Style::stroke(role("text.1"), 1.0),
    );
    p.target(
        format!("strike-{key}"),
        corners([8.0, y, h, h]),
        "strike",
        Action::Audition { key },
    );
}

fn button(p: &mut Painter, id: &str, rect: [f32; 4], active: bool) {
    let [x, y, w, h] = rect;
    box_at(
        p,
        rect,
        Style::fill(role(if active { "surface.4" } else { "surface.2" })),
    );
    label(
        p,
        [x + w * 0.5, y + h * 0.5],
        id,
        role(if active { "text.1" } else { "text.2" }),
    );
}

fn toolbar(p: &mut Painter, drum: Drum, values: &Values<'_>, model: u8) {
    let y = metrics::TOOLBAR_TOP;
    let h = metrics::TOOLBAR_HEIGHT;
    let (selector, variants) = drum.variants();
    if variants.len() > 1 && drum != Drum::Toms {
        for (index, &(label, _)) in variants.iter().enumerate() {
            let rect = [36.0 + index as f32 * 60.0, y, 58.0, h];
            let short = match label {
                "rimshot" => "short-rim",
                "crossstick" => "short-crossstick",
                other => other,
            };
            let condition = selected(selector, index);
            p.group(Group::default().when(condition.clone()), |p| {
                button(p, short, rect, true)
            });
            p.group(
                Group::default().when(Condition::Not(Box::new(condition))),
                |p| button(p, short, rect, false),
            );
            p.target(
                label,
                corners(rect),
                label,
                Action::Select {
                    selector: selector.into(),
                    option: index as u8,
                },
            );
        }
    }
    let wire = values.wire(&format!("{}_model", drum.key()));
    for (index, (key, x, w)) in [
        ("acoustic", 300.0, 70.0),
        ("analog", 372.0, 60.0),
        ("fm", 434.0, 34.0),
    ]
    .into_iter()
    .enumerate()
    {
        let rect = [x, y, w, h];
        button(p, key, rect, usize::from(model) == index);
        p.target(
            key,
            corners(rect),
            key,
            Action::Set {
                param_id: wire,
                value: index as f64,
            },
        );
    }
}

fn handle(p: &mut Painter, values: &Values<'_>, param: &str, first: Point, key: u8) {
    drag_point(p, values, param, first, metrics::POINT_TRAVEL, key);
}

fn drag_point(
    p: &mut Painter,
    values: &Values<'_>,
    param: &str,
    first: Point,
    travel: f32,
    key: u8,
) {
    axis_handle(p, values, param, first, [travel, 0.0], key);
}

/// The visible point and pointer sensitivity share the same signed travel.
fn axis_handle(
    p: &mut Painter,
    values: &Values<'_>,
    param: &str,
    first: Point,
    travel: Point,
    key: u8,
) {
    let position = values.norm(param);
    let x = first[0] + position * travel[0];
    let y = first[1] + position * travel[1];
    let axis = |distance: f32| {
        (distance != 0.0).then(|| Axis {
            param_id: values.wire(param),
            per_unit: distance.recip(),
        })
    };
    let r = metrics::POINT_HIT;
    p.circle([x, y], metrics::POINT_RADIUS, Style::fill(role("text.1")));
    p.target(
        format!("handle-{key}"),
        corners([x - r, y - r, 2.0 * r, 2.0 * r]),
        param,
        Action::Drag {
            x: axis(travel[0]),
            y: axis(travel[1]),
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use komponist_device_sdk::display::{DisplayList, Shape};
    use komponist_i18n::Lang;
    use komponist_model::params::ParamId;

    fn assert_panel_parameter_coverage(panel: &komponist_device_sdk::Panel) {
        use komponist_device_core::testing::assert_every_param_on_the_card_with_layout;
        use komponist_model::params::ParamContext;

        // Model switches and some part controls are edited by the canvas itself.
        let mut canvas_parameters = std::collections::BTreeSet::new();
        let wire = |id: &str| SPEC.wire(&ParamId::new(id));
        for index in 0..SPEC.presets().len() {
            let preset = SPEC.preset_values(index).unwrap();
            let value = |id: &str| preset[wire(id).unwrap() as usize];
            let mut display = Display::default();
            draw(
                &Values {
                    get: &value,
                    wire: &wire,
                },
                &mut display,
            );
            display.finish().visit_actions(|action| {
                canvas_parameters.extend(
                    action
                        .parameter_ids()
                        .map(|id| &SPEC.params()[id as usize].id),
                );
            });
        }
        let contexts = [1, 2, 3].map(|tom| ParamContext::new().with("tom", tom));
        assert_every_param_on_the_card_with_layout(
            &SPEC,
            &panel.grid,
            &contexts,
            panel.slider_row_parameters().chain(canvas_parameters),
        );
    }

    #[test]
    fn every_parameter_is_editable_on_the_authored_card() {
        let panel = <crate::KesselPlugin as komponist_device_sdk::NativeClapLayout>::panel();
        assert_panel_parameter_coverage(&panel);
    }

    #[test]
    #[should_panic(expected = "kessel: tom1_tune is not on the card")]
    fn card_coverage_rejects_a_missing_template() {
        use komponist_model::params::layout::CellParam;

        let mut panel = <crate::KesselPlugin as komponist_device_sdk::NativeClapLayout>::panel();
        for page in &mut panel.grid.pages {
            page.cells.retain(
                |cell| !matches!(&cell.param, CellParam::Template(id) if id == "tom{tom}_tune"),
            );
        }
        assert_panel_parameter_coverage(&panel);
    }

    #[test]
    #[should_panic(expected = "kessel: tom1_analog_noise is not on the card")]
    fn card_coverage_rejects_a_missing_value_variant() {
        use komponist_model::params::layout::CellParam;

        let mut panel = <crate::KesselPlugin as komponist_device_sdk::NativeClapLayout>::panel();
        for cell in panel.grid.pages.iter_mut().flat_map(|page| &mut page.cells) {
            if let CellParam::PerValue { ids, .. } = &mut cell.param {
                for id in ids {
                    if id.as_deref() == Some("tom{tom}_analog_noise") {
                        *id = None;
                    }
                }
            }
        }
        assert_panel_parameter_coverage(&panel);
    }

    #[test]
    #[should_panic(expected = "kessel: kick_fm_time is not on the card")]
    fn card_coverage_rejects_a_missing_slider_row() {
        let mut panel = <crate::KesselPlugin as komponist_device_sdk::NativeClapLayout>::panel();
        for section in panel
            .slider_lists
            .values_mut()
            .flat_map(|list| list.sections.iter_mut().flatten())
        {
            section
                .rows
                .retain(|row| row.param.as_str() != "kick_fm_time");
        }
        assert_panel_parameter_coverage(&panel);
    }

    #[test]
    fn every_factory_kit_produces_valid_bilingual_display_lists() {
        let panel = <crate::KesselPlugin as komponist_device_sdk::NativeClapLayout>::panel();
        for index in 0..SPEC.presets().len() {
            let preset = SPEC.preset_values(index).unwrap();
            let wire = |id: &str| SPEC.wire(&ParamId::new(id));
            let value = |id: &str| preset[wire(id).unwrap() as usize];
            let mut display = Display::default();
            draw(
                &Values {
                    get: &value,
                    wire: &wire,
                },
                &mut display,
            );
            let display = display.finish();
            let bytes = display.encode().expect("bounded, valid Kessel display");
            let display = DisplayList::decode(&bytes).unwrap();
            assert_eq!(display.frames.len(), 7);
            for (page, frame) in display.frames.iter().enumerate() {
                let canvas = &panel.canvases[&(page, 0)];
                assert_eq!(canvas.key, frame.key);
                let mut shapes: Vec<_> = frame.shapes.iter().collect();
                while let Some(shape) = shapes.pop() {
                    let key = match shape {
                        Shape::Group { children, .. } => {
                            shapes.extend(children);
                            continue;
                        }
                        Shape::Target { label, .. } => label,
                        Shape::Text {
                            text: komponist_device_sdk::display::Text::Label(label),
                            ..
                        } => label,
                        _ => continue,
                    };
                    for lang in Lang::ALL {
                        assert!(!canvas.labels[key][lang.code()].is_empty(), "{key}");
                    }
                }
            }
        }
    }
}
