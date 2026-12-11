//! The H2 project and transport header.

use std::sync::Arc;

use egui::{
    Align, CornerRadius, CursorIcon, Layout, Mesh, Painter, Rect, Response, Role, Sense, Stroke,
    Ui, UiBuilder, WidgetInfo, pos2, vec2,
};
use komponist_audio::AudioState;
use komponist_engine::TransportState;
use komponist_i18n::Lang;
use komponist_model::edits::ProjectProp;
use komponist_model::format::{fmt_pos, fmt_time};
use komponist_model::{Meter as TimeSignature, Project, Tempo, Tick};
use komponist_session::spectrum::{F_MAX, F_MIN};
use komponist_tokens::egui_support::color32;
use komponist_tokens::{Icon, color, radius, size, space, typography};
use komponist_ui::state::{self, State};
use komponist_ui::widgets::button::Button;
use komponist_ui::widgets::context_menu::{ContextMenu, Entry};
use komponist_ui::widgets::meter::{Meter, Orientation, Style as MeterStyle};
use komponist_ui::widgets::number_field::NumberField;
use komponist_ui::widgets::surface;
use komponist_ui::widgets::tabs::{Item as SegmentItem, Segmented};
use komponist_ui::widgets::tooltip::Tip;
use komponist_ui::widgets::{self as w, metrics as wm};
use komponist_ui::{focus, fonts, icons, px};

use crate::actions::{
    Action, EditAction, ProjectAction, SettingsAction, TransportAction, UiAction,
};
use crate::application_menu::{Item as MenuItem, Snapshot};
use crate::keymap::Keymap;
use crate::master_scope::{MasterDisplay, Picture};
use crate::meters::Meters;
use crate::metrics::transport as m;

/// The DAW's name on the start screen and in the window title (ARCHITECTURE §13.6).
pub const WORDMARK: &str = komponist_ui::WORDMARK;

/// What the transport bar shows.
pub struct TransportModel<'a> {
    /// The project (name, tempo, meter, loop, metronome, count-in).
    pub project: &'a Arc<Project>,
    /// Unsaved changes.
    pub dirty: bool,
    /// Localized edit names for the history controls.
    pub undo: Option<&'a str>,
    pub redo: Option<&'a str>,
    /// Whether the centre is showing the mixer.
    pub mixer: bool,
    /// Unsaved-project audio files awaiting the first project save.
    pub provisional_recordings: Option<&'a std::path::Path>,
    /// Transport state.
    pub state: TransportState,
    /// Playhead.
    pub playhead: Tick,
    /// CPU load, 1.0 = the whole buffer period.
    pub cpu: f32,
    /// The audio system's state.
    pub audio: &'a AudioState,
    /// Shortcut labels.
    pub keymap: &'a Keymap,
    /// The language of the bar's texts.
    pub lang: Lang,
    /// What the master display shows (the settings' choice).
    pub master_display: MasterDisplay,
    /// Shared localized projections and installed-backend ownership.
    pub menu: &'a Snapshot,
}

impl TransportModel<'_> {
    /// Play and record work (an output runs).
    pub fn audio_ok(&self) -> bool {
        !matches!(self.audio, AudioState::NoDevice { .. })
    }
}

/// H2 removes the optional controls in order until the centre fits.
struct Header {
    hidden: u8,
    left_width: f32,
    centre_width: f32,
    right_width: f32,
    provisional_width: f32,
}

impl Header {
    fn new(ui: &Ui, width: f32, model: &TransportModel<'_>) -> Self {
        let minimum = width <= crate::metrics::layout::MIN_WINDOW[0];
        let cpu = text_width(ui, model.lang.transport_cpu(), &typography::LABEL)
            + m::CPU_VALUE_WIDTH
            + m::CPU_BAR[0]
            + 2.0 * space::SPACE_2;
        let device = if model.audio_ok() {
            0.0
        } else {
            no_device_width(ui, model.lang) + m::GUTTER
        };
        let provisional = if model.provisional_recordings.is_some() {
            text_width(
                ui,
                model.lang.audio_recordings_provisional(),
                &typography::VALUE_S,
            ) + 2.0 * space::SPACE_2
        } else {
            0.0
        };
        let mut layout = Self {
            hidden: 0,
            left_width: 0.0,
            centre_width: 0.0,
            right_width: 0.0,
            provisional_width: provisional,
        };
        for hidden in if minimum { 5..=5 } else { 0..=5 } {
            layout.hidden = hidden;
            let undo = if layout.undo() {
                2.0 * size::CONTROL + space::SPACE_1 + m::GUTTER
            } else {
                0.0
            };
            layout.left_width = m::PROJECT_WIDTH + m::GUTTER + undo + layout.view_width();
            layout.centre_width = 7.0 * m::BUTTON[0]
                + 5.0 * space::SPACE_1
                + 2.0 * m::GUTTER
                + layout.display_width();
            layout.right_width = m::MASTER_METER_LENGTH
                + device
                + if layout.cpu() { cpu + m::GUTTER } else { 0.0 }
                + if layout.scope() {
                    m::SCOPE_WIDTH + m::GUTTER
                } else {
                    0.0
                }
                + if provisional > 0.0 {
                    provisional + m::GUTTER
                } else {
                    0.0
                };
            if layout.centre_width
                + 2.0 * (layout.left_width.max(layout.right_width) + 2.0 * m::GUTTER)
                <= width
            {
                break;
            }
        }
        let remaining =
            width - layout.left_width - layout.centre_width - layout.right_width - 4.0 * m::GUTTER;
        if remaining < 0.0 && provisional > 0.0 {
            layout.provisional_width = size::CONTROL;
            layout.right_width -= provisional - layout.provisional_width;
        }
        layout
    }

