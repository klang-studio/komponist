use komponist_device_sdk::{
    Canvas, Cell, CellParam, DeviceLayout, GraphBinding, GraphConfig, GraphLabels, Labels,
    NativeClapLayout, Page, PageLabels, Panel, ParamId, PluginLabels, WidgetKind,
    display::{Display, DisplaySource, INK, Paint},
    layout::knob,
};

use super::{GainParams, NativeGain};

fn labels(en: &str, de: &str) -> Labels {
    [("en".into(), en.into()), ("de".into(), de.into())].into()
}

impl NativeClapLayout for NativeGain {
    fn panel() -> Panel {
        let mut panel = Panel {
            default_locale: "en".into(),
            locales: vec!["en".into(), "de".into()],
            grid: DeviceLayout::single(Page {
                name: "Main".into(),
                cols: 4,
                cells: vec![knob(0, 0, "gain"), knob(1, 0, "mix")],
                dividers: Vec::new(),
            }),
            pages: vec![PageLabels {
                key: "main".into(),
                labels: [
                    ("en".into(), "Main".into()),
                    ("de".into(), "Hauptseite".into()),
                ]
                .into(),
            }],
            parameter_labels: [
                (
                    ParamId::new("gain"),
                    [("en".into(), "Gain".into()), ("de".into(), "Pegel".into())].into(),
                ),
                (
                    ParamId::new("mix"),
                    [
                        ("en".into(), "Mix".into()),
                        ("de".into(), "Mischung".into()),
                    ]
                    .into(),
                ),
            ]
            .into(),
            choice_labels: Default::default(),
            device_labels: Some(PluginLabels {
                names: labels("Native Gain Example", "Pegelbeispiel"),
                descriptions: labels("Stereo gain and mix.", "Stereo-Pegel und Mischung."),
            }),
            ..Panel::default()
        };
        panel.grid.pages.push(Page {
            name: "Display".into(),
            cols: 8,
            cells: vec![
                Cell::graph(
                    0,
                    0,
                    4,
                    3,
                    GraphBinding::new(GraphConfig::Xy)
                        .bind("x", "mix")
                        .bind("y", "gain"),
                ),
                Cell::span(4, 0, 4, 3, WidgetKind::Canvas, CellParam::None),
            ],
            dividers: Vec::new(),
        });
        panel.pages.push(PageLabels {
            key: "display".into(),
            labels: labels("Display", "Anzeige"),
        });
        Panel {
            parameter_display: Default::default(),
            full_band_choice_labels: Default::default(),
            device_data: Default::default(),
            graph_labels: [(
                (1, 0),
                GraphLabels {
                    name: labels("Gain and mix", "Pegel und Mischung"),
                    description: labels(
                        "Edit both parameters with one handle.",
                        "Beide Parameter mit einem Griff bearbeiten.",
                    ),
                    hide_title: false,
                    signal_taps: Default::default(),
                    asset_slot: None,
                    waveform_markers: false,
                    waveform_toolbar: false,
                    waveform_slice_controls: None,
                    audition_note: None,
                    trim_unit: None,
                    title_params: Vec::new(),
                },
            )]
            .into(),
            canvases: [(
                (1, 1),
                Canvas {
                    key: "response".into(),
                    horizontal_viewport: true,
                    show_title: false,
                    fm_topology: None,
                    name: labels("Gain response", "Pegelverlauf"),
                    description: labels(
                        "Output gain from zero to full mix.",
                        "Ausgangspegel von null bis zur vollen Mischung.",
                    ),
                    view_box: None,
                    labels: Default::default(),
                    live: None,
                },
            )]
            .into(),
            headings: Default::default(),
            pad_bank: None,
            reduction_taps: Default::default(),
            ..panel
        }
    }
}

impl DisplaySource for GainParams {
    fn revision(&self) -> u64 {
        u64::from(self.gain.value().to_bits()) << 32 | u64::from(self.mix.value().to_bits())
    }

    fn paint(&self, display: &mut Display) {
        display.canvas("response", |painter| {
            let gain = (self.gain.value() + 36.0) / 48.0;
            let mix = self.mix.value();
            painter.line([0.0, 0.25], [1.0, 0.25], Paint::role("line.2"), 1.5);
            painter.line([0.0, 0.25], [1.0, 1.0 - gain], Paint::role(INK), 1.5);
            painter.line([mix, 0.0], [mix, 1.0], Paint::role("text.3"), 1.5);
        });
    }
}
