//! An illustrative piano action: the electric Tine and Reed, and the side
//! section of the Upright. Selection and impulse time belong to the view.
//! Only physical settings travel to the instrument.
mod combo;
mod upright;

use super::{
    cells,
    layout::GraphConfig,
    metrics as m,
    model::{Card, Param},
};
use crate::actions::{Action, PluginAction};
use egui::{
    Align2, Color32, Id, Key, Pos2, Rect, Role, Sense, Shape, Stroke, Ui, WidgetInfo, pos2, vec2,
};
use komponist_tokens::{TrackPalette, color, egui_support::color32, radius, typography};
use komponist_ui::{fonts, px};

type Lookup<'a> = dyn Fn(&str) -> Option<&'a Param> + 'a;

fn text(ui: &Ui, pos: Pos2, align: Align2, label: &str, ink: Color32) {
    ui.painter()
        .text(pos, align, label, fonts::font_id(&typography::SMALL), ink);
}

enum Button {
    Model(bool),
    Strike,
    Part(bool, Color32),
}
fn button(ui: &Ui, rect: Rect, id: Id, label: &str, style: Button) -> bool {
    let bright = color32(color::TEXT_1);
    let (selected, ink) = match style {
        Button::Model(on) => (on, bright),
        Button::Strike => (false, bright),
        Button::Part(on, c) => (on, c),
    };
    let strike = matches!(style, Button::Strike);
    let part = matches!(style, Button::Part(..));
    let r = ui.interact(rect, id, Sense::click());
    r.widget_info(|| WidgetInfo::selected(Role::Button, true, selected, label));
    let hot = r.hovered() || r.has_focus();
    px::fill(
        ui.painter(),
        rect,
        radius::S,
        color32(if selected && part {
            color::SURFACE_0
        } else if strike {
            color::SURFACE_3
        } else if hot || selected {
            color::SURFACE_4
        } else {
            color::SURFACE_2
        }),
    );
    if part || hot {
        px::outline(
            ui.painter(),
            rect,
            radius::S,
            0.,
            if selected || hot {
                ink
            } else {
                color32(color::SURFACE_4)
            },
        );
    }
    let mut center = rect.center();
    if strike {
        let r = m::ACTION_THUMB;
        let x = rect.left() + 3. * r;
        let y = center.y;
        ui.painter().add(Shape::closed_line(
            vec![pos2(x - r, y - r), pos2(x + r, y), pos2(x - r, y + r)],
            Stroke::new(px::line_width(ui.ctx().pixels_per_point()), bright),
        ));
        center.x += 1.5 * r;
    }
    text(
        ui,
        center,
        Align2::CENTER_CENTER,
        label,
        if selected || hot || strike {
            ink
        } else {
            color32(color::TEXT_2)
        },
    );
    r.clicked()
}

fn part_tabs(ui: &mut Ui, id: Id, rect: Rect, parts: [&str; 4], selected: usize, ink: Color32) {
    let gap = m::ACTION_GAP;
    let well = Rect::from_min_size(
        rect.min + vec2(2. * gap, 2. * gap),
        vec2(rect.width() - 4. * gap, m::ACTION_TABS),
    );
    px::fill(ui.painter(), well, radius::M, color32(color::SURFACE_0));
    let size = (well.size() - vec2(3. * gap, 3. * gap)) * 0.5;
    let tab_id = |i: usize| id.with(("tab", i));
    for (i, label) in parts.into_iter().enumerate() {
        let pos = well.min
            + vec2(gap, gap)
            + vec2(
                (i % 2) as f32 * (size.x + gap),
                (i / 2) as f32 * (size.y + gap),
            );
        let tab = Rect::from_min_size(pos, size);
        let r = ui.interact(tab, tab_id(i), Sense::click());
        let on = selected == i;
        r.widget_info(|| WidgetInfo::selected(Role::Tab, true, on, label));
        let mut next = r.clicked().then_some(i);
        if r.has_focus() {
            ui.memory_mut(|mem| {
                mem.set_focus_lock_filter(
                    r.id,
                    egui::EventFilter {
                        horizontal_arrows: true,
                        vertical_arrows: true,
                        ..Default::default()
                    },
                )
            });
            next = ui
                .input_mut(|input| {
                    [
                        (Key::ArrowLeft, 1),
                        (Key::ArrowRight, 1),
                        (Key::ArrowUp, 2),
                        (Key::ArrowDown, 2),
                    ]
                    .into_iter()
                    .find_map(|(key, bit)| {
                        input
                            .consume_key(egui::Modifiers::NONE, key)
                            .then_some(i ^ bit)
                    })
                })
                .or(next);
        }
        if let Some(target) = next {
            ui.ctx().data_mut(|d| d.insert_temp(id, target));
            ui.memory_mut(|mem| mem.request_focus(tab_id(target)));
            ui.ctx().request_repaint();
        }
        if on || r.hovered() {
            let fill = color32(color::SURFACE_4);
            px::fill(
                ui.painter(),
                tab,
                radius::S,
                if on {
                    fill.lerp_to_gamma(ink, 0.09)
                } else {
                    fill
                },
            );
        }
        if r.has_focus() || on {
            px::outline(
                ui.painter(),
                tab,
                radius::S,
                0.,
                if r.has_focus() {
                    color32(color::TEXT_1)
                } else {
                    ink.gamma_multiply(0.65)
                },
            );
        }
        text(
            ui,
            tab.center(),
            Align2::CENTER_CENTER,
            label,
            if on { ink } else { color32(color::TEXT_2) },
        );
    }
}

