//! An illustrative electric piano action. Selection and impulse time belong to
//! the view. Only physical settings travel to the instrument.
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

fn button(ui: &Ui, rect: Rect, id: Id, label: &str, selected: bool, ink: Color32) -> bool {
    let r = ui.interact(rect, id, Sense::click());
    r.widget_info(|| WidgetInfo::selected(Role::Button, true, selected, label));
    let hot = r.hovered() || r.has_focus();
    px::fill(
        ui.painter(),
        rect,
        radius::M,
        color32(if hot || selected {
            color::SURFACE_3
        } else {
            color::SURFACE_2
        }),
    );
    if selected || hot {
        px::outline(ui.painter(), rect, radius::M, 0., ink);
    }
    text(
        ui,
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        if selected || hot {
            ink
        } else {
            color32(color::TEXT_2)
        },
    );
    r.clicked()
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
    let reed = value("model") >= 0.5;
    let parts = [
        t.forte_hammer(),
        if reed { t.forte_reed() } else { t.forte_bar() },
        t.forte_mute(),
        t.forte_pickup(),
    ];
    if matches!(
        kind,
        GraphConfig::PianoControls | GraphConfig::TremoloControls
    ) {
        let (title, controls): (&str, &[&str]) = if matches!(kind, GraphConfig::TremoloControls) {
            (t.forte_tremolo(), &["rate", "depth", "stereo"])
        } else {
            (
                parts[part],
                match part {
                    0 => &["hardness", "wood", "dynamics", "curve"],
                    1 => &["decay", "brightness", "resonance"],
                    2 => &["damper", "noise", "release"],
                    _ => &["distance", "position"],
                },
            )
        };
        px::hline(
            ui.painter(),
            rect.x_range(),
            rect.top(),
            color32(color::LINE_2),
        );
        let x = |fraction: f32| rect.left() + fraction * rect.width();
        let y = |fraction: f32| rect.top() + fraction * rect.height();
        ui.painter().text(
            pos2(x(0.035), y(0.12)),
            Align2::LEFT_CENTER,
            title,
            fonts::font_id(&typography::UI),
            color32(color::TEXT_1),
        );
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
                "rate" => t.forte_rate(),
                "depth" => t.forte_depth(),
                "stereo" => t.forte_stereo(),
                _ => p.name(),
            };
            let cy = y(0.22 + (i as f32 + 0.5) * 0.74 / controls.len().max(3) as f32);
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
    let h = if amp { m::MODULATION_HEIGHT } else { h };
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
    if amp {
        text(ui, at(10., 12.), Align2::LEFT_CENTER, t.forte_waves(), fg);
        text(
            ui,
            at(465., 12.),
            Align2::RIGHT_CENTER,
            t.forte_second(),
            fg,
        );
        for (y, offset, c, label) in [
            (48., 0., ink, t.forte_left()),
            (100., value("stereo") * 0.5, fg, t.forte_right()),
        ] {
            text(ui, at(10., y), Align2::LEFT_CENTER, label, fg);
            line(at(24., y), at(464., y), grid);
            let points = (0..=440)
                .map(|i| {
                    let phase = i as f32 / 440. * value("rate") + offset;
                    at(
                        24. + i as f32,
                        y - 20. * value("depth") * (phase * std::f32::consts::TAU).sin(),
                    )
                })
                .collect();
            painter.add(Shape::line(
                points,
                Stroke::new(px::width(1.5, ui.ctx().pixels_per_point()), c),
            ));
        }
        return;
    }
    if let Some(model) = get("model") {
        for (i, label) in [t.forte_tine_model(), t.forte_reed_model()]
            .into_iter()
            .enumerate()
        {
            let selected = reed == (i == 1);
            if button(
                ui,
                area(8. + 57. * i as f32, 8., 56., m::ACTION_LABEL),
                id.with(i),
                label,
                selected,
                bright,
            ) && !selected
            {
                cells::set(out, card, model, i as f64);
            }
        }
    }
    let now = ui.input(|i| i.time);
    let impulse = id.with("strike");
    if button(
        ui,
        area(378., 8., 90., m::ACTION_LABEL),
        impulse,
        t.forte_strike(),
        false,
        bright,
    ) {
        out.push(Action::Plugin(PluginAction::AuditionNote {
            device: card.device,
            key: 60,
        }));
        ui.ctx().data_mut(|d| d.insert_temp(impulse, now));
    }
    let elapsed = (now
        - ui.ctx()
            .data(|d| d.get_temp::<f64>(impulse))
            .unwrap_or(-10.)) as f32;
    let motion = if ui.style().animation_time > 0. && elapsed < 0.7 {
        ui.ctx().request_repaint();
        (-6. * elapsed).exp()
    } else {
        0.
    };
    let body = |r: Rect, c| {
        px::fill(&painter, r, radius::S, color32(color::SURFACE_2));
        px::outline(&painter, r, radius::S, 0., c);
    };
    let active = |index| if index == part { ink } else { fg };
    let mid = 98.;
    let head = 133. - 22. * motion;
    let gap = value("distance");
    let location = value("position");
    let (hx, hy) = if reed {
        (230. + 135. * location, 65. - 36. * gap)
    } else {
        (384. + 48. * gap, mid + 48. * (location - 0.5))
    };
    // Mount, tone bar and vibrating reed or tine.
    body(area(22., 116., 68., 10.), fg);
    body(area(36., 75., 36., 41.), fg);
    body(area(42., 82., 24., 26.), fg);
    painter.circle_stroke(at(54., 95.), m::ACTION_THUMB * 2., Stroke::new(1., fg));
    line(at(49., 99.), at(59., 91.), fg);
    body(area(72., 90., 27., 16.), fg);
    if !reed {
        body(area(48., 54., 258., 12.), active(1));
        body(area(48., 64., 17., 11.), fg);
        line(at(65., 59.), at(286., 59.), fg);
    }
    let flex = motion * (elapsed * 80.).sin() * 14.;
    for layer in -2..=2 {
        let points = (0..=48)
            .map(|i| {
                let u = i as f32 / 48.;
                at(
                    96. + 258. * u,
                    mid + u * u * (flex + layer as f32 * (4. + 6. * value("decay"))),
                )
            })
            .collect();
        painter.add(Shape::line(
            points,
            Stroke::new(
                if layer == 0 {
                    if reed { 4. } else { 2. }
                } else {
                    1.
                },
                ink.gamma_multiply(if layer == 0 { 1. } else { 0.32 }),
            ),
        ));
    }
    if !reed {
        body(area(288., mid - 5. + flex * 0.56, 17., 10.), fg);
    }
    // Hammer arm and felt. Hardness changes the felt thickness.
    let hammer = active(0);
    for dy in [0., 7.] {
        line(at(44., 155. + dy), at(132., head + dy), hammer);
    }
    painter.circle_filled(at(44., 158.), m::ACTION_THUMB, hammer);
    body(area(117., head - 7., 30., 16.), hammer);
    px::fill(
        &painter,
        area(119., head - 7., 26., 7. - 5. * value("hardness")),
        radius::S,
        hammer,
    );
    line(at(132., head - 11.), at(132., 106.), hammer);
    // Damper shoe.
    body(area(219., 132., 10., 13.), active(2));
    body(area(199., 121., 50., 13.), active(2));
    line(at(205., 118.), at(243., 118.), active(2));
    if reed {
        body(area(hx - 38., hy - 4., 76., 8.), active(3));
    } else {
        line(at(hx - 29., hy), at(463., hy), active(3));
        body(area(hx - 17., hy - 17., 34., 34.), active(3));
        for i in -3..=3 {
            let x = hx + i as f32 * 4.;
            line(at(x, hy - 15.), at(x, hy + 15.), active(3));
        }
    }
    painter.circle(
        at(hx, hy),
        m::ACTION_THUMB + 1.,
        color32(color::WELL),
        Stroke::new(1., bright),
    );
    let pick = ui.interact(
        area(hx - 16., hy - 12., 32., 24.),
        id.with("handle"),
        Sense::click_and_drag(),
    );
    pick.widget_info(|| WidgetInfo::selected(Role::Button, true, part == 3, t.forte_handle()));
    if pick.clicked() || pick.dragged() {
        ui.ctx().data_mut(|d| d.insert_temp(id, 3usize));
    }
    if pick.dragged() || pick.drag_started() || pick.drag_stopped() {
        let pos = pick.interact_pointer_pos().unwrap_or(at(hx, hy));
        let x = (pos.x - rect.left()) * w / rect.width();
        let y = (pos.y - rect.top()) * h / rect.height();
        let (dist, position) = if reed {
            ((65. - y) / 36., (x - 230.) / 135.)
        } else {
            ((x - 384.) / 48., 0.5 + (y - mid) / 48.)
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
    for (i, (x, y, width, hit, anchor)) in [
        (
            101.,
            170.,
            64.,
            area(30., 128., 130., 40.),
            at(132., head + 10.),
        ),
        (
            227.,
            if reed { 70. } else { 25. },
            70.,
            area(95., 84., 264., 28.),
            at(262., mid),
        ),
        (192., 170., 65., area(195., 114., 60., 36.), at(224., 146.)),
        (
            362.,
            158.,
            105.,
            area(372., 126., 81., 28.),
            at(hx, hy + 12.),
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let label = area(x, y, width, m::ACTION_LABEL);
        let tip = if i == 1 {
            label.center_bottom()
        } else {
            label.center_top()
        };
        painter.extend(Shape::dashed_line(
            &[anchor, tip],
            Stroke::new(1., active(i)),
            2.,
            3.,
        ));
        let drawing = ui.interact(hit, id.with(("part", i)), Sense::click());
        let selected = button(ui, label, id.with(("label", i)), parts[i], part == i, ink);
        if drawing.clicked() || selected {
            ui.ctx().data_mut(|d| d.insert_temp(id, i));
        }
    }
}
