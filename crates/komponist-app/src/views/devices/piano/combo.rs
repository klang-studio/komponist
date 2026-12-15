//! Stereo combo in the same drawing space as the mechanical action.
use super::{m, text};
use egui::{Align2, Color32, Rect, Shape, Stroke, Ui, vec2};
use komponist_plugin_api::signal_taps::PianoActivity;
use komponist_tokens::{color, egui_support::color32, radius};
use std::f32::consts::TAU;

// The amp mixes the high-pass residual of its 850 Hz one-pole filter
// into the dry signal. Plot the continuous response on a log frequency axis.
fn tone_db(tone: f32, hz: f32) -> f32 {
    let high = 1. + (tone - 0.5) * 1.8;
    let ratio = (hz / 850.).powi(2);
    10. * ((1. + high * high * ratio) / (1. + ratio)).log10()
}

fn transfer(drive: f32, x: f32) -> f32 {
    x * (1. + 2. * drive) / (1. + 6. * drive * x.abs())
}

pub(super) fn paint(
    ui: &Ui,
    rect: Rect,
    ink: Color32,
    value: &dyn Fn(&str) -> f32,
    frame: PianoActivity,
    sounding: bool,
    editing: Option<&str>,
) {
    let t = komponist_ui::lang(ui.ctx());
    let p = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    let [w, h] = m::ACTION_SIZE;
    let scale = (rect.width() / w).min(rect.height() / h);
    let at = |x, y| rect.center() + vec2(x - w * 0.5, y - h * 0.5) * scale;
    let area = |[x, y, w, h]: [f32; 4]| Rect::from_min_max(at(x, y), at(x + w, y + h));
    let fg = color32(color::TEXT_2);
    let dim = color32(color::TEXT_3);
    let edge = color32(color::LINE_2);
    let well = color32(color::WELL);
    let body = color32(color::SURFACE_2);
    let line = |c| Stroke::new(scale, c);
    let panel = |r, round, fill, border| {
        p.rect(r, round, fill, line(border), egui::StrokeKind::Middle);
    };
    text(ui, at(10., 17.), Align2::LEFT_CENTER, t.forte_combo(), fg);
    panel(area([201., 31., 74., 17.]), radius::M, body, dim);
    panel(area([207., 37., 62., 11.]), radius::S, well, dim);
    for x in [62., 381.] {
        panel(area([x, 176., 33., 8.]), radius::S, well, dim);
    }
    let case = area(m::COMBO_CASE);
    panel(case, radius::L, color32(color::SURFACE_3), fg);
    panel(case.shrink(6. * scale), radius::M, well, edge);
    let grille = area(m::COMBO_GRILLE);
    panel(grille, radius::S, body, edge);
    // Batch the perforations into one mesh behind the two diaphragms.
    let mut mesh = egui::Mesh::default();
    for row in 0..22 {
        for col in 0..74 {
            let centre = at(55. + col as f32 * 5., 58. + row as f32 * 5.);
            mesh.add_colored_rect(Rect::from_center_size(centre, vec2(scale, scale)), edge);
        }
    }
    p.add(Shape::mesh(mesh));
    for x in [55., 421.] {
        for y in [58., 164.] {
            p.circle_filled(at(x, y), 1.5 * scale, dim);
        }
    }

    let drive = value("drive");
    let tone = value("tone");
    let depth = value("depth");
    let rate = value("rate");
    let phase = if sounding { frame.phase } else { 0.09 };
    let stereo = value("stereo") * 0.5;
    let gain = 10_f32.powf((value("volume") + 6.) / 20.);
    let display = area(m::COMBO_DISPLAY);
    panel(display, radius::M, well, dim);
    let title = match editing {
        Some("drive") => t.forte_drive(),
        Some("tone") => t.forte_tone(),
        _ => t.device_name_forte(),
    };
    text(
        ui,
        at(238., 77.),
        Align2::CENTER_CENTER,
        title,
        color32(color::TEXT_1),
    );
    for (i, x) in m::COMBO_SPEAKERS.into_iter().enumerate() {
        let (c, label, offset) = if i == 0 {
            (ink, t.forte_left(), 0.)
        } else {
            (fg, t.forte_right(), stereo)
        };
        let wave = |u: f32| ((phase + offset + u * rate) * TAU).sin();
        let trem = 1. - depth * 0.5 * (1. - wave(0.));
        let level = (gain * trem * (0.48 + 0.52 * frame.energy)).min(1.);
        let centre = at(x, 111.);
        let ring = |r: f32, fill, border| {
            p.circle(centre, r * scale, fill, line(border));
        };
        ring(m::COMBO_RADIUS, well, dim);
        ring(46., color32(color::SURFACE_3), edge);
        ring(42., body, dim);
        for j in 0..8 {
            let a = TAU * (j as f32 + 0.5) / 8.;
            p.circle_filled(
                at(x + 48.5 * a.cos(), 111. + 48.5 * a.sin()),
                1.2 * scale,
                dim,
            );
        }
        for j in 0..4 {
            ring(
                28. + j as f32 * 3.4 + level * 1.6,
                Color32::TRANSPARENT,
                edge,
            );
        }
        ring(19. + 5. * level, well, c);
        ring(16. + 5. * level, color32(color::SURFACE_3), edge);
        text(ui, centre, Align2::CENTER_CENTER, label, c);
        if level > 0.001 {
            let arc = (0..=80)
                .map(|j| {
                    let a = TAU * 0.94 * level * j as f32 / 80.;
                    at(x - 42. * a.cos(), 111. - 42. * a.sin())
                })
                .collect();
            p.add(Shape::line(arc, Stroke::new(2.4 * scale, c)));
        }
        if sounding {
            for j in [1., 2.] {
                ring(
                    m::COMBO_RADIUS + 6. * j * level,
                    Color32::TRANSPARENT,
                    c.gamma_multiply(0.6 * frame.energy),
                );
            }
        }
        if editing.is_none() {
            let y = 102. + 27. * i as f32;
            p.line_segment([at(197., y), at(279., y)], line(edge));
            let points = (0..=80)
                .map(|j| {
                    at(
                        198. + j as f32,
                        y - 10. * depth * wave(j as f32 * 0.45 / 80.),
                    )
                })
                .collect();
            p.add(Shape::line(points, Stroke::new(1.5 * scale, c)));
        }
    }
    if let Some(key) = editing {
        let drive_curve = key == "drive";
        let zero = if drive_curve { 113. } else { 102. };
        p.line_segment([at(198., zero), at(278., zero)], line(edge));
        if drive_curve {
            p.line_segment([at(238., 89.), at(238., 137.)], line(edge));
            p.line_segment([at(198., 137.), at(278., 89.)], line(dim));
        }
        let points = (0..=80)
            .map(|j| {
                let u = j as f32 / 80.;
                let y = if drive_curve {
                    zero - 48. * transfer(drive, u - 0.5)
                } else {
                    zero - 1.8 * tone_db(tone, 20. * 1000_f32.powf(u))
                };
                at(198. + j as f32, y)
            })
            .collect();
        p.add(Shape::line(points, Stroke::new(1.8 * scale, ink)));
    }
    for i in 0..13 {
        let on = (i as f32) < (drive * 0.65 + tone * 0.35) * 13.;
        p.rect_filled(
            area([201. + i as f32 * 5.8, 144., 3.6, 5.]),
            radius::S * 0.25,
            if on { color32(color::METER_LOUD) } else { edge },
        );
    }
}
