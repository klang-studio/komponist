//! Pipe's device-owned console and mechanism displays.

mod stops;
mod works;

use komponist_device_adapter::Parameters;
use komponist_device_sdk::display::{
    Action, Alignment, Display, INK, Paint, Painter, Style, TextStyle,
};
use komponist_device_sdk::{Canvas, Panel};
use komponist_i18n::Lang;
use komponist_model::params::ParamId;
use komponist_model::params::layout::{Cell, CellParam, WidgetKind};
use komponist_pipe::SPEC;

type Text = fn(Lang) -> &'static str;

const MODELS: [(&str, Text); 4] = [
    ("tonewheel", Lang::pipe_tonewheel),
    ("transistor", Lang::pipe_transistor),
    ("pipes", Lang::pipe_pipes),
    ("accordion", Lang::pipe_accordion),
];

// The Stops frame and toolbar proportions come from the approved design C mockup.
const STOPS_SIZE: [u16; 2] = [596, 200];
const STOPS_COLUMNS: u8 = 10;
const CONTROL_COLUMNS: u8 = 2;
const MODEL_ORDER: [usize; 4] = [2, 3, 0, 1];
const MODEL_LEFT: f32 = 300.0;
const MODEL_WIDTH: f32 = 72.0;
const MODEL_GAP: f32 = 2.0;
const MODEL_TOP: f32 = 7.0;
const MODEL_HEIGHT: f32 = 22.0;
const CORNER: f32 = 3.0;

pub(super) fn install(panel: &mut Panel) {
    panel.canvases.insert(
        (0, 0),
        canvas(
            "stops",
            Lang::pipe_register,
            STOPS_SIZE,
            stops::OPTION_LABELS.iter().copied(),
            stops::parameter_labels,
        ),
    );
    let page = &mut panel.grid.pages[0];
    page.cols = STOPS_COLUMNS + CONTROL_COLUMNS;
    page.dividers.clear();
    page.cells = vec![Cell::span(
        0,
        0,
        STOPS_COLUMNS,
        3,
        WidgetKind::Canvas,
        CellParam::None,
    )];
    for (column, row, id) in [
        (0, 0, "volume"),
        (0, 1, "expression"),
        (1, 1, "split"),
        (0, 2, "tuning"),
        (1, 2, "touch"),
    ] {
        page.cells.push(Cell::span(
            STOPS_COLUMNS + column,
            row,
            1,
            1,
            WidgetKind::Knob,
            CellParam::Id(ParamId::new(id)),
        ));
    }
    works::install(panel);
    panel.grid.pages.truncate(2);
    panel.pages.truncate(2);
    let bound = |id: &ParamId| {
        panel
            .grid
            .pages
            .iter()
            .flat_map(|page| &page.cells)
            .any(|cell| match &cell.param {
                CellParam::Id(param) => param == id,
                CellParam::PerValue { ids, .. } => {
                    ids.iter().flatten().any(|key| key == id.as_str())
                }
                _ => false,
            })
    };
    panel.card_labels.retain(|id, _| bound(id));
    panel.parameter_display.retain(|id, _| {
        bound(id)
            || panel.slider_lists.values().any(|list| {
                list.sections
                    .iter()
                    .flatten()
                    .flat_map(|section| &section.rows)
                    .any(|row| row.param == *id)
            })
    });
}

