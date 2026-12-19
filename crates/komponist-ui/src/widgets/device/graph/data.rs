//! What the step-sequence editor ([`super::steps`]) and the sample grid ([`super::sample_grid`])
//! share: the device-data array they show ([`DataView`]), the edits they report ([`DataEdit`]),
//! and the editing itself (device-data note §3, owner decision Q-A, internal notes).
//!
//! **Editing.** A stroke (press and drag; with Shift a straight line from the press point) is
//! drawn locally over the device's values and becomes **one** [`DataEdit::Write`] on release,
//! covering the changed range. Alt-click resets a value to the default. The context menu
//! (template ▸, copy, paste, reverse, flip, shift left and right, clear) and the keys of a focused
//! value (↑ ↓ one step, ← → the neighbour, Strg C/V copy and paste, Strg ← → shift, Entf clear)
//! compute the new values here and are one edit each; a template is a [`DataEdit::Action`]. Copy
//! keeps the values in the editor's clipboard and asks the device nothing. After an edit the
//! drawn values stay on screen and the editor takes no new input until the device reports a new
//! revision, or [`m::PENDING_SECONDS`] passed (an edit that changes nothing brings no new one).
//!
//! **AccessKit.** Every visible value is a `Slider` named „Schritt 7, 13“ („Probe 12, 13“ in
//! the sample grid) with increment, decrement and set-value; a read-only array exposes them
//! disabled.

use std::ops::Range;

use egui::{
    Area, Context, Event, EventFilter, Id, Key, Order, Pos2, Rect, Response, Role, Sense, Ui, pos2,
};
use komponist_model::format::{MINUS, note_name};
use komponist_tokens::egui_support::color32;
use komponist_tokens::{color, space};

pub use komponist_plugin_contract::native_layout::{DataFormat, DataStyle};

use crate::platform::Platform;
use crate::widgets::context_menu::{ContextMenu, Entry};
use crate::widgets::metrics::device::graph::data as m;
use crate::widgets::number_field::{accesskit_requests, expose_value};
use crate::{Lang, fonts, tooltip};

/// One device-data array as an editor shows it: plain data, so the editors draw before the data
/// path exists (and in tests from literal arrays).
#[derive(Clone, Copy, Debug)]
pub struct DataView<'a> {
    /// The values, the array's whole stored length, each inside `min..=max`.
    pub values: &'a [i16],
    /// The domain: lowest value.
    pub min: i16,
    /// The domain: highest value.
    pub max: i16,
    /// Alt-click and Clear set this.
    pub default: i16,
    /// The range shown (the display mode's), inside the domain.
    pub range: (i16, i16),
    /// How a value is written.
    pub format: DataFormat,
    /// How the step editor draws it (the sample grid always stacks).
    pub style: DataStyle,
    /// The labels of a [`DataStyle::Rows`] array, one per value from `min`, in the UI language.
    pub rows: &'a [String],
    /// The device takes edits now; a read-only array shows its values only.
    pub editable: bool,
    /// The device's revision of `values`; every edit names it.
    pub revision: u64,
}

impl<'a> DataView<'a> {
    /// A stacked array of `values` in `min..=max`, editable, default `min`, revision 0.
    pub fn new(values: &'a [i16], min: i16, max: i16) -> Self {
        Self {
            values,
            min,
            max,
            default: min,
            range: (min, max),
            format: DataFormat::Number,
            style: DataStyle::Stack,
            rows: &[],
            editable: true,
            revision: 0,
        }
    }

    /// Drawn as `style`.
    #[must_use]
    pub fn style(mut self, style: DataStyle) -> Self {
        self.style = style;
        self
    }

    /// Showing `range` (a display mode) in `format`.
    #[must_use]
    pub fn mode(mut self, range: (i16, i16), format: DataFormat) -> Self {
        self.range = (range.0.max(self.min), range.1.min(self.max));
        self.format = format;
        self
    }

    /// With the default `default`.
    #[must_use]
    pub fn default_value(mut self, default: i16) -> Self {
        self.default = default;
        self
    }

