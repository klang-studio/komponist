//! The T2 dock row: a segment of tabs, editor tools, and dock actions.

use egui::{
    Align, Color32, EventFilter, Key, Layout, Modifiers, Rect, Response, Role, Sense, Ui,
    UiBuilder, WidgetInfo, pos2, vec2,
};
use komponist_i18n::Lang;
use komponist_model::{ClipContent, Project};
use komponist_tokens::egui_support::color32;
use komponist_tokens::{Icon, TrackPalette, color, radius, size, space, typography};
use komponist_ui::icons::{self, Caret};
use komponist_ui::state::{self, State};
use komponist_ui::widgets::button::Button;
use komponist_ui::widgets::metrics as wm;
use komponist_ui::widgets::tabs::{segment_look, segmented_tab_frame};
use komponist_ui::widgets::tooltip::Tip;
use komponist_ui::{focus, px, widgets as w};

use crate::actions::{Action, UiAction};
use crate::keymap::Keymap;
use crate::metrics::dock as m;
use crate::ui_state::{DockTab, FocusArea, Panel, UiState};

const TABS: [DockTab; 3] = [DockTab::Editor, DockTab::Devices, DockTab::Mixer];

struct Tab {
    text: String,
    name: String,
    icon: Option<Icon>,
    ink: Option<Color32>,
}

fn editor_tab(project: &Project, state: &UiState, recording: Option<FocusArea>, t: Lang) -> Tab {
    if let Some(area) = recording {
        let title = t.dock_recording();
        let kind = if area == FocusArea::Waveform {
            t.audio_live_waveform()
        } else {
            t.dock_recording_kind()
        };
        return Tab {
            text: title.into(),
            name: t.dock_tab_title(title, kind),
            icon: None,
            ink: Some(color32(color::STATE_RECORD)),
        };
    }
    let Some((track, clip)) = state.editor.clip.and_then(|clip| project.find_clip(clip)) else {
        return Tab {
            text: t.dock_editor().into(),
            name: t.dock_editor().into(),
            icon: Some(Icon::ClipOutline),
            ink: None,
        };
    };
    let (kind, icon) = match clip.content {
        ClipContent::Midi(_) => (t.dock_piano_roll(), Icon::PianoRollTab),
        ClipContent::Step(_) => (t.dock_step_sequencer(), Icon::StepGrid),
        ClipContent::Audio(_) => (t.dock_waveform(), Icon::WaveformTab),
    };
    Tab {
        text: clip.name.clone(),
        name: t.dock_tab_title(&clip.name, kind),
        icon: Some(icon),
        ink: Some(color32(TrackPalette::new(track.hue.0).base)),
    }
}