    fn cpu(&self) -> bool {
        self.hidden < 1
    }
    fn scope(&self) -> bool {
        self.hidden < 2
    }
    fn time(&self) -> bool {
        self.hidden < 3
    }
    fn view_labels(&self) -> bool {
        self.hidden < 4
    }
    fn undo(&self) -> bool {
        self.hidden < 5
    }
    fn view_width(&self) -> f32 {
        m::VIEW_WIDTH[usize::from(self.view_labels())]
    }
    fn position_width(&self) -> f32 {
        if self.time() {
            m::DISPLAY_WIDTHS[0]
        } else {
            m::DISPLAY_WIDTHS[0] - space::SPACE_2
        }
    }
    fn display_width(&self) -> f32 {
        self.position_width() + m::DISPLAY_WIDTHS[1] + m::DISPLAY_WIDTHS[2]
    }
}

fn text_width(ui: &Ui, text: &str, style: &typography::TypeStyle) -> f32 {
    ui.painter()
        .layout_job(fonts::layout_job(text, style, egui::Color32::PLACEHOLDER))
        .size()
        .x
        .ceil()
}

/// Draws the three H2 groups independently so changes to the status group cannot move the transport.
pub fn show(
    ui: &mut Ui,
    rect: Rect,
    model: &TransportModel<'_>,
    meters: &mut Meters,
    actions: &mut Vec<Action>,
) {
    px::fill(ui.painter(), rect, 0.0, color32(color::SURFACE_1));
    let frame = Header::new(ui, rect.width(), model);
    let inner = rect.shrink2(vec2(m::GUTTER, 0.0));
    let group =
        |left, width| Rect::from_min_size(pos2(left, inner.top()), vec2(width, inner.height()));
    let left = group(inner.left(), frame.left_width);
    let right = group(inner.right() - frame.right_width, frame.right_width);
    let lower = left.right() + m::GUTTER;
    let upper = (right.left() - m::GUTTER - frame.centre_width).max(lower);
    let minimum = crate::metrics::layout::MIN_WINDOW[0];
    let centre_x = if rect.width() < minimum {
        lower + frame.centre_width / 2.0
    } else if rect.width() == minimum {
        rect.left() + rect.width() * m::COMPACT_CENTRE
    } else {
        rect.center().x
    };
    let centre = group(
        (centre_x - frame.centre_width / 2.0).clamp(lower, upper),
        frame.centre_width,
    );

    let mut left = header_row(
        ui,
        left,
        "project-tools",
        Layout::left_to_right(Align::Center),
    );
    let project = project_button(&mut left, model);
    menu(&project, model, actions);
    left.add_space(m::GUTTER - space::SPACE_1);
    if frame.undo() {
        history(&mut left, model, actions);
        left.add_space(m::GUTTER - space::SPACE_1);
    }
    let segment = Rect::from_min_size(
        pos2(left.next_widget_position().x, inner.top()),
        vec2(frame.view_width(), inner.height()),
    );
    view_switch(&mut left, segment, &frame, model, actions);

    let mut centre = header_row(
        ui,
        centre,
        "transport-controls",
        Layout::left_to_right(Align::Center),
    );
    transport_buttons(&mut centre, model, actions);
    centre.add_space(m::GUTTER - space::SPACE_1);
    display(&mut centre, &frame, model, actions);
    centre.add_space(m::GUTTER - space::SPACE_1);
    toggles(&mut centre, model, actions);

    let mut right = header_row(
        ui,
        right,
        "audio-status",
        Layout::right_to_left(Align::Center),
    );
    right.spacing_mut().item_spacing.x = m::GUTTER;
    let meter = right.add(
        Meter::new(
            &mut meters.master,
            Meters::NO_PEAKS,
            model.lang.transport_master(),
        )
        .style(MeterStyle {
            orientation: Orientation::Horizontal,
            bar_width: m::MASTER_METER_BAR,
            ..MeterStyle::HEADER
        })
        .length(m::MASTER_METER_LENGTH),
    );
    if frame.cpu() {
        cpu(&mut right, model);
    } else {
        let detail = model
            .lang
            .transport_cpu_detail(cpu_text(model.cpu, model.lang));
        Tip::new(model.lang.transport_master())
            .detail(&detail)
            .attach(&meter);
    }
    if frame.scope() {
        master_scope(&mut right, model, meters, actions);
    }
    if !model.audio_ok() {
        no_device_chip(&mut right, model.lang);
    }
    if let Some(folder) = model.provisional_recordings {
        let (chip, _) =
            right.allocate_exact_size(vec2(frame.provisional_width, size::CONTROL), Sense::hover());
        provisional_chip(&mut right, model.lang, folder, chip);
    }
}

fn header_row(ui: &mut Ui, rect: Rect, id: &'static str, layout: Layout) -> Ui {
    let mut row = ui.new_child(UiBuilder::new().max_rect(rect).id_salt(id).layout(layout));
    row.spacing_mut().item_spacing.x = space::SPACE_1;
    row
}

fn history(ui: &mut Ui, model: &TransportModel<'_>, actions: &mut Vec<Action>) {
    let t = model.lang;
    for (icon, label, detail, action) in [
        (Icon::Undo, t.transport_undo(), model.undo, EditAction::Undo),
        (Icon::Redo, t.transport_redo(), model.redo, EditAction::Redo),
    ] {
        let action = Action::Edit(action);
        let key = model.keymap.label_for(&action, t);
        let mut tip = Tip::new(label);
        if let Some(detail) = detail {
            tip = tip.detail(detail);
        }
        if let Some(key) = key.as_deref() {
            tip = tip.shortcut(key);
        }
        if ui
            .add_enabled(
                detail.is_some(),
                Button::icon(icon, label).frameless(1).tip(tip),
            )
            .clicked()
        {
            actions.push(action);
        }
    }
}

