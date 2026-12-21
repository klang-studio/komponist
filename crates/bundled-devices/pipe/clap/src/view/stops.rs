//! Interactive registration controls for the Stops canvas.

use komponist_device_adapter::Parameters;
use komponist_device_sdk::display::{
    Action, Alignment, Axis, INK, Paint, Painter, Style, TextStyle,
};
use komponist_i18n::Lang;

use super::{CORNER, Text, heading, label, plain, target, wire};

// Stops geometry in the 596 × 200 view box of the Precision console proposal.
const DRAWBAR_TRAVEL: f32 = 104.0;
const DRAWBAR_TOP: f32 = 57.0;
const DRAWBAR_PITCH: f32 = 34.0;
const REED_PITCH: f32 = 64.0;
const SWITCH_HEIGHT: f32 = 29.0;
const RAIL: f32 = 146.0;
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
const TRANSISTOR_TABS: [&str; 7] = [
    "tab_16", "tab_8", "tab_4", "tab_2", "reed", "bass_16", "bass_8",
];

const PIPE_CAPTIONS: [(&str, &str); 14] = [
    ("principal", "8′"),
    ("octave", "4′"),
    ("fifteenth", "2′"),
    ("mixture", "IV"),
    ("stopped", "8′"),
    ("chimney", "4′"),
    ("nazard", "2⅔′"),
    ("tierce", "1⅗′"),
    ("gamba", "8′"),
    ("trumpet", "8′"),
    ("cromorne", "8′"),
    ("subbass", "16′"),
    ("octave-bass", "8′"),
    ("trombone", "16′"),
];