// A chord may advance the serial by several notes between two display frames.
fn attack(
    ui: &Ui,
    id: Id,
    now: f64,
    frame: komponist_plugin_api::signal_taps::PianoActivity,
    available: bool,
) -> (f32, bool) {
    let (serial, start) = ui
        .ctx()
        .data(|d| d.get_temp::<(u16, f64)>(id.with("attack")))
        .unwrap_or((0, -10.));
    let start =
        if serial != frame.attacks && frame.velocity > 0. && (frame.open || frame.energy > 0.) {
            now
        } else {
            start
        };
    ui.ctx()
        .data_mut(|d| d.insert_temp(id.with("attack"), (frame.attacks, start)));
    let age = if available { (now - start) as f32 } else { 10. };
    let sounding = frame.energy > 0. || age < 0.3;
    if sounding {
        ui.ctx().request_repaint();
    }
    (age, sounding)
}

/// Keep the curves off the pixel grid so all seven turns have the same pitch.
/// The two ends are related by a half turn around the wire centre.
fn tine_coil(painter: &egui::Painter, core: Rect, surface: Color32, outline: Stroke) {
    use m::tine_coil::*;
    let scale = core.height() / CORE_HEIGHT;
    let pitch = SPAN / (TURNS - 1) as f32;
    let straight = HALF_HEIGHT - BEND;
    let run = LEAN * BEND / (2. * straight);
    let wire = Stroke::new(outline.width * WIRE_WIDTH, outline.color);
    let rear = Stroke::new(outline.width, outline.color.gamma_multiply(0.43));
    let mut fronts = Vec::with_capacity(TURNS);
    for j in 0..TURNS {
        let centre = core.center() + vec2((pitch * j as f32 - SPAN * 0.5) * scale, 0.);
        let mut front = Vec::with_capacity(10);
        for side in [-1., 1.] {
            let at = |dx, dy| centre + vec2(LEAN * 0.5 + dx, dy) * (side * scale);
            let bend = at(1.45, -HALF_HEIGHT);
            let control = at(run, -HALF_HEIGHT);
            let end = at(0., -straight);
            // The return disappears behind the core before joining the next turn.
            let back = at(2.95, -HALF_HEIGHT);
            let curve = |a: Pos2, b: Pos2, c: Pos2, t| a.lerp(b, t).lerp(b.lerp(c, t), t);
            let mut hidden = Vec::with_capacity(6);
            for step in 0..=4 {
                let t = step as f32 / 4.;
                front.push(curve(
                    bend,
                    control,
                    end,
                    if side < 0. { t } else { 1. - t },
                ));
                hidden.push(curve(bend, back, at(2.65, -straight), t));
            }
            hidden.push(at(2.35, -CORE_HEIGHT * 0.5 + 1.));
            painter.add(Shape::line(hidden, rear));
        }
        fronts.push(Shape::line(front, wire));
    }
    painter.add(
        egui::epaint::RectShape::new(
            core,
            CORE_RADIUS * scale,
            surface,
            outline,
            egui::StrokeKind::Middle,
        )
        .with_round_to_pixels(false),
    );
    painter.extend(fronts);
}

// Same velocity mapping and relative decay time as Forte's voice model.
// The plot is normalized, independent of the pitch and currently sounding notes.
fn response_level(velocity: f32, dynamics: f32, curve: f32) -> f32 {
    let shaped = velocity.powf((2. * curve - 1.).exp2());
    (0.65 + (shaped - 0.65) * 2. * dynamics).clamp(0.01, 1.)
}

fn decay_time(decay: f32) -> f32 {
    (3. * (decay - 0.5)).exp2()
}