fn view_switch(
    ui: &mut Ui,
    rect: Rect,
    header: &Header,
    model: &TransportModel<'_>,
    actions: &mut Vec<Action>,
) {
    let t = model.lang;
    let labels = [t.shell_arrangement(), t.dock_mixer()];
    let items = labels.map(SegmentItem::new);
    let action = Action::Ui(UiAction::ToggleMixer);
    let key = model.keymap.label_for(&action, t);
    let tips = labels.map(|label| {
        let tip = Tip::new(label);
        if let Some(key) = key.as_deref() {
            tip.shortcut(key)
        } else {
            tip
        }
    });
    let mut selected = usize::from(model.mixer);
    let mut row = header_row(
        ui,
        rect,
        "centre-view",
        Layout::left_to_right(Align::Center),
    );
    let segments = Segmented::new(t.transport_view(), &mut selected, &items)
        .icons(&[Icon::ArrangementView, Icon::Mixer])
        .icon_labels(header.view_labels())
        .tips(&tips)
        .plastic();
    let segments = if header.view_labels() {
        segments
    } else {
        segments.equal_width()
    };
    if row.add(segments).changed() {
        actions.push(action);
    }
}

/// A live readout for AccessKit (`Role::Status`): `name` with the current `value`
/// ("Position" = "10.2.120").
fn readout(ui: &Ui, rect: Rect, name: &str, value: &str) -> Response {
    let id = ui.scope_id().with(("komponist_readout", name));
    let response = ui.interact(rect, id, Sense::hover());
    response.widget_info(|| {
        let mut info = WidgetInfo::labeled(Role::Status, true, name);
        info.current_text_value = Some(value.to_owned());
        info
    });
    response
}

/// A static text for AccessKit (`Role::Label`, the text as its value).
fn text_node(ui: &Ui, rect: Rect, key: &str, text: &str) -> Response {
    let id = ui.scope_id().with(("komponist_text", key));
    let response = ui.interact(rect, id, Sense::hover());
    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, text));
    response
}

fn project_button(ui: &mut Ui, model: &TransportModel<'_>) -> Response {
    let enabled = model.menu.project.iter().any(|item| item.enabled);
    let (rect, response) = ui.allocate_exact_size(
        vec2(m::PROJECT_WIDTH, m::BUTTON[1]),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let state = State::of(ui, &response);
    let painter = ui.painter();
    surface::plastic(painter, rect, radius::M, state::surface_for(2, state));
    let tile = Rect::from_min_size(
        pos2(
            rect.left() + space::SPACE_2,
            rect.center().y - size::ICON / 2.0,
        ),
        vec2(size::ICON, size::ICON),
    );
    px::fill(painter, tile, radius::S, color32(color::ACCENT));
    let mark = w::styled_galley(ui, "k", &typography::LABEL);
    painter.galley(
        w::text_pos_centered(tile, &mark, ui.pixels_per_point()),
        mark,
        color32(color::TEXT_1),
    );
    let caret = Rect::from_center_size(
        pos2(rect.right() - space::SPACE_3, rect.center().y),
        vec2(wm::CARET[0], wm::CARET[1]),
    );
    icons::paint_caret(painter, caret, icons::Caret::Down, color32(color::TEXT_3));
    let name_x = tile.right() + space::SPACE_2;
    let room = caret.left()
        - space::SPACE_1
        - name_x
        - if model.dirty {
            m::DIRTY_DOT + space::SPACE_1
        } else {
            0.0
        };
    let galley = crate::views::elided_galley(
        ui,
        &model.project.name,
        fonts::font_id(&typography::UI),
        typography::UI.line_height,
        room,
    );
    let dot_x = name_x + galley.size().x + space::SPACE_1 + m::DIRTY_DOT / 2.0;
    painter.galley(
        w::text_pos(rect, &galley, name_x, ui.pixels_per_point()),
        galley,
        color32(color::TEXT_1),
    );
    if model.dirty {
        painter.circle_filled(
            pos2(dot_x, rect.center().y),
            m::DIRTY_DOT / 2.0,
            color32(color::TEXT_3),
        );
    }
    if state.focused && enabled {
        focus::paint_ring(painter, rect, radius::M);
    }
    response
        .widget_info(|| WidgetInfo::labeled(Role::Button, enabled, model.lang.transport_menu()));
    let project = if model.dirty {
        model.lang.transport_project_unsaved(&model.project.name)
    } else {
        model.project.name.clone()
    };
    Tip::new(&project).attach(&response);
    response
}

fn provisional_chip(ui: &mut Ui, t: Lang, folder: &std::path::Path, rect: Rect) {
    let painter = ui.painter();
    let text = t.audio_recordings_provisional();
    let g = w::styled_galley(ui, text, &typography::VALUE_S);
    let response = ui.interact(
        rect,
        ui.scope_id().with("provisional_recordings"),
        Sense::hover(),
    );
    px::fill(
        ui.painter(),
        rect,
        radius::S,
        color32(color::STATE_RECORD_SURFACE),
    );
    if rect.width() > size::CONTROL {
        let x = rect.left() + space::SPACE_2;
        painter.galley(
            w::text_pos(rect, &g, x, ui.pixels_per_point()),
            g,
            color32(color::STATE_RECORD_INK),
        );
    } else {
        painter.circle_filled(
            rect.center(),
            m::DIRTY_DOT / 2.0,
            color32(color::STATE_RECORD_INK),
        );
    }
    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, text));
    let detail = t.audio_recordings_provisional_tip(folder.display());
    Tip::new(text).detail(&detail).attach(&response);
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Shape {
    Start,
    Play,
    Stop,
    Record,
}

