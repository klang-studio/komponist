//! The Files footer and its playback state, separate from the song transport.

use std::path::PathBuf;
use std::time::Duration;

use egui::{Align, Id, Layout, Rect, Response, Role, Sense, Ui, UiBuilder, WidgetInfo, vec2};
use komponist_audiofile::PeakState;
use komponist_engine::Command;
use komponist_engine::file_preview::{FilePreview, FilePreviewStatus};
use komponist_model::AudioFile;
use komponist_session::engine_sync::EngineSync;
use komponist_tokens::egui_support::color32;
use komponist_tokens::{Icon, color, radius, size, space, typography};
use komponist_ui::widgets::button::{self, Appearance, Button};
use komponist_ui::{focus, fonts, icons, px, state};

use super::metrics;
use crate::actions::{Action, UiAction};
use crate::views::ViewCtx;

const REPAINT: Duration = Duration::from_millis(32);

#[derive(Default)]
pub(crate) struct Preview {
    path: Option<PathBuf>,
    status: Option<FilePreviewStatus>,
    worker_failed: bool,
    attached: bool,
}

impl Preview {
    pub(crate) fn audition(
        &mut self,
        engine: &mut EngineSync,
        path: PathBuf,
        file: Option<AudioFile>,
        project_dir: Option<PathBuf>,
        toggle: bool,
    ) {
        let same = self.path.as_ref() == Some(&path);
        if toggle && same && self.active() {
            self.stop(engine);
            return;
        }
        self.stop(engine);
        self.path = Some(path.clone());
        let resolve = move || {
            file.and_then(|link| link.resolve(project_dir.as_deref()))
                .unwrap_or(path)
        };
        match FilePreview::start(resolve, engine.sample_rate()) {
            Ok((preview, status)) => {
                self.status = Some(status);
                self.worker_failed = false;
                self.attached = true;
                engine.send(Command::SetFilePreview(Some(preview)));
            }
            Err(error) => {
                log::warn!("Could not start file preview worker: {error}");
                self.status = None;
                self.worker_failed = true;
            }
        }
    }

    fn active(&self) -> bool {
        self.status.as_ref().is_some_and(FilePreviewStatus::active)
    }

    pub(crate) fn stop(&mut self, engine: &mut EngineSync) {
        if let Some(status) = &self.status {
            status.stop();
        }
        if std::mem::take(&mut self.attached) {
            engine.send(Command::SetFilePreview(None));
        }
    }
}

fn row_focus_id() -> Id {
    Id::unique("files-preview-row-focus")
}

pub(super) fn remember_focused_row(response: &Response) {
    response
        .ctx
        .data_mut(|data| data.insert_temp(row_focus_id(), response.id));
}

pub(crate) fn row_focused(ctx: &egui::Context) -> bool {
    ctx.memory(|memory| memory.focused())
        .is_some_and(|id| ctx.data(|data| data.get_temp::<Id>(row_focus_id())) == Some(id))
}

