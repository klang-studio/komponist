//! Read-only channel summary and jump to the selected mixer strip.

use egui::{Rangef, Rect, Ui, pos2, vec2};
use komponist_audio::AudioState;
use komponist_model::Track;
use komponist_model::format::{fmt_db, fmt_pan};
use komponist_tokens::{Icon, color, size, typography};
use komponist_ui::widgets::button::Button;

use super::{Meta, access_label, frame, label, metrics as m, place};
use crate::actions::{Action, SelectMode, SelectionChange, UiAction};
use crate::ui_state::{DockTab, SettingsSection};
use crate::views::ViewCtx;

pub(super) fn section(
    ui: &mut Ui,
    ctx: &mut ViewCtx<'_>,
    x: Rangef,
    y: &mut f32,
    track: Option<&Track>,
) {
    let lang = ctx.lang;
    let channel = track.map_or(ctx.project.master.as_ref(), |track| &track.channel);
    let level = fmt_db(channel.volume_db);
    let pan = fmt_pan(channel.pan);
    let summary = lang.inspector_mixer_summary(level, pan, channel.devices.len());
    frame(
        ui,
        x,
        y,
        lang.inspector_group_mixer(),
        Meta::None,
        |ui, col| {
            let row = col.take(m::MIXER_BUTTON);
            let button = Rect::from_min_size(
                pos2(row.right() - m::MIXER_BUTTON, row.top()),
                vec2(m::MIXER_BUTTON, m::MIXER_BUTTON),
            );
            let text = Rect::from_x_y_ranges(
                row.left()..=(button.left() - m::FIELD_COLUMN_GAP).max(row.left()),
                row.y_range(),
            );
            label(ui, text, &summary, &typography::SMALL, None, color::TEXT_2);
            access_label(ui, text, "mixer-summary", &summary);
            let show = place(ui, button, "show-mixer", |ui| {
                ui.add(
                    Button::icon(Icon::Mixer, lang.inspector_channel_show_in_mixer())
                        .compact()
                        .frameless(1)
                        .width(m::MIXER_BUTTON),
                )
            });
            if show.clicked() {
                let selection =
                    track.map_or(SelectionChange::Master, |track| SelectionChange::Tracks {
                        tracks: vec![track.id],
                        mode: SelectMode::Replace,
                    });
                ctx.send(Action::Ui(UiAction::Select(selection)));
                let layout = ctx.ui.layout;
                if !layout.mixer_view && !(layout.dock_open && layout.dock_tab == DockTab::Mixer) {
                    ctx.send(Action::Ui(UiAction::SetDockTab(DockTab::Mixer)));
                }
            }
        },
    );
}

pub(super) fn master_output(ui: &mut Ui, ctx: &mut ViewCtx<'_>, x: Rangef, y: &mut f32) {
    let lang = ctx.lang;
    let output = match ctx.engine.audio_state() {
        AudioState::Running { config, .. } if config.host != komponist_audio::HostKind::Null => {
            let device = config
                .device
                .as_deref()
                .unwrap_or_else(|| lang.settings_default_device());
            let ports: Vec<_> = config
                .jack_routes
                .playback
                .iter()
                .flatten()
                .map(String::as_str)
                .collect();
            let channels = if ports.is_empty() {
                lang.inspector_output_stereo().to_owned()
            } else {
                ports.join(" · ")
            };
            format!("{device} · {channels}")
        }
        _ => lang.transport_no_device().to_owned(),
    };
    frame(ui, x, y, lang.routing_output(), Meta::None, |ui, col| {
        let row = col.take(size::CONTROL);
        let name = lang.status_audio_settings(&output);
        let button = place(ui, row, "master-audio-settings", |ui| {
            ui.add(Button::new(&output).name(&name).width(row.width()))
        });
        if button.clicked() {
            ctx.send(Action::Ui(UiAction::OpenSettings(SettingsSection::Audio)));
        }
    });
}
