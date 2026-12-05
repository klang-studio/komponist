//! The declarative device layout and the auto-layout of foreign plugins (device handoff §3 and §7): pages of a grid of 3 rows and `cols`
//! columns, cells with a position, a span, an optional half-row slot, a widget kind and the
//! parameter it edits. Pure data and arithmetic: the app's device frame draws it, the
//! validator checks it in debug builds ([`validate`]). Plugins define
//! theirs here too.

use std::collections::BTreeSet;
use std::fmt;

use crate::params::{ParamContext, ParamId, ResolveError, resolve};

mod auto;
pub use auto::{AUTO_COLUMNS, AUTO_MAX, auto_layout};

/// Rows of the grid.
pub const ROWS: u8 = 3;
/// Maximum pages in a device layout without a pad bank.
pub const MAX_PAGES: usize = 5;

/// The widget a cell shows (WP-83 and WP-84 build them in `komponist_ui::widgets::device`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WidgetKind {
    /// `knob`, 1 × 1.
    Knob,
    /// `knob_large`, 2 × 1.
    KnobLarge,
    /// `number`, 1 × ½.
    Number,
    /// `segment`, n × ½.
    Segment,
    /// `toggle_button`, n × ½.
    ToggleButton,
    /// `dropdown`, 2 × ½.
    Dropdown,
    /// `mini_fader`, 1 × 2 or 3.
    MiniFader,
    /// `meter_gr`, 1 × 3.
    MeterGr,
    /// `pad_grid`.
    PadGrid,
    /// `fm_algorithm`.
    FmAlgorithm,
    /// `graph` (WP-84), bound by [`CellParam::Graph`].
    Graph,
    /// The host draws a plugin's display list here.
    Canvas,
    /// An overlay over whole columns (WP-86: hexa's operator columns): a click on a column
    /// selects it (context placeholder of [`CellParam::Select`]) and the selected column gets an
    /// accent outline. It draws and takes clicks *below* the cells above it, so
    /// [`validate`] lets it share their grid slots.
    ColumnSelect,
    /// `action_menu`, 2 × ½ (#424): a dropdown that runs a device action (loads a template)
    /// instead of setting a parameter, bound by [`CellParam::Actions`].
    ActionMenu,
}

/// Which half of a row a half cell takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Half {
    /// Upper half.
    Top,
    /// Lower half.
    Bottom,
}

