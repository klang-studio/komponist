//! Tree dropdown (#462): a compact dropdown whose list nests its entries in groups, one submenu
//! per group (variant V3 of the Hexa parity proposal, mockup `6b-menue-ziel`, internal notes).
//! The modulation matrix chooses one of about 180 targets with it: „Op 2 ▸ Level“.
//!
//! The field is the dropdown field of a parameter list row ([`metrics::param_list`]): 15 high,
//! `type.ui-xs`, `radius.s`, 4 px padding, the device caret ▾ at the right, colours as
//! [`dropdown::field_look`]. A field without a value ([`TreeDropdown::empty`]) reads its text in
//! `text.4`; a bare field ([`TreeDropdown::bare`], an empty row) shows only its text until the
//! pointer or the keyboard is on it.
//!
//! The list opens below the field, each submenu right of its row (left where the screen ends):
//! the context menu's panels and rows (`menuBox`, `mItem`: rows `size.menu-row`, the ✓ column for
//! the current entry, ▸ on a group row, a group row with its submenu open in `surface.4`), each
//! panel as wide as its longest text. A panel lists, in entry order, the entries of its group and
//! the groups inside it, each group where its first entry is.
//!
//! Keys (`ix.menu`, `ix.dropdown`): Enter, Space, ↓ or ↑ open the focused field; in the list ↑ ↓
//! move, → or Enter on a group row opens its submenu, ← and Esc close a submenu, Enter or Space
//! choose an entry, Esc on the first panel closes the list. The pointer opens a group by hovering
//! its row and chooses with a click; a press outside closes the list. The wheel over the closed
//! field steps through the entries in their order.
//!
//! AccessKit: the field is a `ComboBox` with the value and its expanded state, each panel a `Menu`
//! named after its group (the first one after the field), entries are `MenuItemRadio`s (the
//! current one selected), group rows `MenuItem`s with a menu popup.

use egui::{
    Area, EventFilter, FocusDirection, Id, Key, Modifiers, Order, Rect, Response, Role, Sense, Ui,
    UiKind, Widget, WidgetInfo, vec2,
};
use komponist_tokens::typography::{self, TypeStyle};
use komponist_tokens::{color, radius, shadow, size, space};

use super::context_menu::row_look;
use super::dropdown::{LIST_GAP, field_look};
use super::{floating, metrics};
use crate::icons::{self, Caret};
use crate::state::State;
use crate::{focus, fonts, px};

/// One entry: its text in the menu and the group it sits in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TreeItem<'a> {
    /// The text in its menu („Level“).
    pub label: &'a str,
    /// Its group, `None` for the first panel.
    pub group: Option<usize>,
}

/// One group: its row text and the group it sits in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TreeGroup<'a> {
    /// The text of its row and the name of its submenu („Op 2“).
    pub label: &'a str,
    /// The group around it, `None` for the first panel.
    pub parent: Option<usize>,
}

/// A row of a panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Row {
    /// Entry `i`.
    Item(usize),
    /// Group `g` (opens its submenu).
    Group(usize),
}

