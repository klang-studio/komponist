//! The draggable number field ("Zahlenfeld, ziehbar"; design system `nf`, `numbers`,
//! `ix.number`), and what all value controls share.
//!
//! [`NumberField`]: h 24 (`size.control`), px 8 (`space.2`), `radius.m`, value in `type.value.m`,
//! unit muted next to the value in a recessed well.
//!
//! | Input | What happens (`ix.number`) |
//! |---|---|
//! | Drag ↕ | 1 px = 1 step; the pointer is hidden and grabbed, the value runs in the field and a value bar (`accent.surface`) shows where it is in the range |
//! | Shift / Ctrl drag | fine (step × 0.1, 1 px = 0.1 step) / coarse (step × 10) |
//! | Double-click | text entry with the value preselected; Enter applies, Esc discards, a click elsewhere applies |
//! | Alt-click | the default value |
//! | ↑ ↓ (focused or hovered), mouse wheel (hovered) | one step, Shift fine, Ctrl coarse |
//! | Enter (focused) | text entry, for keyboard users |
//!
//! [`NumberField::key`] puts the name inside the box, as the editors' toolbars draw their fields
//! ("Länge 16 Steps", "Vel 66"): the key left in `type.value.s` `text.3`, the value right in
//! `type.value.m` with its unit after it. Text entry then starts right of the key.
//!
//! AccessKit: role `SpinButton`, the localized name the caller gives, the value as number and as text
//! with unit ("124.00 BPM"), range and step; increment, decrement and set-value requests work.
//!
//! The rest of this module is shared by the value controls ([`super::knob`], [`super::fader`]):
//! the value accessor, the drag gesture with grabbed pointer ([`crate::drag`]), the text entry,
//! keyboard and wheel steps, the AccessKit value properties and the gallery sample helpers.

use std::ops::RangeInclusive;

use egui::accesskit::{Action, ActionData};
use egui::emath::Numeric;
use egui::text::CCursorRange;
use egui::{
    Align, Area, Color32, Context, CornerRadius, CursorIcon, Event, EventFilter, FocusDirection,
    Frame, Id, IdMap, Key, Margin, MouseWheelUnit, Order, Painter, PointerButton, Rect, Response,
    Role, Sense, Stroke, StrokeKind, TextEdit, Ui, Vec2, Widget, WidgetInfo, pos2, vec2,
};
use komponist_model::format::MINUS;
use komponist_tokens::egui_support::color32;
use komponist_tokens::typography::{self, TypeStyle};
use komponist_tokens::{color, radius, size, space};

// The helpers every widget shares live in `widgets/mod.rs`; the number field uses them
// (they were copied here by WP-21 before WP-20 merged).
use super::metrics::number_field as metrics;
pub(crate) use super::styled_galley as galley;
pub(crate) use super::{is_still, sense, text_pos};
use crate::drag::{self, ClickAction, ValueDrag};
use crate::state::State;
use crate::theme::corner_radius;
use crate::{focus, fonts, px, tooltip};

// ---------------------------------------------------------------------------------------------
// The number field

/// Converts a value to text (without unit).
pub type Formatter<'a> = Box<dyn 'a + Fn(f64) -> String>;
/// Parses typed text into a value; `None` if it is not a value.
pub type Parser<'a> = Box<dyn 'a + Fn(&str) -> Option<f64>>;

/// Reads the value (`None`) or writes and reads it back (`Some`), like egui's `DragValue`, so a
/// control works on any number type.
pub(crate) type GetSet<'a> = Box<dyn 'a + FnMut(Option<f64>) -> f64>;

/// The [`GetSet`] of `value`; integer types round (egui's `from_f64` truncates).
pub(crate) fn get_set<N: Numeric>(value: &mut N) -> GetSet<'_> {
    Box::new(move |v| {
        if let Some(v) = v {
            *value = N::from_f64(if N::INTEGRAL { v.round() } else { v });
        }
        value.to_f64()
    })
}

/// A draggable number field: `ui.add(NumberField::new(&mut bpm, "Tempo").unit("BPM"))`.
///
/// The response is `changed()` when the value changed; `drag_started()` / `drag_stopped()` mark
/// a gesture (one undo step for the caller).
pub struct NumberField<'a> {
    get_set: GetSet<'a>,
    name: String,
    unit: String,
    range: RangeInclusive<f64>,
    step: f64,
    default: f64,
    decimals: Option<usize>,
    width: f32,
    format: Option<Formatter<'a>>,
    parse: Option<Parser<'a>>,
    key: Option<String>,
    icon: Option<komponist_tokens::Icon>,
    compact_icon: bool,
    text_entry: bool,
}

impl<'a> NumberField<'a> {
    /// A field for `value` with the localized accessible `name` ("Tempo"). Range 0..=100, step 1,
    /// default = the range start, until set otherwise.
    pub fn new<N: Numeric>(value: &'a mut N, name: impl Into<String>) -> Self {
        Self {
            get_set: get_set(value),
            name: name.into(),
            unit: String::new(),
            range: 0.0..=100.0,
            step: 1.0,
            default: 0.0,
            decimals: None,
            width: metrics::WIDTH,
            format: None,
            parse: None,
            key: None,
            icon: None,
            compact_icon: false,
            text_entry: true,
        }
    }

    /// The key inside the box, left of the value ("Länge"); the value then stands right with its
    /// unit after it.
    #[must_use]
    pub fn key(mut self, key: impl Into<String>) -> Self {
        self.key = Some(key.into());
        self.icon = None;
        self
    }

    /// Replaces the visible label with an icon. The field name stays available to
    /// assistive technology and in its tooltip.
    #[must_use]
    pub fn icon(mut self, icon: komponist_tokens::Icon) -> Self {
        self.icon = Some(icon);
        self.key = None;
        self
    }

    /// Tightens the icon and value spacing for a narrow field.
    #[must_use]
    pub fn compact_icon(mut self) -> Self {
        self.compact_icon = true;
        self
    }

    /// No text entry (double-click and Enter do nothing), for fields whose text is not a number
    /// ("1/4", "C4").
    #[must_use]
    pub fn no_text_entry(mut self) -> Self {
        self.text_entry = false;
        self
    }

    /// The unit shown on the right ("BPM", "dB"); typing it in text entry is allowed.
    #[must_use]
    pub fn unit(mut self, unit: impl Into<String>) -> Self {
        self.unit = unit.into();
        self
    }

    /// The range; drags, steps and text entry clamp to it.
    #[must_use]
    pub fn range(mut self, range: RangeInclusive<f64>) -> Self {
        self.range = range;
        self
    }

    /// One step: what 1 px of drag, ↑ ↓ and a wheel notch change.
    #[must_use]
    pub fn step(mut self, step: f64) -> Self {
        self.step = step.abs().max(f64::MIN_POSITIVE);
        self
    }

    /// The value Alt-click sets.
    #[must_use]
    pub fn default_value(mut self, default: f64) -> Self {
        self.default = default;
        self
    }

    /// Decimals of the default text format; without it, as many as the step needs.
    #[must_use]
    pub fn decimals(mut self, decimals: usize) -> Self {
        self.decimals = Some(decimals);
        self
    }

