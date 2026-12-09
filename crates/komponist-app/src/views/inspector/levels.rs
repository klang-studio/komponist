//! Selection hierarchy for the Inspector body and the S2 level buttons.

use komponist_i18n::Lang;
use komponist_model::{Clip, ClipContent, Project, Track};
use komponist_session::recording::{audio::AudioRecording, midi::Recording};
use komponist_tokens::{Icon, TrackPalette, egui_support::color32};

use crate::ui_state::{InspectorLevel, InspectorView, UiState};

impl InspectorLevel {
    pub(crate) fn name(self, lang: Lang) -> String {
        let title = match self {
            Self::Project => lang.inspector_section_project(),
            Self::Track => lang.inspector_section_track(),
            Self::Bus => lang.inspector_section_bus(),
            Self::Master => lang.automation_master(),
            Self::Clip => lang.inspector_section_clip(),
            Self::Notes => lang.inspector_clip_notes(),
        };
        lang.inspector_level(title)
    }
}

pub(crate) fn track_level(track: &Track) -> InspectorLevel {
    if track.is_bus() {
        InspectorLevel::Bus
    } else {
        InspectorLevel::Track
    }
}

pub(crate) fn clip_icon(content: &ClipContent) -> Icon {
    match content {
        ClipContent::Midi(_) => Icon::PianoRollTab,
        ClipContent::Step(_) => Icon::StepGrid,
        ClipContent::Audio(_) => Icon::WaveformTab,
    }
}

/// The objects and contextual parents present in the current selection.
pub(crate) struct Levels<'a> {
    pub(crate) tracks: Vec<&'a Track>,
    pub(crate) clips: Vec<(&'a Track, &'a Clip)>,
    pub(crate) recording: Option<(&'a Track, Option<&'a Clip>)>,
    pub(crate) extra_tracks: Vec<&'a Track>,
    pub(crate) notes: usize,
    master: bool,
}

impl<'a> Levels<'a> {
    pub(crate) fn new(
        project: &'a Project,
        ui: &UiState,
        midi: Option<&'a Recording>,
        audio: Option<&'a AudioRecording>,
    ) -> Self {
        let selection = &ui.selection;
        let recorded: Vec<&Track> = audio
            .into_iter()
            .flat_map(AudioRecording::tracks)
            .chain(midi.into_iter().flat_map(Recording::tracks))
            .filter_map(|id| project.track(id).map(AsRef::as_ref))
            .collect();
        let recording = recorded
            .iter()
            .copied()
            .find(|track| Some(track.id) == selection.anchor_track)
            .or_else(|| {
                recorded
                    .iter()
                    .copied()
                    .find(|track| selection.tracks.contains(&track.id))
            })
            .or_else(|| recorded.first().copied())
            .map(|track| {
                let clip = if track.is_audio() {
                    audio.and_then(|take| take.clip(track.id))
                } else {
                    midi.and_then(|take| take.clip(track.id))
                };
                (track, clip.map(AsRef::as_ref))
            });
        if let Some((track, _)) = recording {
            return Self {
                tracks: vec![track],
                clips: Vec::new(),
                recording,
                extra_tracks: Vec::new(),
                notes: 0,
                master: false,
            };
        }
        let clips: Vec<_> = selection
            .clips
            .iter()
            .filter_map(|clip| project.find_clip(*clip))
            .map(|(track, clip)| (track.as_ref(), clip.as_ref()))
            .collect();
        let owners: std::collections::BTreeSet<_> =
            clips.iter().map(|(track, _)| track.id).collect();
        let tracks: Vec<_> = project
            .tracks
            .iter()
            .map(AsRef::as_ref)
            .filter(|track| selection.tracks.contains(&track.id) || owners.contains(&track.id))
            .collect();
        let extra_tracks = tracks
            .iter()
            .copied()
            .filter(|track| !owners.contains(&track.id))
            .collect();
        let notes = match clips.as_slice() {
            [(_, clip)] if !selection.notes.is_empty() && Some(clip.id) == ui.editor.clip => {
                match &clip.content {
                    ClipContent::Midi(midi) => midi
                        .active()
                        .notes
                        .iter()
                        .filter(|note| selection.notes.contains(&note.id))
                        .count(),
                    _ => 0,
                }
            }
            _ => 0,
        };
        Self {
            tracks,
            clips,
            recording,
            extra_tracks,
            notes,
            master: selection.master,
        }
    }

