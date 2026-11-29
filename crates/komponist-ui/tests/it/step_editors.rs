//! #425 step-sequence editor, sample grid, quantize graph and timed LFO shape: snapshots of every
//! widget in its states in German and English (`-en`), and the editing on the real widgets (one
//! write per stroke, Shift line, Alt-click, keys, context menu, handles, AccessKit nodes).

use egui::accesskit::Role;
use egui::{Event, Key, Modifiers, PointerButton, Pos2, Ui, Vec2, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use komponist_model::params::{ParamId, ParamInfo, ParamKind, Scale, Unit};
use komponist_tokens::TrackPalette;
use komponist_ui::snapshot::{self, Snapshots};
use komponist_ui::widgets::device::cell_width;
use komponist_ui::widgets::device::graph::data::{
    self, DataEdit, DataFormat, DataOp, DataStyle, DataView, Templates,
};
use komponist_ui::widgets::device::graph::gallery::{DEMO_VOLUME, DEMO_WAVE};
use komponist_ui::widgets::device::graph::sample_grid::SampleGrid;
use komponist_ui::widgets::device::graph::steps::{StepMarker, Steps};
use komponist_ui::widgets::device::graph::{Graph, Look, SlotInfo, configs};
use komponist_ui::{Lang, State};

/// Hue of the proposal's "Chip" track.
const CHIP: u16 = 325;
/// The step editor in the Pixel layout: 8 columns over rows 0, 1 and the top half of row 2.
const STEPS: Vec2 = vec2(476.0, 166.0);
/// The sample grid and the LFO shape: 4 columns over 1.5 rows.
const GRID: Vec2 = vec2(236.0, 98.0);

fn padded_64(head: &[i16], fill: i16) -> Vec<i16> {
    let mut v = vec![fill; 64];
    v[..head.len()].copy_from_slice(head);
    v
}

/// German or English, by language.
fn tr(lang: Lang, de: &'static str, en: &'static str) -> &'static str {
    if lang == Lang::De { de } else { en }
}

fn slug(lang: Lang) -> &'static str {
    if lang == Lang::De { "" } else { "-en" }
}

fn shape_rows(lang: Lang) -> Vec<String> {
    let rows = if lang == Lang::De {
        ["Puls", "Dre", "Eig", "R L", "R K"]
    } else {
        ["Pul", "Tri", "Cus", "N L", "N S"]
    };
    rows.map(str::to_owned).to_vec()
}

fn templates(lang: Lang) -> Vec<(u32, String)> {
    let labels = if lang == Lang::De {
        [
            "Zupfen",
            "Abklingen",
            "Halten",
            "Tremolo",
            "Echo",
            "Anschwellen",
        ]
    } else {
        ["Pluck", "Decay", "Hold", "Tremolo", "Echo", "Swell"]
    };
    labels
        .iter()
        .enumerate()
        .map(|(i, l)| (i as u32 + 1, (*l).to_owned()))
        .collect()
}

/// The sequence kinds of sheet `03-sequences` and the page `02-steps`.
fn steps_kinds(ui: &mut Ui, lang: Lang) {
    komponist_ui::set_lang(ui.ctx(), lang);
    let pal = TrackPalette::new(CHIP);
    let vol = padded_64(&DEMO_VOLUME, 0);
    let arp = padded_64(&[0, 4, 7, 0, 4, 7], 0);
    let pitch = padded_64(
        &[0, -8, -16, -24, -32, -32, -40, -40, -48, -48, -56, -56],
        0,
    );
    let shape = padded_64(&[3, 1, 1, 1, 1, 1, 1, 1], 1);
    let rows = shape_rows(lang);
    egui::Grid::new("kinds")
        .spacing(vec2(16.0, 16.0))
        .show(ui, |ui| {
            Steps::new(
                DataView::new(&vol, 0, 15),
                tr(lang, "Sequenz · Lautstärke", "Sequence · Volume"),
                STEPS,
                &pal,
            )
            .len(24)
            .looped(Some((11, 14)))
            .release(Some(15))
            .playheads(&[11])
            .show(ui);
            Steps::new(
                DataView::new(&arp, -12, 127)
                    .style(DataStyle::Value)
                    .mode((-12, 24), DataFormat::Number),
                tr(
                    lang,
                    "Sequenz · Arpeggio · Versatz",
                    "Sequence · Arpeggio · Offset",
                ),
                STEPS,
                &pal,
            )
            .len(6)
            .looped(Some((1, 6)))
            .playheads(&[1, 3, 4])
            .show(ui);
            ui.end_row();
            Steps::new(
                DataView::new(&pitch, -64, 63).style(DataStyle::Bipolar),
                tr(
                    lang,
                    "Sequenz · Tonhöhe · Summiert",
                    "Sequence · Pitch · Cumulative",
                ),
                STEPS,
                &pal,
            )
            .len(12)
            .show(ui);
            Steps::new(
                DataView::new(&shape, 0, 4)
                    .style(DataStyle::Rows)
                    .rows(&rows),
                tr(lang, "Sequenz · Form", "Sequence · Shape"),
                STEPS,
                &pal,
            )
            .len(8)
            .show(ui);
            ui.end_row();
        });
}

