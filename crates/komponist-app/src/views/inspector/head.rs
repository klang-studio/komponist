//! Inspector path and subject. Path and object rows change the shared selection.

use egui::{
    Align, Key, Layout, Modifiers, Rangef, Rect, Role, Sense, Ui, UiBuilder, WidgetInfo, pos2, vec2,
};
use komponist_i18n::Lang;
use komponist_model::edits::{ClipProp, TrackProp};
use komponist_model::{Clip, ClipContent, Hue, Project, Track};
use komponist_tokens::{Icon, color, egui_support::color32, radius, size, space, typography};
use komponist_ui::widgets::{self as w, floating, popover::Popover, tooltip::Tip};
use komponist_ui::{focus, fonts, icons, px};

use super::levels::{Levels, clip_icon, track_level};
use super::{Col, Inspector, Meta, RenameTarget, frame, label, metrics as m, place};
use crate::actions::{Action, EditAction, InspectorObject, UiAction};
use crate::ui_state::InspectorLevel;
use crate::views::{ViewCtx, elided_galley};

#[derive(Clone)]
struct Entry {
    comma: bool,
    name: String,
    object: InspectorObject,
}

pub(super) struct Subject {
    path: Vec<Entry>,
    pub(super) name: String,
    pub(super) rename: Option<RenameTarget>,
    objects: Option<Vec<Entry>>,
    icon: Icon,
    ink: egui::Color32,
    kind: &'static str,
    summary: Option<String>,
    track: Option<(komponist_model::TrackId, Hue)>,
    recording: bool,
}

impl Subject {
    pub(super) fn has_objects(&self) -> bool {
        self.objects.is_some()
    }

    pub(super) fn new(
        project: &Project,
        levels: &Levels<'_>,
        level: InspectorLevel,
        lang: Lang,
    ) -> Self {
        let project_entry = Entry {
            comma: false,
            name: project.name.clone(),
            object: InspectorObject::Project,
        };
        let (icon, ink) = levels.appearance(level);
        let mut subject = Self {
            path: vec![project_entry],
            name: project.name.clone(),
            rename: None,
            objects: None,
            icon,
            ink: ink.unwrap_or_else(|| color32(color::TEXT_2)),
            kind: "",
            summary: None,
            track: None,
            recording: false,
        };
        match level {
            InspectorLevel::Project => {
                subject.kind = lang.inspector_section_project();
                subject.path.clear();
            }
            InspectorLevel::Track | InspectorLevel::Bus => {
                let tracks: Vec<_> = levels
                    .tracks
                    .iter()
                    .copied()
                    .filter(|track| track_level(track) == level)
                    .collect();
                if let [track] = tracks.as_slice()
                    && (levels.fallback() != level || !levels.mixed())
                {
                    subject.track(project, lang, track);
                } else {
                    let mixed = levels.fallback() == level && levels.mixed();
                    let entries = if mixed { &levels.tracks } else { &tracks };
                    subject.name = if mixed {
                        lang.inspector_objects_count(entries.len())
                    } else {
                        lang.inspector_tracks_count(entries.len())
                    };
                    subject.objects =
                        Some(entries.iter().map(|track| track_entry(track)).collect());
                }
            }
            InspectorLevel::Clip | InspectorLevel::Notes => {
                if let Some((track, clip)) = levels.recording {
                    subject.path.extend(track_path(project, track));
                    subject.path.push(track_entry(track));
                    subject.name = clip.map_or_else(
                        || lang.dock_recording().to_owned(),
                        |clip| match &clip.content {
                            ClipContent::Midi(midi) if !midi.active().name.is_empty() => {
                                midi.active().name.clone()
                            }
                            _ => clip
                                .name
                                .strip_prefix("● ")
                                .unwrap_or(&clip.name)
                                .to_owned(),
                        },
                    );
                    subject.kind = if track.is_audio() {
                        lang.inspector_kind_audio_clip()
                    } else {
                        lang.inspector_kind_midi_clip()
                    };
                    subject.ink = color32(color::STATE_RECORD);
                    subject.recording = true;
                } else if level == InspectorLevel::Notes {
                    if let [(track, clip)] = levels.clips.as_slice() {
                        subject.path.extend(track_path(project, track));
                        subject.path.push(track_entry(track));
                        subject.path.push(clip_entry(clip));
                    }
                    subject.name = lang.inspector_take_notes(levels.notes);
                    subject.kind = lang.inspector_clip_notes();
                } else if levels.mixed() {
                    let entries: Vec<_> = levels
                        .clips
                        .iter()
                        .map(|(_, clip)| clip_entry(clip))
                        .chain(levels.extra_tracks.iter().map(|track| track_entry(track)))
                        .collect();
                    subject.name = lang.inspector_objects_count(entries.len());
                    subject.objects = Some(entries);
                } else if let [(track, clip)] = levels.clips.as_slice() {
                    subject.path.extend(track_path(project, track));
                    subject.path.push(track_entry(track));
                    subject.name.clone_from(&clip.name);
                    subject.rename = Some(RenameTarget::Clip(clip.id));
                    subject.kind = clip_kind(&clip.content, lang);
                    subject.summary = Some(clip_summary(project, clip, lang));
                    subject.icon = clip_icon(&clip.content);
                } else {
                    subject.name = lang.inspector_clips_count(levels.clips.len());
                    if let Some((_, clip)) = levels.clips.first() {
                        subject.kind = clip_kind(&clip.content, lang);
                    }
                    if let [track] = levels.tracks.as_slice() {
                        subject.path.extend(track_path(project, track));
                    }
                    subject
                        .path
                        .extend(
                            levels
                                .tracks
                                .iter()
                                .enumerate()
                                .map(|(index, track)| Entry {
                                    comma: index != 0,
                                    ..track_entry(track)
                                }),
                        );
                }
            }
        }
        subject
    }