    /// Width in points (default [`metrics::WIDTH`]).
    #[must_use]
    pub fn width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }

    /// A custom text format (without unit), e.g. [`komponist_model::format::fmt_db`].
    #[must_use]
    pub fn format(mut self, format: impl 'a + Fn(f64) -> String) -> Self {
        self.format = Some(Box::new(format));
        self
    }

    /// A custom parser for text entry, e.g. [`komponist_model::format::parse_db`].
    #[must_use]
    pub fn parse(mut self, parse: impl 'a + Fn(&str) -> Option<f64>) -> Self {
        self.parse = Some(Box::new(parse));
        self
    }

    fn text(&self, value: f64) -> String {
        match &self.format {
            Some(f) => f(value),
            None => format_number(value, self.decimals.unwrap_or(decimals_for(self.step))),
        }
    }

    fn parsed(&self, text: &str) -> Option<f64> {
        match &self.parse {
            Some(p) => p(text),
            None => parse_number(text, &self.unit),
        }
    }
}

/// How the number field looks in a state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Look {
    /// Background.
    pub fill: Color32,
    /// Value text.
    pub value: Color32,
    /// Unit text.
    pub unit: Color32,
    /// The value bar while dragging (`accent.surface`), if shown.
    pub bar: Option<Color32>,
    /// Text entry: 1 px accent ring inside the field and the value preselected.
    pub editing: bool,
    /// Keyboard focus ring outside the field.
    pub focus_ring: bool,
}

/// The recessed field palette, including the drag bar and focus and entry outlines.
pub fn look(state: State, editing: bool) -> Look {
    let base = Look {
        fill: color32(color::WELL),
        value: color32(color::TEXT_1),
        unit: color32(color::TEXT_3),
        bar: None,
        editing: false,
        focus_ring: state.focused && !state.disabled,
    };
    if state.disabled {
        Look {
            focus_ring: false,
            ..base
        }
    } else if editing {
        Look {
            editing: true,
            focus_ring: false,
            ..base
        }
    } else if state.pressed {
        // The design shows dragging on surface.3 with the value bar, not two steps up.
        Look {
            bar: Some(color32(color::ACCENT_SURFACE)),
            ..base
        }
    } else if state.hovered {
        Look {
            fill: color32(color::SURFACE_0),
            ..base
        }
    } else {
        base
    }
}

/// Text style of the value.
pub const VALUE_TEXT: TypeStyle = typography::VALUE_M;
/// Text style of the muted unit.
pub const UNIT_TEXT: TypeStyle = typography::VALUE_S;

/// Paints a value with its unit in a well. Returns whether the value was elided.
pub fn paint(
    painter: &Painter,
    rect: Rect,
    look: &Look,
    value: &str,
    unit: &str,
    fraction: f32,
) -> bool {
    let r = paint_base(painter, rect, look, fraction);
    let elided = paint_value(painter, r, look, value, unit, ValueLayout::Plain);
    paint_rings(painter, r, look);
    elided
}

enum ValueLayout {
    Plain,
    Keyed,
    CompactIcon,
}

fn paint_value(
    painter: &Painter,
    r: Rect,
    look: &Look,
    value: &str,
    unit: &str,
    layout: ValueLayout,
) -> bool {
    let ppp = painter.pixels_per_point();
    let (left_padding, right_padding) = match layout {
        ValueLayout::CompactIcon => (space::SPACE_0_5, space::SPACE_1),
        _ => (space::SPACE_2, space::SPACE_2),
    };
    let left = r.left() + left_padding;
    let mut right = r.right() - right_padding;
    let unit_galley = (!unit.is_empty())
        .then(|| painter.layout_job(fonts::layout_job(unit, &UNIT_TEXT, Color32::PLACEHOLDER)));
    let unit_room = unit_galley
        .as_ref()
        .map_or(0.0, |g| g.size().x + space::SPACE_1);
    let mut unit_x = right;
    let mut elided = false;
    if !value.is_empty() {
        let layout_value = |style, right: f32| {
            let mut job = fonts::layout_job(value, style, Color32::PLACEHOLDER);
            job.wrap =
                egui::text::TextWrapping::truncate_at_width((right - left - unit_room).max(0.0));
            painter.layout_job(job)
        };
        let mut g = layout_value(&VALUE_TEXT, right);
        if g.elided && matches!(layout, ValueLayout::CompactIcon) {
            g = layout_value(&UNIT_TEXT, right);
            if g.elided {
                right = r.right() - space::SPACE_0_5;
                for style in [&typography::VALUE_XXS, &typography::VALUE_XS] {
                    g = layout_value(style, right);
                    if !g.elided {
                        break;
                    }
                }
            }
        }
        elided = g.elided;
        let x = if matches!(layout, ValueLayout::Keyed) {
            (right - unit_room - g.size().x).max(left)
        } else {
            left
        };
        let pos = text_pos(r, &g, x, ppp);
        unit_x = x + g.size().x + space::SPACE_1;
        if look.editing {
            let sel = Rect::from_min_size(pos, g.size()).expand2(vec2(px::line_width(ppp), 0.0));
            painter.rect_filled(sel, CornerRadius::ZERO, color32(color::ACCENT_SURFACE));
        }
        painter.galley(pos, g, look.value);
    }
    if let Some(g) = unit_galley {
        let pos = text_pos(r, &g, unit_x.min(right - g.size().x), ppp);
        painter.galley(pos, g, look.unit);
    }
    elided
}

fn paint_rings(painter: &Painter, rect: Rect, look: &Look) {
    if look.editing {
        paint_entry_ring(painter, rect, radius::M);
    }
    if look.focus_ring {
        focus::paint_ring(painter, rect, radius::M);
    }
}

/// Background and value bar of a field: returns the pixel-snapped rect.
fn paint_base(painter: &Painter, rect: Rect, look: &Look, fraction: f32) -> Rect {
    let ppp = painter.pixels_per_point();
    let r = px::snap_rect(rect, ppp);
    px::fill(painter, r, radius::M, look.fill);
    if let Some(bar) = look.bar {
        let w = px::snap(r.width() * fraction.clamp(0.0, 1.0), ppp);
        if w > 0.0 {
            let rad = radius::M.round() as u8;
            let full = w >= r.width();
            let cr = CornerRadius {
                nw: rad,
                sw: rad,
                ne: if full { rad } else { 0 },
                se: if full { rad } else { 0 },
            };
            let bar_rect = Rect::from_min_size(r.min, vec2(w, r.height()));
            painter.rect_filled(bar_rect, cr, bar);
        }
    }
    super::surface::well_edge(painter, r, radius::M);
    r
}

/// Where the text entry of a keyed field starts: right of the key and a gap of `space.2`.
fn keyed_entry_left(painter: &Painter, rect: Rect, key: &str) -> f32 {
    let g = painter.layout_job(fonts::layout_job(key, &UNIT_TEXT, Color32::PLACEHOLDER));
    rect.left() + space::SPACE_2 + g.size().x + space::SPACE_2
}

