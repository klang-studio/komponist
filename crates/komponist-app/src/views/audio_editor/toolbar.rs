//! Icon fields, file actions and zoom share the audio dock tab row.
use super::tempo::{self, TempoAction};
use super::{
    fields::{self, Field},
    metrics as m,
    source::Source,
};
use crate::actions::ProjectAction;
use crate::views::ViewCtx;
use crate::{Action, EditAction};
use egui::{Align, Layout, Rect, Sense, Ui, UiBuilder, pos2, vec2};
use komponist_model::{AudioClip, Clip, ClipTimeMode, Project};
use komponist_tokens::egui_support::color32;
use komponist_tokens::{Icon, color, size, space, typography};
use komponist_ui::widgets::{
    button::Button,
    context_menu::{ContextMenu, Entry},
    tooltip::Tip,
};
use komponist_ui::{fonts, px};

#[derive(Clone, Copy, Debug)]
enum FileAction {
    Replace,
    Show,
    Copy,
    Tempo(TempoAction),
}
/// File menu shared with the inspector.
pub fn file_actions(
    ui: &mut Ui,
    ctx: &mut ViewCtx<'_>,
    clip: &Clip,
    a: &AudioClip,
    source: &Source,
) {
    let t = ctx.lang;
    let response = ui.add(Button::icon(Icon::Ellipsis, t.audio_file_actions()).compact());
    if response.clicked() {
        ContextMenu::<FileAction>::open_at(ui.ctx(), response.id, response.rect.left_bottom());
        // The opening press may share this frame with the release from an accessibility click.
        // Render the menu next frame so that press is not treated as an outside dismissal.
        ui.ctx().request_repaint();
        return;
    }
    if !ContextMenu::<FileAction>::is_open(ui.ctx(), response.id) && !response.secondary_clicked() {
        return;
    }
    let state = source.file.as_ref().map(|file| file.tempo_state());
    let tempo_entries = tempo::entries(t, state.as_ref());
    let mut entries = vec![
        Entry::action(t.audio_file_replace(), FileAction::Replace),
        Entry::action(t.audio_file_show(), FileAction::Show),
        Entry::action(t.audio_file_copy_path(), FileAction::Copy),
        Entry::separator(),
    ];
    entries.extend(tempo_entries.iter().map(|(label, action, enabled)| {
        let entry = Entry::action(label, FileAction::Tempo(*action));
        if *enabled { entry } else { entry.disabled() }
    }));
    if let Some(action) = ContextMenu::new(t.audio_file_actions(), &entries).show_on(&response) {
        match action {
            FileAction::Replace => ctx.send(Action::Project(ProjectAction::ReplaceAudio(clip.id))),
            FileAction::Show => {
                if let Some(folder) = source.path(a).parent() {
                    ctx.send(Action::Project(ProjectAction::ShowInFolder(
                        folder.to_owned(),
                    )));
                }
            }
            FileAction::Copy => ui.ctx().copy_text(source.path(a).display().to_string()),
            FileAction::Tempo(action) => {
                tempo::act(ui, ctx, clip, source, action);
                if action == TempoAction::Detect && source.file.is_some() {
                    // Keep the menu open: it shows the analysis and then the estimate.
                    ContextMenu::<FileAction>::open_at(
                        ui.ctx(),
                        response.id,
                        response.rect.left_bottom(),
                    );
                    ui.ctx().request_repaint();
                }
            }
        }
    }
}
/// Missing-source recovery actions remain available when value fields are disabled.
pub fn recovery(ui: &mut Ui, ctx: &mut ViewCtx<'_>, clip: &Clip, a: &AudioClip, source: &Source) {
    if ui
        .add(Button::primary(ctx.lang.audio_file_replace()).width(m::BANNER_REPLACE_W))
        .clicked()
    {
        ctx.send(Action::Project(ProjectAction::ReplaceAudio(clip.id)));
    }
    if ui
        .add(Button::new(ctx.lang.audio_file_copy_path()).width(m::BANNER_COPY_W))
        .clicked()
    {
        ui.ctx().copy_text(source.path(a).display().to_string());
    }
}
/// Shared exclusive mode choice; only the model stores the selected mode. Fixed → Warp or Re-Pitch
/// takes a detected tempo along in the same undo step ([`tempo::switch_tempo`]).
pub fn mode(
    ui: &mut Ui,
    ctx: &mut ViewCtx<'_>,
    clip: &Clip,
    a: &AudioClip,
    source: &Source,
    width: f32,
    icon: bool,
) {
    use komponist_ui::widgets::dropdown::{Dropdown, Item};
    let t = ctx.lang;
    let items = [
        Item::new(t.audio_clip_fixed()),
        Item::new(t.audio_clip_repitch()),
        Item::new(t.audio_clip_warp()),
    ];
    let mut selected = if a.warp_enabled() {
        2
    } else if a.time_mode == ClipTimeMode::RePitch {
        1
    } else {
        0
    };
    let detail = if icon {
        let project = ctx.project.as_ref();
        let ratio = format!("{:.2}", duration_ratio(a, project));
        let duration = t.audio_clip_duration_value(&ratio);
        let speed = match selected {
            2 => t.audio_clip_preserve_pitch().to_owned(),
            1 => factor(a, project, t),
            _ => t.audio_clip_original_speed().to_owned(),
        };
        format!("{duration} · {speed}")
    } else {
        t.audio_clip_mode_help().to_owned()
    };
    let mut widget = Dropdown::new(t.audio_clip_mode(), &mut selected, &items)
        .width(width)
        .tip(Tip::new(t.audio_clip_mode()).detail(&detail));
    if icon {
        widget = widget.icon(Icon::Gauge);
    } else {
        widget = widget.compact();
    }
    let response = ui.add(widget);
    if response.clicked() {
        response.request_focus();
    }
    komponist_ui::widgets::accesskit(&response, |node| node.set_description(detail.as_str()));
    if response.changed() {
        let detected = (selected != 0)
            .then(|| tempo::switch_tempo(a, ctx.project, source))
            .flatten();
        let action = match (selected, detected) {
            (n, Some(original_tempo)) => EditAction::SetAudioClipModeAndTempo {
                clip: clip.id,
                warp: n == 2,
                original_tempo,
            },
            (2, None) => EditAction::SetAudioClipWarp {
                clip: clip.id,
                enabled: true,
            },
            (n, None) => EditAction::SetAudioClipProp {
                clip: clip.id,
                prop: komponist_model::edits::AudioClipProp::TimeMode(if n == 0 {
                    ClipTimeMode::Fixed
                } else {
                    ClipTimeMode::RePitch
                }),
            },
        };
        ctx.send(Action::Edit(action));
    }
}
pub fn duration_ratio(a: &AudioClip, project: &Project) -> f64 {
    if a.warp_enabled() {
        a.original_tempo.bpm / project.tempo.bpm
    } else {
        1.0 / a.speed(project.tempo)
    }
}
/// Read-only duration factor with an explicit output/source accessible description.
pub fn duration(
    ui: &mut Ui,
    a: &AudioClip,
    project: &Project,
    t: komponist_i18n::Lang,
    keyed: bool,
) {
    let ratio = format!("{:.2}", duration_ratio(a, project));
    let name = t.audio_clip_duration_help(&ratio);
    let response = ui.label(
        egui::RichText::new(if keyed {
            t.audio_clip_duration_value(&ratio)
        } else {
            format!("{ratio}×")
        })
        .font(fonts::font_id(&typography::VALUE_S)),
    );
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &name));
    komponist_ui::widgets::accesskit(&response, |node| node.set_label(name));
    response.on_hover_text(t.audio_clip_duration_help(&ratio));
}
/// Ratio/pitch information computed from the actual playback mapping.
pub fn factor(a: &AudioClip, project: &Project, t: komponist_i18n::Lang) -> String {
    let ratio = a.speed(project.tempo);
    let signed = |v: f64| format!("{v:+.2}").replace('-', "−");
    t.audio_factor(
        format!("{}%", signed((ratio - 1.0) * 100.0)),
        signed(12.0 * ratio.log2()),
    )
}
/// The values and actions in the space left by the shared dock tabs.
pub fn show(
    ui: &mut Ui,
    rect: Rect,
    ctx: &mut ViewCtx<'_>,
    clip: &Clip,
    a: &AudioClip,
    source: &Source,
) {
    let first = ctx.dock_tools.unwrap_or(rect);
    if ctx.dock_tools.is_none() {
        px::fill(ui.painter(), rect, 0.0, color32(color::SURFACE_1));
    }
    let right = first.right() - space::SPACE_2;
    let actions = Rect::from_min_max(
        pos2(right - m::ACTIONS_W, first.top()),
        pos2(right, first.bottom()),
    );
    let values = Rect::from_min_max(
        first.min + vec2(space::SPACE_2, 0.0),
        pos2(actions.left() - space::SPACE_2, first.bottom()),
    );
    let mut row = ui.new_child(
        UiBuilder::new()
            .max_rect(values)
            .id_salt("audio-toolbar-values")
            .accessibility_role(egui::Role::Toolbar)
            .accessibility_label(ctx.lang.audio_waveform_controls())
            .layout(Layout::left_to_right(Align::Center)),
    );
    row.set_clip_rect(values.intersect(ui.clip_rect()));
    crate::views::group_bounds(&row, values);
    let show_bars = rect.width() >= m::BARS_MIN_DOCK_W
        && values.width() >= m::ESSENTIAL_W + m::BARS_W + space::SPACE_1;
    let fields_width = m::ESSENTIAL_W
        + if show_bars {
            m::BARS_W + space::SPACE_1
        } else {
            0.0
        };
    let suggestion = tempo::suggestion(a, source);
    let show_suggestion =
        tempo::toolbar_width(&row, ctx.lang, suggestion) + fields_width + space::SPACE_1
            <= values.width();
    egui::ScrollArea::horizontal()
        .scroll_source(egui::scroll_area::ScrollSource {
            mouse_wheel: !komponist_ui::widgets::number_field::wheel_over_control(ui.ctx()),
            ..Default::default()
        })
        .id_salt("audio-toolbar-scroll")
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
        .max_height(first.height())
        .show(&mut row, |ui| {
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = space::SPACE_1;
                ui.add_enabled_ui(source.file.is_some(), |ui| {
                    for (field, width) in [
                        (Field::Gain, m::GAIN_W),
                        (Field::FadeIn, m::FADE_W),
                        (Field::FadeOut, m::FADE_W),
                        (Field::SourceStart, m::SOURCE_W),
                    ] {
                        fields::number(ui, ctx, clip, a, field, width, true);
                    }
                    let (divider, _) = ui.allocate_exact_size(
                        vec2(space::SPACE_1, size::CONTROL_COMPACT),
                        Sense::hover(),
                    );
                    px::vline(
                        ui.painter(),
                        divider.center().x,
                        divider.y_range(),
                        color32(color::LINE_1),
                    );
                    mode(ui, ctx, clip, a, source, m::MODE_W, true);
                    fields::number(ui, ctx, clip, a, Field::Tempo, m::TEMPO_W, true);
                    if show_bars {
                        fields::number(ui, ctx, clip, a, Field::Bars, m::BARS_W, true);
                    }
                    if show_suggestion {
                        tempo::toolbar(ui, ctx, clip, source, suggestion);
                    }
                });
            });
        });
    let mut row = ui.new_child(
        UiBuilder::new()
            .max_rect(actions)
            .id_salt("audio-zoom")
            .layout(Layout::left_to_right(Align::Center)),
    );
    row.spacing_mut().item_spacing.x = space::SPACE_0_5;
    file_actions(&mut row, ctx, clip, a, source);
    for (icon, name, factor) in [
        (Icon::Minus, ctx.lang.audio_zoom_out(), 1.0 / m::ZOOM_STEP),
        (Icon::Plus, ctx.lang.audio_zoom_in(), m::ZOOM_STEP),
    ] {
        if row.add(Button::icon(icon, name).compact()).clicked() {
            ctx.ui.waveform.px_per_bar =
                (ctx.ui.waveform.px_per_bar * factor).clamp(m::PPB_MIN, m::PPB_MAX);
        }
    }
}