    fn track(&mut self, project: &Project, lang: Lang, track: &Track) {
        self.path.extend(track_path(project, track));
        self.name.clone_from(&track.name);
        self.rename = Some(RenameTarget::Track(track.id));
        self.track = Some((track.id, track.hue));
        self.kind = if track.is_bus() {
            if track.is_group() {
                lang.routing_kind_group()
            } else {
                lang.routing_kind_effect_bus()
            }
        } else if track.is_audio() {
            lang.inspector_kind_audio_track()
        } else {
            lang.inspector_kind_midi_track()
        };
        self.summary = if track.is_bus() {
            let count = project
                .tracks
                .iter()
                .filter(|source| {
                    source.output == komponist_model::TrackOutput::Bus(track.id)
                        || source.send_to(track.id).is_some()
                })
                .count();
            Some(lang.inspector_bus_summary(count))
        } else {
            project.track_index(track.id).map(|index| {
                lang.inspector_track_summary(index + 1, project.tracks.len(), track.clips.len())
            })
        };
    }
}

fn track_entry(track: &Track) -> Entry {
    Entry {
        comma: false,
        name: track.name.clone(),
        object: InspectorObject::Track(track.id),
    }
}

fn clip_entry(clip: &Clip) -> Entry {
    Entry {
        comma: false,
        name: clip.name.clone(),
        object: InspectorObject::Clip(clip.id),
    }
}

fn track_path<'a>(project: &'a Project, track: &Track) -> impl Iterator<Item = Entry> + use<'a> {
    komponist_model::routing::group_ancestors(project, track.id)
        .into_iter()
        .rev()
        .filter_map(move |id| project.track(id).map(|track| track_entry(track)))
}

fn clip_kind(content: &ClipContent, lang: Lang) -> &'static str {
    match content {
        ClipContent::Midi(_) => lang.inspector_kind_midi_clip(),
        ClipContent::Step(_) => lang.inspector_kind_step_clip(),
        ClipContent::Audio(_) => lang.inspector_kind_audio_clip(),
    }
}

fn clip_summary(project: &Project, clip: &Clip, lang: Lang) -> String {
    let bar = project.meter.ticks_per_bar();
    let first = clip.start.0 / bar + 1;
    let last = clip.end().0.saturating_sub(1) / bar + 1;
    let range = if first == last {
        lang.inspector_bar(first)
    } else {
        lang.inspector_bar_range(first, last)
    };
    match &clip.content {
        ClipContent::Midi(midi) => {
            lang.inspector_clip_summary(range, lang.inspector_take_notes(midi.active().notes.len()))
        }
        ClipContent::Step(pattern) => {
            lang.inspector_clip_summary(range, lang.inspector_steps_count(pattern.length_steps))
        }
        ClipContent::Audio(_) => range,
    }
}