/// Paints a field with its key inside (`Länge 16 Steps`): the key left (`type.value.s`,
/// `text.3`), `value` (with its unit) right-aligned in `type.value.m`. With `look.editing` and an
/// empty `value` only the key and the rings are painted, and the text edit goes right of the key
/// (see [`keyed_entry_left`]).
pub fn paint_keyed(
    painter: &Painter,
    rect: Rect,
    look: &Look,
    key: &str,
    value: &str,
    fraction: f32,
) {
    let r = paint_base(painter, rect, look, fraction);
    let remaining = paint_key(painter, r, key, look.unit);
    paint_value(painter, remaining, look, value, "", ValueLayout::Keyed);
    paint_rings(painter, r, look);
}

fn paint_key(painter: &Painter, rect: Rect, key: &str, ink: Color32) -> Rect {
    let galley = painter.layout_job(fonts::layout_job(key, &UNIT_TEXT, Color32::PLACEHOLDER));
    let x = rect.left() + space::SPACE_2;
    let pos = text_pos(rect, &galley, x, painter.pixels_per_point());
    let right = (x + galley.size().x).min(rect.right());
    painter.galley(pos, galley, ink);
    Rect::from_min_max(pos2(right, rect.top()), rect.max)
}

/// The 1 px accent ring inside a field in text entry (`box-shadow: inset 0 0 0 1px accent`).
pub(crate) fn paint_entry_ring(painter: &Painter, rect: Rect, radius: f32) {
    let ppp = painter.pixels_per_point();
    painter.rect_stroke(
        px::snap_rect(rect, ppp),
        corner_radius(radius),
        Stroke::new(px::line_width(ppp), color32(color::ACCENT)),
        StrokeKind::Inside,
    );
}

impl Widget for NumberField<'_> {
    fn ui(mut self, ui: &mut Ui) -> Response {
        let (min, max) = range_bounds(&self.range);
        let size = vec2(self.width, size::CONTROL);
        let (rect, mut response) = ui.allocate_exact_size(size, sense(ui, Sense::click_and_drag()));
        let id = response.id;
        let ctx = ui.ctx().clone();
        let old = (self.get_set)(None);
        let mut value = old;
        let live = !is_still(ui) && response.enabled();
        if !response.enabled() && entry::is_open(&ctx, id) {
            entry::discard(&ctx, id);
        }

        if live && !entry::is_open(&ctx, id) {
            match value_control_click(&response, DoubleClick::TextEntry) {
                ClickAction::Reset => value = self.default,
                ClickAction::TextEntry if self.text_entry => {
                    entry::open(&ctx, id, self.text(value));
                }
                ClickAction::TextEntry | ClickAction::None => {}
            }
            let step = self.step;
            let start = || ValueDrag::number(value, min, max, step);
            let quantise = Quantise { step, min, max };
            if let Some(v) = drag_gesture_with(&response, start, Some(quantise)) {
                value = v;
            }
            let steps = key_steps(ui, &response) + wheel_steps(ui, &response);
            if steps != 0.0 {
                value = snap_to(value + steps * step, step * drag::FINE);
            }
            if self.text_entry && response.has_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                entry::open(&ctx, id, self.text(value));
            }
            let (ak_steps, ak_set) = accesskit_requests(ui, id);
            value += f64::from(ak_steps) * step;
            if let Some(v) = ak_set {
                value = v;
            }
            if response.hovered() || response.dragged() {
                ui.set_cursor_icon(CursorIcon::ResizeVertical);
            }
        }

        let st = State::of(ui, &response);
        let editing = live && entry::is_open(&ctx, id);
        let lk = look(st, editing);
        let fraction = normalized(value.clamp(min, max), min, max) as f32;
        let text = self.text(value.clamp(min, max));
        let painter = &super::surface::field_painter(ui.painter(), st.disabled);
        let shown = if editing { "" } else { &text };
        if let Some(key) = &self.key {
            let r = paint_base(painter, rect, &lk, fraction);
            let remaining = paint_key(painter, r, key, lk.unit);
            paint_value(
                painter,
                remaining,
                &lk,
                shown,
                &self.unit,
                ValueLayout::Keyed,
            );
            paint_rings(painter, r, &lk);
        } else if let Some(icon) = self.icon {
            let r = paint_base(painter, rect, &lk, fraction);
            let side = super::metrics::base::FIELD_ICON;
            let (padding, layout) = if self.compact_icon {
                (space::SPACE_1, ValueLayout::CompactIcon)
            } else {
                (space::SPACE_2, ValueLayout::Plain)
            };
            let position = pos2(r.left() + padding, r.center().y - side / 2.0);
            let glyph = Rect::from_min_size(position, egui::Vec2::splat(side));
            super::surface::field_icon(ui, glyph, icon, lk.unit, st.disabled);
            let value_rect = Rect::from_min_max(pos2(glyph.right(), r.top()), r.max);
            let elided = paint_value(painter, value_rect, &lk, shown, &self.unit, layout);
            paint_rings(painter, r, &lk);
            let tip = super::tooltip::Tip::new(&self.name);
            if self.compact_icon && elided {
                tip.detail(shown).attach(&response);
            } else {
                tip.attach(&response);
            }
        } else {
            paint(painter, rect, &lk, shown, &self.unit, fraction);
        }
        if editing {
            let unit_w = if self.unit.is_empty() {
                0.0
            } else {
                galley(ui, &self.unit, &UNIT_TEXT).size().x + space::SPACE_1
            };
            let left = match &self.key {
                Some(key) => keyed_entry_left(ui.painter(), rect, key),
                None if self.icon.is_some() => {
                    let padding = if self.compact_icon {
                        space::SPACE_1 + space::SPACE_0_5
                    } else {
                        2.0 * space::SPACE_2
                    };
                    rect.left() + super::metrics::base::FIELD_ICON + padding
                }
                None => rect.left() + space::SPACE_2,
            };
            let text_rect = Rect::from_min_max(
                pos2(left, rect.top()),
                pos2(
                    (rect.right() - space::SPACE_2 - unit_w).max(left),
                    rect.bottom(),
                ),
            );
            match entry::show(ui, id, text_rect, &self.name) {
                entry::Outcome::Editing => {}
                entry::Outcome::Cancel => {}
                entry::Outcome::Commit(t) => {
                    if let Some(v) = self.parsed(&t) {
                        value = v;
                    }
                }
            }
        }

        let value = clamp_finite(value, min, max, old);
        if value != old {
            (self.get_set)(Some(value));
            response.mark_changed();
        }
        let value = (self.get_set)(None);
        let text = self.text(value);
        let shown = if self.unit.is_empty() {
            text
        } else {
            format!("{text} {}", self.unit)
        };
        expose_value(
            &response,
            Role::SpinButton,
            &self.name,
            value,
            shown,
            min..=max,
            self.step,
        );
        response
    }
}

// ---------------------------------------------------------------------------------------------
// Number text

/// Decimals that show a value of `step` exactly enough: 1 → 0, 0.5 → 1, 0.01 → 2.
pub fn decimals_for(step: f64) -> usize {
    let mut d = 0;
    let mut s = step.abs();
    while d < 6 && (s - s.round()).abs() > 1e-9 {
        s *= 10.0;
        d += 1;
    }
    d
}

