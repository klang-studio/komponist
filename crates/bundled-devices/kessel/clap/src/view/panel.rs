//! Native canvas declarations and the adjacent contextual controls.

use std::collections::BTreeMap;

use komponist_device_sdk::{
    Canvas, Labels, LiveSource, Panel, SliderList, SliderRow, SliderSection, SliderTabs,
};
use komponist_i18n::Lang;
use komponist_kessel::{SPEC, activity};
use komponist_model::params::ParamId;
use komponist_model::params::layout::{Cell, CellParam, Half, WidgetKind};

use super::{Drum, metrics};

type Text = fn(Lang) -> &'static str;

fn text(key: &str) -> Text {
    match key {
        "kit" => Lang::page_kessel_kit,
        "kick" => Lang::page_kessel_kick,
        "snare" => Lang::page_kessel_snare,
        "hats" => Lang::page_kessel_hats,
        "toms" => Lang::page_kessel_toms,
        "ride" => Lang::page_kessel_ride,
        "crash" => Lang::page_kessel_crash,
        "clap" => Lang::label_kessel_clap,
        "acoustic" => Lang::kessel_canvas_acoustic,
        "analog" => Lang::kessel_canvas_analog,
        "fm" => Lang::kessel_canvas_fm,
        "part-menu" => Lang::kessel_canvas_part,
        "strike" => Lang::kessel_canvas_strike,
        "spread" => Lang::param_kessel_spread,
        "hit" => Lang::kessel_canvas_hit,
        "rimshot" => Lang::label_kessel_rimshot,
        "crossstick" => Lang::label_kessel_cross_stick,
        "short-rim" => Lang::kessel_canvas_short_rim,
        "short-crossstick" => Lang::kessel_canvas_short_crossstick,
        "closed" => Lang::kessel_canvas_closed,
        "open" => Lang::kessel_canvas_open,
        "pedal" => Lang::label_kessel_pedal,
        "bow" => Lang::kessel_canvas_plate,
        "bell" => Lang::label_kessel_bell,
        "brightness" => Lang::param_kessel_brightness,
        "beater" => Lang::param_kessel_beater,
        "head" => Lang::kessel_canvas_head,
        "shell" => Lang::kessel_canvas_shell,
        "stick" => Lang::label_kessel_card_stick,
        "plate" => Lang::kessel_canvas_plate,
        "opening" => Lang::param_kessel_opening,
        "cavity" => Lang::kessel_canvas_cavity,
        "trigger" => Lang::kessel_canvas_trigger,
        "resonator" => Lang::kessel_canvas_resonator,
        "tone" => Lang::param_kessel_tone,
        "saturation" => Lang::kessel_canvas_saturation,
        "pitch" => Lang::kessel_canvas_pitch,
        "filter" => Lang::kessel_canvas_filter,
        "noise" => Lang::kessel_canvas_noise,
        "vca" => Lang::kessel_canvas_vca,
        "envelope" => Lang::kessel_canvas_envelope,
        "modulator" => Lang::kessel_canvas_modulator,
        "carrier" => Lang::kessel_canvas_carrier,
        "mixer" => Lang::kessel_canvas_mixer,
        "output" => Lang::kessel_canvas_output,
        "oscillators" => Lang::kessel_canvas_oscillators,
        _ => panic!("missing canvas label {key}"),
    }
}

fn label(key: &str) -> Labels {
    let literal = match key {
        "tom1" => Some("Tom 1"),
        "tom2" => Some("Tom 2"),
        "tom3" => Some("Tom 3"),
        _ => None,
    };
    super::super::labels(|lang| literal.unwrap_or_else(|| text(key)(lang)).into())
}