/// Draws the tab segment and the actions, returning the space between them for the active view.
#[allow(clippy::too_many_arguments)] // The shell passes its read-only frame state and action queue.
pub fn tab_strip(
    ui: &mut Ui,
    rect: Rect,
    project: &Project,
    state: &UiState,
    recording: Option<FocusArea>,
    keymap: &Keymap,
    t: Lang,
    actions: &mut Vec<Action>,
) -> Rect {
    px::fill(ui.painter(), rect, 0.0, color32(color::SURFACE_1));
    let layout = &state.layout;
    let mut row = ui.new_child(
        UiBuilder::new()
            .max_rect(rect.shrink2(vec2(space::SPACE_2, 0.0)))
            .layout(Layout::left_to_right(Align::Center)),
    );
    let current = TABS.iter().position(|tab| *tab == layout.dock_tab).unwrap();
    let tabs = [
        editor_tab(project, state, recording, t),
        Tab {
            text: t.dock_devices().into(),
            name: t.dock_devices().into(),
            icon: Some(Icon::DeviceCards),
            ink: None,
        },
        Tab {
            text: t.dock_mixer().into(),
            name: t.dock_mixer().into(),
            icon: Some(Icon::Mixer),
            ink: None,
        },
    ];
    let bar = row.scope_id().with("dock-tabs");
    let limit = m::TAB_LABEL_MAX.min(rect.width() * m::TAB_LABEL_FRACTION);
    let segment = segmented_tab_frame(
        &mut row,
        t.dock_tabs(),
        |(_, focused)| *focused,
        |ui| {
            let mut selected = None;
            let mut focused = false;
            let mut focus_tab = None;
            for (index, tab) in tabs.iter().enumerate() {
                let active = index == current;
                let id = bar.with(index);
                let response = draw_tab(ui, id, tab, active, limit);
                if response.clicked() {
                    selected = Some(index);
                }
                if response.has_focus() {
                    focused = focus::is_visible(ui.ctx());
                    ui.memory_mut(|mem| {
                        mem.set_focus_lock_filter(
                            id,
                            EventFilter {
                                horizontal_arrows: true,
                                ..Default::default()
                            },
                        )
                    });
                    let direction = ui.input_mut(|input| {
                        i32::from(input.consume_key(Modifiers::NONE, Key::ArrowRight))
                            - i32::from(input.consume_key(Modifiers::NONE, Key::ArrowLeft))
                    });
                    if direction != 0 {
                        let next =
                            (index as i32 + direction).rem_euclid(TABS.len() as i32) as usize;
                        selected = Some(next);
                        focus_tab = Some(next);
                    }
                }
            }
            if let Some(next) = focus_tab {
                ui.memory_mut(|mem| mem.request_focus(bar.with(next)));
            }
            (selected, focused)
        },
    );
    if let Some(index) = segment.inner.0 {
        actions.push(Action::Ui(UiAction::SetDockTab(TABS[index])));
    }

    let mut trailing = ui.new_child(
        UiBuilder::new()
            .max_rect(rect.shrink2(vec2(m::ACTIONS_PADDING_RIGHT, 0.0)))
            .layout(Layout::right_to_left(Align::Center)),
    );
    trailing.spacing_mut().item_spacing.x = m::ACTIONS_GAP;
    let toggle = Action::Ui(UiAction::TogglePanel(Panel::Dock));
    let (name, caret) = if layout.dock_open {
        (t.dock_collapse(), Caret::Down)
    } else {
        (t.dock_expand(), Caret::Right)
    };
    let shortcut = keymap.label_for(&toggle, t);
    let collapse = caret_button(
        &mut trailing,
        name,
        caret,
        layout.dock_open,
        shortcut.as_deref(),
    );
    if collapse.clicked() {
        actions.push(toggle);
    }
    let tools_end = if layout.mixer_view {
        collapse.rect.left()
    } else {
        let max = Action::Ui(UiAction::ToggleDockMaximized);
        let maximized = layout.dock_open && layout.dock_maximized;
        let (icon, name, tip) = if maximized {
            (Icon::Minimize2, t.dock_maximized(), t.dock_restore_tip())
        } else {
            (Icon::Maximize2, t.dock_maximize(), t.dock_maximize_tip())
        };
        let shortcut = keymap.label_for(&max, t);
        let mut tip = Tip::new(tip);
        if let Some(sc) = shortcut.as_deref() {
            tip = tip.shortcut(sc);
        }
        let button = Button::icon(icon, name)
            .on(maximized)
            .compact()
            .frameless(1)
            .tip(tip);
        let maximize = trailing.add(button);
        if maximize.clicked() {
            actions.push(max);
        }
        maximize.rect.left()
    };

    let left = segment.response.rect.right() + space::SPACE_2;
    let right = (tools_end - space::SPACE_2).max(left);
    if layout.dock_open
        && (layout.dock_tab != DockTab::Editor
            || state.editor.clip.is_some()
            || recording.is_some())
    {
        let span = egui::Rangef::new(
            rect.center().y - size::CONTROL_COMPACT / 2.0,
            rect.center().y + size::CONTROL_COMPACT / 2.0,
        );
        for x in [left, right] {
            px::vline(ui.painter(), x, span, color32(color::LINE_1));
        }
    }
    px::hline(
        ui.painter(),
        rect.x_range(),
        rect.bottom() - px::line_width(ui.pixels_per_point()),
        color32(color::SURFACE_0),
    );
    if layout.dock_open && state.focus.in_dock() {
        px::hline(
            ui.painter(),
            rect.x_range(),
            rect.top(),
            color32(color::ACCENT),
        );
    }
    Rect::from_min_max(pos2(left, rect.top()), pos2(right, rect.bottom()))
}