    pub(crate) fn has(&self, level: InspectorLevel) -> bool {
        match level {
            InspectorLevel::Project => true,
            InspectorLevel::Master => self.master,
            InspectorLevel::Track | InspectorLevel::Bus => {
                self.tracks.iter().any(|track| track_level(track) == level)
            }
            InspectorLevel::Clip => !self.clips.is_empty() || self.recording.is_some(),
            InspectorLevel::Notes => self.notes != 0,
        }
    }

    pub(crate) fn available(&self) -> impl DoubleEndedIterator<Item = InspectorLevel> + '_ {
        [
            InspectorLevel::Project,
            InspectorLevel::Track,
            InspectorLevel::Bus,
            InspectorLevel::Master,
            InspectorLevel::Clip,
            InspectorLevel::Notes,
        ]
        .into_iter()
        .filter(|level| self.has(*level))
    }

    pub(crate) fn deepest(&self) -> InspectorLevel {
        self.available()
            .next_back()
            .unwrap_or(InspectorLevel::Project)
    }

    pub(crate) fn fallback(&self) -> InspectorLevel {
        self.available()
            .rev()
            .find(|level| *level != InspectorLevel::Notes)
            .unwrap_or(InspectorLevel::Project)
    }

    pub(crate) fn active(&self, inspector: &InspectorView) -> InspectorLevel {
        let explicit = if self.recording.is_some() {
            inspector.recording_level
        } else {
            inspector.level
        };
        explicit
            .filter(|level| self.has(*level))
            .unwrap_or_else(|| self.fallback())
    }

    pub(crate) fn mixed(&self) -> bool {
        if let Some((_, first)) = self.clips.first() {
            !self.extra_tracks.is_empty()
                || self
                    .clips
                    .iter()
                    .any(|(_, clip)| clip_icon(&clip.content) != clip_icon(&first.content))
        } else {
            self.tracks.first().is_some_and(|first| {
                self.tracks.iter().any(|track| {
                    track_level(track) != track_level(first) || track.kind != first.kind
                })
            })
        }
    }

    pub(crate) fn appearance(&self, level: InspectorLevel) -> (Icon, Option<egui::Color32>) {
        let track = self.tracks.iter().copied().find(|track| match level {
            InspectorLevel::Track | InspectorLevel::Bus => track_level(track) == level,
            _ => true,
        });
        let hue = track.map(|track| track.hue.0);
        let base = hue.map(komponist_tokens::track::base_color).map(color32);
        match level {
            InspectorLevel::Project => (Icon::ProjectLevel, None),
            InspectorLevel::Track => (Icon::TrackLevel, base),
            InspectorLevel::Bus => (Icon::BusLevel, base),
            InspectorLevel::Master => (Icon::MasterLevel, None),
            InspectorLevel::Clip => {
                let icon = if let Some((track, clip)) = self.recording {
                    clip.map_or(
                        if track.is_audio() {
                            Icon::WaveformTab
                        } else {
                            Icon::PianoRollTab
                        },
                        |clip| clip_icon(&clip.content),
                    )
                } else if self.mixed() {
                    Icon::ClipOutline
                } else {
                    self.clips
                        .first()
                        .map_or(Icon::ClipOutline, |(_, clip)| clip_icon(&clip.content))
                };
                (icon, base)
            }
            InspectorLevel::Notes => (
                Icon::NotesLevel,
                hue.map(|hue| color32(TrackPalette::new(hue).ink)),
            ),
        }
    }
}
