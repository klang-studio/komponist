//! Project time, content counts and audio information.

use egui::{Rangef, Ui};
use komponist_model::edits::ProjectProp;
use komponist_model::{Project, Tempo};
use komponist_ui::widgets::number_field::NumberField;

use super::{Col, Meta, field_grid, field_key, frame, model, place, read_only_field};
use crate::actions::{Action, EditAction};
use crate::views::ViewCtx;
use crate::views::gesture::send_gesture;

pub(super) fn section(
    ui: &mut Ui,
    ctx: &mut ViewCtx<'_>,
    project: &Project,
    x: Rangef,
    y: &mut f32,
) {
    let lang = ctx.lang;
    frame(
        ui,
        x,
        y,
        lang.inspector_group_time(),
        Meta::None,
        |ui, col| {
            let (key, field) = field_grid(col, 1)[0];
            let tempo = lang.inspector_project_tempo();
            field_key(ui, key, tempo);
            let mut bpm = project.tempo.bpm;
            let response = place(ui, field, "tempo", |ui| {
                ui.add(
                    NumberField::new(&mut bpm, tempo)
                        .unit(model::units::BPM)
                        .range(Tempo::MIN_BPM..=Tempo::MAX_BPM)
                        .step(1.0)
                        .decimals(2)
                        .default_value(Tempo::DEFAULT.bpm)
                        .width(field.width()),
                )
            });
            send_gesture(ctx, &response, "undo-tempo", || {
                Action::Edit(EditAction::SetProjectProp(ProjectProp::Tempo(Tempo {
                    bpm,
                })))
            });
            let bar = project.meter.ticks_per_bar();
            let bars = (project.song_end().0 + bar - 1) / bar;
            fields(
                ui,
                col,
                [
                    (
                        lang.inspector_project_meter(),
                        format!("{}/{}", project.meter.num, project.meter.den),
                        "",
                    ),
                    (
                        lang.inspector_clip_length(),
                        bars.to_string(),
                        lang.inspector_project_bars(),
                    ),
                ],
            );
        },
    );

    frame(
        ui,
        x,
        y,
        lang.inspector_group_contents(),
        Meta::None,
        |ui, col| {
            let buses = project.tracks.iter().filter(|track| track.is_bus()).count();
            let clips: usize = project.tracks.iter().map(|track| track.clips.len()).sum();
            fields(
                ui,
                col,
                [
                    (
                        lang.inspector_project_tracks(),
                        (project.tracks.len() - buses).to_string(),
                        "",
                    ),
                    (lang.routing_buses(), buses.to_string(), ""),
                    (lang.inspector_project_clips(), clips.to_string(), ""),
                ],
            );
        },
    );
    frame(
        ui,
        x,
        y,
        lang.inspector_group_audio(),
        Meta::None,
        |ui, col| {
            fields(
                ui,
                col,
                [(
                    lang.inspector_project_sample_rate(),
                    model::khz(ctx.engine.sample_rate()),
                    model::units::KHZ,
                )],
            );
        },
    );
}

fn fields<const N: usize>(ui: &mut Ui, col: &mut Col, values: [(&str, String, &str); N]) {
    for ((key, field), (name, value, unit)) in field_grid(col, N).into_iter().zip(values) {
        field_key(ui, key, name);
        read_only_field(ui, field, name, &value, unit);
    }
}