/// Play, Stop or Record: 30 × 28, `radius.m`, the shape centred (`tp` `playS`, `recS`); plastic
/// on `surface.4` (button reference design, owner, 2026-12-10).
fn shape_button(
    ui: &mut Ui,
    shape: Shape,
    model: &TransportModel<'_>,
    name: &str,
    shortcut: Option<String>,
) -> Response {
    let enabled = matches!(shape, Shape::Start | Shape::Stop) || model.audio_ok();
    let (rect, response) = ui.allocate_exact_size(
        vec2(m::BUTTON[0], m::BUTTON[1]),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let mut st = State::of(ui, &response);
    st.disabled |= !enabled;
    let playing = model.state != TransportState::Stopped;
    let recording = model.state == TransportState::Recording;
    let count_in = model.state == TransportState::CountIn;
    let (fill, ink, on) = match shape {
        Shape::Play => (
            state::surface_for(if playing { 5 } else { 4 }, st),
            if st.disabled {
                color32(color::TEXT_4)
            } else if playing {
                color32(color::STATE_PLAY)
            } else {
                state::text_for(color::TEXT_2, st)
            },
            playing,
        ),
        Shape::Start | Shape::Stop => (
            state::surface_for(4, st),
            state::text_for(color::TEXT_2, st),
            false,
        ),
        Shape::Record => (
            if st.disabled {
                color32(color::SURFACE_2)
            } else if recording {
                color32(color::STATE_RECORD)
            } else if count_in {
                color32(color::STATE_RECORD_SURFACE)
            } else {
                state::surface_for(4, st)
            },
            if st.disabled {
                color32(color::TEXT_4)
            } else if recording {
                color32(color::TEXT_1)
            } else {
                color32(color::STATE_RECORD)
            },
            recording || count_in,
        ),
    };
    let painter = ui.painter();
    surface::plastic(painter, rect, radius::M, fill);
    let c = surface::ink_rect(rect).center();
    match shape {
        Shape::Start => icons::paint(ui, surface::ink_rect(rect), Icon::TransportStart, ink),
        Shape::Play => {
            let [tw, th] = m::PLAY_TRIANGLE;
            let r = Rect::from_center_size(
                pos2(c.x + m::PLAY_TRIANGLE_OFFSET / 2.0, c.y),
                vec2(tw, th),
            );
            icons::paint_play(painter, r, ink);
        }
        Shape::Stop => {
            icons::paint_stop(
                painter,
                Rect::from_center_size(c, vec2(m::STOP_SQUARE, m::STOP_SQUARE)),
                ink,
            );
        }
        Shape::Record => {
            icons::paint_record(
                painter,
                Rect::from_center_size(c, vec2(m::RECORD_DOT, m::RECORD_DOT)),
                ink,
            );
        }
    }
    if st.focused && !st.disabled {
        focus::paint_ring(painter, rect, radius::M);
    }
    response.widget_info(|| {
        if matches!(shape, Shape::Start | Shape::Stop) {
            WidgetInfo::labeled(Role::Button, enabled, name)
        } else {
            WidgetInfo::selected(Role::Button, enabled, on, name)
        }
    });
    let tip = match &shortcut {
        Some(sc) => Tip::new(name).shortcut(sc),
        None => Tip::new(name),
    };
    tip.attach(&response);
    response
}

fn transport_buttons(ui: &mut Ui, model: &TransportModel<'_>, actions: &mut Vec<Action>) {
    let t = model.lang;
    let label = |a: TransportAction| model.keymap.label_for(&Action::Transport(a), t);
    if shape_button(
        ui,
        Shape::Start,
        model,
        t.transport_start(),
        label(TransportAction::GoToStart),
    )
    .clicked()
    {
        actions.push(Action::Transport(TransportAction::GoToStart));
    }
    if shape_button(
        ui,
        Shape::Play,
        model,
        t.transport_play(),
        label(TransportAction::TogglePlay),
    )
    .clicked()
    {
        actions.push(Action::Transport(TransportAction::TogglePlay));
    }
    if shape_button(ui, Shape::Stop, model, t.transport_stop(), None).clicked() {
        actions.push(Action::Transport(TransportAction::Stop));
    }
    if shape_button(
        ui,
        Shape::Record,
        model,
        t.transport_record(),
        label(TransportAction::ToggleRecord),
    )
    .clicked()
    {
        actions.push(Action::Transport(TransportAction::ToggleRecord));
    }
}

fn toggles(ui: &mut Ui, model: &TransportModel<'_>, actions: &mut Vec<Action>) {
    let p = model.project;
    let t = model.lang;
    // Icon toggles: the German label stays the AccessKit name, the tooltip carries it with the
    // shortcut. The count-in shows its bar count beside the icon only while it is on; the room
    // for the digit stays reserved while it is off, so the bar does not jump (owner, 2026-11-15).
    let bars = p.count_in_bars;
    let bars_text = bars.max(1).to_string();
    let count_in_tip = if bars > 0 {
        t.transport_count_in_tip(i64::from(bars))
    } else {
        t.transport_count_in_off_tip().to_owned()
    };
    let items = [
        (
            Icon::Repeat,
            t.transport_loop(),
            p.loop_on,
            TransportAction::ToggleLoop,
            None,
        ),
        (
            Icon::Metronome,
            t.transport_metronome(),
            p.metronome,
            TransportAction::ToggleMetronome,
            None,
        ),
        (
            Icon::Timer,
            t.transport_count_in(),
            bars > 0,
            TransportAction::ToggleCountIn,
            Some(bars_text.as_str()),
        ),
    ];
    for (icon, name, on, action, badge) in items {
        let action = Action::Transport(action);
        let shortcut = model.keymap.label_for(&action, t);
        let mut tip = Tip::new(if badge.is_some() { &count_in_tip } else { name });
        if let Some(sc) = shortcut.as_deref() {
            tip = tip.shortcut(sc);
        }
        if icon_toggle(ui, icon, name, on, badge.filter(|_| on), tip).clicked() {
            actions.push(action);
        }
    }
}

/// Loop, metronome or count-in (button reference design, owner, 2026-12-10): a plastic
/// [`m::BUTTON`] button like Play, `accent` while `on` (`accent.hover` under the pointer) with the
/// icon in `text.white`, otherwise `surface.4` with the icon in `text.2`. `badge` (the count-in's
/// bars) stands superscript in the top-right corner, [`m::BADGE_INSET`] in.
fn icon_toggle(
    ui: &mut Ui,
    icon: Icon,
    name: &str,
    on: bool,
    badge: Option<&str>,
    tip: Tip<'_>,
) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(m::BUTTON[0], m::BUTTON[1]), Sense::click());
    let st = State::of(ui, &response);
    let (fill, ink) = if on {
        let fill = if st.hovered || st.pressed {
            color::ACCENT_HOVER
        } else {
            color::ACCENT
        };
        (color32(fill), color32(color::TEXT_WHITE))
    } else {
        (
            state::surface_for(4, st),
            state::text_for(color::TEXT_2, st),
        )
    };
    surface::plastic(ui.painter(), rect, radius::M, fill);
    let mut glyph = surface::ink_rect(rect);
    if let Some(badge) = badge {
        let galley = w::styled_galley(ui, badge, &typography::VALUE_S);
        // A count wider than one digit pushes the icon left by three quarters of the extra
        // width and the count closer to the edge, so the two do not touch ("12").
        let digit = w::styled_galley(ui, "8", &typography::VALUE_S).size().x;
        let extra = (galley.size().x - digit).max(0.0);
        glyph = glyph.translate(vec2(-0.75 * extra, 0.0));
        let [right, top] = if extra > 0.0 {
            m::BADGE_INSET_WIDE
        } else {
            m::BADGE_INSET
        };
        let pos = pos2(rect.right() - right - galley.size().x, rect.top() + top);
        ui.painter().galley(pos, galley, ink);
    }
    icons::paint(ui, glyph, icon, ink);
    if st.focused {
        focus::paint_ring(ui.painter(), rect, radius::M);
    }
    response.widget_info(|| WidgetInfo::selected(Role::Button, true, on, name));
    tip.attach(&response);
    response
}

