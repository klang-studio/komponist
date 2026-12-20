//! The declarative device layout and the auto-layout of foreign plugins (device handoff §3 and §7): pages of a grid of 3 rows and `cols`
//! columns, cells with a position, a span, an optional half-row slot, a widget kind and the
//! parameter it edits. Pure data and arithmetic: the app's device frame draws it, the
//! validator checks it in debug builds ([`validate`]). Plugins define
//! theirs here too.

use std::collections::BTreeSet;
use std::fmt;

use crate::params::{ParamContext, ParamId, ResolveError, Unit, resolve};

mod auto;
pub use auto::{AUTO_COLUMNS, AUTO_MAX, auto_layout};

/// Rows of the grid.
pub const ROWS: u8 = 3;
/// Maximum pages in a device layout without a pad bank.
pub const MAX_PAGES: usize = 5;

/// Which page limit applies to a device layout.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageLimit {
    /// Pages are selected directly in the card header.
    Standard,
    /// One page per pad and an optional leading overview, counted together.
    PadBank,
}

impl PageLimit {
    /// Selects the limit from whether a layout declares a pad bank.
    pub const fn for_layout(has_pad_bank: bool) -> Self {
        if has_pad_bank {
            Self::PadBank
        } else {
            Self::Standard
        }
    }

    /// The maximum total number of pages, including any overview.
    pub const fn max_pages(self) -> usize {
        match self {
            Self::Standard => MAX_PAGES,
            Self::PadBank => 16,
        }
    }
}

/// Nesting of a [`ValueTable`]'s groups: an entry lies at most this many submenus deep.
pub const MAX_TABLE_DEPTH: usize = 3;
/// Rows of a [`ListBinding`].
pub const MAX_LIST_ROWS: usize = 32;
/// Rows a [`ListBinding`] shows at a time.
pub const MAX_LIST_VISIBLE_ROWS: u8 = 8;
/// Pages of rows of a [`ListBinding`]: the switch between them fits the narrowest list.
pub const MAX_LIST_PAGES: usize = 4;
/// Columns of a [`ListBinding`].
pub const MAX_LIST_COLUMNS: usize = 6;
/// Rows of a [`GridBinding`].
pub const MAX_GRID_ROWS: usize = 8;
/// Columns of a [`GridBinding`].
pub const MAX_GRID_COLUMNS: usize = 8;
/// Kinds of cells of a [`GridBinding`].
pub const MAX_GRID_KINDS: usize = 4;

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
    /// `param_list`, at least 4 columns × 3 rows (#462): rows of parameters, such as the routes of
    /// a modulation matrix, bound by [`CellParam::List`].
    ParamList,
    /// `param_grid`, at least 3 columns × 3 rows (#460): a grid of parameters with named rows and
    /// columns, such as the FM routing of an operator synth, bound by [`CellParam::Grid`].
    ParamGrid,
    /// `slider_list` (#585): sections of labelled horizontal sliders that follow a selector of
    /// the page; a native layout names its rows.
    SliderList,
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
    /// The rows and columns of a [`WidgetKind::ParamList`] (#462).
    List(ListBinding),
    /// The cells of a [`WidgetKind::ParamGrid`] (#460).
    Grid(GridBinding),
    /// A widget that edits no single parameter (a label, a meter).
    None,
}

/// The rows of parameters of a [`WidgetKind::ParamList`] (#462): one parameter per row and
/// column, [`ListBinding::visible`] rows at a time. A row whose first parameter is at its lowest
/// value is empty: it shows a dash, picking a value fills it, and picking the lowest value again
/// resets every parameter of the row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListBinding {
    /// The list title („Modulation“).
    pub label: String,
    /// The name of a row, with `{n}` for its 1-based number („Route {n}“).
    pub row_label: String,
    /// What a screen reader says about a filled row after its name, with `{0}` … for the
    /// columns' value texts; a `[…]` part is left out while a column in it is at its lowest
    /// value („{0}[ × {1}] → {2}, {3}“). Without it the value texts joined with " · ".
    pub row_text: Option<String>,
    /// Rows shown at a time; more rows get a switch between pages of rows.
    pub visible: u8,
    /// The columns, the first a [`ListKind::Choice`].
    pub columns: Vec<ListColumn>,
    /// The parameters, one list per row, one per column.
    pub rows: Vec<Vec<ParamId>>,
}

/// A column of a [`ListBinding`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListColumn {
    /// The column title („Ziel“).
    pub label: String,
    /// How the column edits its parameters.
    pub kind: ListKind,
    /// The share of the row's width, relative to the other columns (1–32).
    pub weight: u8,
}

