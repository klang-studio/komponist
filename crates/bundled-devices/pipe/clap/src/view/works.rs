//! Mechanism diagrams and the model-dependent voicing controls.

use komponist_device_adapter::Parameters;
use komponist_device_sdk::display::{
    Action, Axis, Condition, Group, INK, Paint, Painter, Style, Value, live,
};
use komponist_device_sdk::{LiveSource, Panel, SliderList, SliderRow, SliderSection, SliderTabs};
use komponist_i18n::Lang;
use komponist_model::params::ParamId;
use komponist_model::params::layout::{Cell, CellParam, WidgetKind};
use komponist_pipe::activity;

use super::{CORNER, Text, canvas, label, model_switch, plain, wire};

const SIZE: [u16; 2] = [476, 200];
const COLUMNS: u8 = 8;
const SELECTOR: &str = "mechanism";
const LINE: f32 = 1.0;
const PIPES_ORIGIN: [f32; 2] = [157.0, 170.0];
const PIPE_RUN: f32 = 17.0;
const BANK_START: [f32; 2] = [24.0, 48.0];
const BANK_GAP: f32 = 27.0;
const ROTOR_CENTER: [f32; 2] = [368.0, 87.0];

type Part = (&'static str, Text, &'static [&'static str]);

const PARTS: [[Part; 5]; 4] = [
    [
        (
            "generator",
            Lang::pipe_works_generator,
            &["click", "leakage", "tuning"],
        ),
        ("scanner", Lang::pipe_scanner, &[]),
        (
            "amplifier",
            Lang::pipe_works_amplifier,
            &["drive", "volume"],
        ),
        (
            "rotor",
            Lang::pipe_rotor_speed,
            &["rotor_acceleration", "rotor_balance"],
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
            &["rotor_acceleration", "rotor_balance"],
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
        ("swell", Lang::pipe_swell, &[]),
        ("tuning", Lang::pipe_tuning, &["tuning"]),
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
    let extra = PARTS.iter().flatten().map(|(key, name, _)| (*key, *name));
    let mut definition = canvas("works", Lang::pipe_works, SIZE, extra, |id| {
        id == "acc_bass_level"
    });
    definition.live = Some(LiveSource {
        tap: activity::TAP.into(),
        channels: activity::CHANNELS.iter().map(|&name| name.into()).collect(),
    });
    panel.canvases.insert((1, 0), definition);

    let page = &mut panel.grid.pages[1];
    page.cols = 12;
    page.dividers.clear();
    page.cells = vec![
        Cell::span(0, 0, COLUMNS, 3, WidgetKind::Canvas, CellParam::None),
        parameter(COLUMNS, 0, 1, WidgetKind::Knob, "expression"),
        parameter(COLUMNS + 1, 0, 1, WidgetKind::Knob, "split"),
        Cell::half(
            COLUMNS + 2,
            0,
            2,
            komponist_model::params::layout::Half::Top,
            WidgetKind::Dropdown,
            CellParam::PerValue {
                follows: "model".into(),
                ids: ["scanner", "rotor_speed", "temperament", "acc_build"]
                    .map(|key| Some(key.to_owned()))
                    .into(),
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
    match model {
        0 | 1 => electric(p, model),
        2 => pipes(p, params),
        _ => reeds(p, params),
    }
    model_switch(p, params, model, 181.0);
}

fn part(p: &mut Painter, model: usize, slot: usize, min: [f32; 2], max: [f32; 2]) {
    let (key, _, _) = PARTS[model][slot];
    p.rectangle(min, max, CORNER, Style::stroke(Paint::role("text.3"), LINE));
    p.group(
        Group::default().when(Condition::Selected {
            selector: SELECTOR.into(),
            option: slot as u8,
        }),
        |p| {
            p.rectangle(min, max, CORNER, Style::stroke(Paint::role(INK), LINE));
        },
    );
    label(p, [(max[0] + min[0]) * 0.5, max[1] + 10.0], key, false);
    p.target(
        format!("part-{key}"),
        vec![min, [max[0], min[1]], max, [min[0], max[1]]],
        key,
        Action::Select {
            selector: SELECTOR.into(),
            option: slot as u8,
        },
    );
}

fn connection(p: &mut Painter, from: [f32; 2], to: [f32; 2]) {
    p.line(from, to, Paint::role("text.3"), LINE);
}

fn pipes(p: &mut Painter, params: &Parameters) {
    part(p, 2, 1, [12.0, 116.0], [100.0, 167.0]);
    for y in [127.0, 139.0, 151.0] {
        connection(p, [18.0, y], [92.0, y]);
    }
    part(p, 2, 2, [107.0, 139.0], [140.0, 164.0]);
    p.group(
        Group::default().rotate([123.0, 151.0], Value::Live(live("tremulant"))),
        |p| {
            connection(p, [113.0, 151.0], [133.0, 151.0]);
        },
    );
    part(p, 2, 0, [148.0, 60.0], [392.0, 175.0]);
    p.rectangle(
        [149.0, 168.0],
        [389.0, 176.0],
        CORNER,
        Style::fill(Paint::role(INK).mix(0.35)),
    );
    p.group(
        Group::default().translate(0.0, Value::Live(live("wind-travel"))),
        |p| {
            p.rectangle(
                [10.0, 105.0],
                [102.0, 114.0],
                CORNER,
                Style::fill(Paint::role(INK)),
            );
        },
    );
    for (index, id) in komponist_pipe::pipe_register_params().enumerate() {
        let reach = [102.0, 82.0, 59.0, 49.0, 37.0, 22.0, 73.0][index % 7];
        let x = PIPES_ORIGIN[0] + PIPE_RUN * index as f32;
        let y = PIPES_ORIGIN[1];
        p.rectangle(
            [x, y - reach],
            [x + 8.0, y],
            CORNER,
            Style::stroke(
                Paint::role(if plain(params, id) != 0.0 {
                    INK
                } else {
                    "text.3"
                }),
                LINE,
            ),
        );
    }
    part(p, 2, 3, [150.0, 40.0], [260.0, 54.0]);
    part(p, 2, 4, [404.0, 113.0], [458.0, 167.0]);
    p.circle(
        [431.0, 140.0],
        24.0,
        Style::stroke(Paint::role("text.3"), LINE),
    );
}

fn reeds(p: &mut Painter, params: &Parameters) {
    part(p, 3, 0, [11.0, 40.0], [188.0, 173.0]);
    for (bank, channel) in [
        "reed-high",
        "reed-upper",
        "reed-middle",
        "reed-lower",
        "reed-low",
    ]
    .into_iter()
    .enumerate()
    {
        let y = BANK_START[1] + bank as f32 * BANK_GAP;
        p.rectangle(
            [BANK_START[0], y],
            [177.0, y + 15.0],
            CORNER,
            Style::stroke(Paint::role("text.3"), LINE),
        );
        let ink = Paint::role(INK).opacity(Value::Live(live(channel)));
        p.rectangle(
            [BANK_START[0] + 8.0, y + 4.0],
            [165.0, y + 11.0],
            CORNER,
            Style::fill(ink),
        );
    }
    part(p, 3, 1, [198.0, 98.0], [247.0, 173.0]);
    part(p, 3, 2, [259.0, 49.0], [304.0, 173.0]);
    p.group(
        Group::default().translate(Value::Live(live("bellows-travel")), 0.0),
        |p| {
            p.path(
                (0_u8..10)
                    .map(|fold| {
                        [
                            275.0 + f32::from(fold % 2) * 10.0,
                            55.0 + 12.0 * f32::from(fold),
                        ]
                    })
                    .collect(),
                Paint::role(INK),
                LINE,
            );
        },
    );
    part(p, 3, 3, [325.0, 90.0], [462.0, 173.0]);
    if plain(params, "acc_build") == 0.0 {
        for y in [104.0, 122.0, 140.0] {
            connection(p, [339.0, y], [450.0, y]);
        }
        let min = [339.0, 148.0];
        let max = [450.0, 167.0];
        p.rectangle(min, max, CORNER, Style::stroke(Paint::role("text.3"), LINE));
        let level = plain(params, "acc_bass_level") as f32;
        p.rectangle(
            min,
            [min[0] + (max[0] - min[0]) * level, max[1]],
            CORNER,
            Style::fill(Paint::role(INK).opacity(0.35)),
        );
        label(p, [395.0, 157.0], "acc_bass_level", false);
        super::target(
            p,
            "acc_bass_level",
            min,
            max,
            Action::Drag {
                x: Some(Axis {
                    param_id: wire(params, "acc_bass_level"),
                    per_unit: 1.0 / (max[0] - min[0]),
                }),
                y: None,
            },
        );
    } else {
        for y in [113.0, 147.0] {
            connection(p, [339.0, y], [450.0, y]);
        }
    }
    part(p, 3, 4, [13.0, 14.0], [99.0, 30.0]);
}

fn electric(p: &mut Painter, model: usize) {
    part(p, model, 0, [19.0, 73.0], [107.0, 132.0]);
    if model == 0 {
        p.group(
            Group::default().rotate([63.0, 102.0], Value::Live(live("wheel"))),
            |p| {
                let points = (0..36)
                    .map(|tooth| {
                        let angle = std::f32::consts::TAU * tooth as f32 / 36.0;
                        let radius = if tooth % 2 == 0 { 22.0 } else { 27.0 };
                        [63.0 + radius * angle.cos(), 102.0 + radius * angle.sin()]
                    })
                    .collect();
                p.polygon(points, Style::stroke(Paint::role(INK), LINE));
            },
        );
    } else {
        p.path(
            vec![
                [31.0, 106.0],
                [44.0, 106.0],
                [44.0, 94.0],
                [58.0, 94.0],
                [58.0, 106.0],
                [72.0, 106.0],
                [72.0, 94.0],
                [92.0, 94.0],
            ],
            Paint::role(INK),
            LINE,
        );
    }
    connection(p, [107.0, 102.0], [130.0, 102.0]);
    part(p, model, 1, [130.0, 79.0], [192.0, 126.0]);
    if model == 0 {
        p.group(
            Group::default().rotate([161.0, 102.0], Value::Live(live("scanner"))),
            |p| {
                connection(p, [161.0, 102.0], [161.0, 88.0]);
            },
        );
    }
    connection(p, [192.0, 102.0], [219.0, 102.0]);
    part(p, model, 2, [219.0, 76.0], [285.0, 132.0]);
    p.circle([252.0, 102.0], 15.0, Style::stroke(Paint::role(INK), LINE));
    connection(p, [285.0, 102.0], [329.0, 102.0]);
    part(p, model, 3, [329.0, 48.0], [406.0, 167.0]);
    p.group(
        Group::default().rotate(ROTOR_CENTER, Value::Live(live("horn"))),
        |p| {
            connection(p, [348.0, 87.0], [388.0, 87.0]);
        },
    );
    p.group(
        Group::default().rotate([368.0, 135.0], Value::Live(live("drum"))),
        |p| {
            p.ellipse(
                [368.0, 135.0],
                [20.0, 14.0],
                Style::stroke(Paint::role(INK), LINE),
            );
        },
    );
    part(p, model, 4, [433.0, 74.0], [453.0, 111.0]);
    connection(p, [406.0, 102.0], [433.0, 102.0]);
}