fn canvas(
    key: &str,
    name: Text,
    size: [u16; 2],
    extra: impl IntoIterator<Item = (&'static str, Text)>,
    owns_parameter_label: impl Fn(&str) -> bool,
) -> Canvas {
    let mut labels: std::collections::BTreeMap<_, _> = MODELS
        .into_iter()
        .chain(extra)
        .map(|(key, name)| (key.to_owned(), super::labels(name)))
        .collect();
    for lang in Lang::ALL {
        for param in SPEC
            .params_in(lang)
            .iter()
            .filter(|param| owns_parameter_label(param.id.as_str()))
        {
            labels
                .entry(param.id.as_str().to_owned())
                .or_default()
                .insert(lang.code().into(), param.name.clone());
        }
    }

    Canvas {
        key: key.into(),
        name: super::labels(name),
        description: super::labels(name),
        show_title: false,
        horizontal_viewport: false,
        fm_topology: None,
        view_box: Some(size),
        live: None,
        labels,
    }
}

pub(super) fn paint(params: &Parameters, display: &mut Display) {
    draw_model(params, display, plain(params, "model") as usize);
}

fn draw_model(params: &Parameters, display: &mut Display, model: usize) {
    display.canvas("stops", |p| {
        p.rectangle(
            [0.0, 0.0],
            STOPS_SIZE.map(f32::from),
            CORNER,
            Style::fill(Paint::role("surface.1")),
        );
        stops::draw(p, params, model);
        model_switch(p, params, model, MODEL_LEFT);
    });
    display.canvas("works", |p| works::draw(p, params, model));
}

fn plain(params: &Parameters, id: &str) -> f64 {
    params.plain_value_by_id(id).unwrap_or_default()
}

fn wire(params: &Parameters, id: &str) -> u32 {
    params
        .wire_id(id)
        .unwrap_or_else(|| panic!("Pipe declares {id}"))
}

fn label(p: &mut Painter, at: [f32; 2], key: &str, active: bool) {
    p.label(
        at,
        key,
        Alignment::Center,
        TextStyle::Ui,
        Paint::role(if active { INK } else { "text.2" }),
    );
}

fn target(p: &mut Painter, key: &str, min: [f32; 2], max: [f32; 2], action: Action) {
    p.target(
        key,
        vec![min, [max[0], min[1]], max, [min[0], max[1]]],
        key,
        action,
    );
}

fn model_switch(p: &mut Painter, params: &Parameters, model: usize, left_edge: f32) {
    for (column, model_index) in MODEL_ORDER.into_iter().enumerate() {
        let (key, _) = MODELS[model_index];
        let left = left_edge + column as f32 * MODEL_WIDTH;
        let min = [left + MODEL_GAP, MODEL_TOP];
        let max = [left + MODEL_WIDTH - MODEL_GAP, MODEL_TOP + MODEL_HEIGHT];
        if model == model_index {
            p.rectangle(min, max, CORNER, Style::fill(Paint::role("surface.3")));
        }
        label(
            p,
            [left + MODEL_WIDTH * 0.5, MODEL_TOP + MODEL_HEIGHT * 0.5],
            key,
            model == model_index,
        );
        target(
            p,
            key,
            min,
            max,
            Action::Set {
                param_id: wire(params, "model"),
                value: model_index as f64,
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use komponist_device_adapter::DeviceDefinition;
    use komponist_device_sdk::{
        NativeClapLayout,
        display::{DisplayList, Shape, Text},
    };

    use super::*;
    use crate::{Pipe, PipePlugin};

    #[test]
    fn both_display_lists_validate_and_publish_bilingual_labels_for_every_model() {
        let params = Parameters::new(&SPEC, Pipe::choice);
        let panel = PipePlugin::panel();
        for model in 0..MODELS.len() {
            let mut display = Display::default();
            draw_model(&params, &mut display, model);
            let bytes = display
                .finish()
                .encode()
                .unwrap_or_else(|| panic!("valid frame for model {model}"));
            let display = DisplayList::decode(&bytes).unwrap();
            assert_eq!(display.frames.len(), 2);
            for (page, frame) in display.frames.iter().enumerate() {
                let canvas = &panel.canvases[&(page, 0)];
                assert_eq!(frame.key, canvas.key);
                for shape in frame.shapes.iter().flat_map(Shape::walk) {
                    let key = match shape {
                        Shape::Target { label, .. }
                        | Shape::Text {
                            text: Text::Label(label),
                            ..
                        } => label,
                        _ => continue,
                    };
                    for lang in Lang::ALL {
                        assert!(
                            !canvas.labels[key][lang.code()].is_empty(),
                            "{model}: {key}"
                        );
                    }
                }
            }
        }
    }
}