/// How a [`ListColumn`] edits its parameters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListKind {
    /// A dropdown over the parameter's [`ValueTable`], with its groups as submenus.
    Choice,
    /// A bar from the centre of a continuous parameter whose range is symmetric around zero,
    /// with its value in the unit of the entry the choice column `unit_from` has (a depth in the
    /// target's semitones), else in percent.
    Bipolar {
        /// The index of a choice column.
        unit_from: Option<u8>,
    },
}

/// A grid of parameters (#460): named rows and columns with at most one parameter per cell,
/// each drawn as a field filled to its value with the value as text. A continuous parameter is
/// dragged up and down, a click sets it to 0 and back to its last value; a Boolean one is switched
/// by a click. The rows can select an entry of a selection (the operator whose envelope shows).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GridBinding {
    /// The grid title, with `{0}` for the value text of [`GridBinding::title_param`]
    /// („FM-Routing · Algorithmus {0}“).
    pub label: String,
    /// The parameter whose value text the title shows.
    pub title_param: Option<ParamId>,
    /// The name of each row („Op 2“).
    pub rows: Vec<String>,
    /// The columns.
    pub columns: Vec<GridColumn>,
    /// The kinds of cells, which [`GridCell::kind`] picks.
    pub kinds: Vec<GridKind>,
    /// One list per row, one entry per column: the cell's parameter, `None` for an empty slot.
    pub cells: Vec<Vec<Option<GridCell>>>,
    /// The placeholder of a [`CellParam::Select`] or [`CellParam::Choice`] with one entry per
    /// row: a click on a row picks its entry, and the picked entry's row is outlined.
    pub select: Option<String>,
}

/// A column of a [`GridBinding`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GridColumn {
    /// The column title („→1“).
    pub label: String,
    /// The column's name in the cells' accessible names („Op 1“); without it the title.
    pub name: Option<String>,
}

/// A kind of cell of a [`GridBinding`]: how it is named and drawn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GridKind {
    /// The accessible name of a cell of this kind, with `{row}` and `{column}` for the names of
    /// its row and column („{row} → {column}“, „Feedback {row}“).
    pub name: String,
    /// A short mark before the value text („FB“).
    pub mark: Option<String>,
    /// Filled in a neutral colour instead of the track colour (a feedback beside routes).
    pub neutral: bool,
}

/// The parameter of a cell of a [`GridBinding`] and its [`GridKind`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GridCell {
    /// The parameter: continuous, or a Boolean.
    pub param: ParamId,
    /// The index of its kind in [`GridBinding::kinds`].
    pub kind: u8,
}

impl GridBinding {
    /// The parameters of the grid's cells.
    pub fn params(&self) -> impl Iterator<Item = &ParamId> {
        self.cells
            .iter()
            .flatten()
            .flatten()
            .map(|cell| &cell.param)
    }

    /// The name of column `column`: its name, else its title.
    pub fn column_name(&self, column: usize) -> &str {
        self.columns
            .get(column)
            .map(|c| c.name.as_deref().unwrap_or(&c.label))
            .unwrap_or_default()
    }

    /// The accessible name of the cell in row `row`, column `column` („Op 2 → Op 1“).
    pub fn cell_name(&self, row: usize, column: usize) -> String {
        let Some(Some(cell)) = self.cells.get(row).and_then(|cells| cells.get(column)) else {
            return String::new();
        };
        let Some(kind) = self.kinds.get(usize::from(cell.kind)) else {
            return String::new();
        };
        kind.name
            .replace("{row}", self.rows.get(row).map_or("", String::as_str))
            .replace("{column}", self.column_name(column))
    }

    /// The title with `value` (the value text of the title parameter) for `{0}`.
    pub fn title(&self, value: Option<&str>) -> String {
        self.label.replace("{0}", value.unwrap_or_default())
    }
}

/// A shared list of the values of stepped parameters (#462): their texts, the submenus a menu
/// shows them in and the units a depth towards them has. Declared once for every parameter in
/// [`ValueTable::params`], so a matrix of 32 routes carries its 182 targets once.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ValueTable {
    /// A language-free key, unique in the layout („targets“).
    pub key: String,
    /// The parameters whose values these are, each with one value per entry.
    pub params: Vec<ParamId>,
    /// One entry per value, from the lowest.
    pub entries: Vec<TableEntry>,
    /// The submenus, each after its parent.
    pub groups: Vec<TableGroup>,
    /// The units the entries refer to.
    pub units: Vec<EntryUnit>,
}