/// 64 steps with the hover tooltip, a sequence that is off, a bypassed one and a fixed-note
/// arpeggio.
fn steps_states(ui: &mut Ui, lang: Lang) {
    komponist_ui::set_lang(ui.ctx(), lang);
    let pal = TrackPalette::new(CHIP);
    let long: Vec<i16> = (0..64).map(|i| (15 - i / 4).max(0) as i16).collect();
    let zeros = vec![0; 64];
    let vol = padded_64(&DEMO_VOLUME, 0);
    let fixed = padded_64(&[36, 36, 48, 43, 40, 36], 36);
    egui::Grid::new("states")
        .spacing(vec2(16.0, 40.0))
        .show(ui, |ui| {
            Steps::new(
                DataView::new(&long, 0, 15),
                tr(lang, "Sequenz · Lautstärke · 64", "Sequence · Volume · 64"),
                STEPS,
                &pal,
            )
            .len(58)
            .hovered(Some(6))
            .show(ui);
            Steps::new(
                DataView::new(&zeros, -64, 63).style(DataStyle::Bipolar),
                tr(lang, "Sequenz · Tonhöhe", "Sequence · Pitch"),
                STEPS,
                &pal,
            )
            .len(16)
            .on(false)
            .show(ui);
            ui.end_row();
            Steps::new(
                DataView::new(&vol, 0, 15),
                tr(lang, "Sequenz · Lautstärke", "Sequence · Volume"),
                STEPS,
                &pal,
            )
            .len(24)
            .looped(Some((11, 14)))
            .release(Some(15))
            .playheads(&[11])
            .look(Look::Bypass)
            .show(ui);
            Steps::new(
                DataView::new(&fixed, -12, 127)
                    .style(DataStyle::Value)
                    .mode((0, 127), DataFormat::Note),
                tr(
                    lang,
                    "Sequenz · Arpeggio · Fest",
                    "Sequence · Arpeggio · Fixed",
                ),
                STEPS,
                &pal,
            )
            .len(6)
            .show(ui);
            ui.end_row();
        });
}

/// Fixed-note arpeggios whose values lie further apart than the 25-row window: C2 … C5 in rows
/// as high as the minimum allows and more, and the whole MIDI range in compressed rows (review
/// of #434).
fn steps_wide_values(ui: &mut Ui, lang: Lang) {
    komponist_ui::set_lang(ui.ctx(), lang);
    let pal = TrackPalette::new(CHIP);
    let wide = padded_64(&[36, 72, 48, 60, 43, 67, 36, 72], 60);
    let full = padded_64(&[0, 127, 60, 36, 96, 12, 120, 60], 60);
    egui::Grid::new("wide")
        .spacing(vec2(16.0, 16.0))
        .show(ui, |ui| {
            for (values, de, en) in [
                (
                    &wide,
                    "Sequenz · Arpeggio · Fest",
                    "Sequence · Arpeggio · Fixed",
                ),
                (&full, "Sequenz · Noten", "Sequence · Notes"),
            ] {
                Steps::new(
                    DataView::new(values, -12, 127)
                        .style(DataStyle::Value)
                        .mode((0, 127), DataFormat::Note),
                    tr(lang, de, en),
                    STEPS,
                    &pal,
                )
                .len(8)
                .show(ui);
            }
            ui.end_row();
        });
}

fn steps_menu(ui: &mut Ui, lang: Lang) {
    komponist_ui::set_lang(ui.ctx(), lang);
    let templates = templates(lang);
    komponist_ui::state::force(ui, State::REST, |ui| {
        data::menu_still(
            ui,
            tr(lang, "Sequenz · Lautstärke", "Sequence · Volume"),
            Some(Templates {
                label: tr(lang, "Vorlage", "Template"),
                entries: &templates,
            }),
            Some(0),
            Some(0),
        );
    });
}

fn pulse(duty: f64) -> Vec<i16> {
    (0..32)
        .map(|i| if f64::from(i) < 32.0 * duty { 15 } else { 0 })
        .collect()
}

/// A sample grid of the sheet: German and English title, values, editable, look.
type GridSample<'a> = (&'static str, &'static str, &'a [i16], bool, Look);