/// Position and time: `fmt_pos` padded ("10.2.120", stable width), time `fmt_time`.
pub fn position_texts(project: &Project, playhead: Tick) -> (String, String) {
    let map = project.tempo_map();
    (
        fmt_pos(playhead, project.meter),
        fmt_time(map.tick_to_seconds(playhead)),
    )
}

fn display(ui: &mut Ui, header: &Header, model: &TransportModel<'_>, actions: &mut Vec<Action>) {
    let (rect, _) = ui.allocate_exact_size(
        vec2(header.display_width(), m::DISPLAY_HEIGHT),
        Sense::hover(),
    );
    px::fill(ui.painter(), rect, radius::M, color32(color::WELL));
    let [_, tempo_width, meter_width] = m::DISPLAY_WIDTHS;
    let cell = |offset, width| {
        Rect::from_min_size(
            pos2(rect.left() + offset, rect.top()),
            vec2(width, rect.height()),
        )
    };
    let position_width = header.position_width();
    let tempo_cell = cell(position_width, tempo_width);
    let meter_cell = cell(position_width + tempo_width, meter_width);
    position(ui, cell(0.0, position_width), model, header.time());
    for cell in [tempo_cell, meter_cell] {
        px::vline(
            ui.painter(),
            cell.left(),
            cell.y_range().shrink(space::SPACE_1),
            color32(color::LINE_1),
        );
    }
    let mut tempo_ui = display_field(
        ui,
        tempo_cell,
        model.lang.transport_tempo_caption(),
        "tempo",
    );
    tempo(
        &mut tempo_ui,
        model,
        actions,
        tempo_cell.width() - 2.0 * m::DISPLAY_INSET,
    );
    let mut meter_ui = display_field(
        ui,
        meter_cell,
        model.lang.transport_meter_caption(),
        "meter",
    );
    meter_box(
        &mut meter_ui,
        model,
        actions,
        meter_cell.width() - 2.0 * m::DISPLAY_INSET,
    );
}

fn caption(ui: &Ui, rect: Rect, text: &str) {
    let galley = ui.painter().layout_job(fonts::layout_job(
        text,
        &typography::VALUE_S,
        egui::Color32::PLACEHOLDER,
    ));
    ui.painter().galley(
        w::text_pos_centered(rect, &galley, ui.pixels_per_point()),
        galley,
        color32(color::TEXT_3),
    );
}

fn display_field(ui: &mut Ui, cell: Rect, label: &str, id: &'static str) -> Ui {
    let bottom = cell.top() + size::CONTROL;
    let caption_rect = Rect::from_min_max(pos2(cell.left(), bottom), cell.max);
    caption(ui, caption_rect, label);
    let field = Rect::from_min_max(
        cell.min + vec2(m::DISPLAY_INSET, 0.0),
        pos2(cell.right() - m::DISPLAY_INSET, bottom),
    );
    header_row(ui, field, id, Layout::left_to_right(Align::Center))
}

fn position(ui: &Ui, rect: Rect, model: &TransportModel<'_>, show_time: bool) {
    let (position, time) = position_texts(model.project, model.playhead);
    let recording = matches!(
        model.state,
        TransportState::Recording | TransportState::CountIn
    );
    let value = if show_time {
        Rect::from_min_size(rect.min, vec2(rect.width(), size::CONTROL))
    } else {
        rect
    };
    let galley = ui.painter().layout_job(fonts::layout_job(
        &position,
        &typography::HEADER_POSITION,
        egui::Color32::PLACEHOLDER,
    ));
    let ink = if recording {
        color::STATE_RECORD
    } else {
        color::TEXT_1
    };
    ui.painter().galley(
        w::text_pos_centered(value, &galley, ui.pixels_per_point()),
        galley,
        color32(ink),
    );
    readout(ui, value, model.lang.transport_position(), &position);
    if show_time {
        let field = Rect::from_min_max(pos2(rect.left(), value.bottom()), rect.max);
        caption(ui, field, &time);
        readout(ui, field, model.lang.transport_time(), &time);
    }
}

