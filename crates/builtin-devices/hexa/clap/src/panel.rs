//! The bundle-owned operator, sound and envelope pages.

use std::collections::BTreeMap;

use komponist_bundled_clap_adapter::{device_labels, panel_from_parts};
use komponist_hexa::{CATALOG, device};
use komponist_i18n::Lang;
use komponist_model::params::layout::{CellParam, ENV_OP, GraphConfig, WidgetKind};
use komponist_native_clap_sdk::{
    Canvas, FmCarrier, FmDiagram, GraphLabels, Labels, Panel, ParamId,
};

use super::infos;
use super::state::FM_ROUTING_KEY;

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
    // The voice filter's controls sit under its curve: their cells name them without „Filter“
    // (Hexa parity proposal, Klang page), which also fits the one-column knobs.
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
            .parameter_labels
            .insert(ParamId::new(key), labels(name(Lang::En), name(Lang::De)));
    }
    let mut graph_labels = BTreeMap::new();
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
                    let filter = matches!(
                        &cell.param,
                        CellParam::Graph(binding) if binding.config == GraphConfig::Filter
                    );
                    graph_labels.insert((page, index), graph_labels_for(filter));
                }
                _ => {}
            }
        }
    }
    Panel {
        graph_labels,
        canvases,
        reduction_taps: Default::default(),
        headings: Default::default(),
        pad_bank: None,
        full_band_choice_labels: Default::default(),
        device_data: Default::default(),
        ..panel
    }
}

/// The texts of the voice filter's curve (`filter`, its type and slope in the title) or of the
/// selected operator's envelope.
fn graph_labels_for(filter: bool) -> GraphLabels {
    let texts = |f: fn(Lang) -> String| labels(&f(Lang::En), &f(Lang::De));
    let (name, description, title_params) = if filter {
        (
            texts(|t| t.label_hexa_filter().into()),
            texts(|t| t.label_hexa_filter_description().into()),
            vec![ParamId::new("filter_type"), ParamId::new("filter_slope")],
        )
    } else {
        (
            texts(|t| t.graph_title_hexa_amp("{selection}")),
            labels(
                "Amplitude envelope of the selected operator.",
                "Amplitudenhüllkurve des gewählten Operators.",
            ),
            Vec::new(),
        )
    };
    GraphLabels {
        name,
        description,
        hide_title: false,
        signal_taps: Default::default(),
        asset_slot: None,
        waveform_markers: false,
        waveform_toolbar: false,
        waveform_slice_controls: None,
        audition_note: None,
        trim_unit: None,
        title_params,
    }
}