fn sample_grids(ui: &mut Ui, lang: Lang) {
    komponist_ui::set_lang(ui.ctx(), lang);
    let pal = TrackPalette::new(CHIP);
    let tri: Vec<i16> = (0..32).map(|i| if i < 16 { i } else { 31 - i }).collect();
    let noise: Vec<i16> = (0..32)
        .map(|i: i16| if (i * 7 + i / 3) % 5 < 2 { 15 } else { 0 })
        .collect();
    let byte: Vec<i16> = (0..64)
        .map(|i| (127.0 + 120.0 * (f64::from(i) / 64.0 * std::f64::consts::TAU).sin()) as i16)
        .collect();
    let p125 = pulse(0.125);
    let p50 = pulse(0.5);
    let rows: [[GridSample<'_>; 3]; 2] = [
        [
            (
                "Welle · Puls 12.5 %",
                "Wave · Pulse 12.5%",
                &p125,
                false,
                Look::Normal,
            ),
            (
                "Welle · Puls 50 %",
                "Wave · Pulse 50%",
                &p50,
                false,
                Look::Normal,
            ),
            (
                "Welle · Dreieck",
                "Wave · Triangle",
                &tri,
                false,
                Look::Normal,
            ),
        ],
        [
            (
                "Welle · Rauschen lang",
                "Wave · Noise long",
                &noise,
                false,
                Look::Normal,
            ),
            (
                "Welle · Dreieck",
                "Wave · Triangle",
                &tri,
                false,
                Look::Bypass,
            ),
            ("8 Bit", "8 bit", &byte, true, Look::Normal),
        ],
    ];
    egui::Grid::new("grids")
        .spacing(vec2(16.0, 40.0))
        .show(ui, |ui| {
            for row in &rows {
                for (de, en, values, editable, look) in row {
                    let max = if values.len() == 64 { 255 } else { 15 };
                    SampleGrid::new(
                        DataView::new(values, 0, max).editable(*editable),
                        tr(lang, de, en),
                        GRID,
                        &pal,
                    )
                    .look(*look)
                    .show(ui);
                }
                ui.end_row();
            }
            SampleGrid::new(
                DataView::new(&DEMO_WAVE, 0, 15),
                tr(lang, "Welle · Eigene", "Wave · Custom"),
                GRID,
                &pal,
            )
            .hovered(Some(11))
            .show(ui);
            ui.end_row();
        });
}

fn param(id: &str, name: &str, kind: ParamKind, default: f64, unit: Unit) -> ParamInfo {
    ParamInfo::new(ParamId::new(id), name, kind, default).unit(unit)
}

fn quantize(ui: &mut Ui, lang: Lang) {
    komponist_ui::set_lang(ui.ctx(), lang);
    let pal = TrackPalette::new(CHIP);
    let rate = param(
        "rate",
        "Rate",
        ParamKind::scaled(1000.0, 48_000.0, Scale::Log),
        48_000.0,
        Unit::Hz,
    );
    let bits = param("bits", "Bits", ParamKind::lin(2.0, 16.0), 16.0, Unit::None);
    let infos = [
        SlotInfo::from_param(&bits, false),
        SlotInfo::from_param(&rate, false),
    ];
    let characters = [
        (16.0, 48_000.0, "Chip · Rein", "Chip · Clean", None),
        (4.0, 16_000.0, "Chip · Konsole", "Chip · Console", Some(0)),
        (4.0, 8_000.0, "Chip · Handheld", "Chip · Handheld", None),
        (
            8.0,
            22_000.0,
            "Chip · Heimcomputer",
            "Chip · Home Computer",
            None,
        ),
    ];
    ui.horizontal(|ui| {
        for (b, r, de, en, selected) in characters {
            let spec =
                configs::quantize(lang, (1000.0, 48_000.0), (2.0, 16.0)).titled(tr(lang, de, en));
            let mut values = [b, r];
            komponist_ui::state::force(ui, State::REST, |ui| {
                Graph::new(&spec, &mut values, &infos, vec2(cell_width(3), 98.0))
                    .track(komponist_tokens::egui_support::color32(pal.base))
                    .selected(selected)
                    .show(ui);
            });
        }
    });
}

fn lfo_timed(ui: &mut Ui, lang: Lang) {
    komponist_ui::set_lang(ui.ctx(), lang);
    let pal = TrackPalette::new(CHIP);
    let infos = [
        SlotInfo::new(0.0, 5.0, 1.0),
        SlotInfo::new(0.0, 2.0, 0.0),
        SlotInfo::new(0.0, 2.0, 0.0),
    ];
    ui.horizontal(|ui| {
        for (delay, fade) in [(0.25, 0.12), (1.0, 1.0), (0.0, 0.0)] {
            let spec = configs::lfo_shape_timed(lang, Some((2.0, 2.0))).titled(tr(
                lang,
                "Vibrato · Dreieck",
                "Vibrato · Triangle",
            ));
            let mut values = [1.0, delay, fade];
            komponist_ui::state::force(ui, State::REST, |ui| {
                Graph::new(&spec, &mut values, &infos, GRID)
                    .track(komponist_tokens::egui_support::color32(pal.base))
                    .show(ui);
            });
        }
    });
}

#[test]
fn snapshots_in_german_and_english() {
    let mut shots = Snapshots::new();
    type Scene = (&'static str, fn(&mut Ui, Lang));
    let scenes: [Scene; 7] = [
        ("steps-kinds", steps_kinds),
        ("steps-states", steps_states),
        ("steps-wide-values", steps_wide_values),
        ("steps-menu", steps_menu),
        ("sample-grid", sample_grids),
        ("quantize", quantize),
        ("lfo-shape-timed", lfo_timed),
    ];
    for (name, scene) in scenes {
        for lang in [Lang::De, Lang::En] {
            shots.add(&format!("{name}{}", slug(lang)), None, |ui| {
                komponist_ui::state::force(ui, State::REST, |ui| scene(ui, lang));
            });
        }
    }
    shots.finish();
}

// ---------------------------------------------------------------------------------------------
// Behaviour

struct World {
    values: Vec<i16>,
    revision: u64,
    editable: bool,
    edits: Vec<DataEdit>,
    markers: Vec<(StepMarker, u16)>,
    /// The loop and release as the host keeps them (the markers applied).
    looped: (u16, u16),
    release: u16,
    /// Apply writes like a device (new revision) or keep them unanswered.
    answer: bool,
    /// The display mode the view takes, if any (the host's `mode` slot).
    mode: Option<((i16, i16), DataFormat)>,
    /// The editor is not drawn (another array is shown).
    hidden: bool,
}

fn world(values: Vec<i16>) -> World {
    World {
        values,
        revision: 1,
        editable: true,
        edits: Vec::new(),
        markers: Vec::new(),
        looped: (3, 6),
        release: 9,
        answer: true,
        mode: None,
        hidden: false,
    }
}

/// The step editor at the origin plus `space.2` padding, 16 visible steps of 0 … 15.
fn steps_harness(lang: Lang, w: World) -> Harness<'static, World> {
    steps_harness_with(lang, w, STEPS, |values| DataView::new(values, 0, 15))
}

/// [`steps_harness`] with another view of the values and another size.
fn steps_harness_with(
    lang: Lang,
    w: World,
    size: Vec2,
    view: for<'a> fn(&'a [i16]) -> DataView<'a>,
) -> Harness<'static, World> {
    let mut h = snapshot::builder::<World>(1.0)
        .with_size(vec2(520.0, 220.0))
        .with_step_dt(1.0 / 60.0)
        .build_ui_state(
            move |ui, w| {
                komponist_ui::set_lang(ui.ctx(), lang);
                snapshot::padded(ui, |ui| {
                    if w.hidden {
                        return;
                    }
                    let pal = TrackPalette::new(CHIP);
                    let templates = templates(lang);
                    let mut shown = view(&w.values).revision(w.revision).editable(w.editable);
                    if let Some((range, format)) = w.mode {
                        shown = shown.mode(range, format);
                    }
                    let out = Steps::new(
                        shown,
                        tr(lang, "Sequenz · Lautstärke", "Sequence · Volume"),
                        size,
                        &pal,
                    )
                    .len(12)
                    .looped(Some(w.looped))
                    .release(Some(w.release))
                    .templates(Some(Templates {
                        label: tr(lang, "Vorlage", "Template"),
                        entries: &templates,
                    }))
                    .show(ui);
                    if let Some(edit) = out.edit {
                        if w.answer && edit.apply_to(&mut w.values) {
                            w.revision += 1;
                        }
                        w.edits.push(edit);
                    }
                    for &(marker, step) in &out.markers {
                        match marker {
                            StepMarker::LoopStart => w.looped.0 = step,
                            StepMarker::LoopEnd => w.looped.1 = step,
                            StepMarker::Release => w.release = step,
                        }
                    }
                    w.markers.extend(out.markers);
                });
            },
            w,
        );
    h.run();
    h
}

