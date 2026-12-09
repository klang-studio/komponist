//! The device macro's mapping editor, anchored to its dial.

use egui::{Align, Rect, Response, Role, Sense, Ui, WidgetInfo, pos2, vec2};
use komponist_model::automation::{AutomationOwner, bend as bend_curve};
use komponist_model::macros::Mapping;
use komponist_model::{Track, TrackId};
use komponist_tokens::egui_support::color32;
use komponist_tokens::{Icon, TrackPalette, color, radius, size, space, typography};
use komponist_ui::widgets::button::Button;
use komponist_ui::widgets::number_field::{
    NumberField, accesskit_requests, expose_value, format_number, parse_number,
};
use komponist_ui::widgets::popover::{Outcome, Popover};
use komponist_ui::{fonts, px, widgets};

use super::metrics as m;
use crate::actions::{Action, EditAction};
use crate::views::ViewCtx;
use crate::views::automation::{Catalog, Target};
use crate::views::gesture::gesture_actions;
use crate::views::track_macros::{self as macros, Action as Macro};

const NORMALIZED_STEP: f64 = 0.01;

pub(super) fn show(ui: &Ui, ctx: &mut ViewCtx<'_>, anchor: &Response, track: &Track, index: u8) {
    let lang = ctx.lang;
    let id = anchor.id.with("macro-mappings");
    if !widgets::floating::contains(ui.ctx(), id) {
        return;
    }
    let slot = &track.macros.0[usize::from(index)];
    let value = macros::value(ctx, track, index);
    Popover::new(anchor, id, lang.macros_edit_mappings())
        .role(Role::Dialog)
        .max_height(m::MAPPINGS_MAX_HEIGHT, space::SPACE_3)
        .show(|ui, height| {
            ui.set_width(m::MAPPINGS_WIDTH);
            egui::ScrollArea::vertical()
                .max_height(height)
                .show(ui, |ui| {
                    for mapping in &slot.mappings {
                        let resolved = Catalog::new(ctx, AutomationOwner::Track(track.id))
                            .map(|catalog| catalog.resolve(&mapping.target));
                        let (target, warning) = match resolved {
                            Some(Ok(target)) => (Some(target), None),
                            Some(Err(error)) => (None, error.warning(lang)),
                            None => (None, None),
                        };
                        let details_height =
                            m::MACRO_RANGE_HANDLE[1] + 2.0 * typography::SMALL.line_height;
                        let height = size::CONTROL
                            + warning.as_ref().map_or(details_height, |warning| {
                                details_height.max(
                                    ui.painter()
                                        .layout(
                                            widgets::problem::marked(warning),
                                            fonts::font_id(&typography::SMALL),
                                            color32(color::TEXT_3),
                                            ui.available_width(),
                                        )
                                        .size()
                                        .y,
                                )
                            });
                        let (row, _) = ui.allocate_exact_size(
                            vec2(ui.available_width(), height),
                            Sense::hover(),
                        );
                        mapping_row(
                            ui,
                            ctx,
                            row,
                            track,
                            index,
                            mapping,
                            (target, warning),
                            value,
                        );
                    }
                });
        });
}