pub(super) const OPTION_LABELS: &[(&str, Text)] = &[
    ("manual", Lang::pipe_manual),
    ("pedal", Lang::pipe_pedal),
    ("tone", Lang::pipe_tone),
    ("on", Lang::pipe_on),
    ("off", Lang::pipe_off),
    ("soft", Lang::pipe_soft),
    ("fast", Lang::pipe_fast),
    ("second", Lang::pipe_second),
    ("acc-reeds", Lang::pipe_acc_reeds),
    ("acc-build", Lang::pipe_acc_build),
    ("acc-bass-register", Lang::pipe_acc_bass_register),
    ("scanner-v1", Lang::pipe_scanner_v1),
    ("scanner-v2", Lang::pipe_scanner_v2),
    ("scanner-v3", Lang::pipe_scanner_v3),
    ("scanner-c1", Lang::pipe_scanner_c1),
    ("scanner-c2", Lang::pipe_scanner_c2),
    ("scanner-c3", Lang::pipe_scanner_c3),
    ("caption-principal", Lang::pipe_caption_principal),
    ("caption-octave", Lang::pipe_caption_octave),
    ("caption-mixture", Lang::pipe_caption_mixture),
    ("caption-nazard", Lang::pipe_caption_nazard),
    ("caption-tierce", Lang::pipe_caption_tierce),
    ("caption-gamba", Lang::pipe_caption_gamba),
    ("caption-trumpet", Lang::pipe_caption_trumpet),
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

pub(super) fn draw(p: &mut Painter, params: &Parameters, model: usize) {
    match model {
        0 => tonewheel(p, params),
        1 => transistor(p, params),
        2 => pipes(p, params),
        _ => accordion(p, params),
    }
}

fn divider(p: &mut Painter, x: f32) {
    p.line([x, 10.], [x, 190.], Paint::role("line.2"), 1.);
}

fn tile(p: &mut Painter, min: [f32; 2], max: [f32; 2], on: bool) {
    let fill = Paint::role("surface.3").mix(if on { 0.22 } else { 0. });
    p.rectangle(
        min,
        max,
        CORNER,
        Style {
            fill: Some(fill),
            ..Style::stroke(Paint::role(if on { INK } else { "line.2" }), 1.)
        },
    );
}

fn lamp(p: &mut Painter, center: [f32; 2], on: bool) {
    p.circle(
        center,
        3.5,
        if on {
            Style::fill(Paint::role(INK))
        } else {
            Style::stroke(Paint::role("text.3"), 1.)
        },
    );
}

fn toggle(params: &Parameters, id: &str) -> Action {
    Action::Toggle {
        param_id: wire(params, id),
    }
}
fn set(params: &Parameters, id: &str, index: usize) -> Action {
    Action::Set {
        param_id: wire(params, id),
        value: index as f64,
    }
}

fn pipes(p: &mut Painter, params: &Parameters) {
    heading(p, 12., 18., "manual");
    heading(p, 443., 18., "pedal");
    divider(p, 430.);
    for (i, (id, (caption, feet))) in PIPE_IDS
        .into_iter()
        .flatten()
        .zip(PIPE_CAPTIONS)
        .enumerate()
    {
        let (x, y, w, h) = if i < 11 {
            (
                12. + (i % 3) as f32 * 137.,
                34. + (i / 3) as f32 * 40.,
                131.,
                34.,
            )
        } else {
            (443., 34. + (i - 11) as f32 * 54., 141., 48.)
        };
        let on = plain(params, id) != 0.;
        let mid = y + h * 0.5;
        let ink = Paint::role("text.1").mix(if on { 0.25 } else { 0. });
        tile(p, [x, y], [x + w, y + h], on);
        lamp(p, [x + 12., mid], on);
        p.label(
            [x + 23., mid],
            format!("caption-{caption}"),
            Alignment::Left,
            TextStyle::Small,
            ink.clone(),
        );
        p.value(
            [x + w - 9., mid],
            feet,
            Alignment::Right,
            TextStyle::Small,
            ink,
        );
        target(p, id, [x, y], [x + w, y + h], toggle(params, id));
    }
}

fn button(
    p: &mut Painter,
    id: &str,
    caption: &str,
    at: [f32; 2],
    width: f32,
    on: bool,
    action: Action,
) {
    let [x, y] = at;
    let max = [x + width, y + SWITCH_HEIGHT];
    tile(p, at, max, on);
    let mid = y + SWITCH_HEIGHT * 0.5;
    lamp(p, [x + 11., mid], on);
    p.label(
        [x + width * 0.5 + 5., mid],
        caption,
        Alignment::Center,
        TextStyle::Small,
        Paint::role("text.1").mix(if on { 0.25 } else { 0. }),
    );
    target(p, id, at, max, action);
}

fn tonewheel(p: &mut Painter, params: &Parameters) {
    heading(p, 11., 18., "manual");
    heading(p, 336., 18., "pedal");
    heading(p, 427., 18., "percussion");
    divider(p, 326.);
    divider(p, 415.);
    let mut registration = String::new();
    for (column, id) in DRAWBAR_IDS.into_iter().enumerate() {
        let x = if column < 9 {
            27. + column as f32 * DRAWBAR_PITCH
        } else {
            353. + (column - 9) as f32 * DRAWBAR_PITCH
        };
        let step = plain(params, id) as u8;
        if matches!(column, 3 | 6) {
            registration.push(' ');
        }
        registration.push(char::from(b'0' + step));
        if column == 8 || column == 10 {
            p.value(
                [if column == 8 { 315. } else { 404. }, 18.],
                std::mem::take(&mut registration),
                Alignment::Right,
                TextStyle::Small,
                Paint::role("text.1"),
            );
        }
        let y = DRAWBAR_TOP + f32::from(step) * DRAWBAR_TRAVEL / 8.;
        let on = step > 0;
        if column < 9 {
            label(p, [x, 39.], id, false);
        } else {
            p.value(
                [x, 39.],
                if column == 9 { "16′" } else { "8′" },
                Alignment::Center,
                TextStyle::Ui,
                Paint::role("text.2"),
            );
        }
        p.rectangle(
            [x - 3., DRAWBAR_TOP - 3.],
            [x + 3., DRAWBAR_TOP + DRAWBAR_TRAVEL + 3.],
            CORNER,
            Style {
                fill: Some(Paint::role("surface.0")),
                ..Style::stroke(Paint::role("line.2"), 1.)
            },
        );
        if on {
            p.rectangle(
                [x - 3., DRAWBAR_TOP - 3.],
                [x + 3., y],
                CORNER,
                Style::fill(Paint::role(INK)),
            );
        }
        p.rectangle(
            [x - 11., y - 7.],
            [x + 11., y + 7.],
            CORNER,
            Style {
                fill: Some(if on {
                    Paint::role("text.1").mix(0.25)
                } else {
                    Paint::role("surface.5")
                }),
                ..Style::stroke(Paint::role(if on { INK } else { "text.3" }), 1.)
            },
        );
        p.line(
            [x - 6., y],
            [x + 6., y],
            Paint::role(if on { "surface.2" } else { "text.2" }),
            2.,
        );
        p.value(
            [x, 181.],
            step.to_string(),
            Alignment::Center,
            TextStyle::Small,
            Paint::role(if on { INK } else { "text.3" }),
        );
        target(
            p,
            id,
            [x - 15., 47.],
            [x + 15., 171.],
            Action::Drag {
                x: None,
                y: Some(Axis {
                    param_id: wire(params, id),
                    per_unit: 1. / DRAWBAR_TRAVEL,
                }),
            },
        );
    }
    let enabled = plain(params, "percussion") != 0.;
    button(
        p,
        "percussion",
        if enabled { "on" } else { "off" },
        [427., 32.],
        156.,
        enabled,
        toggle(params, "percussion"),
    );
    for (i, (id, caption)) in [("perc_soft", "soft"), ("perc_fast", "fast")]
        .into_iter()
        .enumerate()
    {
        button(
            p,
            id,
            caption,
            [427. + 80. * i as f32, 67.],
            76.,
            plain(params, id) != 0.,
            toggle(params, id),
        );
    }
    for (i, key) in ["second", "third"].into_iter().enumerate() {
        button(
            p,
            key,
            key,
            [427. + 80. * i as f32, 102.],
            76.,
            plain(params, "perc_harmonic") == i as f64,
            set(params, "perc_harmonic", i),
        );
    }
    p.line([427., 143.], [583., 143.], Paint::role("line.2"), 1.);
    let choices = [
        "off",
        "scanner-v1",
        "scanner-v2",
        "scanner-v3",
        "scanner-c1",
        "scanner-c2",
        "scanner-c3",
    ];
    p.label(
        [427., 168.],
        "scanner",
        Alignment::Left,
        TextStyle::Ui,
        Paint::role("text.1"),
    );
    target(
        p,
        "scanner",
        [506., 154.],
        [583., 182.],
        Action::Dropdown {
            param_id: wire(params, "scanner"),
            options: choices.into_iter().map(str::to_owned).collect(),
        },
    );
}

fn horizontal(params: &Parameters, id: &str, travel: f32) -> Action {
    Action::Drag {
        x: Some(Axis {
            param_id: wire(params, id),
            per_unit: 1. / travel,
        }),
        y: None,
    }
}

fn transistor(p: &mut Painter, params: &Parameters) {
    heading(p, 12., 18., "manual");
    heading(p, 294., 18., "bass");
    heading(p, 423., 18., "tone");
    divider(p, 282.);
    divider(p, 410.);
    for (i, id) in TRANSISTOR_TABS.into_iter().enumerate() {
        let x = if i < 5 {
            12. + i as f32 * 53.
        } else {
            294. + (i - 5) as f32 * 54.
        };
        let on = plain(params, id) != 0.;
        let mid = x + 24.;
        tile(p, [x, 35.], [x + 48., 186.], on);
        label(
            p,
            [mid, 59.],
            match i {
                5 => "tab_16",
                6 => "tab_8",
                _ => id,
            },
            on,
        );
        p.rectangle(
            [mid - 3., 87.],
            [mid + 3., 145.],
            CORNER,
            Style::fill(Paint::role(if on { INK } else { "surface.0" })),
        );
        let y = if on { 133. } else { 87. };
        p.rectangle(
            [mid - 11., y],
            [mid + 11., y + 12.],
            CORNER,
            Style::fill(Paint::role(if on { "text.1" } else { "text.3" })),
        );
        p.label(
            [mid, 168.],
            if on { "on" } else { "off" },
            Alignment::Center,
            TextStyle::Small,
            Paint::role("text.2"),
        );
        target(p, id, [x, 35.], [x + 48., 186.], toggle(params, id));
    }
    for (i, id) in ["brightness", "vibrato_depth"].into_iter().enumerate() {
        let y = 56. + i as f32 * 70.;
        let v = plain(params, id) as f32;
        p.label(
            [423., y],
            id,
            Alignment::Left,
            TextStyle::Ui,
            Paint::role("text.2"),
        );
        p.value(
            [583., y],
            format!("{:.0} %", v * 100.),
            Alignment::Right,
            TextStyle::Small,
            Paint::role("text.1"),
        );
        let end = 428. + v * RAIL;
        p.line(
            [428., y + 30.],
            [428. + RAIL, y + 30.],
            Paint::role("surface.5"),
            4.,
        );
        if v > 0. {
            p.line([428., y + 30.], [end, y + 30.], Paint::role(INK), 4.);
        }
        p.circle([end, y + 30.], 5., Style::fill(Paint::role("text.1")));
        target(
            p,
            id,
            [422., y - 10.],
            [584., y + 45.],
            horizontal(params, id, RAIL),
        );
    }
}

fn accordion(p: &mut Painter, params: &Parameters) {
    let harmonium = plain(params, "acc_build") != 0.;
    heading(p, 11., 18., "acc-reeds");
    for (index, id) in REGISTER_IDS.into_iter().enumerate() {
        let x = 42. + index as f32 * REED_PITCH;
        let on = plain(params, "acc_register") == index as f64;
        let min = [x - 30., 32.];
        let max = [x + 30., 113.];
        tile(p, min, max, on);
        p.circle(
            [x, 62.],
            17.,
            Style::stroke(Paint::role(if on { INK } else { "text.3" }), 1.),
        );
        for y in [56., 68.] {
            p.line([x - 15., y], [x + 15., y], Paint::role("surface.5"), 1.);
        }
        for (center, audible) in [[x, 72.], [x - 7., 62.], [x, 62.], [x + 7., 62.], [x, 52.]]
            .into_iter()
            .zip(komponist_pipe::activity::treble_banks(index, harmonium))
        {
            if audible {
                p.circle(
                    center,
                    2.,
                    Style::fill(Paint::role(if on { INK } else { "text.1" })),
                );
            }
        }
        p.label(
            [x, 97.],
            id,
            Alignment::Center,
            TextStyle::Small,
            Paint::role("text.1").mix(if on { 0.25 } else { 0. }),
        );
        target(p, id, min, max, set(params, "acc_register", index));
    }
    p.line([11., 125.], [585., 125.], Paint::role("line.2"), 1.);
    heading(p, 11., 145., "acc-build");
    let pitch = if harmonium { 289. } else { 143. };
    for (i, key) in ["accordion-build", "harmonium"].into_iter().enumerate() {
        button(
            p,
            key,
            if i == 0 { "accordion" } else { key },
            [11. + pitch * i as f32, 161.],
            pitch - 5.,
            i == usize::from(harmonium),
            set(params, "acc_build", i),
        );
    }
    if !harmonium {
        heading(p, 304., 145., "acc-bass-register");
        for (i, key) in ["bass", "contrabass", "bright"].into_iter().enumerate() {
            button(
                p,
                key,
                key,
                [304. + 95. * i as f32, 161.],
                90.,
                plain(params, "acc_bass_register") == i as f64,
                set(params, "acc_bass_register", i),
            );
        }
    }
}