/// One value of a [`ValueTable`].
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TableEntry {
    /// The full text, in a closed field and for screen readers („Op 2 · Level“).
    pub label: String,
    /// The shorter text in its submenu („Level“), the full text without it.
    pub menu_label: Option<String>,
    /// The index of its submenu, the top level without it.
    pub group: Option<u16>,
    /// The index of the unit of a depth towards it.
    pub unit: Option<u8>,
}

/// A submenu of a [`ValueTable`]; it stands in its parent's menu where its first entry is.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TableGroup {
    /// Its name („Op 2“).
    pub label: String,
    /// The index of the enclosing submenu, an earlier one; the top level without it.
    pub parent: Option<u16>,
    /// What the full text of an entry inside starts with, before its menu text („Op 2 · “):
    /// a layout may then leave the full texts out (the innermost group with a prefix counts).
    pub prefix: Option<String>,
}

/// The unit of a depth towards an entry: the full range of a bipolar column is ± `max` `unit`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EntryUnit {
    /// The value at the end of the range (48 semitones), positive.
    pub max: f64,
    /// Its unit.
    pub unit: Unit,
}

// Layouts use finite values only, so equality is reflexive.
impl Eq for EntryUnit {}

impl ValueTable {
    /// The groups entry `entry` lies in, outermost first.
    pub fn path(&self, entry: usize) -> Vec<usize> {
        let mut path = Vec::new();
        let mut group = self.entries.get(entry).and_then(|e| e.group);
        while let Some(g) = group.map(usize::from).filter(|&g| g < self.groups.len()) {
            if path.contains(&g) || path.len() > self.groups.len() {
                break;
            }
            path.push(g);
            group = self.groups[g].parent;
        }
        path.reverse();
        path
    }

    /// The unit of a depth towards entry `entry`.
    pub fn unit(&self, entry: usize) -> Option<EntryUnit> {
        self.units
            .get(usize::from(self.entries.get(entry)?.unit?))
            .copied()
    }

    /// The prefix of the full text of entry `entry`: its innermost group's with one.
    pub fn prefix(&self, entry: usize) -> Option<&str> {
        self.path(entry)
            .into_iter()
            .rev()
            .find_map(|g| self.groups[g].prefix.as_deref())
    }

    /// The menu text of entry `entry`.
    pub fn menu_label(&self, entry: usize) -> Option<&str> {
        let e = self.entries.get(entry)?;
        Some(e.menu_label.as_deref().unwrap_or(&e.label))
    }

    /// Whether the table is well formed: two entries or more, every group after its parent and
    /// at most [`MAX_TABLE_DEPTH`] deep, holding an entry, and its entries (its subgroups'
    /// included) one after another; valid indices; positive finite units.
    pub fn is_valid(&self) -> bool {
        let groups = self.groups.len();
        let paths: Vec<Vec<usize>> = (0..self.entries.len()).map(|e| self.path(e)).collect();
        self.entries.len() >= 2
            && self
                .groups
                .iter()
                .enumerate()
                .all(|(index, group)| group.parent.is_none_or(|p| usize::from(p) < index))
            && self.entries.iter().all(|entry| {
                entry.group.is_none_or(|g| usize::from(g) < groups)
                    && entry.unit.is_none_or(|u| usize::from(u) < self.units.len())
            })
            && paths.iter().all(|path| path.len() <= MAX_TABLE_DEPTH)
            && (0..groups).all(|group| {
                let inside: Vec<usize> = (0..paths.len())
                    .filter(|&entry| paths[entry].contains(&group))
                    .collect();
                inside
                    .first()
                    .zip(inside.last())
                    .is_some_and(|(first, last)| last - first + 1 == inside.len())
            })
            && self
                .units
                .iter()
                .all(|unit| unit.max.is_finite() && unit.max > 0.0)
    }
}

impl ListBinding {
    /// The parameters of column `column`, one per row.
    pub fn column(&self, column: usize) -> impl Iterator<Item = &ParamId> {
        self.rows.iter().filter_map(move |row| row.get(column))
    }

    /// The name of row `row` (0-based): „Route 3“.
    pub fn row_name(&self, row: usize) -> String {
        self.row_label.replace("{n}", &(row + 1).to_string())
    }