/// Where the steps of a harness are, from their AccessKit nodes: the left edge of the first,
/// the step width, the top and bottom of the plot.
struct Plot {
    x0: f32,
    sw: f32,
    top: f32,
    bottom: f32,
    levels: f32,
}

fn plot(h: &Harness<'_, World>, prefixes: &[&str], levels: f32) -> Plot {
    let mut rects: Vec<egui::Rect> = h
        .get_all_by_role(Role::Slider)
        .filter(|n| {
            n.accesskit_node()
                .label()
                .is_some_and(|l| prefixes.iter().any(|p| l.starts_with(p)))
        })
        .map(|n| n.rect())
        .collect();
    rects.sort_by(|a, b| a.left().total_cmp(&b.left()));
    let first = rects[0];
    Plot {
        x0: first.left(),
        sw: first.width(),
        top: first.top(),
        bottom: first.bottom(),
        levels,
    }
}

impl Plot {
    /// The centre of step `i` (0-based) at the height of value `v` (0 … levels).
    fn at(&self, i: usize, v: f32) -> Pos2 {
        let lh = (self.bottom - self.top) / self.levels;
        Pos2::new(self.x0 + (i as f32 + 0.5) * self.sw, self.bottom - v * lh)
    }
}

/// The plot of [`steps_harness`].
fn steps_plot(h: &Harness<'_, World>) -> Plot {
    plot(h, &["Schritt ", "Step "], 15.0)
}

fn pause(h: &mut Harness<'_, World>) {
    for _ in 0..5 {
        h.step();
    }
}

fn press(h: &mut Harness<'_, World>, at: Pos2, modifiers: Modifiers, pressed: bool) {
    h.event(Event::PointerMoved(at));
    h.event(Event::ModifiersChanged(modifiers));
    h.event(Event::PointerButton {
        pos: at,
        button: PointerButton::Primary,
        pressed,
        modifiers,
    });
    h.step();
}

fn stroke(h: &mut Harness<'_, World>, points: &[Pos2], modifiers: Modifiers) {
    pause(h);
    press(h, points[0], modifiers, true);
    for p in &points[1..] {
        h.event(Event::PointerMoved(*p));
        h.step();
    }
    press(h, *points.last().unwrap(), modifiers, false);
    h.event(Event::ModifiersChanged(Modifiers::NONE));
    h.run();
}

fn key(h: &mut Harness<'_, World>, key: Key, modifiers: Modifiers) {
    h.event(Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    });
    h.event(Event::Key {
        key,
        physical_key: None,
        pressed: false,
        repeat: false,
        modifiers,
    });
    h.run();
}

#[test]
fn a_stroke_is_one_write_of_the_touched_range() {
    let mut h = steps_harness(Lang::De, world(vec![0; 64]));
    let p = steps_plot(&h);
    // Draw from step 2 at 4 to step 5 at 10, skipping steps between frames.
    stroke(&mut h, &[p.at(2, 4.0), p.at(5, 10.0)], Modifiers::NONE);
    let w = h.state();
    assert_eq!(w.edits.len(), 1, "{:?}", w.edits);
    let DataEdit::Write {
        revision,
        offset,
        values,
        op,
    } = &w.edits[0]
    else {
        panic!("a write");
    };
    assert_eq!((*revision, *offset, *op), (1, 2, DataOp::Draw));
    assert_eq!(values, &[4, 6, 8, 10]);
    assert_eq!(&w.values[..7], &[0, 0, 4, 6, 8, 10, 0]);
}

#[test]
fn shift_draws_a_line_and_alt_click_resets() {
    let mut h = steps_harness(Lang::En, world(vec![7; 64]));
    let p = steps_plot(&h);
    stroke(
        &mut h,
        &[p.at(1, 2.0), p.at(8, 9.0), p.at(4, 14.0), p.at(5, 12.0)],
        Modifiers::SHIFT,
    );
    {
        let w = h.state();
        assert_eq!(w.edits.len(), 1, "{:?}", w.edits);
        // The line from step 1 at 2 to the release point, step 5 at 12; the detour to step 8
        // is not kept.
        assert_eq!(&w.values[..10], &[7, 2, 5, 7, 10, 12, 7, 7, 7, 7]);
    }
    stroke(&mut h, &[p.at(5, 3.0)], Modifiers::ALT);
    let w = h.state();
    assert_eq!(w.edits.len(), 2);
    assert!(matches!(
        w.edits[1],
        DataEdit::Write {
            offset: 5,
            op: DataOp::Reset,
            ..
        }
    ));
    assert_eq!(w.values[5], 0, "the default of a stack is its minimum");
}

#[test]
fn an_unanswered_edit_blocks_input_until_its_timeout() {
    let mut w = world(vec![0; 64]);
    w.answer = false;
    let mut h = steps_harness(Lang::De, w);
    let p = steps_plot(&h);
    stroke(&mut h, &[p.at(0, 5.0)], Modifiers::NONE);
    stroke(&mut h, &[p.at(1, 5.0)], Modifiers::NONE);
    assert_eq!(
        h.state().edits.len(),
        1,
        "the second stroke waits for the reply"
    );
    // One second later the pending stroke is dropped and the editor takes input again.
    for _ in 0..70 {
        h.step();
    }
    stroke(&mut h, &[p.at(1, 5.0)], Modifiers::NONE);
    assert_eq!(h.state().edits.len(), 2);
}