#[allow(clippy::too_many_arguments)]
fn mapping_row(
    ui: &mut Ui,
    ctx: &mut ViewCtx<'_>,
    row: Rect,
    track: &Track,
    index: u8,
    mapping: &Mapping,
    (target, warning): (Option<Target>, Option<String>),
    value: f32,
) {
    let lang = ctx.lang;
    let id = ui.scope_id().with((track.id, index, &mapping.target));
    let ink = color32(TrackPalette::new(track.hue.0).base);
    let (first, last) = if mapping.invert {
        (mapping.max, mapping.min)
    } else {
        (mapping.min, mapping.max)
    };
    let range = if let Some(target) = &target {
        lang.devices_range(target.format(first), target.format(last))
    } else {
        lang.devices_range(
            macros::percent(lang, f64::from(first)),
            macros::percent(lang, f64::from(last)),
        )
    };
    let (device, param) = match mapping.label.split_once(" · ") {
        Some(parts) => parts,
        None => ("", mapping.label.as_str()),
    };
    let access = lang.macros_a11y_mapping(param, device, &range);
    let group = ui.interact(row, id, Sense::hover());
    group.widget_info(|| WidgetInfo::labeled(Role::Group, true, &access));
    widgets::accesskit(&group, |node| {
        if let Some(warning) = &warning {
            node.set_description(warning.as_str());
        }
    });
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(row)
            .id_salt(id)
            .accessibility_parent(group.id),
    );
    child.set_clip_rect(row.intersect(ui.clip_rect()));
    let ui = &mut child;
    let line = Rect::from_min_size(row.min, vec2(row.width(), size::CONTROL));
    let mut controls = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(line)
            .id_salt("controls")
            .layout(egui::Layout::right_to_left(Align::Center)),
    );
    controls.spacing_mut().item_spacing.x = space::SPACE_0_5;
    if controls
        .add(Button::icon(Icon::X, lang.macros_remove()).small())
        .clicked()
    {
        ctx.send(Action::Macro(Macro::Remove {
            track: track.id,
            index,
            target: mapping.target.clone(),
        }));
    }
    if controls
        .add(
            Button::icon(Icon::Repeat, lang.macros_invert())
                .small()
                .on(mapping.invert),
        )
        .clicked()
    {
        ctx.send(Action::Macro(Macro::Invert {
            track: track.id,
            index,
            target: mapping.target.clone(),
            invert: !mapping.invert,
        }));
    }
    let mut bend = mapping.bend;
    let response = controls.add(
        NumberField::new(&mut bend, lang.macros_a11y_bend(param))
            .width(m::MACRO_CURVE_ENTRY_WIDTH)
            .range(-1.0..=1.0)
            .step(NORMALIZED_STEP)
            .default_value(0.0)
            .format(|value| {
                if value == 0.0 {
                    lang.macros_bend_linear().to_owned()
                } else if value > 0.0 {
                    format!("+{}", format_number(value, 2))
                } else {
                    format_number(value, 2)
                }
            })
            .parse(|text| {
                if text.eq_ignore_ascii_case(lang.macros_bend_linear()) {
                    Some(0.0)
                } else {
                    parse_number(text, "")
                }
            }),
    );
    let tip = crate::platform::Platform::current()
        .pick(lang.macros_bend_tip(), lang.macros_bend_tip_mac());
    let curve_label = if bend == 0.0 {
        lang.macros_bend_linear().to_owned()
    } else if bend > 0.0 {
        format!("+{}", format_number(f64::from(bend), 2))
    } else {
        format_number(f64::from(bend), 2)
    };
    response
        .clone()
        .on_hover_text(format!("{tip} · {curve_label}"));
    widgets::accesskit(&response, |node| {
        node.set_role(Role::Slider);
        node.set_description(tip);
    });
    if !widgets::number_field::value_entry_open(ui.ctx(), response.id) {
        let fill = widgets::number_field::look(
            komponist_ui::state::State::of(&controls, &response),
            false,
        )
        .fill;
        let plot = Rect::from_center_size(
            response.rect.center(),
            vec2(m::MACRO_CURVE_SIZE[0], m::MACRO_CURVE_SIZE[1]),
        );
        px::fill(ui.painter(), response.rect.shrink(1.5), radius::S, fill);
        let line = (0..=16)
            .map(|step| {
                let t = f32::from(step as u8) / 16.0;
                pos2(
                    egui::lerp(plot.x_range(), t),
                    egui::lerp(plot.y_range(), 1.0 - bend_curve(t, bend)),
                )
            })
            .collect::<Vec<_>>();
        ui.painter().add(egui::Shape::line(
            line,
            egui::Stroke::new(komponist_tokens::line::WIDTH, ink),
        ));
    }
    let mut actions = Vec::new();
    gesture_actions(
        &response,
        response.changed(),
        || begin("undo-macro-bend"),
        &mut actions,
        |out| {
            out.push(Action::Macro(Macro::Bend {
                track: track.id,
                index,
                target: mapping.target.clone(),
                bend,
            }));
        },
    );
    for action in actions {
        ctx.send(action);
    }

    let caption = Rect::from_x_y_ranges(row.left()..=controls.cursor().right(), line.y_range());
    let caption_response = ui.interact(caption, id.with("reveal"), Sense::click());
    let title = target
        .as_ref()
        .map_or(mapping.label.as_str(), |target| target.label.as_str());
    caption_response.widget_info(|| WidgetInfo::labeled(Role::Button, true, title));
    macros::text(
        ui,
        caption,
        title,
        &typography::UI,
        color32(if warning.is_some() {
            color::STATE_WARNING
        } else {
            color::TEXT_1
        }),
    );
    if caption_response.clicked() {
        ctx.send(Action::Macro(Macro::Reveal {
            track: track.id,
            target: mapping.target.clone(),
        }));
    }
    if let Some(warning) = warning {
        let hint_rect = Rect::from_min_max(pos2(row.left(), line.bottom()), row.max);
        let mut detail = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("warning")
                .max_rect(hint_rect),
        );
        detail.add(
            egui::Label::new(
                egui::RichText::new(widgets::problem::marked(&warning))
                    .font(fonts::font_id(&typography::SMALL))
                    .color(color32(color::TEXT_3)),
            )
            .wrap(),
        );
        caption_response.on_hover_text(warning);
        return;
    }
    let bar = Rect::from_x_y_ranges(
        row.left() + m::MACRO_RANGE_HANDLE[0] / 2.0..=row.right() - m::MACRO_RANGE_HANDLE[0] / 2.0,
        line.bottom()..=line.bottom() + m::MACRO_RANGE_HANDLE[1],
    );
    let effective = mapping.value_at(value);
    range_bar(
        ui,
        ctx,
        bar,
        track.id,
        index,
        mapping,
        target.as_ref(),
        effective,
        ink,
    );
    let footer = Rect::from_min_max(pos2(row.left(), bar.bottom()), row.max);
    let value = target.as_ref().map_or_else(
        || macros::percent(lang, f64::from(effective)),
        |t| t.format(effective),
    );
    macros::text(
        ui,
        footer,
        &range,
        &typography::SMALL,
        color32(color::TEXT_2),
    );
    let value_galley = widgets::styled_galley(ui, &value, &typography::VALUE_S);
    let value_rect = Rect::from_x_y_ranges(
        footer.right() - value_galley.size().x..=footer.right(),
        footer.y_range(),
    );
    px::fill(ui.painter(), value_rect, 0.0, color32(color::SURFACE_2));
    macros::text(ui, value_rect, &value, &typography::VALUE_S, ink);
}

