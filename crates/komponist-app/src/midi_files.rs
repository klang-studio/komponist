//! Import and export of Standard MIDI Files (#743). The conversion lives in
//! [`komponist_model::midi_file`] and [`komponist_session::midi_export`].

use std::path::{Path, PathBuf};
use std::sync::Arc;

use komponist_model::edits::{self, NewClip, NewClipContent, NewTrack, ProjectProp};
use komponist_model::midi_file::{MAX_EVENTS, MAX_FILE_BYTES, MAX_PARTS, MidiFile, MidiFileError};
use komponist_model::{ClipId, MAX_DOC_TICK, Meter, Project, Tick, TrackId, TrackKind};
use komponist_session::midi_export::{MidiExportError, MidiScope, midi_bytes};
use komponist_session::project_io::write_atomic;

use crate::actions::{Action, ProjectAction, SelectMode, SelectionChange, UiAction};
use crate::app::App;
use crate::audio_import::snap_tick;
use crate::dialogs::file::Purpose;
use crate::ui_state::StatusKind;

/// Extension of an exported file.
pub const EXTENSION: &str = "mid";

/// A `.mid` or `.midi` file by name.
pub fn is_midi_file(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case(EXTENSION) || e.eq_ignore_ascii_case("midi"))
}

/// A MIDI file dragged from the browser.
#[derive(Debug, Clone)]
pub struct MidiDrag {
    /// The file.
    pub path: PathBuf,
    /// Shown at the pointer.
    pub name: String,
}

/// Why a file was not imported.
enum ImportError {
    Io(std::io::Error),
    File(MidiFileError),
}

/// What the files of one import may hold together: as much as a single file.
struct Budget {
    bytes: usize,
    parts: usize,
    events: usize,
}

impl Budget {
    fn new() -> Self {
        Self {
            bytes: MAX_FILE_BYTES,
            parts: MAX_PARTS,
            events: MAX_EVENTS,
        }
    }

    fn read(&mut self, path: &Path) -> Result<MidiFile, ImportError> {
        use std::io::Read as _;
        let too_large = || ImportError::File(MidiFileError::TooLarge);
        // One byte more than allowed, so a larger file fails without being read as a whole.
        let mut bytes = Vec::new();
        std::fs::File::open(path)
            .and_then(|file| file.take(self.bytes as u64 + 1).read_to_end(&mut bytes))
            .map_err(ImportError::Io)?;
        self.bytes = self.bytes.checked_sub(bytes.len()).ok_or_else(too_large)?;
        let file = MidiFile::parse(&bytes).map_err(ImportError::File)?;
        let (parts, events) = (file.parts.len(), file.events());
        self.parts = self.parts.checked_sub(parts).ok_or_else(too_large)?;
        self.events = self.events.checked_sub(events).ok_or_else(too_large)?;
        Ok(file)
    }
}

/// The file at `path` for the preview of a drag, if it can be imported.
pub(crate) fn preview(path: &Path) -> Option<Arc<MidiFile>> {
    Budget::new().read(path).ok().map(Arc::new)
}

/// Whether an import takes tempo and meter of its file: only without clips, because everything
/// already there depends on them.
fn adopts(project: &Project) -> bool {
    project.tracks.iter().all(|track| track.clips.is_empty())
}

/// The meter of `project` after an import that starts with `file`; its bars are the drop grid.
pub(crate) fn meter_after(project: &Project, file: &MidiFile) -> Meter {
    file.meter
        .filter(|_| adopts(project))
        .unwrap_or(project.meter)
}

/// Clip length of content that ends at `end`: whole bars.
fn clip_length(end: Tick, meter: Meter) -> Tick {
    snap_tick(end.max(Tick(1)), Tick(meter.ticks_per_bar()), true).min(MAX_DOC_TICK)
}

/// Length of the longest clip the import of `file` makes in a project with `meter`.
pub(crate) fn file_length(file: &MidiFile, meter: Meter) -> Tick {
    let end = file.parts.iter().map(|part| part.end).max();
    clip_length(end.unwrap_or_default(), file.meter.unwrap_or(meter))
}