fn edit_project_field(
    response: &Response,
    label: &str,
    value: ProjectProp,
    actions: &mut Vec<Action>,
) {
    if response.drag_started() {
        actions.push(Action::Edit(EditAction::BeginGesture {
            label: label.to_owned(),
        }));
    }
    if response.changed() {
        actions.push(Action::Edit(EditAction::SetProjectProp(value)));
    }
    if response.drag_stopped() {
        actions.push(Action::Edit(EditAction::EndGesture));
    }
}

fn tempo(ui: &mut Ui, model: &TransportModel<'_>, actions: &mut Vec<Action>, width: f32) {
    let mut bpm = model.project.tempo.bpm;
    let response = ui.add(
        NumberField::new(&mut bpm, model.lang.transport_tempo())
            .range(Tempo::MIN_BPM..=Tempo::MAX_BPM)
            .step(0.5)
            .decimals(2)
            .default_value(Tempo::DEFAULT.bpm)
            .width(width),
    );
    edit_project_field(
        &response,
        "undo-tempo",
        ProjectProp::Tempo(Tempo::new(bpm)),
        actions,
    );
}

// Each supported denominator has one block of 32 consecutive numerators. The existing
// number field can drag through valid meter values and accept a complete signature in text.
const METER_NUMERATORS: u8 = 32;
const METER_DENOMINATORS: [u8; 5] = [1, 2, 4, 8, 16];

fn meter_index(meter: TimeSignature) -> Option<u8> {
    let denominator = METER_DENOMINATORS
        .iter()
        .position(|&den| den == meter.den)? as u8;
    (1..=METER_NUMERATORS)
        .contains(&meter.num)
        .then(|| denominator * METER_NUMERATORS + meter.num - 1)
}

fn meter_value(index: u8) -> TimeSignature {
    TimeSignature {
        num: index % METER_NUMERATORS + 1,
        den: METER_DENOMINATORS[usize::from(index / METER_NUMERATORS)],
    }
}

fn meter_box(ui: &mut Ui, model: &TransportModel<'_>, actions: &mut Vec<Action>, width: f32) {
    let default = meter_index(TimeSignature::FOUR_FOUR).unwrap();
    let mut index = meter_index(model.project.meter).unwrap_or(default);
    let response = ui.add(
        NumberField::new(&mut index, model.lang.transport_meter())
            .range(0.0..=f64::from(METER_NUMERATORS * METER_DENOMINATORS.len() as u8 - 1))
            .step(1.0)
            .default_value(f64::from(default))
            .width(width)
            .format(|value| {
                let meter = meter_value(value as u8);
                format!("{}/{}", meter.num, meter.den)
            })
            .parse(|value| {
                let (num, den) = value.split_once('/')?;
                let meter = TimeSignature {
                    num: num.trim().parse().ok()?,
                    den: den.trim().parse().ok()?,
                };
                meter_index(meter).map(f64::from)
            }),
    );
    edit_project_field(
        &response,
        "undo-change-project",
        ProjectProp::Meter(meter_value(index)),
        actions,
    );
}

/// CPU load as shown: "18 %" ("18%" in English).
pub fn cpu_text(load: f32, t: Lang) -> String {
    let pct = if load.is_finite() {
        (load * 100.0).round().max(0.0)
    } else {
        0.0
    };
    t.transport_cpu_value(format!("{pct:.0}"))
}

fn cpu(ui: &mut Ui, model: &TransportModel<'_>) {
    let (load, t) = (model.cpu, model.lang);
    // Right-to-left layout: value, bar, label.
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.x = space::SPACE_2;
        let text = cpu_text(load, t);
        let value = w::styled_galley(ui, &text, &typography::VALUE_S);
        let (vr, _) =
            ui.allocate_exact_size(vec2(m::CPU_VALUE_WIDTH, size::CONTROL), Sense::hover());
        let pos = w::text_pos(vr, &value, vr.left(), ui.pixels_per_point());
        ui.painter().galley(pos, value, color32(color::TEXT_3));

        let [bw, bh] = m::CPU_BAR;
        let (br, _) = ui.allocate_exact_size(vec2(bw, size::CONTROL), Sense::hover());
        let bar = Rect::from_center_size(br.center(), vec2(bw, bh));
        // Fully rounded ends on the bar and the fill (owner, 2026-12-10): egui clamps a radius
        // to half the rect's short side, so the largest one makes a half circle.
        let round = CornerRadius::same(u8::MAX);
        let painter = ui.painter();
        let ppp = painter.pixels_per_point();
        painter.rect_filled(px::snap_rect(bar, ppp), round, color32(color::SURFACE_3));
        let f = load.clamp(0.0, 1.0);
        if f > 0.0 {
            let fill = Rect::from_min_size(bar.min, vec2(bw * f, bh));
            painter.rect_filled(px::snap_rect(fill, ppp), round, color32(color::TEXT_2));
        }

        let label = w::styled_galley(ui, t.transport_cpu(), &typography::LABEL);
        let (lr, _) =
            ui.allocate_exact_size(vec2(label.size().x.ceil(), size::CONTROL), Sense::hover());
        let pos = w::text_pos(lr, &label, lr.left(), ui.pixels_per_point());
        ui.painter()
            .galley(pos, label, fonts::style_color(&typography::LABEL));
        readout(ui, lr.union(vr), t.transport_cpu(), &text);
    });
}

