//! Groups and buses in the arrangement (WP-103; routing proposal 05-arrangement, 09-anlegen, owner
//! decision 5 A): a group is a folder row with its members indented below it and a 3 px bracket in
//! its colour. Effect buses occupy a pinned section above Master, with hatched lanes. A folded
//! group's lane shows the silhouette of its members' clips.
//!
//! The header context menu of tracks and buses is here too (`09-anlegen`: „In Gruppe
//! zusammenfassen“, „Send zu neuem Bus“, „Send an …“, „Ausgang“; „Gruppe auflösen“ and the
//! output list on a bus).

use egui::{Rect, Response, Role, Sense, Ui, WidgetInfo, pos2, vec2};
use komponist_model::automation::{AutomationMode, AutomationOwner};
use komponist_model::edits::TrackProp;
use komponist_model::{Hue, MonitorMode, Project, Track, TrackId, TrackKind, TrackOutput, routing};
use komponist_session::midi_export::MidiScope;
use komponist_tokens::egui_support::color32;
use komponist_tokens::{color, radius, space, typography};
use komponist_ui::State;
use komponist_ui::timeline::{Access, header_layout};
use komponist_ui::widgets::context_menu::{Colors, ContextMenu, Entry};
use komponist_ui::widgets::tooltip::Tip;
use komponist_ui::widgets::{self as w, accesskit};
use komponist_ui::{focus, fonts, icons, px, state};

use super::cache::Palettes;
use super::geometry::{Geometry, RowKind};
use super::{Arrangement, Rename, metrics};
use crate::actions::{Action, EditAction, ProjectAction, UiAction};
use crate::views::automation::metrics as am;
use crate::views::routing as rt;
use crate::views::{ViewCtx, elided_galley};
use komponist_ui::widgets::rename_field::RenameState;

/// Where the parts of a bus header lie.
struct BusLayout {
    /// The fold triangle's hit area (groups).
    fold: Option<Rect>,
    /// The name band, which has space for its track or send count.
    name: Rect,
}

/// `toggle` is the width of the automation toggle on the name line (none in a compact header).
fn bus_layout(rect: Rect, ppp: f32, kind: RowKind, toggle: Option<f32>) -> BusLayout {
    let l = header_layout(rect);
    let group = matches!(kind, RowKind::Group { .. });
    let mut x = l.color_bar.max.x + space::SPACE_1;
    let cy = l.body.center().y;
    let fold = group.then(|| {
        let hit = Rect::from_center_size(
            pos2(x + metrics::FOLD_HIT / 2.0, cy),
            vec2(metrics::FOLD_HIT, metrics::FOLD_HIT),
        );
        x = hit.right() + space::SPACE_0_5;
        hit
    });
    // The name ends before M, and before the automation toggle with its gap to M.
    let control = l.toggles[2];
    let reserve = toggle.map_or(space::SPACE_1, |width| {
        am::TOGGLE_LINE_GAP + width + space::SPACE_1
    });
    let right = control.left() - reserve;
    let name_h = typography::TRACK.line_height;
    let top = px::snap(cy - name_h / 2.0, ppp);
    let name = Rect::from_min_max(pos2(x, top), pos2(right.max(x), top + name_h));
    BusLayout { fold, name }
}

/// The rename field's place in a bus header.
pub(super) fn bus_name_rect(rect: Rect, ppp: f32, kind: RowKind, toggle: Option<f32>) -> Rect {
    bus_layout(rect, ppp, kind, toggle).name
}

/// The 3 px bracket in the colour of each group a member row is inside, one per level, in the
/// header column's indent.
pub(super) fn paint_brackets(
    painter: &egui::Painter,
    project: &Project,
    g: &Geometry,
    i: usize,
    palettes: &mut Palettes,
) {
    let row = g.rows[i];
    let groups = routing::group_ancestors(project, row.track);
    // Keep the nearest ancestors, then paint the outermost visible one on the left.
    for (level, id) in groups
        .iter()
        .take(usize::from(metrics::MAX_HEADER_BRACKETS))
        .rev()
        .enumerate()
    {
        let Some(group) = project.track(*id) else {
            continue;
        };
        let x = g.header_x.min + level as f32 * metrics::MEMBER_INDENT;
        let r = Rect::from_min_max(pos2(x, row.y.min), pos2(x + metrics::BRACKET, row.y.max));
        px::fill(painter, r, 0.0, color32(palettes.get(group.hue.0).base));
    }
}

