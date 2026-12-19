//! Interactive registration controls for the Stops canvas.

use komponist_device_adapter::Parameters;
use komponist_device_sdk::display::{
    Action, Alignment, Axis, INK, Paint, Painter, Style, TextStyle,
};
use komponist_i18n::Lang;

use super::{CORNER, Text, label, plain, target, wire};

// Individual control positions and shapes follow the four approved Stops mockups.
const PIPE_RADIUS: f32 = 16.0;
const PIPE_INNER: f32 = 10.0;
const PIPE_LABEL_OFFSET: f32 = 26.0;
const FOOTAGE_OFFSET: f32 = 11.0;
const PIPE_ROWS: [f32; 2] = [58.0, 142.0];
const PIPE_X: [f32; 7] = [51.0, 132.0, 213.0, 294.0, 375.0, 456.0, 537.0];
const PIPE_IDS: [[&str; 7]; 2] = [
    [
        "stop_principal_8",
        "stop_octave_4",
        "stop_fifteenth_2",
        "stop_mixture",
        "stop_stopped_8",
        "stop_chimney_4",
        "stop_nazard_2_2_3",
    ],
    [
        "stop_tierce_1_3_5",
        "stop_gamba_8",
        "stop_trumpet_8",
        "stop_cromorne_8",
        "stop_subbass_16",
        "stop_octave_bass_8",
        "stop_trombone_16",
    ],
];

const DRAWBAR_IDS: [&str; 11] = [
    "drawbar_16",
    "drawbar_5_1_3",
    "drawbar_8",
    "drawbar_4",
    "drawbar_2_2_3",
    "drawbar_2",
    "drawbar_1_3_5",
    "drawbar_1_1_3",
    "drawbar_1",
    "pedal_16",
    "pedal_8",
];
const DRAWBAR_TOP: f32 = 53.0;
const DRAWBAR_TRAVEL: f32 = 112.0;
const DRAWBAR_WIDTH: f32 = 12.0;
const DRAWBAR_HANDLE: f32 = 10.0;
const DRAWBAR_START: f32 = 19.0;
const DRAWBAR_SPACING: f32 = 30.0;
const SWITCH_SIZE: [f32; 2] = [49.0, 29.0];
const TAB_SIZE: [f32; 2] = [44.0, 61.0];
const TRANSISTOR_TABS: [&str; 7] = [
    "tab_16", "tab_8", "tab_4", "tab_2", "reed", "bass_16", "bass_8",
];

const PIPE_CAPTIONS: [[(&str, &str); 7]; 2] = [
    [
        ("", ""),
        ("", ""),
        ("caption-fifteenth", "2′"),
        ("", ""),
        ("caption-stopped", "8′"),
        ("caption-chimney", "4′"),
        ("", ""),
    ],
    [
        ("", ""),
        ("", ""),
        ("", ""),
        ("caption-cromorne", "8′"),
        ("caption-subbass", "16′"),
        ("caption-octave-bass", "8′"),
        ("caption-trombone", "16′"),
    ],
];

pub(super) const OPTION_LABELS: &[(&str, Text)] = &[
    ("bassoon", Lang::pipe_acc_bassoon),
    ("clarinet", Lang::pipe_acc_clarinet),
    ("piccolo", Lang::pipe_acc_piccolo),
    ("oboe", Lang::pipe_acc_oboe),
    ("bandoneon", Lang::pipe_acc_bandoneon),
    ("violin", Lang::pipe_acc_violin),
    ("musette", Lang::pipe_acc_musette),
    ("organ", Lang::pipe_acc_organ),
    ("master", Lang::pipe_acc_master),
    ("bass", Lang::pipe_acc_bass),
    ("contrabass", Lang::pipe_acc_contrabass),
    ("bright", Lang::pipe_acc_bright),
    ("harmonium", Lang::pipe_harmonium),
    ("accordion-build", Lang::pipe_build_accordion),
    ("third", Lang::pipe_third),
    ("caption-fifteenth", Lang::pipe_caption_fifteenth),
    ("caption-stopped", Lang::pipe_caption_stopped),
    ("caption-chimney", Lang::pipe_caption_chimney),
    ("caption-cromorne", Lang::pipe_caption_cromorne),
    ("caption-subbass", Lang::pipe_caption_subbass),
    ("caption-octave-bass", Lang::pipe_caption_octave_bass),
    ("caption-trombone", Lang::pipe_caption_trombone),
];