#[test]
fn every_visible_step_is_a_node_and_the_arrows_change_it() {
    let mut values = vec![0; 64];
    values[6] = 13;
    let mut h = steps_harness(Lang::De, world(values));
    h.get_by_role_and_label(Role::Group, "Sequenz · Lautstärke");
    let steps = h.get_all_by_role(Role::Slider).count();
    // 16 visible steps plus three handles.
    assert_eq!(steps, 16 + 3);
    let node = h.get_by_role_and_label(Role::Slider, "Schritt 7, 13");
    assert_eq!(node.accesskit_node().numeric_value(), Some(13.0));
    h.get_by_role_and_label(Role::Slider, "Schleifenanfang");
    h.get_by_role_and_label(Role::Slider, "Schleifenende");
    h.get_by_role_and_label(Role::Slider, "Freigabe");
    h.get_by_role_and_label(Role::Slider, "Schritt 7, 13")
        .focus();
    h.run();
    key(&mut h, Key::ArrowUp, Modifiers::NONE);
    assert_eq!(h.state().values[6], 14);
    // → moves to step 8, whose ↓ stays at 0.
    key(&mut h, Key::ArrowRight, Modifiers::NONE);
    key(&mut h, Key::ArrowUp, Modifiers::NONE);
    assert_eq!(h.state().values[7], 1);
    let ops: Vec<_> = h
        .state()
        .edits
        .iter()
        .map(|e| match e {
            DataEdit::Write { op, .. } => *op,
            DataEdit::Action { .. } => panic!("no action"),
        })
        .collect();
    assert_eq!(ops, [DataOp::Value, DataOp::Value]);
}

#[test]
fn the_nodes_speak_english() {
    let mut values = vec![0; 64];
    values[6] = 13;
    let h = steps_harness(Lang::En, world(values));
    h.get_by_role_and_label(Role::Slider, "Step 7, 13");
    h.get_by_role_and_label(Role::Slider, "Loop start");
    h.get_by_role_and_label(Role::Slider, "Loop end");
    let release = h.get_by_role_and_label(Role::Slider, "Release");
    assert_eq!(release.accesskit_node().value().as_deref(), Some("Step 9"));
}

#[test]
fn keys_run_the_commands_of_the_menu() {
    let values: Vec<i16> = (0..64).map(|i| (i % 16) as i16).collect();
    let mut h = steps_harness(Lang::De, world(values));
    h.get_by_role_and_label(Role::Slider, "Schritt 1, 0")
        .focus();
    h.run();
    key(&mut h, Key::ArrowLeft, Modifiers::COMMAND);
    // Shift left over the length of 12: 1 … 11, then 0.
    assert_eq!(
        &h.state().values[..13],
        &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 0, 12]
    );
    pause(&mut h);
    key(&mut h, Key::C, Modifiers::COMMAND);
    key(&mut h, Key::Delete, Modifiers::NONE);
    assert_eq!(
        h.state().values[..13],
        [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 12]
    );
    pause(&mut h);
    key(&mut h, Key::V, Modifiers::COMMAND);
    assert_eq!(
        h.state().values[..12],
        [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 0]
    );
    let ops: Vec<_> = h
        .state()
        .edits
        .iter()
        .filter_map(|e| match e {
            DataEdit::Write { op, .. } => Some(*op),
            DataEdit::Action { .. } => None,
        })
        .collect();
    assert_eq!(ops, [DataOp::ShiftLeft, DataOp::Clear, DataOp::Paste]);
}

#[test]
fn the_context_menu_reverses_and_runs_templates() {
    let values: Vec<i16> = (0..64).map(|i| (i % 16) as i16).collect();
    let mut h = steps_harness(Lang::De, world(values));
    let p = steps_plot(&h);
    let at = p.at(3, 5.0);
    for button in [PointerButton::Secondary] {
        h.event(Event::PointerMoved(at));
        for pressed in [true, false] {
            h.event(Event::PointerButton {
                pos: at,
                button,
                pressed,
                modifiers: Modifiers::NONE,
            });
            h.step();
        }
    }
    h.run();
    h.get_by_label("Umkehren").click();
    h.run();
    assert_eq!(
        h.state().values[..12],
        [11, 10, 9, 8, 7, 6, 5, 4, 3, 2, 1, 0]
    );
    assert!(matches!(
        h.state().edits[0],
        DataEdit::Write {
            op: DataOp::Reverse,
            offset: 0,
            ..
        }
    ));
}

#[test]
fn the_handles_move_loop_and_release_by_whole_steps() {
    let mut h = steps_harness(Lang::De, world(vec![0; 64]));
    let p = steps_plot(&h);
    // The loop's end sits on the right edge of step 6, in the strip above the plot.
    let from = Pos2::new(p.x0 + 6.0 * p.sw, p.top - 4.0);
    let to = Pos2::new(p.x0 + 9.0 * p.sw + 2.0, p.top - 4.0);
    pause(&mut h);
    press(&mut h, from, Modifiers::NONE, true);
    for k in 1..=6 {
        h.event(Event::PointerMoved(from + (to - from) * (k as f32 / 6.0)));
        h.step();
    }
    press(&mut h, to, Modifiers::NONE, false);
    h.run();
    let last = h
        .state()
        .markers
        .iter()
        .rev()
        .find(|(m, _)| *m == StepMarker::LoopEnd)
        .copied();
    assert_eq!(last, Some((StepMarker::LoopEnd, 9)));
    assert!(h.state().edits.is_empty(), "a handle edits no values");
    // ← on the focused release handle.
    h.get_by_role_and_label(Role::Slider, "Freigabe").focus();
    h.run();
    key(&mut h, Key::ArrowLeft, Modifiers::NONE);
    assert_eq!(
        h.state().markers.last().copied(),
        Some((StepMarker::Release, 8))
    );
}