fn editing_curve(ui: &Ui, id: Id, keys: &[&'static str]) -> Option<&'static str> {
    keys.iter().copied().find(|key| {
        let Some(r) = ui.ctx().read_response(id.with(("slider", *key))) else {
            return false;
        };
        r.dragged()
            || (r.is_pointer_button_down_on() && ui.input(|i| i.pointer.primary_down()))
            || (r.has_focus()
                && ui.input(|i| i.key_down(Key::ArrowLeft) || i.key_down(Key::ArrowRight)))
    })
}

pub(super) fn motion_enabled(ui: &Ui, card: &Card) -> bool {
    let motion = Id::unique(("piano-action", card.device)).with("motion");
    ui.ctx()
        .data(|d| d.get_temp::<bool>(motion))
        .unwrap_or(true)
}

pub(super) fn show(
    ui: &mut Ui,
    out: &mut Vec<Action>,
    card: &Card,
    palette: &TrackPalette,
    rect: Rect,
    kind: &GraphConfig,
    get: &Lookup<'_>,
) {
    let t = komponist_ui::lang(ui.ctx());
    let id = Id::unique(("piano-action", card.device));
    let part = ui.ctx().data(|d| d.get_temp::<usize>(id)).unwrap_or(0);
    let ink = color32(palette.base);
    let value = |s: &str| get(s).map_or(0., |p| p.value as f32);
    let model_index = value("model").round();
    let reed = model_index == 1.;
    let acoustic = model_index >= 2.;
    let parts = if acoustic {
        [
            t.forte_hammer(),
            t.forte_strings(),
            t.forte_mute(),
            t.forte_soundboard(),
        ]
    } else {
        [
            t.forte_hammer(),
            if reed { t.forte_reed() } else { t.forte_bar() },
            t.forte_mute(),
            t.forte_pickup(),
        ]
    };
    if matches!(
        kind,
        GraphConfig::PianoControls | GraphConfig::TremoloControls
    ) {
        let mechanical = matches!(kind, GraphConfig::PianoControls);
        let controls: &[&str] = if mechanical && acoustic {
            match part {
                0 => &["hardness", "felt", "dynamics", "curve"],
                1 => &["decay", "spread", "stiffness", "coupling"],
                2 => &["damper", "release", "noise", "resonance"],
                _ => &["body", "warmth", "width", "tail"],
            }
        } else if mechanical {
            match part {
                0 => &["hardness", "wood", "dynamics", "curve"],
                1 => &["decay", "brightness", "resonance"],
                2 => &["damper", "noise", "release"],
                _ => &["distance", "position"],
            }
        } else {
            &["tone", "drive", "volume", "rate", "depth", "stereo"]
        };
        let x = |fraction: f32| rect.left() + fraction * rect.width();
        let top = if mechanical {
            px::hline(
                ui.painter(),
                rect.x_range(),
                rect.top(),
                color32(color::LINE_2),
            );
            part_tabs(ui, id, rect, parts, part, ink);
            rect.top() + m::ACTION_TABS + 3. * m::ACTION_GAP
        } else {
            for (y, label) in [
                (rect.top(), t.forte_amp()),
                (rect.center().y, t.forte_tremolo()),
            ] {
                if y > rect.top() {
                    px::hline(ui.painter(), rect.x_range(), y, color32(color::LINE_2));
                }
                ui.painter().text(
                    pos2(x(0.035), y + m::COMBO_HEADER * 0.5),
                    Align2::LEFT_CENTER,
                    label,
                    fonts::font_id(&typography::UI),
                    color32(color::TEXT_1),
                );
            }
            rect.top() + m::COMBO_HEADER
        };
        for (i, &key) in controls.iter().enumerate() {
            let Some(p) = get(key) else { continue };
            let label = match key {
                "hardness" => t.forte_hardness(),
                "wood" => t.forte_wood(),
                "dynamics" => t.forte_dynamics(),
                "curve" => t.forte_curve(),
                "decay" => t.forte_decay(),
                "brightness" => t.forte_brightness(),
                "resonance" => t.forte_resonance(),
                "damper" => t.forte_damper(),
                "noise" => t.forte_noise(),
                "release" => t.forte_release(),
                "distance" => t.forte_distance(),
                "position" => t.forte_position(),
                "tone" => t.forte_tone(),
                "drive" => t.forte_drive(),
                "volume" => t.forte_volume(),
                "rate" => t.forte_rate(),
                "depth" => t.forte_depth(),
                "stereo" => t.forte_stereo(),
                "felt" => t.forte_felt(),
                "spread" => t.forte_spread(),
                "stiffness" => t.forte_stiffness(),
                "coupling" => t.forte_coupling(),
                "body" => t.forte_body(),
                "warmth" => t.forte_warmth(),
                "width" => t.forte_width(),
                "tail" => t.forte_tail(),
                _ => p.name(),
            };
            let cy = if mechanical {
                top + (i as f32 + 0.5) * (rect.bottom() - top) / controls.len().max(3) as f32
            } else {
                let half = rect.height() * 0.5;
                top + (i / 3) as f32 * half + ((i % 3) as f32 + 0.5) * (half - m::COMBO_HEADER) / 3.
            };
            let rail = x(0.38)..=x(0.76);
            let area = Rect::from_center_size(
                pos2(rect.center().x, cy),
                vec2(rect.width(), m::ACTION_LABEL),
            );
            let r = ui.interact(area, id.with(("slider", key)), Sense::click_and_drag());
            r.widget_info(|| WidgetInfo::slider(true, p.value, label));
            let n = p.info.to_normalized(p.value) as f32;
            let change = if (r.clicked() || r.dragged()) && !r.double_clicked() {
                r.interact_pointer_pos()
                    .filter(|pos| r.dragged() || rail.contains(&pos.x))
                    .map(|pos| egui::remap_clamp(pos.x, rail.clone(), 0.0..=1.))
            } else if r.has_focus() {
                ui.input(|input| {
                    if input.key_pressed(Key::ArrowRight) {
                        Some(n + 0.01)
                    } else if input.key_pressed(Key::ArrowLeft) {
                        Some(n - 0.01)
                    } else {
                        None
                    }
                })
            } else {
                None
            };
            cells::touch(
                ui,
                out,
                card,
                p,
                &r,
                Some(p.text_at(p.value)),
                true,
                change.map(|n| card.value_at_normalized(p, n.clamp(0., 1.).into())),
            );
            let thumb = egui::lerp(rail.clone(), n);
            let draw = |end, c| {
                ui.painter().line_segment(
                    [pos2(*rail.start(), cy), pos2(end, cy)],
                    Stroke::new(m::ACTION_RAIL, c),
                )
            };
            draw(*rail.end(), color32(color::LINE_2));
            draw(thumb, ink);
            ui.painter()
                .circle_filled(pos2(thumb, cy), m::ACTION_THUMB, color32(color::TEXT_1));
            text(
                ui,
                pos2(x(0.035), cy),
                Align2::LEFT_CENTER,
                label,
                if r.has_focus() || r.hovered() {
                    ink
                } else {
                    color32(color::TEXT_2)
                },
            );
            text(
                ui,
                pos2(x(0.98), cy),
                Align2::RIGHT_CENTER,
                &p.text_at(p.value),
                color32(color::TEXT_1),
            );
        }
        return;
    }
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    px::fill(&painter, rect, radius::M, color32(color::WELL));
    let amp = matches!(kind, GraphConfig::Tremolo);
    let [w, h] = m::ACTION_SIZE;
    let at = |x: f32, y: f32| {
        pos2(
            rect.left() + rect.width() * x / w,
            rect.top() + rect.height() * y / h,
        )
    };
    let area = |x, y, width, height| Rect::from_min_max(at(x, y), at(x + width, y + height));
    let line = |a, b, c| {
        painter.line_segment(
            [a, b],
            Stroke::new(px::line_width(ui.ctx().pixels_per_point()), c),
        )
    };
    let grid = color32(color::LINE_1).gamma_multiply(0.45);
    let fg = color32(color::TEXT_2);
    let bright = color32(color::TEXT_1);
    for i in 1..20 {
        let x = i as f32 * m::ACTION_GRID;
        line(at(x, 0.), at(x, h), grid);
    }
    for i in 1..=(h / m::ACTION_GRID) as usize {
        let y = i as f32 * m::ACTION_GRID;
        line(at(0., y), at(w, y), grid);
    }
    // The theme disables generic transitions. This meter has its own audio clock.
    let now = ui.input(|i| i.time);
    let motion = id.with("motion");
    let mut enabled = motion_enabled(ui, card);
    let graph = ui.interact(rect, id.with("display"), Sense::click());
    let name = if amp {
        t.forte_combo()
    } else {
        t.forte_mechanism()
    };
    graph.widget_info(|| WidgetInfo::labeled(Role::Group, true, name));
    graph.context_menu(|ui| {
        if ui.checkbox(&mut enabled, t.forte_animation()).changed() {
            ui.ctx().data_mut(|d| d.insert_temp(motion, enabled));
            ui.close();
        }
    });
    let activity = card.piano_activity.filter(|_| enabled);
    let frame = activity.unwrap_or_default();
    let (age, sounding) = attack(ui, id, now, frame, activity.is_some());
    let impulse = id.with("strike");
    if button(
        ui,
        area(378., 8., 90., m::ACTION_LABEL),
        impulse,
        t.forte_strike(),
        Button::Strike,
    ) {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(16));
        out.push(Action::Plugin(PluginAction::AuditionNote {
            device: card.device,
            key: 60,
        }));
    }
    if amp {
        combo::paint(
            ui,
            rect,
            ink,
            &value,
            frame,
            sounding,
            editing_curve(ui, id, &["drive", "tone"]),
        );
        return;
    }
    if let Some(model) = get("model") {
        for (i, label) in [
            t.forte_tine_model(),
            t.forte_reed_model(),
            t.forte_upright_model(),
        ]
        .into_iter()
        .enumerate()
        {
            let selected = model_index == i as f32;
            if button(
                ui,
                area(8. + 57. * i as f32, 8., 56., m::ACTION_LABEL),
                id.with(i),
                label,
                Button::Model(selected),
            ) && !selected
            {
                cells::set(out, card, model, i as f64);
            }
        }
    }

    // Read the live slider gesture, not a value change from automation or a
    // preset. The model switch and the part labels remain visible throughout.
    let curves: &[&str] = match part {
        0 => &["dynamics", "curve"],
        1 => &["decay"],
        _ => &[],
    };
    if let Some(key) = editing_curve(ui, id, curves) {
        let [x, y, w, h] = m::ACTION_RESPONSE;
        let plot = area(x, y, w, h);
        px::fill(&painter, plot, radius::S, color32(color::SURFACE_2));
        let inner = plot.shrink(m::ACTION_THUMB);
        let dynamics = value("dynamics");
        let curve = value("curve");
        let decay = decay_time(value("decay"));
        let points = (0..=80)
            .map(|i| {
                let u = i as f32 / 80.;
                let level = if key == "decay" {
                    (-3.2 * u / decay).exp()
                } else {
                    response_level(u, dynamics, curve)
                };
                pos2(
                    inner.left() + u * inner.width(),
                    inner.bottom() - level * inner.height(),
                )
            })
            .collect();
        line(
            inner.left_bottom(),
            inner.right_bottom(),
            color32(color::LINE_2),
        );
        painter.add(Shape::line(
            points,
            Stroke::new(px::width(1.5, painter.pixels_per_point()), ink),
        ));
    }
    if acoustic {
        upright::paint(
            ui,
            &painter,
            upright::Inputs {
                id,
                rect,
                ink,
                part,
                parts,
                frame,
                age,
                live: activity.is_some(),
                value: &value,
            },
        );
        return;
    }

    let scale = rect.width() / w;
    let active = |i: usize| if part == i { ink } else { fg };
    let fill = |i: usize| {
        let base = color32(color::SURFACE_3);
        if part == i {
            base.lerp_to_gamma(ink, 0.12)
        } else {
            base
        }
    };
    // Snap the centre of each shared stroke once. Outside borders would add
    // two extra pixels wherever adjacent components meet.
    let ppp = painter.pixels_per_point();
    let width = px::line_width(ppp);
    let snap = |v: f32| px::snap(v - width * 0.5, ppp) + width * 0.5;
    let at = |x, y| {
        let p = at(x, y);
        pos2(snap(p.x), snap(p.y))
    };
    let area = |x, y, w, h| Rect::from_min_max(at(x, y), at(x + w, y + h));
    let steel = color32(color::TEXT_3);
    let stroke = |i| Stroke::new(width, if i == 4 { steel } else { active(i) });
    let body = |r: Rect, i: usize, round: f32| {
        painter.add(
            egui::epaint::RectShape::new(r, round, fill(i), stroke(i), egui::StrokeKind::Middle)
                .with_round_to_pixels(false),
        );
    };
    // A part mounted on another part borrows the last edge from its neighbour.
    let attached = |points: Vec<Pos2>, surface, outline: Stroke| {
        painter.add(Shape::convex_polygon(points.clone(), surface, Stroke::NONE));
        painter.add(Shape::line(points, outline));
    };
    let polygon = |points: Vec<Pos2>, i: usize| {
        painter.add(Shape::convex_polygon(points, fill(i), stroke(i)));
    };
    let contact = (age - 0.056).max(0.);
    let lift = if age < 0.056 {
        (age / 0.056).powf(1.7)
    } else {
        (-23. * contact).exp()
    };
    let hard = value("hardness");
    let rest = 128. - 8. * hard;
    let strike = if reed { 102. } else { 101. };
    let head = egui::lerp(rest..=strike, lift);
    let heel = head + 31.;
    let open = ui.ctx().animate_bool_with_time(
        id.with("damper"),
        frame.open,
        if activity.is_some() {
            if frame.open { 0.045 } else { 0.078 }
        } else {
            0.
        },
    );
    let damping = value("damper");
    // At rest the felt touches the underside of the tine (2.5 wide) or reed (5 wide).
    let face = 99. + 0.5 * if reed { 5. } else { 2.5 };
    let damper = face + open * (14. + 6. * damping);
    // Keep the release cue on the stem, clear of the lower Reed plate.
    let stem_end = damper + 17. + 10. * value("release");
    let gap = value("distance");
    let location = value("position");
    let (x, y) = if reed {
        (365. + 28. * location, 99.)
    } else {
        (356. + 44. * gap, 87. + 24. * location)
    };
    let space = 14. + 18. * gap;
    let lower_plate = y + space + 4.;
    let magnet = area(x, y - 17., 54., 34.);
    for (i, pin) in [
        vec![at(133., 171.), at(133., heel)],
        vec![at(262., 45.), at(262., if reed { 84. } else { 55. })],
        vec![at(224., 171.), at(224., stem_end)],
        vec![
            at(407., 157.),
            at(407., if reed { 147. } else { 139. }),
            if reed {
                at(x + 32., lower_plate)
            } else {
                at(x + 18., y + m::tine_coil::HALF_HEIGHT)
            },
        ],
    ]
    .into_iter()
    .enumerate()
    {
        painter.extend(Shape::dashed_line(
            &pin,
            Stroke::new(
                scale,
                if i == part {
                    ink
                } else {
                    color32(color::TEXT_4)
                },
            ),
            2. * scale,
            2. * scale,
        ));
    }
    // Mount, slotted fixing screw and the two feet.
    attached(
        vec![at(36., 117.), at(36., 76.), at(72., 76.), at(72., 117.)],
        fill(4),
        stroke(4),
    );
    body(area(22., 117., 67., 10.), 4, 0.);
    body(area(41., 83., 26., 26.), 4, 0.);
    for xx in [28., 82.] {
        line(at(xx, 127.), at(xx, 132.), steel);
    }
    painter.circle(
        at(54., 97.),
        9. * scale,
        color32(color::SURFACE_0),
        Stroke::new(scale, steel),
    );
    line(at(49., 101.), at(59., 93.), steel);
    if !reed {
        // Fill the two convex pieces, then draw one uninterrupted contour.
        let mut bar = vec![at(48., 76.), at(48., 63.)];
        for i in 1..=8 {
            let t = i as f32 / 8.;
            bar.push(
                at(48., 55.)
                    + vec2(
                        8. * scale * t * t,
                        8. * rect.height() / h * (1. - t).powi(2),
                    ),
            );
        }
        let mut mount = bar.clone();
        mount.extend([at(66., 55.), at(66., 76.)]);
        painter.add(Shape::convex_polygon(mount, fill(1), Stroke::NONE));
        let arm = [at(289., 55.), at(307., 59.), at(307., 67.), at(66., 67.)];
        let mut taper = vec![at(64., 55.)];
        taper.extend(arm);
        taper.push(at(64., 67.));
        painter.add(Shape::convex_polygon(taper, fill(1), Stroke::NONE));
        bar.extend(arm);
        bar.push(at(66., 76.));
        painter.add(Shape::line(bar, stroke(1)));
        line(at(63., 59.), at(283., 59.), steel);
        attached(
            vec![at(72., 91.), at(99., 91.), at(99., 107.), at(72., 107.)],
            fill(1),
            stroke(1),
        );
    }
    let energy = if sounding {
        let speed = response_level(frame.velocity, value("dynamics"), value("curve"));
        let transient = if frame.open {
            speed * (-3. * contact / decay_time(value("decay"))).exp()
        } else {
            0.
        };
        frame.energy.max(transient)
    } else {
        0.
    };
    let flex =
        energy * (contact * if reed { 49. } else { 37. }).sin() * if reed { 7. } else { 15. };
    let extent = if reed {
        6. + 3.5 * value("resonance")
    } else {
        11. + 9. * value("resonance")
    };
    let curve = |start: f32, dy: f32, width: f32, c| {
        let points = (0..=48)
            .map(|i| {
                let u = i as f32 / 48.;
                let base = at(start, 99.);
                base + (at(240., 99.) - base) * (2. * u * (1. - u))
                    + (at(345., 99.) - base + vec2(0., dy * rect.height() / h)) * (u * u)
            })
            .collect();
        painter.add(Shape::line(points, Stroke::new(scale * width, c)));
    };
    for side in [-1., -0.6, 0.6, 1.] {
        curve(
            if reed { 72. } else { 99. },
            extent * side,
            1.,
            ink.gamma_multiply(
                (0.07 + 0.22 * value("decay") + 0.32 * energy)
                    * if side.abs() == 1. {
                        0.4 + 0.6 * value("resonance")
                    } else {
                        1.
                    },
            ),
        );
    }
    let glint = |left, right, top| {
        painter.line_segment(
            [at(left, top), at(right, top)],
            Stroke::new(1.6 * scale, bright.gamma_multiply(value("brightness"))),
        );
    };
    if reed {
        curve(72., flex, 5., ink);
        body(area(318., 92. + flex, 27., 14.), 1, radius::S);
        glint(321., 342., 94. + flex);
    } else {
        curve(99., flex, 2.5, ink);
        let top = 94. + flex * 0.58;
        body(area(289., top, 17., 10.), 1, radius::S);
        for xx in [293., 297., 301.] {
            line(at(xx, top), at(xx, top + 10.), active(1));
        }
        glint(292., 303., top + 2.);
    }
    polygon(
        vec![
            at(44., 155.),
            at(133., head + 15.),
            at(133., head + 22.),
            at(44., 163.),
        ],
        0,
    );
    painter.circle(
        at(44., 159.),
        m::ACTION_HANDLE * scale,
        fill(0),
        Stroke::new(scale, active(0)),
    );
    // Soft felt has a deep rounded crown. Hard tips are flatter and denser.
    let seam = head + 13. - 9. * hard;
    polygon(
        vec![
            at(123., seam),
            at(143., seam),
            at(143., heel - 3.),
            at(140., heel),
            at(126., heel),
            at(123., heel - 3.),
        ],
        0,
    );
    let mut crown = Vec::with_capacity(18);
    for side in [-1., 1.] {
        for step in 0..=8 {
            let u = if side < 0. {
                step as f32 / 8.
            } else {
                1. - step as f32 / 8.
            };
            let edge = at(133. + side * 10., seam);
            let tip = at(133. + side * 4. * hard, head);
            let control = pos2(edge.x, tip.y);
            crown.push(edge + (control - edge) * (2. * u * (1. - u)) + (tip - edge) * (u * u));
        }
    }
    crown.dedup();
    painter.add(Shape::convex_polygon(
        crown,
        fill(0).lerp_to_gamma(active(0), 0.28 + 0.65 * hard),
        stroke(0),
    ));
    let base = heel - 3.;
    let wood_height = (base - seam - 1.) * value("wood");
    if wood_height > 0. {
        let wood = color32(color::SURFACE_3).lerp_to_gamma(color32(color::METER_LOUD), 0.66);
        let grain = wood.lerp_to_gamma(color32(color::WELL), 0.56);
        let panel = area(124., base - wood_height, 18., wood_height);
        px::fill(&painter, panel, 0., wood);
        if wood_height > 2. {
            for x in [126., 130., 134., 138.] {
                let points = (0..=8)
                    .map(|j| {
                        let u = j as f32 / 8.;
                        at(x, base - 1.)
                            + vec2(
                                1.6 * scale * (u * std::f32::consts::PI).sin(),
                                -u * (wood_height - 2.) * scale,
                            )
                    })
                    .collect();
                painter.add(Shape::line(points, Stroke::new(width, grain)));
            }
        }
    }
    if head > 114. {
        let bend = (value("curve") - 0.5) * 12.;
        let points = (0..=12)
            .map(|i| {
                let u = i as f32 / 12.;
                at(133., 105.) + vec2(2. * bend * u * (1. - u) * scale, (head - 109.) * u * scale)
            })
            .collect();
        painter.add(Shape::line(
            points,
            Stroke::new(scale * (0.8 + 1.5 * value("dynamics")), ink),
        ));
        for xx in [129., 137.] {
            line(at(xx, 110.), at(133., 105.), ink);
        }
    }
    attached(
        vec![
            at(219., damper + 11.),
            at(219., stem_end),
            at(229., stem_end),
            at(229., damper + 11.),
        ],
        fill(2),
        stroke(2),
    );
    let half = 14. + 12. * damping;
    let felt = 2. + 5. * damping;
    let left = 224. - half;
    let right = 224. + half;
    polygon(
        vec![
            at(left - 6., damper + 11.),
            at(left, damper + felt),
            at(right, damper + felt),
            at(right + 6., damper + 11.),
        ],
        2,
    );
    painter.add(
        egui::epaint::RectShape::new(
            area(left, damper, half * 2., felt),
            0.,
            fill(2).lerp_to_gamma(active(2), 0.72),
            stroke(2),
            egui::StrokeKind::Middle,
        )
        .with_round_to_pixels(false),
    );
    let marks = (10. * value("noise")).round() as usize;
    for i in 0..marks {
        let x = left + half * 2. * (i as f32 + 0.5) / marks as f32;
        line(
            at(x + 0.5, damper + 0.5),
            at(x - 0.5, damper + felt - 0.5),
            fill(2),
        );
    }
    if reed {
        for side in [-1., 1.] {
            let cy = y + side * (space + 4.);
            painter.add(Shape::line(
                vec![at(x + 18., cy), at(x + 32., cy), at(x + 32., y)],
                stroke(3),
            ));
        }
        line(at(x + 32., y), at(x + 64., y), active(3));
    }
    // Register the pickup drag targets above the component hit regions.
    for (i, (cx, top, width, hit)) in [
        (133., 171., 62., area(36., 120., 120., 46.)),
        (
            262.,
            25.,
            70.,
            if reed {
                area(72., 90., 274., 18.)
            } else {
                area(48., 54., 298., 54.)
            },
        ),
        (224., 171., 64., area(left - 6., 104., 2. * half + 12., 54.)),
        (
            407.,
            157.,
            90.,
            if reed {
                area(346., y - space - 8., x + 44. - 346., 2. * space + 16.)
            } else {
                magnet
            },
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let drawing = ui.interact(hit, id.with(("part", i)), Sense::click());
        drawing.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, part == i, parts[i]));
        let label = area(cx - width * 0.5, top, width, m::ACTION_LABEL);
        let selected = button(
            ui,
            label,
            id.with(("label", i)),
            parts[i],
            Button::Part(part == i, ink),
        );
        if drawing.clicked() || selected {
            ui.ctx().data_mut(|d| d.insert_temp(id, i));
        }
    }
    // Each plate is its own drag target. Both share the longitudinal position
    // and mirror their distance from the reed.
    let handles = if reed {
        [
            (y - space - 4., -1., t.forte_upper_handle()),
            (lower_plate, 1., t.forte_lower_handle()),
        ]
    } else {
        [(y, 1., t.forte_handle()); 2]
    };
    for (index, (cy, side, label)) in handles
        .into_iter()
        .take(if reed { 2 } else { 1 })
        .enumerate()
    {
        let hit = if reed {
            area(x - 86., cy - 4., 104., 8.)
        } else {
            magnet
        };
        let pick = ui
            .interact(
                hit,
                id.with(("handle", reed, index)),
                Sense::click_and_drag(),
            )
            .on_hover_cursor(egui::CursorIcon::Move);
        pick.widget_info(|| WidgetInfo::selected(Role::Button, true, part == 3, label));
        let hot = pick.hovered() || pick.dragged();
        let surface = if hot {
            fill(3).lerp_to_gamma(ink, 0.42)
        } else {
            fill(3)
        };
        let outline = if hot {
            Stroke::new(width, ink)
        } else {
            stroke(3)
        };
        if reed {
            painter.add(
                egui::epaint::RectShape::new(hit, 0., surface, outline, egui::StrokeKind::Middle)
                    .with_round_to_pixels(false),
            );
        } else {
            // The magnetic pole tapers towards the free end of the tine.
            for points in [
                vec![at(x + 13., y + 6.), at(x, y), at(x + 13., y - 6.)],
                vec![
                    at(x + 46., y - 3.),
                    at(x + 54., y - 3.),
                    at(x + 54., y + 3.),
                    at(x + 46., y + 3.),
                ],
            ] {
                attached(points, surface, outline);
            }
            line(at(x + 54., y), at(x + 82., y), active(3));
            let core = Rect::from_center_size(
                at(x + 29.5, y),
                vec2(33., m::tine_coil::CORE_HEIGHT) * scale,
            );
            tine_coil(&painter, core, surface, outline);
        }
        if pick.clicked() || pick.dragged() {
            ui.ctx().data_mut(|d| d.insert_temp(id, 3usize));
        }
        if !(pick.dragged() || pick.drag_started() || pick.drag_stopped()) {
            continue;
        }
        // Measure from the press, so grabbing a plate anywhere along its
        // length does not snap its end to the pointer.
        let origin = pick.id.with("origin");
        if pick.drag_started() {
            ui.ctx()
                .data_mut(|d| d.insert_temp(origin, (gap, location)));
        }
        let (start_gap, start_position) = ui
            .ctx()
            .data(|d| d.get_temp::<(f32, f32)>(origin))
            .unwrap_or((gap, location));
        let delta = pick.total_drag_delta().unwrap_or_default();
        let dx = delta.x * w / rect.width();
        let dy = delta.y * h / rect.height();
        let (dist, position) = if reed {
            (start_gap + side * dy / 18., start_position + dx / 28.)
        } else {
            (start_gap + dx / 44., start_position + dy / 24.)
        };
        if let (Some(distance), Some(position_param)) = (get("distance"), get("position")) {
            crate::views::gesture::gesture_actions(
                &pick,
                pick.dragged(),
                || cells::begin_param(card, distance.wire),
                out,
                |out| {
                    cells::set(out, card, distance, f64::from(dist.clamp(0., 1.)));
                    cells::set(out, card, position_param, f64::from(position.clamp(0., 1.)));
                },
            );
            out.push(cells::touch_action(card, distance, pick.dragged()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn response_matches_the_neutral_patch_and_velocity_limits() {
        for v in [0.2, 0.5, 0.85] {
            assert!((response_level(v, 0.5, 0.5) - v).abs() < 1e-6);
            assert_eq!(response_level(v, 0., 0.9), 0.65);
            assert!(response_level(v, 0.5, 0.) > response_level(v, 0.5, 1.));
        }
        assert_eq!(response_level(0., 1., 0.5), 0.01);
        assert_eq!(response_level(1., 1., 0.5), 1.);
        assert_eq!(decay_time(0.5), 1.);
        assert!((decay_time(1.) / decay_time(0.) - 8.).abs() < 1e-5);
    }
}
