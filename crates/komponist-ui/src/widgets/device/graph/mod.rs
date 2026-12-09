//! The graph (device handoff §5): one widget for envelope, EQ, filter, compressor curve,
//! waveform, XY field and LFO shape. A [`GraphSpec`] ([`configs`] has the seven constructors)
//! says what is on it; [`Graph`] draws it, handles the handles and reports what changed.
//!
//! **Drawing**, in this order: grid and axis labels (`line.1`, major `line.2`; `type.value-xs`
//! `text.2`), `Data` (display only, hidden while bypassed), `Region`, `Curve` (1.5 px track colour,
//! 14 % fill to the baseline), `Guide` (dashed), `Marker`, `Handle` (r 5, `surface.0`, 1.5 px
//! `text.1`; selected 2 px accent), then the title. Bypass and disabled: curve and handles in
//! `text.4`, no data. While the configuration's `dimmed` condition holds (a filter that is off),
//! curve and handles are `text.4` too, and the data stays.
//!
//! **Operation**: drag a handle like a knob (Shift fine, Ctrl coarse, Alt-click the default),
//! value tooltip at the handle, the wheel over a handle moves its wheel binding, Tab changes the
//! handle and the arrows move it (Shift fine, Ctrl coarse), Entf asks the host to delete it,
//! a double-click on the empty area asks it for a new point or resets the zoom
//! ([`GraphEvent`]). A disabled graph takes no input; a bypassed one stays operable.
//!
//! **AccessKit**: a group named after the graph; every bound parameter of every visible handle is
//! a `Slider` named „Band 2 Frequenz“ with the value as text; they take increment, decrement
//! and set-value.
//!
//! **Device data** (#425): the step-sequence editor [`steps`] and the sample grid
//! [`sample_grid`] draw a device-data array instead of a curve of parameters; [`data`] holds what
//! they share (the array as plain data, the edits they report, stroke, menu and keys).

pub mod configs;
pub mod data;
pub mod gallery;
pub mod sample_grid;
pub mod spec;
pub mod steps;

use egui::epaint::{Mesh, Vertex, WHITE_UV};
use egui::{
    Color32, CursorIcon, Event, EventFilter, Id, Key, Painter, Pos2, Rect, Response, Role, Sense,
    Shape, Stroke, Ui, Vec2, WidgetInfo, pos2, vec2,
};
use komponist_device_dsp::va_curve;
use komponist_tokens::egui_support::color32;
use komponist_tokens::typography::{self, TypeStyle};
use komponist_tokens::{color, radius, widget};

pub use spec::{
    AreaAction, Axis, AxisKind, Bind, Curve, CurveFn, DataKind, GraphSpec, Grid, Guide, Handle,
    HandleLook, Layer, Marker, MarkerHead, Mode, PosFn, Pred, RangeFn, Region, Stack, StackFn,
    Tick,
};

use crate::drag::{self, speed};
use crate::state::{self, State};
use crate::widgets::metrics::device::graph as m;
use crate::widgets::number_field::{accesskit_requests, expose_value, wheel_steps};
use crate::{focus, fonts, px, tooltip};

/// Share of an axis (or of a slot's range) one keyboard step moves.
const KEY_STEP: f64 = 0.01;
/// Share of a slot's range one wheel notch moves.
const WHEEL_STEP: f64 = 0.02;

/// What the host knows about a slot: its range, default, whether it can be edited and how its
/// value reads (the tooltip and the accessible value).
pub struct SlotInfo<'a> {
    /// Lowest value.
    pub min: f64,
    /// Highest value.
    pub max: f64,
    /// Alt-click.
    pub default: f64,
    /// `false` for a slot that no parameter backs: it takes part in the curve but cannot change.
    pub editable: bool,
    /// The text of a value.
    pub format: Box<dyn Fn(f64) -> String + 'a>,
}

impl<'a> SlotInfo<'a> {
    /// An editable slot in `min..=max`, shown as a plain number.
    pub fn new(min: f64, max: f64, default: f64) -> Self {
        Self {
            min,
            max,
            default,
            editable: true,
            format: Box::new(|v| crate::widgets::number_field::format_number(v, 2)),
        }
    }

    /// The slot of a parameter: its plain range, default and text; with `normalized` its 0–1
    /// position instead (the envelope's segments are drawn from normalised times).
    pub fn from_param(
        info: &komponist_model::params::ParamInfo,
        normalized: bool,
    ) -> SlotInfo<'static> {
        let info = info.clone();
        if normalized {
            let default = info.default_normalized();
            SlotInfo::new(0.0, 1.0, default).format(move |n| info.format(info.to_plain(n)))
        } else {
            let (lo, hi) = info.range();
            let default = info.default;
            SlotInfo::new(lo, hi, default).format(move |v| info.format(v))
        }
    }

    /// With the text function `format`.
    #[must_use]
    pub fn format(mut self, format: impl Fn(f64) -> String + 'a) -> Self {
        self.format = Box::new(format);
        self
    }

    /// Not editable.
    #[must_use]
    pub fn locked(mut self) -> Self {
        self.editable = false;
        self
    }

    fn normalized(&self, v: f64, log: bool) -> f64 {
        let (lo, hi) = (self.min, self.max);
        if hi <= lo {
            return 0.0;
        }
        let v = v.clamp(lo, hi);
        if log && lo > 0.0 {
            (v / lo).ln() / (hi / lo).ln()
        } else {
            (v - lo) / (hi - lo)
        }
    }

    fn denormalized(&self, n: f64, log: bool) -> f64 {
        let n = n.clamp(0.0, 1.0);
        if log && self.min > 0.0 {
            self.min * (self.max / self.min).powf(n)
        } else {
            self.min + n * (self.max - self.min)
        }
    }
}

/// How the graph looks regarding the device's state.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Look {
    /// Track colour, data shown.
    #[default]
    Normal,
    /// Bypassed device: curve and handles `text.4`, no data; still operable.
    Bypass,
    /// Disabled: as bypass, and no input.
    Disabled,
}

/// What the host has to do something about.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum GraphEvent {
    /// A double-click on the empty area (config: [`AreaAction::NewPoint`]): a new point or band at
    /// these axis values.
    AddPoint {
        /// X in axis units.
        x: f64,
        /// Y in axis units.
        y: f64,
    },
    /// Entf on the focused handle with this index.
    Delete(usize),
    /// A double-click on the empty area (config: [`AreaAction::ResetZoom`]).
    ResetZoom,
}

/// The result of [`Graph::show`].
pub struct GraphOutput {
    /// The area's response.
    pub response: Response,
    /// The x-axis value of the pointer captured by the graph area.
    pub pointer_x: Option<f64>,
    /// Slots whose value changed this pass, with the new value (already written to `values`).
    pub changed: Vec<(usize, f64)>,
    /// The selected handle.
    pub selected: Option<usize>,
    /// The slot the selected handle selects as its parameter: the one of the axis moved last, else
    /// its X, Y or wheel binding.
    pub selected_slot: Option<usize>,
    /// The primary binding of the handle hit by a primary press on this pass.
    pub pressed_slot: Option<usize>,
    /// Requests the host acts on.
    pub events: Vec<GraphEvent>,
    /// What the user is doing with the handles: the host brackets it into one undo gesture.
    pub touch: GraphTouch,
}

/// The pointer's work on the handles in one pass of [`Graph::show`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GraphTouch {
    /// A handle was clicked.
    pub clicked: bool,
    /// A drag of a handle started.
    pub drag_started: bool,
    /// A handle is being dragged.
    pub dragging: bool,
    /// A drag of a handle ended.
    pub drag_stopped: bool,
    /// The wheel moved a handle's wheel binding.
    pub wheel: bool,
}

/// Which binding of a handle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Which {
    /// ↔.
    X,
    /// ↕.
    Y,
    /// The mouse wheel.
    Wheel,
}

impl Which {
    const ALL: [Which; 3] = [Which::X, Which::Y, Which::Wheel];

    fn of(self, h: &Handle) -> Option<&Bind> {
        match self {
            Which::X => h.x.as_ref(),
            Which::Y => h.y.as_ref(),
            Which::Wheel => h.wheel.as_ref(),
        }
    }
}

/// How far a handle moves: shares of the axis (`fx`, `fy`: right and up are positive) and of a
/// slot's range for knob-like bindings (`kx`, `ky`, `kw`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Delta {
    /// Along the x axis.
    pub fx: f64,
    /// Along the y axis.
    pub fy: f64,
    /// Knob-like X binding.
    pub kx: f64,
    /// Knob-like Y binding.
    pub ky: f64,
    /// Wheel binding.
    pub kw: f64,
}

impl Delta {
    /// A drag by `acc` px (screen coordinates, accumulated at the speed of the modifiers) on a
    /// plot whose axes are `span` px long.
    pub fn drag(acc: Vec2, span: Vec2) -> Self {
        let share = |px: f32, len: f32| if len > 0.0 { f64::from(px / len) } else { 0.0 };
        Self {
            fx: share(acc.x, span.x),
            fy: share(-acc.y, span.y),
            kx: f64::from(acc.x) / drag::KNOB_FULL_RANGE_PX,
            ky: f64::from(-acc.y) / drag::KNOB_FULL_RANGE_PX,
            kw: 0.0,
        }
    }

    /// An arrow key step: `dx`, `dy` ∈ {−1, 0, 1} at `speed`.
    pub fn key(dx: f64, dy: f64, speed: f64) -> Self {
        let s = KEY_STEP * speed;
        Self {
            fx: dx * s,
            fy: dy * s,
            kx: dx * s,
            ky: dy * s,
            kw: 0.0,
        }
    }

    /// `steps` wheel notches.
    pub fn wheel(steps: f64) -> Self {
        Self {
            kw: steps * WHEEL_STEP,
            ..Self::default()
        }
    }

    fn of(&self, which: Which, mode: Mode) -> f64 {
        match (which, mode) {
            (Which::X, Mode::Axis) => self.fx,
            (Which::Y, Mode::Axis) => self.fy,
            (Which::X, Mode::Knob { .. }) => self.kx,
            (Which::Y, Mode::Knob { .. }) => self.ky,
            (Which::Wheel, _) => self.kw,
        }
    }
}