/// The groups around `group`, outermost first, `group` last. A loop in the parents ends the
/// chain.
pub fn group_chain(groups: &[TreeGroup<'_>], group: usize) -> Vec<usize> {
    let mut chain = vec![group];
    let mut at = groups.get(group).and_then(|g| g.parent);
    while let Some(parent) = at {
        if chain.contains(&parent) || parent >= groups.len() {
            break;
        }
        chain.push(parent);
        at = groups[parent].parent;
    }
    chain.reverse();
    chain
}

/// The groups entry `item` sits in, outermost first (empty in the first panel).
pub fn item_path(items: &[TreeItem<'_>], groups: &[TreeGroup<'_>], item: usize) -> Vec<usize> {
    items
        .get(item)
        .and_then(|i| i.group)
        .filter(|&g| g < groups.len())
        .map_or_else(Vec::new, |g| group_chain(groups, g))
}

/// The rows of the panel of `container` (`None`: the first panel): its entries and the groups
/// directly inside it, in the order of their first entry.
pub fn menu_rows(
    items: &[TreeItem<'_>],
    groups: &[TreeGroup<'_>],
    container: Option<usize>,
) -> Vec<Row> {
    let mut rows = Vec::new();
    for i in 0..items.len() {
        let path = item_path(items, groups, i);
        let depth = match container {
            None => 0,
            Some(c) => match path.iter().position(|&g| g == c) {
                Some(at) => at + 1,
                None => continue,
            },
        };
        let row = path.get(depth).map_or(Row::Item(i), |&g| Row::Group(g));
        if !rows.contains(&row) {
            rows.push(row);
        }
    }
    rows
}

/// The row of the panel of `container` that leads to entry `item`, if it is in that panel.
fn row_towards(
    rows: &[Row],
    items: &[TreeItem<'_>],
    groups: &[TreeGroup<'_>],
    item: usize,
) -> Option<usize> {
    let path = item_path(items, groups, item);
    rows.iter().position(|row| match *row {
        Row::Item(i) => i == item,
        Row::Group(g) => path.contains(&g),
    })
}

/// The open list's state kept between passes.
#[derive(Clone, Debug, Default)]
struct Memory {
    /// The groups whose submenus are open, outermost first.
    open: Vec<usize>,
    /// The panel the keyboard is in (0 = the first).
    focus: usize,
    /// The highlighted row of every panel shown.
    highlight: Vec<Option<usize>>,
    /// The panels' rectangles of the last pass.
    rects: Vec<Rect>,
    /// The keyboard moved the highlight: the panels on its path scroll their highlighted rows
    /// into view, until all of them are.
    reveal: bool,
}

impl Memory {
    fn highlight(&self, panel: usize) -> Option<usize> {
        self.highlight.get(panel).copied().flatten()
    }

    fn set_highlight(&mut self, panel: usize, row: Option<usize>) {
        if self.highlight.len() <= panel {
            self.highlight.resize(panel + 1, None);
        }
        self.highlight[panel] = row;
    }

    /// Shows panels up to `panel` and nothing deeper.
    fn close_after(&mut self, panel: usize) {
        self.open.truncate(panel);
        self.highlight.truncate(panel + 1);
        self.focus = self.focus.min(panel);
    }
}

/// A dropdown choosing one of `items` by index, its list nested in `groups`. The response is
/// `changed()` when the value changed.
#[must_use = "add it with `ui.add(…)`"]
pub struct TreeDropdown<'a> {
    name: &'a str,
    text: &'a str,
    selected: &'a mut usize,
    items: &'a [TreeItem<'a>],
    groups: &'a [TreeGroup<'a>],
    width: f32,
    id: Option<Id>,
    empty: bool,
    bare: bool,
}

impl<'a> TreeDropdown<'a> {
    /// A dropdown named `name` (accessible name, „Route 3 · Ziel“) showing `text` („Op 2 ·
    /// Level“) for entry `selected` of `items`, `width` wide.
    pub fn new(
        name: &'a str,
        text: &'a str,
        selected: &'a mut usize,
        items: &'a [TreeItem<'a>],
        groups: &'a [TreeGroup<'a>],
        width: f32,
    ) -> Self {
        Self {
            name,
            text,
            selected,
            items,
            groups,
            width,
            id: None,
            empty: false,
            bare: false,
        }
    }

    /// Identifies the field and its lists independently of the widgets around it.
    pub fn id(mut self, id: Id) -> Self {
        self.id = Some(id);
        self
    }

    /// The value is no value („—“): its text in `text.4`.
    pub fn empty(mut self, empty: bool) -> Self {
        self.empty = empty;
        self
    }

    /// Only the text until the pointer or the keyboard is on the field (an empty row).
    pub fn bare(mut self, bare: bool) -> Self {
        self.bare = bare;
        self
    }

    /// The id of the first panel of the field `field`.
    pub fn popup_id(field: Id) -> Id {
        field.with("tree")
    }

    fn container(open: &[usize], panel: usize) -> Option<usize> {
        panel.checked_sub(1).map(|at| open[at])
    }

    fn rows(&self, open: &[usize], panel: usize) -> Vec<Row> {
        menu_rows(self.items, self.groups, Self::container(open, panel))
    }

    fn row_label(&self, row: Row) -> &'a str {
        match row {
            Row::Item(i) => self.items[i].label,
            Row::Group(g) => self.groups[g].label,
        }
    }

    /// Width of a panel's rows: the ✓ column, the longest text and the ▸.
    fn panel_width(&self, ui: &Ui, rows: &[Row]) -> f32 {
        let style = typography::UI;
        let widest = rows
            .iter()
            .map(|&row| {
                super::galley(
                    ui,
                    self.row_label(row),
                    fonts::font_id(&style),
                    style.line_height,
                )
                .size()
                .x
            })
            .fold(0.0_f32, f32::max)
            .ceil();
        space::SPACE_1
            + metrics::CHECK_COLUMN
            + space::SPACE_1
            + widest
            + metrics::param_list::MENU_CARET_ROOM
            + space::SPACE_2
    }

    fn paint_field(&self, ui: &Ui, rect: Rect, open: bool, st: State) {
        let painter = &super::surface::field_painter(ui.painter(), st.disabled);
        let ppp = ui.pixels_per_point();
        let bare = self.bare && !open && !st.hovered && !st.focused && !st.pressed;
        let l = field_look(open, st);
        if !bare {
            super::surface::well(painter, rect, radius::S, l.fill);
        }
        let style: TypeStyle = typography::UI_XS;
        let pad = metrics::param_list::FIELD_PADDING_X;
        let [cw, ch] = metrics::DROPDOWN_CARET;
        let x = rect.left() + pad;
        let room = (rect.right() - pad - cw - space::SPACE_1 - x).max(0.0);
        // A text longer than the field is cut with „…“ rather than clipped mid-letter.
        let galley = super::device::elided_galley(painter, self.text, &style, None, room);
        let text = if self.empty || bare {
            komponist_tokens::egui_support::color32(color::TEXT_4)
        } else {
            l.text
        };
        let text = if st.disabled { l.text } else { text };
        painter.galley(super::text_pos(rect, &galley, x, ppp), galley, text);
        if !bare {
            let caret = px::snap_rect(
                Rect::from_min_size(
                    egui::pos2(rect.right() - pad - cw, rect.center().y - ch / 2.0),
                    vec2(cw, ch),
                ),
                ppp,
            );
            icons::paint_caret(painter, caret, Caret::Down, l.caret);
        }
        if l.focus_ring {
            focus::paint_ring(painter, rect, radius::S);
        }
    }

    /// Keyboard handling of the open list; returns the entry chosen, whether the list closes and
    /// whether Enter or Space was used (opening a group too), which egui also counts as a click
    /// on the field.
    fn keys(&self, ui: &Ui, mem: &mut Memory) -> (Option<usize>, bool, bool) {
        let pressed = |key| ui.input_mut(|i| i.consume_key(Modifiers::NONE, key));
        let (down, up, left, right) = (
            pressed(Key::ArrowDown),
            pressed(Key::ArrowUp),
            pressed(Key::ArrowLeft),
            pressed(Key::ArrowRight),
        );
        let accept = pressed(Key::Enter) | pressed(Key::Space);
        let escape = pressed(Key::Escape);
        if down || up || left || right {
            ui.memory_mut(|m| m.move_focus(FocusDirection::None));
        }
        if down || up || right || accept {
            mem.reveal = true;
        }
        let panel = mem.focus.min(mem.open.len());
        let rows = self.rows(&mem.open, panel);
        if down || up {
            let flags = vec![true; rows.len()];
            let dir = if down { 1 } else { -1 };
            let next = super::step_enabled(&flags, mem.highlight(panel), dir)
                .or(mem.highlight(panel))
                .or_else(|| (!rows.is_empty()).then_some(0));
            mem.set_highlight(panel, next);
            mem.close_after(panel);
            mem.focus = panel;
        }
        let current = mem.highlight(panel).and_then(|h| rows.get(h).copied());
        if (right || accept)
            && let Some(Row::Group(g)) = current
        {
            mem.close_after(panel);
            mem.open.push(g);
            mem.focus = panel + 1;
            let sub = self.rows(&mem.open, panel + 1);
            let start = row_towards(&sub, self.items, self.groups, *self.selected).or(Some(0));
            mem.set_highlight(panel + 1, start.filter(|_| !sub.is_empty()));
            return (None, false, accept);
        }
        if accept && let Some(Row::Item(i)) = current {
            return (Some(i), true, true);
        }
        if (left || escape) && panel > 0 {
            mem.close_after(panel - 1);
            mem.focus = panel - 1;
            return (None, false, accept);
        }
        (None, escape, accept)
    }

    /// Draws panel `panel` at `pos` (its top left, or top right for `right_aligned`). Returns
    /// the row hovered, the row clicked, the rows' rectangles and the panel's rectangle.
    #[allow(clippy::too_many_arguments)]
    fn panel(
        &self,
        ui: &Ui,
        field: Id,
        panel: usize,
        mem: &Memory,
        pos: egui::Pos2,
        pivot: egui::Align2,
        min_width: f32,
    ) -> (Option<usize>, Option<usize>, Vec<Rect>, Rect) {
        let rows = self.rows(&mem.open, panel);
        let width = self.panel_width(ui, &rows).max(min_width);
        let name = match Self::container(&mem.open, panel) {
            Some(g) => self.groups[g].label,
            None => self.name,
        };
        let parent = if panel == 0 {
            field
        } else {
            Self::popup_id(field).with(panel - 1)
        };
        let area = Area::new(Self::popup_id(field).with(panel))
            .order(Order::Foreground)
            .kind(UiKind::Menu)
            .pivot(pivot)
            .fixed_pos(pos)
            .constrain(true)
            .accessibility_parent(parent)
            .accessible_name(name)
            .role(Role::Menu);
        // A panel taller than the window scrolls; the keyboard's row scrolls into view.
        // The frame's margins (`space.1`) above and below the rows.
        let max_height =
            (ui.ctx().content_rect().height() - 4.0 * space::SPACE_1).max(size::MENU_ROW);
        let inner = area.show(ui.ctx(), |ui| {
            super::menu_frame()
                .show(ui, |ui| {
                    egui::ScrollArea::vertical()
                        .max_height(max_height)
                        .show(ui, |ui| self.panel_rows(ui, &rows, width, mem, panel))
                        .inner
                })
                .inner
        });
        let (hovered, clicked, rects) = inner.inner;
        (hovered, clicked, rects, inner.response.rect)
    }

    /// The rows of panel `panel`: the row hovered, the row clicked and the rows' rectangles.
    fn panel_rows(
        &self,
        ui: &mut Ui,
        rows: &[Row],
        width: f32,
        mem: &Memory,
        panel: usize,
    ) -> (Option<usize>, Option<usize>, Vec<Rect>) {
        let highlight = mem.highlight(panel);
        let sub_open = mem.open.get(panel).copied();
        let selected = *self.selected;
        let path = item_path(self.items, self.groups, selected);
        ui.spacing_mut().item_spacing.y = 0.0;
        let moved = ui.input(|i| i.pointer.delta() != egui::Vec2::ZERO);
        let (mut hovered, mut clicked, mut rects) = (None, None, Vec::new());
        for (r, &row) in rows.iter().enumerate() {
            let (rect, response) =
                ui.allocate_exact_size(vec2(width, size::MENU_ROW), super::sense(ui, Sense::CLICK));
            rects.push(rect);
            // The keyboard's row comes into view, and so do the group rows on its path: a group
            // opened from the keyboard keeps its row in view beside its submenu.
            if mem.reveal && mem.focus >= panel && highlight == Some(r) {
                ui.scroll_to_rect(rect, None);
            }
            let label = self.row_label(row);
            let group_open = matches!(row, Row::Group(g) if sub_open == Some(g));
            match row {
                Row::Item(i) => {
                    let current = i == selected;
                    response.widget_info(|| {
                        WidgetInfo::selected(Role::MenuItemRadio, true, current, label)
                    });
                    super::accesskit(&response, |n| n.set_selected(current));
                }
                Row::Group(_) => {
                    response.widget_info(|| WidgetInfo::labeled(Role::MenuItem, true, label));
                    super::accesskit(&response, |n| {
                        n.set_has_popup(egui::accesskit::HasPopup::Menu);
                        n.set_expanded(group_open);
                    });
                }
            }
            if response.hovered() && moved {
                hovered = Some(r);
            }
            if response.clicked() {
                clicked = Some(r);
            }
            let l = row_look(highlight == Some(r), group_open, true);
            let painter = ui.painter();
            let ppp = ui.pixels_per_point();
            if let Some(fill) = l.fill {
                px::fill(painter, rect, radius::S, fill);
            }
            let check_left = rect.left() + space::SPACE_1;
            let on_path = match row {
                Row::Item(i) => i == selected,
                Row::Group(g) => path.contains(&g),
            };
            if on_path {
                super::paint_check(ui, rect, check_left, l.check);
            }
            let x = check_left + metrics::CHECK_COLUMN + space::SPACE_1;
            let right = rect.right() - space::SPACE_2;
            if let Row::Group(_) = row {
                let [w, h] = metrics::CARET;
                let caret = px::snap_rect(
                    Rect::from_min_size(
                        egui::pos2(right - h, rect.center().y - w / 2.0),
                        vec2(h, w),
                    ),
                    ppp,
                );
                icons::paint_caret(painter, caret, Caret::Right, l.shortcut);
            }
            let style = typography::UI;
            let g = super::galley(ui, label, fonts::font_id(&style), style.line_height);
            painter.galley(super::text_pos(rect, &g, x, ppp), g, l.text);
        }
        (hovered, clicked, rects)
    }

    /// Closes the list of the field `field` (its id), for a caller that stops drawing the field.
    pub fn close(ctx: &egui::Context, field: Id) {
        floating::close(ctx, Self::popup_id(field));
    }
}