/// The parameter a cell edits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CellParam {
    /// A fixed parameter.
    Id(ParamId),
    /// An id with context placeholders (`op{env_op}_attack`), resolved with the view's
    /// [`ParamContext`] ([`context::resolve`]).
    Template(String),
    /// A graph: a configuration and the parameters its slots edit.
    Graph(GraphBinding),
    /// A widget that edits no parameter but a context placeholder (WP-86): the selection `key`
    /// (`env_op`) among `count` entries, 1-based. A segment shows it as a switch, a
    /// [`WidgetKind::ColumnSelect`] as the selected column.
    Select {
        /// The placeholder (`ENV_OP`).
        key: &'static str,
        /// How many entries there are (operators).
        count: u8,
    },
    /// Like [`CellParam::Select`] with named entries (WP-95): a segment switch or a dropdown
    /// (#461) whose entries are `(value, label)` pairs. The selected `value` is the context
    /// placeholder `key`, and its `label` is placeholder `{key}_label` (so a graph title can say
    /// "Filter-Hk.").
    Choice {
        /// The placeholder (`ENV_VIEW`).
        key: &'static str,
        /// The name above the switch and of its accessible group („Hüllkurve“).
        label: &'static str,
        /// `(context value, label)` per entry; the first is the default. The value is a language-free
        /// id, the label a text of the device's language.
        options: Vec<(&'static str, &'static str)>,
        /// Headings of a dropdown's list (#461): `(index of the first option below it, heading)`,
        /// ascending („Operatoren“ above option 0, „Modulation“ above option 6). Empty for a
        /// segment.
        headings: Vec<(u8, &'static str)>,
        /// The placeholder of a [`CellParam::Select`] or [`CellParam::Choice`] whose entries are
        /// this choice's first options, in order (#461: the operator columns are "Op 1" … "Op 6"
        /// of hexa's envelope dropdown). Picking entry `i` there picks option `i` here, and picking
        /// one of those options here picks the entry there.
        mirrors: Option<&'static str>,
    },
    /// The actions of a [`WidgetKind::ActionMenu`] (#424): choosing an entry asks the device to
    /// run the action through the device-data extension. The ids are opaque to the host and
    /// unique per device.
    Actions {
        /// The menu's key, unique per page; a graph names it in [`GraphBinding::actions`] to
        /// offer the same list in its context menu („Vorlage ▸“).
        key: &'static str,
        /// The menu's name and accessible name („Vorlage“), a text of the device's language.
        label: &'static str,
        /// The placeholder of the [`CellParam::Choice`] or [`CellParam::Select`] whose
        /// selection picks the list; `None` for a menu with one list.
        follows: Option<&'static str>,
        /// One list per option of `follows` (exactly one without it), each `(action id,
        /// label)` in menu order.
        lists: Vec<Vec<(u32, &'static str)>>,
    },
    /// One parameter per option of the [`CellParam::Choice`] selection `follows` (#421): the
    /// control edits the parameter of the selected option, and an option without one shows the
    /// control dimmed and empty (Pixel's amount, which the arpeggio sequence does not have).
    PerOption {
        /// The placeholder of the selection.
        follows: &'static str,
        /// `(option value, parameter)` for every option of the selection, in its order.
        ids: Vec<(&'static str, Option<ParamId>)>,
    },
    /// One parameter per value of another parameter `follows` (#459): the control edits the
    /// parameter of the value `follows` has now (an operator's ratio, semitones or frequency by
    /// its pitch mode), and a value without one shows the control dimmed and empty (an operator's
    /// resonance while it is no filter). Both are templates resolved with the view's context, so
    /// the followed parameter may itself follow a selection (`op{env_op}_pitch_mode`).
    PerValue {
        /// The followed parameter (template), a stepped one: an enum, a Boolean or an integer.
        follows: String,
        /// One parameter (template) per CLAP plain value of `follows`, from its lowest (an
        /// enum's index, a Boolean's 0 and 1, an integer's steps from its minimum); `None` where
        /// the control is unused.
        ids: Vec<Option<String>>,
    },
    /// A widget that edits no single parameter (a label, a meter).
    None,
}

impl CellParam {
    /// A [`CellParam::Choice`] without headings that mirrors no other selection.
    pub fn choice(
        key: &'static str,
        label: &'static str,
        options: Vec<(&'static str, &'static str)>,
    ) -> CellParam {
        CellParam::Choice {
            key,
            label,
            options,
            headings: Vec::new(),
            mirrors: None,
        }
    }

    /// The placeholder and the number of entries of a [`CellParam::Select`] or
    /// [`CellParam::Choice`].
    fn selection(&self) -> Option<(&'static str, usize)> {
        match self {
            CellParam::Select { key, count } => Some((key, usize::from(*count))),
            CellParam::Choice { key, options, .. } => Some((key, options.len())),
            _ => None,
        }
    }
}

/// The configurations of the graph (`komponist_ui::widgets::device::graph::configs`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GraphConfig {
    /// `graph::envelope`.
    Envelope,
    /// `graph::eq` with this many bands.
    Eq {
        /// Bands.
        bands: u8,
    },
    /// `graph::filter`.
    Filter,
    /// `graph::transfer`.
    Transfer,
    /// `graph::waveform`.
    Waveform,
    /// `graph::xy`.
    Xy,
    /// `graph::lfo` with this many points.
    Lfo {
        /// Points.
        points: u8,
    },
    /// The response of volt's filter (WP-95): slots `cutoff`, `resonance`, `type`, `mod1_src` …
    /// `mod4_amt`, `at_cut`, `lfo1_uni`, `lfo2_uni`; the bar under the curve is the range the
    /// matrix moves the cutoff over.
    FilterVa,
    /// The mix of volt's oscillators over two periods (WP-95), display only.
    Signal,
    /// One cycle of an LFO shape (WP-95), display only; slot `shape`.
    LfoShape,
    /// surf's wavetable as a stack of frames (#107), the one at the position highlighted, with a
    /// handle on the position (↔) and the range the matrix moves it over. Slots `table`,
    /// `position`, `mod1_src` … `mod4_amt`, `lfo1_uni`, `lfo2_uni`; which oscillator's
    /// destination the range follows comes from the view's `osc_view` placeholder.
    Wavetable,
    /// `graph::compressor` (WP-93): `graph::transfer` with a knee width in dB and the IN, OUT and
    /// GR readouts of the live level beside the plot. Slots `threshold`, `ratio`, `knee`.
    Compressor,
    /// `graph::gr_history` (WP-93): the input level and the gain reduction of the last four
    /// seconds, display only (no slots, no handles).
    GrHistory,
    /// `graph::steps` (#425): a step sequence of a device-data array (data role `values`) as
    /// pixel blocks, with the loop and release handles. Slots `on`, `len`, `loop_start`,
    /// `loop_end`, `release`, `mode`; signal tap role `playheads`.
    Steps,
    /// `graph::sample_grid` (#425): one period of a device-data array (data role `values`) as an
    /// n × m grid, drawable while the device marks the array editable. No slots.
    SampleGrid,
    /// `graph::quantize` (#425): a sine through the bit depth and the sample rate, with a 2-D
    /// handle. Slots `bits`, `rate`.
    Quantize,
}

/// What a graph cell shows and edits: the configuration, its title, and for every slot of the
/// configuration (by name: `attack`, `b1_freq`, …) the parameter id or template behind it. A slot
/// without a parameter keeps a fixed value and cannot be edited.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GraphBinding {
    /// The configuration.
    pub config: GraphConfig,
    /// The title (a template: `Op {env_op} · Amplitude`); empty keeps the configuration's own.
    pub title: String,
    /// Slot name → parameter id template.
    pub bind: Vec<(String, String)>,
    /// A context placeholder the selected handle sets: `band` for the EQ (handle `n` is band `n + 1`).
    pub select: Option<&'static str>,
    /// Data role → device-data array key template (#424): `values` → `seq.{seq_view}`. The
    /// values come from the device state, not from parameters.
    pub data: Vec<(String, String)>,
    /// The key of the [`CellParam::Actions`] menu on the same page whose current list the graph
    /// also offers in its context menu.
    pub actions: Option<String>,
}

impl GraphBinding {
    /// A binding of `config` without title, parameters or selection.
    pub fn new(config: GraphConfig) -> Self {
        Self {
            config,
            title: String::new(),
            bind: Vec::new(),
            select: None,
            data: Vec::new(),
            actions: None,
        }
    }

    /// With the title template `title`.
    #[must_use]
    pub fn titled(mut self, title: impl Into<String>) -> Self {
        self.title = title.into();
        self
    }