fn canvas(key: &str) -> Canvas {
    let extra: &[&str] = match key {
        "kit" => &[
            "kick", "snare", "hats", "ride", "crash", "tom1", "tom2", "tom3",
        ],
        "kick" => &[
            "beater",
            "head",
            "shell",
            "trigger",
            "resonator",
            "saturation",
            "tone",
            "pitch",
            "modulator",
            "carrier",
            "mixer",
            "output",
        ],
        "snare" => &[
            "hit",
            "rimshot",
            "crossstick",
            "short-rim",
            "short-crossstick",
            "clap",
            "spread",
            "stick",
            "head",
            "shell",
            "trigger",
            "resonator",
            "filter",
            "noise",
            "modulator",
            "carrier",
            "mixer",
            "vca",
            "envelope",
            "output",
        ],
        "toms" => &[
            "noise",
            "stick",
            "head",
            "shell",
            "trigger",
            "resonator",
            "mixer",
            "pitch",
            "modulator",
            "carrier",
            "output",
        ],
        "hats" => &[
            "closed",
            "open",
            "pedal",
            "stick",
            "plate",
            "opening",
            "oscillators",
            "filter",
            "envelope",
            "vca",
            "modulator",
            "carrier",
            "output",
        ],
        "ride" => &[
            "bow",
            "bell",
            "stick",
            "plate",
            "oscillators",
            "filter",
            "envelope",
            "modulator",
            "carrier",
            "mixer",
            "output",
        ],
        "crash" => &[
            "brightness",
            "stick",
            "plate",
            "oscillators",
            "filter",
            "envelope",
            "noise",
            "modulator",
            "carrier",
            "mixer",
            "output",
        ],
        _ => unreachable!("one of the seven pages"),
    };
    let mut labels: BTreeMap<_, _> = ["part-menu", "strike", "acoustic", "analog", "fm"]
        .iter()
        .chain(extra)
        .map(|&name| (name.into(), label(name)))
        .collect();
    for lang in Lang::ALL {
        let handle = |param: &str| {
            let drum = key != "kit"
                && (param.starts_with(&format!("{key}_"))
                    || key == "toms" && param.starts_with("tom")
                    || key == "snare" && param.starts_with("clap_"));
            drum && [
                "_strike", "_opening", "_decay", "_spread", "_open", "_closed",
            ]
            .iter()
            .any(|suffix| param.ends_with(suffix))
        };
        for param in SPEC
            .params_in(lang)
            .iter()
            .filter(|param| handle(param.id.as_str()))
        {
            labels
                .entry(param.id.as_str().into())
                .or_default()
                .insert(lang.code().into(), param.name.clone());
        }
    }
    Canvas {
        key: key.into(),
        name: label(key),
        description: label(key),
        show_title: false,
        horizontal_viewport: false,
        fm_topology: None,
        view_box: Some(metrics::SIZE),
        labels,
        live: Some(LiveSource {
            tap: activity::TAP.into(),
            channels: activity::CHANNELS.iter().map(|&name| name.into()).collect(),
        }),
    }
}

fn id(id: impl Into<String>) -> CellParam {
    CellParam::Id(ParamId::new(id.into()))
}

fn choice(panel: &mut Panel, key: &'static str, name: Text, options: &[&'static str]) -> CellParam {
    let key_id = ParamId::new(key);
    panel
        .parameter_labels
        .insert(key_id.clone(), super::super::labels(|t| name(t).into()));
    panel
        .choice_labels
        .insert(key_id, options.iter().map(|option| label(option)).collect());
    CellParam::choice(
        key,
        name(Lang::En),
        options.iter().map(|&option| (option, option)).collect(),
    )
}