impl Arrangement {
    /// Paints a group's or effect bus's header at `rect` and handles its fold triangle: `surface.1`
    /// ground with the track tint, the colour bar, and the name beside the track or send count.
    /// Groups add a fold arrow. M, S and the meter are placed by the caller.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn bus_header(
        &mut self,
        ui: &mut Ui,
        ctx: &mut ViewCtx<'_>,
        project: &Project,
        track: &Track,
        kind: RowKind,
        rect: Rect,
        state: State,
        implied_mute: bool,
        response: &Response,
    ) {
        let ppp = ui.pixels_per_point();
        let l = header_layout(rect);
        let compact =
            ctx.ui.arrangement.header_width < crate::layout::SizeClass::Wide.track_header_width();
        let toggle = super::automation::toggle_width(project, AutomationOwner::Track(track.id))
            .filter(|_| !compact);
        let lay = bus_layout(rect, ppp, kind, toggle);
        let dim = track.channel.mute || implied_mute;
        let palette = self.palettes.get(track.hue.0);
        let painter = ui.painter();
        let surface = state::row_fill(1, state);
        let fill = if dim {
            surface
        } else if lay.fold.is_some() {
            color32(palette.base_tint(surface.r(), metrics::GROUP_TINT_SHARE))
        } else {
            color32(palette.header_tint(surface.r()))
        };
        px::fill(painter, l.body, 0.0, fill);
        px::fill(painter, l.separator, 0.0, color32(color::SURFACE_0));
        if state.focused {
            px::inner_border(painter, l.body, color32(color::ACCENT));
        }
        px::fill(
            painter,
            l.color_bar,
            0.0,
            color32(if dim { palette.dim } else { palette.base }),
        );
        let ink = if dim { color::TEXT_3 } else { color::TEXT_1 };
        let suffix = if lay.fold.is_some() {
            ctx.lang
                .routing_tracks(routing::group_members(project, track.id).len())
        } else {
            ctx.lang
                .routing_sends_count(rt::input_sends(project, track.id))
        };
        let count = w::styled_galley(ui, &suffix, &typography::SMALL);
        let name = elided_galley(
            ui,
            &track.name,
            fonts::font_id(&typography::TRACK),
            typography::TRACK.line_height,
            lay.name.width(),
        );
        let suffix_x = lay.name.left() + name.size().x + space::SPACE_1;
        ui.painter().galley(lay.name.min, name, color32(ink));
        if suffix_x + count.size().x <= lay.name.right() {
            let at = w::text_pos(lay.name, &count, suffix_x, ppp);
            ui.painter()
                .with_clip_rect(lay.name.intersect(ui.clip_rect()))
                .galley(at, count, color32(color::TEXT_3));
        }

        let folded = matches!(kind, RowKind::Group { folded: true });
        if let Some(fold) = lay.fold {
            self.fold_button(ui, ctx, project, track, fold, folded);
        }
        let access = match kind {
            RowKind::Group { folded } => Access::selectable(
                Role::Row,
                ctx.lang
                    .routing_group_name(&track.name, if folded { "folded" } else { "unfolded" }),
                state.selected,
            ),
            _ => Access::selectable(
                Role::Row,
                ctx.lang.routing_effect_bus_name(&track.name),
                state.selected,
            ),
        };
        super::register(response, &access);
        Tip::new(&track.name).detail(&suffix).attach(response);
    }

    /// The fold triangle: a click folds or unfolds the group, Alt+click all groups.
    fn fold_button(
        &mut self,
        ui: &mut Ui,
        ctx: &mut ViewCtx<'_>,
        project: &Project,
        track: &Track,
        rect: Rect,
        folded: bool,
    ) {
        let r = ui.interact(
            rect,
            ui.scope_id()
                .with(("komponist_arrangement_fold", track.id.0)),
            Sense::click(),
        );
        let t = ctx.lang;
        let label =
            t.arrangement_group_fold(&track.name, if folded { "expand" } else { "collapse" });
        r.widget_info(|| WidgetInfo::labeled(Role::Button, true, &label));
        accesskit(&r, |n| n.set_expanded(!folded));
        let st = State::of(ui, &r);
        let ink = if st.hovered {
            color::TEXT_1
        } else {
            color::TEXT_2
        };
        let c = rect.center();
        let [w, h] = komponist_ui::widgets::metrics::DROPDOWN_CARET;
        icons::paint_caret(
            ui.painter(),
            Rect::from_center_size(c, if folded { vec2(h, w) } else { vec2(w, h) }),
            if folded {
                icons::Caret::Right
            } else {
                icons::Caret::Down
            },
            color32(ink),
        );
        if focus::ring_visible(&r) {
            focus::paint_ring(ui.painter(), rect, radius::S);
        }
        Tip::new(if folded {
            t.arrangement_group_expand()
        } else {
            t.arrangement_group_collapse()
        })
        .attach(&r);
        if r.clicked() {
            let alt = ui.input(|i| i.modifiers.alt);
            let tracks: Vec<TrackId> = if alt {
                project
                    .tracks
                    .iter()
                    .filter(|t| t.is_group())
                    .map(|t| t.id)
                    .collect()
            } else {
                vec![track.id]
            };
            ctx.send(Action::Edit(EditAction::SetTrackProp {
                tracks,
                prop: TrackProp::Folded(!folded),
            }));
        }
    }

    /// The fold control of the pinned bus section.
    pub(super) fn section_label(&mut self, ui: &mut Ui, ctx: &mut ViewCtx<'_>, g: &Geometry) {
        let Some(area) = g.section else {
            return;
        };
        if !area.intersects(g.tracks) {
            return;
        }
        let left = Rect::from_x_y_ranges(g.header_x, area.y_range());
        px::fill(ui.painter(), area, 0.0, color32(color::SURFACE_2));
        let folded = ctx.ui.arrangement.effect_buses_folded();
        let name = ctx.lang.routing_buses();
        let caret = if folded {
            icons::Caret::Right
        } else {
            icons::Caret::Down
        };
        let [w, h] = w::metrics::CARET;
        let icon = Rect::from_center_size(
            pos2(left.left() + space::SPACE_2 + w / 2.0, left.center().y),
            vec2(w, h),
        );
        let ink = color32(color::TEXT_3);
        icons::paint_caret(ui.painter(), icon, caret, ink);
        let count = ctx
            .project
            .tracks
            .iter()
            .filter(|track| track.is_bus() && !track.is_group())
            .count();
        let caption = w::styled_galley(ui, &format!("{name}  {count}"), &typography::LABEL);
        let pos = w::text_pos(
            left,
            &caption,
            icon.right() + space::SPACE_1,
            ui.pixels_per_point(),
        );
        ui.painter().galley(pos, caption, ink);
        let response = ui.interact(
            left,
            ui.scope_id().with("effect-bus-section"),
            Sense::click(),
        );
        response.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
        w::accesskit(&response, |node| node.set_expanded(!folded));
        if response.clicked() {
            ctx.send(Action::Ui(UiAction::ToggleBusSection));
        }
    }

    /// The header's context menu; returns what was chosen.
    pub(super) fn header_menu(
        &mut self,
        ctx: &mut ViewCtx<'_>,
        project: &Project,
        track: &Track,
        response: &Response,
    ) -> Option<MenuAction> {
        #[derive(Clone, Copy)]
        enum Pick {
            Rename,
            Flatten,
            ExportMidi,
            Record,
            Properties,
            Monitor,
            MonitorMode(MonitorMode),
            Color(usize),
            Group,
            SendNew,
            SendTo(TrackId),
            Output(TrackOutput),
            NewBusOutput,
            AutomationShow,
            AutomationAdd,
            AutomationMode(AutomationMode),
            Ungroup,
            Delete,
        }
        let selected = &ctx.ui.selection.tracks;
        let tracks: Vec<TrackId> = if selected.contains(&track.id) {
            project
                .tracks
                .iter()
                .map(|t| t.id)
                .filter(|t| selected.contains(t))
                .collect()
        } else {
            vec![track.id]
        };
        let swatches = crate::views::hue_swatches(ctx.lang);
        let hue = Hue::ALL.iter().position(|h| *h == track.hue);
        let shortcut = ctx
            .keymap
            .label_for(&Action::Edit(EditAction::GroupSelection), ctx.lang)
            .unwrap_or_default();
        let delete_key = ctx
            .keymap
            .label_for(&Action::Edit(EditAction::DeleteSelection), ctx.lang);
        // Output rows (a bus can go to a group or the master as well).
        let outputs = rt::output_targets(ctx.lang, project, track.id);
        let output_entries: Vec<Entry<'_, Pick>> = outputs
            .iter()
            .map(|t| {
                let e = Entry::action(&t.label, Pick::Output(t.output()))
                    .checked(t.output() == track.output);
                if t.blocked.is_some() { e.disabled() } else { e }
            })
            .collect();
        let sends = rt::send_targets(ctx.lang, project, track.id);
        let mut send_entries: Vec<Entry<'_, Pick>> = sends
            .iter()
            .filter_map(|t| {
                let e = Entry::action(&t.label, Pick::SendTo(t.id?));
                Some(if t.blocked.is_some() { e.disabled() } else { e })
            })
            .collect();
        if !sends.is_empty() {
            send_entries.push(Entry::separator());
        }
        let t = ctx.lang;
        send_entries.push(Entry::action(t.routing_new_bus(), Pick::SendNew));
        let monitor_modes = [
            (t.ui_monitor_menu_off(), MonitorMode::Off),
            (t.ui_monitor_menu_auto(), MonitorMode::Auto),
            (t.ui_monitor_menu_on(), MonitorMode::On),
        ]
        .map(|(label, mode)| {
            Entry::action(label, Pick::MonitorMode(mode)).checked(track.audio.monitor == mode)
        });
        let mut entries: Vec<Entry<'_, Pick>> = vec![
            Entry::action(t.arrangement_properties(), Pick::Properties),
            Entry::action(t.routing_rename(), Pick::Rename),
            Entry::colors(
                t.routing_color(),
                Colors {
                    swatches: &swatches,
                    selected: hue,
                    pick: Pick::Color,
                },
            ),
            Entry::separator(),
        ];
        if track.is_bus() {
            entries.push(Entry::action(t.routing_record_bus(), Pick::Record));
            entries.push(Entry::submenu(t.routing_output_to(), &output_entries));
            entries.push(Entry::separator());
            if track.folder {
                entries.push(Entry::action(t.routing_ungroup(), Pick::Ungroup));
            } else {
                entries.push(Entry::action(t.routing_delete_bus(), Pick::Delete));
            }
        } else {
            if ctx.ui.arrangement.header_width < crate::layout::SizeClass::Wide.track_header_width()
            {
                entries.push(if track.is_audio() {
                    Entry::submenu(t.ui_toggle_monitor(), &monitor_modes)
                } else {
                    Entry::action(t.ui_toggle_monitor(), Pick::Monitor).checked(track.monitor)
                });
            }
            entries.push(Entry::action(t.routing_group_tracks(), Pick::Group).shortcut(&shortcut));
            entries.push(Entry::action(t.routing_send_to_new_bus(), Pick::SendNew));
            entries.push(Entry::submenu(t.routing_send_to(), &send_entries));
            entries.push(Entry::submenu(t.routing_output_to(), &output_entries));
            if !track.is_audio() {
                let flatten = Entry::action(t.arrangement_flatten_track(), Pick::Flatten);
                entries.push(if track.clips.is_empty() {
                    flatten.disabled()
                } else {
                    flatten
                });
                // Exports the whole selection, so any track of it with clips will do.
                let export = Entry::action(t.menu_export_midi(), Pick::ExportMidi);
                let exports = tracks
                    .iter()
                    .filter_map(|id| project.track(*id))
                    .any(|t| t.kind == TrackKind::Midi && !t.clips.is_empty());
                entries.push(if exports { export } else { export.disabled() });
            }
            entries.push(Entry::separator());
            let delete = Entry::action(t.arrangement_delete(), Pick::Delete);
            entries.push(match &delete_key {
                Some(k) => delete.shortcut(k),
                None => delete,
            });
        }
        let modes = crate::views::automation::mode_names(t)
            .map(|(mode, label)| Entry::action(label, Pick::AutomationMode(mode)));
        entries.push(Entry::separator());
        let automation_shown = track.automation.shown
            && track
                .automation
                .lanes
                .iter()
                .any(|lane| !ctx.ui.hidden_automation_lanes.contains(&lane.id));
        entries.push(Entry::action(
            if automation_shown {
                t.automation_hide_menu()
            } else {
                t.automation_show_menu()
            },
            if track.automation.lanes.is_empty() {
                Pick::AutomationAdd
            } else {
                Pick::AutomationShow
            },
        ));
        entries.push(Entry::action(
            t.automation_add_lane_menu(),
            Pick::AutomationAdd,
        ));
        let bulk = Entry::submenu(t.automation_mode_all(), &modes);
        entries.push(if track.automation.lanes.is_empty() {
            bulk.disabled()
        } else {
            bulk
        });
        let _ = Pick::NewBusOutput;
        let name = if track.is_bus() {
            t.routing_kind_bus()
        } else {
            t.arrangement_track_menu()
        };
        let picked = ContextMenu::new(name, &entries).show_on(response)?;
        Some(match picked {
            Pick::Rename => MenuAction::Rename,
            Pick::Properties => MenuAction::Inspect,
            Pick::Monitor => MenuAction::Edit(Action::Edit(EditAction::SetTrackProp {
                tracks: vec![track.id],
                prop: TrackProp::Monitor(!track.monitor),
            })),
            Pick::MonitorMode(mode) => MenuAction::Edit(Action::Edit(EditAction::SetTrackProp {
                tracks: vec![track.id],
                prop: TrackProp::MonitorMode(mode),
            })),
            Pick::Flatten => MenuAction::Edit(Action::Edit(EditAction::FlattenMidiTrack(track.id))),
            Pick::ExportMidi => MenuAction::Edit(Action::Project(ProjectAction::ExportMidi(
                MidiScope::Tracks(tracks),
            ))),
            Pick::Record => MenuAction::Edit(Action::Edit(EditAction::RecordBus(track.id))),
            Pick::Color(i) => MenuAction::Edit(Action::Edit(EditAction::SetTrackProp {
                tracks,
                prop: TrackProp::Hue(Hue::ALL[i]),
            })),
            Pick::Group => MenuAction::Edit(Action::Edit(EditAction::GroupTracks(tracks))),
            Pick::SendNew => MenuAction::Edit(Action::Edit(EditAction::SendToNewBus(tracks))),
            Pick::SendTo(target) => MenuAction::Edit(Action::Edit(EditAction::AddSend {
                track: track.id,
                target,
            })),
            Pick::Output(output) => {
                MenuAction::Edit(Action::Edit(EditAction::SetOutput { tracks, output }))
            }
            Pick::NewBusOutput => MenuAction::Rename,
            Pick::AutomationShow => {
                MenuAction::Edit(Action::Automation(crate::views::automation::Action::Shown(
                    AutomationOwner::Track(track.id),
                    !automation_shown,
                )))
            }
            Pick::AutomationAdd => MenuAction::AutomationAdd,
            Pick::AutomationMode(mode) => MenuAction::Edit(Action::Automation(
                crate::views::automation::Action::AllModes(AutomationOwner::Track(track.id), mode),
            )),
            Pick::Ungroup | Pick::Delete => {
                MenuAction::Edit(Action::Edit(EditAction::RemoveTracks(tracks)))
            }
        })
    }
}