    /// Binds slot `slot` to the parameter (template) `param`.
    #[must_use]
    pub fn bind(mut self, slot: impl Into<String>, param: impl Into<String>) -> Self {
        self.bind.push((slot.into(), param.into()));
        self
    }

    /// The selected handle sets context placeholder `key`.
    #[must_use]
    pub fn selecting(mut self, key: &'static str) -> Self {
        self.select = Some(key);
        self
    }

    /// Binds data role `role` to the device-data array (key template) `key`.
    #[must_use]
    pub fn data(mut self, role: impl Into<String>, key: impl Into<String>) -> Self {
        self.data.push((role.into(), key.into()));
        self
    }

    /// Offers the current list of the action menu `key` in the graph's context menu.
    #[must_use]
    pub fn actions(mut self, key: impl Into<String>) -> Self {
        self.actions = Some(key.into());
        self
    }

    /// The device-data array key behind data role `role` under `context`: `None` for an unbound
    /// role.
    pub fn resolved_data(
        &self,
        role: &str,
        context: &ParamContext,
    ) -> Result<Option<String>, ResolveError> {
        match self.data.iter().find(|(r, _)| r == role) {
            Some((_, template)) => resolve(template, context).map(|key| Some(key.as_str().into())),
            None => Ok(None),
        }
    }

    /// The parameter id behind slot `slot` under `context`: `None` for an unbound slot.
    pub fn resolved(
        &self,
        slot: &str,
        context: &ParamContext,
    ) -> Result<Option<ParamId>, ResolveError> {
        match self.bind.iter().find(|(s, _)| s == slot) {
            Some((_, template)) => resolve(template, context).map(Some),
            None => Ok(None),
        }
    }
}

/// One cell of a page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cell {
    /// Left column.
    pub col: u8,
    /// Top row.
    pub row: u8,
    /// Columns spanned.
    pub cols: u8,
    /// Rows spanned (1 for a half cell).
    pub rows: u8,
    /// `Some` for a half cell.
    pub half: Option<Half>,
    /// The widget.
    pub widget: WidgetKind,
    /// The parameter.
    pub param: CellParam,
    /// A mini fader only: the Bool parameter that says whether this fader's operator is a carrier
    /// (WP-86). A carrier fills in the track colour, a modulator in `text.2`; without it the
    /// fader is a carrier. See [`Cell::carrier`].
    pub carrier: Option<ParamId>,
    /// A knob only (WP-93): the Bool parameter that, while on, makes this knob inoperable and
    /// dimmed because the value is not used (makeup while auto-makeup is on). See
    /// [`Cell::disabled_by`].
    pub disabled_by: Option<ParamId>,
    /// The values of another parameter in which this control is used (#421: Pixel's pulse width
    /// only for the pulse shape); outside them it is dimmed and ignores input. See
    /// [`Cell::enabled_when`].
    pub enabled_when: Option<Condition>,
}

/// A range of a parameter's CLAP plain values (an enum's index, a Boolean's 0 or 1, an integer's
/// steps from its minimum, a continuous parameter's normalized value), inclusive.
#[derive(Debug, Clone, PartialEq)]
pub struct Condition {
    /// The parameter.
    pub param: ParamId,
    /// The lowest value of the range.
    pub min: f64,
    /// The highest value of the range.
    pub max: f64,
}

// Layouts use finite bounds only, so equality is reflexive.
impl Eq for Condition {}

impl Cell {
    /// A knob in one cell.
    pub fn knob(col: u8, row: u8, param: ParamId) -> Cell {
        Cell {
            col,
            row,
            cols: 1,
            rows: 1,
            half: None,
            widget: WidgetKind::Knob,
            param: CellParam::Id(param),
            carrier: None,
            disabled_by: None,
            enabled_when: None,
        }
    }

    /// A widget over `cols × rows` full cells.
    pub fn span(
        col: u8,
        row: u8,
        cols: u8,
        rows: u8,
        widget: WidgetKind,
        param: CellParam,
    ) -> Cell {
        Cell {
            col,
            row,
            cols,
            rows,
            half: None,
            widget,
            param,
            carrier: None,
            disabled_by: None,
            enabled_when: None,
        }
    }

    /// A graph over `cols × rows` full cells.
    pub fn graph(col: u8, row: u8, cols: u8, rows: u8, binding: GraphBinding) -> Cell {
        Cell::span(
            col,
            row,
            cols,
            rows,
            WidgetKind::Graph,
            CellParam::Graph(binding),
        )
    }

    /// A graph over `cols` columns and `rows` rows **and the top half of the row below** (the
    /// "4 × 1.5" of the device handoff: the half cells of that row stay free in the bottom
    /// half). `rows` counts the full rows; a graph of one full row and a half is `rows = 1`.
    pub fn graph_half(col: u8, row: u8, cols: u8, rows: u8, binding: GraphBinding) -> Cell {
        Cell {
            col,
            row,
            cols,
            rows: rows.saturating_add(1),
            half: Some(Half::Top),
            widget: WidgetKind::Graph,
            param: CellParam::Graph(binding),
            carrier: None,
            disabled_by: None,
            enabled_when: None,
        }
    }

    /// A widget in a half cell.
    pub fn half(
        col: u8,
        row: u8,
        cols: u8,
        half: Half,
        widget: WidgetKind,
        param: CellParam,
    ) -> Cell {
        Cell {
            col,
            row,
            cols,
            rows: 1,
            half: Some(half),
            widget,
            param,
            carrier: None,
            disabled_by: None,
            enabled_when: None,
        }
    }