    /// With row labels.
    #[must_use]
    pub fn rows(mut self, rows: &'a [String]) -> Self {
        self.rows = rows;
        self
    }

    /// Editable or read-only.
    #[must_use]
    pub fn editable(mut self, editable: bool) -> Self {
        self.editable = editable;
        self
    }

    /// At revision `revision`.
    #[must_use]
    pub fn revision(mut self, revision: u64) -> Self {
        self.revision = revision;
        self
    }

    /// `v` held inside the shown range.
    pub fn clamp(&self, v: i32) -> i16 {
        v.clamp(i32::from(self.range.0), i32::from(self.range.1)) as i16
    }

    /// The text of `v`: a note name, a row label or a number (with `+` when the shown range
    /// goes below zero, `−` U+2212 for negatives).
    pub fn text(&self, v: i16) -> String {
        if self.style == DataStyle::Rows
            && let Some(label) = usize::try_from(i32::from(v) - i32::from(self.min))
                .ok()
                .and_then(|i| self.rows.get(i))
        {
            return label.clone();
        }
        match self.format {
            DataFormat::Note => note_name(v.clamp(0, 127) as u8),
            DataFormat::Number if v < 0 => format!("{MINUS}{}", -i32::from(v)),
            DataFormat::Number if v > 0 && self.range.0 < 0 => format!("+{v}"),
            DataFormat::Number => v.to_string(),
        }
    }
}

/// What an edit is, for the undo label the host gives it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DataOp {
    /// A stroke or a Shift line.
    Draw,
    /// Alt-click: one value back to the default.
    Reset,
    /// An arrow key or an AccessKit request on one value.
    Value,
    /// Paste.
    Paste,
    /// Reverse.
    Reverse,
    /// Flip.
    Flip,
    /// Shift left.
    ShiftLeft,
    /// Shift right.
    ShiftRight,
    /// Clear.
    Clear,
}

/// An edit for the device (device-data note §3), computed from the values at `revision`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DataEdit {
    /// Write `values` from index `offset` on: one contiguous range.
    Write {
        /// The revision the values were computed from.
        revision: u64,
        /// The first index written.
        offset: u16,
        /// The new values from `offset` on.
        values: Vec<i16>,
        /// What it was.
        op: DataOp,
    },
    /// Run the device action `id` (a template).
    Action {
        /// The revision shown when it was chosen.
        revision: u64,
        /// The action's id from the layout.
        id: u32,
    },
}

impl DataEdit {
    /// Writes a [`DataEdit::Write`] into `values` as a device would (the gallery's live demos and
    /// tests); `false` for an action or a range outside `values`.
    pub fn apply_to(&self, values: &mut [i16]) -> bool {
        let DataEdit::Write {
            offset,
            values: new,
            ..
        } = self
        else {
            return false;
        };
        let start = usize::from(*offset);
        match values.get_mut(start..start + new.len()) {
            Some(range) => {
                range.copy_from_slice(new);
                true
            }
            None => false,
        }
    }
}

/// The one write that turns `old` into `new`: the range from the first to the last differing
/// value; `None` if they are equal.
pub fn diff_write(old: &[i16], new: &[i16], revision: u64, op: DataOp) -> Option<DataEdit> {
    let first = old.iter().zip(new).position(|(a, b)| a != b)?;
    let last = old.iter().zip(new).rposition(|(a, b)| a != b)?;
    Some(DataEdit::Write {
        revision,
        offset: u16::try_from(first).ok()?,
        values: new[first..=last].to_vec(),
        op,
    })
}

/// The values of a straight line from `a` to `b` ((index, value) each), one per index.
pub fn line(a: (usize, i16), b: (usize, i16)) -> Vec<(usize, i16)> {
    let (lo, hi) = if a.0 <= b.0 { (a, b) } else { (b, a) };
    let n = hi.0 - lo.0;
    (0..=n)
        .map(|k| {
            let v = if n == 0 {
                f64::from(b.1)
            } else {
                // Widened before subtracting: the endpoints may span the whole i16 range.
                f64::from(lo.1) + (f64::from(hi.1) - f64::from(lo.1)) * k as f64 / n as f64
            };
            (lo.0 + k, v.round() as i16)
        })
        .collect()
}