pub(super) fn show(
    insp: &mut Inspector,
    ui: &mut Ui,
    ctx: &mut ViewCtx<'_>,
    subject: &Subject,
    x: Rangef,
    y: &mut f32,
) {
    let start = *y;
    let mut col = Col {
        left: x.min + m::PAD_X,
        right: x.max - m::PAD_X,
        y: start + space::SPACE_2,
        first: true,
    };
    if !subject.path.is_empty() {
        let path = col.take(size::CONTROL_COMPACT);
        bread_crumbs(ui, ctx, path, &subject.path);
    }
    let field = col.take(size::PANEL_HEADER);
    w::number_field::paint(
        ui.painter(),
        field,
        &w::number_field::look(komponist_ui::state::State::REST, false),
        "",
        "",
        0.0,
    );
    let row = field.shrink2(vec2(space::SPACE_2, 0.0));
    let icon = Rect::from_center_size(
        pos2(row.left() + m::HEAD_ICON / 2.0, row.center().y),
        vec2(m::HEAD_ICON, m::HEAD_ICON),
    );
    if let Some((track, hue)) = subject.track {
        swatch(ui, ctx, icon, track, hue);
    } else {
        icons::paint_in(ui, icon, subject.icon, subject.ink);
    }
    let kind = w::styled_galley(ui, subject.kind, &typography::SMALL);
    let kind_pos = w::text_pos(
        row,
        &kind,
        row.right() - kind.size().x,
        ui.pixels_per_point(),
    );
    let right = if subject.kind.is_empty() {
        row.right()
    } else {
        kind_pos.x - m::NAME_GAP
    };
    if !subject.kind.is_empty() {
        super::access_label(
            ui,
            Rect::from_min_size(kind_pos, kind.size()),
            "kind",
            subject.kind,
        );
        ui.painter().galley(kind_pos, kind, color32(color::TEXT_3));
    }
    let name = Rect::from_x_y_ranges((icon.right() + m::NAME_GAP)..=right, row.y_range());
    let Some(target) = subject.rename.as_ref().filter(|_| !subject.recording) else {
        label(
            ui,
            name,
            &subject.name,
            &typography::TRACK,
            None,
            color::TEXT_1,
        );
        super::access_label(ui, name, "subject", &subject.name);
        details(ui, ctx, subject, &mut col, x, y);
        return;
    };
    if !insp.renaming(target) {
        label(
            ui,
            name,
            &subject.name,
            &typography::TRACK,
            None,
            color::TEXT_1,
        );
        let response = ui.interact(
            name,
            ui.scope_id().with("inspector-subject"),
            Sense::click(),
        );
        response.widget_info(|| WidgetInfo::labeled(Role::Label, true, &subject.name));
        if response.double_clicked() {
            insp.start_rename(target.clone(), &subject.name);
        }
    }
    insp.rename_field(ui, target, &subject.name, name, |name| {
        let action = match target {
            RenameTarget::Track(id) => EditAction::SetTrackProp {
                tracks: vec![*id],
                prop: TrackProp::Name(name),
            },
            RenameTarget::Clip(id) => EditAction::SetClipProp {
                clip: *id,
                prop: ClipProp::Name(name),
            },
        };
        ctx.send(Action::Edit(action));
    });
    details(ui, ctx, subject, &mut col, x, y);
}

fn details(
    ui: &mut Ui,
    ctx: &ViewCtx<'_>,
    subject: &Subject,
    col: &mut Col,
    x: Rangef,
    y: &mut f32,
) {
    let lang = ctx.lang;
    let state = if subject.recording {
        Some((
            lang.inspector_clip_recording().to_owned(),
            color::STATE_RECORD,
        ))
    } else {
        subject
            .track
            .and_then(|(id, _)| state_line(ctx, id))
            .map(|detail| (w::problem::marked(&detail), color::STATE_WARNING))
    };
    if let Some((text, ink)) = state {
        let rect = col.take(typography::SMALL.line_height);
        label(ui, rect, &text, &typography::SMALL, None, ink);
        let response = ui.interact(rect, ui.scope_id().with("inspector-state"), Sense::hover());
        response.widget_info(|| WidgetInfo::labeled(Role::Status, true, &text));
        Tip::new(&text).attach(&response);
    }
    if let Some(summary) = &subject.summary {
        let row = col.take(typography::SMALL.line_height);
        label(ui, row, summary, &typography::SMALL, None, color::TEXT_3);
        super::access_label(ui, row, "summary", summary);
    }
    *y = col.y + space::SPACE_2;
    px::hline(ui.painter(), x, *y, color32(color::SURFACE_0));
}

