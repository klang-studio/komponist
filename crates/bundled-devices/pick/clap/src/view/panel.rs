use super::*;
use crate::{Text, labels};
use komponist_device_sdk::{
    Canvas, LiveSource, Panel, SliderList, SliderRow, SliderSection, SliderTabs,
};
use komponist_i18n::Lang;
const PARTS: [Text; 9] = [
    Lang::pick_view_play,
    Lang::pick_strings,
    Lang::pick_pluck,
    Lang::pick_body,
    Lang::pick_mic,
    Lang::pick_view_pickup,
    Lang::pick_amp,
    Lang::pick_cabinet,
    Lang::pick_output,
];
pub(crate) fn configure(panel: &mut Panel) {
    let mut texts = std::collections::BTreeMap::new();
    for (key, t) in [
        ("model0", Lang::pick_view_guitar as Text),
        ("model1", Lang::pick_model_choice_1),
        ("model2", Lang::pick_model_choice_2),
        ("capo", Lang::pick_capo),
        ("enabled", Lang::pick_view_enabled),
        ("open", Lang::pick_open_strings),
        ("cap", Lang::pick_view_capo),
        ("empty", Lang::pick_view_open),
        ("point", Lang::pick_point),
        ("di", Lang::pick_output_choice_0),
        ("amp", Lang::pick_output_choice_1),
        ("off", Lang::pick_amp_off),
    ] {
        texts.insert(key.into(), labels(t));
    }
    for (i, t) in PARTS.iter().enumerate() {
        texts.insert(format!("part{i}"), labels(t));
    }
    for (key, t) in [
        ("strum", Lang::pick_strum as Text),
        ("grid0", Lang::pick_grid_choice_0),
        ("grid1", Lang::pick_grid_choice_1),
        ("let_ring", Lang::pick_let_ring),
        ("amp_off", Lang::pick_amp_off),
        ("grid", Lang::pick_grid),
        ("window", Lang::pick_window),
        ("bend_range", Lang::pick_card_bend_range),
        ("vibrato_rate", Lang::pick_card_vibrato_rate),
        ("slide_time", Lang::pick_card_slide_time),
        ("tuning", Lang::pick_tuning),
        ("buzz", Lang::pick_buzz),
        ("noises", Lang::pick_card_noises),
        ("mute", Lang::pick_card_mute),
        ("profile", Lang::pick_profile),
        ("bass", Lang::pick_bass),
        ("treble", Lang::pick_treble),
        ("mic_axis", Lang::pick_mic_axis),
    ] {
        texts.insert(key.into(), labels(t));
    }

    for id in [
        "profile",
        "build",
        "amp",
        "mic",
        "cabinet",
        "output",
        "pluck",
        "pickup_select",
        "bass_pickup",
        "winding",
    ] {
        for lang in Lang::ALL {
            let pars = komponist_pick::SPEC.params_in(lang);
            let par = pars.iter().find(|p| p.id.as_str() == id).unwrap();
            if let komponist_model::params::ParamKind::Enum(names) = &par.kind {
                for (i, name) in names.iter().enumerate() {
                    texts
                        .entry(format!("{id}{i}"))
                        .or_default()
                        .insert(lang.code().into(), name.to_string());
                }
            }
        }
    }
    for note in 0..12 {
        let name = [
            "C", "C♯", "D", "D♯", "E", "F", "F♯", "G", "G♯", "A", "A♯", "B",
        ][note];
        let mut localized = crate::Labels::new();
        for lang in Lang::ALL {
            let name = if lang == Lang::De && note == 11 {
                "H"
            } else {
                name
            };
            localized.insert(
                lang.code().into(),
                format!(
                    "{} {name}, {} {{0}}",
                    lang.pick_view_string(),
                    lang.pick_view_fret()
                ),
            );
        }
        texts.insert(format!("note{note}"), localized);
    }
    panel.canvases.insert(
        (0, 0),
        Canvas {
            key: "instrument".into(),
            name: labels(Lang::pick_view_instrument),
            description: labels(Lang::pick_strings),
            labels: texts,
            show_title: false,
            horizontal_viewport: false,
            fm_topology: None,
            view_box: Some(SIZE),
            live: Some(LiveSource {
                tap: "performance".into(),
                channels: [
                    "f0", "f1", "f2", "f3", "f4", "f5", "s0", "s1", "s2", "s3", "s4", "s5",
                    "stroke", "age",
                ]
                .map(str::to_owned)
                .to_vec(),
            }),
        },
    );
    let mut rows = |ids: &[&str]| {
        vec![SliderSection {
            part: None,
            labels: None,
            rows: ids
                .iter()
                .map(|&id| {
                    let mut row = SliderRow::new(id);
                    row.shown_when = match id {
                        "capo" => Some(("model".into(), 0., 1.)),
                        "winding" | "bass_build" | "bass_pickup" => Some(("model".into(), 2., 2.)),
                        "pickup_select" | "pickup_type" => Some(("model".into(), 1., 1.)),
                        _ => None,
                    };
                    row.card_labels = panel.card_labels.remove(&row.param);
                    row
                })
                .collect(),
        }]
    };
    panel.slider_lists.insert(
        (0, 4),
        SliderList {
            follows: None,
            min_rows: 4,
            tabs: Some(SliderTabs {
                key: "part",
                labels: labels(Lang::pick_view_instrument),
                options: PARTS.map(labels).to_vec(),
            }),
            sections: vec![
                rows(&["strum_time", "direction", "muted", "legato"]),
                rows(&["string_tuning", "bass_build", "winding", "capo", "age"]),
                rows(&["pluck", "point", "hardness", "variation"]),
                rows(&["build", "resonance"]),
                rows(&["mic", "distance"]),
                rows(&["pickup_select", "bass_pickup", "tone", "pickup_type"]),
                rows(&["amp", "gain", "mid", "treble"]),
                rows(&["cabinet", "mic_axis"]),
                rows(&["output", "drive", "bass", "mid"]),
            ],
        },
    );
    // The canvas formats its own drag targets. Physical displays in the native
    // layout must be attached to a knob or a slider row.
    panel.parameter_display.retain(|id, _| {
        matches!(id.as_str(), "position" | "articulation" | "volume")
            || panel
                .slider_lists
                .values()
                .flat_map(|l| &l.sections)
                .flatten()
                .flat_map(|s| &s.rows)
                .any(|row| &row.param == id)
    });
    panel.slider_tab_sets.insert(
        "part".into(),
        (
            "model".into(),
            vec![
                vec![0, 1, 2, 3, 4],
                vec![0, 1, 2, 5, 6, 7],
                vec![0, 1, 2, 5, 8],
            ],
        ),
    );
}