    /// What a filled row says after its name: [`ListBinding::row_text`] with the columns' value
    /// texts `texts`, a `[…]` part left out while a column in it is at its lowest value
    /// (`lowest`); without a template the texts joined with " · ".
    pub fn describe(&self, texts: &[String], lowest: &[bool]) -> String {
        let Some(template) = &self.row_text else {
            return texts.join(" · ");
        };
        // One pass over the template: a value text with braces of its own stays as it is.
        let fill = |part: &str| {
            let mut out = String::new();
            let mut rest = part;
            while let Some(open) = rest.find('{') {
                out.push_str(&rest[..open]);
                let after = &rest[open + 1..];
                let digits = after.bytes().take_while(u8::is_ascii_digit).count();
                let text = (digits > 0 && after[digits..].starts_with('}'))
                    .then(|| after[..digits].parse::<usize>().ok())
                    .flatten()
                    .and_then(|i| texts.get(i));
                match text {
                    Some(text) => {
                        out.push_str(text);
                        rest = &after[digits + 1..];
                    }
                    None => {
                        out.push('{');
                        rest = after;
                    }
                }
            }
            out.push_str(rest);
            out
        };
        let mut out = String::new();
        let mut rest = template.as_str();
        while let Some(open) = rest.find('[') {
            out.push_str(&fill(&rest[..open]));
            let Some(close) = rest[open..].find(']').map(|c| open + c) else {
                break;
            };
            let part = &rest[open + 1..close];
            let quiet = lowest
                .iter()
                .enumerate()
                .any(|(i, &low)| low && part.contains(&format!("{{{i}}}")));
            if !quiet {
                out.push_str(&fill(part));
            }
            rest = &rest[close + 1..];
        }
        out.push_str(&fill(rest));
        out
    }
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
    /// `graph::filter` (#472): a state-variable filter's response over the live spectrum. Slots
    /// `cutoff` (Hz), `resonance` (0–1), `type` (0 off · 1 LP · 2 BP · 3 HP · 4 notch), `slope`
    /// (0 12 dB · 1 24 dB), `spectrum_enabled`; signal tap role `spectrum`.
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
            | CellParam::List(_)
            | CellParam::Grid(_)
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

/// The layout of a device, with its page count governed by [`PageLimit`].
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DeviceLayout {
    /// The pages; the page switch shows with two or more.
    pub pages: Vec<Page>,
    /// The shared value tables of its stepped parameters (#462).
    pub value_tables: Vec<ValueTable>,
}

impl DeviceLayout {
    /// One page without a name.
    pub fn single(page: Page) -> DeviceLayout {
        DeviceLayout::paged(vec![page])
    }

    /// The pages `pages` without value tables.
    pub fn paged(pages: Vec<Page>) -> DeviceLayout {
        DeviceLayout {
            pages,
            value_tables: Vec::new(),
        }
    }