const REGISTER_IDS: [&str; 9] = [
    "bassoon",
    "clarinet",
    "piccolo",
    "oboe",
    "bandoneon",
    "violin",
    "musette",
    "organ",
    "master",
];

pub(super) fn parameter_labels(id: &str) -> bool {
    PIPE_IDS
        .iter()
        .flatten()
        .chain(&DRAWBAR_IDS)
        .chain(&TRANSISTOR_TABS)
        .any(|&key| id == key)
        || [
            "percussion",
            "perc_soft",
            "perc_fast",
            "scanner",
            "brightness",
            "vibrato_depth",
        ]
        .contains(&id)
}

fn outline(on: bool) -> Style {
    Style::stroke(Paint::role(if on { INK } else { "line.2" }), 1.0)
}

pub(super) fn draw(p: &mut Painter, params: &Parameters, model: usize) {
    match model {
        0 => tonewheel(p, params),
        1 => transistor(p, params),
        2 => pipes(p, params),
        _ => accordion(p, params),
    }
}

fn pipes(p: &mut Painter, params: &Parameters) {
    for (row, ids) in PIPE_IDS.into_iter().enumerate() {
        for ((x, id), (caption, footage)) in PIPE_X.into_iter().zip(ids).zip(PIPE_CAPTIONS[row]) {
            let y = PIPE_ROWS[row];
            let on = plain(params, id) != 0.0;
            p.circle([x, y], PIPE_RADIUS, outline(on));
            p.circle([x, y], PIPE_INNER, outline(on));
            label(
                p,
                [x, y + PIPE_LABEL_OFFSET],
                if caption.is_empty() { id } else { caption },
                on,
            );
            if !footage.is_empty() {
                p.value(
                    [x, y + PIPE_LABEL_OFFSET + FOOTAGE_OFFSET],
                    footage,
                    Alignment::Center,
                    TextStyle::Small,
                    Paint::role(if on { INK } else { "text.2" }),
                );
            }
            target(
                p,
                id,
                [x - PIPE_RADIUS, y - PIPE_RADIUS],
                [x + PIPE_RADIUS, y + PIPE_RADIUS],
                Action::Toggle {
                    param_id: wire(params, id),
                },
            );
        }
    }
}

fn tonewheel(p: &mut Painter, params: &Parameters) {
    for (column, id) in DRAWBAR_IDS.into_iter().enumerate() {
        let x = DRAWBAR_START + column as f32 * DRAWBAR_SPACING;
        let y = DRAWBAR_TOP + plain(params, id) as f32 * DRAWBAR_TRAVEL / 8.0;
        let half = DRAWBAR_WIDTH * 0.5;
        let min = [x - half, DRAWBAR_TOP - DRAWBAR_HANDLE];
        let max = [x + half, DRAWBAR_TOP + DRAWBAR_TRAVEL + DRAWBAR_HANDLE];
        p.rectangle(min, max, CORNER, outline(false));
        p.rectangle(
            [x - half, y - DRAWBAR_HANDLE],
            [x + half, y + DRAWBAR_HANDLE],
            CORNER,
            Style::fill(Paint::role("text.2")),
        );
        let caption = [x, DRAWBAR_TOP - DRAWBAR_HANDLE * 2.0];
        if let Some(footage) = ["16′", "8′"]
            .get(column.saturating_sub(9))
            .filter(|_| column >= 9)
        {
            p.value(
                caption,
                *footage,
                Alignment::Center,
                TextStyle::Ui,
                Paint::role("text.2"),
            );
        } else {
            label(p, caption, id, false);
        }
        target(
            p,
            id,
            min,
            max,
            Action::Drag {
                x: None,
                y: Some(Axis {
                    param_id: wire(params, id),
                    per_unit: 1.0 / DRAWBAR_TRAVEL,
                }),
            },
        );
    }
    for (column, id) in ["percussion", "perc_soft", "perc_fast"]
        .into_iter()
        .enumerate()
    {
        toggle(
            p,
            params,
            id,
            [366.0 + column as f32 * 70.0, 66.0],
            SWITCH_SIZE,
        );
    }
    option(
        p,
        params,
        "third",
        "perc_harmonic",
        1,
        [366.0, 113.0],
        SWITCH_SIZE,
    );
    level(p, params, "scanner", [422.0, 113.0], [120.0, 31.0]);
}