/// What a header context menu asks for.
pub(super) enum MenuAction {
    Inspect,
    /// Edit the name in place.
    Rename,
    /// Open the parameter chooser of this track.
    AutomationAdd,
    /// Send an action.
    Edit(Action),
}

impl MenuAction {
    /// Carries the choice out.
    pub(super) fn apply(self, arrangement: &mut Arrangement, ctx: &mut ViewCtx<'_>, track: &Track) {
        match self {
            MenuAction::Inspect => {
                if !ctx.ui.selection.tracks.contains(&track.id)
                    || !ctx.ui.selection.clips.is_empty()
                {
                    ctx.send(Action::Ui(UiAction::Select(
                        crate::actions::SelectionChange::Clips {
                            clips: Vec::new(),
                            mode: crate::actions::SelectMode::Replace,
                        },
                    )));
                    ctx.send(Action::Ui(UiAction::Select(
                        crate::actions::SelectionChange::Tracks {
                            tracks: vec![track.id],
                            mode: crate::actions::SelectMode::Replace,
                        },
                    )));
                }
                ctx.send(Action::Ui(UiAction::OpenInspector));
            }
            MenuAction::Rename => {
                arrangement.rename = Some(Rename {
                    track: track.id,
                    edit: RenameState::new(&track.name),
                });
            }
            MenuAction::AutomationAdd => arrangement
                .automation
                .request(AutomationOwner::Track(track.id)),
            MenuAction::Edit(action) => ctx.send(action),
        }
    }
}

