//! Browser and desktop file drops, with grid placement, overlap preview and refusals.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use egui::{CursorIcon, Id, Rect, Stroke, Ui, pos2};
use komponist_model::{Project, Tick, TrackKind};
use komponist_tokens::egui_support::color32;
use komponist_tokens::{color, space};
use komponist_ui::widgets::metrics::timeline as m;
use komponist_ui::{px, tooltip};

use super::{Arrangement, geometry::Geometry, metrics};
use crate::actions::{Action, ProjectAction, UiAction};
use crate::audio_import::{AudioDrag, snap_tick};
use crate::midi_files::{MidiDrag, is_midi_file};
use crate::ui_state::StatusKind;
use crate::views::ViewCtx;

/// What the preview of a drag shows of its first file.
#[derive(Debug, Clone)]
enum Content {
    Audio(Box<komponist_model::AudioFile>),
    Midi(Arc<komponist_model::midi_file::MidiFile>),
}

impl Content {
    fn read(path: &Path) -> Option<Self> {
        if is_midi_file(path) {
            crate::midi_files::preview(path).map(Self::Midi)
        } else {
            let file = crate::audio_import::linked_file(path, None).ok()?;
            Some(Self::Audio(Box::new(file)))
        }
    }

    /// Length of the clip it becomes.
    fn length(&self, project: &Project) -> Tick {
        match self {
            Self::Audio(file) => Tick(
                project
                    .tempo_map()
                    .seconds_to_ticks(file.duration_secs())
                    .floor() as i64,
            ),
            Self::Midi(file) => crate::midi_files::file_length(file, project.meter),
        }
    }
}

/// Native drags and MIDI files have paths only; read their preview data off the UI thread.
#[derive(Debug, Default)]
pub(super) struct HoverFile {
    path: Option<PathBuf>,
    file: Option<Content>,
    pending: Option<std::sync::mpsc::Receiver<Option<Content>>>,
}

impl HoverFile {
    fn get(&mut self, path: &Path, ctx: &egui::Context) -> Option<&Content> {
        if self.path.as_deref() != Some(path) {
            self.path = Some(path.to_path_buf());
            self.file = None;
            let (tx, rx) = std::sync::mpsc::channel();
            let path = path.to_path_buf();
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                let _ = tx.send(Content::read(&path));
                ctx.request_repaint();
            });
            self.pending = Some(rx);
        }
        if let Some(file) = self.pending.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.file = file;
            self.pending = None;
        }
        self.file.as_ref()
    }
}

/// Files dragged over the arrangement: all audio or all MIDI.
struct Dragged {
    paths: Vec<PathBuf>,
    name: String,
    midi: bool,
    /// Known without reading the file.
    content: Option<Content>,
}

impl Dragged {
    /// The drag from the browser or the desktop. Of a mixed desktop drag only the audio files
    /// count: the two kinds go on different tracks.
    fn find(ui: &Ui) -> Option<Self> {
        if let Some(drag) = egui::DragAndDrop::payload::<AudioDrag>(ui.ctx()) {
            let content = drag.files.first().cloned();
            return Some(Self {
                paths: drag.paths.clone(),
                name: drag.name.clone(),
                midi: false,
                content: content.map(|file| Content::Audio(Box::new(file))),
            });
        }
        if let Some(drag) = egui::DragAndDrop::payload::<MidiDrag>(ui.ctx()) {
            return Some(Self {
                paths: vec![drag.path.clone()],
                name: drag.name.clone(),
                midi: true,
                content: None,
            });
        }
        let files: Vec<PathBuf> = ui.input(|i| {
            if i.raw.dropped_files.is_empty() {
                let hovered = i.raw.hovered_files.iter();
                hovered.filter_map(|f| f.path.clone()).collect()
            } else {
                let dropped = i.raw.dropped_files.iter();
                dropped.map(|f| f.path().to_path_buf()).collect()
            }
        });
        let of_kind = |is_kind: fn(&Path) -> bool| -> Vec<PathBuf> {
            files.iter().filter(|p| is_kind(p)).cloned().collect()
        };
        let audio = of_kind(crate::dialogs::file::is_audio_file);
        let midi = audio.is_empty();
        let paths = if midi { of_kind(is_midi_file) } else { audio };
        let first = paths.first()?;
        Some(Self {
            name: first
                .file_name()
                .unwrap_or(first.as_os_str())
                .to_string_lossy()
                .into_owned(),
            midi,
            content: None,
            paths,
        })
    }
}