fn state_line(ctx: &ViewCtx<'_>, id: komponist_model::TrackId) -> Option<String> {
    let track = ctx.project.track(id)?;
    let index = ctx.project.track_index(id)?;
    let lang = ctx.lang;
    if let Some(problem) = crate::diagnostics::for_track(ctx.engine.diagnostics(), index) {
        return Some(crate::diagnostics::detail(lang, problem));
    }
    let (_, instrument) = track.channel.instrument()?;
    match ctx.engine.device_status(instrument.id) {
        komponist_plugins::DeviceStatus::Missing => {
            let name = crate::views::catalog_plugin_name(
                lang,
                ctx.engine.host().catalog(),
                &instrument.plugin,
            );
            Some(lang.inspector_track_silent(lang.arrangement_plugin_missing(name)))
        }
        komponist_plugins::DeviceStatus::Crashed(reason) => {
            Some(lang.inspector_track_silent(
                crate::views::devices::model::failure_texts(lang, &reason).1,
            ))
        }
        _ => None,
    }
}

fn bread_crumbs(ui: &mut Ui, ctx: &mut ViewCtx<'_>, row: Rect, entries: &[Entry]) {
    let mut child = ui.new_child(
        UiBuilder::new()
            .id_salt("inspector-path")
            .max_rect(row)
            .layout(Layout::left_to_right(Align::Center)),
    );
    child.set_clip_rect(ui.clip_rect().intersect(row));
    child.spacing_mut().item_spacing.x = space::SPACE_1;
    let style = typography::SMALL;
    let max = (row.width() / entries.len() as f32 - space::SPACE_3).max(0.0);
    for (index, entry) in entries.iter().enumerate() {
        if index != 0 {
            let separator = if entry.comma { "," } else { "›" };
            child.label(fonts::rich_text(separator, &style).color(color32(color::TEXT_4)));
        }
        let galley = elided_galley(
            &child,
            &entry.name,
            fonts::font_id(&style),
            style.line_height,
            max,
        );
        let width = galley.size().x;
        let (rect, response) = child.allocate_exact_size(vec2(width, row.height()), Sense::click());
        let name = ctx.lang.inspector_path(&entry.name);
        response.widget_info(|| WidgetInfo::labeled(Role::Button, true, &name));
        let ink = if response.hovered() {
            color::TEXT_1
        } else {
            color::TEXT_3
        };
        let at = w::text_pos(rect, &galley, rect.left(), ui.pixels_per_point());
        child.painter().galley(at, galley, color32(ink));
        if focus::ring_visible(&response) {
            focus::paint_ring(child.painter(), rect, radius::S);
        }
        Tip::new(&entry.name).attach(&response);
        if response.clicked() {
            ctx.send(Action::Ui(UiAction::InspectObject(entry.object)));
        }
    }
}

fn swatch(
    ui: &mut Ui,
    ctx: &mut ViewCtx<'_>,
    rect: Rect,
    track: komponist_model::TrackId,
    hue: Hue,
) {
    let name = ctx.lang.inspector_colour();
    let response = ui.interact(
        rect,
        ui.scope_id().with(("inspector-colour", track)),
        Sense::click(),
    );
    let id = response.id.with("picker");
    let open = floating::is_open(ui.ctx(), id);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
    w::accesskit(&response, |node| node.set_expanded(open));
    px::fill(
        ui.painter(),
        rect,
        radius::S,
        color32(komponist_tokens::track::base_color(hue.0)),
    );
    if focus::ring_visible(&response) {
        focus::paint_ring(ui.painter(), rect, radius::S);
    }
    Tip::new(name).attach(&response);
    if response.clicked() {
        if open {
            floating::close(ui.ctx(), id);
        } else {
            let index = Hue::ALL
                .iter()
                .position(|candidate| *candidate == hue)
                .unwrap_or_default();
            ui.data_mut(|data| data.insert_temp(id, index));
            floating::open_in(ui, id);
        }
    }
    if floating::is_open(ui.ctx(), id)
        && let Some(Some(chosen)) =
            Popover::new(&response, id, name).show(|ui, _| colours(ui, ctx.lang, id, hue))
    {
        floating::close(ui.ctx(), id);
        response.request_focus();
        ctx.send(Action::Edit(EditAction::SetTrackProp {
            tracks: vec![track],
            prop: TrackProp::Hue(chosen),
        }));
    }
}