/// The master display (#34; master-scope proposal, variant A „Fenster“, internal notes): a
/// [`m::SCOPE_HEIGHT`] high box on `well.default` with `radius.m` and no frame (owner, 2026-12-10),
/// the picture [`m::SCOPE_INSET`] inside. A click, or Space / Enter while it has
/// focus, switches between oscilloscope and spectrum. AccessKit: a button named after the picture
/// („Master-Anzeige: Oszilloskop“) whose tooltip describes the picture; the curve
/// itself is decorative.
fn master_scope(
    ui: &mut Ui,
    model: &TransportModel<'_>,
    meters: &mut Meters,
    actions: &mut Vec<Action>,
) {
    let (t, mode) = (model.lang, model.master_display);
    let (rect, response) =
        ui.allocate_exact_size(vec2(m::SCOPE_WIDTH, m::SCOPE_HEIGHT), Sense::click());
    let response = response.on_hover_cursor(CursorIcon::PointingHand);
    let st = State::of(ui, &response);
    let now = ui.input(|i| i.time);
    let picture = meters.master_scope.update(now, mode);
    paint_master_scope(ui.painter(), rect, mode, picture, st);
    let (name, tip) = match mode {
        MasterDisplay::Oscilloscope => (
            t.transport_scope_oscilloscope(),
            t.transport_scope_oscilloscope_tip(),
        ),
        MasterDisplay::Spectrum => (
            t.transport_scope_spectrum(),
            t.transport_scope_spectrum_tip(),
        ),
    };
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
    Tip::new(tip).attach(&response);
    if response.clicked() {
        actions.push(Action::Settings(SettingsAction::ToggleMasterDisplay));
    }
}

/// Paints the master display into `rect` (see [`master_scope`]). Oscilloscope: the centre line
/// in `line.1` and the curve, 1 px `accent.default`. Spectrum: the grid at
/// [`m::SCOPE_GRID_HZ`] in `line.1`, covered by the fill in `accent.surface` under a 1 px
/// `accent.default` edge. Silence: one flat `text.4` line, in the middle (oscilloscope) or on the
/// floor (spectrum).
fn paint_master_scope(
    painter: &Painter,
    rect: Rect,
    mode: MasterDisplay,
    picture: Picture<'_>,
    st: State,
) {
    let ppp = painter.pixels_per_point();
    let lw = px::line_width(ppp);
    px::fill(painter, rect, radius::M, color32(color::WELL));
    let inner = px::snap_rect(rect.shrink(m::SCOPE_INSET), ppp);
    let clip = painter.with_clip_rect(inner);
    let middle = px::snap(inner.center().y - lw / 2.0, ppp);
    // The curve's 1 px stroke stays inside the picture at full scale.
    let (top, bottom) = (inner.top() + lw / 2.0, inner.bottom() - lw / 2.0);
    let x_at = |f: f32| inner.left() + f * inner.width();
    match mode {
        MasterDisplay::Oscilloscope => match picture {
            Picture::Wave(values) => {
                px::hline(&clip, inner.x_range(), middle, color32(color::LINE_1));
                let half = (bottom - top) / 2.0;
                let centre = middle + lw / 2.0;
                let last = (values.len().max(2) - 1) as f32;
                let points = values
                    .iter()
                    .enumerate()
                    .map(|(i, v)| pos2(x_at(i as f32 / last), centre - v * half))
                    .collect();
                clip.add(egui::Shape::line(
                    points,
                    Stroke::new(lw, color32(color::ACCENT)),
                ));
            }
            _ => px::hline(&clip, inner.x_range(), middle, color32(color::TEXT_4)),
        },
        MasterDisplay::Spectrum => {
            let span = (F_MAX / F_MIN).ln();
            for hz in m::SCOPE_GRID_HZ {
                let x = px::snap(x_at((hz / F_MIN).ln() / span), ppp);
                px::vline(&clip, x, inner.y_range(), color32(color::LINE_1));
            }
            match picture {
                Picture::Spectrum(values) => {
                    // One point per device pixel column, the highest value it covers: the
                    // 256 points are about three per pixel at 1×, which would zigzag.
                    let columns = ((inner.width() * ppp).round() as usize).clamp(2, values.len());
                    let points: Vec<_> = (0..columns)
                        .map(|c| {
                            let from = c * values.len() / columns;
                            let to = ((c + 1) * values.len() / columns).max(from + 1);
                            let v = values[from..to].iter().fold(0.0_f32, |m, v| m.max(*v));
                            // At the centre frequency of the points it covers.
                            let f = (from + to - 1) as f32 / 2.0 / (values.len() - 1) as f32;
                            pos2(x_at(f), bottom - v * (bottom - top))
                        })
                        .collect();
                    // The fill as a strip of quads down to the floor (the curve is not convex).
                    let fill = color32(color::ACCENT_SURFACE);
                    let mut mesh = Mesh::default();
                    for (i, p) in points.iter().enumerate() {
                        mesh.colored_vertex(*p, fill);
                        mesh.colored_vertex(pos2(p.x, inner.bottom()), fill);
                        if i > 0 {
                            let k = 2 * i as u32;
                            mesh.add_triangle(k - 2, k - 1, k);
                            mesh.add_triangle(k - 1, k + 1, k);
                        }
                    }
                    clip.add(mesh);
                    clip.add(egui::Shape::line(
                        points,
                        Stroke::new(lw, color32(color::ACCENT)),
                    ));
                }
                _ => px::hline(
                    &clip,
                    inner.x_range(),
                    inner.bottom() - lw,
                    color32(color::TEXT_4),
                ),
            }
        }
    }
    if st.focused {
        focus::paint_ring(painter, rect, radius::M);
    }
}

fn no_device_width(ui: &Ui, t: Lang) -> f32 {
    let label = w::problem::marked(t.transport_no_device());
    2.0 * wm::BUTTON_PADDING_X
        + ui.painter()
            .layout_no_wrap(
                label,
                w::font_at(&typography::SMALL, wm::MEDIUM),
                egui::Color32::PLACEHOLDER,
            )
            .size()
            .x
            .ceil()
}