/// A command of the context menu or its key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    /// Run the template with this action id.
    Template(u32),
    /// Copy the values up to the length.
    Copy,
    /// Paste them from the first value on.
    Paste,
    /// Reverse the values up to the length.
    Reverse,
    /// Mirror them in the shown range (around zero where it holds zero).
    Flip,
    /// Rotate them one to the left.
    ShiftLeft,
    /// Rotate them one to the right.
    ShiftRight,
    /// Set them to the default.
    Clear,
}

impl Command {
    fn op(self) -> Option<DataOp> {
        Some(match self {
            Command::Paste => DataOp::Paste,
            Command::Reverse => DataOp::Reverse,
            Command::Flip => DataOp::Flip,
            Command::ShiftLeft => DataOp::ShiftLeft,
            Command::ShiftRight => DataOp::ShiftRight,
            Command::Clear => DataOp::Clear,
            Command::Template(_) | Command::Copy => return None,
        })
    }
}

/// `values` after `command` on the first `len` of them (`clipboard` for Paste); values past
/// `len` stay.
pub fn apply(
    command: Command,
    values: &[i16],
    len: usize,
    view: &DataView<'_>,
    clipboard: &[i16],
) -> Vec<i16> {
    let mut out = values.to_vec();
    let len = len.min(out.len());
    let part = &mut out[..len];
    match command {
        Command::Reverse => part.reverse(),
        Command::ShiftLeft if len > 0 => part.rotate_left(1),
        Command::ShiftRight if len > 0 => part.rotate_right(1),
        Command::Clear => part.fill(view.default),
        Command::Flip => {
            let (lo, hi) = view.range;
            for v in part {
                let flipped = if lo < 0 && hi > 0 {
                    -i32::from(*v)
                } else {
                    i32::from(lo) + i32::from(hi) - i32::from(*v)
                };
                *v = view.clamp(flipped);
            }
        }
        // From the first step on, never past the length: the stored tail stays.
        Command::Paste => {
            for (v, c) in part.iter_mut().zip(clipboard) {
                *v = (*c).clamp(view.min, view.max);
            }
        }
        Command::ShiftLeft | Command::ShiftRight | Command::Template(_) | Command::Copy => {}
    }
    out
}

/// The clipboard all step editors and sample grids share.
fn clipboard_id() -> Id {
    Id::unique("komponist_data_clipboard")
}

/// The values copied last (empty if none).
pub fn clipboard(ctx: &Context) -> Vec<i16> {
    ctx.data(|d| d.get_temp::<Vec<i16>>(clipboard_id()))
        .unwrap_or_default()
}

fn set_clipboard(ctx: &Context, values: Vec<i16>) {
    ctx.data_mut(|d| d.insert_temp(clipboard_id(), values));
}

/// The context menu's template submenu: its label (the action menu's) and the entries.
#[derive(Clone, Copy, Debug)]
pub struct Templates<'a> {
    /// „Vorlage“, the label of the action menu the graph names.
    pub label: &'a str,
    /// (action id, label) in menu order.
    pub entries: &'a [(u32, String)],
}

/// The shortcut label of the primary modifier with `key` („Strg C“, "Ctrl+C", "⌘C").
fn command_label(t: Lang, key: &str) -> String {
    match Platform::current() {
        Platform::Pc => format!("{}{}{key}", t.key_ctrl(), t.key_separator()),
        Platform::Mac => format!("{}{}{key}", t.key_command_mac(), t.key_separator_mac()),
    }
}

/// Opens and shows the context menu on `target`; the command chosen in this pass.
pub(super) fn context_menu(
    target: &Response,
    name: &str,
    templates: Option<Templates<'_>>,
    can_edit: bool,
    has_clipboard: bool,
) -> Option<Command> {
    let t = crate::lang(&target.ctx);
    with_menu(t, templates, can_edit, has_clipboard, |entries| {
        ContextMenu::new(name, entries).show_on(target)
    })
}

