use std::sync::Arc;
use std::time::Instant;

use egui::{
    Align, Color32, CursorIcon, Galley, Layout, Popup, PopupCloseBehavior, Rect, RectAlign,
    Response, Role, Sense, Ui, WidgetInfo, pos2, vec2,
};
use komponist_i18n::Lang;
use komponist_tokens::egui_support::color32;
use komponist_tokens::{Icon, color, radius, size, space, typography};
use komponist_ui::{fonts, icons, px, widgets as w};

use super::{StatusLog, StatusModel};
use crate::actions::{Action, UiAction};
use crate::app::STATUS_DURATION;
use crate::ui_state::{SettingsSection, StatusKind, StatusMessage};

mod metrics {
    /// Start using the short stream readout at the narrow width in the M2 decision.
    pub const COMPACT_WIDTH: f32 = 1024.0;
    /// Leave room for selection context when a long message has to be clipped.
    pub const CONTEXT_MIN: f32 = 116.0;
    /// Keep a visible text region when a link shares the remainder of the bar.
    pub const MESSAGE_MIN: f32 = 48.0;
    /// Give the M2 history room for a timestamp and wrapped message text.
    pub const HISTORY_WIDTH: f32 = 18.0 * komponist_tokens::size::MENU_ROW;
    /// Ten standard menu rows fit before the history scrolls.
    pub const HISTORY_HEIGHT: f32 = 10.0 * komponist_tokens::size::MENU_ROW;
    /// The small status marks and the narrow, right-aligned dismiss affordance.
    pub const MARK: f32 = 6.0;
    pub const DISMISS: f32 = 20.0;
    pub const DISMISS_ICON: f32 = 10.0;
    /// Three short lines mark the history button as a list.
    pub const LIST_ICON: f32 = 9.0;
}

pub(crate) fn show(
    ui: &mut Ui,
    rect: Rect,
    model: &StatusModel,
    log: &mut StatusLog,
    lang: Lang,
) -> Option<Action> {
    px::fill(ui.painter(), rect, 0.0, color32(color::SURFACE_1));
    let inner = rect.shrink2(vec2(space::SPACE_3, 0.0));
    let count = log.history().count();
    let unread = log.history().any(|entry| entry.unread);
    let count_galley = w::styled_galley(ui, &count.to_string(), &typography::VALUE_S);
    let counter_width = metrics::LIST_ICON + count_galley.size().x + 3.0 * space::SPACE_2;
    let counter_rect = trailing(inner, counter_width);
    let counter = history_button(ui, counter_rect, count_galley, count, unread, lang);

    let audio_bounds = span(inner, inner.left(), counter_rect.left() - space::SPACE_2);
    let (audio, audio_left) = audio_button(ui, audio_bounds, model, lang);
    let context_end = audio_left - space::SPACE_3;
    let mut action = audio
        .clicked()
        .then_some(Action::Ui(UiAction::OpenSettings(SettingsSection::Audio)));

    let mut left = span(inner, inner.left(), context_end);
    if let Some(message) = &model.message {
        let reserve = if model.left.is_empty() {
            0.0
        } else {
            metrics::CONTEXT_MIN
        };
        let available = span(left, left.left() + reserve, left.right());
        let (message_left, clicked) = show_message(ui, available, message, log, lang);
        left.max.x = (message_left - space::SPACE_3).max(left.left());
        action = clicked.or(action);
    }
    show_context(ui, left, model);

    show_history(ui, &counter, log, lang).or(action)
}

fn span(rect: Rect, left: f32, right: f32) -> Rect {
    Rect::from_x_y_ranges(left..=right.max(left), rect.y_range())
}

fn trailing(rect: Rect, width: f32) -> Rect {
    span(rect, (rect.right() - width).max(rect.left()), rect.right())
}

fn label(ui: &Ui, rect: Rect, id: &'static str, galley: Arc<Galley>, name: &str, ink: Color32) {
    if rect.width() <= 0.0 {
        return;
    }
    let clipped = galley.size().x > rect.width();
    paint_text(ui, rect, galley, ink);
    let response = ui.interact(rect, ui.scope_id().with(id), Sense::hover());
    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, name));
    if clipped {
        response.on_hover_ui(|ui| {
            let width = ui.ctx().content_rect().width() - 2.0 * space::SPACE_4;
            ui.set_max_width(ui.spacing().tooltip_width.min(width.max(1.0)));
            ui.add(egui::Label::new(name).wrap());
        });
    }
}