#[test]
fn a_read_only_grid_takes_no_strokes_and_disables_its_nodes() {
    let mut h = snapshot::builder::<World>(1.0)
        .with_size(vec2(300.0, 160.0))
        .with_step_dt(1.0 / 60.0)
        .build_ui_state(
            |ui, w| {
                snapshot::padded(ui, |ui| {
                    let pal = TrackPalette::new(CHIP);
                    let out = SampleGrid::new(
                        DataView::new(&w.values, 0, 15)
                            .default_value(8)
                            .revision(w.revision)
                            .editable(w.editable),
                        "Welle",
                        GRID,
                        &pal,
                    )
                    .show(ui);
                    if let Some(edit) = out.edit {
                        if edit.apply_to(&mut w.values) {
                            w.revision += 1;
                        }
                        w.edits.push(edit);
                    }
                });
            },
            {
                let mut w = world(vec![0; 32]);
                w.editable = false;
                w
            },
        );
    h.run();
    let node = h.get_by_role_and_label(Role::Slider, "Probe 12, 0");
    assert!(node.accesskit_node().is_disabled());
    // The top cell of sample 12 (16 levels).
    let p = plot(&h, &["Probe "], 16.0);
    let at = p.at(11, 15.5);
    stroke(&mut h, &[at], Modifiers::NONE);
    assert!(h.state().edits.is_empty());
    h.state_mut().editable = true;
    h.run();
    stroke(&mut h, &[at], Modifiers::NONE);
    assert_eq!(h.state().values[11], 15);
    stroke(&mut h, &[at], Modifiers::ALT);
    assert_eq!(h.state().values[11], 8, "Alt-click sets the default");
    h.get_by_role_and_label(Role::Slider, "Probe 12, 8");
}

#[test]
fn a_tap_in_one_pass_draws_and_focuses_the_step() {
    let mut h = steps_harness(Lang::De, world(vec![0; 64]));
    let p = steps_plot(&h);
    let at = p.at(2, 6.0);
    pause(&mut h);
    h.event(Event::PointerMoved(at));
    for pressed in [true, false] {
        h.event(Event::PointerButton {
            pos: at,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        });
    }
    h.run();
    assert_eq!(h.state().values[2], 6, "{:?}", h.state().edits);
    key(&mut h, Key::ArrowUp, Modifiers::NONE);
    assert_eq!(h.state().values[2], 7);
}

#[test]
fn an_arrow_right_after_a_tap_edits_the_tapped_step() {
    let mut h = steps_harness(Lang::De, world(vec![0; 64]));
    let p = steps_plot(&h);
    let at = p.at(4, 8.0);
    pause(&mut h);
    h.event(Event::PointerMoved(at));
    for pressed in [true, false] {
        h.event(Event::PointerButton {
            pos: at,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        });
    }
    // One pass for the tap, the key in the very next one (no settling passes between).
    h.step();
    for pressed in [true, false] {
        h.event(Event::Key {
            key: Key::ArrowUp,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: Modifiers::NONE,
        });
    }
    h.step();
    h.run();
    assert_eq!(h.state().values[4], 9, "{:?}", h.state().edits);
}

// ---------------------------------------------------------------------------------------------
// Review regressions (#434)

fn hold(h: &mut Harness<'_, World>, at: Pos2) {
    pause(h);
    press(h, at, Modifiers::NONE, true);
}

fn set_value(h: &mut Harness<'_, World>, label: &str, value: f64) {
    h.get_by_role_and_label(Role::Slider, label)
        .set_value_accesskit(value);
}

#[test]
fn nothing_else_writes_while_a_stroke_owns_the_editor() {
    let mut h = steps_harness(Lang::De, world(vec![0; 64]));
    let p = steps_plot(&h);
    hold(&mut h, p.at(2, 5.0));
    set_value(&mut h, "Schritt 9, 0", 12.0);
    h.step();
    h.event(Event::PointerMoved(p.at(3, 6.0)));
    h.step();
    press(&mut h, p.at(3, 6.0), Modifiers::NONE, false);
    h.run();
    let w = h.state();
    assert_eq!(w.edits.len(), 1, "{:?}", w.edits);
    assert!(matches!(
        w.edits[0],
        DataEdit::Write {
            op: DataOp::Draw,
            ..
        }
    ));
    assert_eq!(
        w.values[8], 0,
        "the AccessKit request during the stroke is dropped"
    );
}

#[test]
fn a_stroke_over_changed_or_read_only_values_is_dropped() {
    for read_only in [false, true] {
        let mut h = steps_harness(Lang::De, world(vec![0; 64]));
        let p = steps_plot(&h);
        hold(&mut h, p.at(2, 5.0));
        h.event(Event::PointerMoved(p.at(4, 9.0)));
        h.step();
        if read_only {
            h.state_mut().editable = false;
        } else {
            // The device changed its values under the stroke.
            h.state_mut().revision += 1;
        }
        h.step();
        press(&mut h, p.at(4, 9.0), Modifiers::NONE, false);
        h.run();
        assert!(
            h.state().edits.is_empty(),
            "{read_only}: {:?}",
            h.state().edits
        );
    }
    // An unchanged, editable view still writes once.
    let mut h = steps_harness(Lang::De, world(vec![0; 64]));
    let p = steps_plot(&h);
    hold(&mut h, p.at(2, 5.0));
    press(&mut h, p.at(2, 5.0), Modifiers::NONE, false);
    h.run();
    assert_eq!(h.state().edits.len(), 1);
}