    /// The mini fader of this cell fills as a carrier or a modulator as the Bool parameter
    /// `carrier` says (on = carrier).
    #[must_use]
    pub fn carrier(mut self, carrier: ParamId) -> Cell {
        self.carrier = Some(carrier);
        self
    }

    /// The knob of this cell is dimmed and does nothing while the Bool parameter `flag` is on.
    #[must_use]
    pub fn disabled_by(mut self, flag: ParamId) -> Cell {
        self.disabled_by = Some(flag);
        self
    }

    /// The control of this cell is used only while the CLAP plain value of `param` lies in
    /// `min ..= max`; outside it is dimmed and ignores input.
    #[must_use]
    pub fn enabled_when(mut self, param: ParamId, min: f64, max: f64) -> Cell {
        self.enabled_when = Some(Condition { param, min, max });
        self
    }

    /// The grid slots it occupies: (column, row, which part of the row).
    fn slots(&self) -> impl Iterator<Item = (u8, u8, Part)> + '_ {
        let part = match self.half {
            None => Part::Full,
            Some(Half::Top) => Part::Top,
            Some(Half::Bottom) => Part::Bottom,
        };
        // The rows above the last one of a half cell over several rows are taken whole.
        let last = self.row.saturating_add(self.rows).saturating_sub(1);
        (self.col..self.col.saturating_add(self.cols)).flat_map(move |c| {
            (self.row..self.row.saturating_add(self.rows))
                .map(move |r| (c, r, if r < last { Part::Full } else { part }))
        })
    }

    /// The parameter id the cell edits under `context`, `None` without one.
    pub fn resolved(&self, context: &ParamContext) -> Result<Option<ParamId>, ResolveError> {
        match &self.param {
            CellParam::Id(id) => Ok(Some(id.clone())),
            CellParam::Template(t) => resolve(t, context).map(Some),
            CellParam::PerOption { follows, ids } => Ok(context.get(follows).and_then(|value| {
                ids.iter()
                    .find(|(option, _)| *option == value)
                    .and_then(|(_, id)| id.clone())
            })),
            // Which one depends on a parameter's value, which the context does not hold.
            CellParam::PerValue { .. }
            | CellParam::Graph(_)
            | CellParam::Select { .. }
            | CellParam::Choice { .. }
            | CellParam::Actions { .. }
            | CellParam::None => Ok(None),
        }
    }
}

/// One page: a name for the page switch, its own column count, its cells.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Page {
    /// The name on the page switch.
    pub name: String,
    /// Columns (a device may have a different width per page).
    pub cols: u8,
    /// The cells.
    pub cells: Vec<Cell>,
    /// Columns after which a 1 px `line.1` divider runs in the gap (between function groups).
    pub dividers: Vec<u8>,
}

/// The layout of a device: 1 to [`MAX_PAGES`] pages.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DeviceLayout {
    /// The pages; the page switch shows with two or more.
    pub pages: Vec<Page>,
}

impl DeviceLayout {
    /// One page without a name.
    pub fn single(page: Page) -> DeviceLayout {
        DeviceLayout { pages: vec![page] }
    }

    /// The knobs of `params`, row by row in `cols` columns (the auto-layout of a foreign plugin).
    pub fn knob_grid(params: impl IntoIterator<Item = ParamId>, cols: u8) -> DeviceLayout {
        let cols = cols.max(1);
        let cells: Vec<Cell> = params
            .into_iter()
            .take(usize::from(cols) * usize::from(ROWS))
            .enumerate()
            .map(|(i, id)| {
                Cell::knob(
                    (i % usize::from(cols)) as u8,
                    (i / usize::from(cols)) as u8,
                    id,
                )
            })
            .collect();
        DeviceLayout::single(Page {
            name: String::new(),
            cols,
            cells,
            dividers: Vec::new(),
        })
    }

    /// The page `index`, the last one if out of range.
    pub fn page(&self, index: usize) -> Option<&Page> {
        self.pages.get(index).or_else(|| self.pages.last())
    }
}

/// What is wrong with a layout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LayoutError {
    /// No page at all.
    NoPages,
    /// More than [`MAX_PAGES`] pages.
    TooManyPages(usize),
    /// A page without columns.
    NoColumns {
        /// The page.
        page: usize,
    },
    /// A cell outside the grid or without size, or a half cell over several rows.
    BadCell {
        /// The page.
        page: usize,
        /// The cell.
        cell: usize,
    },
    /// Two cells share a grid slot (only two half cells of one cell may, top and bottom).
    Overlap {
        /// The page.
        page: usize,
        /// The earlier cell.
        a: usize,
        /// The later cell.
        b: usize,
    },
    /// A template that does not resolve.
    Unresolved {
        /// The page.
        page: usize,
        /// The cell.
        cell: usize,
        /// Why.
        error: ResolveError,
    },
    /// A parameter that the device does not have.
    UnknownParam {
        /// The page.
        page: usize,
        /// The cell.
        cell: usize,
        /// Its id.
        id: ParamId,
    },
    /// A divider outside the page.
    BadDivider {
        /// The page.
        page: usize,
    },
    /// A [`CellParam::Choice`] without options, on a widget other than a segment or a dropdown,
    /// with headings outside a dropdown or out of order, or mirroring a selection the layout
    /// lacks or that has more entries than it has options.
    BadChoice {
        /// The page.
        page: usize,
        /// The cell.
        cell: usize,
    },
}