/// The context menu of a step editor or sample grid as a still picture (gallery, snapshots):
/// row `highlight` highlighted, the submenu of row `submenu` open.
pub fn menu_still(
    ui: &mut Ui,
    name: &str,
    templates: Option<Templates<'_>>,
    highlight: Option<usize>,
    submenu: Option<usize>,
) {
    let t = crate::lang(ui.ctx());
    with_menu(t, templates, true, true, |entries| {
        ContextMenu::new(name, entries).show_still(ui, highlight, submenu);
    });
}

/// Runs `f` on the entries of the context menu.
fn with_menu<R>(
    t: Lang,
    templates: Option<Templates<'_>>,
    can_edit: bool,
    has_clipboard: bool,
    f: impl FnOnce(&[Entry<'_, Command>]) -> R,
) -> R {
    let shortcuts = [
        command_label(t, "C"),
        command_label(t, "V"),
        command_label(t, "\u{2190}"),
        command_label(t, "\u{2192}"),
    ];
    fn enable(entry: Entry<'_, Command>, on: bool) -> Entry<'_, Command> {
        if on { entry } else { entry.disabled() }
    }
    let template_entries: Vec<Entry<'_, Command>> = templates
        .map(|templates| {
            templates
                .entries
                .iter()
                .map(|(id, label)| enable(Entry::action(label, Command::Template(*id)), can_edit))
                .collect()
        })
        .unwrap_or_default();
    let mut entries = Vec::new();
    if let Some(templates) = templates
        && !template_entries.is_empty()
    {
        let submenu = Entry::submenu(templates.label, &template_entries);
        entries.push(enable(submenu, can_edit));
        entries.push(Entry::separator());
    }
    entries.extend([
        Entry::action(t.ui_steps_copy(), Command::Copy).shortcut(&shortcuts[0]),
        enable(
            Entry::action(t.ui_steps_paste(), Command::Paste).shortcut(&shortcuts[1]),
            can_edit && has_clipboard,
        ),
        enable(
            Entry::action(t.ui_steps_reverse(), Command::Reverse),
            can_edit,
        ),
        enable(Entry::action(t.ui_steps_flip(), Command::Flip), can_edit),
        enable(
            Entry::action(t.ui_steps_shift_left(), Command::ShiftLeft).shortcut(&shortcuts[2]),
            can_edit,
        ),
        enable(
            Entry::action(t.ui_steps_shift_right(), Command::ShiftRight).shortcut(&shortcuts[3]),
            can_edit,
        ),
        Entry::separator(),
        enable(
            Entry::action(t.ui_steps_clear(), Command::Clear).shortcut(t.key_delete()),
            can_edit,
        ),
    ]);
    f(&entries)
}

/// Where the values of an editor are on screen.
pub(super) trait Geometry {
    /// The visible indices.
    fn visible(&self) -> Range<usize>;
    /// The area a press starts a stroke in.
    fn plot(&self) -> Rect;
    /// The column of index `i` (its node, its hover outline).
    fn column(&self, i: usize) -> Rect;
    /// The index and value at `pos`, held inside the visible indices and the shown range.
    fn at(&self, pos: Pos2) -> (usize, i16);
    /// The rect a tooltip for index `i` at value `v` points at.
    fn tip_anchor(&self, i: usize, v: i16) -> Rect;
}

/// What a stroke is drawing.
#[derive(Clone, Debug)]
struct Stroke {
    revision: u64,
    /// The display range and format the points were taken in.
    mode: ((i16, i16), DataFormat),
    /// The pass that ran it last: a stroke whose editor missed a pass (not drawn while another
    /// array was shown) may have missed its release.
    pass: u64,
    base: Vec<i16>,
    now: Vec<i16>,
    anchor: (usize, i16),
    last: (usize, i16),
}

/// An edit sent and not answered yet.
#[derive(Clone, Debug)]
struct Pending {
    revision: u64,
    values: Vec<i16>,
    since: f64,
}

#[derive(Clone, Debug, Default)]
struct EditorState {
    stroke: Option<Stroke>,
    pending: Option<Pending>,
    /// The value pressed on, which takes the keyboard focus once the button is up (egui drops
    /// a focus that a click elsewhere than on the focused widget meets).
    focus_after: Option<usize>,
}

/// How the editor runs this pass.
pub(super) struct Input<'a> {
    /// Takes pointer and keyboard input (not a still, not disabled).
    pub live: bool,
    /// The values up to here count for the commands (the current length).
    pub len: usize,
    /// The accessible name of the graph and its menu.
    pub name: &'a str,
    /// The template submenu.
    pub templates: Option<Templates<'a>>,
    /// The accessible name and the tooltip of index `i` at value text `v`.
    pub names: &'a dyn Fn(usize, &str) -> (String, String),
    /// Forced hover (stills).
    pub hovered: Option<usize>,
}

/// What the editor did this pass.
pub(super) struct Run {
    /// The values to draw (the device's, or the stroke or pending edit over them).
    pub shown: Vec<i16>,
    /// The edit for the device.
    pub edit: Option<DataEdit>,
    /// The index under the pointer.
    pub hovered: Option<usize>,
    /// The index whose node has the keyboard focus.
    pub focused: Option<usize>,
}

/// Runs the editor on `area` (the widget's response) for `view` drawn by `geo`.
pub(super) fn run(
    ui: &mut Ui,
    id: Id,
    area: &Response,
    geo: &dyn Geometry,
    view: &DataView<'_>,
    input: &Input<'_>,
) -> Run {
    let ctx = ui.ctx().clone();
    let key = id.with("komponist_data_editor");
    let mut st: EditorState = ctx.data(|d| d.get_temp(key)).unwrap_or_default();
    let now = ui.input(|i| i.time);
    if st
        .pending
        .as_ref()
        .is_some_and(|p| p.revision != view.revision || now - p.since > m::PENDING_SECONDS)
    {
        st.pending = None;
    }
    if let Some(p) = &st.pending {
        // Keep asking for passes until the timeout can drop it.
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(
            (m::PENDING_SECONDS - (now - p.since)).max(0.0),
        ));
    }
    // A stroke drawn over values that changed underneath it, in a display mode that changed
    // under it, over an array that turned read-only, or by an editor that was not drawn in the
    // pass before, is dropped instead of written.
    let pass = ctx.cumulative_pass_nr();
    if st.stroke.as_ref().is_some_and(|s| {
        s.revision != view.revision
            || s.pass + 1 != pass
            || s.mode != (view.range, view.format)
            || !(input.live && view.editable)
    }) {
        st.stroke = None;
        st.focus_after = None;
    }
    let can_edit = input.live && view.editable && st.pending.is_none();
    let mut edit = None;
    let pointer = ui.input(|i| i.pointer.clone());
    let mods = ui.input(|i| i.modifiers);
    let visible = geo.visible();
    let n = view.values.len();

    // --- Pointer: press, drag, release.
    if can_edit
        && st.stroke.is_none()
        && pointer.primary_pressed()
        // A press and release in one pass (a fast tap) leaves no press origin.
        && let Some(pos) = pointer.press_origin().or_else(|| pointer.latest_pos())
        && geo.plot().contains(pos)
        // Not where a scrolled plot lies hidden under the chain's header.
        && ui.clip_rect().contains(pos)
        && ctx.layer_id_at(pos) == Some(area.layer_id)
    {
        let (i, v) = geo.at(pos);
        st.focus_after = Some(i);
        if mods.alt {
            let mut new = view.values.to_vec();
            if let Some(slot) = new.get_mut(i) {
                *slot = view.default;
            }
            edit = diff_write(view.values, &new, view.revision, DataOp::Reset);
        } else if i < n {
            let mut values = view.values.to_vec();
            values[i] = v;
            st.stroke = Some(Stroke {
                revision: view.revision,
                mode: (view.range, view.format),
                pass,
                base: view.values.to_vec(),
                now: values,
                anchor: (i, v),
                last: (i, v),
            });
        }
    }
    if let Some(stroke) = &mut st.stroke {
        // The release position counts too; a pointer that left the window adds nothing.
        let released = pointer.primary_released();
        if let Some(pos) = pointer
            .latest_pos()
            .filter(|_| pointer.primary_down() || released)
        {
            let (i, v) = geo.at(pos);
            if mods.shift {
                stroke.now.clone_from(&stroke.base);
                for (k, value) in line(stroke.anchor, (i, v)) {
                    if let Some(slot) = stroke.now.get_mut(k) {
                        *slot = value;
                    }
                }
            } else {
                for (k, value) in line(stroke.last, (i, v)) {
                    if let Some(slot) = stroke.now.get_mut(k) {
                        *slot = value;
                    }
                }
            }
            stroke.last = (i, v);
        }
        if !pointer.primary_down() {
            let stroke = st.stroke.take().expect("a stroke");
            edit = diff_write(&stroke.base, &stroke.now, stroke.revision, DataOp::Draw);
            if edit.is_some() {
                st.pending = Some(Pending {
                    revision: stroke.revision,
                    values: stroke.now,
                    since: now,
                });
            }
        }
    }

    if let Some(stroke) = &mut st.stroke {
        stroke.pass = pass;
    }

    // Keys, AccessKit requests and the menu edit only while no stroke owns the editor and no
    // edit is waiting for its reply (a release above may have just made one).
    let can_mutate = can_edit && st.stroke.is_none() && st.pending.is_none() && edit.is_none();

    // --- The values to draw.
    let mut shown = match (&st.stroke, &st.pending) {
        (Some(stroke), _) => stroke.now.clone(),
        (None, Some(p)) => p.values.clone(),
        (None, None) => view.values.to_vec(),
    };

    // --- The context menu.
    let mut command = context_menu(
        area,
        input.name,
        input.templates,
        can_mutate,
        !clipboard(&ctx).is_empty(),
    )
    .filter(|_| input.live);

    // --- One node per visible value; the focused one takes the keys.
    let mut focused = None;
    let mut move_focus = None;
    let range = (f64::from(view.range.0), f64::from(view.range.1));
    for i in visible.clone() {
        let Some(&v) = shown.get(i) else { continue };
        let nid = id.with(("komponist_data_node", i));
        let sense = if input.live {
            Sense::focusable_noninteractive()
        } else {
            Sense::hover()
        };
        let r = ui.interact(geo.column(i), nid, sense);
        let text = view.text(v);
        let (name, _) = (input.names)(i, &text);
        expose_value(
            &r,
            Role::Slider,
            &name,
            f64::from(v),
            text,
            range.0..=range.1,
            1.0,
        );
        if !(input.live && view.editable) {
            ctx.accesskit_node_builder(nid, |node| node.set_disabled());
        }
        let (steps, set) = accesskit_requests(ui, nid);
        let mut target = None;
        if steps != 0 {
            target = Some(i32::from(v) + steps);
        }
        if let Some(set) = set {
            target = Some(set.round() as i32);
        }
        if r.has_focus() && focused.is_none() {
            focused = Some(i);
            ctx.memory_mut(|mem| mem.set_focus_lock_filter(nid, NODE_KEYS));
            match node_keys(ui) {
                Some(NodeKey::Step(d)) => target = Some(i32::from(v) + d),
                Some(NodeKey::Move(d)) => {
                    let to = i as i64 + i64::from(d);
                    if to >= visible.start as i64 && to < visible.end as i64 {
                        move_focus = Some(to as usize);
                    }
                }
                Some(NodeKey::Command(c)) => command = command.or(Some(c)),
                None => {}
            }
        }
        if let Some(target) = target
            && can_mutate
            && edit.is_none()
        {
            let mut new = view.values.to_vec();
            new[i] = view.clamp(target);
            edit = diff_write(view.values, &new, view.revision, DataOp::Value);
        }
    }

    // After the loop, so the next node does not see this pass's key again, and egui's
    // surrender of the focus on a click (in the node's `interact`) has happened.
    if !pointer.any_down()
        && let Some(i) = st.focus_after.take()
    {
        move_focus = Some(i);
    }
    if let Some(to) = move_focus {
        let nid = id.with(("komponist_data_node", to));
        // The filter at once: the next pass may bring the next arrow key before the node runs.
        ctx.memory_mut(|mem| {
            mem.request_focus(nid);
            mem.set_focus_lock_filter(nid, NODE_KEYS);
        });
    }

    // --- Commands.
    if let Some(command) = command
        && edit.is_none()
    {
        match command {
            Command::Copy => set_clipboard(&ctx, view.values[..input.len.min(n)].to_vec()),
            Command::Template(id) if can_mutate => {
                edit = Some(DataEdit::Action {
                    revision: view.revision,
                    id,
                });
                // The result is the device's: the values stay as they are until it answers.
                st.pending = Some(Pending {
                    revision: view.revision,
                    values: view.values.to_vec(),
                    since: now,
                });
            }
            Command::Template(_) => {}
            c if can_mutate => {
                let new = apply(c, view.values, input.len, view, &clipboard(&ctx));
                let op = c.op().expect("an editing command");
                edit = diff_write(view.values, &new, view.revision, op);
            }
            _ => {}
        }
    }
    if let Some(DataEdit::Write { offset, values, .. }) = &edit
        && st.pending.is_none()
    {
        let mut values_now = view.values.to_vec();
        let start = usize::from(*offset);
        values_now[start..start + values.len()].copy_from_slice(values);
        shown.clone_from(&values_now);
        st.pending = Some(Pending {
            revision: view.revision,
            values: values_now,
            since: now,
        });
    }

    // --- Hover and tooltip.
    let hovered = input.hovered.or_else(|| {
        let pos = pointer.hover_pos()?;
        (input.live && area.contains_pointer() && geo.plot().contains(pos)).then(|| geo.at(pos).0)
    });
    let tip = st
        .stroke
        .as_ref()
        .map(|s| s.last.0)
        .or(hovered)
        .filter(|i| visible.contains(i));
    if let Some(i) = tip
        && let Some(&v) = shown.get(i)
        && ui.is_rect_visible(geo.column(i))
    {
        let (_, tip_text) = (input.names)(i, &view.text(v));
        show_tip(
            &ctx,
            id.with("komponist_data_tip"),
            geo.tip_anchor(i, v),
            &tip_text,
        );
    }
    ctx.data_mut(|d| d.insert_temp(key, st));
    Run {
        shown,
        edit,
        hovered,
        focused,
    }
}

/// The keys a focused value keeps from egui's focus navigation.
const NODE_KEYS: EventFilter = EventFilter {
    tab: false,
    horizontal_arrows: true,
    vertical_arrows: true,
    escape: false,
};

enum NodeKey {
    Step(i32),
    Move(i32),
    Command(Command),
}

/// The keys of a focused value in this pass.
fn node_keys(ui: &Ui) -> Option<NodeKey> {
    ui.input(|i| {
        i.events.iter().find_map(|e| {
            let Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } = e
            else {
                return None;
            };
            let cmd = modifiers.command;
            Some(match key {
                Key::ArrowUp => NodeKey::Step(1),
                Key::ArrowDown => NodeKey::Step(-1),
                Key::ArrowLeft if cmd => NodeKey::Command(Command::ShiftLeft),
                Key::ArrowRight if cmd => NodeKey::Command(Command::ShiftRight),
                Key::ArrowLeft => NodeKey::Move(-1),
                Key::ArrowRight => NodeKey::Move(1),
                Key::C if cmd => NodeKey::Command(Command::Copy),
                Key::V if cmd => NodeKey::Command(Command::Paste),
                Key::Delete => NodeKey::Command(Command::Clear),
                _ => return None,
            })
        })
    })
}

