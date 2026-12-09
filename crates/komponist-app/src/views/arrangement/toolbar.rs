//! Arrangement R2 puts its tools in the ruler row.

use egui::{Align, Layout, Rect, Ui, UiBuilder, pos2, vec2};
use komponist_model::{Grid, edits::NewBus};
use komponist_tokens::egui_support::color32;
use komponist_tokens::{Icon, color, size, space};
use komponist_ui::widgets::button::Button;
use komponist_ui::widgets::context_menu::{ContextMenu, Entry};
use komponist_ui::widgets::dropdown::Dropdown;
use komponist_ui::{px, widgets as w};

use super::{geometry::Geometry, metrics};
use crate::actions::{Action, EditAction, GridTarget, UiAction};
use crate::ui_state::FocusArea;
use crate::views::{ViewCtx, grid};

pub(super) fn show(ui: &mut Ui, ctx: &mut ViewCtx<'_>, g: &Geometry) {
    px::fill(ui.painter(), g.corner, 0.0, color32(color::SURFACE_2));
    let mut corner = ui.new_child(
        UiBuilder::new()
            .max_rect(g.corner.shrink2(vec2(space::SPACE_2, 0.0)))
            .id_salt("arrangement-corner")
            .layout(Layout::left_to_right(Align::Center)),
    );
    corner.set_clip_rect(g.corner.intersect(ui.clip_rect()));
    corner.spacing_mut().item_spacing.x = metrics::TOOL_GAP;
    add_track(&mut corner, ctx);

    let view = ctx.ui.arrangement;
    let t = ctx.lang;
    let items = grid::items(t);
    let current = grid::index(view.grid);
    let mut selected = current;
    let compact = view.header_width < crate::layout::SizeClass::Wide.track_header_width();
    let mut field = Dropdown::new(t.view_grid(), &mut selected, &items)
        .icon(Icon::Grid3x3)
        .compact();
    field = if compact {
        field
            .width(metrics::GRID_WIDTH_COMPACT)
            .padding_x(space::SPACE_1_5)
    } else {
        field.width(metrics::GRID_WIDTH)
    };
    let triplet = match view.grid {
        Grid::QuarterTriplet => Some(t.arrangement_grid_quarter_triplet()),
        Grid::EighthTriplet => Some(t.arrangement_grid_eighth_triplet()),
        Grid::SixteenthTriplet => Some(t.arrangement_grid_sixteenth_triplet()),
        _ => None,
    };
    if let Some(value) = triplet {
        field = field.field_value(value);
    }
    if corner.add(field).changed() && selected != current {
        ctx.send(Action::Ui(UiAction::SetGrid {
            target: GridTarget::Arrangement,
            grid: grid::GRIDS[selected],
        }));
    }
    let snap = Button::icon(Icon::Magnet, t.view_snap())
        .on(view.snap)
        .compact();
    if corner.add(snap).clicked() {
        ctx.send(Action::Ui(UiAction::ToggleSnap(GridTarget::Arrangement)));
    }
    zoom(ui, ctx, g.ruler);
    if ctx.focused {
        px::hline(
            ui.painter(),
            g.body.x_range(),
            g.body.top(),
            color32(color::ACCENT),
        );
    }
}

fn add_track(ui: &mut Ui, ctx: &mut ViewCtx<'_>) {
    let t = ctx.lang;
    let name = t.arrangement_new_track_button();
    let button = ui.add(Button::icon(Icon::Plus, name).compact());
    let open = ContextMenu::<Action>::is_open(ui.ctx(), button.id);
    let expanded = open ^ button.clicked();
    w::accesskit(&button, |node| {
        node.set_has_popup(egui::accesskit::HasPopup::Menu);
        node.set_expanded(expanded);
    });

    let actions = [
        (
            t.arrangement_midi_track_menu(),
            Action::Edit(EditAction::NewMidiTrack),
        ),
        (
            t.arrangement_audio_track_menu(),
            Action::Edit(EditAction::NewAudioTrack),
        ),
        (
            t.arrangement_group_selection_menu(),
            Action::Edit(EditAction::GroupSelection),
        ),
        (
            t.routing_kind_effect_bus(),
            Action::Edit(EditAction::AddBus(NewBus::effect(Vec::new()))),
        ),
    ];
    let shortcuts = actions
        .each_ref()
        .map(|(_, action)| ctx.keymap.label_for(action, t));
    let entries: Vec<_> = actions
        .into_iter()
        .zip(&shortcuts)
        .map(|((label, action), shortcut)| {
            let item = Entry::action(label, action);
            match shortcut.as_deref() {
                Some(shortcut) => item.shortcut(shortcut),
                None => item,
            }
        })
        .collect();
    if let Some(action) = ContextMenu::new(name, &entries).show_below(&button) {
        ctx.send(action);
    }
}

pub(super) fn zoom_rect(ruler: Rect) -> Rect {
    let width = 2.0 * size::CONTROL + metrics::ZOOM_BUTTON_GAP + 2.0 * space::SPACE_2;
    Rect::from_min_max(
        pos2((ruler.right() - width).max(ruler.left()), ruler.top()),
        ruler.max,
    )
}

fn zoom(ui: &mut Ui, ctx: &mut ViewCtx<'_>, ruler: Rect) {
    let rect = zoom_rect(ruler);
    if !rect.is_positive() {
        return;
    }
    px::fill(ui.painter(), rect, 0.0, color32(color::SURFACE_2));
    let mut row = ui.new_child(
        UiBuilder::new()
            .max_rect(rect.shrink2(vec2(space::SPACE_2, 0.0)))
            .id_salt("arrangement-zoom")
            .layout(Layout::right_to_left(Align::Center)),
    );
    row.set_clip_rect(rect.intersect(ui.clip_rect()));
    row.spacing_mut().item_spacing.x = metrics::ZOOM_BUTTON_GAP;
    let t = ctx.lang;
    for (icon, name, steps) in [
        (Icon::Plus, t.view_zoom_in(), 1),
        (Icon::Minus, t.view_zoom_out(), -1),
    ] {
        let action = Action::Ui(UiAction::Zoom {
            vertical: false,
            steps,
        });
        let shortcut = ctx.keymap.label_for(&action, t);
        let mut button = Button::icon(icon, name).compact().frameless(2);
        if let Some(shortcut) = shortcut.as_deref() {
            button = button.shortcut(shortcut);
        }
        if row.add(button).clicked() {
            ctx.send(Action::Ui(UiAction::Focus(FocusArea::Arrangement)));
            ctx.send(action);
        }
    }
}