impl fmt::Display for LayoutError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LayoutError::NoPages => f.write_str("a layout needs a page"),
            LayoutError::TooManyPages(n) => write!(f, "{n} pages (at most {MAX_PAGES})"),
            LayoutError::NoColumns { page } => write!(f, "page {page} has no columns"),
            LayoutError::BadCell { page, cell } => {
                write!(
                    f,
                    "page {page}, cell {cell}: outside the grid or without size"
                )
            }
            LayoutError::Overlap { page, a, b } => {
                write!(f, "page {page}: cells {a} and {b} overlap")
            }
            LayoutError::Unresolved { page, cell, error } => {
                write!(f, "page {page}, cell {cell}: {error}")
            }
            LayoutError::UnknownParam { page, cell, id } => {
                write!(
                    f,
                    "page {page}, cell {cell}: unknown parameter `{}`",
                    id.as_str()
                )
            }
            LayoutError::BadDivider { page } => write!(f, "page {page}: divider outside the page"),
            LayoutError::BadChoice { page, cell } => write!(
                f,
                "page {page}, cell {cell}: choice options, headings or mirrored selection"
            ),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Part {
    Full,
    Top,
    Bottom,
}

/// Checks `layout`: at most [`MAX_PAGES`] pages, every cell inside the grid, no overlaps except
/// a top and a bottom half cell in one cell, every template resolvable with `context` and every
/// parameter known (`exists`). Returns every problem found.
pub fn validate(
    layout: &DeviceLayout,
    context: &ParamContext,
    exists: &dyn Fn(&ParamId) -> bool,
) -> Vec<LayoutError> {
    let mut errors = Vec::new();
    if layout.pages.is_empty() {
        errors.push(LayoutError::NoPages);
    }
    if layout.pages.len() > MAX_PAGES {
        errors.push(LayoutError::TooManyPages(layout.pages.len()));
    }
    // Every selection of the layout (placeholder → entries) for the choices that mirror one.
    let selections: Vec<(&str, usize)> = layout
        .pages
        .iter()
        .flat_map(|page| &page.cells)
        .filter_map(|cell| cell.param.selection())
        .collect();
    for (p, page) in layout.pages.iter().enumerate() {
        if page.cols == 0 {
            errors.push(LayoutError::NoColumns { page: p });
        }
        if page
            .dividers
            .iter()
            .any(|&d| u16::from(d) + 1 >= u16::from(page.cols))
        {
            errors.push(LayoutError::BadDivider { page: p });
        }
        // Slot → the cell holding it (a Full slot blocks Top and Bottom too).
        let mut taken: Vec<((u8, u8, Part), usize)> = Vec::new();
        let mut seen_overlap = BTreeSet::new();
        for (c, cell) in page.cells.iter().enumerate() {
            let inside = cell.cols >= 1
                && cell.rows >= 1
                && cell.col.saturating_add(cell.cols) <= page.cols
                && cell.row.saturating_add(cell.rows) <= ROWS
                && (cell.half.is_none()
                    || cell.rows == 1
                    || (cell.half == Some(Half::Top) && cell.widget == WidgetKind::Graph));
            if !inside {
                errors.push(LayoutError::BadCell { page: p, cell: c });
                continue;
            }
            // An overlay lies below the other cells and shares their slots.
            let overlay = cell.widget == WidgetKind::ColumnSelect;
            for slot in cell.slots().filter(|_| !overlay) {
                let clash = taken.iter().find(|((col, row, part), _)| {
                    (*col, *row) == (slot.0, slot.1)
                        && (*part == slot.2 || *part == Part::Full || slot.2 == Part::Full)
                });
                if let Some((_, a)) = clash
                    && seen_overlap.insert((*a, c))
                {
                    errors.push(LayoutError::Overlap {
                        page: p,
                        a: *a,
                        b: c,
                    });
                }
                taken.push((slot, c));
            }
            match cell.resolved(context) {
                Ok(Some(id)) if !exists(&id) => errors.push(LayoutError::UnknownParam {
                    page: p,
                    cell: c,
                    id,
                }),
                Err(error) => errors.push(LayoutError::Unresolved {
                    page: p,
                    cell: c,
                    error,
                }),
                _ => {}
            }
            if let CellParam::Choice {
                key,
                options,
                headings,
                mirrors,
                ..
            } = &cell.param
            {
                let ascending = headings.windows(2).all(|pair| pair[0].0 < pair[1].0)
                    && headings
                        .last()
                        .is_none_or(|(first, _)| usize::from(*first) < options.len());
                let mirrored = mirrors.is_none_or(|other| {
                    other != *key
                        && selections
                            .iter()
                            .any(|(k, count)| *k == other && *count <= options.len())
                });
                let fits = match cell.widget {
                    WidgetKind::Segment => headings.is_empty(),
                    WidgetKind::Dropdown => true,
                    _ => false,
                };
                if options.is_empty() || !ascending || !mirrored || !fits {
                    errors.push(LayoutError::BadChoice { page: p, cell: c });
                }
            }
            let per_option = match &cell.param {
                CellParam::PerOption { ids, .. } => ids.as_slice(),
                _ => &[],
            }
            .iter()
            .filter_map(|(_, id)| id.as_ref());
            for id in [
                &cell.carrier,
                &cell.disabled_by,
                &cell.enabled_when.as_ref().map(|c| c.param.clone()),
            ]
            .into_iter()
            .flatten()
            .chain(per_option)
            {
                if !exists(id) {
                    errors.push(LayoutError::UnknownParam {
                        page: p,
                        cell: c,
                        id: id.clone(),
                    });
                }
            }
            if let CellParam::PerValue { follows, ids } = &cell.param {
                for template in std::iter::once(follows).chain(ids.iter().flatten()) {
                    match resolve(template, context) {
                        Ok(id) if !exists(&id) => errors.push(LayoutError::UnknownParam {
                            page: p,
                            cell: c,
                            id,
                        }),
                        Err(error) => errors.push(LayoutError::Unresolved {
                            page: p,
                            cell: c,
                            error,
                        }),
                        Ok(_) => {}
                    }
                }
            }
            if let CellParam::Graph(binding) = &cell.param {
                for (slot, _) in &binding.bind {
                    match binding.resolved(slot, context) {
                        Ok(Some(id)) if !exists(&id) => errors.push(LayoutError::UnknownParam {
                            page: p,
                            cell: c,
                            id,
                        }),
                        Err(error) => errors.push(LayoutError::Unresolved {
                            page: p,
                            cell: c,
                            error,
                        }),
                        _ => {}
                    }
                }
                for (role, _) in &binding.data {
                    if let Err(error) = binding.resolved_data(role, context) {
                        errors.push(LayoutError::Unresolved {
                            page: p,
                            cell: c,
                            error,
                        });
                    }
                }
            }
        }
    }
    errors
}