/// The hover tooltip of a value: `tooltip::frame`, `type.small`, above `anchor`, without delay
/// (it follows the pointer over the columns and the stroke while drawing).
fn show_tip(ctx: &Context, id: Id, anchor: Rect, text: &str) {
    Area::new(id)
        .order(Order::Tooltip)
        .fixed_pos(pos2(anchor.center().x, anchor.top() - space::SPACE_1))
        .pivot(egui::Align2::CENTER_BOTTOM)
        .interactable(false)
        .show(ctx, |ui| {
            tooltip::frame().show(ui, |ui| {
                let text = fonts::rich_text(text, &tooltip::TEXT).color(color32(color::TEXT_1));
                ui.add(egui::Label::new(text).extend());
            });
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_write_covers_the_changed_range_only() {
        let old = [0, 1, 2, 3, 4];
        let new = [0, 9, 2, 8, 4];
        assert_eq!(
            diff_write(&old, &new, 7, DataOp::Draw),
            Some(DataEdit::Write {
                revision: 7,
                offset: 1,
                values: vec![9, 2, 8],
                op: DataOp::Draw
            })
        );
        assert_eq!(diff_write(&old, &old, 7, DataOp::Draw), None);
    }

    #[test]
    fn a_line_runs_through_every_index_between_its_ends() {
        // Endpoints that span more than i16 can hold as a difference.
        assert_eq!(line((0, -20000), (1, 20000)), [(0, -20000), (1, 20000)]);
        assert_eq!(
            line((0, i16::MIN), (2, i16::MAX)),
            [(0, i16::MIN), (1, -1), (2, i16::MAX)]
        );
        assert_eq!(
            line((2, 0), (6, 8)),
            [(2, 0), (3, 2), (4, 4), (5, 6), (6, 8)]
        );
        assert_eq!(line((3, 5), (1, 1)), [(1, 1), (2, 3), (3, 5)]);
        assert_eq!(line((4, 2), (4, 9)), [(4, 9)]);
    }

    #[test]
    fn commands_work_up_to_the_length_and_keep_the_rest() {
        // Paste never writes past the length, even with a longer clipboard.
        let short = [1, 2, 3, 4, 9, 9];
        let short_view = DataView::new(&short, 0, 15);
        assert_eq!(
            apply(Command::Paste, &short, 4, &short_view, &[7, 7, 7, 7, 7, 7]),
            [7, 7, 7, 7, 9, 9]
        );
        let values = [1, 2, 3, 4, 9, 9];
        let view = DataView::new(&values, 0, 15).default_value(0);
        let run = |c| apply(c, &values, 4, &view, &[]);
        assert_eq!(run(Command::Reverse), [4, 3, 2, 1, 9, 9]);
        assert_eq!(run(Command::ShiftLeft), [2, 3, 4, 1, 9, 9]);
        assert_eq!(run(Command::ShiftRight), [4, 1, 2, 3, 9, 9]);
        assert_eq!(run(Command::Clear), [0, 0, 0, 0, 9, 9]);
        assert_eq!(run(Command::Flip), [14, 13, 12, 11, 9, 9]);
        assert_eq!(
            apply(Command::Paste, &values, 4, &view, &[7, 20, -3]),
            [7, 15, 0, 4, 9, 9]
        );
    }

    #[test]
    fn flip_mirrors_around_zero_where_the_range_holds_it() {
        let values = [-64, 0, 5, 63];
        let view = DataView::new(&values, -64, 63).style(DataStyle::Bipolar);
        assert_eq!(
            apply(Command::Flip, &values, 4, &view, &[]),
            [63, 0, -5, -63]
        );
    }

    #[test]
    fn value_texts_follow_the_format() {
        let wide = [0];
        let all = DataView::new(&wide, i16::MIN, i16::MAX).style(DataStyle::Rows);
        assert_eq!(
            all.text(i16::MAX),
            "+32767",
            "no row labels: a number, no overflow"
        );
        let values = [0];
        let arp = DataView::new(&values, -12, 127).mode((-12, 24), DataFormat::Number);
        assert_eq!(arp.text(4), "+4");
        assert_eq!(arp.text(-4), "\u{2212}4");
        assert_eq!(arp.text(0), "0");
        let fixed = arp.mode((0, 127), DataFormat::Note);
        assert_eq!(fixed.text(60), "C4");
        let rows = ["Puls".to_owned(), "Dreieck".to_owned()];
        let shape = DataView::new(&values, 0, 1)
            .style(DataStyle::Rows)
            .rows(&rows);
        assert_eq!(shape.text(1), "Dreieck");
        assert_eq!(DataView::new(&values, 0, 15).text(13), "13");
    }
}
