//! What Forte's panel declares for its drawings (#585): the two canvases with their texts and
//! live channels, the slider lists beside them and the part labels of each model.

use std::collections::BTreeMap;

use komponist_device_sdk::{
    Canvas, Labels, LiveSource, ParamId, SliderList, SliderRow, SliderSection, SliderTabs,
};
use komponist_forte::motion::CHANNELS;
use komponist_i18n::Lang;

use super::{COMBO, MECHANISM, PART, TAP, metrics};

/// A catalog text, as the `Lang` method that gives it.
type Text = fn(Lang) -> &'static str;

fn labels(text: Text) -> Labels {
    [
        ("en".into(), text(Lang::En).into()),
        ("de".into(), text(Lang::De).into()),
    ]
    .into()
}

fn canvas(key: &str, name: Text, texts: &[(&str, Text)]) -> Canvas {
    Canvas {
        key: key.into(),
        name: labels(name),
        description: labels(name),
        show_title: false,
        horizontal_viewport: false,
        fm_topology: None,
        view_box: Some(metrics::SIZE),
        labels: texts
            .iter()
            .map(|&(key, text)| (key.to_owned(), labels(text)))
            .collect(),
        live: Some(LiveSource {
            tap: TAP.into(),
            channels: CHANNELS.iter().map(|&name| name.to_owned()).collect(),
        }),
    }
}

/// The canvases, by zero-based page and cell index of the layout.
pub(crate) fn canvases() -> BTreeMap<(usize, usize), Canvas> {
    let mechanism = canvas(
        MECHANISM,
        Lang::forte_mechanism,
        &[
            ("model-tine", Lang::forte_tine_model),
            ("model-reed", Lang::forte_reed_model),
            ("model-upright", Lang::forte_upright_model),
            ("strike", Lang::forte_strike),
            ("hammer", Lang::forte_hammer),
            ("bar", Lang::forte_bar),
            ("reed", Lang::forte_reed),
            ("mute", Lang::forte_mute),
            ("pickup", Lang::forte_pickup),
            ("strings", Lang::forte_strings),
            ("soundboard", Lang::forte_soundboard),
            ("handle", Lang::forte_handle),
            ("upper-handle", Lang::forte_upper_handle),
            ("lower-handle", Lang::forte_lower_handle),
        ],
    );
    let combo = canvas(
        COMBO,
        Lang::forte_combo,
        &[
            ("combo", Lang::forte_combo),
            ("strike", Lang::forte_strike),
            ("left", Lang::forte_left),
            ("right", Lang::forte_right),
            ("forte", Lang::device_name_forte),
            ("drive", Lang::forte_drive),
            ("tone", Lang::forte_tone),
        ],
    );
    [((0, 0), mechanism), ((1, 0), combo)].into()
}

/// The parts of the electric models and of the Upright, in tab order.
fn parts(model: u8) -> [Text; 4] {
    match model {
        0 => [
            Lang::forte_hammer,
            Lang::forte_bar,
            Lang::forte_mute,
            Lang::forte_pickup,
        ],
        1 => [
            Lang::forte_hammer,
            Lang::forte_reed,
            Lang::forte_mute,
            Lang::forte_pickup,
        ],
        _ => [
            Lang::forte_hammer,
            Lang::forte_strings,
            Lang::forte_mute,
            Lang::forte_soundboard,
        ],
    }
}

/// The part tabs' labels follow the model.
pub(crate) fn option_variants() -> BTreeMap<ParamId, (ParamId, Vec<Vec<Labels>>)> {
    let variants = (0..3)
        .map(|model| parts(model).map(labels).to_vec())
        .collect();
    [(ParamId::new(PART), (ParamId::new("model"), variants))].into()
}

/// A slider; `models` limits it to the models from the first to the second (0 Tine … 2 Upright).
fn row(id: &str, models: Option<(f64, f64)>) -> SliderRow {
    SliderRow {
        shown_when: models.map(|(min, max)| (ParamId::new("model"), min, max)),
        ..SliderRow::new(id)
    }
}

/// The slider lists, by zero-based page and cell index.
pub(crate) fn slider_lists() -> BTreeMap<(usize, usize), SliderList> {
    const ELECTRIC: Option<(f64, f64)> = Some((0.0, 1.0));
    const UPRIGHT: Option<(f64, f64)> = Some((2.0, 2.0));
    let section = |rows: Vec<SliderRow>| {
        vec![SliderSection {
            part: None,
            labels: None,
            rows,
        }]
    };
    let mechanism = SliderList {
        follows: None,
        tabs: Some(SliderTabs {
            key: PART,
            labels: labels(Lang::forte_mechanism),
            options: parts(0).map(labels).to_vec(),
        }),
        sections: vec![
            section(vec![
                row("hardness", None),
                row("wood", ELECTRIC),
                row("felt", UPRIGHT),
                row("dynamics", None),
                row("curve", None),
            ]),
            section(vec![
                row("decay", None),
                row("brightness", ELECTRIC),
                row("resonance", ELECTRIC),
                row("spread", UPRIGHT),
                row("stiffness", UPRIGHT),
                row("coupling", UPRIGHT),
            ]),
            section(vec![
                row("damper", None),
                row("release", None),
                row("noise", None),
                row("resonance", UPRIGHT),
            ]),
            section(vec![
                row("distance", ELECTRIC),
                row("position", ELECTRIC),
                row("body", UPRIGHT),
                row("warmth", UPRIGHT),
                row("width", UPRIGHT),
                row("tail", UPRIGHT),
            ]),
        ],
        min_rows: 3,
    };
    let amp = SliderList {
        follows: None,
        tabs: None,
        sections: vec![vec![
            SliderSection {
                part: None,
                labels: Some(labels(Lang::forte_amp)),
                rows: ["tone", "drive", "volume"].map(|id| row(id, None)).to_vec(),
            },
            SliderSection {
                part: None,
                labels: Some(labels(Lang::forte_tremolo)),
                rows: ["rate", "depth", "stereo"].map(|id| row(id, None)).to_vec(),
            },
        ]],
        min_rows: 3,
    };
    [((0, 4), mechanism), ((1, 1), amp)].into()
}