#[test]
fn the_release_position_belongs_to_the_stroke() {
    let mut h = steps_harness(Lang::De, world(vec![0; 64]));
    let p = steps_plot(&h);
    hold(&mut h, p.at(1, 3.0));
    // Move and release in the same pass.
    let end = p.at(4, 12.0);
    h.event(Event::PointerMoved(end));
    h.event(Event::PointerButton {
        pos: end,
        button: PointerButton::Primary,
        pressed: false,
        modifiers: Modifiers::NONE,
    });
    h.run();
    assert_eq!(&h.state().values[..6], &[0, 3, 6, 9, 12, 0]);
}

#[test]
fn a_template_waits_for_the_device_before_new_strokes() {
    let mut w = world(vec![0; 64]);
    w.answer = false;
    let mut h = steps_harness(Lang::De, w);
    let p = steps_plot(&h);
    let at = p.at(3, 5.0);
    h.event(Event::PointerMoved(at));
    for pressed in [true, false] {
        h.event(Event::PointerButton {
            pos: at,
            button: PointerButton::Secondary,
            pressed,
            modifiers: Modifiers::NONE,
        });
        h.step();
    }
    h.run();
    h.get_by_label("Vorlage").click();
    h.run();
    h.get_by_label("Zupfen").click();
    h.run();
    assert!(matches!(
        h.state().edits.as_slice(),
        [DataEdit::Action { id: 1, .. }]
    ));
    stroke(&mut h, &[p.at(5, 7.0)], Modifiers::NONE);
    assert_eq!(
        h.state().edits.len(),
        1,
        "no stroke on the values before the template"
    );
    for _ in 0..70 {
        h.step();
    }
    stroke(&mut h, &[p.at(5, 7.0)], Modifiers::NONE);
    assert_eq!(h.state().edits.len(), 2);
}

#[test]
fn one_pass_never_crosses_the_loop_ends() {
    let mut h = steps_harness(Lang::De, world(vec![0; 64]));
    // The loop is 3–6: the start asks for 8, the end for 2, in the same pass.
    for (label, value) in [("Schleifenanfang", 8.0), ("Schleifenende", 2.0)] {
        let (target_node, target_tree) = h
            .get_by_role_and_label(Role::Slider, label)
            .accesskit_node()
            .locate();
        h.event(Event::AccessKitActionRequest(
            egui::accesskit::ActionRequest {
                action: egui::accesskit::Action::SetValue,
                target_tree,
                target_node,
                data: Some(egui::accesskit::ActionData::NumericValue(value)),
            },
        ));
    }
    h.step();
    h.run();
    // Whatever egui's passes did with the two requests, the loop never crossed.
    let (start, end) = h.state().looped;
    assert!(start <= end, "{:?}", h.state().markers);
    assert_eq!((start, end), (6, 6), "{:?}", h.state().markers);
    let mut loop_now = (3, 6);
    for &(marker, step) in &h.state().markers {
        match marker {
            StepMarker::LoopStart => loop_now.0 = step,
            StepMarker::LoopEnd => loop_now.1 = step,
            StepMarker::Release => {}
        }
        assert!(loop_now.0 <= loop_now.1, "{:?}", h.state().markers);
    }
}

#[test]
fn a_graph_too_short_for_its_labels_still_draws() {
    let mut h = steps_harness_with(Lang::De, world(vec![3; 64]), vec2(476.0, 18.0), |v| {
        DataView::new(v, 0, 15)
    });
    h.run();
    h.get_by_role_and_label(Role::Group, "Sequenz · Lautstärke");
}

#[test]
fn values_further_apart_than_the_window_are_all_targets() {
    // Review of #434: C2 and C5 are 36 rows apart; the window grows to C2 … C5 (37 rows), so
    // the top row of a step is C5, not C4 of a fixed 25-row window C2 … C4.
    let mut values = vec![60; 64];
    values[0] = 36;
    values[1] = 72;
    let mut h = steps_harness_with(Lang::De, world(values), STEPS, |v| {
        DataView::new(v, -12, 127)
            .style(DataStyle::Value)
            .mode((0, 127), DataFormat::Note)
    });
    let step = |h: &Harness<'_, World>, n: usize| {
        h.get_all_by_role(Role::Slider)
            .find(|node| {
                node.accesskit_node()
                    .label()
                    .is_some_and(|l| l.starts_with(&format!("Schritt {n},")))
            })
            .expect("a step node")
            .rect()
    };
    let r = step(&h, 3);
    let rh = r.height() / 37.0;
    stroke(
        &mut h,
        &[egui::pos2(r.center().x, r.top() + rh / 2.0)],
        Modifiers::NONE,
    );
    stroke(
        &mut h,
        &[egui::pos2(r.center().x + r.width(), r.bottom() - rh / 2.0)],
        Modifiers::NONE,
    );
    let written: Vec<_> = h
        .state()
        .edits
        .iter()
        .map(|edit| match edit {
            DataEdit::Write { offset, values, .. } => (*offset, values.clone()),
            DataEdit::Action { .. } => panic!("a write"),
        })
        .collect();
    assert_eq!(written, [(2, vec![72]), (3, vec![36])]);
}

#[test]
fn a_mode_change_drops_a_held_stroke() {
    let mut h = steps_harness_with(Lang::De, world(vec![0; 64]), STEPS, |v| {
        DataView::new(v, -12, 127)
            .style(DataStyle::Value)
            .mode((-12, 24), DataFormat::Number)
    });
    let r = h
        .get_all_by_role(Role::Slider)
        .find(|n| {
            n.accesskit_node()
                .label()
                .is_some_and(|l| l.starts_with("Schritt 2,"))
        })
        .expect("a step node")
        .rect();
    hold(&mut h, egui::pos2(r.center().x, r.top() + 2.0));
    // The host's `mode` slot switches to notes while the button is down.
    h.state_mut().mode = Some(((0, 127), DataFormat::Note));
    h.step();
    h.event(Event::PointerMoved(egui::pos2(
        r.center().x + r.width(),
        r.center().y,
    )));
    h.step();
    press(
        &mut h,
        egui::pos2(r.center().x + r.width(), r.center().y),
        Modifiers::NONE,
        false,
    );
    h.run();
    assert!(h.state().edits.is_empty(), "{:?}", h.state().edits);
    assert_eq!(h.state().values, vec![0; 64]);
}

