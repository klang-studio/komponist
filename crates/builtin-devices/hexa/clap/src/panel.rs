//! The bundle-owned pages (operators, sound, envelopes, matrix, effects): the FM canvas, the graph
//! labels, the short card labels (#471), the translations of the envelope and LFO dropdowns (#461) and
//! of the matrix's value tables and route list (#462) and FM routing grid (#460).

use std::collections::BTreeMap;

use komponist_bundled_clap_adapter::{device_labels, panel_from_parts};
use komponist_hexa::{CATALOG, device};
use komponist_i18n::Lang;
use komponist_model::params::layout::{CellParam, ENV_OP, GraphConfig, WidgetKind};
use komponist_native_clap_sdk::{
    Canvas, FmCarrier, FmDiagram, GraphLabels, GridLabels, Labels, ListLabels, Panel, ParamId,
    TableLabels,
};

use super::infos;
use super::state::{FM_ROUTING_KEY, SPECTRUM_KEY};

/// A catalog text.
type Name = fn(Lang) -> &'static str;

fn labels(en: &str, de: &str) -> Labels {
    [("en".into(), en.into()), ("de".into(), de.into())].into()
}

pub(super) fn panel() -> Panel {
    let mut panel = panel_from_parts(device::layout_in, infos(Lang::En), infos(Lang::De));
    panel.device_labels = Some(device_labels(&CATALOG));
    panel.parameter_labels.insert(
        ParamId::new(ENV_OP),
        labels(Lang::En.devices_operator(), Lang::De.devices_operator()),
    );
    // The card names some controls shorter than their parameters, which keep their full names
    // in the inspector, automation, macros and undo (#471). The voice filter's controls sit
    // under its curve: their cells name them without „Filter“ (Hexa parity proposal, Klang
    // page), which also fits the one-column knobs.
    let short: [(&str, Name); 6] = [
        ("filter_type", Lang::param_type),
        ("filter_slope", Lang::param_hexa_slope),
        ("filter_cutoff", Lang::param_cutoff),
        ("filter_resonance", Lang::param_resonance),
        ("filter_drive", Lang::param_drive),
        ("filter_key", Lang::param_key),
    ];
    for (key, name) in short {
        panel
            .card_labels
            .insert(ParamId::new(key), labels(name(Lang::En), name(Lang::De)));
    }
    // The Hüllkurven page names its controls without the envelope's or LFO's number, which the
    // dropdowns show: „Attack Mod 3“ would not fit under a knob. The Effekte page names each
    // effect once, on its position field, and its controls without the effect's name (#463).
    for param in device::params() {
        let label = |t| device::page_label(t, param.field);
        if let (Some(en), Some(de)) = (label(Lang::En), label(Lang::De)) {
            panel
                .card_labels
                .insert(ParamId::new(param.info.id.as_str()), labels(&en, &de));
        }
    }
    // The grid is the English layout: the German one adds the other half of every dropdown's
    // texts, cell by cell.
    let german = device::layout_in(Lang::De);
    for (en_page, de_page) in panel.grid.pages.iter().zip(&german.pages) {
        for (en, de) in en_page.cells.iter().zip(&de_page.cells) {
            let (
                CellParam::Choice {
                    key,
                    label: en_label,
                    options: en_options,
                    headings: en_headings,
                    ..
                },
                CellParam::Choice {
                    label: de_label,
                    options: de_options,
                    headings: de_headings,
                    ..
                },
            ) = (&en.param, &de.param)
            else {
                continue;
            };
            let key = ParamId::new(*key);
            panel
                .parameter_labels
                .insert(key.clone(), labels(en_label, de_label));
            panel.choice_labels.insert(
                key.clone(),
                en_options
                    .iter()
                    .zip(de_options)
                    .map(|((_, en), (_, de))| labels(en, de))
                    .collect(),
            );
            if !en_headings.is_empty() {
                panel.option_heading_labels.insert(
                    key,
                    en_headings
                        .iter()
                        .zip(de_headings)
                        .map(|((_, en), (_, de))| labels(en, de))
                        .collect(),
                );
            }
        }
    }
    for (en, de) in panel.grid.value_tables.iter().zip(&german.value_tables) {
        panel.table_labels.insert(
            en.key.clone(),
            TableLabels {
                entries: en
                    .entries
                    .iter()
                    .zip(&de.entries)
                    .map(|(en, de)| labels(&en.label, &de.label))
                    .collect(),
                menu_entries: en
                    .entries
                    .iter()
                    .zip(&de.entries)
                    .map(|(en, de)| Some(labels(en.menu_label.as_ref()?, de.menu_label.as_ref()?)))
                    .collect(),
                groups: en
                    .groups
                    .iter()
                    .zip(&de.groups)
                    .map(|(en, de)| labels(&en.label, &de.label))
                    .collect(),
                prefixes: en
                    .groups
                    .iter()
                    .zip(&de.groups)
                    .map(|(en, de)| Some(labels(en.prefix.as_ref()?, de.prefix.as_ref()?)))
                    .collect(),
            },
        );
    }
    for (page, (en_page, de_page)) in panel.grid.pages.iter().zip(&german.pages).enumerate() {
        for (index, (en, de)) in en_page.cells.iter().zip(&de_page.cells).enumerate() {
            if let (CellParam::Grid(en), CellParam::Grid(de)) = (&en.param, &de.param) {
                let both = |en: &Option<String>, de: &Option<String>| {
                    en.as_ref().zip(de.as_ref()).map(|(en, de)| labels(en, de))
                };
                panel.grid_labels.insert(
                    (page, index),
                    GridLabels {
                        label: labels(&en.label, &de.label),
                        rows: en
                            .rows
                            .iter()
                            .zip(&de.rows)
                            .map(|(en, de)| labels(en, de))
                            .collect(),
                        columns: en
                            .columns
                            .iter()
                            .zip(&de.columns)
                            .map(|(en, de)| labels(&en.label, &de.label))
                            .collect(),
                        column_names: en
                            .columns
                            .iter()
                            .zip(&de.columns)
                            .map(|(en, de)| both(&en.name, &de.name))
                            .collect(),
                        kinds: en
                            .kinds
                            .iter()
                            .zip(&de.kinds)
                            .map(|(en, de)| labels(&en.name, &de.name))
                            .collect(),
                        marks: en
                            .kinds
                            .iter()
                            .zip(&de.kinds)
                            .map(|(en, de)| both(&en.mark, &de.mark))
                            .collect(),
                    },
                );
                continue;
            }
            let (CellParam::List(en), CellParam::List(de)) = (&en.param, &de.param) else {
                continue;
            };
            panel.list_labels.insert(
                (page, index),
                ListLabels {
                    label: labels(&en.label, &de.label),
                    row_label: labels(&en.row_label, &de.row_label),
                    row_text: en
                        .row_text
                        .as_ref()
                        .zip(de.row_text.as_ref())
                        .map(|(en, de)| labels(en, de)),
                    columns: en
                        .columns
                        .iter()
                        .zip(&de.columns)
                        .map(|(en, de)| labels(&en.label, &de.label))
                        .collect(),
                },
            );
        }
    }
    let mut graph_labels = BTreeMap::new();
    let mut graph_variant_names = BTreeMap::new();
    let mut canvases = BTreeMap::new();
    for (page, grid) in panel.grid.pages.iter_mut().enumerate() {
        let carriers: Vec<_> = grid
            .cells
            .iter_mut()
            .filter_map(|cell| {
                cell.carrier.take()?;
                Some(FmCarrier {
                    col: cell.col,
                    row: cell.row,
                    operator: cell.col,
                })
            })
            .collect();
        for (index, cell) in grid.cells.iter_mut().enumerate() {
            match cell.widget {
                WidgetKind::FmAlgorithm => {
                    cell.widget = WidgetKind::Canvas;
                    cell.param = CellParam::None;
                    canvases.insert(
                        (page, index),
                        Canvas {
                            key: FM_ROUTING_KEY.into(),
                            name: labels(Lang::En.devices_fm_free(), Lang::De.devices_fm_free()),
                            description: labels(
                                "FM routing. Select an operator to show its envelope.",
                                "FM-Routing. Wähle einen Operator, um seine Hüllkurve anzuzeigen.",
                            ),
                            show_title: false,
                            horizontal_viewport: false,
                            fm_topology: Some(FmDiagram {
                                selector: ENV_OP.into(),
                                carriers: carriers.clone(),
                            }),
                        },
                    );
                }
                WidgetKind::Graph => {
                    let CellParam::Graph(graph) = &cell.param else {
                        continue;
                    };
                    let texts = |f: fn(Lang) -> String| labels(&f(Lang::En), &f(Lang::De));
                    let mut signal_taps = BTreeMap::new();
                    let (name, description, title_params) = match graph.config {
                        // The voice filter's curve over the spectrum of its output (#472), its
                        // type and slope in the title.
                        GraphConfig::Filter => {
                            signal_taps.insert("spectrum".into(), SPECTRUM_KEY.into());
                            (
                                texts(|t| t.label_hexa_filter().into()),
                                texts(|t| t.label_hexa_filter_description().into()),
                                vec![ParamId::new("filter_type"), ParamId::new("filter_slope")],
                            )
                        }
                        // One name per entry of the envelope dropdown: „Op 2 · Amplitude“,
                        // „Mod 3 · Hüllkurve“.
                        GraphConfig::Envelope => {
                            let name = device::envelope_title;
                            graph_variant_names.insert(
                                (page, index),
                                (0..device::ENVELOPE_VIEWS.len())
                                    .map(|view| {
                                        labels(&name(Lang::En, view), &name(Lang::De, view))
                                    })
                                    .collect::<Vec<_>>(),
                            );
                            (
                                labels(&name(Lang::En, 0), &name(Lang::De, 0)),
                                texts(|t| t.graph_description_hexa_envelope().into()),
                                Vec::new(),
                            )
                        }
                        // The host titles it „LFO 1 · Sinus“ from the selection and the shape.
                        GraphConfig::LfoShape => (
                            texts(|t| t.ui_graph_lfo_shape().into()),
                            texts(|t| t.graph_description_hexa_lfo().into()),
                            Vec::new(),
                        ),
                        _ => unreachable!("hexa graph"),
                    };
                    graph_labels.insert(
                        (page, index),
                        GraphLabels {
                            name,
                            description,
                            hide_title: false,
                            signal_taps,
                            asset_slot: None,
                            waveform_markers: false,
                            waveform_toolbar: false,
                            waveform_slice_controls: None,
                            audition_note: None,
                            trim_unit: None,
                            title_params,
                        },
                    );
                }
                _ => {}
            }
        }
    }
    Panel {
        graph_labels,
        graph_variant_names,
        canvases,
        reduction_taps: Default::default(),
        headings: Default::default(),
        pad_bank: None,
        full_band_choice_labels: Default::default(),
        device_data: Default::default(),
        ..panel
    }
}