impl App {
    pub(crate) fn open_midi_import(&mut self) {
        self.open_import(Purpose::ImportMidi, TrackKind::Midi);
    }

    /// Imports `paths` as one undo step: a clip per part, the first on `target`, the others on
    /// new tracks below it. Without `target` every part gets a new track. A project without clips
    /// takes tempo and meter of the first file. The caller has put `at` on the grid.
    pub(crate) fn import_midi_paths(
        &mut self,
        paths: &[PathBuf],
        target: Option<TrackId>,
        at: Tick,
    ) {
        if paths.is_empty() {
            return;
        }
        if let Some(track) = target.and_then(|id| self.project().track(id))
            && track.kind != TrackKind::Midi
        {
            let text = if track.is_bus() {
                self.lang.routing_no_clips()
            } else {
                self.lang.status_drop_refused_audio()
            };
            self.set_status(text, StatusKind::Problem);
            return;
        }
        // The new tracks play the default instrument; right after the start it may still load.
        if self.defer_startup_track_action(Action::Project(ProjectAction::ImportMidiPaths {
            paths: paths.to_vec(),
            target,
            at,
        })) {
            return;
        }
        let mut files = Vec::new();
        let mut budget = Budget::new();
        let at = at.max(Tick::ZERO);
        let mut start = at;
        for path in paths {
            let read = budget.read(path).and_then(|file| {
                let length = file_length(&file, self.project().meter);
                if start + length > MAX_DOC_TICK {
                    return Err(ImportError::File(MidiFileError::TooLong));
                }
                if target.is_some() {
                    start += length;
                }
                Ok(file)
            });
            match read {
                Ok(file) => files.push((path, file)),
                Err(error) => {
                    let why = self.midi_import_error(error);
                    self.set_status(
                        self.lang.status_midi_import_failed(path.display(), why),
                        StatusKind::Problem,
                    );
                    return;
                }
            }
        }

        let t = self.lang;
        let instrument = self.default_instrument();
        let adopt = adopts(self.project());
        let first = &files[0].1;
        let (tempo, meter) = (first.tempo, first.meter);
        let changes = files.iter().any(|(_, file)| file.changes);
        let made = self.apply_with("undo-import-midi", |p| {
            let mut p = p.clone();
            if adopt {
                if let Some(tempo) = tempo {
                    p = edits::set_project_prop(&p, ProjectProp::Tempo(tempo))?;
                }
                if let Some(meter) = meter {
                    p = edits::set_project_prop(&p, ProjectProp::Meter(meter))?;
                }
            }
            let mut at = at;
            let mut below = target.and_then(|id| p.track_index(id)).map(|i| i + 1);
            let mut clips: Vec<ClipId> = Vec::new();
            for (path, file) in &files {
                let stem = path.file_stem().unwrap_or_default().to_string_lossy();
                let length = file_length(file, p.meter);
                for (index, part) in file.parts.iter().enumerate() {
                    let base = part.name.as_deref().unwrap_or(&stem);
                    let name = match part.channel {
                        Some(channel) => t.midi_import_channel(base, u32::from(channel) + 1),
                        None => base.to_owned(),
                    };
                    let track = match target.filter(|_| index == 0) {
                        Some(track) => track,
                        None => {
                            let spec = NewTrack {
                                name: Some(edits::unique_track_name(&p, &name)),
                                hue: None,
                                instrument: instrument.clone(),
                                index: below,
                                arm_exclusive: false,
                            };
                            let (next, id) = edits::add_track(&p, spec)?;
                            p = next;
                            below = below.map(|index| index + 1);
                            id
                        }
                    };
                    let (next, clip) = edits::add_clip(
                        &p,
                        track,
                        NewClip {
                            start: at,
                            length: clip_length(part.end, file.meter.unwrap_or(p.meter)),
                            name,
                            content: NewClipContent::Midi {
                                notes: part.notes.clone(),
                                take_name: String::new(),
                            },
                        },
                    )?;
                    p = edits::set_take_controllers(&next, clip, part.controllers.clone())?;
                    clips.push(clip);
                }
                if target.is_some() {
                    at += length;
                }
            }
            Ok((p, clips))
        });
        let Some(clips) = made else {
            return;
        };
        let mut text = vec![t.status_midi_imported(clips.len())];
        let project = self.project();
        if adopt && (tempo.is_some() || meter.is_some()) {
            text.push(t.status_midi_file_tempo().to_owned());
        } else if tempo.is_some_and(|tempo| tempo != project.tempo)
            || meter.is_some_and(|meter| meter != project.meter)
        {
            text.push(t.status_midi_project_tempo().to_owned());
        }
        if changes {
            text.push(t.status_midi_changes_dropped().to_owned());
        }
        self.dispatch(Action::Ui(UiAction::Select(SelectionChange::Clips {
            clips,
            mode: SelectMode::Replace,
        })));
        self.set_status(text.join(" · "), StatusKind::Success);
    }