fn axis_of(spec: &GraphSpec, which: Which) -> Option<&Axis> {
    match which {
        Which::X => Some(&spec.x),
        Which::Y => Some(&spec.y),
        Which::Wheel => None,
    }
}

/// The X axis value of handle `j`, if it is visible and has an X binding.
fn neighbour_x(spec: &GraphSpec, j: usize, values: &[f64]) -> Option<f64> {
    let h = spec.handles.get(j)?;
    if h.visible.as_ref().is_some_and(|p| !p.holds(values)) {
        return None;
    }
    h.x.as_ref().map(|b| b.axis_value(values))
}

/// The new value of the slot behind binding `which` of handle `i` after moving by `delta` from the
/// `start` values; `current` are the values now (the base slots of a chained binding and the
/// neighbours of an order constraint count as they are). `None` if the handle has no such binding,
/// the binding does not apply or the slot cannot be edited.
pub fn moved(
    spec: &GraphSpec,
    infos: &[SlotInfo<'_>],
    start: &[f64],
    current: &[f64],
    i: usize,
    which: Which,
    delta: Delta,
) -> Option<f64> {
    let h = spec.handles.get(i)?;
    let bind = which.of(h)?;
    let info = infos.get(bind.slot)?;
    if !info.editable || !bind.active(current) {
        return None;
    }
    let d = delta.of(which, bind.mode);
    let (knob, log) = match bind.mode {
        Mode::Knob { log } => (true, log),
        Mode::Axis => (false, false),
    };
    let value = match axis_of(spec, which).filter(|_| !knob) {
        Some(axis) => {
            let f0 = axis.fraction(bind.axis_value(start)).clamp(0.0, 1.0);
            let mut v = axis.clamp(axis.value((f0 + d).clamp(0.0, 1.0)));
            if which == Which::X {
                let [before, after] = h.between;
                let lo = before.and_then(|j| neighbour_x(spec, j, current));
                let hi = after.and_then(|j| neighbour_x(spec, j, current));
                if let Some(lo) = lo {
                    v = v.max(lo);
                }
                if let Some(hi) = hi {
                    v = v.min(hi);
                }
            }
            bind.slot_for(v, current)
        }
        None => {
            let n0 = info.normalized(start[bind.slot], log);
            info.denormalized(n0 + d, log)
        }
    };
    Some(value.clamp(info.min.min(info.max), info.max.max(info.min)))
}

/// The place of the plot inside the widget: where the axes start and end in px.
#[derive(Clone, Copy, Debug)]
struct Plot {
    rect: Rect,
    /// x at the axis minimum and maximum.
    xs: (f32, f32),
    /// y at the axis minimum and maximum.
    ys: (f32, f32),
}

impl Plot {
    fn new(spec: &GraphSpec, rect: Rect) -> Self {
        Self {
            rect,
            xs: (rect.left() + spec.x.pad[0], rect.right() - spec.x.pad[1]),
            ys: (rect.bottom() - spec.y.pad[0], rect.top() + spec.y.pad[1]),
        }
    }

    fn x(&self, axis: &Axis, v: f64) -> f32 {
        let f = axis.fraction(v).clamp(-2.0, 3.0) as f32;
        self.xs.0 + f * (self.xs.1 - self.xs.0)
    }

    fn y(&self, axis: &Axis, v: f64) -> f32 {
        let f = axis.fraction(v).clamp(-2.0, 3.0) as f32;
        self.ys.0 + f * (self.ys.1 - self.ys.0)
    }

    fn at(&self, spec: &GraphSpec, x: f64, y: f64) -> Pos2 {
        pos2(self.x(&spec.x, x), self.y(&spec.y, y))
    }

    /// The axis values at a point of the widget.
    fn value_at(&self, spec: &GraphSpec, p: Pos2) -> (f64, f64) {
        let fx = f64::from((p.x - self.xs.0) / (self.xs.1 - self.xs.0));
        let fy = f64::from((p.y - self.ys.0) / (self.ys.1 - self.ys.0));
        (
            spec.x.clamp(spec.x.value(fx.clamp(0.0, 1.0))),
            spec.y.clamp(spec.y.value(fy.clamp(0.0, 1.0))),
        )
    }

    fn span(&self) -> Vec2 {
        vec2((self.xs.1 - self.xs.0).abs(), (self.ys.1 - self.ys.0).abs())
    }
}

/// Where handle `h` is drawn for `values`.
fn handle_value(spec: &GraphSpec, h: &Handle, values: &[f64]) -> (f64, f64) {
    if let Some(at) = &h.at {
        return at.at(values);
    }
    (
        h.x.as_ref().map_or(spec.x.min, |b| b.axis_value(values)),
        h.y.as_ref().map_or(spec.y.min, |b| b.axis_value(values)),
    )
}

fn is_visible(h: &Handle, values: &[f64]) -> bool {
    h.visible.as_ref().is_none_or(|p| p.holds(values))
}

/// The accessible name of binding `which` of `h`: „Band 2 Frequenz“.
pub fn accessible_name(h: &Handle, which: Which) -> String {
    match which.of(h) {
        Some(b) => format!("{} {}", h.name, b.label),
        None => h.name.clone(),
    }
}

/// `color` at `opacity`.
fn with_opacity(c: Color32, opacity: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (opacity * 255.0).round() as u8)
}

/// The graph widget. `values` are the slot values of the host, `infos` describe them (one per
/// slot of the spec).
pub struct Graph<'a> {
    spec: &'a GraphSpec,
    values: &'a mut [f64],
    infos: &'a [SlotInfo<'a>],
    size: Vec2,
    track: Color32,
    look: Look,
    data: &'a [f32],
    trace: &'a [f32],
    playhead: Option<f64>,
    level: Option<f64>,
    note: Option<(&'a str, &'a str)>,
    description: Option<&'a str>,
    selected: Option<Option<usize>>,
    salt: Option<Id>,
}