fn transistor(p: &mut Painter, params: &Parameters) {
    for (column, id) in TRANSISTOR_TABS.into_iter().enumerate() {
        toggle(p, params, id, [13.0 + column as f32 * 50.0, 70.0], TAB_SIZE);
    }
    for (index, id) in ["brightness", "vibrato_depth"].into_iter().enumerate() {
        level(
            p,
            params,
            id,
            [382.0 + index as f32 * 103.0, 92.0],
            [94.0, 33.0],
        );
    }
}

fn accordion(p: &mut Painter, params: &Parameters) {
    let harmonium = plain(params, "acc_build") != 0.0;
    for (index, id) in REGISTER_IDS.into_iter().enumerate() {
        let x = 33.0 + index as f32 * 65.0;
        let on = plain(params, "acc_register") == index as f64;
        p.circle([x, 62.0], PIPE_RADIUS, outline(on));
        for (center, audible) in [
            [x, 70.0],
            [x - 6.0, 62.0],
            [x, 62.0],
            [x + 6.0, 62.0],
            [x, 54.0],
        ]
        .into_iter()
        .zip(komponist_pipe::activity::treble_banks(index, harmonium))
        {
            if audible {
                p.circle(
                    center,
                    2.0,
                    Style::fill(Paint::role(if on { INK } else { "text.2" })),
                );
            }
        }
        label(p, [x, 90.0], id, on);
        target(
            p,
            id,
            [x - PIPE_RADIUS, 46.0],
            [x + PIPE_RADIUS, 78.0],
            Action::Set {
                param_id: wire(params, "acc_register"),
                value: index as f64,
            },
        );
    }
    for (index, id) in ["accordion-build", "harmonium"].into_iter().enumerate() {
        option(
            p,
            params,
            id,
            "acc_build",
            index,
            [14.0 + index as f32 * 105.0, 151.0],
            [99.0, 26.0],
        );
    }
    if !harmonium {
        for (index, id) in ["bass", "contrabass", "bright"].into_iter().enumerate() {
            option(
                p,
                params,
                id,
                "acc_bass_register",
                index,
                [271.0 + index as f32 * 103.0, 151.0],
                [96.0, 26.0],
            );
        }
    }
}

fn option(
    p: &mut Painter,
    params: &Parameters,
    name: &str,
    id: &str,
    value: usize,
    min: [f32; 2],
    size: [f32; 2],
) {
    let value = value as f64;
    button(
        p,
        name,
        min,
        size,
        plain(params, id) == value,
        Action::Set {
            param_id: wire(params, id),
            value,
        },
    );
}

fn toggle(p: &mut Painter, params: &Parameters, id: &str, min: [f32; 2], size: [f32; 2]) {
    button(
        p,
        id,
        min,
        size,
        plain(params, id) != 0.0,
        Action::Toggle {
            param_id: wire(params, id),
        },
    );
}

fn button(p: &mut Painter, id: &str, min: [f32; 2], size: [f32; 2], on: bool, action: Action) {
    let max = [min[0] + size[0], min[1] + size[1]];
    p.rectangle(min, max, CORNER, outline(on));
    let caption = if id == "accordion-build" {
        "accordion"
    } else {
        id
    };
    label(
        p,
        [min[0] + size[0] * 0.5, min[1] + size[1] * 0.5],
        caption,
        on,
    );
    target(p, id, min, max, action);
}

fn level(p: &mut Painter, params: &Parameters, id: &str, min: [f32; 2], size: [f32; 2]) {
    button(
        p,
        id,
        min,
        size,
        false,
        Action::Drag {
            x: Some(Axis {
                param_id: wire(params, id),
                per_unit: 1.0 / size[0],
            }),
            y: None,
        },
    );
}