impl Widget for TreeDropdown<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let field_size = vec2(self.width, metrics::param_list::FIELD_H);
        let sense = super::sense(ui, Sense::click());
        let (rect, mut response) = if let Some(id) = self.id {
            let (_, rect) = ui.allocate_space(field_size);
            (rect, ui.interact(rect, id, sense))
        } else {
            ui.allocate_exact_size(field_size, sense)
        };
        let id = response.id;
        let list_id = Self::popup_id(id);
        let still = super::is_still(ui);
        let ctx = ui.ctx().clone();
        let mut mem: Memory = ui.data(|d| d.get_temp(list_id)).unwrap_or_default();
        let enabled = ui.is_enabled();
        // A field that turned disabled closes its list: none of its rows may be chosen.
        let mut open = !still && enabled && floating::is_open(&ctx, list_id);
        // Keyboard focus that moved to another control (Tab) closes the list: the keys belong to
        // that control now, not to rows the user may no longer look at.
        if open
            && ui
                .memory(|m| m.focused())
                .is_some_and(|focused| focused != id)
        {
            open = false;
        }
        let mut choose: Option<usize> = None;

        if !still && enabled {
            let mut key_handled = false;
            if response.has_focus() {
                ui.memory_mut(|m| {
                    m.set_focus_lock_filter(
                        id,
                        EventFilter {
                            vertical_arrows: true,
                            horizontal_arrows: open,
                            escape: open,
                            ..Default::default()
                        },
                    );
                });
            }
            if open {
                let (chosen, close, accepted) = self.keys(ui, &mut mem);
                if chosen.is_some() || close {
                    open = false;
                }
                key_handled = chosen.is_some() || close || accepted;
                choose = chosen;
            } else if response.has_focus() {
                let (down, up) = ui.input_mut(|i| {
                    (
                        i.consume_key(Modifiers::NONE, Key::ArrowDown),
                        i.consume_key(Modifiers::NONE, Key::ArrowUp),
                    )
                });
                if down || up {
                    open = true;
                    mem = self.opened();
                }
            }
            if !open && response.hovered() {
                let steps = super::wheel_steps(ui, id.with("wheel"));
                if steps != 0 && !self.items.is_empty() {
                    let last = self.items.len() as i64 - 1;
                    let next = (*self.selected as i64 - i64::from(steps)).clamp(0, last);
                    choose = Some(next as usize);
                }
            }
            if response.clicked() && !key_handled {
                open = !open;
                if open {
                    mem = self.opened();
                }
            }
        }

        let st = State::of(ui, &response);
        let (name, text) = (self.name, self.text.to_owned());
        response.widget_info(|| WidgetInfo {
            current_text_value: Some(text.clone()),
            ..WidgetInfo::labeled(Role::ComboBox, enabled && !st.disabled, name)
        });
        super::accesskit(&response, |n| n.set_expanded(open));
        if ui.is_rect_visible(rect) {
            self.paint_field(ui, rect, open, st);
        }

        if open {
            floating::open(&ctx, list_id);
            let edge = shadow::EDGE.spread;
            let mut rects = Vec::new();
            let mut anchor: Option<(Rect, Rect)> = None;
            let mut hidden = false;
            let mut panel = 0;
            while panel <= mem.open.len() {
                let (pos, pivot, min_width) = match anchor {
                    None => (
                        rect.left_bottom() + vec2(0.0, LIST_GAP),
                        egui::Align2::LEFT_TOP,
                        rect.width() - 2.0 * space::SPACE_1,
                    ),
                    Some((parent, row)) => {
                        let width = mem.rects.get(panel).map_or(parent.width(), |r| r.width());
                        let right = parent.right() - 2.0 * edge + space::SPACE_1;
                        let y = row.top() - edge - space::SPACE_1;
                        if right + width <= ctx.content_rect().right() {
                            (egui::pos2(right, y), egui::Align2::LEFT_TOP, 0.0)
                        } else {
                            (
                                egui::pos2(parent.left() + 2.0 * edge - space::SPACE_1, y),
                                egui::Align2::RIGHT_TOP,
                                0.0,
                            )
                        }
                    }
                };
                let (hovered, clicked, rows, panel_rect) =
                    self.panel(ui, id, panel, &mem, pos, pivot, min_width);
                rects.push(panel_rect);
                let list = self.rows(&mem.open, panel);
                if let Some(h) = hovered {
                    mem.set_highlight(panel, Some(h));
                    mem.focus = panel;
                    mem.close_after(panel);
                    if let Row::Group(g) = list[h] {
                        mem.open.push(g);
                        mem.set_highlight(panel + 1, None);
                    }
                }
                if let Some(c) = clicked {
                    match list[c] {
                        Row::Item(i) => {
                            choose = Some(i);
                            open = false;
                        }
                        Row::Group(g) => {
                            if mem.open.get(panel) != Some(&g) {
                                mem.close_after(panel);
                                mem.open.push(g);
                            }
                            mem.set_highlight(panel, Some(c));
                            mem.focus = panel;
                        }
                    }
                }
                let next_row = mem
                    .open
                    .get(panel)
                    .and_then(|&g| list.iter().position(|&r| r == Row::Group(g)))
                    .and_then(|r| rows.get(r).copied());
                // A submenu whose group row scrolled out of its panel closes: nothing would show
                // which group its rows belong to. The frame's margins (`space.1`) hold no row.
                // While the keyboard's rows are still scrolling into view (a group opened from
                // the keyboard while its row was out of view), its submenu stays.
                let shown = |row: &Rect| {
                    row.bottom() > panel_rect.top() + space::SPACE_1
                        && row.top() < panel_rect.bottom() - space::SPACE_1
                };
                hidden |= panel <= mem.focus
                    && mem
                        .highlight(panel)
                        .and_then(|h| rows.get(h))
                        .is_some_and(|row| !shown(row));
                match next_row {
                    Some(row) if mem.reveal || shown(&row) => anchor = Some((panel_rect, row)),
                    Some(_) => {
                        mem.close_after(panel);
                        break;
                    }
                    None => break,
                }
                panel += 1;
            }
            mem.close_after(rects.len().saturating_sub(1));
            if !hidden {
                mem.reveal = false;
            }
            mem.rects = rects;
            let mut inside = mem.rects.clone();
            inside.push(rect);
            if open && super::pressed_outside(&ctx, &inside) {
                open = false;
            }
            if !open {
                floating::close(&ctx, list_id);
            }
        } else {
            floating::close(&ctx, list_id);
            mem = Memory::default();
        }
        if !still {
            ui.data_mut(|d| d.insert_temp(list_id, mem));
        }

        if let Some(c) = choose
            && c != *self.selected
            && c < self.items.len()
        {
            *self.selected = c;
            response.mark_changed();
        }
        response
    }
}

