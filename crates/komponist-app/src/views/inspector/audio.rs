//! Audio clip and linked-file inspector sections (approved audio proposal §4).
use super::{Col, Meta, field_grid, field_key, frame, label, metrics, place};
use crate::views::{
    ViewCtx,
    audio_editor::{
        fields::{self, Field},
        source::Source,
        tempo, toolbar,
    },
};
use egui::{Rangef, Rect, Ui, vec2};
use komponist_model::{AudioClip, Clip, ClipContent, ClipId, Project};
use komponist_tokens::{color, size, typography};

pub(super) fn fields(
    ui: &mut Ui,
    ctx: &mut ViewCtx<'_>,
    project: &Project,
    col: &mut Col,
    clip: &Clip,
    a: &AudioClip,
    source: &Source,
) {
    let available = source.file.is_some();
    let mut cells = field_grid(col, 10);
    // The tempo suggestion gets a row of its own below „Modus · Originaltempo“; the last row of
    // fields moves down by it (owner decision Q4).
    // One read of the analysis state per frame: the row and the room it takes agree.
    let suggestion = tempo::suggestion(a, source);
    let row = tempo::inspector_row_height(suggestion).map(|height| {
        let top = cells[7].1.bottom() + metrics::FIELD_GAP;
        let shift = height + metrics::FIELD_GAP;
        for (key, field) in &mut cells[8..] {
            *key = key.translate(vec2(0.0, shift));
            *field = field.translate(vec2(0.0, shift));
        }
        col.y += shift;
        Rect::from_x_y_ranges(col.left..=col.right, top..=top + height)
    });
    super::clip::position_fields(ui, ctx, project, &cells, clip);
    let number = |ui: &mut Ui, ctx: &mut ViewCtx<'_>, index: usize, kind: Field| {
        let (key, field) = cells[index];
        field_key(ui, key, kind.label(ctx.lang));
        place(ui, field, kind, |ui| {
            ui.add_enabled_ui(available, |ui| {
                fields::number(ui, ctx, clip, a, kind, field.width(), false)
            })
            .inner
        });
    };
    for (index, kind) in [
        (2, Field::SourceStart),
        (3, Field::Gain),
        (4, Field::FadeIn),
        (5, Field::FadeOut),
    ] {
        number(ui, ctx, index, kind);
    }
    let (key, field) = cells[6];
    field_key(ui, key, ctx.lang.audio_clip_mode());
    place(ui, field, "audio-mode", |ui| {
        ui.add_enabled_ui(available, |ui| {
            toolbar::mode(ui, ctx, clip, a, source, field.width(), false)
        });
    });
    number(ui, ctx, 7, Field::Tempo);
    if let Some(rect) = row {
        tempo::inspector_row(ui, rect, ctx, clip, source, suggestion);
    }
    number(ui, ctx, 8, Field::Bars);
    let (key, field) = cells[9];
    field_key(ui, key, ctx.lang.audio_clip_duration());
    place(ui, field, "audio-duration", |ui| {
        toolbar::duration(ui, a, project, ctx.lang, false);
    });
    if a.warp_enabled() {
        let r = col.take(typography::VALUE_XS.line_height);
        label(
            ui,
            r,
            ctx.lang.audio_clip_preserve_pitch(),
            &typography::VALUE_XS,
            None,
            color::TEXT_3,
        );
    } else if a.time_mode == komponist_model::ClipTimeMode::RePitch {
        let r = col.take(typography::VALUE_XS.line_height);
        label(
            ui,
            r,
            &toolbar::factor(a, project, ctx.lang),
            &typography::VALUE_XS,
            None,
            color::TEXT_3,
        );
    }
}
pub(super) fn file_section(
    ui: &mut Ui,
    ctx: &mut ViewCtx<'_>,
    project: &Project,
    x: Rangef,
    y: &mut f32,
    id: ClipId,
    source: &mut Source,
) {
    let Some((_, clip)) = project.find_clip(id) else {
        return;
    };
    let ClipContent::Audio(a) = &clip.content else {
        return;
    };
    source.refresh(a, ctx, ui.ctx());
    let path = source.path(a);
    let provisional = ctx
        .provisional_recordings
        .filter(|dir| path.starts_with(dir));
    let state = if source.file.is_none() {
        ctx.lang.audio_clip_missing_short()
    } else if provisional.is_some() {
        ctx.lang.audio_file_provisional()
    } else if ctx.project_dir.is_some_and(|dir| path.starts_with(dir)) {
        ctx.lang.audio_file_in_project()
    } else {
        ctx.lang.audio_file_external()
    };
    frame(
        ui,
        x,
        y,
        ctx.lang.audio_file(),
        Meta::Text(state),
        |ui, col| {
            let r = col.take(typography::VALUE_XS.line_height * 2.0);
            let text = path.display().to_string();
            let ink = komponist_tokens::egui_support::color32(color::TEXT_3);
            let mut job = egui::text::LayoutJob::single_section(
                text.clone(),
                egui::text::TextFormat {
                    font_id: komponist_ui::fonts::font_id(&typography::VALUE_XS),
                    line_height: Some(typography::VALUE_XS.line_height),
                    color: ink,
                    ..Default::default()
                },
            );
            job.wrap = egui::text::TextWrapping {
                max_width: r.width(),
                max_rows: 2,
                break_anywhere: true,
                overflow_character: Some('…'),
            };
            let galley = ui.painter().layout_job(job);
            ui.painter().galley(r.min, galley, ink);
            let response = ui.interact(
                r,
                ui.scope_id().with("audio-file-path"),
                egui::Sense::hover(),
            );
            let name = ctx.lang.audio_file_path();
            response.widget_info(|| {
                let mut info = egui::WidgetInfo::labeled(egui::Role::Label, true, name);
                info.current_text_value = Some(text.clone());
                info
            });
            komponist_ui::widgets::accesskit(&response, |node| node.set_label(name));
            if let Some(folder) = provisional {
                response.on_hover_text(format!(
                    "{}\n{}",
                    text,
                    ctx.lang.audio_file_provisional_note(folder.display())
                ));
            } else {
                response.on_hover_text(&text);
            }
            let r = col.take(typography::SMALL.line_height * 2.0);
            label(
                ui,
                r,
                &source.metadata(a, ctx.lang),
                &typography::SMALL,
                None,
                color::TEXT_3,
            );
            let r = col.take(size::CONTROL);
            place(ui, r, "audio-file-actions", |ui| {
                ui.horizontal(|ui| {
                    toolbar::file_actions(ui, ctx, clip, a, source);
                    if ui
                        .add(
                            komponist_ui::widgets::button::Button::new(
                                ctx.lang.audio_file_replace(),
                            )
                            .small(),
                        )
                        .clicked()
                    {
                        ctx.send(crate::Action::Project(
                            crate::actions::ProjectAction::ReplaceAudio(id),
                        ));
                    }
                });
            });
        },
    );
}