impl<'a> Graph<'a> {
    /// A graph of `size` px for `spec`.
    pub fn new(
        spec: &'a GraphSpec,
        values: &'a mut [f64],
        infos: &'a [SlotInfo<'a>],
        size: Vec2,
    ) -> Self {
        Self {
            spec,
            values,
            infos,
            size,
            track: color32(color::TEXT_1),
            look: Look::Normal,
            data: &[],
            trace: &[],
            playhead: None,
            level: None,
            note: None,
            description: None,
            selected: None,
            salt: None,
        }
    }

    /// The track colour (`track.base`) of the curve, the fill, a sample and the XY puck.
    #[must_use]
    pub fn track(mut self, track: Color32) -> Self {
        self.track = track;
        self
    }

    /// Normal, bypassed or disabled.
    #[must_use]
    pub fn look(mut self, look: Look) -> Self {
        self.look = look;
        self
    }

    /// The live data of the `Data` layer: 0–1 values spread evenly over the x axis.
    #[must_use]
    pub fn data(mut self, data: &'a [f32]) -> Self {
        self.data = data;
        self
    }

    /// The y values of the `Trace` layer, spread evenly over the x axis.
    #[must_use]
    pub fn trace(mut self, trace: &'a [f32]) -> Self {
        self.trace = trace;
        self
    }

    /// The playhead's x in axis units.
    #[must_use]
    pub fn playhead(mut self, x: Option<f64>) -> Self {
        self.playhead = x;
        self
    }

    /// The input level of the level point in axis units.
    #[must_use]
    pub fn level(mut self, x: Option<f64>) -> Self {
        self.level = x;
        self
    }

    /// A one-line readout (name, value) in the bottom right corner of a plot with [`Marker::Levels`],
    /// styled like the XY readouts (presse: „Detektor“ / „Extern“ while an external sidechain
    /// source is set). Without that marker nothing is drawn.
    #[must_use]
    pub fn levels_note(mut self, note: Option<(&'a str, &'a str)>) -> Self {
        self.note = note;
        self
    }

    /// The accessible description of an authored graph.
    #[must_use]
    pub fn description(mut self, description: Option<&'a str>) -> Self {
        self.description = description;
        self
    }

    /// Shows handle `selected` as selected, whatever the user clicked (stills and tests).
    #[must_use]
    pub fn selected(mut self, selected: Option<usize>) -> Self {
        self.selected = Some(selected);
        self
    }

    /// The id the graph keeps its selection and drag under (default: from its place in the `ui`);
    /// give one that does not change when siblings come and go, e.g. `ui.scope_id().with(…)`.
    #[must_use]
    pub fn id(mut self, id: Id) -> Self {
        self.salt = Some(id);
        self
    }

    /// Updates the selection of a graph with an explicit id from a related control.
    pub fn select_handle(ctx: &egui::Context, graph: Id, selected: Option<usize>) {
        ctx.data_mut(|d| d.insert_temp(graph.with("komponist_graph_selected"), selected));
    }

    /// Draws the graph and handles input.
    pub fn show(mut self, ui: &mut Ui) -> GraphOutput {
        debug_assert_eq!(self.values.len(), self.spec.slots.len());
        debug_assert_eq!(self.infos.len(), self.spec.slots.len());
        let disabled = self.look == Look::Disabled;
        let live = !disabled && !crate::widgets::is_still(ui);
        let sense = if live { Sense::click() } else { Sense::hover() };
        let (rect, area) = ui.allocate_exact_size(self.size, sense);
        let id = self.salt.unwrap_or(area.id);
        area.widget_info(|| WidgetInfo::labeled(Role::Group, !disabled, &self.spec.name));
        if let Some(description) = self.description {
            ui.ctx()
                .accesskit_node_builder(area.id, |node| node.set_description(description));
        }

        let plot = Plot::new(self.spec, rect);
        let input = self.read_input(ui, &area, &plot, id, live);
        self.paint(ui, &plot, id, &input);

        let selected_slot = input.selected.and_then(|i| {
            let h = self.spec.handles.get(i)?;
            let last_of = input
                .last
                .filter(|(j, _)| *j == i)
                .and_then(|(_, w)| w.of(h));
            last_of
                .or(h.x.as_ref())
                .or(h.y.as_ref())
                .or(h.wheel.as_ref())
                .map(|b| b.slot)
        });
        // Merge repeated entries of one slot: the last value counts.
        let mut changed: Vec<(usize, f64)> = Vec::new();
        for (slot, value) in input.changed {
            if let Some(entry) = changed.iter_mut().find(|(s, _)| *s == slot) {
                entry.1 = value;
            } else {
                changed.push((slot, value));
            }
        }
        GraphOutput {
            pointer_x: area
                .interact_pointer_pos()
                .map(|p| plot.value_at(self.spec, p).0),
            response: area,
            changed,
            selected: input.selected,
            selected_slot,
            pressed_slot: input.pressed_slot,
            events: input.events,
            touch: input.touch,
        }
    }

    fn read_input(
        &mut self,
        ui: &mut Ui,
        area: &Response,
        plot: &Plot,
        id: Id,
        live: bool,
    ) -> FrameInput {
        let spec = self.spec;
        let infos = self.infos;
        let values = &mut *self.values;
        let disabled = self.look == Look::Disabled;
        let ctx = ui.ctx().clone();
        let mods = ui.input(|i| i.modifiers);
        let sel_key = id.with("komponist_graph_selected");
        let last_key = id.with("komponist_graph_last");
        let mut input = FrameInput {
            selected: ctx.data(|d| d.get_temp::<Option<usize>>(sel_key)).flatten(),
            last: ctx
                .data(|d| d.get_temp::<Option<(usize, Which)>>(last_key))
                .flatten(),
            ..FrameInput::default()
        };
        let mut hits = Vec::new();
        let primary_button = egui::PointerButton::Primary;
        let primary_pressed = ui.input(|input| input.pointer.button_pressed(primary_button));
        for (i, h) in spec.handles.iter().enumerate() {
            if !is_visible(h, values) {
                continue;
            }
            let (vx, vy) = handle_value(spec, h, values);
            let pos = plot.at(spec, vx, vy);
            let hit = hit_rect(h, pos, plot.rect);
            let hid = id.with(("handle", i));
            // The accessible parameters of a handle: the first binding is the handle's own widget
            // (focus, drag); the others sit below it, so the handle stays on top for the pointer.
            let present: Vec<Which> = Which::ALL
                .into_iter()
                .filter(|w| w.of(h).is_some())
                .collect();
            let primary = present.first().copied();
            for &w in present.iter().skip(1) {
                let eid = hid.with(w as u8);
                let r = ui.interact(hit, eid, Sense::hover());
                expose(&r, infos, values, h, w, !disabled);
                accesskit_changes(ui, eid, spec, infos, values, i, w, &mut input.changed);
            }
            let sense = if live {
                Sense::click_and_drag()
            } else {
                Sense::hover()
            };
            let r = ui.interact(hit, hid, sense);
            match primary {
                Some(w) => {
                    expose(&r, infos, values, h, w, !disabled);
                    accesskit_changes(ui, hid, spec, infos, values, i, w, &mut input.changed);
                }
                None => r.widget_info(|| WidgetInfo::labeled(Role::Button, !disabled, &h.name)),
            }
            hits.push(hit);
            if !live {
                continue;
            }
            input.hot.push((i, r.hovered() || r.dragged(), r.dragged()));
            if primary_pressed && (r.is_pointer_button_down_on() || r.clicked_by(primary_button)) {
                input.pressed_slot = primary.and_then(|binding| binding.of(h)).map(|b| b.slot);
            }
            input.touch.clicked |= r.clicked();
            input.touch.drag_started |= r.drag_started();
            input.touch.dragging |= r.dragged();
            input.touch.drag_stopped |= r.drag_stopped();
            if r.has_focus() {
                input.focused = Some(i);
            }
            if r.clicked() || r.drag_started() {
                r.request_focus();
                input.selected = Some(i);
            }
            let start_values = r.drag_started().then(|| values.to_vec());
            if r.clicked() && mods.alt {
                for w in [Which::X, Which::Y] {
                    if let Some(b) = w.of(h) {
                        let info = &infos[b.slot];
                        if info.editable && b.active(values) && values[b.slot] != info.default {
                            values[b.slot] = info.default;
                            input.changed.push((b.slot, info.default));
                        }
                    }
                }
            }
            // Drag.
            let dkey = hid.with("komponist_graph_drag");
            let follows_pointer = matches!(h.look, HandleLook::Marker(_));
            let finishing = follows_pointer && r.drag_stopped();
            if let Some(start_values) = start_values {
                if !follows_pointer {
                    drag::grab_pointer(&ctx);
                }
                let moved_px =
                    ctx.input(
                        |i| match (i.pointer.press_origin(), i.pointer.latest_pos()) {
                            (Some(a), Some(b)) => b - a,
                            _ => Vec2::ZERO,
                        },
                    );
                ctx.data_mut(|d| {
                    d.insert_temp(
                        dkey,
                        DragState {
                            acc: Vec2::ZERO,
                            start: start_values,
                        },
                    )
                });
                drag_step(&ctx, dkey, moved_px, spec, mods);
            } else if r.dragged() || finishing {
                // Position markers follow the desktop cursor, including pointer acceleration.
                let moved_px = if follows_pointer {
                    ctx.input(|i| i.pointer.delta())
                } else {
                    drag::pointer_delta(&ctx)
                };
                drag_step(&ctx, dkey, moved_px, spec, mods);
            }
            if (r.dragged() || finishing)
                && let Some(state) = ctx.data(|d| d.get_temp::<DragState>(dkey))
            {
                let delta = Delta::drag(effective_acc(state.acc, spec, mods), plot.span());
                input.apply_delta(
                    spec,
                    infos,
                    values,
                    Some(&state.start),
                    i,
                    [(Which::X, delta), (Which::Y, delta)],
                );
                input.tips.push((
                    Rect::from_center_size(pos, Vec2::splat(2.0 * widget::graph::handle::R)),
                    tip_text(h, infos, values),
                ));
            }
            if r.drag_stopped() {
                if !follows_pointer {
                    drag::release_pointer(&ctx);
                }
                ctx.data_mut(|d| d.remove::<DragState>(dkey));
            }
            // Wheel.
            if h.wheel.is_some() {
                let steps = wheel_steps(ui, &r);
                if steps != 0.0
                    && input.apply_delta(
                        spec,
                        infos,
                        values,
                        None,
                        i,
                        [(Which::Wheel, Delta::wheel(steps))],
                    )
                {
                    input.touch.wheel = true;
                    input.selected = Some(i);
                    input.tips.push((
                        Rect::from_center_size(pos, Vec2::splat(2.0 * widget::graph::handle::R)),
                        tip_text(h, infos, values),
                    ));
                }
            }
            // Keys.
            if r.has_focus() {
                ctx.memory_mut(|mem| {
                    mem.set_focus_lock_filter(
                        hid,
                        EventFilter {
                            horizontal_arrows: true,
                            vertical_arrows: true,
                            ..Default::default()
                        },
                    );
                });
                let (key_delta, delete) = key_input(ui, spec);
                if let Some(delta) = key_delta {
                    input.apply_delta(
                        spec,
                        infos,
                        values,
                        None,
                        i,
                        [Which::X, Which::Y].map(|which| (which, delta_for(which, delta))),
                    );
                }
                if delete {
                    input.events.push(GraphEvent::Delete(i));
                }
            }
            if r.hovered() || r.dragged() {
                let icon = match h.look {
                    HandleLook::Edge { .. } | HandleLook::Marker(_) => CursorIcon::ResizeHorizontal,
                    _ => CursorIcon::Grab,
                };
                if !r.dragged() || follows_pointer {
                    ui.set_cursor_icon(icon);
                }
            }
        }
        if live
            && area.double_clicked()
            && !hits
                .iter()
                .any(|hit| ctx.input(|i| i.pointer.latest_pos().is_some_and(|p| hit.contains(p))))
        {
            match spec.on_double_click {
                AreaAction::NewPoint => {
                    if let Some(p) = area.interact_pointer_pos() {
                        let (x, y) = plot.value_at(spec, p);
                        input.events.push(GraphEvent::AddPoint { x, y });
                    }
                }
                AreaAction::ResetZoom => input.events.push(GraphEvent::ResetZoom),
                AreaAction::None => {}
            }
        }
        if let Some(forced) = self.selected {
            input.selected = forced;
        }
        ctx.data_mut(|d| {
            d.insert_temp(sel_key, input.selected);
            d.insert_temp(last_key, input.last);
        });
        input
    }

    fn paint(&self, ui: &Ui, plot: &Plot, id: Id, input: &FrameInput) {
        let rect = plot.rect;
        let spec = self.spec;
        let values = &*self.values;
        let look = self.look;
        let track = self.track;
        let painter = ui.painter().with_clip_rect(rect);
        let ppp = ui.pixels_per_point();
        crate::widgets::surface::well(ui.painter(), rect, radius::M, color32(color::WELL));
        // A configuration that dims itself (a filter that is off) draws its curve and handles as
        // bypassed, but keeps its live data.
        let curve_look = match look {
            Look::Normal if spec.dimmed.as_ref().is_some_and(|d| d.holds(values)) => Look::Bypass,
            look => look,
        };
        let curve_col = if curve_look == Look::Normal {
            track
        } else {
            color32(color::TEXT_4)
        };
        paint_grid(&painter, spec, plot);
        let mut layers: Vec<&Layer> = spec.layers.iter().collect();
        layers.sort_by_key(|l| l.order());
        for layer in layers {
            match layer {
                Layer::Data(kind) if look == Look::Normal => {
                    paint_data(&painter, plot, spec, *kind, self.data, track, values)
                }
                Layer::Data(_) => {}
                Layer::Region(r) => paint_region(&painter, plot, spec, *r, values, curve_col, ppp),
                Layer::Curve(c) => paint_curve(&painter, plot, spec, c, values, curve_col),
                Layer::Stack(s) => paint_stack(&painter, plot, spec, s, values, curve_col),
                Layer::Trace { baseline } if look == Look::Normal => {
                    paint_trace(&painter, plot, spec, *baseline, self.trace, curve_col)
                }
                Layer::Trace { .. } => {}
                Layer::Reference(f) => paint_reference(&painter, plot, spec, f, values),
                Layer::Dashed(at) if at.at(values).0 > spec.x.min => {
                    let x = px::snap(plot.x(&spec.x, at.at(values).0), ppp) + 0.5 / ppp;
                    dashed(
                        &painter,
                        pos2(x, plot.ys.1),
                        pos2(x, plot.ys.0),
                        m::THRESHOLD_DASH,
                        color32(color::TEXT_3),
                        ppp,
                    );
                }
                Layer::Dashed(_) => {}
                Layer::Guide(g) => paint_guide(&painter, plot, spec, *g, values, curve_col, ppp),
                Layer::Marker(mk) => paint_marker(
                    &painter,
                    plot,
                    spec,
                    *mk,
                    values,
                    self.playhead,
                    self.level,
                    ppp,
                ),
            }
        }
        if let Some((name, value)) = self.note
            && spec
                .layers
                .iter()
                .any(|l| matches!(l, Layer::Marker(Marker::Levels)))
        {
            paint_levels_note(&painter, plot, name, value);
        }
        let keyboard_focus = input.focused.filter(|_| focus::is_visible(ui.ctx()));
        for (i, h) in spec.handles.iter().enumerate() {
            if !is_visible(h, values) {
                continue;
            }
            let (vx, vy) = handle_value(spec, h, values);
            let pos = plot.at(spec, vx, vy);
            let (hovered, pressed) = input
                .hot
                .iter()
                .find(|(j, _, _)| *j == i)
                .map_or((false, false), |(_, h, p)| (*h, *p));
            let st = State {
                hovered,
                pressed,
                ..State::REST
            };
            let is_sel = input.selected == Some(i) && look != Look::Disabled;
            paint_handle(
                &painter,
                plot,
                h,
                pos,
                is_sel,
                st,
                keyboard_focus == Some(i),
                curve_look,
                track,
            );
        }
        paint_labels(&painter, spec, plot, ppp);
        paint_readout(ui, &painter, plot, spec, values, self.infos, rect);
        paint_title(ui, &painter, spec, rect);
        for (anchor, text) in &input.tips {
            tooltip::show_value(
                ui.ctx(),
                id.with("tip"),
                *anchor,
                tooltip::Placement::Above,
                text,
            );
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Input helpers

#[derive(Default)]
struct FrameInput {
    changed: Vec<(usize, f64)>,
    events: Vec<GraphEvent>,
    selected: Option<usize>,
    last: Option<(usize, Which)>,
    tips: Vec<(Rect, String)>,
    focused: Option<usize>,
    hot: Vec<(usize, bool, bool)>,
    touch: GraphTouch,
    pressed_slot: Option<usize>,
}

impl FrameInput {
    /// Apply one input to the bindings in order. A drag computes from its captured start.
    /// Wheel and key input compute from the current values before this input. Each binding
    /// sees the values already written by the preceding binding.
    fn apply_delta(
        &mut self,
        spec: &GraphSpec,
        infos: &[SlotInfo<'_>],
        values: &mut [f64],
        drag_start: Option<&[f64]>,
        handle: usize,
        deltas: impl IntoIterator<Item = (Which, Delta)>,
    ) -> bool {
        let current_start;
        let start = if let Some(start) = drag_start {
            start
        } else {
            current_start = values.to_vec();
            &current_start
        };
        let before = self.changed.len();
        for (which, delta) in deltas {
            if let Some(binding) = which.of(&spec.handles[handle])
                && let Some(value) = moved(spec, infos, start, values, handle, which, delta)
                && value != values[binding.slot]
            {
                values[binding.slot] = value;
                self.changed.push((binding.slot, value));
                self.last = Some((handle, which));
            }
        }
        self.changed.len() != before
    }
}

#[derive(Clone, Debug)]
struct DragState {
    /// Pointer movement since the drag started in px, at the speed of the modifiers.
    acc: Vec2,
    /// The values when it started.
    start: Vec<f64>,
}

fn effective_acc(acc: Vec2, spec: &GraphSpec, mods: egui::Modifiers) -> Vec2 {
    if spec.shift_locks_axis && mods.shift {
        if acc.x.abs() >= acc.y.abs() {
            vec2(acc.x, 0.0)
        } else {
            vec2(0.0, acc.y)
        }
    } else {
        acc
    }
}

fn drag_step(ctx: &egui::Context, key: Id, delta: Vec2, spec: &GraphSpec, mods: egui::Modifiers) {
    let mut m = mods;
    if spec.shift_locks_axis {
        // Shift locks an axis here instead of making the drag fine.
        m.shift = false;
    }
    ctx.data_mut(|d| {
        if let Some(mut state) = d.get_temp::<DragState>(key) {
            state.acc += delta * speed(m) as f32;
            d.insert_temp(key, state);
        }
    });
}

fn delta_for(which: Which, d: Delta) -> Delta {
    // Keys move the axis of `which` only.
    match which {
        Which::X => Delta {
            fy: 0.0,
            ky: 0.0,
            ..d
        },
        Which::Y => Delta {
            fx: 0.0,
            kx: 0.0,
            ..d
        },
        Which::Wheel => Delta::default(),
    }
}

/// The arrow keys pressed this pass as a [`Delta`] (one key = ±1 %, Shift fine, Ctrl coarse), and
/// whether Entf was pressed on a deletable graph.
fn key_input(ui: &Ui, spec: &GraphSpec) -> (Option<Delta>, bool) {
    ui.input(|i| {
        let (mut dx, mut dy, mut sp) = (0.0, 0.0, 1.0);
        let mut delete = false;
        for e in &i.events {
            if let Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } = e
            {
                let s = speed(*modifiers);
                match key {
                    Key::ArrowLeft => {
                        dx -= 1.0;
                        sp = s;
                    }
                    Key::ArrowRight => {
                        dx += 1.0;
                        sp = s;
                    }
                    Key::ArrowUp => {
                        dy += 1.0;
                        sp = s;
                    }
                    Key::ArrowDown => {
                        dy -= 1.0;
                        sp = s;
                    }
                    Key::Delete if spec.deletable => delete = true,
                    _ => {}
                }
            }
        }
        (
            (dx != 0.0 || dy != 0.0).then(|| Delta::key(dx, dy, sp)),
            delete,
        )
    })
}

fn hit_rect(h: &Handle, pos: Pos2, rect: Rect) -> Rect {
    match h.look {
        HandleLook::Dot => Rect::from_center_size(
            pos,
            Vec2::splat(2.0 * (widget::graph::handle::R + m::HIT_PAD)),
        ),
        HandleLook::Puck => {
            Rect::from_center_size(pos, Vec2::splat(2.0 * (m::PUCK_R[0] + m::HIT_PAD)))
        }
        HandleLook::Edge { .. } => Rect::from_min_max(
            pos2(pos.x - m::EDGE_HIT, rect.top() + m::EDGE_TOP),
            pos2(pos.x + m::EDGE_HIT, rect.bottom()),
        ),
        HandleLook::Marker(_) => Rect::from_min_max(
            pos2(pos.x - m::EDGE_HIT, rect.top()),
            pos2(pos.x + m::EDGE_HIT, rect.bottom()),
        ),
    }
}

/// The tooltip text of a handle: the values of its X and Y parameters.
fn tip_text(h: &Handle, infos: &[SlotInfo<'_>], values: &[f64]) -> String {
    let mut parts: Vec<String> = Vec::new();
    for w in [Which::X, Which::Y, Which::Wheel] {
        if let Some(b) = w.of(h)
            && b.active(values)
        {
            let text = (infos[b.slot].format)(values[b.slot]);
            if !parts.contains(&text) {
                parts.push(text);
            }
        }
    }
    parts.join(" \u{b7} ")
}

/// Tells AccessKit about binding `which` of `h` behind `r`.
fn expose(
    r: &Response,
    infos: &[SlotInfo<'_>],
    values: &[f64],
    h: &Handle,
    which: Which,
    enabled: bool,
) {
    let Some(b) = which.of(h) else { return };
    let info = &infos[b.slot];
    let name = accessible_name(h, which);
    let v = values[b.slot];
    let text = (info.format)(v);
    let enabled = enabled && info.editable && b.active(values);
    let step = (info.max - info.min) * KEY_STEP;
    expose_value(r, Role::Slider, &name, v, text, info.min..=info.max, step);
    if !enabled {
        r.ctx.accesskit_node_builder(r.id, |n| n.set_disabled());
    }
}

/// AccessKit increment, decrement and set-value requests for binding `which` of handle `i`.
#[allow(clippy::too_many_arguments)]
fn accesskit_changes(
    ui: &Ui,
    id: Id,
    spec: &GraphSpec,
    infos: &[SlotInfo<'_>],
    values: &mut [f64],
    i: usize,
    which: Which,
    changed: &mut Vec<(usize, f64)>,
) {
    let (steps, set) = accesskit_requests(ui, id);
    let Some(b) = spec.handles.get(i).and_then(|h| which.of(h)) else {
        return;
    };
    let cur = values.to_vec();
    let mut new = None;
    if let Some(v) = set {
        let info = &infos[b.slot];
        if info.editable && b.active(&cur) {
            new = Some(v.clamp(info.min.min(info.max), info.max.max(info.min)));
        }
    } else if steps != 0 {
        let d = f64::from(steps) * KEY_STEP;
        let delta = match which {
            Which::X => Delta {
                fx: d,
                kx: d,
                ..Delta::default()
            },
            Which::Y => Delta {
                fy: d,
                ky: d,
                ..Delta::default()
            },
            Which::Wheel => Delta {
                kw: d,
                ..Delta::default()
            },
        };
        new = moved(spec, infos, &cur, &cur, i, which, delta);
    }
    if let Some(v) = new {
        // Order constraints apply to set-value as well.
        let v = if which == Which::X {
            constrain_slot(spec, i, b, v, &cur)
        } else {
            v
        };
        if v != values[b.slot] {
            values[b.slot] = v;
            changed.push((b.slot, v));
        }
    }
}

/// `slot` value `v` of the X binding `b` of handle `i`, held between the neighbours.
fn constrain_slot(spec: &GraphSpec, i: usize, b: &Bind, v: f64, values: &[f64]) -> f64 {
    let Some(h) = spec.handles.get(i) else {
        return v;
    };
    let mut trial = values.to_vec();
    trial[b.slot] = v;
    let mut ax = b.axis_value(&trial);
    if let Some(lo) = h.between[0].and_then(|j| neighbour_x(spec, j, values)) {
        ax = ax.max(lo);
    }
    if let Some(hi) = h.between[1].and_then(|j| neighbour_x(spec, j, values)) {
        ax = ax.min(hi);
    }
    b.slot_for(ax, values)
}

// ---------------------------------------------------------------------------------------------
// Painting

fn text_galley(
    painter: &Painter,
    text: &str,
    style: &TypeStyle,
    color: Color32,
) -> std::sync::Arc<egui::Galley> {
    painter.layout_job(fonts::layout_job(text, style, color))
}

fn paint_grid(painter: &Painter, spec: &GraphSpec, plot: &Plot) {
    let rect = plot.rect;
    let line = |major: bool| color32(if major { color::LINE_2 } else { color::LINE_1 });
    let (xs, ys) = if spec.grid_inside {
        ((plot.xs.0, plot.xs.1), (plot.ys.1, plot.ys.0))
    } else {
        ((rect.left(), rect.right()), (rect.top(), rect.bottom()))
    };
    for t in spec.x.ticks() {
        let x = plot.x(&spec.x, t.value);
        px::vline(painter, x, ys.0..=ys.1, line(t.major));
    }
    for t in spec.y.ticks() {
        let y = plot.y(&spec.y, t.value);
        px::hline(painter, xs.0..=xs.1, y, line(t.major));
    }
}

/// The axis labels, on top of everything but the title (`W_eq` draws them last).
fn paint_labels(painter: &Painter, spec: &GraphSpec, plot: &Plot, ppp: f32) {
    let rect = plot.rect;
    if spec.x.labels {
        for t in spec.x.ticks() {
            if let Some(label) = &t.label {
                let g = text_galley(
                    painter,
                    label,
                    &typography::VALUE_XS,
                    color32(color::TEXT_2),
                );
                let x = plot.x(&spec.x, t.value) + m::LABEL_DX;
                let top = rect.bottom() - m::LABEL_BASELINE - g.size().y * 0.8;
                painter.galley(
                    pos2(px::snap(x, ppp), px::snap(top, ppp)),
                    g,
                    color32(color::TEXT_2),
                );
            }
        }
    }
    if spec.y.labels {
        for t in spec.y.ticks() {
            if let Some(label) = &t.label {
                let g = text_galley(
                    painter,
                    label,
                    &typography::VALUE_XS,
                    color32(color::TEXT_2),
                );
                let y = plot.y(&spec.y, t.value);
                painter.galley(
                    pos2(rect.left() + m::LABEL_DX, px::snap(y - g.size().y, ppp)),
                    g,
                    color32(color::TEXT_2),
                );
            }
        }
    }
}

/// A mesh filling the strip between the polylines `top` and `bottom` (same length).
fn strip(top: &[Pos2], bottom: &[Pos2], color: Color32) -> Shape {
    let mut mesh = Mesh::default();
    for (t, b) in top.iter().zip(bottom) {
        mesh.vertices.push(Vertex {
            pos: *t,
            uv: WHITE_UV,
            color,
        });
        mesh.vertices.push(Vertex {
            pos: *b,
            uv: WHITE_UV,
            color,
        });
    }
    for i in 0..top.len().saturating_sub(1) as u32 {
        let k = 2 * i;
        mesh.add_triangle(k, k + 1, k + 2);
        mesh.add_triangle(k + 1, k + 3, k + 2);
    }
    Shape::mesh(mesh)
}

fn paint_data(
    painter: &Painter,
    plot: &Plot,
    spec: &GraphSpec,
    kind: DataKind,
    data: &[f32],
    track: Color32,
    _values: &[f64],
) {
    if data.len() < 2 {
        return;
    }
    let n = data.len() - 1;
    let x_at = |i: usize| plot.xs.0 + (plot.xs.1 - plot.xs.0) * i as f32 / n as f32;
    match kind {
        DataKind::Spectrum => {
            let top: Vec<Pos2> = data
                .iter()
                .enumerate()
                .map(|(i, v)| {
                    pos2(
                        x_at(i),
                        plot.rect.bottom() - v.clamp(0.0, 1.0) * plot.rect.height(),
                    )
                })
                .collect();
            let bottom: Vec<Pos2> = (0..data.len())
                .map(|i| pos2(x_at(i), plot.rect.bottom()))
                .collect();
            painter.add(strip(&top, &bottom, color32(color::SURFACE_3)));
        }
        DataKind::Sample => {
            let mid = plot.y(&spec.y, 0.0);
            let unit = (plot.y(&spec.y, 1.0) - mid).abs();
            let top: Vec<Pos2> = data
                .iter()
                .enumerate()
                .map(|(i, v)| pos2(x_at(i), mid - v.clamp(0.0, 1.0) * unit))
                .collect();
            let bottom: Vec<Pos2> = data
                .iter()
                .enumerate()
                .map(|(i, v)| pos2(x_at(i), mid + v.clamp(0.0, 1.0) * unit))
                .collect();
            painter.add(strip(&top, &bottom, track));
        }
    }
}

/// The history line of a `Trace` layer: `trace` holds y values spread evenly over the x axis.
fn paint_trace(
    painter: &Painter,
    plot: &Plot,
    spec: &GraphSpec,
    baseline: f64,
    trace: &[f32],
    col: Color32,
) {
    if trace.len() < 2 {
        return;
    }
    let n = trace.len() - 1;
    let line: Vec<Pos2> = trace
        .iter()
        .enumerate()
        .map(|(i, v)| {
            let y = if v.is_finite() {
                f64::from(*v)
            } else {
                spec.y.min
            };
            pos2(
                plot.xs.0 + (plot.xs.1 - plot.xs.0) * i as f32 / n as f32,
                plot.y(&spec.y, y),
            )
        })
        .collect();
    let base = plot.y(&spec.y, baseline);
    let flat: Vec<Pos2> = line.iter().map(|p| pos2(p.x, base)).collect();
    painter.add(strip(
        &line,
        &flat,
        with_opacity(col, widget::graph::curve::FILL_OPACITY),
    ));
    painter.add(Shape::line(
        line,
        Stroke::new(widget::graph::curve::STROKE, col),
    ));
}

fn paint_region(
    painter: &Painter,
    plot: &Plot,
    spec: &GraphSpec,
    region: Region,
    values: &[f64],
    track: Color32,
    ppp: f32,
) {
    let shade = with_opacity(color32(color::SURFACE_1), m::REGION_OPACITY);
    let (start, end, scale) = match region {
        Region::Outside { start, end, scale } => (start, end, scale),
        Region::Inside { bounds, scales } => {
            let [left, right] =
                [0, 1].map(|i| plot.x(&spec.x, spec.x.clamp(values[bounds[i]] * scales[i])));
            if right > left {
                let rect = Rect::from_min_max(
                    pos2(left, plot.rect.top()),
                    pos2(right, plot.rect.bottom()),
                );
                painter.rect_filled(
                    px::snap_rect(rect, ppp),
                    0.0,
                    with_opacity(track, widget::graph::curve::FILL_OPACITY),
                );
            }
            return;
        }
        Region::Fades {
            bounds,
            scales,
            durations,
        } => {
            let [start, end] = [0, 1].map(|i| values[bounds[i]] * scales[i]);
            let length = (end - start).max(0.0);
            let [left_fade, right_fade] = durations.map(|slot| values[slot].clamp(0.0, length));
            let left_marker = start + left_fade;
            let right_marker = end - right_fade;
            let r = plot.rect;
            let high = r.top() + r.height() * 0.25;
            let low = r.bottom() - r.height() * 0.25;
            let painter = painter.with_clip_rect(r.intersect(painter.clip_rect()));
            // A sample with overlapping fades is darkened once across the union.
            let ranges = if left_marker >= right_marker {
                [(start, end), (end, end)]
            } else {
                [(start, left_marker), (right_marker, end)]
            };
            for (a, b) in ranges {
                if b > a {
                    let part = Rect::from_min_max(
                        pos2(plot.x(&spec.x, a), r.top()),
                        pos2(plot.x(&spec.x, b), r.bottom()),
                    );
                    painter.rect_filled(px::snap_rect(part, ppp), 0.0, shade);
                }
            }
            let color = color32(color::TEXT_2);
            for ((a, ay), (b, by), marker) in [
                ((start, low), (left_marker, high), left_marker),
                ((right_marker, high), (end, low), right_marker),
            ] {
                if b > a {
                    painter.line_segment(
                        [pos2(plot.x(&spec.x, a), ay), pos2(plot.x(&spec.x, b), by)],
                        Stroke::new(px::line_width(ppp), color),
                    );
                    if (spec.x.min..=spec.x.max).contains(&marker) {
                        px::vline(&painter, plot.x(&spec.x, marker), r.y_range(), color);
                    }
                }
            }
            return;
        }
        Region::CutoffMod { cutoff, matrix } => {
            paint_cutoff_mod(painter, plot, spec, values, (cutoff, matrix), track, ppp);
            return;
        }
    };
    let sx = plot.x(&spec.x, values[start] * scale);
    let ex = plot.x(&spec.x, values[end] * scale);
    let r = plot.rect;
    let left = Rect::from_min_max(r.min, pos2(sx.max(r.left()), r.bottom()));
    let right = Rect::from_min_max(pos2(ex.min(r.right()), r.top()), r.max);
    for part in [left, right] {
        if part.width() > 0.0 {
            painter.rect_filled(px::snap_rect(part, ppp), 0.0, shade);
        }
    }
}

/// The bar of [`Region::CutoffMod`].
fn paint_cutoff_mod(
    painter: &Painter,
    plot: &Plot,
    spec: &GraphSpec,
    values: &[f64],
    (cutoff, matrix): (usize, usize),
    track: Color32,
    ppp: f32,
) {
    let Some(block) = values.get(matrix..) else {
        return;
    };
    let (lo, hi) = va_curve::cutoff_mod_octaves(block);
    if hi - lo < 1e-3 {
        return;
    }
    let hz = values[cutoff];
    let edge = |octaves: f64| plot.x(&spec.x, (hz * octaves.exp2()).clamp(spec.x.min, spec.x.max));
    let r = plot.rect;
    let bar = m::MOD_BAR;
    let (left, right) = (edge(lo), edge(hi));
    let bottom = r.bottom() - bar.above_bottom;
    let rect = Rect::from_min_max(
        pos2(left, bottom - bar.height),
        pos2(right.max(left + 2.0), bottom),
    );
    painter.rect_filled(
        px::snap_rect(rect, ppp),
        bar.radius,
        with_opacity(track, bar.opacity),
    );
}

fn paint_curve(
    painter: &Painter,
    plot: &Plot,
    spec: &GraphSpec,
    curve: &Curve,
    values: &[f64],
    col: Color32,
) {
    let width = (plot.xs.1 - plot.xs.0).abs().max(1.0);
    let n = width.ceil() as usize;
    let mut line: Vec<Pos2> = Vec::with_capacity(n + 1);
    for i in 0..=n {
        let x = spec.x.value(i as f64 / n as f64);
        let y = curve.f.at(x, values);
        let y = if y.is_finite() { y } else { spec.y.min };
        line.push(pos2(
            plot.xs.0 + (plot.xs.1 - plot.xs.0) * i as f32 / n as f32,
            plot.y(&spec.y, y),
        ));
    }
    if curve.fill {
        let base = curve.baseline.map_or(plot.ys.0, |b| plot.y(&spec.y, b));
        let bottom: Vec<Pos2> = line.iter().map(|p| pos2(p.x, base)).collect();
        painter.add(strip(
            &line,
            &bottom,
            with_opacity(col, widget::graph::curve::FILL_OPACITY),
        ));
    }
    painter.add(Shape::line(
        line,
        Stroke::new(widget::graph::curve::STROKE, col),
    ));
}

/// A [`Layer::Reference`] curve: 1 px `text.4`, sampled per pixel, no fill.
fn paint_reference(painter: &Painter, plot: &Plot, spec: &GraphSpec, f: &CurveFn, values: &[f64]) {
    let width = (plot.xs.1 - plot.xs.0).abs().max(1.0);
    let n = width.ceil() as usize;
    let line: Vec<Pos2> = (0..=n)
        .map(|i| {
            let x = spec.x.value(i as f64 / n as f64);
            let y = f.at(x, values);
            let y = if y.is_finite() { y } else { spec.y.min };
            pos2(
                plot.xs.0 + (plot.xs.1 - plot.xs.0) * i as f32 / n as f32,
                plot.y(&spec.y, y),
            )
        })
        .collect();
    painter.add(Shape::line(
        line,
        Stroke::new(m::quantize::REFERENCE_STROKE, color32(color::TEXT_4)),
    ));
}

/// A [`Stack`]: the frames from the back to the front, each filled with the background below its
/// cycle so it hides the ones behind; the frame at the position, in the track colour, between the
/// frames behind and in front of it; then the position axis with the modulated range on top.
fn paint_stack(
    painter: &Painter,
    plot: &Plot,
    spec: &GraphSpec,
    stack: &Stack,
    values: &[f64],
    col: Color32,
) {
    let pos = values
        .get(stack.position)
        .copied()
        .unwrap_or(0.0)
        .clamp(0.0, 1.0);
    let (lo, hi) = stack.range.at(values);
    let (lo, hi) = ((pos + lo).clamp(0.0, 1.0), (pos + hi).clamp(0.0, 1.0));
    let width = (plot.xs.1 - plot.xs.0).abs() * stack.cycle_w as f32;
    let n = (width.ceil() as usize).max(8);
    let cycle = |q: f64| -> (Vec<Pos2>, Vec<Pos2>) {
        let (x0, base) = stack.origin(q);
        let mut line = Vec::with_capacity(n + 1);
        let mut floor = Vec::with_capacity(n + 1);
        for i in 0..=n {
            let phase = i as f64 / n as f64;
            let x = x0 + stack.cycle_w * phase;
            let y = stack.f.at(q, phase, values).clamp(-1.0, 1.0);
            line.push(plot.at(spec, x, base + stack.amp * y));
            floor.push(plot.at(spec, x, base - stack.amp));
        }
        (line, floor)
    };
    let background = color32(color::WELL);
    let frame = |q: f64| {
        let (line, floor) = cycle(q);
        painter.add(strip(&line, &floor, background));
        let inside = hi - lo > 1e-6 && q >= lo - 1e-9 && q <= hi + 1e-9;
        let depth = 1.0 - (1.0 - m::STACK.back_opacity) * q as f32;
        let stroke = if inside {
            with_opacity(col, m::STACK.range_opacity * depth)
        } else {
            with_opacity(color32(color::LINE_2), depth)
        };
        painter.add(Shape::line(
            line,
            Stroke::new(m::STACK.frame_stroke, stroke),
        ));
    };
    let highlight = || {
        let (line, floor) = cycle(pos);
        let base: Vec<Pos2> = {
            let (_, b) = stack.origin(pos);
            line.iter().map(|p| pos2(p.x, plot.y(&spec.y, b))).collect()
        };
        painter.add(strip(&line, &floor, background));
        painter.add(strip(
            &line,
            &base,
            with_opacity(col, widget::graph::curve::FILL_OPACITY),
        ));
        painter.add(Shape::line(
            line,
            Stroke::new(widget::graph::curve::STROKE, col),
        ));
    };
    // Back to front, the frame at the position in its place in depth: its background hides the
    // frames behind it, the frames in front of it hide it.
    let frames = stack.frames.max(2);
    let mut highlighted = false;
    for k in (0..frames).rev() {
        let q = k as f64 / (frames - 1) as f64;
        if q < pos && !highlighted {
            highlight();
            highlighted = true;
        }
        frame(q);
    }
    if !highlighted {
        highlight();
    }
    // The position axis on top, so the range stays visible over the frames in front.
    let axis = |q: f64| {
        let (x, y) = stack.handle_at(q);
        plot.at(spec, x, y)
    };
    painter.line_segment(
        [axis(0.0), axis(1.0)],
        Stroke::new(m::STACK.axis_w, color32(color::LINE_2)),
    );
    if hi - lo > 1e-6 {
        painter.line_segment(
            [axis(lo), axis(hi)],
            Stroke::new(m::STACK.axis_w + 1.0, with_opacity(col, m::MOD_BAR.opacity)),
        );
    }
}

fn dashed(painter: &Painter, a: Pos2, b: Pos2, dash: [f32; 2], color: Color32, ppp: f32) {
    let w = px::line_width(ppp);
    painter.extend(Shape::dashed_line(
        &[a, b],
        Stroke::new(w, color),
        dash[0],
        dash[1],
    ));
}

fn paint_guide(
    painter: &Painter,
    plot: &Plot,
    spec: &GraphSpec,
    guide: Guide,
    values: &[f64],
    track: Color32,
    ppp: f32,
) {
    let r = plot.rect;
    match guide {
        Guide::Diagonal => {
            let a = plot.at(spec, spec.x.min, spec.y.min);
            let b = plot.at(spec, spec.x.max, spec.y.max);
            dashed(painter, a, b, m::DIAGONAL_DASH, color32(color::LINE_2), ppp);
        }
        Guide::VLine { slot } => {
            let x = px::snap(plot.x(&spec.x, values[slot]), ppp);
            dashed(
                painter,
                pos2(x + 0.5 / ppp, r.top()),
                pos2(x + 0.5 / ppp, r.bottom()),
                m::THRESHOLD_DASH,
                color32(color::TEXT_2),
                ppp,
            );
        }
        Guide::Crosshair { x, y } => {
            let p = plot.at(spec, values[x], values[y]);
            let col = with_opacity(track, m::CROSSHAIR_OPACITY);
            px::vline(painter, p.x, r.top()..=r.bottom(), col);
            px::hline(painter, r.left()..=r.right(), p.y, col);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_marker(
    painter: &Painter,
    plot: &Plot,
    spec: &GraphSpec,
    marker: Marker,
    values: &[f64],
    playhead: Option<f64>,
    level: Option<f64>,
    ppp: f32,
) {
    let r = plot.rect;
    match marker {
        Marker::Playhead => {
            if let Some(p) = playhead {
                let x = px::snap(plot.x(&spec.x, p), ppp) + 0.5 / ppp;
                dashed(
                    painter,
                    pos2(x, r.top() + m::PLAYHEAD_TOP),
                    pos2(x, r.bottom()),
                    m::PLAYHEAD_DASH,
                    color32(color::TEXT_1),
                    ppp,
                );
            }
        }
        Marker::FullHeightPlayhead => {
            if let Some(position) = playhead {
                let x = plot.x(&spec.x, position);
                px::vline(painter, x, r.y_range(), color32(color::TEXT_1));
            }
        }
        Marker::Level => {
            if let (Some(x), Some(curve)) = (level, spec.first_curve()) {
                let y = curve.f.at(x, values);
                painter.circle_filled(plot.at(spec, x, y), m::POINT_R, color32(color::TEXT_1));
            }
        }
        Marker::Levels => paint_levels(painter, plot, spec, values, level),
        // Drawn above the handles.
        Marker::Readout { .. } => {}
    }
}

/// IN, OUT and GR of the level point (`standard-1.svg`): name (`type.device-label`) over value
/// (`type.value-xs`), in the strip right of the plot; GR in `meter.loud`. Without a level the
/// values are dashes.
fn paint_levels(
    painter: &Painter,
    plot: &Plot,
    spec: &GraphSpec,
    values: &[f64],
    level: Option<f64>,
) {
    let level = level.map(|x| spec.x.clamp(x));
    let out = level
        .zip(spec.first_curve())
        .map(|(x, c)| c.f.at(x, values));
    let texts = [
        ("IN", level, color::TEXT_1),
        ("OUT", out, color::TEXT_1),
        ("GR", level.zip(out).map(|(i, o)| o - i), color::METER_LOUD),
    ];
    let [dx, dy] = m::LEVELS_INSET;
    let left = plot.xs.1 + dx;
    for (i, (name, value, col)) in texts.into_iter().enumerate() {
        let top = plot.rect.top() + dy + m::LEVELS_PITCH * i as f32;
        let label = text_galley(
            painter,
            name,
            &typography::DEVICE_LABEL,
            color32(color::TEXT_2),
        );
        let text = value.map_or_else(
            || "\u{2013}".to_owned(),
            |v| format!("{} dB", komponist_model::format::fmt_db(v as f32)),
        );
        let h = label.size().y;
        painter.galley(pos2(left, top), label, color32(color::TEXT_2));
        let g = text_galley(painter, &text, &typography::VALUE_XS, color32(col));
        painter.galley(pos2(left, top + h), g, color32(col));
    }
}

/// The note readout in the bottom right corner of the plot area (inside the axes), laid out like the XY readouts (name,
/// gap, value; `READOUT_INSET` from the corner), so the card's layout stays as it is.
fn paint_levels_note(painter: &Painter, plot: &Plot, name: &str, value: &str) {
    let name = text_galley(
        painter,
        name,
        &typography::DEVICE_LABEL,
        color32(color::TEXT_2),
    );
    let value = text_galley(
        painter,
        value,
        &typography::VALUE_XXS,
        color32(color::TEXT_1),
    );
    let [dx, dy] = m::READOUT_INSET;
    let w = name.size().x + m::READOUT_GAP + value.size().x;
    let h = name.size().y.max(value.size().y);
    let origin = pos2(plot.xs.1 - dx - w, plot.ys.0 - dy - h);
    let name_w = name.size().x;
    let (nh, vh) = (name.size().y, value.size().y);
    painter.galley(
        pos2(origin.x, origin.y + (h - nh) / 2.0),
        name,
        color32(color::TEXT_2),
    );
    painter.galley(
        pos2(
            origin.x + name_w + m::READOUT_GAP,
            origin.y + (h - vh) / 2.0,
        ),
        value,
        color32(color::TEXT_1),
    );
}

#[allow(clippy::too_many_arguments)]
fn paint_handle(
    painter: &Painter,
    plot: &Plot,
    h: &Handle,
    pos: Pos2,
    selected: bool,
    st: State,
    focus_ring: bool,
    look: Look,
    track: Color32,
) {
    let dim = look != Look::Normal;
    let line_col = if dim {
        color32(color::TEXT_4)
    } else {
        color32(color::TEXT_WHITE)
    };
    let accent = color32(color::ACCENT);
    let ppp = painter.pixels_per_point();
    match h.look {
        HandleLook::Dot => {
            let r = widget::graph::handle::R;
            let fill = state::surface_for(0, st);
            let stroke = if selected {
                Stroke::new(m::HANDLE_STROKE_SELECTED, accent)
            } else {
                Stroke::new(m::HANDLE_STROKE, line_col)
            };
            painter.circle(pos, r, fill, stroke);
            if let Some(n) = h.number {
                let g = text_galley(painter, &n.to_string(), &typography::VALUE_XS, line_col);
                let at = pos2(
                    pos.x - g.size().x / 2.0,
                    pos.y + m::NUMBER_BASELINE - g.size().y * 0.8,
                );
                painter.galley(at, g, line_col);
            }
            if focus_ring {
                focus::paint_ring(
                    painter,
                    Rect::from_center_size(pos, Vec2::splat(2.0 * r)),
                    r,
                );
            }
        }
        HandleLook::Puck => {
            let fill = if dim { color32(color::TEXT_4) } else { track };
            painter.circle_filled(pos, m::PUCK_R[0], fill);
            if selected {
                painter.circle_stroke(pos, m::PUCK_R[1], Stroke::new(px::line_width(ppp), accent));
            }
            if focus_ring {
                focus::paint_ring(
                    painter,
                    Rect::from_center_size(pos, Vec2::splat(2.0 * m::PUCK_R[1])),
                    m::PUCK_R[1],
                );
            }
        }
        HandleLook::Edge { flag_left } => {
            let col = if selected { accent } else { line_col };
            let r = plot.rect;
            let top = r.top() + m::EDGE_TOP;
            px::vline(painter, pos.x, top..=r.bottom(), col);
            let [fw, fh] = m::EDGE_FLAG;
            let x0 = if flag_left { pos.x - fw + 1.0 } else { pos.x };
            painter.rect_filled(
                px::snap_rect(Rect::from_min_size(pos2(x0, top), vec2(fw, fh)), ppp),
                0.0,
                col,
            );
            if focus_ring {
                focus::paint_ring(
                    painter,
                    Rect::from_min_max(pos2(pos.x - fw, top), pos2(pos.x + fw, r.bottom())),
                    0.0,
                );
            }
        }
        HandleLook::Marker(head) => {
            let col = if selected { accent } else { line_col };
            let rect = plot.rect;
            let top = rect.top();
            let bottom = top + m::EDGE_FLAG[1];
            let width = m::EDGE_FLAG[0];
            let mid = (top + bottom) * 0.5;
            let x = pos.x;
            let points = match head {
                MarkerHead::Right => [pos2(x, top), pos2(x + width, mid), pos2(x, bottom)],
                MarkerHead::Left => [pos2(x, top), pos2(x, bottom), pos2(x - width, mid)],
                MarkerHead::Down => [
                    pos2(x - width * 0.5, top),
                    pos2(x + width * 0.5, top),
                    pos2(x, bottom),
                ],
            };
            let line_top = if head == MarkerHead::Down {
                bottom
            } else {
                top
            };
            px::vline(painter, x, line_top..=rect.bottom(), col);
            painter.add(egui::Shape::convex_polygon(
                points.to_vec(),
                col,
                Stroke::NONE,
            ));
            if focus_ring {
                focus::paint_ring(
                    painter,
                    Rect::from_min_max(pos2(x - width, top), pos2(x + width, rect.bottom())),
                    0.0,
                );
            }
        }
    }
}

/// The corner readouts of the XY field.
fn paint_readout(
    ui: &Ui,
    painter: &Painter,
    plot: &Plot,
    spec: &GraphSpec,
    values: &[f64],
    infos: &[SlotInfo<'_>],
    rect: Rect,
) {
    let _ = (ui, plot);
    for layer in &spec.layers {
        let Layer::Marker(Marker::Readout { x, y }) = layer else {
            continue;
        };
        let name_of = |slot: usize| {
            spec.handles
                .iter()
                .flat_map(|h| h.binds())
                .find(|b| b.slot == slot)
                .map_or("", |b| b.label.as_str())
        };
        let [dx, dy] = m::READOUT_INSET;
        for (slot, right_bottom) in [(*y, false), (*x, true)] {
            let name = text_galley(
                painter,
                name_of(slot),
                &typography::DEVICE_LABEL,
                color32(color::TEXT_2),
            );
            let value = text_galley(
                painter,
                &(infos[slot].format)(values[slot]),
                &typography::VALUE_XXS,
                color32(color::TEXT_1),
            );
            let w = name.size().x + m::READOUT_GAP + value.size().x;
            let h = name.size().y.max(value.size().y);
            let origin = if right_bottom {
                pos2(rect.right() - dx - w, rect.bottom() - dy - h)
            } else {
                pos2(rect.left() + dx, rect.top() + dy)
            };
            let name_w = name.size().x;
            painter.galley(origin, name, color32(color::TEXT_2));
            painter.galley(
                pos2(origin.x + name_w + m::READOUT_GAP, origin.y),
                value,
                color32(color::TEXT_1),
            );
        }
    }
}

fn paint_title(ui: &Ui, painter: &Painter, spec: &GraphSpec, rect: Rect) {
    if spec.title.is_empty() {
        return;
    }
    let ppp = ui.pixels_per_point();
    let g = text_galley(
        painter,
        &spec.title,
        &typography::DEVICE_GRAPH_TITLE,
        color32(color::TEXT_3),
    );
    let [dx, dy] = m::TITLE_POS;
    let at = if spec.title_bottom_right {
        pos2(
            rect.right() - dx - g.size().x,
            rect.bottom() - dy - g.size().y,
        )
    } else {
        pos2(rect.left() + dx, rect.top() + dy)
    };
    painter.galley(
        pos2(px::snap(at.x, ppp), px::snap(at.y, ppp)),
        g,
        color32(color::TEXT_3),
    );
}

#[cfg(test)]
mod tests {
    use super::configs::{self, band, env};
    use super::*;
    use crate::Lang;

    fn infos(spec: &GraphSpec, ranges: &[(f64, f64, f64)]) -> Vec<SlotInfo<'static>> {
        assert_eq!(spec.slots.len(), ranges.len());
        ranges
            .iter()
            .map(|&(lo, hi, d)| SlotInfo::new(lo, hi, d))
            .collect()
    }

    fn plot(spec: &GraphSpec) -> Plot {
        Plot::new(spec, Rect::from_min_size(pos2(0.0, 0.0), vec2(236.0, 98.0)))
    }

    #[test]
    fn plot_maps_axes_with_padding() {
        let spec = configs::envelope(Lang::De);
        let p = plot(&spec);
        // x 8 … 228, y: 0 at 90, 1 at 18 (W_env: pad 8, top 18, bot h − 8).
        assert_eq!(p.x(&spec.x, 0.0), 8.0);
        assert_eq!(p.x(&spec.x, 1.0), 228.0);
        assert_eq!(p.y(&spec.y, 0.0), 90.0);
        assert_eq!(p.y(&spec.y, 1.0), 18.0);
        let (x, y) = p.value_at(&spec, pos2(118.0, 54.0));
        assert!((x - 0.5).abs() < 1e-6 && (y - 0.5).abs() < 1e-6);
    }

    #[test]
    fn eq_geometry_is_the_generators() {
        let spec = configs::eq(Lang::De, 5, 18.0);
        let p = plot(&spec);
        // W_eq: gy(g) = h/2 − g/rng · (h/2 − 10).
        let gy = |g: f64| 98.0 / 2.0 - g / 18.0 * (98.0 / 2.0 - 10.0);
        for g in [-12.0, 0.0, 6.0, 18.0] {
            assert!((f64::from(p.y(&spec.y, g)) - gy(g)).abs() < 1e-4, "{g}");
        }
        let fx = |f: f64| (f.log10() - 20f64.log10()) / (20000f64.log10() - 20f64.log10()) * 236.0;
        for f in [20.0, 100.0, 1000.0, 20000.0] {
            assert!((f64::from(p.x(&spec.x, f)) - fx(f)).abs() < 1e-3, "{f}");
        }
    }

    #[test]
    fn waveform_and_lfo_geometry_are_the_generators() {
        let w = configs::waveform(Lang::De, 1.0);
        let p = plot(&w);
        // W_wave: mid = h/2 + 4, amplitude h/2 − 12.
        assert_eq!(p.y(&w.y, 0.0), 98.0 / 2.0 + 4.0);
        assert_eq!(p.y(&w.y, 1.0), 98.0 / 2.0 + 4.0 - (98.0 / 2.0 - 12.0));
        let l = configs::lfo(Lang::De, 2);
        let p = plot(&l);
        // W_lfo: X = 8 + t(w − 16), Y = h/2 + 4 − v(h/2 − 16).
        assert_eq!(p.x(&l.x, 0.5), 8.0 + 0.5 * (236.0 - 16.0));
        assert_eq!(p.y(&l.y, 0.5), 98.0 / 2.0 + 4.0 - 0.5 * (98.0 / 2.0 - 16.0));
    }

    #[test]
    fn dragging_an_eq_handle_changes_frequency_and_gain() {
        let spec = configs::eq(Lang::De, 1, 18.0);
        let ranges = [
            (0.0, 1.0, 1.0),
            (20.0, 20000.0, 1000.0),
            (-18.0, 18.0, 0.0),
            (0.1, 18.0, 1.0),
            (0.0, 4.0, 2.0),
        ];
        let infos = infos(&spec, &ranges);
        let start = vec![1.0, 1000.0, 0.0, 1.0, band::BELL];
        let p = plot(&spec);
        // Move 20 px right and 10 px up.
        let d = Delta::drag(vec2(20.0, -10.0), p.span());
        let f = moved(&spec, &infos, &start, &start, 0, Which::X, d).unwrap();
        let g = moved(&spec, &infos, &start, &start, 0, Which::Y, d).unwrap();
        let x0 = p.x(&spec.x, 1000.0);
        assert!((p.x(&spec.x, f) - (x0 + 20.0)).abs() < 0.01, "{f}");
        let y0 = p.y(&spec.y, 0.0);
        assert!((p.y(&spec.y, g) - (y0 - 10.0)).abs() < 0.01, "{g}");
        // The wheel is a knob on Q (log).
        let q = moved(
            &spec,
            &infos,
            &start,
            &start,
            0,
            Which::Wheel,
            Delta::wheel(1.0),
        )
        .unwrap();
        assert!(q > 1.0 && q < 1.5, "{q}");
    }

    #[test]
    fn limits_hold_at_the_ends() {
        let spec = configs::eq(Lang::De, 1, 18.0);
        let ranges = [
            (0.0, 1.0, 1.0),
            (20.0, 20000.0, 1000.0),
            (-18.0, 18.0, 0.0),
            (0.1, 18.0, 1.0),
            (0.0, 4.0, 2.0),
        ];
        let infos = infos(&spec, &ranges);
        let start = vec![1.0, 1000.0, 0.0, 1.0, band::BELL];
        let d = Delta::drag(vec2(5000.0, -5000.0), plot(&spec).span());
        assert_eq!(
            moved(&spec, &infos, &start, &start, 0, Which::X, d),
            Some(20000.0)
        );
        assert_eq!(
            moved(&spec, &infos, &start, &start, 0, Which::Y, d),
            Some(18.0)
        );
        let d = Delta::drag(vec2(-5000.0, 5000.0), plot(&spec).span());
        assert_eq!(
            moved(&spec, &infos, &start, &start, 0, Which::X, d),
            Some(20.0)
        );
    }

    #[test]
    fn a_cut_band_has_no_gain_and_a_locked_slot_does_not_move() {
        let spec = configs::eq(Lang::De, 1, 18.0);
        let ranges = [
            (0.0, 1.0, 1.0),
            (20.0, 20000.0, 1000.0),
            (-18.0, 18.0, 0.0),
            (0.1, 18.0, 1.0),
            (0.0, 4.0, 2.0),
        ];
        let mut infos = infos(&spec, &ranges);
        let cut = vec![1.0, 100.0, 0.0, 1.0, band::LOW_CUT];
        let d = Delta::key(1.0, 1.0, 1.0);
        assert_eq!(moved(&spec, &infos, &cut, &cut, 0, Which::Y, d), None);
        assert!(moved(&spec, &infos, &cut, &cut, 0, Which::X, d).is_some());
        infos[1].editable = false;
        assert_eq!(moved(&spec, &infos, &cut, &cut, 0, Which::X, d), None);
    }

    #[test]
    fn envelope_points_do_not_overtake() {
        let spec = configs::envelope(Lang::De);
        let ranges = [(0.0, 1.0, 0.2); 5];
        let infos = infos(&spec, &ranges);
        let start = vec![0.3, 0.2, 0.5, 0.3, 0.5];
        let span = plot(&spec).span();
        // Dragging the decay point far left stops at the attack point (decay = 0).
        let d = Delta::drag(vec2(-5000.0, 0.0), span);
        assert_eq!(
            moved(&spec, &infos, &start, &start, 1, Which::X, d),
            Some(0.0)
        );
        // Dragging the attack point far right stops at the right end of the plot or of its segment.
        let d = Delta::drag(vec2(5000.0, 0.0), span);
        let a = moved(&spec, &infos, &start, &start, 0, Which::X, d).unwrap();
        assert!(a <= 1.0 && a > 0.3);
        // The decay point also sets the sustain level; the sustain point only that.
        let up = Delta::drag(vec2(0.0, -10.0), span);
        let s = moved(&spec, &infos, &start, &start, 1, Which::Y, up).unwrap();
        assert!(s > 0.5);
        assert!(moved(&spec, &infos, &start, &start, 2, Which::X, up).is_none());
        assert!(moved(&spec, &infos, &start, &start, 2, Which::Y, up).is_some());
    }

    #[test]
    fn lfo_points_stay_between_their_neighbours() {
        let spec = configs::lfo(Lang::De, 3);
        let ranges = [
            (0.0, 1.0, 0.0),
            (-1.0, 1.0, 0.0),
            (0.0, 1.0, 0.0),
            (-1.0, 1.0, 0.0),
            (0.0, 1.0, 0.0),
            (-1.0, 1.0, 0.0),
        ];
        let infos = infos(&spec, &ranges);
        let start = vec![0.2, 0.5, 0.5, -0.5, 0.8, 0.0];
        let span = plot(&spec).span();
        let right = Delta::drag(vec2(5000.0, 0.0), span);
        assert_eq!(
            moved(&spec, &infos, &start, &start, 1, Which::X, right),
            Some(0.8)
        );
        let left = Delta::drag(vec2(-5000.0, 0.0), span);
        assert_eq!(
            moved(&spec, &infos, &start, &start, 1, Which::X, left),
            Some(0.2)
        );
        assert_eq!(
            moved(&spec, &infos, &start, &start, 0, Which::X, left),
            Some(0.0)
        );
    }

    #[test]
    fn waveform_start_and_end_keep_their_order() {
        let spec = configs::waveform(Lang::De, 1.0);
        let ranges = [(0.0, 1000.0, 0.0), (0.0, 1000.0, 900.0)];
        let infos = infos(&spec, &ranges);
        let start = vec![100.0, 900.0];
        let span = plot(&spec).span();
        let right = Delta::drag(vec2(5000.0, 0.0), span);
        assert_eq!(
            moved(&spec, &infos, &start, &start, 0, Which::X, right),
            Some(900.0)
        );
        let left = Delta::drag(vec2(-5000.0, 0.0), span);
        assert_eq!(
            moved(&spec, &infos, &start, &start, 1, Which::X, left),
            Some(100.0)
        );
    }

    #[test]
    fn transfer_handle_edits_threshold_and_ratio() {
        let spec = configs::transfer(Lang::De);
        let ranges = [(-60.0, 0.0, -18.0), (1.0, 20.0, 4.0), (0.0, 1.0, 1.0)];
        let infos = infos(&spec, &ranges);
        let start = vec![-18.0, 4.0, 1.0];
        let span = plot(&spec).span();
        let d = Delta::drag(vec2(23.6, -20.0), span);
        let thr = moved(&spec, &infos, &start, &start, 0, Which::X, d).unwrap();
        assert!((thr - (-18.0 + 6.0)).abs() < 1e-6, "{thr}");
        let ratio = moved(&spec, &infos, &start, &start, 0, Which::Y, d).unwrap();
        assert!(ratio > 4.0 && ratio < 20.0, "{ratio}");
    }

    #[test]
    fn accessible_names_are_german_and_name_the_parameter() {
        let spec = configs::eq(Lang::De, 2, 18.0);
        assert_eq!(
            accessible_name(&spec.handles[1], Which::X),
            "Band 2 Frequenz"
        );
        assert_eq!(accessible_name(&spec.handles[1], Which::Y), "Band 2 Gain");
        assert_eq!(accessible_name(&spec.handles[1], Which::Wheel), "Band 2 Q");
        let _ = env::ATTACK;
    }
}