    fn midi_import_error(&self, error: ImportError) -> String {
        let t = self.lang;
        match error {
            ImportError::Io(error) => error.to_string(),
            ImportError::File(error) => match error {
                MidiFileError::Invalid => t.midi_error_invalid(),
                MidiFileError::Sequences => t.midi_error_sequences(),
                MidiFileError::Timecode => t.midi_error_timecode(),
                MidiFileError::Empty => t.midi_error_empty(),
                MidiFileError::TooLarge => t.midi_error_too_large(),
                MidiFileError::TooLong => t.midi_error_too_long(),
            }
            .to_owned(),
        }
    }

    /// Asks where to save the MIDI file, unless there is nothing to write.
    pub(crate) fn open_midi_export(&mut self, scope: MidiScope) {
        if self.ui.dialog.is_some() || self.dialogs.overlay.is_some() {
            return;
        }
        if let Err(error) = midi_bytes(self.project(), &scope) {
            self.midi_export_failed(error);
            return;
        }
        self.shell.midi_export = Some(scope);
        self.open_file_browser(Purpose::ExportMidi);
    }

    /// The file name the export suggests, without what a file name must not hold.
    pub(crate) fn midi_export_name(&self) -> String {
        let scope = self.shell.midi_export.as_ref();
        let name = scope.unwrap_or(&MidiScope::Project).name(self.project());
        let name = name.replace(|c: char| c.is_control() || r#"/\:*?"<>|"#.contains(c), "-");
        format!("{}.{EXTENSION}", name.trim())
    }

    pub(crate) fn midi_export_chosen(&mut self, path: &Path) {
        let Some(scope) = self.shell.midi_export.take() else {
            return;
        };
        let bytes = match midi_bytes(self.project(), &scope) {
            Ok(bytes) => bytes,
            Err(error) => return self.midi_export_failed(error),
        };
        match write_atomic(path, &bytes, false) {
            Ok(not_durable) => {
                let file = path.file_name().unwrap_or_default().to_string_lossy();
                let mut text = self.lang.status_midi_exported(file);
                let mut kind = StatusKind::Success;
                if let Some(error) = not_durable {
                    eprintln!("komponist: MIDI file not flushed to disk: {error}");
                    text = format!("{text} · {}", self.lang.project_save_not_durable());
                    kind = StatusKind::Problem;
                }
                let folder = path.parent().map(Path::to_path_buf).unwrap_or_default();
                self.post_status(
                    text,
                    kind,
                    Some((
                        self.lang.export_show_in_folder().to_owned(),
                        Box::new(Action::Project(ProjectAction::ShowInFolder(folder))),
                    )),
                    None,
                );
            }
            Err(error) => {
                self.set_status(self.lang.export_failed(error), StatusKind::Problem);
            }
        }
    }

    fn midi_export_failed(&mut self, error: MidiExportError) {
        let text = match error {
            MidiExportError::Empty => self.lang.status_midi_export_empty().to_owned(),
            MidiExportError::TooLarge => self.lang.export_failed(self.lang.midi_error_too_large()),
        };
        self.set_status(text, StatusKind::Problem);
    }
}