// ------------------------------------------------------------------------------------------------
// Lanes
// ------------------------------------------------------------------------------------------------

/// Collapsed groups preview the silhouette of their members' clips. Effect buses have hatched
/// lanes because they do not hold clips.
pub(super) fn paint_bus_lane(ui: &Ui, project: &Project, g: &Geometry, i: usize) {
    let row = g.rows[i];
    let lane = g.lane(i).intersect(g.row_clip(i));
    if !lane.is_positive() {
        return;
    }
    let painter = ui.painter().with_clip_rect(lane.intersect(ui.clip_rect()));
    match row.kind {
        RowKind::Group { folded: true } => {
            let (t0, t1) = g.visible_ticks();
            let inset = metrics::SILHOUETTE_INSET;
            let area = g.lane(i);
            let band =
                area.top() + inset..=area.bottom() - inset - px::line_width(ui.pixels_per_point());
            for member in project.tracks.iter().filter(|t| {
                !t.is_bus() && routing::group_ancestors(project, t.id).contains(&row.track)
            }) {
                for clip in member
                    .clips
                    .iter()
                    .filter(|c| c.end() >= t0 && c.start <= t1)
                {
                    let silhouette = Rect::from_x_y_ranges(
                        g.axis.x(clip.start)..=g.axis.x(clip.end()),
                        band.clone(),
                    );
                    px::fill(&painter, silhouette, radius::S, color32(color::SURFACE_3));
                }
            }
        }
        RowKind::EffectBus => hatch(&painter, g.lane(i)),
        RowKind::Group { folded: false } | RowKind::Track | RowKind::Hidden => {}
    }
}

/// Diagonal hatching over a lane (`05-arrangement`: „schraffierte Lane“): 1 px lines in `line.0`.
fn hatch(painter: &egui::Painter, rect: Rect) {
    let step = space::SPACE_2;
    let stroke = egui::Stroke::new(komponist_tokens::line::WIDTH, color32(color::LINE_0));
    let h = rect.height();
    let mut x = rect.left() - h;
    while x < rect.right() {
        painter.line_segment([pos2(x, rect.bottom()), pos2(x + h, rect.top())], stroke);
        x += step;
    }
}