/// Each model's selectors and control groups, in slot order.
type Group = (&'static str, &'static [&'static str]);
type ModelGroups = [&'static [Group]; 3];

fn groups(drum: Drum) -> ModelGroups {
    match drum {
        Drum::Kick => [
            &[
                ("beater", &["beater", "strike"]),
                (
                    "head",
                    &["head", "pitch_drop", "reso_head", "reso_tune", "damping"],
                ),
                ("shell", &["size", "shell", "mic"]),
            ],
            &[
                ("trigger", &["analog_click"]),
                (
                    "resonator",
                    &["analog_decay", "analog_depth", "analog_time"],
                ),
                ("saturation", &["analog_drive", "analog_tone"]),
            ],
            &[
                ("modulator", &["fm_ratio", "fm_index", "fm_mod_decay"]),
                ("carrier", &["fm_decay"]),
                ("pitch", &["fm_depth", "fm_time"]),
            ],
        ],
        Drum::Snare => [
            &[
                ("stick", &["stick", "strike", "rim_tone"]),
                ("head", &["head", "overtones", "damping"]),
                (
                    "shell",
                    &["size", "depth", "shell", "wire_tension", "wires"],
                ),
                ("clap", &["clap_hands", "clap_spread", "clap_cavity"]),
            ],
            &[
                ("noise", &["analog_noise", "analog_noise_decay"]),
                ("resonator", &["analog_interval", "analog_decay"]),
                ("filter", &["analog_bright"]),
                (
                    "clap",
                    &[
                        "clap_analog_spread",
                        "clap_analog_bright",
                        "clap_analog_decay",
                    ],
                ),
            ],
            &[
                ("modulator", &["fm_ratio", "fm_index"]),
                ("carrier", &["fm_decay"]),
                ("noise", &["fm_noise", "fm_noise_decay"]),
                (
                    "clap",
                    &[
                        "clap_analog_spread",
                        "clap_analog_bright",
                        "clap_analog_decay",
                    ],
                ),
            ],
        ],
        Drum::Hats => [
            &[
                ("stick", &["tip"]),
                ("plate", &["bright", "decay"]),
                ("opening", &["opening", "pressure", "pedal"]),
            ],
            &[
                ("oscillators", &["analog_spread"]),
                ("filter", &["analog_bright", "analog_reso"]),
                ("envelope", &["analog_closed", "analog_open"]),
            ],
            &[
                ("modulator", &["fm_ratio", "fm_index", "fm_feedback"]),
                ("filter", &["fm_bright"]),
                ("envelope", &["fm_closed", "fm_open"]),
            ],
        ],
        Drum::Ride => [
            &[
                ("stick", &["bright"]),
                ("plate", &["decay", "rivets"]),
                ("bell", &["bell"]),
            ],
            &[
                ("oscillators", &["analog_spread"]),
                ("filter", &["analog_bright"]),
                ("envelope", &["analog_bell", "analog_decay"]),
            ],
            &[
                ("modulator", &["fm_ratio", "fm_index", "fm_feedback"]),
                ("envelope", &["fm_decay"]),
                ("bell", &["fm_bell"]),
            ],
        ],
        Drum::Crash => [
            &[
                ("stick", &["attack"]),
                ("plate", &["decay"]),
                ("brightness", &["bright"]),
            ],
            &[
                ("oscillators", &["analog_spread"]),
                ("filter", &["analog_bright"]),
                ("envelope", &["analog_noise", "analog_decay"]),
            ],
            &[
                ("modulator", &["fm_ratio", "fm_index", "fm_feedback"]),
                ("envelope", &["fm_decay"]),
                ("noise", &["fm_noise"]),
            ],
        ],
        Drum::Toms => unreachable!("the tom selector provides the three channel strips"),
    }
}

fn parameter(prefix: &str, key: &str) -> ParamId {
    ParamId::new(if key.starts_with("clap_") {
        key.into()
    } else {
        format!("{prefix}_{key}")
    })
}

fn stepped(id: &ParamId) -> bool {
    let index = SPEC
        .wire(id)
        .unwrap_or_else(|| panic!("Kessel declares {id:?}"));
    SPEC.params()[index as usize].is_stepped()
}

fn panel_label(id: &ParamId) -> Option<Labels> {
    let name = |lang| {
        komponist_kessel::params::card_names(lang)
            .into_iter()
            .find(|(key, _)| key == id.as_str())
            .map(|(_, label)| label)
    };
    Some(
        [
            ("en".into(), name(Lang::En)?),
            ("de".into(), name(Lang::De)?),
        ]
        .into(),
    )
}

fn controls(panel: &mut Panel, drum: Drum, page: usize, index: usize) {
    let groups = groups(drum);
    let prefix = drum.key();
    let model = ParamId::new(format!("{prefix}_model"));
    let name = label(prefix);
    let options = |model: usize| {
        groups[model]
            .iter()
            .map(|&(key, _)| label(key))
            .collect::<Vec<_>>()
    };
    let sections = (0..groups[0].len())
        .map(|slot| {
            let rows = groups
                .into_iter()
                .enumerate()
                .flat_map(|(model_index, groups)| {
                    let model = model.clone();
                    groups[slot]
                        .1
                        .iter()
                        .map(|&key| parameter(prefix, key))
                        .filter(|id| !stepped(id))
                        .map(move |param| SliderRow {
                            shown_when: Some((
                                model.clone(),
                                model_index as f64,
                                model_index as f64,
                            )),
                            card_labels: panel_label(&param),
                            ..SliderRow::new(param.as_str())
                        })
                })
                .collect();
            vec![SliderSection {
                part: None,
                labels: None,
                rows,
            }]
        })
        .collect();
    // Slider tab labels follow the model enum, as on Forte.
    panel.option_variants.insert(
        ParamId::new(drum.detail()),
        (model, (0..3).map(options).collect()),
    );
    panel.slider_lists.insert(
        (page, index),
        SliderList {
            follows: None,
            tabs: Some(SliderTabs {
                key: drum.detail(),
                labels: name,
                options: options(0),
            }),
            sections,
            min_rows: 3,
        },
    );
}

pub(in crate::view) fn declare(panel: &mut Panel) {
    for (page, key) in std::iter::once("kit")
        .chain(Drum::ALL.map(Drum::key))
        .enumerate()
    {
        panel.canvases.insert((page, 0), canvas(key));
    }
}

// The layout keeps the three tom strips and the kit's common controls. The other pages bind the
// canvas and the contextual sliders, with the permanent tuning, pan and level above the lists.
pub(in crate::view) fn layout(
    panel: &mut Panel,
    lang: Lang,
) -> komponist_model::params::layout::DeviceLayout {
    let mut layout = SPEC.layout_in(lang).clone();
    let cols = metrics::COLUMNS;
    for (page, spec) in layout.pages.iter_mut().enumerate() {
        if page == 0 || page == 4 {
            spec.cols += cols;
            for cell in &mut spec.cells {
                cell.col += cols;
            }
            for divider in &mut spec.dividers {
                *divider += cols;
            }
            if page == 4 {
                // Keep the template selector beside the controls it binds. The model
                // switch lives on the canvas, leaving room for the longer detail names.
                spec.cells.remove(0);
                let tom = &mut spec.cells[0];
                tom.col = cols;
                tom.cols = metrics::TOM_COLUMNS;
                let detail = Drum::Toms.detail();
                let options = [
                    ["stick", "head", "shell"],
                    ["noise", "resonator", "pitch"],
                    ["modulator", "carrier", "pitch"],
                ];
                let pick = choice(panel, detail, Lang::kessel_canvas_detail, &options[0]);
                panel.option_variants.insert(
                    ParamId::new(detail),
                    (
                        ParamId::new("toms_model"),
                        options
                            .into_iter()
                            .map(|keys| keys.map(label).to_vec())
                            .collect(),
                    ),
                );
                spec.cells.push(Cell::half(
                    cols + metrics::TOM_COLUMNS,
                    0,
                    spec.cols - cols - metrics::TOM_COLUMNS,
                    Half::Top,
                    WidgetKind::Segment,
                    pick,
                ));
            }
        } else {
            let drum = Drum::ALL[page - 1];
            let prefix = drum.key();
            let variants = groups(drum).map(|groups| {
                groups
                    .iter()
                    .flat_map(|group| group.1)
                    .map(|&key| parameter(prefix, key))
                    .filter(stepped)
                    .collect::<Vec<_>>()
            });
            let stepped_cols = variants.iter().map(Vec::len).max().unwrap_or(0) as u8;
            let (selector, variants_for_drum) = drum.variants();
            let articulation = variants_for_drum.len() > 1;
            let controls_columns = metrics::CONTROL_COLUMNS;
            let slider_columns = controls_columns - if articulation { 2 } else { 0 };
            spec.cols = cols + controls_columns;
            assert!(
                stepped_cols + 3 <= controls_columns,
                "the stepped controls fit"
            );
            spec.dividers.clear();
            spec.cells = vec![
                Cell::span(
                    cols,
                    0,
                    1,
                    1,
                    WidgetKind::Knob,
                    id(format!("{prefix}_tune")),
                ),
                Cell::span(
                    cols + 1,
                    0,
                    1,
                    1,
                    WidgetKind::Knob,
                    id(format!("{prefix}_pan")),
                ),
                Cell::span(
                    cols + 2,
                    0,
                    1,
                    1,
                    WidgetKind::Knob,
                    id(format!("{prefix}_level")),
                ),
                Cell::span(
                    cols,
                    1,
                    slider_columns,
                    2,
                    WidgetKind::SliderList,
                    CellParam::None,
                ),
            ];
            for index in 0..stepped_cols {
                let ids = variants
                    .iter()
                    .map(|model| {
                        model
                            .get(usize::from(index))
                            .map(|id| id.as_str().to_owned())
                    })
                    .collect();
                spec.cells.push(Cell::span(
                    cols + 3 + index,
                    0,
                    1,
                    1,
                    WidgetKind::Knob,
                    CellParam::PerValue {
                        follows: format!("{prefix}_model"),
                        ids,
                    },
                ));
            }
            controls(panel, drum, page, 4);
            if articulation {
                let keys: Vec<_> = variants_for_drum.iter().map(|&(key, _)| key).collect();
                let pick = choice(panel, selector, Lang::kessel_canvas_articulation, &keys);
                spec.cells.push(Cell::half(
                    cols + slider_columns,
                    1,
                    2,
                    Half::Top,
                    WidgetKind::Dropdown,
                    pick,
                ));
            }
        }
        spec.cells.insert(
            0,
            Cell::span(0, 0, cols, 3, WidgetKind::Canvas, CellParam::None),
        );
    }
    layout
}
