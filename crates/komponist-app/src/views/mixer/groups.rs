//! Group tabs span the group's strip and its visible descendants.

use std::collections::BTreeMap;

use egui::{Color32, Rangef, Rect, Role, Sense, Ui, WidgetInfo, pos2, vec2};
use komponist_i18n::Lang;
use komponist_model::edits::TrackProp;
use komponist_model::{Project, TrackId, routing};
use komponist_tokens::egui_support::color32;
use komponist_tokens::{color, radius, space, track, typography};
use komponist_ui::widgets::{self as w, tooltip::Tip};
use komponist_ui::{focus, fonts, icons, px};

use super::{metrics as m, model::Strip};
use crate::actions::{Action, EditAction};
use crate::views::{ViewCtx, elided_galley};

struct Tab {
    group: TrackId,
    x: Rangef,
    strip_right: f32,
    depth: usize,
    name: String,
    count: String,
    folded: bool,
    dots: Vec<Color32>,
    tint: Color32,
}

/// Horizontal positions of the scrolling strips and their group tabs.
pub(super) struct Layout {
    pub columns: Vec<Rangef>,
    pub width: f32,
    pub band: f32,
    tabs: Vec<Tab>,
}

impl Layout {
    pub fn new(ui: &Ui, project: &Project, tracks: &[Strip], width: f32, lang: Lang) -> Self {
        let mut x = 0.0;
        let mut columns = Vec::with_capacity(tracks.len());
        let mut tabs = Vec::<Tab>::new();
        let mut group_tabs = BTreeMap::<TrackId, usize>::new();
        let mut levels = 0;
        for strip in tracks {
            let Some(id) = strip.track() else { continue };
            let parents = routing::group_ancestors(project, id);
            let strip_right = x + width;
            let mut right = strip_right;
            if let Some(group) = project.track(id).filter(|track| track.is_group()) {
                let members = routing::group_members(project, id);
                let count = lang.routing_tracks(members.len());
                let dots = if group.folded {
                    members
                        .iter()
                        .take(m::GROUP_MAX_DOTS)
                        .filter_map(|member| project.track(*member))
                        .map(|member| {
                            let ink = if member.channel.mute {
                                track::dim_color(member.hue.0)
                            } else {
                                track::base_color(member.hue.0)
                            };
                            color32(ink)
                        })
                        .collect()
                } else {
                    Vec::new()
                };
                if group.folded {
                    let style = typography::LABEL;
                    let name = w::styled_galley(ui, &group.name, &style);
                    let count = w::styled_galley(ui, &count, &style);
                    let width_needed = m::GROUP_TAB_HEIGHT
                        + name.size().x
                        + count.size().x
                        + 2.0 * space::SPACE_1
                        + dot_width(dots.len());
                    right = x + width_needed.clamp(width, width + m::GROUP_FOLD_ALLOWANCE);
                }
                let depth = parents.len();
                levels = levels.max(depth + 1);
                group_tabs.insert(id, tabs.len());
                tabs.push(Tab {
                    group: id,
                    x: Rangef::new(x, right),
                    strip_right,
                    depth,
                    name: group.name.clone(),
                    count,
                    folded: group.folded,
                    dots,
                    tint: header_tint(strip),
                });
            }
            for parent in parents {
                if let Some(&tab) = group_tabs.get(&parent) {
                    tabs[tab].x.max = right;
                }
            }
            columns.push(Rangef::new(x, strip_right));
            x = right + m::STRIP_GAP;
        }
        Self {
            columns,
            tabs,
            width: (x - m::STRIP_GAP).max(0.0),
            band: levels as f32 * m::GROUP_TAB_HEIGHT,
        }
    }

    pub fn show(&self, ui: &mut Ui, ctx: &mut ViewCtx<'_>, area: Rect, top: f32, scroll: f32) {
        let offset = area.left() - scroll;
        let clip =
            Rect::from_x_y_ranges(area.x_range(), top..=area.top()).intersect(ui.clip_rect());
        let lang = ctx.lang;
        let painter = ui.painter().with_clip_rect(clip);
        for tab in &self.tabs {
            let y = top + tab.depth as f32 * m::GROUP_TAB_HEIGHT;
            let rect = Rect::from_x_y_ranges(
                tab.x.min + offset..=tab.x.max + offset,
                y..=y + m::GROUP_TAB_HEIGHT,
            );
            let visible = rect.intersect(clip);
            if !visible.is_positive() {
                continue;
            }
            px::fill(&painter, rect, radius::S, tab.tint);
            let connection = Rect::from_min_max(
                pos2(rect.left(), rect.center().y),
                pos2(tab.strip_right + offset, area.top()),
            );
            px::fill(&painter, connection, 0.0, tab.tint);
            let response = ui.interact(
                visible,
                ui.scope_id().with(("mixer_group_fold", tab.group)),
                Sense::click(),
            );
            let operation = if tab.folded { "expand" } else { "collapse" };
            let label = lang.arrangement_group_fold(&tab.name, operation);
            response.widget_info(|| WidgetInfo::labeled(Role::Button, true, &label));
            w::accesskit(&response, |node| {
                node.set_expanded(!tab.folded);
                node.set_description(tab.count.clone());
            });
            Tip::new(&label).detail(&tab.count).attach(&response);
            if focus::ring_visible(&response) {
                focus::paint_ring(&painter, visible, radius::S);
            }
            let ink = color32(if response.hovered() {
                color::TEXT_WHITE
            } else {
                color::TEXT_1
            });
            let [w, h] = w::metrics::DROPDOWN_CARET;
            let center = pos2(rect.left() + m::GROUP_TAB_HEIGHT / 2.0, rect.center().y);
            let (size, caret) = if tab.folded {
                (vec2(h, w), icons::Caret::Right)
            } else {
                (vec2(w, h), icons::Caret::Down)
            };
            icons::paint_caret(&painter, Rect::from_center_size(center, size), caret, ink);
            let style = typography::LABEL;
            let count = w::styled_galley(ui, &tab.count, &style);
            let x = rect.left() + m::GROUP_TAB_HEIGHT;
            let name_room = rect.right()
                - x
                - count.size().x
                - 2.0 * space::SPACE_1
                - dot_width(tab.dots.len());
            let name = elided_galley(
                ui,
                &tab.name,
                fonts::font_id(&style),
                style.line_height,
                name_room.max(0.0),
            );
            let text_x = x + name.size().x + space::SPACE_1;
            let ppp = ui.pixels_per_point();
            painter.galley(w::text_pos(rect, &name, x, ppp), name, ink);
            let mut x = text_x;
            for &dot in &tab.dots {
                painter.circle_filled(
                    pos2(x + m::GROUP_DOT / 2.0, rect.center().y),
                    m::GROUP_DOT / 2.0,
                    dot,
                );
                x += m::GROUP_DOT + space::SPACE_0_5;
            }
            painter.galley(
                w::text_pos(rect, &count, x, ppp),
                count,
                color32(color::TEXT_2),
            );
            if response.clicked() {
                ctx.send(Action::Edit(EditAction::SetTrackProp {
                    tracks: vec![tab.group],
                    prop: TrackProp::Folded(!tab.folded),
                }));
            }
        }
    }
}

fn dot_width(n: usize) -> f32 {
    n as f32 * (m::GROUP_DOT + space::SPACE_0_5)
}

pub(super) fn header_tint(strip: &Strip) -> Color32 {
    color32(track::base_tint(
        strip.hue.unwrap_or_default(),
        color::SURFACE_1[0],
        crate::views::arrangement::metrics::GROUP_TINT_SHARE,
        strip.dim,
    ))
}