fn colours(ui: &mut Ui, lang: Lang, id: egui::Id, current: Hue) -> Option<Hue> {
    let count = Hue::ALL.len();
    let columns = m::PICKER_COLUMNS;
    let mut cursor = ui
        .data(|data| data.get_temp::<usize>(id))
        .unwrap_or_default();
    let (shift, accept) = ui.input_mut(|input| {
        let key = |input: &mut egui::InputState, key| {
            isize::from(input.consume_key(Modifiers::NONE, key))
        };
        let shift = key(input, Key::ArrowRight) - key(input, Key::ArrowLeft)
            + columns as isize * (key(input, Key::ArrowDown) - key(input, Key::ArrowUp));
        (shift, input.consume_key(Modifiers::NONE, Key::Enter))
    });
    cursor = (cursor as isize + shift).rem_euclid(count as isize) as usize;
    ui.data_mut(|data| data.insert_temp(id, cursor));
    let side = size::CONTROL_COMPACT;
    let grid = egui::Grid::new(id.with("swatches"))
        .num_columns(columns)
        .spacing(vec2(space::SPACE_1, space::SPACE_1));
    let clicked = grid
        .show(ui, |ui| {
            let mut clicked = None;
            for (index, hue) in Hue::ALL.into_iter().enumerate() {
                let (cell, response) = ui.allocate_exact_size(vec2(side, side), Sense::click());
                let name = lang.inspector_swatch(crate::views::hue_name(lang, index));
                response.widget_info(|| {
                    WidgetInfo::selected(Role::RadioButton, true, current == hue, &name)
                });
                px::fill(
                    ui.painter(),
                    cell,
                    radius::S,
                    color32(komponist_tokens::track::base_color(hue.0)),
                );
                if current == hue {
                    px::outline(
                        ui.painter(),
                        cell,
                        radius::S,
                        m::SWATCH_RING_OFFSET,
                        color32(color::TEXT_1),
                    );
                }
                if (index == cursor && focus::is_visible(ui.ctx()))
                    || focus::ring_visible(&response)
                {
                    focus::paint_ring(ui.painter(), cell, radius::S);
                }
                Tip::new(&name).attach(&response);
                if response.clicked() {
                    clicked = Some(hue);
                }
                if (index + 1) % columns == 0 {
                    ui.end_row();
                }
            }
            clicked
        })
        .inner;
    clicked.or_else(|| accept.then(|| Hue::ALL[cursor]))
}

pub(super) fn objects(
    ui: &mut Ui,
    ctx: &mut ViewCtx<'_>,
    subject: &Subject,
    x: Rangef,
    y: &mut f32,
) {
    frame(
        ui,
        x,
        y,
        ctx.lang.inspector_section_selection(),
        Meta::None,
        |ui, col| {
            for entry in subject.objects.as_deref().unwrap_or_default() {
                let row = col.take(size::CONTROL);
                let name = ctx.lang.inspector_path(&entry.name);
                if place(ui, row, entry.object, |ui| {
                    ui.add(
                        w::button::Button::new(&entry.name)
                            .name(&name)
                            .width(row.width()),
                    )
                })
                .clicked()
                {
                    ctx.send(Action::Ui(UiAction::InspectObject(entry.object)));
                }
            }
        },
    );
}

pub(super) fn notes(
    ui: &mut Ui,
    ctx: &mut ViewCtx<'_>,
    levels: &Levels<'_>,
    x: Rangef,
    y: &mut f32,
) {
    let [(_, clip)] = levels.clips.as_slice() else {
        return;
    };
    let ClipContent::Midi(midi) = &clip.content else {
        return;
    };
    frame(
        ui,
        x,
        y,
        ctx.lang.inspector_clip_notes(),
        Meta::None,
        |ui, col| {
            for note in midi
                .active()
                .notes
                .iter()
                .filter(|note| ctx.ui.selection.notes.contains(&note.id))
            {
                let pitch = komponist_model::format::note_name(note.pitch);
                let position =
                    komponist_model::format::fmt_pos(clip.start + note.start, ctx.project.meter);
                let name = ctx.lang.inspector_note_row(pitch, position);
                let row = col.take(typography::UI.line_height);
                label(ui, row, &name, &typography::UI, None, color::TEXT_2);
                super::access_label(ui, row, note.id, &name);
            }
        },
    );
}