/// The placeholder names of the layouts the editors know (re-exported for layout authors).
pub use super::context::{BAND, ENV_OP, ENV_VIEW, LFO_VIEW, OSC_VIEW, SEL};

#[cfg(test)]
mod tests {
    use super::*;

    fn id(s: &str) -> ParamId {
        ParamId::new(s)
    }

    fn page(cols: u8, cells: Vec<Cell>) -> DeviceLayout {
        DeviceLayout::single(Page {
            name: "A".into(),
            cols,
            cells,
            dividers: vec![],
        })
    }

    fn all(_: &ParamId) -> bool {
        true
    }

    #[test]
    fn a_valid_layout_has_no_errors() {
        let l = page(
            4,
            vec![
                Cell::knob(0, 0, id("a")),
                Cell::knob(1, 0, id("b")),
                Cell::half(
                    2,
                    0,
                    1,
                    Half::Top,
                    WidgetKind::Number,
                    CellParam::Id(id("c")),
                ),
                Cell::half(
                    2,
                    0,
                    1,
                    Half::Bottom,
                    WidgetKind::ToggleButton,
                    CellParam::Id(id("d")),
                ),
                Cell::graph(
                    0,
                    1,
                    4,
                    2,
                    GraphBinding::new(GraphConfig::Transfer).bind("ratio", "a"),
                ),
            ],
        );
        assert_eq!(validate(&l, &ParamContext::new(), &all), vec![]);
    }

    #[test]
    fn dividers_must_leave_a_column_on_each_side() {
        let mut layout = page(4, vec![]);
        layout.pages[0].dividers = vec![0, 2];
        assert!(validate(&layout, &ParamContext::new(), &all).is_empty());
        for divider in [3, u8::MAX] {
            layout.pages[0].dividers = vec![divider];
            assert_eq!(
                validate(&layout, &ParamContext::new(), &all),
                vec![LayoutError::BadDivider { page: 0 }]
            );
        }
    }

    #[test]
    fn overlaps_are_found_but_two_half_cells_may_share() {
        let l = page(
            4,
            vec![
                Cell::knob(0, 0, id("a")),
                Cell::span(0, 0, 2, 1, WidgetKind::KnobLarge, CellParam::Id(id("b"))),
                Cell::half(3, 0, 1, Half::Top, WidgetKind::Number, CellParam::None),
                Cell::half(3, 0, 1, Half::Top, WidgetKind::Number, CellParam::None),
                Cell::half(2, 1, 1, Half::Top, WidgetKind::Number, CellParam::None),
                Cell::knob(2, 1, id("c")),
            ],
        );
        let errors = validate(&l, &ParamContext::new(), &all);
        assert_eq!(
            errors,
            vec![
                LayoutError::Overlap {
                    page: 0,
                    a: 0,
                    b: 1
                },
                LayoutError::Overlap {
                    page: 0,
                    a: 2,
                    b: 3
                },
                LayoutError::Overlap {
                    page: 0,
                    a: 4,
                    b: 5
                },
            ]
        );
    }

    #[test]
    fn a_graph_of_one_and_a_half_rows_leaves_the_bottom_half_of_its_last_row() {
        let graph = || Cell::graph_half(0, 0, 4, 1, GraphBinding::new(GraphConfig::FilterVa));
        let free = page(
            4,
            vec![
                graph(),
                Cell::half(0, 1, 2, Half::Bottom, WidgetKind::Dropdown, CellParam::None),
                Cell::knob(0, 2, id("a")),
            ],
        );
        assert_eq!(validate(&free, &ParamContext::new(), &all), vec![]);
        for taken in [
            Cell::half(0, 1, 2, Half::Top, WidgetKind::Dropdown, CellParam::None),
            Cell::knob(1, 1, id("a")),
        ] {
            let l = page(4, vec![graph(), taken]);
            assert_eq!(
                validate(&l, &ParamContext::new(), &all),
                vec![LayoutError::Overlap {
                    page: 0,
                    a: 0,
                    b: 1
                }]
            );
        }
    }

