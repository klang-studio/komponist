//! Mechanism diagrams and the model-dependent voicing controls.

use komponist_device_adapter::Parameters;
use komponist_device_sdk::display::{
    Action, Alignment, Axis, Condition, Group, INK, Paint, Painter, Style, TextStyle, Value, live,
};
use komponist_device_sdk::{
    LiveSource, Panel, SliderList, SliderRow, SliderSection, SliderTabs, TableLabels,
};
use komponist_i18n::Lang;
use komponist_model::params::ParamId;
use komponist_model::params::layout::{Cell, CellParam, TableEntry, ValueTable, WidgetKind};
use komponist_pipe::activity;

use super::{CORNER, MODELS, Text, canvas, heading, plain, wire};

const SIZE: [u16; 2] = [476, 200];
const COLUMNS: u8 = 8;
const SELECTOR: &str = "mechanism";
// Five equal component targets in the Precision console's eight-column canvas.
const PITCH: f32 = 92.;
const LINE: f32 = 1.6;
const CENTER_Y: f32 = 92.;
const HALF_WIDTH: f32 = 44.;
const PIPE_ORDER: [usize; 5] = [1, 2, 0, 3, 4];

type Part = (&'static str, Text, &'static [&'static str]);

const PARTS: [[Part; 5]; 4] = [
    [
        (
            "generator",
            Lang::pipe_works_generator,
            &["click", "leakage", "tuning"],
        ),
        ("scanner", Lang::pipe_scanner, &["scanner"]),
        (
            "amplifier",
            Lang::pipe_works_amplifier,
            &["drive", "volume"],
        ),
        (
            "rotor",
            Lang::pipe_rotor_speed,
            &["rotor_speed", "rotor_acceleration", "rotor_balance"],
        ),
        ("mics", Lang::pipe_rotor_mics, &["rotor_mics"]),
    ],
    [
        (
            "generator",
            Lang::pipe_works_generator,
            &["brightness", "vibrato_depth", "vibrato_rate"],
        ),
        ("bass", Lang::pipe_acc_bass, &["bass_level"]),
        (
            "amplifier",
            Lang::pipe_works_amplifier,
            &["drive", "volume"],
        ),
        (
            "rotor",
            Lang::pipe_rotor_speed,
            &["rotor_speed", "rotor_acceleration", "rotor_balance"],
        ),
        ("mics", Lang::pipe_rotor_mics, &["rotor_mics"]),
    ],
    [
        (
            "pipes",
            Lang::pipe_pipes,
            &["pipe_scale", "pipe_chiff", "pipe_noise"],
        ),
        (
            "wind",
            Lang::pipe_wind,
            &["wind_pressure", "wind_stability"],
        ),
        (
            "tremulant",
            Lang::pipe_works_tremulant,
            &["tremulant_depth", "tremulant_rate"],
        ),
        ("swell", Lang::pipe_swell, &["expression"]),
        ("tuning", Lang::pipe_tuning, &["temperament", "tuning"]),
    ],
    [
        (
            "reeds",
            Lang::pipe_acc_reeds,
            &["acc_response", "acc_musette", "tuning"],
        ),
        ("cassotto", Lang::pipe_acc_cassotto, &["acc_cassotto"]),
        (
            "bellows",
            Lang::pipe_acc_bellows,
            &["acc_breathing", "expression"],
        ),
        ("lower-reeds", Lang::pipe_works_lower_reeds, &[]),
        (
            "noise",
            Lang::pipe_works_noise,
            &["acc_air", "acc_key_noise"],
        ),
    ],
];

pub(super) fn install(panel: &mut Panel) {
    let extra = PARTS
        .iter()
        .flatten()
        .map(|(key, name, _)| (*key, *name))
        .chain([("harmonium", Lang::pipe_harmonium as Text)]);
    let mut definition = canvas("works", Lang::pipe_works, SIZE, extra, |id| {
        id == "acc_bass_level"
    });
    definition.live = Some(LiveSource {
        tap: activity::TAP.into(),
        channels: activity::CHANNELS.iter().map(|&name| name.into()).collect(),
    });
    panel.canvases.insert((1, 0), definition);

    // Use the same localized enum entries as the parameter controls on other pages.
    for key in ["scanner", "rotor_speed", "temperament"] {
        let id = ParamId::new(key);
        let entries = panel.choice_labels[&id].clone();
        panel.grid.value_tables.push(ValueTable {
            key: key.into(),
            params: vec![id],
            entries: entries
                .iter()
                .map(|labels| TableEntry {
                    label: labels[&panel.default_locale].clone(),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        });
        panel.table_labels.insert(
            key.into(),
            TableLabels {
                menu_entries: vec![None; entries.len()],
                entries,
                ..Default::default()
            },
        );
    }
    panel.row_bypasses.insert(
        ParamId::new("rotor_speed"),
        (
            ParamId::new("rotor_off"),
            super::super::labels(Lang::pipe_rotor_off),
        ),
    );
    panel.expand_knobs.insert((1, 3));
    let page = &mut panel.grid.pages[1];
    page.cols = 12;
    page.dividers.clear();
    page.cells = vec![
        Cell::span(0, 0, COLUMNS, 3, WidgetKind::Canvas, CellParam::None),
        parameter(COLUMNS, 0, 1, WidgetKind::Knob, "expression"),
        parameter(COLUMNS + 1, 0, 1, WidgetKind::Knob, "split"),
        Cell::span(
            COLUMNS + 2,
            0,
            2,
            1,
            WidgetKind::Dropdown,
            CellParam::PerValue {
                follows: "model".into(),
                ids: vec![None, None, None, Some("acc_build".into())],
            },
        ),
        Cell::span(COLUMNS, 1, 4, 2, WidgetKind::SliderList, CellParam::None),
    ];
    let id = ParamId::new("model");
    let options = PARTS.map(|parts| {
        parts
            .into_iter()
            .map(|(_, label, _)| super::super::labels(label))
            .collect()
    });
    panel
        .option_variants
        .insert(ParamId::new(SELECTOR), (id.clone(), options.to_vec()));
    panel.canvas_selectors.insert(ParamId::new(SELECTOR));
    panel.slider_lists.insert(
        (1, 4),
        SliderList {
            follows: None,
            tabs: Some(SliderTabs {
                key: SELECTOR,
                labels: super::super::labels(Lang::pipe_works),
                options: options[0].clone(),
            }),
            sections: (0..5)
                .map(|part| {
                    vec![SliderSection {
                        labels: None,
                        part: None,
                        rows: PARTS
                            .iter()
                            .enumerate()
                            .flat_map(|(model, parts)| {
                                let id = id.clone();
                                parts[part].2.iter().map(move |key| SliderRow {
                                    card_labels: match *key {
                                        "scanner" => Some(super::super::labels(Lang::param_mode)),
                                        "rotor_speed" => {
                                            Some(super::super::labels(Lang::pipe_card_speed))
                                        }
                                        _ => None,
                                    },
                                    shown_when: Some((id.clone(), model as f64, model as f64)),
                                    ..SliderRow::new(*key)
                                })
                            })
                            .collect(),
                    }]
                })
                .collect(),
            min_rows: 3,
        },
    );
}

fn parameter(col: u8, row: u8, width: u8, kind: WidgetKind, id: &str) -> Cell {
    Cell::span(col, row, width, 1, kind, CellParam::Id(ParamId::new(id)))
}

pub(super) fn draw(p: &mut Painter, params: &Parameters, model: usize) {
    p.rectangle(
        [0.0, 0.0],
        SIZE.map(f32::from),
        CORNER,
        Style::fill(Paint::role("surface.1")),
    );
    let harmonium = model == 3 && plain(params, "acc_build") != 0.;
    heading(
        p,
        12.,
        18.,
        if harmonium {
            "harmonium"
        } else {
            MODELS[model].0
        },
    );
    p.line([475., 10.], [475., 190.], Paint::role("line.2"), 1.);
    for (column, pipe_slot) in PIPE_ORDER.into_iter().enumerate() {
        // Keep the first selector option as the initial part, even where it sits in the middle.
        let slot = if model == 2 { pipe_slot } else { column };
        let key = PARTS[model][slot].0;
        let x = 54. + column as f32 * PITCH;
        let selected = Condition::Selected {
            selector: SELECTOR.into(),
            option: slot as u8,
        };
        for on in [false, true] {
            let when = if on {
                selected.clone()
            } else {
                Condition::Not(Box::new(selected.clone()))
            };
            p.group(Group::default().translate(x, CENTER_Y).when(when), |p| {
                if on {
                    p.rectangle(
                        [-HALF_WIDTH, -56.],
                        [HALF_WIDTH, 96.],
                        CORNER,
                        Style::fill(Paint::role("surface.2").mix(0.10)),
                    );
                    p.line([-HALF_WIDTH, 96.], [HALF_WIDTH, 96.], Paint::role(INK), 2.);
                }
                let ink = Paint::role(if on { INK } else { "text.2" });
                match model {
                    2 => pipes(p, slot, ink, params),
                    3 => reeds(p, slot, ink, harmonium),
                    _ => electric(p, slot, ink, model == 0),
                }
                p.label(
                    [0., 65.],
                    key,
                    Alignment::Center,
                    TextStyle::Small,
                    Paint::role(if on { "text.1" } else { "text.2" }),
                );
            });
        }
        let (left, right) = (x - HALF_WIDTH, x + HALF_WIDTH);
        let bass = slot == 3 && model == 3 && !harmonium;
        let bottom = if bass { 166. } else { 188. };
        p.target(
            format!("part-{key}"),
            vec![[left, 36.], [right, 36.], [right, bottom], [left, bottom]],
            key,
            Action::Select {
                selector: SELECTOR.into(),
                option: slot as u8,
            },
        );
        if bass {
            let level = plain(params, "acc_bass_level") as f32;
            p.line(
                [x - 36., 177.],
                [x + 36., 177.],
                Paint::role("surface.5"),
                3.,
            );
            if level > 0. {
                p.line(
                    [x - 36., 177.],
                    [x - 36. + level * 72., 177.],
                    Paint::role(INK),
                    3.,
                );
            }
            p.circle(
                [x - 36. + level * 72., 177.],
                4.,
                Style::fill(Paint::role("text.1")),
            );
            super::target(
                p,
                "acc_bass_level",
                [left, 167.],
                [right, 191.],
                Action::Drag {
                    x: Some(Axis {
                        param_id: wire(params, "acc_bass_level"),
                        per_unit: 1. / 72.,
                    }),
                    y: None,
                },
            );
        }
    }
}

// Icon paths use local coordinates about the center of the selected component.
// Live transforms stay on the host side, independent of parameter/display refresh.
fn wave(p: &mut Painter, ink: Paint, cycles: f32) {
    let points = (0..=60)
        .map(|i| {
            let phase = i as f32 / 60.;
            [
                phase * 60. - 30.,
                (phase * std::f32::consts::TAU * cycles).sin() * 14.,
            ]
        })
        .collect();
    p.path(points, ink, LINE);
}

fn pipes(p: &mut Painter, slot: usize, ink: Paint, params: &Parameters) {
    match slot {
        0 => {
            for (i, id) in komponist_pipe::pipe_register_params().enumerate() {
                let x = (i as f32 - 6.5) * 5.;
                let top = -36. + x.abs() * 1.1;
                let paint = if plain(params, id) != 0. {
                    Paint::role(INK)
                } else {
                    ink.clone()
                };
                p.rectangle([x - 1.6, top], [x + 1.6, 30.], 1., Style::stroke(paint, 1.));
                p.line([x - 1.6, 21.], [x + 1.6, 21.], ink.clone(), 1.);
            }
            p.line([-36., 35.], [36., 35.], ink, LINE);
        }
        1 => p.group(
            Group::default().translate(0., Value::Live(live("wind-travel"))),
            |p| {
                for j in 0..3 {
                    let y = (j - 1) as f32 * 15.;
                    p.path(
                        vec![
                            [-28. + j as f32 * 4., y],
                            [16., y],
                            [21., y - 2.],
                            [23., y - 6.],
                            [21., y - 10.],
                            [16., y - 11.],
                            [12., y - 9.],
                        ],
                        ink.clone(),
                        LINE,
                    );
                }
            },
        ),
        2 => {
            wave(p, ink.clone(), 2.);
            p.group(
                Group::default().rotate([0., 24.], Value::Live(live("tremulant"))),
                |p| {
                    p.line([-28., 24.], [28., 24.], ink.clone(), LINE);
                    p.circle([6., 24.], 3., Style::stroke(ink, LINE));
                },
            );
        }
        3 => {
            p.rectangle(
                [-23., -28.],
                [23., 28.],
                CORNER,
                Style::stroke(ink.clone(), LINE),
            );
            for j in 0..5 {
                let y = j as f32 * 10. - 16.;
                p.line([-16., y], [16., y - 7.], ink.clone(), 3.);
            }
        }
        _ => {
            p.path(
                vec![
                    [-13., -30.],
                    [-13., 0.],
                    [-10., 7.],
                    [0., 11.],
                    [10., 7.],
                    [13., 0.],
                    [13., -30.],
                ],
                ink.clone(),
                3.,
            );
            p.line([0., 11.], [0., 30.], ink, 3.);
        }
    }
}

fn reeds(p: &mut Painter, slot: usize, ink: Paint, harmonium: bool) {
    match slot {
        0 | 3 => {
            let count = if slot == 0 {
                5
            } else if harmonium {
                2
            } else {
                3
            };
            for (bank, channel) in [
                "reed-high",
                "reed-upper",
                "reed-middle",
                "reed-lower",
                "reed-low",
            ]
            .into_iter()
            .take(count)
            .enumerate()
            {
                let y = 14. * (bank as f32 - (count - 1) as f32 * 0.5);
                p.rectangle(
                    [-27., y - 5.],
                    [27., y + 5.],
                    2.,
                    Style::stroke(ink.clone(), LINE),
                );
                let tip = [20. - bank as f32 * 4., y];
                p.line([-22., y], tip, ink.clone(), LINE);
                p.circle([-21., y], 1.6, Style::fill(ink.clone()));
                if slot == 0 {
                    p.line(
                        [-22., y],
                        tip,
                        Paint::role(INK).opacity(Value::Live(live(channel))),
                        4.,
                    );
                }
            }
        }
        1 => p.path(
            vec![
                [-21., -26.],
                [20., -26.],
                [20., 26.],
                [-21., 26.],
                [-21., -12.],
                [6., -12.],
                [6., 12.],
                [-7., 12.],
                [-7., 2.],
            ],
            ink,
            2.,
        ),
        2 => p.group(
            Group::default().translate(Value::Live(live("bellows-travel")), 0.),
            |p| {
                for fold in 0..6 {
                    let x = fold as f32 * 8. - 24.;
                    p.path(
                        vec![
                            [x, -22.],
                            [x + 4., -28.],
                            [x + 8., -22.],
                            [x + 8., 22.],
                            [x + 4., 28.],
                            [x, 22.],
                            [x, -22.],
                        ],
                        ink.clone(),
                        LINE,
                    );
                    p.line([x + 4., -26.], [x + 4., 26.], ink.clone(), 1.);
                }
            },
        ),
        _ => {
            for (i, h) in [
                2., 6., 3., 11., 7., 18., 14., 25., 9., 16., 6., 11., 4., 5., 2.,
            ]
            .into_iter()
            .enumerate()
            {
                let x = i as f32 * 4. - 28.;
                p.line([x, -h], [x, h], ink.clone(), LINE);
            }
        }
    }
}

fn electric(p: &mut Painter, slot: usize, ink: Paint, tonewheel: bool) {
    match slot {
        0 if tonewheel => p.group(
            Group::default().rotate([0., 0.], Value::Live(live("wheel"))),
            |p| {
                let points = (0..80)
                    .map(|i| {
                        let a = std::f32::consts::TAU * i as f32 / 80.;
                        let r = if i % 4 < 2 { 26. } else { 21. };
                        [r * a.cos(), r * a.sin()]
                    })
                    .collect();
                p.polygon(points, Style::stroke(ink.clone(), LINE));
                for r in [4., 11.] {
                    p.circle([0., 0.], r, Style::stroke(ink.clone(), LINE));
                }
            },
        ),
        0 => p.path(
            vec![
                [-30., 12.],
                [-21., 12.],
                [-21., -12.],
                [-6., -12.],
                [-6., 12.],
                [9., 12.],
                [9., -12.],
                [24., -12.],
                [24., 12.],
                [30., 12.],
            ],
            ink,
            2.,
        ),
        1 => {
            wave(p, ink.clone(), if tonewheel { 2. } else { 1. });
            if tonewheel {
                p.line([-29., 24.], [29., 24.], ink.clone(), LINE);
                p.group(
                    Group::default().rotate([0., 24.], Value::Live(live("scanner"))),
                    |p| p.circle([9., 24.], 3., Style::stroke(ink, LINE)),
                );
            }
        }
        2 => {
            p.path(
                vec![
                    [-30., 0.],
                    [-18., 0.],
                    [-18., -23.],
                    [21., 0.],
                    [-18., 23.],
                    [-18., 0.],
                ],
                ink.clone(),
                LINE,
            );
            p.line([21., 0.], [30., 0.], ink, LINE);
        }
        3 => {
            p.line([0., 10.], [0., -17.], ink.clone(), LINE);
            p.group(
                Group::default().rotate([0., -18.], Value::Live(live("horn"))),
                |p| {
                    p.polygon(
                        vec![
                            [-26., -30.],
                            [-26., -6.],
                            [-5., -15.],
                            [5., -15.],
                            [26., -6.],
                            [26., -30.],
                            [5., -21.],
                            [-5., -21.],
                        ],
                        Style::stroke(ink.clone(), 2.),
                    );
                },
            );
            for y in [18., 26.] {
                p.ellipse([0., y], [24., 8.], Style::stroke(ink.clone(), LINE));
            }
            p.group(
                Group::default().rotate([0., 22.], Value::Live(live("drum"))),
                |p| {
                    p.line([-15., 22.], [15., 22.], ink, LINE);
                },
            );
        }
        _ => {
            for x in [-14., 14.] {
                p.group(Group::default().rotate([0., 0.], x).translate(x, 0.), |p| {
                    p.rectangle(
                        [-7., -22.],
                        [7., 7.],
                        CORNER,
                        Style::stroke(ink.clone(), LINE),
                    );
                    p.path(
                        vec![[-11., -6.], [-11., 7.], [0., 13.], [11., 7.], [11., -6.]],
                        ink.clone(),
                        LINE,
                    );
                    p.line([0., 13.], [0., 24.], ink.clone(), LINE);
                });
            }
        }
    }
}
