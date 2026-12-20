use super::metrics::*;
use crate::{Text, labels};
use komponist_device_sdk::{
    Canvas, LiveSource, Panel, SliderList, SliderRow, SliderSection, SliderTabs,
};
use komponist_i18n::Lang;
use komponist_wind::motion::CHANNELS;
use std::collections::BTreeMap;

const PARTS: [Text; 7] = [
    Lang::wind_view_exciter,
    Lang::wind_view_bore,
    Lang::wind_lips,
    Lang::wind_view_valves,
    Lang::wind_view_bore,
    Lang::wind_bell,
    Lang::wind_space,
];

/// Factory preset indices paired with their localized part-menu names.
pub(crate) const ANCHORS: [(usize, Text); 15] = [
    (0, Lang::wind_view_clarinet),
    (1, Lang::wind_view_soprano),
    (2, Lang::wind_view_alto),
    (3, Lang::wind_view_tenor),
    (4, Lang::wind_view_baritone),
    (5, Lang::wind_view_oboe),
    (6, Lang::wind_view_bassoon),
    (10, Lang::wind_view_hybrid),
    (12, Lang::wind_view_trumpet),
    (13, Lang::wind_view_flugel),
    (14, Lang::wind_view_trombone),
    (15, Lang::wind_view_horn),
    (16, Lang::wind_view_tuba),
    (22, Lang::wind_view_flute),
    (23, Lang::wind_view_bass_flute),
];
fn canvas(key: &str, name: Text, size: [u16; 2]) -> Canvas {
    let mut texts = BTreeMap::new();
    for (key, text) in [
        ("range", Lang::wind_view_range as Text),
        ("register", Lang::wind_view_register),
        ("harmonic", Lang::wind_view_harmonic),
        ("threshold", Lang::wind_view_threshold),
        ("breath", Lang::wind_breath),
        ("model0", Lang::wind_model_choice_0),
        ("model1", Lang::wind_model_choice_1),
        ("source0", Lang::wind_view_auto),
        ("source1", Lang::wind_card_controller),
        ("source2", Lang::wind_view_parameter),
        ("slide", Lang::wind_valves_choice_2),
        ("holes", Lang::wind_view_holes),
        ("reed", Lang::wind_ww_reed),
        ("double", Lang::wind_ww_exciter_choice_1),
        ("jet", Lang::wind_ww_exciter_choice_2),
    ] {
        texts.insert(key.into(), labels(text));
    }
    for (i, text) in PARTS.iter().enumerate() {
        texts.insert(format!("part{i}"), labels(text));
    }
    Canvas {
        key: key.into(),
        name: labels(name),
        description: labels(name),
        show_title: false,
        horizontal_viewport: false,
        fm_topology: None,
        view_box: Some(size),
        labels: texts,
        live: Some(LiveSource {
            tap: "performance".into(),
            channels: CHANNELS.map(str::to_owned).to_vec(),
        }),
    }
}
pub(crate) fn configure(panel: &mut Panel) {
    panel.canvases = [
        ((0, 0), canvas("player", Lang::wind_player, PLAYER)),
        (
            (1, 0),
            canvas("instrument", Lang::wind_instrument, INSTRUMENT),
        ),
    ]
    .into();
    let mut rows = |part, ids: &[&str]| {
        vec![SliderSection {
            part,
            labels: None,
            rows: ids
                .iter()
                .map(|&id| {
                    let mut row = SliderRow::new(id);
                    row.shown_when = match id {
                        "ww_reed" | "ww_opening" | "ww_lip" | "ww_damping" => {
                            Some(("ww_exciter".into(), 0., 1.))
                        }
                        "jet_length" | "jet_offset" | "coverage" | "air" => {
                            Some(("ww_exciter".into(), 2., 2.))
                        }
                        "valve_time" => Some(("valves".into(), 0., 1.)),
                        "slide_mode" => Some(("valves".into(), 2., 2.)),
                        _ => None,
                    };
                    row.card_labels = panel.card_labels.remove(&row.param);
                    row
                })
                .collect(),
        }]
    };
    panel.slider_lists.insert(
        (1, 4),
        SliderList {
            follows: None,
            tabs: Some(SliderTabs {
                key: "part",
                labels: labels(Lang::wind_instrument),
                options: PARTS.map(labels).to_vec(),
            }),
            sections: vec![
                rows(
                    None,
                    &[
                        "ww_exciter",
                        "ww_reed",
                        "ww_opening",
                        "ww_lip",
                        "ww_damping",
                        "jet_length",
                        "jet_offset",
                        "coverage",
                        "air",
                    ],
                ),
                rows(None, &["ww_size", "ww_taper", "ww_width", "ww_colour"]),
                rows(None, &["lips", "tension", "cup", "brassiness"]),
                rows(None, &["valves", "valve_time", "slide_mode"]),
                rows(None, &["br_size", "profile"]),
                rows(None, &["bell", "mute", "opening", "stop"]),
                rows(Some("room"), &["distance", "axis", "room", "width"]),
            ],
            min_rows: 4,
        },
    );
    panel.slider_tab_sets.insert(
        "part".into(),
        ("model".into(), vec![vec![0, 1, 6], vec![2, 3, 4, 5, 6]]),
    );
}