    #[test]
    fn a_column_overlay_may_cover_cells_and_a_carrier_must_exist() {
        let overlay = Cell::span(
            0,
            0,
            2,
            3,
            WidgetKind::ColumnSelect,
            CellParam::Select {
                key: ENV_OP,
                count: 2,
            },
        );
        let known = |p: &ParamId| p.as_str() != "gone";
        let l = page(
            3,
            vec![
                overlay,
                Cell::knob(0, 0, id("a")),
                Cell::span(1, 1, 1, 2, WidgetKind::MiniFader, CellParam::Id(id("b")))
                    .carrier(id("b_out")),
            ],
        );
        assert_eq!(validate(&l, &ParamContext::new(), &known), vec![]);
        let l = page(
            3,
            vec![
                Cell::span(1, 1, 1, 2, WidgetKind::MiniFader, CellParam::Id(id("b")))
                    .carrier(id("gone")),
            ],
        );
        assert_eq!(
            validate(&l, &ParamContext::new(), &known),
            vec![LayoutError::UnknownParam {
                page: 0,
                cell: 0,
                id: id("gone")
            }]
        );
    }

    #[test]
    fn cells_outside_the_grid_and_too_many_pages_are_errors() {
        let l = page(
            2,
            vec![
                Cell::knob(2, 0, id("a")),
                Cell::knob(0, 3, id("b")),
                Cell::span(0, 0, 1, 0, WidgetKind::Knob, CellParam::None),
                Cell::half(0, 0, 1, Half::Top, WidgetKind::Number, CellParam::None).with_rows(2),
            ],
        );
        let errors = validate(&l, &ParamContext::new(), &all);
        assert_eq!(errors.len(), 4);
        assert!(
            errors
                .iter()
                .all(|e| matches!(e, LayoutError::BadCell { .. }))
        );
        let many = DeviceLayout {
            pages: (0..=MAX_PAGES)
                .map(|i| Page {
                    name: i.to_string(),
                    cols: 1,
                    ..Page::default()
                })
                .collect(),
        };
        assert_eq!(
            validate(&many, &ParamContext::new(), &all),
            vec![LayoutError::TooManyPages(MAX_PAGES + 1)]
        );
        assert_eq!(
            validate(&DeviceLayout::default(), &ParamContext::new(), &all),
            vec![LayoutError::NoPages]
        );
    }

    #[test]
    fn parameters_must_exist_and_templates_must_resolve() {
        let l = page(
            4,
            vec![
                Cell::knob(0, 0, id("known")),
                Cell::knob(1, 0, id("missing")),
                Cell::span(
                    2,
                    0,
                    1,
                    1,
                    WidgetKind::Knob,
                    CellParam::Template("op{env_op}_attack".into()),
                ),
            ],
        );
        let exists = |p: &ParamId| p.as_str() != "missing" && p.as_str() != "op9_attack";
        let ctx = ParamContext::new().with(ENV_OP, 2);
        assert_eq!(
            validate(&l, &ctx, &exists),
            vec![LayoutError::UnknownParam {
                page: 0,
                cell: 1,
                id: id("missing")
            }]
        );
        // Placeholder without a value, and a resolved id the device lacks.
        let errors = validate(&l, &ParamContext::new(), &exists);
        assert!(matches!(
            errors.last(),
            Some(LayoutError::Unresolved {
                cell: 2,
                error: ResolveError::Missing(_),
                ..
            })
        ));
        let nine = ParamContext::new().with(ENV_OP, 9);
        assert!(matches!(
            validate(&l, &nine, &exists).last(),
            Some(LayoutError::UnknownParam { cell: 2, .. })
        ));
    }

    #[test]
    fn a_per_value_control_checks_the_followed_parameter_and_every_value_parameter() {
        let per_value = |follows: &str, ids: [Option<&str>; 3]| {
            page(
                1,
                vec![
                    Cell::knob(0, 0, id("unused")).with_param(CellParam::PerValue {
                        follows: follows.into(),
                        ids: ids.map(|id| id.map(str::to_owned)).into(),
                    }),
                ],
            )
        };
        let exists = |p: &ParamId| !p.as_str().starts_with("missing");
        let ctx = ParamContext::new().with(ENV_OP, 2);
        let fine = per_value(
            "op{env_op}_mode",
            [Some("op{env_op}_ratio"), None, Some("op2_freq")],
        );
        assert_eq!(validate(&fine, &ctx, &exists), vec![]);
        // Which parameter the control edits depends on a value, not on the context.
        assert_eq!(fine.pages[0].cells[0].resolved(&ctx), Ok(None));
        assert_eq!(
            validate(
                &per_value("missing_mode", [Some("missing_ratio"), None, None]),
                &ctx,
                &exists
            ),
            ["missing_mode", "missing_ratio"]
                .map(|missing| LayoutError::UnknownParam {
                    page: 0,
                    cell: 0,
                    id: id(missing),
                })
                .to_vec()
        );
        let errors = validate(
            &per_value("mode", [None, Some("{nothing}_semi"), None]),
            &ctx,
            &exists,
        );
        assert!(
            matches!(&errors[..], [LayoutError::Unresolved { cell: 0, .. }]),
            "{errors:?}"
        );
    }

    #[test]
    fn the_knob_grid_is_four_columns_of_up_to_twelve() {
        let ids = (0..20).map(|i| id(&format!("p{i}")));
        let l = DeviceLayout::knob_grid(ids, 4);
        let page = &l.pages[0];
        assert_eq!((page.cols, page.cells.len()), (4, 12));
        assert_eq!((page.cells[5].col, page.cells[5].row), (1, 1));
        assert_eq!(validate(&l, &ParamContext::new(), &all), vec![]);
        let two = DeviceLayout::knob_grid([id("a"), id("b")], 4);
        assert_eq!(two.pages[0].cols, 4, "a short row keeps all columns");
    }