#[derive(Clone, Copy)]
struct EndpointDrag {
    epoch: u64,
    collapsed_at: Option<f32>,
}

#[allow(clippy::too_many_arguments)]
fn range_bar(
    ui: &mut Ui,
    ctx: &mut ViewCtx<'_>,
    rect: Rect,
    track: TrackId,
    index: u8,
    mapping: &Mapping,
    target: Option<&Target>,
    value: f32,
    ink: egui::Color32,
) {
    let lang = ctx.lang;
    let bar = Rect::from_center_size(rect.center(), vec2(rect.width(), m::MACRO_RANGE_TRACK));
    let pos = |value| egui::lerp(bar.x_range(), value);
    let cs = |value| pos2(pos(value), bar.center().y);
    let low = mapping.min;
    let high = mapping.max;
    let fill = Rect::from_x_y_ranges(pos(low)..=pos(high), bar.y_range());
    px::fill(ui.painter(), bar, radius::S, color32(color::SURFACE_0));
    px::fill(ui.painter(), fill, radius::S, ink.gamma_multiply(0.5));
    px::fill(
        ui.painter(),
        Rect::from_center_size(
            cs(value),
            vec2(m::MACRO_RANGE_MARK[0], m::MACRO_RANGE_MARK[1]),
        ),
        0.0,
        ink,
    );
    let id = ui.scope_id().with("range");
    let mover = ui.interact(
        fill.expand2(vec2(0.0, (rect.height() - bar.height()) / 2.0)),
        id,
        Sense::drag(),
    );
    let alt = ui.input(|i| i.modifiers.alt);
    let epoch = ctx.ui.track_macros.range_drag_epoch;
    if mover.drag_started() && alt {
        ui.data_mut(|d| d.insert_temp(id, epoch));
        ctx.send(begin("undo-macro-range"));
    }
    let moving = ui.data(|d| d.get_temp::<u64>(id)) == Some(epoch);
    if mover.dragged() && moving && bar.width() > 0.0 {
        let delta = (mover.drag_delta().x / bar.width()).clamp(-low, 1.0 - high);
        if delta != 0.0 {
            ctx.send(Action::Macro(Macro::Range {
                track,
                index,
                target: mapping.target.clone(),
                min: low + delta,
                max: high + delta,
            }));
        }
    }
    if mover.drag_stopped() {
        ui.data_mut(|d| d.remove::<u64>(id));
        if moving {
            ctx.send(Action::Edit(EditAction::EndGesture));
        }
    }
    for (is_min, current) in [(true, low), (false, high)] {
        let handle = Rect::from_center_size(
            cs(current),
            vec2(m::MACRO_RANGE_HANDLE[0], m::MACRO_RANGE_HANDLE[1]),
        );
        let name = if is_min {
            lang.macros_a11y_min(&mapping.label)
        } else {
            lang.macros_a11y_max(&mapping.label)
        };
        let response = ui.interact(handle, id.with(is_min), Sense::click_and_drag());
        let formatter = |value| {
            target.map_or_else(
                || macros::percent(lang, f64::from(value)),
                |t| t.format(value),
            )
        };
        let text = formatter(current);
        response.clone().on_hover_text(format!("{name} · {text}"));
        let limits = if is_min { 0.0..=high } else { low..=1.0 };
        expose_value(
            &response,
            Role::Slider,
            &name,
            f64::from(current),
            text,
            f64::from(*limits.start())..=f64::from(*limits.end()),
            NORMALIZED_STEP,
        );
        px::fill(ui.painter(), handle, radius::S, color32(color::TEXT_2));
        let (press, edit) = ui.input(|i| {
            (
                i.key_pressed(egui::Key::ArrowRight) as i8
                    - i.key_pressed(egui::Key::ArrowLeft) as i8,
                i.key_pressed(egui::Key::Enter),
            )
        });
        if response.clicked() || response.drag_started() {
            response.request_focus();
        }
        if response.has_focus() {
            ui.memory_mut(|memory| {
                memory.set_focus_lock_filter(
                    response.id,
                    egui::EventFilter {
                        horizontal_arrows: true,
                        ..Default::default()
                    },
                );
            });
        }
        let drag_id = response.id.with("endpoint-drag");
        if response.drag_started() {
            ui.data_mut(|d| {
                d.insert_temp(
                    drag_id,
                    EndpointDrag {
                        epoch,
                        collapsed_at: (low == high).then_some(low),
                    },
                );
            });
        }
        let drag = ui.data(|d| d.get_temp::<EndpointDrag>(drag_id));
        if response.drag_stopped() {
            ui.data_mut(|d| d.remove::<EndpointDrag>(drag_id));
        }
        if drag.is_some_and(|drag| drag.epoch != epoch) {
            continue;
        }
        let (steps, set) = accesskit_requests(ui, response.id);
        let steps = if response.has_focus() {
            steps + i32::from(press)
        } else {
            steps
        };
        let mut candidate = if response.dragged() && bar.width() > 0.0 {
            response
                .interact_pointer_pos()
                .map(|p| ((p.x - bar.left()) / bar.width()).clamp(0.0, 1.0))
        } else if let Some(value) = set.filter(|value| value.is_finite()) {
            Some(value.clamp(0.0, 1.0) as f32)
        } else {
            (steps != 0).then_some(current + steps as f32 * NORMALIZED_STEP as f32)
        };
        if response.double_clicked() || (response.has_focus() && edit) {
            let entry = id.with(("range-entry", is_min));
            widgets::floating::open_in(ui, entry);
            ui.data_mut(|d| d.insert_temp(entry, true));
        }
        if let Some(typed) = range_entry(
            ui, &response, is_min, id, &name, current, &formatter, target,
        ) {
            candidate = Some(typed);
        }
        let mut actions = Vec::new();
        gesture_actions(
            &response,
            candidate.is_some(),
            || begin("undo-macro-range"),
            &mut actions,
            |out| {
                if let Some(value) = candidate {
                    let (min, max) = if let Some(anchor) = drag.and_then(|drag| drag.collapsed_at) {
                        (value.min(anchor), value.max(anchor))
                    } else if is_min {
                        (value.clamp(0.0, high), high)
                    } else {
                        (low, value.clamp(low, 1.0))
                    };
                    out.push(Action::Macro(Macro::Range {
                        track,
                        index,
                        target: mapping.target.clone(),
                        min,
                        max,
                    }));
                }
            },
        );
        for action in actions {
            ctx.send(action);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn range_entry(
    ui: &mut Ui,
    response: &Response,
    is_min: bool,
    id: egui::Id,
    name: &str,
    current: f32,
    formatter: &impl Fn(f32) -> String,
    target: Option<&Target>,
) -> Option<f32> {
    let state = id.with(("range-entry", is_min));
    if !ui
        .ctx()
        .data(|d| d.get_temp::<bool>(state))
        .unwrap_or_default()
    {
        return None;
    }
    let started = ui.data(|d| d.get_temp::<egui::Id>(state.with("started")));
    let commit = ui.input(|i| i.key_pressed(egui::Key::Enter));
    let mut value = current;
    let popup = Popover::new(response, state, name)
        .role(Role::Dialog)
        .frame(egui::Frame::NONE)
        .focus_on_outside(false)
        .show_with_dismissal(|ui, _| {
            let edit = ui.add(
                NumberField::new(&mut value, name)
                    .width(size::KNOB * 3.0)
                    .range(0.0..=1.0)
                    .step(NORMALIZED_STEP)
                    .format(|value| formatter(value as f32))
                    .parse(|text| match target {
                        Some(t) => t.parse(text).map(f64::from),
                        None => parse_number(text, "%").map(|value| value / 100.0),
                    }),
            );
            if started.is_none() {
                widgets::number_field::open_value_entry(ui.ctx(), edit.id, formatter(current));
                ui.ctx().request_repaint();
                ui.data_mut(|d| d.insert_temp(state.with("started"), edit.id));
            }
            (
                edit.changed(),
                widgets::number_field::value_entry_open(ui.ctx(), edit.id),
            )
        });
    let (changed, dismiss) = match popup {
        Outcome::Shown((changed, entry_open)) => {
            (changed, changed || started.is_some() && !entry_open)
        }
        Outcome::Outside((changed, _)) => (changed, true),
        Outcome::Escape => (false, true),
    };
    if dismiss {
        widgets::floating::close(ui.ctx(), state);
        if let Some(id) = started {
            widgets::number_field::close_value_entry(ui.ctx(), id);
        }
        ui.data_mut(|d| {
            d.remove::<bool>(state);
            d.remove::<egui::Id>(state.with("started"));
        });
        if commit && !matches!(popup, Outcome::Outside(_)) {
            response.request_focus();
        }
    }
    changed.then_some(value)
}

fn begin(label: &str) -> Action {
    Action::Edit(EditAction::BeginGesture {
        label: label.to_owned(),
    })
}