pub(super) fn footer(ui: &mut Ui, ctx: &mut ViewCtx<'_>, rect: Rect) {
    if !ui.is_rect_visible(rect) {
        return;
    }
    let lang = ctx.lang;
    px::hline(
        ui.painter(),
        rect.x_range(),
        rect.top(),
        color32(color::LINE_1),
    );
    let mut child = ui.new_child(
        UiBuilder::new()
            .id_salt("files-preview")
            .max_rect(rect.shrink2(vec2(metrics::TOP_PAD, 0.0)))
            .layout(Layout::left_to_right(Align::Center)),
    );
    child.set_clip_rect(child.max_rect().intersect(ui.clip_rect()));

    let active = ctx.file_preview.is_some_and(Preview::active);
    if stop_button(&mut child, lang.browser_preview_stop(), active) {
        ctx.send(Action::Ui(UiAction::StopFilePreview));
    }
    let active_auto = !ctx.ui.browser.manual_file_preview;
    child.with_layout(Layout::right_to_left(Align::Center), |ui| {
        if ui
            .add(Button::icon(Icon::Volume2, lang.browser_preview_auto()).on(active_auto))
            .clicked()
        {
            ctx.ui.browser.manual_file_preview = active_auto;
        }

        let preview = ctx.file_preview;
        let status = preview.and_then(|preview| preview.status.as_ref());
        if active {
            ui.ctx().request_repaint_after(REPAINT);
        }
        let failed = preview.is_some_and(|preview| preview.worker_failed)
            || status.is_some_and(FilePreviewStatus::failed);
        if failed {
            let label = lang.browser_preview_failed();
            let (rect, response) =
                ui.allocate_exact_size(vec2(size::CONTROL, size::CONTROL), Sense::hover());
            icons::paint(
                ui,
                rect,
                Icon::TriangleExclamationPoint,
                color32(color::STATE_WARNING),
            );
            response.widget_info(|| WidgetInfo::labeled(Role::Label, true, label));
            komponist_ui::widgets::tooltip::Tip::new(label).attach(&response);
            return;
        }

        let seconds = status.map_or(0.0, FilePreviewStatus::position);
        let tenths = (seconds * 10.0).floor() as u64;
        let time = format!("{}:{:02}.{}", tenths / 600, tenths / 10 % 60, tenths % 10);
        let label = lang.browser_preview_position(&time);
        let response =
            ui.label(fonts::rich_text(&time, &typography::SMALL).color(color32(color::TEXT_3)));
        response.widget_info(|| WidgetInfo::labeled(Role::Label, true, &label));
        if let Some(source) = status.and_then(FilePreviewStatus::source) {
            let peaks = match source.peaks_state() {
                PeakState::Idle => {
                    let ctx = ui.ctx().clone();
                    source.request_peaks(move || ctx.request_repaint())
                }
                state => state,
            };
            let width = ui.available_width();
            let step = space::SPACE_0_5;
            if let PeakState::Ready(ref peaks) = peaks
                && width >= step
            {
                let (wave, response) =
                    ui.allocate_exact_size(vec2(width, size::CONTROL), Sense::hover());
                response.widget_info(|| {
                    WidgetInfo::labeled(Role::Image, true, lang.browser_preview_waveform())
                });
                let columns = (width / step).floor() as usize;
                let position = (seconds / source.info().duration_secs()).clamp(0.0, 1.0) as f32;
                let cutoff = wave.left() + wave.width() * position;
                let left = peaks.query(0, 0, peaks.frames(), columns).columns;
                let right = (peaks.channels() > 1)
                    .then(|| peaks.query(1, 0, peaks.frames(), columns).columns);
                for (i, peak) in left.into_iter().enumerate() {
                    let x = wave.left() + i as f32 * step;
                    let amplitude = right.as_ref().map_or_else(
                        || peak.abs_max(),
                        |right| peak.abs_max().max(right[i].abs_max()),
                    );
                    let amplitude = amplitude.min(1.0) * wave.height() / 2.0;
                    let y = wave.center().y;
                    let ink = if x < cutoff {
                        color::ACCENT
                    } else {
                        color::TEXT_4
                    };
                    px::vline(
                        ui.painter(),
                        x,
                        (y - amplitude)..=(y + amplitude),
                        color32(ink),
                    );
                }
                px::vline(ui.painter(), cutoff, wave.y_range(), color32(color::ACCENT));
            } else if matches!(peaks, PeakState::Pending) {
                ui.ctx().request_repaint_after(REPAINT);
            }
        }
    });
}

fn stop_button(ui: &mut Ui, label: &str, enabled: bool) -> bool {
    let (rect, response) = ui
        .add_enabled_ui(enabled, |ui| {
            ui.allocate_exact_size(vec2(size::CONTROL, size::CONTROL), Sense::click())
        })
        .inner;
    let look = button::look(
        Appearance {
            icon: true,
            ..Default::default()
        },
        state::State::of(ui, &response),
    );
    if let Some(fill) = look.fill {
        px::fill(ui.painter(), rect, radius::M, fill);
    }
    let square = crate::metrics::transport::STOP_SQUARE;
    icons::paint_stop(
        ui.painter(),
        Rect::from_center_size(rect.center(), vec2(square, square)),
        look.text,
    );
    if look.focus_ring {
        focus::paint_ring(ui.painter(), rect, radius::M);
    }
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, label));
    komponist_ui::widgets::tooltip::Tip::new(label).attach(&response);
    response.clicked()
}