    impl Cell {
        fn with_rows(mut self, rows: u8) -> Cell {
            self.rows = rows;
            self
        }

        fn with_param(mut self, param: CellParam) -> Cell {
            self.param = param;
            self
        }
    }

    #[test]
    fn a_graph_binding_is_checked_slot_by_slot() {
        let binding = GraphBinding::new(GraphConfig::Envelope)
            .bind("attack", "op{env_op}_attack")
            .bind("decay", "op{env_op}_missing")
            .bind("release", "{nothing}_r");
        let l = page(6, vec![Cell::graph(0, 0, 6, 2, binding)]);
        let exists = |p: &ParamId| p.as_str() != "op2_missing";
        let ctx = ParamContext::new().with(ENV_OP, 2);
        let errors = validate(&l, &ctx, &exists);
        assert_eq!(errors.len(), 2, "{errors:?}");
        assert!(
            matches!(&errors[0], LayoutError::UnknownParam { id, .. } if id.as_str() == "op2_missing")
        );
        assert!(matches!(&errors[1], LayoutError::Unresolved { .. }));
        // A slot without a parameter is fine and resolves to nothing.
        let b = GraphBinding::new(GraphConfig::Envelope).bind("attack", "a");
        assert_eq!(b.resolved("curve", &ctx), Ok(None));
        assert_eq!(b.resolved("attack", &ctx), Ok(Some(id("a"))));
    }

    #[test]
    fn a_choice_dropdown_takes_ordered_headings_and_mirrors_a_smaller_selection() {
        let select = Cell::span(
            0,
            0,
            2,
            3,
            WidgetKind::ColumnSelect,
            CellParam::Select {
                key: ENV_OP,
                count: 2,
            },
        );
        let choice = |widget, headings: Vec<(u8, &'static str)>, mirrors| {
            Cell::half(
                2,
                0,
                2,
                Half::Top,
                widget,
                CellParam::Choice {
                    key: ENV_VIEW,
                    label: "Hüllkurve",
                    options: vec![("op1", "Op 1"), ("op2", "Op 2"), ("env1", "Mod 1")],
                    headings,
                    mirrors,
                },
            )
        };
        let check = |cell: Cell| {
            validate(
                &page(4, vec![select.clone(), cell]),
                &ParamContext::new(),
                &all,
            )
        };
        let bad = vec![LayoutError::BadChoice { page: 0, cell: 1 }];
        let headings = vec![(0, "Operatoren"), (2, "Modulation")];
        assert_eq!(
            check(choice(WidgetKind::Dropdown, headings.clone(), Some(ENV_OP))),
            vec![]
        );
        // Headings only in a dropdown, ascending and inside the options.
        assert_eq!(check(choice(WidgetKind::Segment, headings, None)), bad);
        assert_eq!(
            check(choice(WidgetKind::Dropdown, vec![(2, "B"), (1, "A")], None)),
            bad
        );
        assert_eq!(
            check(choice(WidgetKind::Dropdown, vec![(3, "A")], None)),
            bad
        );
        // The mirrored selection exists, is another one and has no more entries than options.
        assert_eq!(
            check(choice(WidgetKind::Dropdown, vec![], Some("gone"))),
            bad
        );
        assert_eq!(
            check(choice(WidgetKind::Dropdown, vec![], Some(ENV_VIEW))),
            bad
        );
        assert_eq!(check(choice(WidgetKind::Knob, vec![], None)), bad);
        let mut large = select.clone();
        large.param = CellParam::Select {
            key: ENV_OP,
            count: 4,
        };
        large.cols = 4;
        assert_eq!(
            validate(
                &page(
                    4,
                    vec![large, choice(WidgetKind::Dropdown, vec![], Some(ENV_OP))]
                ),
                &ParamContext::new(),
                &all
            ),
            bad
        );
    }

    #[test]
    fn a_data_binding_resolves_its_array_key_and_an_action_menu_binds_no_parameter() {
        let binding = GraphBinding::new(GraphConfig::Steps)
            .bind("len", "{lane}_len")
            .data("values", "lane.{lane}")
            .actions("template");
        let menu = Cell::half(
            4,
            2,
            2,
            Half::Bottom,
            WidgetKind::ActionMenu,
            CellParam::Actions {
                key: "template",
                label: "Vorlage",
                follows: Some("lane"),
                lists: vec![vec![(1, "Zupfen")], vec![(2, "Dur")]],
            },
        );
        let l = page(6, vec![Cell::graph(0, 0, 6, 2, binding.clone()), menu]);
        let ctx = ParamContext::new().with("lane", "a");
        assert_eq!(validate(&l, &ctx, &all), vec![]);
        assert_eq!(l.pages[0].cells[1].resolved(&ctx), Ok(None));
        assert_eq!(
            binding.resolved_data("values", &ctx),
            Ok(Some("lane.a".into()))
        );
        assert_eq!(binding.resolved_data("other", &ctx), Ok(None));
        assert_eq!(binding.actions.as_deref(), Some("template"));
        let errors = validate(&l, &ParamContext::new(), &all);
        assert!(
            errors
                .iter()
                .all(|e| matches!(e, LayoutError::Unresolved { cell: 0, .. })),
            "{errors:?}"
        );
        assert_eq!(errors.len(), 2, "the slot and the data template");
    }
}