impl Arrangement {
    pub(super) fn drop_files(
        &mut self,
        ui: &mut Ui,
        ctx: &mut ViewCtx<'_>,
        project: &Project,
        g: &Geometry,
    ) {
        let Some(dragged) = Dragged::find(ui) else {
            return;
        };
        let paths = &dragged.paths;
        if paths.is_empty() {
            return;
        }
        let Some(pos) = ui.input(|i| i.pointer.hover_pos()) else {
            return;
        };
        if !g.tracks.contains(pos) {
            return;
        }
        let row = g.row_at(pos.y);
        let track = row.and_then(|i| project.tracks.get(i));
        let target = track.map(|t| t.id);
        let empty = g.new_track();
        if target.is_none() && !(empty.is_positive() && empty.contains(pos)) {
            return;
        }
        let released = ui.input(|i| i.pointer.any_released() || !i.raw.dropped_files.is_empty());
        let wanted = if dragged.midi {
            TrackKind::Midi
        } else {
            TrackKind::Audio
        };
        if let Some(track) = track
            && track.kind != wanted
        {
            let reason = if track.is_bus() {
                ctx.lang.routing_no_clips()
            } else if dragged.midi {
                ctx.lang.status_drop_refused_audio()
            } else {
                ctx.lang.status_drop_refused_midi()
            };
            ui.ctx().set_cursor_icon(CursorIcon::NotAllowed);
            if let Some(row) = g.row_at(pos.y) {
                let rect = g
                    .lane(row)
                    .intersect(g.row_clip(row))
                    .intersect(ui.clip_rect());
                let painter = ui.painter().with_clip_rect(rect);
                let mut x = rect.left() - rect.height();
                while x < rect.right() {
                    painter.line_segment(
                        [pos2(x, rect.bottom()), pos2(x + rect.height(), rect.top())],
                        Stroke::new(
                            metrics::AUDIO_DROP_HATCH_WIDTH,
                            komponist_ui::widgets::problem::background(),
                        ),
                    );
                    x += space::SPACE_2;
                }
                tooltip::show_value(
                    ui.ctx(),
                    Id::unique("file_drop_refused"),
                    rect,
                    tooltip::Placement::Above,
                    reason,
                );
            }
            if released {
                egui::DragAndDrop::clear_payload(ui.ctx());
                ui.input_mut(|i| i.raw.dropped_files.clear());
                ctx.send(Action::Ui(UiAction::ShowStatus {
                    text: reason.to_owned(),
                    kind: StatusKind::Problem,
                }));
            }
            return;
        }
        let raw = if pos.x < g.lane_x.min {
            Tick::ZERO
        } else {
            Tick(g.tick_at(pos.x).round().max(0.0) as i64)
        };
        let content = match &dragged.content {
            Some(content) => Some(content),
            None => self.hover_file.get(&paths[0], ui.ctx()),
        };
        // A MIDI file may bring its meter along: the clip lands on the bars it then has.
        let meter = match content {
            Some(Content::Midi(file)) => crate::midi_files::meter_after(project, file),
            _ => project.meter,
        };
        let at = if ctx.ui.arrangement.snap {
            snap_tick(raw, ctx.ui.arrangement.grid.ticks(meter), false)
        } else {
            raw
        };
        let at = if target.is_none() && paths.len() > 1 {
            Tick::ZERO
        } else {
            at
        };
        let length = content
            .map(|content| content.length(project))
            .unwrap_or(Tick(project.meter.ticks_per_bar()));
        let y = row.map(|i| g.rows[i].y).unwrap_or_else(|| {
            let top = empty.top();
            egui::Rangef::new(
                top,
                (top + komponist_tokens::size::track::DEFAULT).min(empty.bottom()),
            )
        });
        let canvas = g.lanes().intersect(g.flow);
        let rect = Rect::from_x_y_ranges(g.axis.x(at)..=g.axis.x(at + length), y).intersect(canvas);
        let painter = ui
            .painter()
            .with_clip_rect(canvas.intersect(ui.clip_rect()));
        px::fill(&painter, rect, 0.0, color32(color::ACCENT_SURFACE));
        px::dashed_border(
            &painter,
            rect,
            color32(color::ACCENT),
            metrics::AUDIO_DROP_DASH,
        );
        let style = komponist_tokens::typography::UI;
        let galley = crate::views::elided_galley(
            ui,
            &dragged.name,
            komponist_ui::fonts::font_id(&style),
            style.line_height,
            (rect.width() - 2.0 * m::CLIP_HEAD_PAD_X).max(0.0),
        );
        painter.with_clip_rect(rect).galley(
            rect.min + egui::vec2(m::CLIP_HEAD_PAD_X, m::CLIP_INSET_Y),
            galley,
            color32(color::TEXT_1),
        );
        // Audio clips cut what they cover; MIDI clips lie on top of each other.
        let overlap = !dragged.midi
            && track.is_some_and(|track| {
                track
                    .clips
                    .iter()
                    .any(|clip| clip.start < at + length && clip.end() > at)
            });
        if let Some(track) = track {
            for clip in track.clips.iter().filter(|_| overlap) {
                let start = clip.start.max(at);
                let end = clip.end().min(at + length);
                if end > start {
                    let cut = Rect::from_x_y_ranges(g.axis.x(start)..=g.axis.x(end), y)
                        .intersect(g.lanes());
                    px::fill(
                        &painter,
                        cut,
                        0.0,
                        color32(color::ACCENT).gamma_multiply(m::CUT_SHADE_ALPHA),
                    );
                    px::vline(&painter, cut.left(), cut.y_range(), color32(color::ACCENT));
                }
            }
        } else {
            px::inner_border(
                ui.painter(),
                Rect::from_x_y_ranges(
                    g.header_x,
                    egui::Rangef::new(
                        y.min,
                        (y.min + komponist_tokens::size::track::DEFAULT)
                            .min(g.new_track().bottom()),
                    ),
                ),
                color32(color::ACCENT),
            );
        }
        if overlap {
            tooltip::show_value(
                ui.ctx(),
                Id::unique("file_drop_overlap"),
                rect,
                tooltip::Placement::Above,
                ctx.lang.audio_clip_cuts_below(),
            );
        }
        if released {
            egui::DragAndDrop::clear_payload(ui.ctx());
            ui.input_mut(|i| i.raw.dropped_files.clear());
            let paths = dragged.paths;
            ctx.send(Action::Project(if dragged.midi {
                ProjectAction::ImportMidiPaths { paths, target, at }
            } else {
                ProjectAction::ImportAudioPaths { paths, target, at }
            }));
        }
    }
}