/// `value` with `decimals` decimals and the typographic minus (U+2212); never "−0.00".
pub fn format_number(value: f64, decimals: usize) -> String {
    let text = format!("{value:.decimals$}");
    match text.strip_prefix('-') {
        Some(rest) if rest.chars().any(|c| c.is_ascii_digit() && c != '0') => {
            format!("{MINUS}{rest}")
        }
        Some(rest) => rest.to_owned(),
        None => text,
    }
}

/// Parses typed number text: optional sign (`+`, `-`, `−`), digits with one `.` or `,`, an
/// optional `unit` suffix; whitespace is ignored. `None` for anything else (no exponents, no
/// `inf`).
pub fn parse_number(text: &str, unit: &str) -> Option<f64> {
    let text: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    let unit: String = unit.chars().filter(|c| !c.is_whitespace()).collect();
    let body = if !unit.is_empty() && text.to_lowercase().ends_with(&unit.to_lowercase()) {
        &text[..text.len() - unit.len()]
    } else {
        &text
    };
    let (negative, digits) = match body.strip_prefix(['-', MINUS]) {
        Some(rest) => (true, rest),
        None => (false, body.strip_prefix('+').unwrap_or(body)),
    };
    let mut point = false;
    let mut digit = false;
    for c in digits.chars() {
        match c {
            '0'..='9' => digit = true,
            '.' | ',' if !point => point = true,
            _ => return None,
        }
    }
    if !digit {
        return None;
    }
    let v: f64 = digits.replace(',', ".").parse().ok()?;
    Some(if negative { -v } else { v })
}

// ---------------------------------------------------------------------------------------------
// Shared by the value controls

/// `(min, max)` of a range, ordered.
pub(crate) fn range_bounds(range: &RangeInclusive<f64>) -> (f64, f64) {
    let (a, b) = (*range.start(), *range.end());
    if a <= b { (a, b) } else { (b, a) }
}