fn paint_text(ui: &Ui, rect: Rect, galley: Arc<Galley>, ink: Color32) {
    if rect.width() <= 0.0 {
        return;
    }
    let galley = if galley.size().x > rect.width() {
        let mut job = galley.job.as_ref().clone();
        job.wrap = egui::text::TextWrapping {
            max_width: rect.width(),
            max_rows: 1,
            break_anywhere: true,
            overflow_character: Some('…'),
        };
        ui.painter().layout_job(job)
    } else {
        galley
    };
    let pos = w::text_pos(rect, &galley, rect.left(), ui.pixels_per_point());
    ui.painter().with_clip_rect(rect).galley(pos, galley, ink);
}

fn control(ui: &Ui, rect: Rect, id: &'static str, role: Role, name: &str) -> Response {
    let response = ui
        .interact(rect, ui.scope_id().with(id), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    response.widget_info(|| WidgetInfo::labeled(role, true, name));
    response
}

fn control_background(ui: &Ui, rect: Rect, response: &Response, idle: Color32) {
    let fill = if response.hovered() || response.has_focus() {
        color32(color::SURFACE_3)
    } else {
        idle
    };
    px::fill(ui.painter(), rect, radius::S, fill);
    focus_ring(ui, rect, response);
}

fn focus_ring(ui: &Ui, rect: Rect, response: &Response) {
    if response.has_focus() {
        komponist_ui::focus::paint_ring(ui.painter(), rect, radius::S);
    }
}

fn mark(ui: &Ui, rect: Rect, triangle: bool, ink: Color32) -> Rect {
    let icon = Rect::from_center_size(
        pos2(rect.left() + metrics::MARK / 2.0, rect.center().y),
        vec2(metrics::MARK, metrics::MARK),
    );
    let painter = ui.painter().with_clip_rect(rect);
    if triangle {
        w::problem::paint_marker(&painter, icon, ink);
    } else {
        icons::paint_record(&painter, icon, ink);
    }
    span(rect, icon.right() + space::SPACE_2, rect.right())
}

fn show_context(ui: &Ui, rect: Rect, model: &StatusModel) {
    if model.left.is_empty() || rect.width() <= 0.0 {
        return;
    }
    let ink = color32(model.left_color);
    let (rect, shown) = match model.left.strip_prefix("● ") {
        Some(recording) => (mark(ui, rect, false, ink), recording),
        None => (rect, model.left.as_str()),
    };
    let galley = w::styled_galley(ui, shown, &typography::SMALL);
    let rect = span(
        rect,
        rect.left(),
        rect.right().min(rect.left() + galley.size().x),
    );
    label(ui, rect, "status_context", galley, &model.left, ink);
}

fn audio_button(ui: &Ui, bounds: Rect, model: &StatusModel, lang: Lang) -> (Response, f32) {
    let warning = model.right_color == color::STATE_WARNING;
    let marked = warning || model.audio_running;
    let name = lang.status_audio_settings(&model.right);
    let marker_width = if marked {
        metrics::MARK + space::SPACE_2
    } else {
        0.0
    };
    let full = w::styled_galley(ui, &model.right, &typography::SMALL);
    let padding = 2.0 * space::SPACE_2;
    let galley = match &model.right_compact {
        Some(short)
            if ui.ctx().content_rect().width() <= metrics::COMPACT_WIDTH
                || full.size().x + marker_width + padding > bounds.width() =>
        {
            w::styled_galley(ui, short, &typography::SMALL)
        }
        _ => full,
    };
    let rect = trailing(bounds, galley.size().x + marker_width + padding);
    let response = control(ui, rect, "status_audio", Role::Button, &name).on_hover_text(&name);
    let idle = if warning {
        w::problem::background()
    } else {
        Color32::TRANSPARENT
    };
    control_background(ui, rect.shrink2(vec2(0.0, space::SPACE_1)), &response, idle);
    let mut text = rect.shrink2(vec2(space::SPACE_2.min(rect.width() / 2.0), 0.0));
    if marked {
        let marker = if warning {
            color::STATE_WARNING
        } else {
            color::STATE_PLAY
        };
        text = mark(ui, text, warning, color32(marker));
    }
    paint_text(ui, text, galley, color32(model.right_color));
    (response, rect.left())
}

fn show_message(
    ui: &Ui,
    bounds: Rect,
    message: &StatusMessage,
    log: &mut StatusLog,
    lang: Lang,
) -> (f32, Option<Action>) {
    let warning = message.kind == StatusKind::Problem;
    let marked = message.kind != StatusKind::Info;
    let mark_width = if marked {
        metrics::MARK + space::SPACE_2
    } else {
        0.0
    };
    let dismiss_width = if warning { metrics::DISMISS } else { 0.0 };
    let text = w::styled_galley(ui, &message.text, &typography::SMALL);
    let link = message.link.as_ref().map(|(name, action)| {
        (
            w::styled_galley(ui, name, &typography::SMALL),
            name.as_str(),
            action.as_ref(),
        )
    });
    let reserved = 2.0 * space::SPACE_2 + mark_width + dismiss_width;
    let link_width = link.as_ref().map_or(0.0, |(galley, _, _)| {
        (galley.size().x + space::SPACE_3)
            .min((bounds.width() - reserved - metrics::MESSAGE_MIN).max(0.0))
    });
    let rect = trailing(bounds, text.size().x + reserved + link_width);
    let ink = color32(if warning {
        color::STATE_WARNING
    } else {
        color::TEXT_2
    });
    if warning {
        px::fill(
            ui.painter(),
            rect.shrink2(vec2(0.0, space::SPACE_1)),
            radius::S,
            w::problem::background(),
        );
    } else {
        ui.ctx()
            .request_repaint_after(STATUS_DURATION.saturating_sub(message.since.elapsed()));
    }
    let inner = spans_inside(rect, dismiss_width);
    let link_slot = trailing(inner, link_width);
    let mut text_slot = span(inner, inner.left(), link_slot.left());
    if marked {
        text_slot = mark(
            ui,
            text_slot,
            warning,
            if warning {
                ink
            } else {
                color32(color::STATE_PLAY)
            },
        );
    }
    label(ui, text_slot, "status_message", text, &message.text, ink);
    let mut action = None;
    if let Some((galley, name, link)) = link.filter(|_| link_slot.width() > space::SPACE_3) {
        let link_slot = span(
            link_slot,
            link_slot.left() + space::SPACE_3,
            link_slot.right(),
        );
        let response = control(ui, link_slot, "status_link", Role::Link, name).on_hover_text(name);
        paint_text(ui, link_slot, galley, color32(color::ACCENT));
        focus_ring(ui, link_slot.shrink2(vec2(0.0, space::SPACE_1)), &response);
        if response.clicked() {
            action = Some(link.clone());
        }
    }
    if warning {
        let dismiss = trailing(rect, dismiss_width);
        let response = control(
            ui,
            dismiss,
            "status_dismiss",
            Role::Button,
            lang.status_message_dismiss(),
        )
        .on_hover_text(lang.status_message_dismiss());
        let glyph = Rect::from_center_size(
            dismiss.center(),
            vec2(metrics::DISMISS_ICON, metrics::DISMISS_ICON),
        );
        let ink = if response.hovered() || response.has_focus() {
            color::TEXT_1
        } else {
            color::TEXT_2
        };
        icons::paint_in(ui, glyph, Icon::X, color32(ink));
        focus_ring(ui, dismiss.shrink(space::SPACE_1), &response);
        if response.clicked() {
            log.dismiss(message.id);
            ui.ctx().request_repaint();
        }
    }
    (rect.left(), action)
}

fn spans_inside(rect: Rect, trailing_control: f32) -> Rect {
    span(
        rect,
        rect.left() + space::SPACE_2,
        rect.right() - space::SPACE_2 - trailing_control,
    )
}

fn history_button(
    ui: &Ui,
    rect: Rect,
    galley: Arc<Galley>,
    count: usize,
    unread: bool,
    lang: Lang,
) -> Response {
    let name = lang.status_messages_count(count);
    let response = control(ui, rect, "status_history", Role::Button, &name)
        .on_hover_text(lang.status_messages());
    control_background(
        ui,
        rect.shrink2(vec2(0.0, space::SPACE_1)),
        &response,
        Color32::TRANSPARENT,
    );
    let x = rect.left() + space::SPACE_2;
    let y = rect.center().y;
    let ink = color32(if unread {
        color::STATE_WARNING
    } else {
        color::TEXT_3
    });
    let ppp = ui.pixels_per_point();
    for (offset, width) in [
        (-space::SPACE_1, metrics::LIST_ICON),
        (0.0, metrics::LIST_ICON - space::SPACE_1),
        (space::SPACE_1, metrics::LIST_ICON - space::SPACE_2),
    ] {
        px::fill(
            ui.painter(),
            Rect::from_min_size(pos2(x, y + offset), vec2(width, px::line_width(ppp))),
            0.0,
            ink,
        );
    }
    let badge =
        trailing(rect, galley.size().x + 2.0 * space::SPACE_2).shrink2(vec2(space::SPACE_1, 0.0));
    let background = Rect::from_center_size(badge.center(), vec2(badge.width(), galley.size().y));
    px::fill(
        ui.painter(),
        background,
        radius::M,
        if unread {
            ink
        } else {
            color32(color::SURFACE_3)
        },
    );
    let text = trailing(badge, galley.size().x + space::SPACE_1);
    let badge_ink = if unread {
        color32(color::SURFACE_1)
    } else {
        color32(color::TEXT_2)
    };
    paint_text(ui, text, galley, badge_ink);
    response
}

fn show_history(ui: &Ui, anchor: &Response, log: &mut StatusLog, lang: Lang) -> Option<Action> {
    let area = ui.ctx().content_rect();
    let width = metrics::HISTORY_WIDTH
        .min(area.width() - 2.0 * space::SPACE_4)
        .max(1.0);
    Popup::from_toggle_button_response(anchor)
        .align(RectAlign::TOP_END)
        .gap(space::SPACE_1)
        .frame(
            egui::Frame::popup(ui.style())
                .fill(color32(color::SURFACE_2))
                .corner_radius(komponist_ui::theme::corner_radius(radius::L)),
        )
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            log.read();
            ui.set_width(width);
            let mut clear = false;
            ui.horizontal(|ui| {
                ui.label(
                    fonts::rich_text(lang.status_messages_session(), &typography::LABEL)
                        .color(color32(color::TEXT_3)),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let button = w::button::Button::new(lang.status_messages_clear())
                        .frameless(2)
                        .compact()
                        .small()
                        .quiet();
                    clear = ui
                        .add_enabled(log.history().next().is_some(), button)
                        .clicked();
                });
            });
            if clear {
                log.clear(Instant::now());
            }
            if log.history().next().is_none() {
                ui.label(
                    fonts::rich_text(lang.status_messages_empty(), &typography::SMALL)
                        .color(color32(color::TEXT_3)),
                );
                return None;
            }

            let height = metrics::HISTORY_HEIGHT.min(area.height() / 2.0);
            let mut action = None;
            egui::ScrollArea::vertical()
                .max_height(height)
                .show(ui, |ui| {
                    for entry in log.history() {
                        let message = &entry.message;
                        ui.push_id(message.id, |ui| {
                            ui.horizontal_top(|ui| {
                                let time = entry
                                    .time
                                    .map(|(hour, minute)| format!("{hour:02}:{minute:02}"));
                                ui.label(
                                    fonts::rich_text(
                                        time.as_deref().unwrap_or("–"),
                                        &typography::VALUE_S,
                                    )
                                    .color(color32(color::TEXT_3)),
                                );
                                let (marker, _) = ui.allocate_exact_size(
                                    vec2(size::ICON, typography::SMALL.line_height),
                                    Sense::hover(),
                                );
                                let marker =
                                    span(marker, marker.left() + space::SPACE_2, marker.right());
                                match message.kind {
                                    StatusKind::Problem => {
                                        mark(ui, marker, true, color32(color::STATE_WARNING));
                                    }
                                    StatusKind::Success => {
                                        mark(ui, marker, false, color32(color::STATE_PLAY));
                                    }
                                    StatusKind::Info => {}
                                }
                                ui.vertical(|ui| {
                                    let (ink, name) = match message.kind {
                                        StatusKind::Info => {
                                            (color::TEXT_2, lang.status_message_info(&message.text))
                                        }
                                        StatusKind::Success => (
                                            color::TEXT_2,
                                            lang.status_message_success(&message.text),
                                        ),
                                        StatusKind::Problem => (
                                            color::STATE_WARNING,
                                            lang.status_message_problem(&message.text),
                                        ),
                                    };
                                    let text = fonts::rich_text(&message.text, &typography::SMALL)
                                        .color(color32(ink));
                                    ui.add(egui::Label::new(text).wrap()).widget_info(|| {
                                        WidgetInfo::labeled(Role::Label, true, &name)
                                    });
                                    if let Some((name, link)) = &message.link
                                        && ui.link(name).clicked()
                                    {
                                        action = Some(link.as_ref().clone());
                                        ui.close();
                                    }
                                });
                            });
                        });
                        ui.add_space(space::SPACE_2);
                    }
                });
            action
        })
        .and_then(|response| response.inner)
}