#[test]
fn a_stroke_released_while_its_editor_is_hidden_is_dropped() {
    let mut h = steps_harness(Lang::De, world(vec![0; 64]));
    let p = steps_plot(&h);
    hold(&mut h, p.at(2, 4.0));
    h.event(Event::PointerMoved(p.at(4, 8.0)));
    h.step();
    // Another array is shown; the button comes up there.
    h.state_mut().hidden = true;
    h.step();
    press(&mut h, p.at(4, 8.0), Modifiers::NONE, false);
    h.run();
    // Back on this array: the old stroke writes nothing.
    h.state_mut().hidden = false;
    h.run();
    assert!(h.state().edits.is_empty(), "{:?}", h.state().edits);
    assert_eq!(h.state().values, vec![0; 64]);
}

#[test]
fn setting_a_hidden_loop_end_on_the_last_step_moves_it() {
    // 16 visible steps, the loop ends at 24: its handle sits on step 16.
    let mut w = world(vec![0; 64]);
    w.looped = (3, 24);
    let mut h = steps_harness(Lang::De, w);
    set_value(&mut h, "Schleifenende", 16.0);
    h.step();
    h.run();
    assert_eq!(h.state().looped, (3, 16), "{:?}", h.state().markers);
}

#[test]
fn a_release_label_keeps_its_grab_offset() {
    let mut h = steps_harness(Lang::De, world(vec![0; 64]));
    // The release's hit area takes its label right of the line; grab it near its far end.
    let hit = h.get_by_role_and_label(Role::Slider, "Freigabe").rect();
    let from = egui::pos2(hit.right() - 3.0, hit.center().y);
    pause(&mut h);
    press(&mut h, from, Modifiers::NONE, true);
    for k in 1..=4 {
        h.event(Event::PointerMoved(from + egui::vec2(2.0 * k as f32, 0.0)));
        h.step();
    }
    press(&mut h, from + egui::vec2(8.0, 0.0), Modifiers::NONE, false);
    h.run();
    // 8 px of a 28 px step: the line stays on step 9 instead of jumping to the pointer.
    assert_eq!(h.state().release, 9, "{:?}", h.state().markers);
}

#[test]
fn a_value_outside_the_display_mode_keeps_a_mark() {
    // 72 pasted into an offset lane that shows −12 … +24: marked on the top row with its number.
    let h = steps_harness_with(Lang::De, world(padded_64(&[72, 0, 4], 0)), STEPS, |v| {
        DataView::new(v, -12, 127)
            .style(DataStyle::Value)
            .mode((-12, 24), DataFormat::Number)
    });
    let painted = |label: &str| {
        h.output().shapes.iter().any(
            |shape| matches!(&shape.shape, egui::Shape::Text(text) if text.galley.text() == label),
        )
    };
    assert!(painted("+72"));
}

#[test]
fn a_value_lane_too_short_for_a_plot_draws_without_panicking() {
    let mut h = steps_harness_with(
        Lang::De,
        world(padded_64(&[36, 72], 60)),
        vec2(476.0, 18.0),
        |v| {
            DataView::new(v, -12, 127)
                .style(DataStyle::Value)
                .mode((0, 127), DataFormat::Note)
        },
    );
    h.run();
    h.get_by_role_and_label(Role::Group, "Sequenz · Lautstärke");
}

#[test]
fn the_note_window_stays_put_while_drawing() {
    // Window C2 … C4 (36 … 60): drawing C4 into step 1 would move it to C3 … C5 if the
    // drawing followed the stroke while the pointer still edits the old window.
    let mut values = vec![60; 64];
    values[0] = 36;
    let mut w = world(values);
    w.answer = false;
    let mut h = steps_harness_with(Lang::De, w, STEPS, |v| {
        DataView::new(v, -12, 127)
            .style(DataStyle::Value)
            .mode((0, 127), DataFormat::Note)
    });
    let rects: Vec<egui::Rect> = (1..=2)
        .map(|n| {
            h.get_all_by_role(Role::Slider)
                .find(|node| {
                    node.accesskit_node()
                        .label()
                        .is_some_and(|l| l.starts_with(&format!("Schritt {n},")))
                })
                .expect("a step node")
                .rect()
        })
        .collect();
    let rh = rects[0].height() / 25.0;
    let top_row = |r: egui::Rect| egui::pos2(r.center().x, r.top() + rh / 2.0);
    // Hold the button on the top row of step 1.
    hold(&mut h, top_row(rects[0]));
    let image = h.render().expect("a picture");
    let at = |p: egui::Pos2| {
        let px = image.get_pixel(p.x as u32, p.y as u32);
        egui::Color32::from_rgb(px[0], px[1], px[2])
    };
    // Step 2 holds C4 on the top row, and so does step 1 now: one window for drawing and for
    // the pointer. (The tooltip's shadow darkens the blocks a little, so: a bright block, not
    // the ground; a drawing that followed the stroke would show C4 eleven rows lower.)
    let bright = |c: egui::Color32| c.r() > 0x80 && c.b() > 0x80;
    assert!(bright(at(top_row(rects[1]))), "{:?}", at(top_row(rects[1])));
    assert!(bright(at(top_row(rects[0]))), "{:?}", at(top_row(rects[0])));
    press(&mut h, top_row(rects[0]), Modifiers::NONE, false);
    h.run();
    assert!(
        matches!(&h.state().edits[..], [DataEdit::Write { offset: 0, values, .. }] if values == &[60]),
        "{:?}",
        h.state().edits
    );
}