/// Where `value` lies in `min..=max`, 0–1.
pub(crate) fn normalized(value: f64, min: f64, max: f64) -> f64 {
    if max > min {
        ((value - min) / (max - min)).clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// `value` clamped to `min..=max`; `fallback` if it is not a number.
pub(crate) fn clamp_finite(value: f64, min: f64, max: f64, fallback: f64) -> f64 {
    if value.is_nan() {
        fallback
    } else {
        value.clamp(min, max)
    }
}

/// `value` rounded to a multiple of `quantum` (float noise from repeated steps).
pub(crate) fn snap_to(value: f64, quantum: f64) -> f64 {
    if quantum > 0.0 {
        (value / quantum).round() * quantum
    } else {
        value
    }
}

fn drag_key(id: Id) -> Id {
    id.with("komponist_value_drag")
}

/// The drag gesture of a value control behind `response`: on the first pass of a drag it grabs
/// and hides the pointer ([`drag::grab_pointer`]) and starts the [`ValueDrag`] from `start`
/// (counting the movement since the press, which egui needs to decide on a drag); then it adds
/// the raw pointer movement of each pass ([`drag::pointer_delta`]) at the speed of the held
/// modifiers. Returns the new value while dragging. Releases the pointer when the drag stops.
///
/// Quantised drags ([`ValueDrag::number`]) quantise to the step at the current speed, so
/// Shift-drag moves in 0.1 steps ("Schritt × 0,1") and Ctrl-drag in 10 steps.
pub(crate) fn drag_gesture(response: &Response, start: impl FnOnce() -> ValueDrag) -> Option<f64> {
    drag_gesture_with(response, start, None)
}

/// The absolute drag gesture of a fader behind `response` ([`drag::AbsoluteDrag`]): the thumb
/// (fraction 0 bottom … 1 top, `fraction` = where it is now, `top`/`len` = its reference y at the
/// top and its travel) sticks to the pointer. Hides the pointer for the gesture
/// ([`drag::grab_pointer_absolute`]: unlike [`drag_gesture`] it must keep moving). Returns the
/// new fraction while dragging.
pub(crate) fn absolute_drag_gesture(
    response: &Response,
    top: f32,
    len: f32,
    fraction: f32,
) -> Option<f32> {
    let ctx = &response.ctx;
    let key = drag_key(response.id).with("absolute");
    let (press, latest, shift) = ctx.input(|i| {
        (
            i.pointer.press_origin(),
            i.pointer.latest_pos(),
            i.modifiers.shift,
        )
    });
    if response.drag_started() {
        drag::grab_pointer_absolute(ctx);
        let press_y = press.or(latest)?.y;
        let mut d = drag::AbsoluteDrag::start(top, len, fraction, press_y);
        let f = d.update(latest.map_or(press_y, |p| p.y), shift);
        ctx.data_mut(|m| m.insert_temp(key, d));
        Some(f)
    } else if response.dragged() {
        let mut d = ctx.data(|m| m.get_temp::<drag::AbsoluteDrag>(key))?;
        let y = latest?.y;
        let f = d.update(y, shift);
        ctx.data_mut(|m| m.insert_temp(key, d));
        Some(f)
    } else {
        if response.drag_stopped() {
            drag::release_pointer(ctx);
            ctx.data_mut(|m| m.remove::<drag::AbsoluteDrag>(key));
        }
        None
    }
}

/// The quantisation of a drag: its step and range.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Quantise {
    pub step: f64,
    pub min: f64,
    pub max: f64,
}

/// [`drag_gesture`] for a quantised drag: the step is refined by the modifiers (Shift 0.1 step,
/// Ctrl 10 steps, counted from the start value), and a drag that hits the end of the range
/// reaches it exactly.
pub(crate) fn drag_gesture_with(
    response: &Response,
    start: impl FnOnce() -> ValueDrag,
    quantise: Option<Quantise>,
) -> Option<f64> {
    let ctx = &response.ctx;
    let key = drag_key(response.id);
    let modifiers = ctx.input(|i| i.modifiers);
    let refine = |d: ValueDrag| match quantise {
        Some(q) => d.with_step(q.step * drag::speed(modifiers)),
        None => d,
    };
    let result = |d: &ValueDrag| match quantise {
        Some(q) => {
            // `with_step(0)` drops the quantisation: the accumulated, clamped value.
            let raw = d.with_step(0.0).value();
            if raw <= q.min || raw >= q.max {
                raw
            } else {
                d.value()
            }
        }
        None => d.value(),
    };
    if response.drag_started() {
        drag::grab_pointer(ctx);
        let moved = ctx.input(
            |i| match (i.pointer.press_origin(), i.pointer.latest_pos()) {
                (Some(a), Some(b)) => b - a,
                _ => Vec2::ZERO,
            },
        );
        let mut d = refine(start());
        d.drag(moved, modifiers);
        ctx.data_mut(|m| m.insert_temp(key, d));
        Some(result(&d))
    } else if response.dragged() {
        let d = ctx.data(|m| m.get_temp::<ValueDrag>(key));
        let mut d = refine(d.unwrap_or_else(start));
        d.drag(drag::pointer_delta(ctx), modifiers);
        ctx.data_mut(|m| m.insert_temp(key, d));
        Some(result(&d))
    } else {
        if response.drag_stopped() {
            drag::release_pointer(ctx);
            ctx.data_mut(|m| m.remove::<ValueDrag>(key));
        }
        None
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum DoubleClick {
    Reset,
    TextEntry,
}

/// A click gives the control focus for keyboard editing. Release focus after a drag or a
/// double-click reset so application shortcuts work again.
pub(crate) fn value_control_click(response: &Response, double_click: DoubleClick) -> ClickAction {
    with_value_controls(&response.ctx, |controls| {
        controls.current.insert(response.id, double_click);
    });
    if response.drag_stopped() || (double_click == DoubleClick::Reset && response.double_clicked())
    {
        response.surrender_focus();
    } else if response.clicked() || response.drag_started() {
        response.request_focus();
    }
    match double_click {
        DoubleClick::Reset => ClickAction::of_control(response),
        DoubleClick::TextEntry => ClickAction::of(response),
    }
}

#[derive(Clone, Default)]
struct ValueControls {
    pass: u64,
    current: IdMap<DoubleClick>,
    previous: IdMap<DoubleClick>,
    hovered_steps: Option<(Id, f64)>,
}

fn with_value_controls<R>(ctx: &Context, f: impl FnOnce(&mut ValueControls) -> R) -> R {
    let pass = ctx.cumulative_pass_nr();
    let key =
        Id::unique("komponist_ui::widgets::number_field::value_controls").with(ctx.viewport_id());
    ctx.data_mut(|data| {
        let controls = data.get_temp_mut_or_default::<ValueControls>(key);
        if controls.pass != pass {
            std::mem::swap(&mut controls.current, &mut controls.previous);
            controls.current.clear();
            controls.hovered_steps = None;
            if controls.pass + 1 != pass {
                controls.previous.clear();
            }
            controls.pass = pass;
        }
        f(controls)
    })
}

/// The value control under the mouse that takes ↑ and ↓. egui hit-tests against the previous
/// pass, so only controls that accepted value input in that pass are eligible.
fn hovered_value_control(ctx: &Context) -> Option<Id> {
    if ctx.text_edit_focused()
        || super::floating::current(ctx).is_some()
        || ctx.input(|i| !i.focused || i.pointer.any_down())
    {
        return None;
    }
    let hovered = ctx.interaction_snapshot(|i| i.hovered.clone());
    let id = with_value_controls(ctx, |controls| {
        hovered
            .into_iter()
            .find(|id| controls.previous.contains_key(id))
    })?;
    let response = ctx.read_response(id)?;
    (response.enabled()
        && response.hovered()
        && ctx.memory(|m| m.is_above_modal_layer(response.layer_id)))
    .then_some(id)
}

fn arrow_step(event: &Event) -> Option<f64> {
    let Event::Key {
        key,
        pressed: true,
        modifiers,
        ..
    } = event
    else {
        return None;
    };
    let direction = match key {
        Key::ArrowUp => 1.0,
        Key::ArrowDown => -1.0,
        _ => return None,
    };
    Some(drag::step_delta(direction, 1.0, *modifiers))
}

/// Updates value control focus and routes hover keys before the app handles shortcuts.
pub fn prepare_value_control_input(ctx: &Context) {
    // A key press can arrive in the same pass as the mouse release.
    if let Some(id) = ctx.memory(|m| m.focused())
        && let Some(double_click) =
            with_value_controls(ctx, |controls| controls.previous.get(&id).copied())
    {
        let (clicked, drag_stopped) = ctx.interaction_snapshot(|i| (i.clicked, i.drag_stopped));
        if drag_stopped == Some(id)
            || (clicked == Some(id)
                && double_click == DoubleClick::Reset
                && ctx.input(|i| i.pointer.button_double_clicked(PointerButton::Primary)))
        {
            ctx.memory_mut(|m| m.surrender_focus(id));
        }
    }
    route_hovered_value_keys(ctx);
}

fn route_hovered_value_keys(ctx: &Context) {
    if !ctx.input(|i| i.key_pressed(Key::ArrowUp) || i.key_pressed(Key::ArrowDown)) {
        return;
    }
    let Some(id) = hovered_value_control(ctx) else {
        return;
    };
    let mut steps = 0.0;
    ctx.input_mut(|i| {
        i.events.retain(|event| {
            if let Some(step) = arrow_step(event) {
                steps += step;
                false
            } else {
                true
            }
        });
    });
    ctx.memory_mut(|m| m.move_focus(FocusDirection::None));
    with_value_controls(ctx, |controls| controls.hovered_steps = Some((id, steps)));
}

/// ↑ ↓ on the hovered or focused control, with Shift for fine steps and Ctrl for coarse ones.
pub(crate) fn key_steps(ui: &Ui, response: &Response) -> f64 {
    let ctx = ui.ctx();
    // Standalone widgets use the same routing even when there is no application shortcut handler.
    route_hovered_value_keys(ctx);
    let hovered_steps = with_value_controls(ctx, |controls| controls.hovered_steps);
    let focused = response.has_focus();
    if focused {
        ui.memory_mut(|m| {
            m.set_focus_lock_filter(
                response.id,
                EventFilter {
                    vertical_arrows: true,
                    ..Default::default()
                },
            );
        });
    }
    if let Some((id, steps)) = hovered_steps {
        return if id == response.id { steps } else { 0.0 };
    }
    if focused && super::floating::current(ctx).is_none() {
        ui.input(|i| i.events.iter().filter_map(arrow_step).sum())
    } else {
        0.0
    }
}

/// Mouse-wheel notches over the control behind `response` (+ up), with the speed of the
/// modifiers. Pixel-based wheels (touchpads) accumulate to whole lines. Swallows the scroll while
/// the pointer is over the control (also egui's smoothed rest of it), so a surrounding scroll
/// area stays put.
pub(crate) fn wheel_steps(ui: &mut Ui, response: &Response) -> f64 {
    if !response.hovered() {
        return 0.0;
    }
    let frame = ui.ctx().cumulative_frame_nr();
    ui.data_mut(|d| d.insert_temp(Id::NULL.with(WHEEL_OVER), frame));
    let key = response.id.with("komponist_wheel");
    let line = ui.ctx().options(|o| o.input_options.line_scroll_speed);
    let mut acc: f64 = ui.data(|d| d.get_temp(key)).unwrap_or(0.0);
    let mut steps = 0.0;
    ui.input_mut(|i| {
        for event in &i.events {
            if let Event::MouseWheel {
                unit,
                delta,
                modifiers,
                ..
            } = event
            {
                // Some systems turn Shift + wheel into horizontal scrolling.
                let d = if delta.y != 0.0 { delta.y } else { delta.x };
                let speed = drag::speed(*modifiers);
                match unit {
                    MouseWheelUnit::Line | MouseWheelUnit::Page => {
                        steps += f64::from(d.signum()) * speed;
                    }
                    MouseWheelUnit::Point => {
                        acc += f64::from(d / line);
                        let whole = acc.trunc();
                        acc -= whole;
                        steps += whole * speed;
                    }
                }
            }
        }
        i.smooth_scroll_delta = Vec2::ZERO;
    });
    ui.data_mut(|d| d.insert_temp(key, acc));
    if steps != 0.0 {
        mark_wheel_turn(response);
    }
    steps
}

/// Share the control's wheel gesture with callers that group edits for undo.
pub(super) fn mark_wheel_turn(response: &Response) {
    let frame = response.ctx.cumulative_frame_nr();
    let time = response.ctx.input(|i| i.time);
    response.ctx.data_mut(|d| {
        d.insert_temp(response.id.with(WHEEL_TURNED), frame);
        d.insert_temp(response.id.with(WHEEL_TURNED_AT), time);
    });
}

const WHEEL_OVER: &str = "komponist_wheel_over";
const WHEEL_TURNED: &str = "komponist_wheel_turned";
const WHEEL_TURNED_AT: &str = "komponist_wheel_turned_at";

/// Whether the pointer was over a control that takes the mouse wheel in this or the last frame
/// (knob, fader, number field, graph handle). A scroll area that lays out before its controls
/// asks this and leaves the wheel alone then.
pub fn wheel_over_control(ctx: &Context) -> bool {
    let now = ctx.cumulative_frame_nr();
    ctx.data(|d| d.get_temp::<u64>(Id::NULL.with(WHEEL_OVER)))
        .is_some_and(|f| now.saturating_sub(f) <= 1)
}

/// Whether the wheel changed the control behind `response` in this frame. A caller that makes
/// undo steps turns a burst of such frames into one gesture ([`WHEEL_GESTURE_IDLE`]).
pub fn wheel_turned(response: &Response) -> bool {
    let now = response.ctx.cumulative_frame_nr();
    response
        .ctx
        .data(|d| d.get_temp::<u64>(response.id.with(WHEEL_TURNED)))
        == Some(now)
}

/// Seconds without a wheel notch after which a wheel gesture ends.
pub const WHEEL_GESTURE_IDLE: f64 = 0.4;

/// Whether the value tooltip of the control behind `response` shows in this pass: while it is
/// dragged, and while the wheel turns it (until [`WHEEL_GESTURE_IDLE`] after the last notch, or
/// the pointer leaves). Schedules the repaint that hides the tooltip after a wheel burst. Call it
/// after [`wheel_steps`].
pub(crate) fn value_tooltip_live(ui: &Ui, response: &Response) -> bool {
    if response.dragged() {
        return true;
    }
    let Some(at) = ui.data(|d| d.get_temp::<f64>(response.id.with(WHEEL_TURNED_AT))) else {
        return false;
    };
    let idle = ui.input(|i| i.time) - at;
    if idle >= WHEEL_GESTURE_IDLE || !response.hovered() {
        return false;
    }
    ui.ctx()
        .request_repaint_after_secs((WHEEL_GESTURE_IDLE - idle).max(0.0) as f32);
    true
}

/// AccessKit requests for the control `id` in this pass: increments minus decrements, and the
/// last requested value.
pub fn accesskit_requests(ui: &Ui, id: Id) -> (i32, Option<f64>) {
    ui.input(|i| {
        let steps = i.num_accesskit_action_requests(id, Action::Increment) as i32
            - i.num_accesskit_action_requests(id, Action::Decrement) as i32;
        let mut set = None;
        for request in i.accesskit_action_requests(id, Action::SetValue) {
            if let Some(ActionData::NumericValue(v)) = request.data {
                set = Some(v);
            }
        }
        (steps, set)
    })
}

/// Tells AccessKit what the control behind `response` is: `role`, localized `name`, the value as
/// number and as `text` (with unit), range and step, and the actions it takes.
pub fn expose_value(
    response: &Response,
    role: Role,
    name: &str,
    value: f64,
    text: String,
    range: RangeInclusive<f64>,
    step: f64,
) {
    let enabled = response.enabled();
    response.widget_info(|| {
        let mut info = WidgetInfo::labeled(role, enabled, name);
        info.value = Some(value);
        info.current_text_value = Some(text.clone());
        info
    });
    let (min, max) = (*range.start(), *range.end());
    response.ctx.accesskit_node_builder(response.id, |node| {
        node.set_min_numeric_value(min);
        node.set_max_numeric_value(max);
        node.set_numeric_value_step(step);
        if enabled {
            node.add_action(Action::SetValue);
            if value < max {
                node.add_action(Action::Increment);
            }
            if value > min {
                node.add_action(Action::Decrement);
            }
        }
    });
}

/// Opens the text entry of the value control whose response has id `id` (a knob, number field or
/// mini fader), with `text` selected: the "Wert eingeben" entry of a context menu. The control
/// shows the entry in its next pass; Enter applies, Esc discards.
pub fn open_value_entry(ctx: &Context, id: Id, text: String) {
    entry::open(ctx, id, text);
}

/// Shows the open text entry of the value control `id` in `rect`, for a control drawn outside
/// this crate (a slider list row); `Some(text)` once the user commits it with Enter or by
/// leaving it, `None` while typing, after Esc or when no entry is open.
pub fn show_value_entry(ui: &mut Ui, id: Id, rect: Rect, name: &str) -> Option<String> {
    if !entry::is_open(ui.ctx(), id) {
        return None;
    }
    match entry::show(ui, id, rect, name) {
        entry::Outcome::Commit(text) => Some(text),
        entry::Outcome::Editing | entry::Outcome::Cancel => None,
    }
}

/// Discard the current text entry of a value control.
pub fn close_value_entry(ctx: &Context, id: Id) {
    entry::discard(ctx, id);
}

/// Whether the value control currently shows its text entry.
pub fn value_entry_open(ctx: &Context, id: Id) -> bool {
    entry::is_open(ctx, id)
}

/// Text entry of a value control: a text edit over the value, with the text preselected. Enter
/// applies, Esc discards, losing the focus otherwise (a click elsewhere) applies. The open entry
/// and its text live in egui memory under the control's id.
pub(crate) mod entry {
    use super::*;

    fn key(id: Id) -> Id {
        id.with("komponist_value_entry")
    }

    /// An open entry: its text, and whether it opened in this pass.
    #[derive(Clone, Debug, Default)]
    struct Open {
        text: String,
        fresh: bool,
    }

    fn select_all(ctx: &Context, edit: Id, text: &str) {
        let mut st = TextEdit::load_state(ctx, edit).unwrap_or_default();
        st.cursor
            .set_char_range(Some(CCursorRange::select_all_str(text)));
        TextEdit::store_state(ctx, edit, st);
    }

    /// The id of the text edit of control `id`.
    pub fn edit_id(id: Id) -> Id {
        id.with("komponist_value_entry_edit")
    }

    /// Opens the text entry of control `id` with `text`, all of it selected; it takes the
    /// keyboard focus when it is shown.
    pub fn open(ctx: &Context, id: Id, text: String) {
        select_all(ctx, edit_id(id), &text);
        ctx.data_mut(|d| d.insert_temp(key(id), Open { text, fresh: true }));
    }

    /// `true` while the text entry of control `id` is open.
    pub fn is_open(ctx: &Context, id: Id) -> bool {
        ctx.data(|d| d.get_temp::<Open>(key(id))).is_some()
    }

    /// Discards an entry when its control can no longer be edited.
    pub(crate) fn discard(ctx: &Context, id: Id) {
        ctx.data_mut(|d| d.remove::<Open>(key(id)));
        ctx.memory_mut(|m| m.surrender_focus(edit_id(id)));
    }

    fn load(ctx: &Context, id: Id) -> Open {
        ctx.data(|d| d.get_temp::<Open>(key(id)))
            .unwrap_or_default()
    }

    /// What became of the entry in this pass.
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub enum Outcome {
        /// Still typing.
        Editing,
        /// Enter or focus lost: apply the text.
        Commit(String),
        /// Esc: discard.
        Cancel,
    }

    /// Shows the text edit of the open entry of control `id` in `rect` (`type.value.m`,
    /// `text.1`, no frame). Its accessible name is "`name` Eingabe".
    pub fn show(ui: &mut Ui, id: Id, rect: Rect, name: &str) -> Outcome {
        let Open { mut text, fresh } = load(ui.ctx(), id);
        let edit = edit_id(id);
        let response = ui.place(rect, text_edit(&mut text, edit, rect.width()));
        finish(ui.ctx(), id, &response, text, fresh, name)
    }

    /// Shows the open entry of control `id` floating above `anchor` (the knob, the fader thumb),
    /// in the place of the value tooltip: `surface.0`, accent ring, `radius.s`, as high as the
    /// value tooltip, at least `min_width` wide.
    pub fn show_floating(
        ctx: &Context,
        id: Id,
        anchor: Rect,
        name: &str,
        min_width: f32,
    ) -> Outcome {
        let (pos, align) = tooltip::Placement::Above.anchor(anchor);
        let edit = edit_id(id);
        let Open { mut text, fresh } = load(ctx, id);
        let inner = Area::new(id.with("komponist_value_entry_area"))
            .order(Order::Tooltip)
            .fixed_pos(pos)
            .pivot(align)
            .show(ctx, |ui| {
                let margin = tooltip::value_frame().inner_margin;
                Frame::new()
                    .fill(color32(color::SURFACE_0))
                    .corner_radius(corner_radius(radius::S))
                    .stroke(Stroke::new(
                        px::line_width(ui.pixels_per_point()),
                        color32(color::ACCENT),
                    ))
                    .inner_margin(margin)
                    .show(ui, |ui| {
                        let w = galley(ui, &text, &VALUE_TEXT).size().x.max(min_width);
                        ui.add(text_edit(&mut text, edit, w))
                    })
                    .inner
            })
            .inner;
        finish(ctx, id, &inner, text, fresh, name)
    }

    fn text_edit<'t>(text: &'t mut String, edit: Id, width: f32) -> TextEdit<'t> {
        TextEdit::singleline(text)
            .id(edit)
            .frame(Frame::NONE)
            .margin(Margin::ZERO)
            .font(fonts::font_id(&VALUE_TEXT))
            .text_color(color32(color::TEXT_1))
            .desired_width(width)
            .align(egui::Align2::LEFT_CENTER)
    }

    fn finish(
        ctx: &Context,
        id: Id,
        response: &Response,
        text: String,
        fresh: bool,
        name: &str,
    ) -> Outcome {
        let label = crate::lang(ctx).ui_number_entry(name);
        ctx.accesskit_node_builder(response.id, |n| n.set_label(label));
        if fresh {
            // Focus now, after the text edit exists: the double-click that opened the entry
            // would otherwise count as a click elsewhere and take the focus away again.
            select_all(ctx, response.id, &text);
            ctx.memory_mut(|m| m.request_focus(response.id));
            ctx.data_mut(|d| d.insert_temp(key(id), Open { text, fresh: false }));
            return Outcome::Editing;
        }
        if response.lost_focus() {
            ctx.data_mut(|d| d.remove::<Open>(key(id)));
            let (enter, escape) =
                ctx.input(|i| (i.key_pressed(Key::Enter), i.key_pressed(Key::Escape)));
            if enter || escape {
                // Back to the control, so the keyboard user goes on from there.
                ctx.memory_mut(|m| m.request_focus(id));
            }
            if escape {
                Outcome::Cancel
            } else {
                Outcome::Commit(text)
            }
        } else {
            ctx.data_mut(|d| d.insert_temp(key(id), Open { text, fresh: false }));
            Outcome::Editing
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Gallery

/// A row of gallery sample columns, `gap` apart, top-aligned, wrapping when the card is too
/// narrow.
pub(crate) fn sample_row(ui: &mut Ui, gap: f32, add: impl FnOnce(&mut Ui)) {
    let layout = egui::Layout::left_to_right(Align::Min).with_main_wrap(true);
    ui.with_layout(layout, |ui| {
        ui.spacing_mut().item_spacing = vec2(gap, space::SPACE_4);
        add(ui);
    });
}

/// A gallery sample column exactly `width` wide (so a wrapping row can place it): contents
/// top-down with `align`, `gap` apart.
pub(crate) fn column<R>(
    ui: &mut Ui,
    width: f32,
    align: Align,
    gap: f32,
    add: impl FnOnce(&mut Ui) -> R,
) -> R {
    ui.allocate_ui_with_layout(vec2(width, 0.0), egui::Layout::top_down(align), |ui| {
        ui.set_width(width);
        ui.spacing_mut().item_spacing.y = gap;
        add(ui)
    })
    .inner
}

/// Width of `text` set in `style` on one line.
pub(crate) fn text_width(ui: &Ui, text: &str, style: &TypeStyle) -> f32 {
    galley(ui, text, style).size().x
}

/// A caption in `type.value.s` (Mono 10, `text.3`), on one line.
pub(crate) fn caption(ui: &mut Ui, text: &str) -> Response {
    ui.add(egui::Label::new(fonts::rich_text(text, &typography::VALUE_S)).extend())
}

/// Value text in `type.value.m` and `color`, on one line.
pub(crate) fn value_label(ui: &mut Ui, text: &str, color: [u8; 4]) -> Response {
    let rich = fonts::rich_text(text, &typography::VALUE_M).color(color32(color));
    ui.add(egui::Label::new(rich).extend())
}

/// The samples of the design (`numbers`) in a still picture: label, state, value, unit,
/// text entry.
const SAMPLES: [(&str, State, &str, &str, bool); 6] = [
    ("standard", State::REST, "124.00", "BPM", false),
    ("hover · Cursor ↕", State::HOVERED, "124.00", "BPM", false),
    (
        "ziehen · Wertbalken",
        State::PRESSED,
        "131.50",
        "BPM",
        false,
    ),
    ("texteingabe", State::REST, "124.00", "BPM", true),
    ("fokus", State::FOCUSED, "\u{2212}6.0", "dB", false),
    ("deaktiviert", State::DISABLED, "\u{2212}6.0", "dB", false),
];

/// One still number field, for the gallery: `state` (text entry if `editing`) showing `value`,
/// the value bar at `fraction`. Not interactive; AccessKit sees an image named `name`.
pub fn still(
    ui: &mut Ui,
    name: &str,
    state: State,
    value: &str,
    unit: &str,
    editing: bool,
    fraction: f32,
) -> Response {
    let (rect, response) =
        ui.allocate_exact_size(vec2(metrics::WIDTH, size::CONTROL), Sense::hover());
    response.widget_info(|| WidgetInfo::labeled(Role::Image, false, name));
    paint(
        &super::surface::field_painter(ui.painter(), state.disabled),
        rect,
        &look(state, editing),
        value,
        unit,
        fraction,
    );
    response
}

/// The card content "Zahlenfeld, ziehbar": the six states of the design, then live fields.
pub fn gallery(ui: &mut Ui) {
    ui.spacing_mut().item_spacing.y = space::SPACE_4;
    sample_row(ui, space::SPACE_4, |ui| {
        for (label, st, value, unit, editing) in SAMPLES {
            // The design's drag sample fills 46 % of the field.
            let fraction = if st.pressed { 0.46 } else { 0.0 };
            let width = metrics::WIDTH.max(text_width(ui, label, &typography::VALUE_S));
            column(ui, width, Align::Min, space::SPACE_2, |ui| {
                let name = format!("Zahlenfeld · {label}");
                still(ui, &name, st, value, unit, editing, fraction);
                caption(ui, label);
            });
        }
    });
    live_row(ui);
}

/// The live values of the gallery card, kept in egui memory.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Live {
    tempo: f64,
    volume: f32,
    velocity: i32,
    length: i32,
}

impl Default for Live {
    fn default() -> Self {
        Self {
            tempo: 124.0,
            volume: -6.0,
            velocity: 100,
            length: 16,
        }
    }
}

fn live_row(ui: &mut Ui) {
    let id = Id::unique("komponist_gallery_number_live");
    let mut live: Live = ui.data(|d| d.get_temp(id)).unwrap_or_default();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = space::SPACE_4;
        ui.add(
            NumberField::new(&mut live.tempo, "Tempo")
                .unit("BPM")
                .range(20.0..=300.0)
                .step(1.0)
                .decimals(2)
                .default_value(120.0),
        );
        ui.add(db_field(&mut live.volume, "Lautstärke"));
        ui.add(
            NumberField::new(&mut live.velocity, "Velocity")
                .range(1.0..=127.0)
                .default_value(100.0),
        );
        ui.add(
            NumberField::new(&mut live.length, "Länge")
                .key("Länge")
                .unit("Steps")
                .range(1.0..=32.0)
                .default_value(16.0)
                .width(108.0),
        );
        caption(
            ui,
            &format!(
                "live · {} BPM · {} dB · Vel {}",
                format_number(live.tempo, 2),
                komponist_model::format::fmt_db(live.volume),
                live.velocity
            ),
        );
    });
    ui.data_mut(|d| d.insert_temp(id, live));
}

/// A number field for a level in dB: −70 (shown as −∞) … +6, step 0.1, default 0.0, text from
/// [`komponist_model::format::fmt_db`] and [`komponist_model::format::parse_db`].
pub fn db_field<'a>(db: &'a mut f32, name: impl Into<String>) -> NumberField<'a> {
    use komponist_model::format::{fmt_db, parse_db};
    use komponist_model::project::{VOLUME_DB_MAX, VOLUME_DB_MIN};
    NumberField::new(db, name)
        .unit("dB")
        .range(f64::from(VOLUME_DB_MIN)..=f64::from(VOLUME_DB_MAX))
        .step(0.1)
        .default_value(0.0)
        .format(|v| fmt_db(v as f32))
        .parse(|t| {
            parse_db(t).map(|v| {
                if v == f32::NEG_INFINITY {
                    f64::from(VOLUME_DB_MIN)
                } else {
                    f64::from(v)
                }
            })
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_format_and_parse() {
        assert_eq!(format_number(124.0, 2), "124.00");
        assert_eq!(format_number(-6.0, 1), "\u{2212}6.0");
        assert_eq!(format_number(-0.001, 2), "0.00");
        assert_eq!(format_number(3.0, 0), "3");
        assert_eq!(decimals_for(1.0), 0);
        assert_eq!(decimals_for(0.5), 1);
        assert_eq!(decimals_for(0.01), 2);
        assert_eq!(parse_number("131,5", "BPM"), Some(131.5));
        assert_eq!(parse_number(" 131.5 bpm", "BPM"), Some(131.5));
        assert_eq!(parse_number("\u{2212}6", "dB"), Some(-6.0));
        assert_eq!(parse_number("+6", "dB"), Some(6.0));
        assert_eq!(parse_number("-.5", ""), Some(-0.5));
        for bad in ["", "abc", "1e3", "inf", "1.2.3", "--1", "BPM"] {
            assert_eq!(parse_number(bad, "BPM"), None, "{bad:?}");
        }
    }

    #[test]
    fn looks_follow_the_design() {
        let rest = look(State::REST, false);
        assert_eq!(rest.fill, color32(color::WELL));
        assert_eq!(rest.unit, color32(color::TEXT_3));
        assert_eq!(rest.bar, None);
        assert_eq!(look(State::HOVERED, false).fill, color32(color::SURFACE_0));
        let drag = look(State::PRESSED, false);
        assert_eq!(drag.fill, color32(color::WELL));
        assert_eq!(drag.bar, Some(color32(color::ACCENT_SURFACE)));
        let edit = look(State::REST, true);
        assert_eq!(edit.fill, color32(color::WELL));
        assert!(edit.editing && !edit.focus_ring);
        assert!(look(State::FOCUSED, false).focus_ring);
        let dis = look(State::DISABLED, false);
        assert_eq!(
            (dis.value, dis.unit),
            (color32(color::TEXT_1), color32(color::TEXT_3))
        );
        assert_eq!(dis.fill, color32(color::WELL));
    }

    #[test]
    fn compact_velocity_field_keeps_both_range_endpoints_visible() {
        let ctx = Context::default();
        fonts::install(&ctx);
        ctx.run_ui(Default::default(), |_| {})
            .textures_delta
            .clear();
        ctx.run_ui(Default::default(), |ui| {
            use super::super::metrics::base::{FIELD_ICON, VELOCITY_FIELD_WIDTH};

            let width = VELOCITY_FIELD_WIDTH - space::SPACE_1 - FIELD_ICON;
            let rect = Rect::from_min_size(ui.cursor().min, vec2(width, size::CONTROL));
            for value in ["80–100", "100–127"] {
                let elided = paint_value(
                    ui.painter(),
                    rect,
                    &look(State::REST, false),
                    value,
                    "",
                    ValueLayout::CompactIcon,
                );
                assert!(!elided, "{value} must fit in the compact velocity field");
            }
        })
        .textures_delta
        .clear();
    }

    #[test]
    fn helpers() {
        assert_eq!(range_bounds(&(5.0..=1.0)), (1.0, 5.0));
        assert_eq!(normalized(15.0, 10.0, 20.0), 0.5);
        assert_eq!(normalized(1.0, 1.0, 1.0), 0.0);
        assert_eq!(clamp_finite(f64::NAN, 0.0, 1.0, 0.3), 0.3);
        assert!((snap_to(124.30000000001, 0.1) - 124.3).abs() < 1e-12);
        let mut vel = 100_i32;
        assert_eq!(get_set(&mut vel)(Some(100.6)), 101.0, "integers round");
        let mut bpm = 120.0_f32;
        assert_eq!(get_set(&mut bpm)(Some(120.5)), 120.5);
    }
}