fn no_device_chip(ui: &mut Ui, t: Lang) {
    let label = w::problem::marked(t.transport_no_device());
    let font = w::font_at(&typography::SMALL, wm::MEDIUM);
    let text = w::galley(ui, &label, font, typography::SMALL.line_height);
    let width = wm::BUTTON_PADDING_X * 2.0 + text.size().x.ceil();
    let (rect, _) = ui.allocate_exact_size(vec2(width, size::CONTROL), Sense::hover());
    let painter = ui.painter();
    px::fill(
        painter,
        rect,
        radius::M,
        komponist_ui::widgets::problem::background(),
    );
    let x = rect.left() + wm::BUTTON_PADDING_X;
    painter.galley(
        w::text_pos(rect, &text, x, ui.pixels_per_point()),
        text,
        color32(color::STATE_WARNING),
    );
    text_node(ui, rect, "no_device", t.transport_no_device());
}

/// The project menu also owns application and plugin navigation when no native menu is installed.
fn menu(response: &Response, model: &TransportModel<'_>, actions: &mut Vec<Action>) {
    let t = model.lang;
    let ctx = &response.ctx;
    let pending = response.id.with("komponist_menu_pending");
    let snapshot_id = response.id.with("komponist_menu_contents");
    let return_focus = response.id.with("komponist_menu_return_focus");
    let snapshot = model.menu;
    let commands_enabled = snapshot.project.iter().any(|item| item.enabled);
    let menu_id = ContextMenu::<Action>::id_for(response.id);

    if let Some(pos) = ctx.data_mut(|d| d.remove_temp::<egui::Pos2>(pending))
        && commands_enabled
    {
        ContextMenu::<Action>::open_at(ctx, response.id, pos);
        ctx.data_mut(|d| d.insert_temp(snapshot_id, snapshot.clone()));
    }
    let open = ContextMenu::<Action>::is_open(ctx, response.id);
    komponist_ui::widgets::accesskit(response, |node| {
        node.set_has_popup(egui::accesskit::HasPopup::Menu);
        node.set_expanded(open);
    });
    if !open {
        if !commands_enabled {
            return;
        }
        if ctx
            .data_mut(|d| d.remove_temp::<bool>(return_focus))
            .unwrap_or_default()
        {
            response.request_focus();
        }
        // Defer opening after a press and release in one frame. The press would
        // otherwise count as a click outside the new popup.
        if response.clicked() || response.secondary_clicked() {
            let anchor = if response.secondary_clicked() {
                response
                    .interact_pointer_pos()
                    .unwrap_or(response.rect.center())
            } else {
                response.rect.left_bottom()
            };
            ctx.data_mut(|d| d.insert_temp(pending, anchor));
            ctx.request_repaint();
        }
        return;
    }
    // Menu rows are indexed while open. Close if the presentation changed so
    // Enter cannot act on a different device now occupying the same row.
    if !ctx.data(|d| d.get_temp::<Snapshot>(snapshot_id).as_ref() == Some(snapshot)) {
        komponist_ui::widgets::floating::close(ctx, menu_id);
        ctx.data_mut(|d| d.remove::<Snapshot>(snapshot_id));
        if commands_enabled {
            response.request_focus();
        }
        ctx.request_repaint();
        return;
    }
    let escape = ctx.input(|i| !i.modifiers.any() && i.key_pressed(egui::Key::Escape));
    let window_items = snapshot.header_window();
    let window_labels: Vec<_> = window_items
        .iter()
        .map(|item| item.shortcut_label(t, crate::platform::Platform::current()))
        .collect();
    let windows: Vec<_> = menu_entries(window_items, &window_labels)
        .into_iter()
        .map(Entry::elide_label)
        .collect();
    let local_items: Vec<_> = snapshot
        .project
        .iter()
        .chain(snapshot.header_application())
        .cloned()
        .collect();
    let labels: Vec<_> = local_items
        .iter()
        .map(|item| item.shortcut_label(t, crate::platform::Platform::current()))
        .collect();
    let (project, application) = local_items.split_at(snapshot.project.len());
    let mut entries = menu_entries(project, &labels[..project.len()]);
    if !windows.is_empty() {
        entries.push(Entry::separator());
        entries.push(Entry::submenu(&snapshot.window_title, &windows));
    }
    if !application.is_empty() {
        entries.push(Entry::separator());
        entries.extend(menu_entries(application, &labels[project.len()..]));
    }
    if let Some(action) = ContextMenu::new(t.transport_menu(), &entries).show_on(response) {
        if focus::is_visible(ctx)
            && matches!(
                action,
                Action::Ui(UiAction::OpenAbout | UiAction::OpenSettings(_))
                    | Action::Project(ProjectAction::Quit)
            )
        {
            // Escape clears egui widget focus. Wait until the dialog has closed
            // before returning to the menu button.
            ctx.data_mut(|d| d.insert_temp(return_focus, true));
        }
        actions.push(action);
    }
    if !ContextMenu::<Action>::is_open(ctx, response.id) {
        ctx.data_mut(|d| d.remove::<Snapshot>(snapshot_id));
        if escape {
            response.request_focus();
        }
        ctx.request_repaint();
    }
}

/// Convert the shared definitions; labels and command choices never live in the egui adapter.
fn menu_entries<'a>(items: &'a [MenuItem], labels: &'a [Option<String>]) -> Vec<Entry<'a, Action>> {
    items
        .iter()
        .zip(labels)
        .map(|(item, label)| {
            let Some(action) = item.command.and_then(|command| command.action()) else {
                return Entry::separator();
            };
            let mut entry = Entry::action(&item.label, action);
            if let Some(label) = label {
                entry = entry.shortcut(label);
            }
            if !item.enabled {
                entry = entry.disabled();
            }
            entry
        })
        .collect()
}