    /// The value table of parameter `id`.
    pub fn value_table(&self, id: &ParamId) -> Option<&ValueTable> {
        self.value_tables
            .iter()
            .find(|table| table.params.contains(id))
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
    /// More pages than the layout's limit.
    TooManyPages {
        /// The number of pages in the layout.
        pages: usize,
        /// The page limit for the layout.
        max: usize,
    },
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
    /// A [`CellParam::List`] on another widget than a [`WidgetKind::ParamList`] or the other way
    /// round, outside 3 rows and 4 columns or more, without rows or columns, with a row of
    /// another length, a first column that is no choice, a weight outside 1–32, a `unit_from`
    /// that names no choice column, a parameter twice, or a choice column's parameter without a
    /// value table.
    BadList {
        /// The page.
        page: usize,
        /// The cell.
        cell: usize,
    },
    /// A [`CellParam::Grid`] on another widget than a [`WidgetKind::ParamGrid`] or the other way
    /// round, outside 3 rows and 3 columns or more, without rows, columns or kinds or with more
    /// than the maximum, with a row of another length, a cell of a kind it lacks, a parameter
    /// twice, a kind name without `{row}`, a `{0}` in the title without a title parameter, or a
    /// row selection whose entries are not one per row.
    BadGrid {
        /// The page.
        page: usize,
        /// The cell.
        cell: usize,
    },
    /// A [`ValueTable`] that is not [valid](ValueTable::is_valid), without parameters, or whose
    /// key or parameters another table has too.
    BadTable {
        /// The table.
        table: usize,
    },
}

impl fmt::Display for LayoutError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LayoutError::NoPages => f.write_str("a layout needs a page"),
            LayoutError::TooManyPages { pages, max } => write!(f, "{pages} pages (at most {max})"),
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
            LayoutError::BadList { page, cell } => {
                write!(f, "page {page}, cell {cell}: parameter list")
            }
            LayoutError::BadGrid { page, cell } => {
                write!(f, "page {page}, cell {cell}: parameter grid")
            }
            LayoutError::BadTable { table } => write!(f, "value table {table}"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Part {
    Full,
    Top,
    Bottom,
}

/// Checks a standard layout with the [`MAX_PAGES`] limit. See [`validate_with_page_limit`].
pub fn validate(
    layout: &DeviceLayout,
    context: &ParamContext,
    exists: &dyn Fn(&ParamId) -> bool,
) -> Vec<LayoutError> {
    validate_with_page_limit(layout, PageLimit::Standard, context, exists)
}

/// Checks the page count, cell bounds and overlaps, template resolution with `context`, and
/// that every parameter is known (`exists`). Returns every problem found. The native contract
/// also checks that a pad bank's pages correspond to its pad declarations.
pub fn validate_with_page_limit(
    layout: &DeviceLayout,
    page_limit: PageLimit,
    context: &ParamContext,
    exists: &dyn Fn(&ParamId) -> bool,
) -> Vec<LayoutError> {
    let mut errors = Vec::new();
    let pages = layout.pages.len();
    let max = page_limit.max_pages();
    if pages == 0 {
        errors.push(LayoutError::NoPages);
    }
    if pages > max {
        errors.push(LayoutError::TooManyPages { pages, max });
    }
    let mut table_params = BTreeSet::new();
    let mut table_keys = BTreeSet::new();
    for (t, table) in layout.value_tables.iter().enumerate() {
        let unique = table_keys.insert(table.key.as_str())
            && table.params.iter().all(|id| table_params.insert(id));
        if !table.is_valid() || table.params.is_empty() || table.key.is_empty() || !unique {
            errors.push(LayoutError::BadTable { table: t });
        }
        for id in table.params.iter().filter(|id| !exists(id)) {
            errors.push(LayoutError::UnknownParam {
                page: 0,
                cell: 0,
                id: id.clone(),
            });
        }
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
            let list = match &cell.param {
                CellParam::List(list) => Some(list),
                _ => None,
            };
            if (cell.widget == WidgetKind::ParamList) != list.is_some() {
                errors.push(LayoutError::BadList { page: p, cell: c });
            }
            if let Some(list) = list {
                let mut seen = BTreeSet::new();
                let columns = &list.columns;
                let well_formed = cell.rows == ROWS
                    && cell.cols >= 4
                    && cell.half.is_none()
                    && (1..=MAX_LIST_VISIBLE_ROWS).contains(&list.visible)
                    && (1..=MAX_LIST_ROWS).contains(&list.rows.len())
                    && list.rows.len().div_ceil(usize::from(list.visible.max(1))) <= MAX_LIST_PAGES
                    && (1..=MAX_LIST_COLUMNS).contains(&columns.len())
                    && columns[0].kind == ListKind::Choice
                    && columns.iter().all(|column| {
                        (1..=32).contains(&column.weight)
                            && match column.kind {
                                ListKind::Choice => true,
                                ListKind::Bipolar { unit_from } => unit_from.is_none_or(|from| {
                                    columns
                                        .get(usize::from(from))
                                        .is_some_and(|other| other.kind == ListKind::Choice)
                                }),
                            }
                    })
                    && list.rows.iter().all(|row| {
                        row.len() == columns.len() && row.iter().all(|id| seen.insert(id))
                    })
                    && columns.iter().enumerate().all(|(i, column)| {
                        column.kind != ListKind::Choice
                            || list.column(i).all(|id| layout.value_table(id).is_some())
                    });
                if !well_formed {
                    errors.push(LayoutError::BadList { page: p, cell: c });
                }
                for id in list.rows.iter().flatten().filter(|id| !exists(id)) {
                    errors.push(LayoutError::UnknownParam {
                        page: p,
                        cell: c,
                        id: id.clone(),
                    });
                }
            }
            let grid = match &cell.param {
                CellParam::Grid(grid) => Some(grid),
                _ => None,
            };
            if (cell.widget == WidgetKind::ParamGrid) != grid.is_some() {
                errors.push(LayoutError::BadGrid { page: p, cell: c });
            }
            if let Some(grid) = grid {
                let mut seen = BTreeSet::new();
                // A grid takes no condition, as on the wire (#460).
                let well_formed = cell.rows == ROWS
                    && cell.cols >= 3
                    && cell.half.is_none()
                    && cell.enabled_when.is_none()
                    && (1..=MAX_GRID_ROWS).contains(&grid.rows.len())
                    && (1..=MAX_GRID_COLUMNS).contains(&grid.columns.len())
                    && (1..=MAX_GRID_KINDS).contains(&grid.kinds.len())
                    && grid.kinds.iter().all(|kind| kind.name.contains("{row}"))
                    && (grid.title_param.is_some() || !grid.label.contains("{0}"))
                    && grid.cells.len() == grid.rows.len()
                    && grid.cells.iter().all(|row| {
                        row.len() == grid.columns.len()
                            && row.iter().flatten().all(|cell| {
                                usize::from(cell.kind) < grid.kinds.len()
                                    && seen.insert(&cell.param)
                            })
                    })
                    // A native layout's selectors are not in the model: the wire validator checks
                    // that the selection exists.
                    && grid.select.as_deref().is_none_or(|key| {
                        selections
                            .iter()
                            .filter(|(k, _)| *k == key)
                            .all(|(_, count)| *count == grid.rows.len())
                    });
                if !well_formed {
                    errors.push(LayoutError::BadGrid { page: p, cell: c });
                }
                for id in grid
                    .params()
                    .chain(&grid.title_param)
                    .filter(|id| !exists(id))
                {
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
        let many = DeviceLayout::paged(
            (0..=MAX_PAGES)
                .map(|i| Page {
                    name: i.to_string(),
                    cols: 1,
                    ..Page::default()
                })
                .collect(),
        );
        assert_eq!(
            validate(&many, &ParamContext::new(), &all),
            vec![LayoutError::TooManyPages {
                pages: MAX_PAGES + 1,
                max: MAX_PAGES,
            }]
        );
        assert_eq!(
            validate(&DeviceLayout::default(), &ParamContext::new(), &all),
            vec![LayoutError::NoPages]
        );
    }

    #[test]
    fn pad_banks_count_every_page_and_still_validate_cells() {
        let max = PageLimit::PadBank.max_pages();
        let valid_page = Page {
            cols: 1,
            ..Page::default()
        };
        let mut layout = DeviceLayout::paged(vec![valid_page.clone(); max]);
        let context = ParamContext::new();
        let validate_bank = |layout: &DeviceLayout| {
            validate_with_page_limit(layout, PageLimit::PadBank, &context, &all)
        };
        assert!(validate_bank(&layout).is_empty());
        layout.pages.push(valid_page);
        layout.pages[max].cells.push(Cell::knob(1, 0, id("a")));
        assert_eq!(
            validate_bank(&layout),
            vec![
                LayoutError::TooManyPages {
                    pages: max + 1,
                    max
                },
                LayoutError::BadCell { page: max, cell: 0 },
            ],
        );
    }

    fn entry(label: &str, group: Option<u16>) -> TableEntry {
        TableEntry {
            label: label.into(),
            menu_label: None,
            group,
            unit: None,
        }
    }

    /// Targets: none; "Op 1" with level and, in "Op 1 › Env", attack; volume.
    fn targets() -> ValueTable {
        ValueTable {
            key: "targets".into(),
            params: vec![id("mod1_dst"), id("mod2_dst")],
            entries: vec![
                entry("—", None),
                entry("Op 1 · Level", Some(0)),
                entry("Op 1 · Attack", Some(1)),
                entry("Volume", None),
            ],
            groups: vec![
                TableGroup {
                    label: "Op 1".into(),
                    parent: None,
                    prefix: Some("Op 1 · ".into()),
                },
                TableGroup {
                    label: "Env".into(),
                    parent: Some(0),
                    prefix: None,
                },
            ],
            units: vec![EntryUnit {
                max: 48.0,
                unit: Unit::Semitones,
            }],
        }
    }

    fn matrix(table: ValueTable, list: ListBinding) -> DeviceLayout {
        let mut layout = page(
            7,
            vec![Cell::span(
                0,
                0,
                7,
                3,
                WidgetKind::ParamList,
                CellParam::List(list),
            )],
        );
        layout.value_tables = vec![table];
        layout
    }

    fn routes() -> ListBinding {
        ListBinding {
            label: "Modulation".into(),
            row_label: "Route {n}".into(),
            row_text: None,
            visible: 8,
            columns: vec![
                ListColumn {
                    label: "Ziel".into(),
                    kind: ListKind::Choice,
                    weight: 18,
                },
                ListColumn {
                    label: "Tiefe".into(),
                    kind: ListKind::Bipolar { unit_from: Some(0) },
                    weight: 11,
                },
            ],
            rows: (1..=2)
                .map(|n| vec![id(&format!("mod{n}_dst")), id(&format!("mod{n}_amt"))])
                .collect(),
        }
    }

    #[test]
    fn a_value_table_nests_groups_around_consecutive_entries() {
        let table = targets();
        assert!(table.is_valid());
        assert_eq!(table.path(2), vec![0, 1]);
        assert_eq!(table.path(3), Vec::<usize>::new());
        assert_eq!(table.menu_label(1), Some("Op 1 · Level"));
        let mut split = targets();
        split.entries.swap(2, 3);
        assert!(!split.is_valid(), "volume lies between two entries of Op 1");
        let mut empty = targets();
        empty.entries[2].group = Some(0);
        assert!(!empty.is_valid(), "Env holds nothing");
        let mut deep = targets();
        for n in 2..=MAX_TABLE_DEPTH as u16 {
            deep.groups.push(TableGroup {
                label: n.to_string(),
                parent: Some(n - 1),
                prefix: None,
            });
        }
        deep.entries[2].group = Some(MAX_TABLE_DEPTH as u16);
        assert!(!deep.is_valid(), "deeper than {MAX_TABLE_DEPTH}");
        deep.entries[2].group = Some(MAX_TABLE_DEPTH as u16 - 1);
        deep.groups.pop();
        assert!(deep.is_valid());
        let mut unit = targets();
        unit.entries[1].unit = Some(1);
        assert!(!unit.is_valid());
    }

    #[test]
    fn a_row_reads_its_values_and_leaves_out_quiet_optional_parts() {
        let list = ListBinding {
            label: "Modulation".into(),
            row_label: "Route {n}".into(),
            row_text: Some("{0}[ über {1}] → {2}, {3}".into()),
            visible: 8,
            columns: Vec::new(),
            rows: Vec::new(),
        };
        let texts: Vec<String> = ["Velocity", "—", "Op 2 · Level", "+45 %"]
            .map(String::from)
            .to_vec();
        assert_eq!(list.row_name(2), "Route 3");
        assert_eq!(
            list.describe(&texts, &[false, true, false, false]),
            "Velocity → Op 2 · Level, +45 %"
        );
        let mut via = texts.clone();
        via[1] = "Modrad".into();
        assert_eq!(
            list.describe(&via, &[false; 4]),
            "Velocity über Modrad → Op 2 · Level, +45 %"
        );
        // A value text with braces of its own is not read as a placeholder.
        let mut braces = texts.clone();
        braces[0] = "CC {2}".into();
        assert_eq!(
            list.describe(&braces, &[false, true, false, false]),
            "CC {2} → Op 2 · Level, +45 %"
        );
        let plain = ListBinding {
            row_text: None,
            ..list
        };
        assert_eq!(plain.describe(&texts[..2], &[false, true]), "Velocity · —");
    }

    #[test]
    fn a_parameter_list_needs_value_tables_for_its_choices() {
        let ok = matrix(targets(), routes());
        assert_eq!(validate(&ok, &ParamContext::new(), &all), vec![]);
        let bad =
            |list: ListBinding| validate(&matrix(targets(), list), &ParamContext::new(), &all);
        let list_error = vec![LayoutError::BadList { page: 0, cell: 0 }];
        let mut first_bipolar = routes();
        first_bipolar.columns.swap(0, 1);
        // The depth still takes its unit from the choice, so only the first-column rule fails.
        first_bipolar.columns[0].kind = ListKind::Bipolar { unit_from: Some(1) };
        for row in &mut first_bipolar.rows {
            row.swap(0, 1);
        }
        assert_eq!(bad(first_bipolar), list_error);
        let mut short = routes();
        short.rows[1].pop();
        assert_eq!(bad(short), list_error);
        let mut twice = routes();
        twice.rows[1][0] = id("mod1_dst");
        assert_eq!(bad(twice), list_error);
        let mut untabled = routes();
        untabled.rows[1][0] = id("mod3_dst");
        assert_eq!(bad(untabled), list_error);
        let mut unit = routes();
        unit.columns[1].kind = ListKind::Bipolar { unit_from: Some(1) };
        assert_eq!(bad(unit), list_error);
        let mut layout = matrix(targets(), routes());
        layout.pages[0].cells[0].widget = WidgetKind::Graph;
        assert_eq!(validate(&layout, &ParamContext::new(), &all), list_error);
        let mut layout = matrix(targets(), routes());
        layout.value_tables.push(targets());
        assert_eq!(
            validate(&layout, &ParamContext::new(), &all),
            vec![LayoutError::BadTable { table: 1 }]
        );
        let known = |p: &ParamId| p.as_str() != "mod2_amt";
        assert_eq!(
            validate(&matrix(targets(), routes()), &ParamContext::new(), &known),
            vec![LayoutError::UnknownParam {
                page: 0,
                cell: 0,
                id: id("mod2_amt")
            }]
        );
    }

    /// A 2 × 3 routing grid: depths, a feedback on the diagonal and an output column, its rows
    /// selecting `env_op`.
    fn routing() -> GridBinding {
        let cell = |param: &str, kind| {
            Some(GridCell {
                param: id(param),
                kind,
            })
        };
        GridBinding {
            label: "FM-Routing · Algorithmus {0}".into(),
            title_param: Some(id("algorithm")),
            rows: vec!["Op 1".into(), "Op 2".into()],
            columns: vec![
                GridColumn {
                    label: "→1".into(),
                    name: Some("Op 1".into()),
                },
                GridColumn {
                    label: "→2".into(),
                    name: Some("Op 2".into()),
                },
                GridColumn {
                    label: "OUT".into(),
                    name: None,
                },
            ],
            kinds: vec![
                GridKind {
                    name: "{row} → {column}".into(),
                    mark: None,
                    neutral: false,
                },
                GridKind {
                    name: "Feedback {row}".into(),
                    mark: Some("FB".into()),
                    neutral: true,
                },
                GridKind {
                    name: "{row} hörbar".into(),
                    mark: None,
                    neutral: false,
                },
            ],
            cells: vec![
                vec![
                    cell("op1_feedback", 1),
                    cell("op1_to2", 0),
                    cell("op1_output", 2),
                ],
                vec![cell("op2_to1", 0), None, cell("op2_output", 2)],
            ],
            select: Some(ENV_OP.into()),
        }
    }

    fn grid_page(grid: GridBinding) -> DeviceLayout {
        page(
            6,
            vec![
                Cell::half(
                    5,
                    0,
                    1,
                    Half::Top,
                    WidgetKind::Segment,
                    CellParam::Select {
                        key: ENV_OP,
                        count: 2,
                    },
                ),
                Cell::span(0, 0, 5, 3, WidgetKind::ParamGrid, CellParam::Grid(grid)),
            ],
        )
    }

    #[test]
    fn a_grid_names_its_cells_after_their_row_and_column() {
        let grid = routing();
        assert_eq!(grid.cell_name(1, 0), "Op 2 → Op 1");
        assert_eq!(grid.cell_name(0, 0), "Feedback Op 1");
        assert_eq!(grid.cell_name(0, 2), "Op 1 hörbar");
        assert_eq!(grid.cell_name(1, 1), "", "an empty slot");
        assert_eq!(grid.title(Some("5")), "FM-Routing · Algorithmus 5");
        assert_eq!(grid.params().count(), 5);
    }

    #[test]
    fn a_parameter_grid_needs_one_entry_per_row_and_column() {
        let none = ParamContext::new();
        assert_eq!(validate(&grid_page(routing()), &none, &all), vec![]);
        let bad = |grid: GridBinding| validate(&grid_page(grid), &none, &all);
        let grid_error = vec![LayoutError::BadGrid { page: 0, cell: 1 }];
        let mut short = routing();
        short.cells[1].pop();
        assert_eq!(bad(short), grid_error);
        let mut twice = routing();
        twice.cells[1][1] = Some(GridCell {
            param: id("op1_to2"),
            kind: 0,
        });
        assert_eq!(bad(twice), grid_error);
        let mut kind = routing();
        kind.cells[1][1] = Some(GridCell {
            param: id("op2_feedback"),
            kind: 3,
        });
        assert_eq!(bad(kind), grid_error);
        let mut nameless = routing();
        nameless.kinds[0].name = "Route".into();
        assert_eq!(bad(nameless), grid_error);
        let mut untitled = routing();
        untitled.title_param = None;
        assert_eq!(bad(untitled), grid_error);
        // A native layout's selectors are not in the model.
        let mut selection = routing();
        selection.select = Some("lfo_view".into());
        assert_eq!(bad(selection), vec![]);
        let mut rows = routing();
        rows.rows.push("Op 3".into());
        rows.cells.push(vec![None, None, None]);
        assert_eq!(bad(rows), grid_error, "two operators to select, three rows");
        let mut conditional = grid_page(routing());
        conditional.pages[0].cells[1].enabled_when = Some(Condition {
            param: id("algorithm"),
            min: 0.0,
            max: 0.0,
        });
        assert_eq!(
            validate(&conditional, &none, &all),
            grid_error,
            "a condition"
        );
        let mut layout = grid_page(routing());
        layout.pages[0].cells[1].widget = WidgetKind::ParamList;
        assert_eq!(
            validate(&layout, &none, &all),
            vec![
                LayoutError::BadList { page: 0, cell: 1 },
                LayoutError::BadGrid { page: 0, cell: 1 },
            ]
        );
        let known = |p: &ParamId| p.as_str() != "algorithm";
        assert_eq!(
            validate(&grid_page(routing()), &none, &known),
            vec![LayoutError::UnknownParam {
                page: 0,
                cell: 1,
                id: id("algorithm")
            }]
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
