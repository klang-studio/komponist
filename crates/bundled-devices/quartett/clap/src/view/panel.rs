use super::SIZE;
use crate::{Text, labels};
use komponist_device_sdk::{
    Canvas, LiveSource, Panel, SliderList, SliderRow, SliderSection, SliderTabs,
};
use komponist_i18n::Lang;
use komponist_quartett::motion::CHANNELS;
use std::collections::BTreeMap;

const PARTS: [Text; 6] = [
    Lang::quartett_view_strings_part,
    Lang::quartett_corpus,
    Lang::quartett_perspective_choice_1,
    Lang::quartett_bow,
    Lang::quartett_play,
    Lang::quartett_view_control,
];
const MODELS: [Text; 4] = [
    Lang::quartett_model_choice_0,
    Lang::quartett_model_choice_1,
    Lang::quartett_model_choice_2,
    Lang::quartett_model_choice_3,
];
const ART: [Text; 6] = [
    Lang::quartett_articulation_choice_0,
    Lang::quartett_articulation_choice_1,
    Lang::quartett_articulation_choice_2,
    Lang::quartett_articulation_choice_3,
    Lang::quartett_articulation_choice_4,
    Lang::quartett_articulation_choice_5,
];

fn canvas(key: &str, name: Text) -> Canvas {
    let mut texts = BTreeMap::new();
    for (i, text) in MODELS.iter().enumerate() {
        texts.insert(format!("model{i}"), labels(text));
    }
    if key == "playing" {
        for (key, t) in [
            ("bow", Lang::quartett_bow as Text),
            ("bridge", Lang::quartett_view_bridge),
            ("board", Lang::quartett_view_board),
            ("helmholtz", Lang::quartett_view_helmholtz),
            ("crunch", Lang::quartett_view_crunch),
            ("surface", Lang::quartett_view_surface),
            ("frog", Lang::quartett_view_frog),
            ("tip", Lang::quartett_view_tip),
            ("down", Lang::quartett_view_down),
            ("up", Lang::quartett_view_up),
            ("node", Lang::quartett_view_harmonic),
            ("open", Lang::quartett_view_open),
        ] {
            texts.insert(key.into(), labels(t));
        }
        let localized = |f: &dyn Fn(Lang) -> String| {
            Lang::ALL
                .into_iter()
                .map(|t| (t.code().into(), f(t)))
                .collect()
        };
        for (i, text) in ART.iter().enumerate() {
            texts.insert(format!("art{i}"), labels(text));
            texts.insert(
                format!("status{i}"),
                localized(&|t| t.quartett_view_status(text(t))),
            );
        }
        for n in 1..=4 {
            texts.insert(
                format!("digit{n}"),
                localized(&|t| t.quartett_view_finger(n)),
            );
        }
        for note in ["C", "D", "E", "G", "A"] {
            texts.insert(
                format!("string-{note}").to_lowercase(),
                localized(&|t| t.quartett_view_string(note, "{0}")),
            );
        }
        for (i, mm) in super::SCALE.iter().enumerate() {
            let cm = [65, 65, 62, 55][i];
            texts.insert(
                format!("scale{i}"),
                localized(&|t| t.quartett_view_length(mm, cm)),
            );
        }
        for n in 1..=15 {
            texts.insert(format!("hand{n}"), localized(&|t| t.quartett_view_hand(n)));
        }
    } else {
        for (key, t) in [
            ("response", Lang::quartett_view_response as Text),
            ("modes", Lang::quartett_view_modes),
            ("hill", Lang::quartett_view_hill),
            ("mute", Lang::quartett_mute),
            ("mic0", Lang::quartett_perspective_choice_0),
            ("mic1", Lang::quartett_perspective_choice_1),
            ("mic2", Lang::quartett_perspective_choice_2),
        ] {
            texts.insert(key.into(), labels(t));
        }
        for (key, name) in [
            ("mode0", "A0"),
            ("mode3", "B1−"),
            ("mode4", "B1+"),
            ("hill-hz", ""),
        ] {
            texts.insert(
                key.into(),
                Lang::ALL
                    .into_iter()
                    .map(|t| {
                        let mode = if name.is_empty() {
                            t.quartett_view_hill()
                        } else {
                            name
                        };
                        (t.code().into(), t.quartett_view_peak(mode, "{0}"))
                    })
                    .collect(),
            );
        }
        for note in ["C", "D", "E", "G", "A"] {
            texts.insert(
                format!("partials-{}", note.to_lowercase()),
                Lang::ALL
                    .into_iter()
                    .map(|t| (t.code().into(), t.quartett_view_partials(note, "{0}")))
                    .collect(),
            );
        }
        for (i, t) in PARTS[..3].iter().enumerate() {
            texts.insert(format!("part{i}"), labels(t));
        }
        for (i, note) in [(2, "F3"), (3, "G#2")] {
            texts.insert(
                format!("wolf{i}"),
                Lang::ALL
                    .into_iter()
                    .map(|t| (t.code().into(), t.quartett_view_wolf_note(note)))
                    .collect(),
            );
        }
    }
    Canvas {
        key: key.into(),
        name: labels(name),
        description: labels(name),
        show_title: false,
        horizontal_viewport: false,
        fm_topology: None,
        view_box: Some(SIZE),
        labels: texts,
        live: Some(LiveSource {
            tap: "performance".into(),
            channels: CHANNELS.map(str::to_owned).to_vec(),
        }),
    }
}
pub(crate) fn configure(panel: &mut Panel) {
    panel.canvases = [
        ((0, 0), canvas("playing", Lang::quartett_play)),
        ((1, 0), canvas("body", Lang::quartett_corpus)),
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
                    if id == "width" {
                        row.shown_when = Some(("players".into(), 1., 1.));
                    }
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
                labels: labels(Lang::quartett_instrument),
                options: PARTS.map(labels).to_vec(),
            }),
            sections: vec![
                rows(None, &["strings", "open_strings", "pluck_position", "snap"]),
                rows(None, &["body", "resonance", "wolf"]),
                rows(None, &["players", "width"]),
                rows(Some("bow"), &["bow_noise", "attack", "spiccato_length"]),
                rows(
                    Some("play"),
                    &[
                        "vibrato_onset",
                        "bend_range",
                        "tremolo_rate",
                        "tremolo_sync",
                    ],
                ),
                rows(None, &["key_switches", "tuning"]),
            ],
            min_rows: 4,
        },
    );
}