fn draw_tab(ui: &mut Ui, id: egui::Id, tab: &Tab, active: bool, max_label: f32) -> Response {
    let galley = active.then(|| {
        let style = typography::SMALL;
        crate::views::elided_galley(
            ui,
            &tab.text,
            w::font_at(&style, wm::MEDIUM),
            style.line_height,
            max_label,
        )
    });
    let text_width = galley.as_ref().map_or(0.0, |g| g.size().x + space::SPACE_1);
    let width = m::TAB_ICON + text_width + 2.0 * space::SPACE_2;
    let (_, rect) = ui.allocate_space(vec2(width, size::CONTROL_COMPACT));
    let sense = if active { Sense::click() } else { Sense::CLICK };
    let response = ui.interact(rect, id, sense);
    response.widget_info(|| WidgetInfo::selected(Role::Tab, true, active, &tab.name));
    w::accesskit(&response, |node| node.set_selected(active));
    Tip::new(&tab.name).attach(&response);
    let look = segment_look(active, State::of(ui, &response));
    if let Some(fill) = look.fill {
        px::fill(ui.painter(), rect, radius::S, fill);
    }
    let center = pos2(
        rect.left() + space::SPACE_2 + m::TAB_ICON / 2.0,
        rect.center().y,
    );
    let ink = tab.ink.unwrap_or(look.text);
    if let Some(icon) = tab.icon {
        icons::paint_in(
            ui,
            Rect::from_center_size(center, vec2(m::TAB_ICON, m::TAB_ICON)),
            icon,
            ink,
        );
    } else {
        ui.painter().circle_filled(
            center,
            komponist_ui::widgets::tabs::dock_metrics::RECORD_DOT / 2.0,
            ink,
        );
    }
    if let Some(galley) = galley {
        let x = rect.left() + space::SPACE_2 + m::TAB_ICON + space::SPACE_1;
        let pos = w::text_pos(rect, &galley, x, ui.pixels_per_point());
        ui.painter().galley(pos, galley, look.text);
    }
    response
}

/// The 20 × 20 caret button: ▾ collapses an open dock, ▴ opens a collapsed one.
fn caret_button(
    ui: &mut Ui,
    name: &str,
    caret: Caret,
    open: bool,
    shortcut: Option<&str>,
) -> Response {
    let side = size::CONTROL_COMPACT;
    let (rect, response) = ui.allocate_exact_size(vec2(side, side), Sense::click());
    let st = State::of(ui, &response);
    let painter = ui.painter();
    if st.hovered || st.pressed {
        px::fill(
            painter,
            rect,
            komponist_tokens::radius::M,
            state::surface(if st.pressed { 3 } else { 2 }),
        );
    }
    let ink = state::text_for(color::TEXT_2, st);
    let [cw, ch] = wm::CARET;
    let r = px::snap_rect(
        Rect::from_center_size(rect.center(), vec2(cw, ch)),
        ui.pixels_per_point(),
    );
    if open {
        icons::paint_caret(painter, r, caret, ink);
    } else {
        // ▴: the caret turned up (`borderBottom` in `dockView`).
        let points = vec![
            r.left_bottom(),
            r.right_bottom(),
            pos2(r.center().x, r.top()),
        ];
        painter.add(egui::Shape::convex_polygon(points, ink, egui::Stroke::NONE));
    }
    if st.focused {
        focus::paint_ring(painter, rect, komponist_tokens::radius::M);
    }
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
    komponist_ui::widgets::accesskit(&response, |n| n.set_expanded(open));
    let tip = match shortcut {
        Some(sc) => Tip::new(name).shortcut(sc),
        None => Tip::new(name),
    };
    tip.attach(&response);
    response
}