impl TreeDropdown<'_> {
    /// The state of a list that just opened: the row towards the current entry highlighted in the
    /// first panel.
    fn opened(&self) -> Memory {
        let rows = self.rows(&[], 0);
        Memory {
            highlight: vec![row_towards(&rows, self.items, self.groups, *self.selected)],
            // A long panel scrolls the highlighted row into view.
            reveal: true,
            ..Memory::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree() -> (Vec<TreeItem<'static>>, Vec<TreeGroup<'static>>) {
        let groups = vec![
            TreeGroup {
                label: "Op 1",
                parent: None,
            },
            TreeGroup {
                label: "Hüllkurve",
                parent: Some(0),
            },
            TreeGroup {
                label: "LFO 1–2",
                parent: None,
            },
            TreeGroup {
                label: "LFO 1",
                parent: Some(2),
            },
        ];
        let item = |label, group| TreeItem { label, group };
        let items = vec![
            item("— (keine)", None),
            item("Level", Some(0)),
            item("Attack", Some(1)),
            item("Release", Some(1)),
            item("Pan", Some(0)),
            item("Rate", Some(3)),
            item("Tune", None),
        ];
        (items, groups)
    }

    #[test]
    fn a_panel_lists_its_entries_and_the_groups_inside_it_in_entry_order() {
        let (items, groups) = tree();
        assert_eq!(
            menu_rows(&items, &groups, None),
            [Row::Item(0), Row::Group(0), Row::Group(2), Row::Item(6)]
        );
        assert_eq!(
            menu_rows(&items, &groups, Some(0)),
            [Row::Item(1), Row::Group(1), Row::Item(4)]
        );
        assert_eq!(
            menu_rows(&items, &groups, Some(1)),
            [Row::Item(2), Row::Item(3)]
        );
        assert_eq!(menu_rows(&items, &groups, Some(2)), [Row::Group(3)]);
        assert_eq!(item_path(&items, &groups, 5), [2, 3]);
        assert_eq!(
            row_towards(&menu_rows(&items, &groups, None), &items, &groups, 3),
            Some(1)
        );
    }

    #[test]
    fn a_loop_in_the_parents_ends_the_chain() {
        let groups = [
            TreeGroup {
                label: "a",
                parent: Some(1),
            },
            TreeGroup {
                label: "b",
                parent: Some(0),
            },
        ];
        assert_eq!(group_chain(&groups, 0), [1, 0]);
    }
}
