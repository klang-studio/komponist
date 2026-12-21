//! Source-pinned adaptor from komponist device layouts to the device layout extension ABI.
//!
//! The layout uses nice-plug author parameter IDs. The adaptor resolves them through the
//! wrapper's live ID map and validates the resulting bytes with the same validator as the host.

#![deny(missing_docs)]

pub mod assets;
pub mod device_data;
pub mod display;

#[doc(hidden)]
pub use clap_sys as clap_abi;

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::{CStr, c_void};
use std::fmt;
use std::mem::MaybeUninit;
use std::ptr;

use clap_sys::{
    ext::params::{
        CLAP_EXT_PARAMS, CLAP_PARAM_IS_AUTOMATABLE, CLAP_PARAM_IS_BYPASS, CLAP_PARAM_IS_ENUM,
        CLAP_PARAM_IS_HIDDEN, CLAP_PARAM_IS_READONLY, CLAP_PARAM_IS_STEPPED, clap_plugin_params,
    },
    plugin::clap_plugin,
};
use komponist_model::params::Unit;
use komponist_model::params::context::{BAND, placeholders};
use komponist_model::params::layout::{ListKind, PageLimit, validate_with_page_limit};
use komponist_model::params::{ParamContext, resolve};
use komponist_plugin_contract::native_layout::{
    CAP_CELL_SELECTIONS, CAP_CONDITIONAL_CONTROLS, CAP_DEVICE_CANVAS, CAP_DEVICE_DATA,
    CAP_EQ_BAND_CONTROLS, CAP_FM_TOPOLOGY, CAP_HEADER_CHOICE, CAP_OPTION_VARIANTS, CAP_PAD_BANK,
    CAP_PANEL_SELECTIONS, CAP_PARAM_GRIDS, CAP_PARAM_GROUPS, CAP_PARAM_LISTS,
    CAP_PARAMETER_DISPLAY, CAP_SLIDER_LISTS, CAP_SLIDER_TAB_SETS, CAP_SOURCE_FRACTION_TRIM,
    CAP_VALUE_TABLES, GraphKind, MAX_AUTHOR_IDS, MAX_BYTES, NativeLayout, localized_label,
    valid_author_id,
};
use komponist_plugin_contract::params::{ParamInfo, param_flags};
use nice_plug::prelude::ClapPlugin;
use nice_plug::wrapper::clap::Wrapper;
use serde_json::{Value, json};

pub use komponist_device_core::layout;
pub use komponist_model::params::{
    ParamId,
    layout::{
        Cell, CellParam, DeviceLayout, EntryUnit, GraphBinding, GraphConfig, GridBinding, GridCell,
        GridColumn, GridKind, Half, ListBinding, ListColumn, ListKind as ListColumnKind, Page,
        TableEntry, TableGroup, ValueTable, WidgetKind,
    },
};
pub use komponist_plugin_contract::device_assets;
pub use komponist_plugin_contract::effect_meter;
pub use komponist_plugin_contract::native_layout::{
    Canvas, ChoiceGlyph, ControllerLabel, DataArray, DataFormat, DataMode, DataStyle, DisplayScale,
    DisplayUnit, FmCarrier, FmDiagram, Heading, Labels, LiveSource, Pad, PadNote, PadPresentation,
    ParameterDisplay, TrimUnit,
};
pub use komponist_plugin_contract::note_names::{self, NoteKind};

/// A static note on input port zero, for every MIDI channel.
pub struct NamedNote {
    /// MIDI key in 0..=127.
    pub key: u8,
    /// Sounding note or silent key switch.
    pub kind: NoteKind,
    /// Standard CLAP note name.
    pub name: &'static str,
    /// Optional German translation for komponist.
    pub german: Option<&'static str>,
}

pub use komponist_plugin_contract::sampler_ui;
pub use komponist_plugin_contract::signal_taps;

/// ID of the native device layout extension.
pub use komponist_plugin_contract::native_layout::EXTENSION_ID;
/// The largest compiled layout document, in bytes.
pub use komponist_plugin_contract::native_layout::MAX_BYTES as MAX_LAYOUT_BYTES;

const OK: u32 = 0;
const BUFFER_TOO_SMALL: u32 = 2;
const ERROR: u32 = 3;

#[repr(C)]
struct LayoutExtension {
    get_layout: unsafe extern "C" fn(*const clap_plugin, *mut u8, u32, *mut u32) -> u32,
}

/// A stable page key and its display labels.
pub struct PageLabels {
    /// Local, stable page key, independent of language.
    pub key: String,
    /// Page labels, including the default locale.
    pub labels: Labels,
}

/// A device core grid and its localized presentation. Cell parameters use nice-plug author IDs.
#[derive(Default)]
pub struct Panel {
    /// Flat table parameter to its bypass switch and the first menu entry's labels.
    pub row_bypasses: BTreeMap<ParamId, (ParamId, Labels)>,
    /// Page and cell indices of optional dropdowns whose two preceding knobs
    /// take the vacant space when the value variant is unbound.
    pub expand_knobs: BTreeSet<(usize, usize)>,
    /// Optional persistent enum in the card header and its display order.
    pub header_choice: Option<(ParamId, Vec<usize>)>,
    /// Slider selectors whose options are already available on a canvas.
    pub canvas_selectors: BTreeSet<ParamId>,
    /// Fallback locale for page and parameter labels.
    pub default_locale: String,
    /// Declared locales, including the configured default.
    pub locales: Vec<String>,
    /// The device core grid. A `CellParam::Choice`
    /// or `CellParam::Select` selects bindings for control and graph author-ID
    /// templates. Numeric selectors with the same key share their selection across
    /// pages.
    pub grid: DeviceLayout,
    /// Page labels in the same order as the pages of the grid.
    pub pages: Vec<PageLabels>,
    /// Optional translated labels keyed by nice-plug author parameter ID, or by the
    /// context key of a selector. A parameter's labels are its name in every view of the host:
    /// the card, the inspector, automation lanes, track macros and undo (#471).
    pub parameter_labels: BTreeMap<ParamId, Labels>,
    /// Shorter texts for the card only, keyed by author ID (#471): a cell shows them instead of
    /// the parameter's name where the cell's context names the rest („Resonanz“ under the filter
    /// curve, „Attack“ under the envelope dropdown). Where the parameters of a cell with variants
    /// have different card labels, each binding carries its own („Klick“ under an analog model,
    /// „Größe“ under an acoustic one); band controls share theirs. Every entry must be bound by a
    /// control.
    pub card_labels: BTreeMap<ParamId, Labels>,
    /// Labels for segments and dropdowns, keyed by author ID and ordered by the CLAP plain value.
    /// A selector uses its context key and option order. Each choice needs a label
    /// in the default locale.
    pub choice_labels: BTreeMap<ParamId, Vec<Labels>>,
    /// Translated headings of a dropdown selector's list, keyed by its context key, one per
    /// heading of its `CellParam::Choice`. Without an entry the headings of the grid stand
    /// in the default locale.
    pub option_heading_labels: BTreeMap<ParamId, Vec<Labels>>,
    /// Optional glyphs for the first choices on a parameter; the choice labels stay accessible.
    pub choice_glyphs: BTreeMap<ParamId, Vec<ChoiceGlyph>>,
    /// Optional localized names and descriptions shown in the device catalog.
    pub device_labels: Option<PluginLabels>,
    /// MIDI controllers advertised in the host's controller-lane selector.
    pub controllers: Vec<ControllerLabel>,
    /// Labels for every graph cell in the grid.
    pub graph_labels: BTreeMap<(usize, usize), GraphLabels>,
    /// Names of a following graph per option of its selector, by zero-based page and cell
    /// indices, instead of expanding `{selection}` in its [`GraphLabels::name`] („Op 2 ·
    /// Amplitude“, „Mod 3 · Envelope“).
    pub graph_variant_names: BTreeMap<(usize, usize), Vec<Labels>>,
    /// The metadata of every canvas cell, by zero-based page and cell indices.
    pub canvases: BTreeMap<(usize, usize), Canvas>,
    /// The rows of every [`WidgetKind::SliderList`] cell, by zero-based page and cell indices
    /// (#585).
    pub slider_lists: BTreeMap<(usize, usize), SliderList>,
    /// Option labels of a selector that follow another parameter (#585), keyed by the
    /// selector's context key: the parameter's author ID and one list of option labels per
    /// CLAP plain value from its minimum („Hammer, Zunge, Dämpfer“ for one model, „Hammer,
    /// Saite, Dämpfer“ for another).
    pub option_variants: BTreeMap<ParamId, (ParamId, Vec<Vec<Labels>>)>,
    /// Visible slider tab indices per step, keyed by selector.
    pub slider_tab_sets: BTreeMap<ParamId, (ParamId, Vec<Vec<usize>>)>,
    /// Signal tap keys for gain-reduction meter cells, by zero-based page and cell indices.
    pub reduction_taps: BTreeMap<(usize, usize), String>,
    /// Select pages from a pad grid instead of from the panel header.
    pub pad_bank: Option<PadBank>,
    /// Section labels keyed by zero-based page index.
    pub headings: BTreeMap<usize, Vec<Heading>>,
    /// Physical ranges and units keyed by author ID. The SDK exports entries bound by a cell.
    pub parameter_display: BTreeMap<ParamId, ParameterDisplay>,
    /// A knob's alternate parameter and the Boolean selecting it, keyed by the primary ID.
    pub parameter_alternates: BTreeMap<ParamId, (ParamId, ParamId)>,
    /// Optional full names for a selected band's compact choice labels.
    pub full_band_choice_labels: BTreeMap<ParamId, Vec<Labels>>,
    /// Device-data arrays and the translations of action menus.
    pub device_data: DeviceData,
    /// Parameters a dropdown's choice sets when the user picks it, keyed by the dropdown's author
    /// ID: one list per choice in CLAP plain-value order, each `(author ID, CLAP plain value)`.
    /// The host sets them in the same undo step and marks the choice while one differs.
    pub choice_settings: BTreeMap<ParamId, Vec<Vec<(ParamId, f64)>>>,
    /// Translated texts of the grid's value tables, keyed by table key (#462). Without an entry
    /// a table's texts of the grid stand in the default locale.
    pub table_labels: BTreeMap<String, TableLabels>,
    /// Translated texts of parameter lists, by zero-based page and cell indices (#462). Without
    /// an entry a list's texts of the grid stand in the default locale.
    pub list_labels: BTreeMap<(usize, usize), ListLabels>,
    /// Translated texts of parameter grids, by zero-based page and cell indices (#460). Without
    /// an entry a grid's texts stand in the default locale.
    pub grid_labels: BTreeMap<(usize, usize), GridLabels>,
    /// Parameter groups (#579): parts the host loads and saves on their own, each with a part
    /// menu on its page. Groups are disjoint, and a page offers at most one.
    pub param_groups: Vec<ParamGroup>,
    /// Factory presets of the groups, in menu order.
    pub group_presets: Vec<GroupPreset>,
}

impl Panel {
    /// Author IDs edited by slider rows attached to the grid, across all sections and options.
    pub fn slider_row_parameters(&self) -> impl Iterator<Item = &ParamId> + '_ {
        self.slider_lists
            .iter()
            .filter(|&(&(page, cell), _)| {
                self.grid
                    .pages
                    .get(page)
                    .and_then(|page| page.cells.get(cell))
                    .is_some_and(|cell| cell.widget == WidgetKind::SliderList)
            })
            .flat_map(|(_, list)| list.sections.iter().flatten())
            .flat_map(|section| section.rows.iter().map(|row| &row.param))
    }
}

/// A parameter group (#579): parameters a user loads and saves together as a part, by
/// nice-plug author IDs.
#[derive(Clone, Debug, PartialEq)]
pub struct ParamGroup {
    /// Stable key, independent of language (`[a-z][a-z0-9_-]{0,31}`); user part files store it.
    pub key: String,
    /// The localized name, including the default locale.
    pub name: Labels,
    /// The author IDs of the group's parameters.
    pub params: Vec<ParamId>,
    /// The zero-based page that offers the group's part menu; `None` for no menu.
    pub page: Option<usize>,
}

/// A factory preset of a [`ParamGroup`]: loading it sets every parameter of the group, the listed
/// ones to their values and the others to their defaults.
#[derive(Clone, Debug, PartialEq)]
pub struct GroupPreset {
    /// The key of its group.
    pub group: String,
    /// The localized name, including the default locale (preset names are usually the same in
    /// every language).
    pub name: Labels,
    /// `(author ID, CLAP plain value)` of parameters of the group.
    pub values: Vec<(ParamId, f64)>,
}

/// The rows of a slider list (#585), as [`native_layout::SliderList`] with author IDs.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SliderList {
    /// The context key of the selector whose options switch the sections, if any.
    pub follows: Option<&'static str>,
    /// The list's own selector, drawn as tabs above the sections, instead of `follows`.
    pub tabs: Option<SliderTabs>,
    /// One list of sections per option of that selector, else exactly one.
    pub sections: Vec<Vec<SliderSection>>,
    /// The rows a section is divided into at least.
    pub min_rows: u8,
}

/// The selector a [`SliderList`] draws as tabs: its context key, its accessible name and one
/// label per option. [`Panel::option_variants`] may let the labels follow a parameter.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SliderTabs {
    /// The selection's context key, which canvas targets and conditions name too.
    pub key: &'static str,
    /// The accessible name of the selection.
    pub labels: Labels,
    /// One label per tab, in option order.
    pub options: Vec<Labels>,
}

/// A section of a [`SliderList`]: an optional header and its rows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SliderSection {
    /// Override the page's part menu while this section is selected.
    pub part: Option<&'static str>,
    /// The header above the rows; none for a section without one.
    pub labels: Option<Labels>,
    /// The sliders, top to bottom.
    pub rows: Vec<SliderRow>,
}

/// A slider of a [`SliderSection`].
#[derive(Clone, Debug, PartialEq)]
pub struct SliderRow {
    /// The continuous or stepped parameter the slider edits, by author ID.
    pub param: ParamId,
    /// The parameter's name; without it the panel's `parameter_labels` name it.
    pub labels: Option<Labels>,
    /// Short text for the card, independent of the full parameter name.
    pub card_labels: Option<Labels>,
    /// The row shows only while this parameter (author ID) has a CLAP plain value in the range.
    /// Use equal bounds to show a row for one value of a stepped model parameter.
    pub shown_when: Option<(ParamId, f64, f64)>,
}

impl SliderRow {
    /// A slider for `param` under its own name, always shown.
    pub fn new(param: impl Into<String>) -> Self {
        Self {
            param: ParamId::new(param.into()),
            labels: None,
            card_labels: None,
            shown_when: None,
        }
    }
}

/// The translated texts of a [`GridBinding`], in its order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GridLabels {
    /// The title, with `{0}` for the title parameter's value text.
    pub label: Labels,
    /// The name of each row.
    pub rows: Vec<Labels>,
    /// The title of each column.
    pub columns: Vec<Labels>,
    /// The name of each column, where it has one.
    pub column_names: Vec<Option<Labels>>,
    /// The localized cell name template of each kind, also used to name its parameters.
    pub kinds: Vec<Labels>,
    /// The mark of each kind, where it has one.
    pub marks: Vec<Option<Labels>>,
}

/// The translated texts of a [`ValueTable`], in its order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TableLabels {
    /// The full text of each entry.
    pub entries: Vec<Labels>,
    /// The menu text of each entry, where it has one.
    pub menu_entries: Vec<Option<Labels>>,
    /// The name of each group.
    pub groups: Vec<Labels>,
    /// The prefix of each group, where it has one.
    pub prefixes: Vec<Option<Labels>>,
}

/// The translated texts of a [`ListBinding`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ListLabels {
    /// The list title.
    pub label: Labels,
    /// The name of a row, with `{n}` for its number.
    pub row_label: Labels,
    /// What a screen reader says about a filled row, see [`ListBinding::row_text`].
    pub row_text: Option<Labels>,
    /// One title per column, also used with the numbered row name for parameter names.
    pub columns: Vec<Labels>,
}

/// The device-data declarations of a panel. The values come through the device-data extension.
#[derive(Default)]
pub struct DeviceData {
    /// The arrays, in the order of the extension's snapshot. A graph binds one by key through
    /// [`GraphBinding::data`]; a key template such as `seq.{seq_view}` follows a selector.
    pub arrays: Vec<DataArray>,
    /// Translated labels of the entries of `CellParam::Actions` menus, keyed by action ID. An
    /// entry without one uses its label from the grid in the default locale. The menu's own
    /// name is looked up in [`Panel::parameter_labels`] under its key.
    pub action_labels: BTreeMap<u32, Labels>,
}

/// Localized presentation alongside the standard CLAP descriptor.
pub struct PluginLabels {
    /// Device names with an entry for the panel's default locale.
    pub names: Labels,
    /// Optional descriptions. Include the default locale when provided.
    pub descriptions: Labels,
}

/// Localized labels required for each graph in a panel.
pub struct GraphLabels {
    /// Accessible name and default visible title, including the default locale.
    /// The SDK expands `{selection}` to the localized option for a following graph.
    pub name: Labels,
    /// Accessible description, including the default locale.
    pub description: Labels,
    /// Omit the painted title while retaining the accessible name.
    pub hide_title: bool,
    /// Optional graph layer role to named signal tap.
    pub signal_taps: BTreeMap<String, String>,
    /// Optional host-managed audio file slot for a waveform graph.
    pub asset_slot: Option<u32>,
    /// Show the asset slot's waveform marker list when its extension is available.
    pub waveform_markers: bool,
    /// Draw the host's file and viewport controls for the waveform asset slot.
    pub waveform_toolbar: bool,
    /// Fixed direction and fade controls replaced while the waveform edits individual slices.
    pub waveform_slice_controls: Option<[ParamId; 3]>,
    /// Optional parameter containing the MIDI note for waveform audition.
    pub audition_note: Option<ParamId>,
    /// Optional waveform trim units. The default is milliseconds.
    pub trim_unit: Option<TrimUnit>,
    /// Parameters whose current value texts the host appends to the painted title, at most
    /// two („Welle · Puls“).
    pub title_params: Vec<ParamId>,
}

/// A pad-selected panel. Each pad corresponds to a page in the same order, behind the overview
/// page when there is one.
pub struct PadBank {
    /// Pad notes, articulations, names and asset bindings.
    pub pads: Vec<Pad>,
    /// A pad grid on every page, or tabs in the card header.
    pub presentation: PadPresentation,
    /// One leading page that belongs to no pad.
    pub overview: bool,
    /// Named pad-activity stream.
    pub activity_tap: Option<String>,
    /// Nice-plug author ID of the optional follow-input toggle.
    pub follow_param: Option<ParamId>,
}

/// A nice-plug plugin supplying an immutable native layout.
pub trait NativeClapLayout: ClapPlugin {
    /// Returns the panel definition. Each call must produce the same panel for a plugin type.
    /// The host invokes this on its control thread after successful CLAP initialization.
    fn panel() -> Panel;
}

/// The layout could not be represented as native metadata.
#[derive(Debug)]
pub struct LayoutError(String);

impl fmt::Display for LayoutError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for LayoutError {}

fn error(message: impl Into<String>) -> LayoutError {
    LayoutError(message.into())
}

/// Recognizes the native layout ID and supplies the table for `P`.
///
/// Call this from `ClapPlugin::clap_custom_extension`. Standard extensions still come
/// from the nice-plug wrapper.
pub fn extension<P: NativeClapLayout>(id: &CStr) -> *const c_void {
    if id != EXTENSION_ID {
        return ptr::null();
    }
    let table: &'static LayoutExtension = &LayoutExtension {
        get_layout: get_layout::<P>,
    };
    ptr::from_ref(table).cast()
}

/// Advertises the public sidechain fallback to the main input.
///
/// `AUX_CONFIGURATION_ID` is the standard CLAP audio ports config with a main stereo input
/// and an auxiliary sidechain. Pass `u32::MAX` if the default configuration already has one.
/// Ordinary hosts can still use the standard audio ports config extension.
pub fn sidechain_fallback_to_main<const AUX_CONFIGURATION_ID: u32>(id: &CStr) -> *const c_void {
    use komponist_plugin_contract::sidechain_fallback::{
        EXTENSION_ID, MAIN_INPUT, SidechainFallback,
    };

    if id != EXTENSION_ID {
        return ptr::null();
    }
    let table: &'static SidechainFallback = &SidechainFallback {
        mode: MAIN_INPUT,
        auxiliary_config_id: AUX_CONFIGURATION_ID,
    };
    ptr::from_ref(table).cast()
}

/// Compiles a panel to bounded UTF-8 JSON. Call on the CLAP main thread.
///
/// # Safety
///
/// `plugin` must point to a live, successfully initialized instance of the nice-plug wrapper
/// for `P`, with its standard CLAP parameter extension available.
pub unsafe fn compile<P: ClapPlugin>(
    plugin: *const clap_plugin,
    panel: &Panel,
) -> Result<Vec<u8>, LayoutError> {
    if panel.grid.pages.len() != panel.pages.len() {
        return Err(error("every grid page needs a key and localized labels"));
    }
    // SAFETY: The caller supplies the initialized wrapper instance on its control thread.
    let inventory = unsafe { inventory(plugin)? };
    let mut resolved = BTreeMap::new();
    let mut resolve_id = |id: &ParamId| -> Result<u32, LayoutError> {
        if let Some(wire_id) = resolved.get(id) {
            return Ok(*wire_id);
        }
        // SAFETY: The caller supplies this exact Wrapper<P> instance.
        let wire_id = unsafe { Wrapper::<P>::custom_extension_param_id(plugin, id.as_str()) }
            .ok_or_else(|| error(format!("unknown or ambiguous author ID {id}")))?;
        resolved.insert(id.clone(), wire_id);
        Ok(wire_id)
    };
    let mut pages = Vec::new();
    // The author IDs whose card labels a cell shows.
    let mut carded = BTreeSet::new();
    let mut conditional_controls = false;
    let mut eq_band_controls = false;
    let mut cell_selections = false;
    let mut panel_selections = false;
    let mut action_menus = false;
    let mut param_lists = false;
    let mut param_grids = false;
    let mut slider_lists = false;
    let mut tab_sets = false;
    let mut option_variants = false;
    // A numeric selection on several pages is shared across them, and so is any selection a
    // parameter grid's rows select (a numeric one or a named `Choice`).
    let mut numeric_selectors: BTreeMap<&str, usize> = BTreeMap::new();
    let mut grid_selections = BTreeSet::new();
    for cell in panel.grid.pages.iter().flat_map(|page| &page.cells) {
        match &cell.param {
            CellParam::Select { key, .. } => *numeric_selectors.entry(key).or_default() += 1,
            CellParam::Grid(GridBinding {
                select: Some(key), ..
            }) => {
                grid_selections.insert(key.as_str());
            }
            _ => {}
        }
    }
    let mut context = ParamContext::new().with(BAND, 1);
    for (page_index, (page, text)) in panel.grid.pages.iter().zip(&panel.pages).enumerate() {
        let selectors: BTreeMap<_, _> = page
            .cells
            .iter()
            .filter_map(|cell| selector_options(&cell.param))
            .collect();
        for (key, options) in &selectors {
            if let Some((value, _)) = options.first() {
                context.set(key, value);
            }
        }
        let mut cells = Vec::new();
        let bands = page.cells.iter().find_map(|cell| match &cell.param {
            CellParam::Graph(GraphBinding {
                config: GraphConfig::Eq { bands },
                select: Some(BAND),
                ..
            }) => Some(*bands),
            _ => None,
        });
        for (cell_index, cell) in page.cells.iter().enumerate() {
            let index = (page_index, cell_index);
            if cell.widget == WidgetKind::PadGrid {
                if panel.pad_bank.as_ref().is_none()
                    || cell.half.is_some()
                    || cell.carrier.is_some()
                    || cell.disabled_by.is_some()
                    || cell.enabled_when.is_some()
                    || cell.param != CellParam::None
                {
                    return Err(error(
                        "a pad grid requires a pad bank and an unbound full cell",
                    ));
                }
                cells.push(json!({
                    "widget": "pad_grid", "col": cell.col, "row": cell.row,
                    "cols": cell.cols, "rows": cell.rows,
                }));
                continue;
            }
            if cell.widget == WidgetKind::MeterGr {
                let reduction_tap = panel
                    .reduction_taps
                    .get(&index)
                    .ok_or_else(|| error("missing gain-reduction meter tap"))?;
                if cell.half.is_some()
                    || cell.carrier.is_some()
                    || cell.disabled_by.is_some()
                    || cell.enabled_when.is_some()
                    || cell.param != CellParam::None
                {
                    return Err(error(
                        "a gain-reduction meter needs a full cell without parameter bindings",
                    ));
                }
                cells.push(json!({
                    "widget": "meter_gr", "col": cell.col, "row": cell.row,
                    "cols": cell.cols, "rows": cell.rows, "reduction_tap": reduction_tap,
                }));
                continue;
            }
            if cell.widget == WidgetKind::Canvas {
                let canvas = panel
                    .canvases
                    .get(&index)
                    .ok_or_else(|| error("missing canvas metadata"))?;
                if cell.half.is_some()
                    || cell.carrier.is_some()
                    || cell.disabled_by.is_some()
                    || cell.enabled_when.is_some()
                    || cell.param != CellParam::None
                {
                    return Err(error(
                        "a canvas needs a full cell without parameter bindings",
                    ));
                }
                cells.push(json!({
                    "widget": "canvas", "col": cell.col, "row": cell.row,
                    "cols": cell.cols, "rows": cell.rows, "canvas": canvas,
                }));
                continue;
            }
            if cell.widget == WidgetKind::SliderList {
                let list = panel
                    .slider_lists
                    .get(&index)
                    .ok_or_else(|| error("missing slider list rows"))?;
                if cell.half.is_some()
                    || cell.carrier.is_some()
                    || cell.disabled_by.is_some()
                    || cell.enabled_when.is_some()
                    || cell.param != CellParam::None
                {
                    return Err(error(
                        "a slider list needs a full cell without parameter bindings",
                    ));
                }
                let mut sections = Vec::new();
                for option in &list.sections {
                    let mut compiled = Vec::new();
                    for section in option {
                        let mut rows = Vec::new();
                        for row in &section.rows {
                            let mut value = json!({"param_id": resolve_id(&row.param)?});
                            if let Some((switch, labels)) = panel.row_bypasses.get(&row.param) {
                                value["bypass"] = json!({
                                    "param_id": resolve_id(switch)?, "labels": compact(labels.clone(), panel)
                                });
                            }
                            // The row names its parameter in every view, as a control does.
                            if let Some(labels) = row
                                .labels
                                .as_ref()
                                .or_else(|| panel.parameter_labels.get(&row.param))
                            {
                                value["labels"] = json!(compact(labels.clone(), panel));
                            }
                            if let Some(labels) = &row.card_labels {
                                value["card_labels"] = json!(compact(labels.clone(), panel));
                            }
                            if let Some((driver, min, max)) = &row.shown_when {
                                value["shown_when"] = json!({
                                    "param_id": resolve_id(driver)?, "min": min, "max": max,
                                });
                            }
                            rows.push(value);
                        }
                        let mut value = json!({"rows": rows});
                        if let Some(key) = section.part {
                            value["part"] = json!(key);
                        }
                        if let Some(labels) = &section.labels {
                            value["labels"] = json!(labels);
                        }
                        compiled.push(value);
                    }
                    sections.push(compiled);
                }
                let mut wire_cell = json!({
                    "widget": "slider_list", "col": cell.col, "row": cell.row,
                    "cols": cell.cols, "rows": cell.rows,
                    "slider_list": {"sections": sections, "min_rows": list.min_rows.max(1)},
                });
                if let Some(follows) = list.follows {
                    wire_cell["follows"] = json!(follows);
                    cell_selections = true;
                }
                if let Some(tabs) = &list.tabs {
                    if panel.canvas_selectors.contains(&ParamId::new(tabs.key)) {
                        wire_cell["slider_list"]["canvas_navigation"] = json!(true);
                    }
                    let mut selector =
                        json!({"key": tabs.key, "labels": tabs.labels, "options": tabs.options});
                    if let Some((driver, variants)) =
                        panel.option_variants.get(&ParamId::new(tabs.key))
                    {
                        if variants
                            .iter()
                            .any(|labels| labels.len() != tabs.options.len())
                        {
                            return Err(error("option variants must match the selector's options"));
                        }
                        selector["option_variants"] =
                            json!({"param_id": resolve_id(driver)?, "variants": variants});
                        option_variants = true;
                    }
                    if let Some((driver, variants)) =
                        panel.slider_tab_sets.get(&ParamId::new(tabs.key))
                    {
                        tab_sets = true;
                        wire_cell["slider_list"]["tab_sets"] =
                            json!({"param_id": resolve_id(driver)?, "variants": variants});
                    }
                    wire_cell["selector"] = selector;
                    cell_selections = true;
                    panel_selections |= tabs.options.len() > 4;
                }
                cells.push(wire_cell);
                slider_lists = true;
                continue;
            }
            if let CellParam::Graph(binding) = &cell.param {
                let labels = panel
                    .graph_labels
                    .get(&index)
                    .ok_or_else(|| error("missing graph labels"))?;
                let selector = selector_for(
                    binding
                        .bind
                        .iter()
                        .chain(&binding.data)
                        .map(|(_, id)| id.as_str()),
                    &selectors,
                )?;
                let choice_labels =
                    selector.and_then(|(key, _)| panel.choice_labels.get(&ParamId::new(key)));
                cells.push(compile_graph(
                    cell,
                    binding,
                    labels,
                    selector,
                    choice_labels.map(Vec::as_slice),
                    panel.graph_variant_names.get(&index).map(Vec::as_slice),
                    &mut resolve_id,
                )?);
                // An EQ's spectrum switch belongs to the EQ band controls; a filter's does not.
                eq_band_controls |= binding.select.is_some()
                    || matches!(binding.config, GraphConfig::Eq { .. })
                        && binding
                            .bind
                            .iter()
                            .any(|(slot, _)| slot == "spectrum_enabled");
                continue;
            }
            if let CellParam::Actions {
                key,
                label,
                follows,
                lists,
            } = &cell.param
            {
                let mut menu =
                    compile_action_menu(cell, panel, (key, label), *follows, lists, &selectors)?;
                if let Some(condition) = &cell.enabled_when {
                    menu["enabled_when"] = json!({
                        "param_id": resolve_id(&condition.param)?,
                        "min": condition.min,
                        "max": condition.max,
                    });
                    conditional_controls = true;
                }
                cells.push(menu);
                action_menus = true;
                cell_selections |= follows.is_some();
                continue;
            }
            if let Some((key, options)) = selector_options(&cell.param) {
                if cell.carrier.is_some()
                    || cell.disabled_by.is_some()
                    || cell.enabled_when.is_some()
                {
                    return Err(error("native selectors require an unbound cell"));
                }
                let widget = match (cell.widget, cell.half) {
                    (WidgetKind::Segment, Some(_)) => "selector",
                    (WidgetKind::Dropdown, Some(_))
                        if matches!(cell.param, CellParam::Choice { .. }) =>
                    {
                        "dropdown_selector"
                    }
                    (WidgetKind::ColumnSelect, None)
                        if matches!(cell.param, CellParam::Select { .. }) =>
                    {
                        "column_selector"
                    }
                    _ => return Err(error("invalid native selector geometry")),
                };
                let default_label = match &cell.param {
                    CellParam::Choice { label, .. } => *label,
                    _ => key,
                };
                let id = ParamId::new(key);
                let localized = |text: &str| {
                    [(panel.default_locale.clone(), text.to_owned())]
                        .into_iter()
                        .collect::<Labels>()
                };
                let title = panel
                    .parameter_labels
                    .get(&id)
                    .cloned()
                    .unwrap_or_else(|| localized(default_label));
                let names =
                    panel.choice_labels.get(&id).cloned().unwrap_or_else(|| {
                        options.iter().map(|(_, name)| localized(name)).collect()
                    });
                if names.len() != options.len() {
                    return Err(error("selector labels must match its options"));
                }
                let mut selector = json!({"key": key, "labels": title, "options": names});
                let shared = grid_selections.contains(key)
                    || matches!(cell.param, CellParam::Select { .. })
                        && numeric_selectors.get(key).is_some_and(|count| *count > 1);
                if shared {
                    selector["shared"] = json!(true);
                }
                let (headings, mirrors) = match &cell.param {
                    CellParam::Choice {
                        headings, mirrors, ..
                    } => (headings.as_slice(), *mirrors),
                    _ => (&[][..], None),
                };
                if !headings.is_empty() {
                    let translated = panel.option_heading_labels.get(&id);
                    if translated.is_some_and(|labels| labels.len() != headings.len()) {
                        return Err(error("heading labels must match the selector's headings"));
                    }
                    let headings: Vec<_> = headings
                        .iter()
                        .enumerate()
                        .map(|(index, (before, text))| {
                            let labels = translated
                                .and_then(|labels| labels.get(index).cloned())
                                .unwrap_or_else(|| localized(text));
                            json!({"before": before, "labels": labels})
                        })
                        .collect();
                    selector["option_headings"] = json!(headings);
                }
                if let Some(linked) = mirrors {
                    selector["linked"] = json!(linked);
                }
                if let Some((driver, variants)) = panel.option_variants.get(&id) {
                    if variants.iter().any(|labels| labels.len() != options.len()) {
                        return Err(error("option variants must match the selector's options"));
                    }
                    selector["option_variants"] =
                        json!({"param_id": resolve_id(driver)?, "variants": variants});
                    option_variants = true;
                }
                let mut wire_cell = json!({
                    "widget": widget, "col": cell.col, "row": cell.row,
                    "cols": cell.cols, "rows": cell.rows, "selector": selector,
                });
                if let Some(half) = cell.half {
                    wire_cell["half"] = json!(match half {
                        Half::Top => "top",
                        Half::Bottom => "bottom",
                    });
                }
                cells.push(wire_cell);
                cell_selections = true;
                panel_selections |=
                    shared || options.len() > 4 || mirrors.is_some() || widget == "column_selector";
                continue;
            }
            if let CellParam::PerOption { follows, ids } = &cell.param {
                let options = selectors
                    .get(follows)
                    .ok_or_else(|| error(format!("cell follows unknown selector {follows}")))?;
                if cell.carrier.is_some() || cell.disabled_by.is_some() {
                    return Err(error("a per-option control has no fixed bindings"));
                }
                let variants = options
                    .iter()
                    .map(
                        |(value, _)| match ids.iter().find(|(option, _)| option == value) {
                            Some((_, Some(id))) => compile_control_binding(
                                id,
                                cell.widget,
                                panel,
                                None,
                                &inventory,
                                &mut resolve_id,
                            )
                            .map(Value::Object),
                            Some((_, None)) => Ok(Value::Null),
                            None => Err(error(format!("no binding for option {value}"))),
                        },
                    )
                    .collect::<Result<Vec<_>, LayoutError>>()?;
                if variants.iter().all(Value::is_null) {
                    return Err(error("a per-option control needs one parameter"));
                }
                let mut wire_cell = json!({
                    "widget": widget_name(cell.widget)?,
                    "col": cell.col, "row": cell.row, "cols": cell.cols, "rows": cell.rows,
                    "follows": follows, "variants": variants,
                });
                card_labels(
                    &mut wire_cell,
                    panel,
                    ids.iter().filter_map(|(_, id)| id.clone()),
                    &mut resolve_id,
                    &mut carded,
                )?;
                if let Some(half) = cell.half {
                    wire_cell["half"] = json!(match half {
                        Half::Top => "top",
                        Half::Bottom => "bottom",
                    });
                }
                if let Some(condition) = &cell.enabled_when {
                    wire_cell["enabled_when"] = json!({
                        "param_id": resolve_id(&condition.param)?,
                        "min": condition.min,
                        "max": condition.max,
                    });
                    conditional_controls = true;
                }
                cells.push(wire_cell);
                cell_selections = true;
                continue;
            }
            if let CellParam::PerValue { follows, ids } = &cell.param {
                if cell.carrier.is_some() || cell.disabled_by.is_some() {
                    return Err(error("a per-value control has no fixed bindings"));
                }
                let selector = selector_for(
                    std::iter::once(follows)
                        .chain(ids.iter().flatten())
                        .map(String::as_str),
                    &selectors,
                )?;
                // One entry per option of the selection the templates follow, else one.
                let contexts: Vec<_> = match selector {
                    Some((key, options)) => options
                        .iter()
                        .map(|(value, _)| ParamContext::new().with(key, value))
                        .collect(),
                    None => vec![ParamContext::new()],
                };
                let mut entries = Vec::new();
                let mut bound = Vec::new();
                for context in &contexts {
                    let id_of = |template: &str| {
                        resolve(template, context).map_err(|failure| error(failure.to_string()))
                    };
                    let driver = resolve_id(&id_of(follows)?)?;
                    let mut variants = Vec::new();
                    for id in ids {
                        variants.push(match id {
                            Some(template) => {
                                let id = id_of(template)?;
                                let binding = compile_control_binding(
                                    &id,
                                    cell.widget,
                                    panel,
                                    None,
                                    &inventory,
                                    &mut resolve_id,
                                )?;
                                bound.push(id);
                                Value::Object(binding)
                            }
                            None => Value::Null,
                        });
                    }
                    entries.push(json!({"param_id": driver, "variants": variants}));
                }
                let mut wire_cell = json!({
                    "widget": widget_name(cell.widget)?,
                    "col": cell.col, "row": cell.row, "cols": cell.cols, "rows": cell.rows,
                    "value_variants": entries,
                });
                if panel.expand_knobs.contains(&(page_index, cell_index)) {
                    wire_cell["expand_knobs"] = json!(true);
                }
                card_labels(&mut wire_cell, panel, bound, &mut resolve_id, &mut carded)?;
                if let Some((key, _)) = selector {
                    wire_cell["follows"] = json!(key);
                    cell_selections = true;
                }
                if let Some(half) = cell.half {
                    wire_cell["half"] = json!(match half {
                        Half::Top => "top",
                        Half::Bottom => "bottom",
                    });
                }
                if let Some(condition) = &cell.enabled_when {
                    wire_cell["enabled_when"] = json!({
                        "param_id": resolve_id(&condition.param)?,
                        "min": condition.min,
                        "max": condition.max,
                    });
                }
                cells.push(wire_cell);
                conditional_controls = true;
                continue;
            }
            if let CellParam::List(list) = &cell.param {
                if cell.widget != WidgetKind::ParamList
                    || cell.half.is_some()
                    || cell.carrier.is_some()
                    || cell.disabled_by.is_some()
                    || cell.enabled_when.is_some()
                {
                    return Err(error("a parameter list needs an unconditional full cell"));
                }
                let mut rows = Vec::new();
                for row in &list.rows {
                    let mut ids = Vec::new();
                    for id in row {
                        ids.push(resolve_id(id)?);
                    }
                    rows.push(ids);
                }
                let mut list = compile_list(list, panel.list_labels.get(&index), panel)?;
                list["rows"] = json!(rows);
                cells.push(json!({
                    "widget": "param_list", "col": cell.col, "row": cell.row,
                    "cols": cell.cols, "rows": cell.rows, "param_list": list,
                }));
                param_lists = true;
                continue;
            }
            if let CellParam::Grid(grid) = &cell.param {
                if cell.widget != WidgetKind::ParamGrid
                    || cell.half.is_some()
                    || cell.carrier.is_some()
                    || cell.disabled_by.is_some()
                    || cell.enabled_when.is_some()
                {
                    return Err(error("a parameter grid needs an unconditional full cell"));
                }
                let mut rows = Vec::new();
                for row in &grid.cells {
                    let mut ids = Vec::new();
                    for cell in row {
                        ids.push(match cell {
                            Some(cell) => json!([resolve_id(&cell.param)?, cell.kind]),
                            None => Value::Null,
                        });
                    }
                    rows.push(ids);
                }
                let mut wire = compile_grid(grid, panel.grid_labels.get(&index), panel)?;
                wire["cells"] = json!(rows);
                if let Some(id) = &grid.title_param {
                    wire["title_param"] = json!(resolve_id(id)?);
                }
                cells.push(json!({
                    "widget": "param_grid", "col": cell.col, "row": cell.row,
                    "cols": cell.cols, "rows": cell.rows, "param_grid": wire,
                }));
                param_grids = true;
                continue;
            }
            let widget = widget_name(cell.widget)?;
            let mut wire_cell = json!({
                "widget": widget,
                "col": cell.col,
                "row": cell.row,
                "cols": cell.cols,
                "rows": cell.rows,
            });
            if let Some(driver) = &cell.disabled_by {
                wire_cell["disabled_by"] = json!(resolve_id(driver)?);
                conditional_controls = true;
            }
            if let Some(condition) = &cell.enabled_when {
                wire_cell["enabled_when"] = json!({
                    "param_id": resolve_id(&condition.param)?,
                    "min": condition.min,
                    "max": condition.max,
                });
                conditional_controls = true;
            }
            if let Some(half) = cell.half {
                wire_cell["half"] = Value::from(match half {
                    Half::Top => "top",
                    Half::Bottom => "bottom",
                });
            }
            let mut bound = Vec::new();
            let mut binding = |id: &ParamId, full: Option<&[Labels]>| {
                compile_control_binding(id, cell.widget, panel, full, &inventory, &mut resolve_id)
            };
            let selector = match &cell.param {
                CellParam::Template(template) => selector_for([template.as_str()], &selectors)?,
                _ => None,
            };
            if let (CellParam::Template(template), Some((key, options))) = (&cell.param, selector)
                && cell.carrier.is_none()
                && cell.disabled_by.is_none()
            {
                let variants = options
                    .iter()
                    .map(|(value, _)| {
                        let id = resolve(template, &ParamContext::new().with(key, value))
                            .map_err(|failure| error(failure.to_string()))?;
                        bound.push(id.clone());
                        binding(&id, None).map(Value::Object)
                    })
                    .collect::<Result<Vec<_>, LayoutError>>()?;
                wire_cell["follows"] = json!(key);
                wire_cell["variants"] = json!(variants);
            } else if let CellParam::Template(template) = &cell.param
                && let Some(bands) = bands.filter(|count| (1..=8).contains(count))
                && cell.carrier.is_none()
                && cell.disabled_by.is_none()
            {
                let controls = (1..=bands)
                    .map(|band| {
                        let id = resolve(template, &ParamContext::new().with(BAND, band))
                            .map_err(|failure| error(failure.to_string()))?;
                        let full = panel.full_band_choice_labels.get(&id).map(Vec::as_slice);
                        bound.push(id.clone());
                        binding(&id, full).map(Value::Object)
                    })
                    .collect::<Result<Vec<_>, LayoutError>>()?;
                wire_cell["band_controls"] = Value::Array(controls);
            } else {
                let id = fixed_binding(cell)?;
                bound.push(id.clone());
                wire_cell
                    .as_object_mut()
                    .expect("cell object")
                    .extend(binding(id, None)?);
            }
            card_labels(&mut wire_cell, panel, bound, &mut resolve_id, &mut carded)?;
            cells.push(wire_cell);
        }
        let mut wire_page = json!({
            "key": text.key,
            "labels": text.labels,
            "columns": page.cols,
            "cells": cells,
        });
        if !page.dividers.is_empty() {
            wire_page["dividers"] = json!(page.dividers);
        }
        if let Some(headings) = panel.headings.get(&page_index) {
            wire_page["headings"] = json!(headings);
        }
        pages.push(wire_page);
    }
    if let Some(id) = panel.card_labels.keys().find(|id| !carded.contains(*id)) {
        return Err(error(format!("card labels of {id} without a control")));
    }
    let mut value_tables = serde_json::Map::new();
    let mut parameter_value_tables = BTreeMap::new();
    for table in &panel.grid.value_tables {
        value_tables.insert(
            table.key.clone(),
            compile_table(table, panel.table_labels.get(&table.key), panel)?,
        );
        for id in &table.params {
            parameter_value_tables.insert(resolve_id(id)?, table.key.clone());
        }
    }
    let mut parameter_alternates = BTreeMap::new();
    for (param, (alternate, when)) in &panel.parameter_alternates {
        let primary = resolve_id(param)?;
        let when = resolve_id(when)?;
        let widget = if panel.choice_labels.contains_key(alternate) {
            WidgetKind::Segment
        } else {
            WidgetKind::Knob
        };
        let mut binding =
            compile_control_binding(alternate, widget, panel, None, &inventory, &mut resolve_id)?;
        binding.insert("when".into(), json!(when));
        parameter_alternates.insert(primary, binding);
    }
    let mut param_groups = Vec::new();
    for group in &panel.param_groups {
        let params = group
            .params
            .iter()
            .map(&mut resolve_id)
            .collect::<Result<Vec<_>, _>>()?;
        let mut value = json!({"key": group.key, "name": group.name, "params": params});
        if let Some(page) = group.page {
            value["page"] = json!(page);
        }
        param_groups.push(value);
    }
    let mut group_presets = Vec::new();
    for preset in &panel.group_presets {
        let values = preset
            .values
            .iter()
            .map(|(id, value)| Ok(json!({"param_id": resolve_id(id)?, "value": value})))
            .collect::<Result<Vec<_>, LayoutError>>()?;
        let mut value = json!({"group": preset.group, "name": preset.name});
        if !values.is_empty() {
            value["values"] = Value::Array(values);
        }
        group_presets.push(value);
    }
    if param_groups.is_empty() && !group_presets.is_empty() {
        return Err(error("group presets need parameter groups"));
    }
    let header = if let Some((id, order)) = &panel.header_choice {
        let options = panel
            .choice_labels
            .get(id)
            .ok_or_else(|| error("missing header choices"))?;
        let labels = panel
            .parameter_labels
            .get(id)
            .ok_or_else(|| error("missing header label"))?;
        Some(json!({"param_id":resolve_id(id)?, "order":order, "labels":labels,"options":options}))
    } else {
        None
    };
    let parameter_display = panel
        .parameter_display
        .iter()
        .filter_map(|(id, display)| Some((*resolved.get(id)?, display)))
        .collect::<BTreeMap<_, _>>();
    let pad_bank = panel.pad_bank.as_ref();
    if let Some(failure) = validate_with_page_limit(
        &panel.grid,
        PageLimit::for_layout(pad_bank.is_some()),
        &context,
        &|id| resolved.contains_key(id),
    )
    .into_iter()
    .next()
    {
        return Err(error(failure.to_string()));
    }
    let mut document = json!({
        "default_locale": panel.default_locale,
        "locales": panel.locales,
        "pages": pages,
    });
    let mut capabilities = Vec::new();
    if let Some(header) = header {
        document["header_choice"] = header;
        capabilities.push(CAP_HEADER_CHOICE);
    }
    if !panel.device_data.arrays.is_empty() {
        document["device_data"] = json!(panel.device_data.arrays);
    }
    if action_menus || !panel.device_data.arrays.is_empty() {
        capabilities.push(CAP_DEVICE_DATA);
    }
    if eq_band_controls {
        capabilities.push(CAP_EQ_BAND_CONTROLS);
    }
    if cell_selections {
        capabilities.push(CAP_CELL_SELECTIONS);
    }
    if panel_selections {
        capabilities.push(CAP_PANEL_SELECTIONS);
    }
    if panel
        .canvases
        .values()
        .any(|canvas| canvas.fm_topology.is_some())
    {
        capabilities.push(CAP_FM_TOPOLOGY);
    }
    if conditional_controls || !parameter_alternates.is_empty() {
        capabilities.push(CAP_CONDITIONAL_CONTROLS);
    }
    if !parameter_alternates.is_empty() {
        document["parameter_alternates"] = json!(parameter_alternates);
    }
    if !value_tables.is_empty() {
        capabilities.push(CAP_VALUE_TABLES);
        document["value_tables"] = Value::Object(value_tables);
        document["parameter_value_tables"] = json!(parameter_value_tables);
    }
    if param_lists {
        capabilities.push(CAP_PARAM_LISTS);
    }
    if param_grids {
        capabilities.push(CAP_PARAM_GRIDS);
    }
    if tab_sets {
        capabilities.push(CAP_SLIDER_TAB_SETS);
    }
    if slider_lists {
        capabilities.push(CAP_SLIDER_LISTS);
    }
    if option_variants {
        capabilities.push(CAP_OPTION_VARIANTS);
    }
    if panel.canvases.values().any(|canvas| {
        canvas.view_box.is_some() || !canvas.labels.is_empty() || canvas.live.is_some()
    }) {
        capabilities.push(CAP_DEVICE_CANVAS);
    }
    if !parameter_display.is_empty() {
        capabilities.push(CAP_PARAMETER_DISPLAY);
        document["parameter_display"] = json!(parameter_display);
    }
    if panel
        .graph_labels
        .values()
        .any(|labels| labels.trim_unit == Some(TrimUnit::SourceFraction))
    {
        capabilities.push(CAP_SOURCE_FRACTION_TRIM);
    }
    if let Some(bank) = pad_bank {
        capabilities.push(CAP_PAD_BANK);
        let mut value = json!({"pads": bank.pads});
        if bank.presentation != PadPresentation::Grid {
            value["presentation"] = json!(bank.presentation);
        }
        if bank.overview {
            value["overview"] = json!(true);
        }
        if let Some(tap) = &bank.activity_tap {
            value["activity_tap"] = json!(tap);
        }
        if let Some(param) = &bank.follow_param {
            value["follow_param"] = json!(
                resolved
                    .get(param)
                    .ok_or_else(|| error("unbound pad-follow parameter"))?
            );
        }
        document["pad_bank"] = value;
    }
    if !param_groups.is_empty() {
        capabilities.push(CAP_PARAM_GROUPS);
        document["param_groups"] = Value::Array(param_groups);
        if !group_presets.is_empty() {
            document["group_presets"] = Value::Array(group_presets);
        }
    }
    if !capabilities.is_empty() {
        document["required_capabilities"] = json!(capabilities);
    }
    if !panel.controllers.is_empty() {
        document["controllers"] = json!(panel.controllers);
    }
    if let Some(labels) = &panel.device_labels {
        document["metadata"] = json!({"names": labels.names, "descriptions": labels.descriptions});
    }
    // This optional metadata preserves compatibility with layouts naming only
    // part of the inventory. Emit the map only if the live wrapper resolves a
    // complete bijection. Invalid decoration should not discard a valid layout.
    if (1..=MAX_AUTHOR_IDS).contains(&inventory.len()) {
        for id in panel.parameter_labels.keys() {
            if valid_author_id(id.as_str()) && !resolved.contains_key(id) {
                // SAFETY: This is the initialized live wrapper supplied by the caller.
                if let Some(numeric) =
                    unsafe { Wrapper::<P>::custom_extension_param_id(plugin, id.as_str()) }
                {
                    resolved.insert(id.clone(), numeric);
                }
            }
        }
        let expected: std::collections::BTreeSet<_> =
            inventory.iter().map(|info| info.id).collect();
        if resolved.len() == inventory.len()
            && resolved
                .values()
                .copied()
                .collect::<std::collections::BTreeSet<_>>()
                == expected
            && resolved.keys().all(|key| valid_author_id(key.as_str()))
        {
            document["author_ids"] = json!(resolved);
            if serde_json::to_vec(&document).is_ok_and(|bytes| bytes.len() > MAX_BYTES as usize) {
                document
                    .as_object_mut()
                    .expect("layout JSON object")
                    .remove("author_ids");
            }
        }
    }
    let bytes = serde_json::to_vec(&document).map_err(|failure| error(failure.to_string()))?;
    NativeLayout::parse(&bytes)
        .and_then(|layout| {
            if panel.device_labels.is_some() && layout.localized_plugin().is_none() {
                return Err(
                    komponist_plugin_contract::native_layout::LayoutError::Invalid(
                        "plugin metadata",
                    ),
                );
            }
            layout.validate_params(&inventory)
        })
        .map_err(|failure| error(failure.to_string()))?;
    Ok(bytes)
}

/// `text` in the panel's default locale.
fn localized(panel: &Panel, text: &str) -> Labels {
    [(panel.default_locale.clone(), text.to_owned())]
        .into_iter()
        .collect()
}

/// The wire unit of `unit`.
fn display_unit(unit: Unit) -> DisplayUnit {
    match unit {
        Unit::None => DisplayUnit::None,
        Unit::Hz => DisplayUnit::Hertz,
        Unit::Ms => DisplayUnit::Milliseconds,
        Unit::S => DisplayUnit::Seconds,
        Unit::Db => DisplayUnit::Decibels,
        Unit::DbWidth => DisplayUnit::DecibelWidth,
        Unit::Percent => DisplayUnit::Percent,
        Unit::Semitones => DisplayUnit::Semitones,
        Unit::Cents => DisplayUnit::Cents,
        Unit::Octaves => DisplayUnit::Octaves,
        Unit::Ratio => DisplayUnit::Ratio,
        Unit::Meters => DisplayUnit::Meters,
    }
}

/// `labels` without the texts a host reads anyway from the ones left: most of a table's entries
/// read the same in every language („Op 2 · Ratio“). A text goes only when a reader asking for
/// its tag still gets it (`localized_label`: the tag, its primary language, the default locale);
/// primary languages go first, so a regional text is checked against what stays.
fn compact(labels: Labels, panel: &Panel) -> Labels {
    let default = panel.default_locale.as_str();
    let mut tags: Vec<String> = labels
        .keys()
        .filter(|tag| !tag.eq_ignore_ascii_case(default))
        .cloned()
        .collect();
    tags.sort_by_key(|tag| tag.contains('-'));
    let mut out = labels;
    for tag in tags {
        let mut without = out.clone();
        without.remove(&tag);
        if localized_label(&without, &tag, default) == localized_label(&out, &tag, default) {
            out = without;
        }
    }
    out
}

/// A value table on the wire, with `labels` or the grid's texts.
fn compile_table(
    table: &ValueTable,
    labels: Option<&TableLabels>,
    panel: &Panel,
) -> Result<Value, LayoutError> {
    if labels.is_some_and(|labels| {
        labels.entries.len() != table.entries.len()
            || labels.menu_entries.len() != table.entries.len()
            || labels.groups.len() != table.groups.len()
            || labels.prefixes.len() != table.groups.len()
    }) {
        return Err(error(format!(
            "the labels of value table {} must match its entries and groups",
            table.key
        )));
    }
    let prefixes: Vec<Option<Labels>> = match labels {
        Some(labels) => labels.prefixes.clone(),
        None => table
            .groups
            .iter()
            .map(|group| group.prefix.as_deref().map(|text| localized(panel, text)))
            .collect(),
    };
    // The text of `labels` in `tag` as a host reads it.
    let text = |labels: &Labels, tag: &str| {
        localized_label(labels, tag, &panel.default_locale)
            .unwrap_or_default()
            .to_owned()
    };
    let entries: Vec<Value> = table
        .entries
        .iter()
        .enumerate()
        .map(|(i, entry)| {
            let (full, menu) = match labels {
                Some(labels) => (labels.entries[i].clone(), labels.menu_entries[i].clone()),
                None => (
                    localized(panel, &entry.label),
                    entry
                        .menu_label
                        .as_deref()
                        .map(|text| localized(panel, text)),
                ),
            };
            let prefix = table
                .path(i)
                .into_iter()
                .rev()
                .find_map(|group| prefixes.get(group).cloned().flatten());
            // A full text that is the prefix and the menu text in every language is left out.
            let derived = prefix.zip(menu.as_ref()).is_some_and(|(prefix, menu)| {
                panel.locales.iter().all(|tag| {
                    text(&full, tag) == format!("{}{}", text(&prefix, tag), text(menu, tag))
                })
            });
            let mut wire = json!({});
            if !derived {
                wire["labels"] = json!(compact(full, panel));
            }
            if let Some(menu) = menu {
                wire["menu_labels"] = json!(compact(menu, panel));
            }
            if let Some(group) = entry.group {
                wire["group"] = json!(group);
            }
            if let Some(unit) = entry.unit {
                wire["unit"] = json!(unit);
            }
            wire
        })
        .collect();
    let groups: Vec<Value> = table
        .groups
        .iter()
        .enumerate()
        .map(|(i, group)| {
            let mut wire = json!({
                "labels": compact(
                    labels.map_or_else(|| localized(panel, &group.label), |l| l.groups[i].clone()),
                    panel,
                ),
            });
            if let Some(parent) = group.parent {
                wire["parent"] = json!(parent);
            }
            if let Some(prefix) = prefixes[i].clone() {
                wire["prefix"] = json!(compact(prefix, panel));
            }
            wire
        })
        .collect();
    let mut wire = json!({ "entries": entries });
    if !groups.is_empty() {
        wire["groups"] = json!(groups);
    }
    if !table.units.is_empty() {
        wire["units"] = json!(
            table
                .units
                .iter()
                .map(|unit| json!({"max": unit.max, "unit": display_unit(unit.unit)}))
                .collect::<Vec<_>>()
        );
    }
    Ok(wire)
}

/// A parameter list on the wire without its rows, with `labels` or the grid's texts.
fn compile_list(
    list: &ListBinding,
    labels: Option<&ListLabels>,
    panel: &Panel,
) -> Result<Value, LayoutError> {
    if labels.is_some_and(|labels| labels.columns.len() != list.columns.len()) {
        return Err(error("parameter list labels must match its columns"));
    }
    let columns: Vec<Value> = list
        .columns
        .iter()
        .enumerate()
        .map(|(i, column)| {
            let mut wire = json!({
                "kind": match column.kind {
                    ListKind::Choice => "choice",
                    ListKind::Bipolar { .. } => "bipolar",
                },
                "labels": labels.map_or_else(|| localized(panel, &column.label), |l| l.columns[i].clone()),
                "weight": column.weight,
            });
            if let ListKind::Bipolar {
                unit_from: Some(from),
            } = column.kind
            {
                wire["unit_from"] = json!(from);
            }
            wire
        })
        .collect();
    let mut wire = json!({
        "labels": labels.map_or_else(|| localized(panel, &list.label), |l| l.label.clone()),
        "row_labels": labels.map_or_else(|| localized(panel, &list.row_label), |l| l.row_label.clone()),
        "visible_rows": list.visible,
        "columns": columns,
    });
    let row_text = match labels {
        Some(labels) => labels.row_text.clone(),
        None => list.row_text.as_deref().map(|text| localized(panel, text)),
    };
    if let Some(text) = row_text {
        wire["row_text"] = json!(text);
    }
    Ok(wire)
}

/// A parameter grid on the wire without its cells and title parameter, with `labels` or the
/// grid's texts; texts that read the same in every language are given once.
fn compile_grid(
    grid: &GridBinding,
    labels: Option<&GridLabels>,
    panel: &Panel,
) -> Result<Value, LayoutError> {
    if labels.is_some_and(|labels| {
        labels.rows.len() != grid.rows.len()
            || labels.columns.len() != grid.columns.len()
            || labels.column_names.len() != grid.columns.len()
            || labels.kinds.len() != grid.kinds.len()
            || labels.marks.len() != grid.kinds.len()
    }) {
        return Err(error(
            "parameter grid labels must match its rows, columns and kinds",
        ));
    }
    let text = |labels: Option<&Labels>, text: &str| {
        compact(
            labels.cloned().unwrap_or_else(|| localized(panel, text)),
            panel,
        )
    };
    let columns: Vec<Value> = grid
        .columns
        .iter()
        .enumerate()
        .map(|(i, column)| {
            let mut wire = json!({
                "labels": text(labels.map(|l| &l.columns[i]), &column.label),
            });
            let names = match labels {
                Some(labels) => labels.column_names[i].clone(),
                None => column.name.as_deref().map(|name| localized(panel, name)),
            };
            if let Some(names) = names {
                wire["names"] = json!(compact(names, panel));
            }
            wire
        })
        .collect();
    let kinds: Vec<Value> = grid
        .kinds
        .iter()
        .enumerate()
        .map(|(i, kind)| {
            let mut wire = json!({"names": text(labels.map(|l| &l.kinds[i]), &kind.name)});
            let marks = match labels {
                Some(labels) => labels.marks[i].clone(),
                None => kind.mark.as_deref().map(|mark| localized(panel, mark)),
            };
            if let Some(marks) = marks {
                wire["marks"] = json!(compact(marks, panel));
            }
            if kind.neutral {
                wire["tone"] = json!("neutral");
            }
            wire
        })
        .collect();
    let mut wire = json!({
        "labels": text(labels.map(|l| &l.label), &grid.label),
        "row_labels": grid
            .rows
            .iter()
            .enumerate()
            .map(|(i, row)| text(labels.map(|l| &l.rows[i]), row))
            .collect::<Vec<_>>(),
        "columns": columns,
        "kinds": kinds,
    });
    if let Some(key) = &grid.select {
        wire["selects"] = json!(key);
    }
    Ok(wire)
}

type SelectionOptions<'a> = &'a [(&'static str, &'static str)];

fn selector_options(param: &CellParam) -> Option<(&'static str, SelectionOptions<'_>)> {
    const NUMBERS: SelectionOptions<'static> = &[
        ("1", "1"),
        ("2", "2"),
        ("3", "3"),
        ("4", "4"),
        ("5", "5"),
        ("6", "6"),
        ("7", "7"),
        ("8", "8"),
    ];
    match param {
        CellParam::Choice { key, options, .. } => Some((key, options)),
        CellParam::Select { key, count } if (2..=8).contains(count) => {
            Some((key, &NUMBERS[..usize::from(*count)]))
        }
        _ => None,
    }
}

fn selector_for<'a>(
    texts: impl IntoIterator<Item = &'a str>,
    selectors: &BTreeMap<&'static str, SelectionOptions<'a>>,
) -> Result<Option<(&'static str, SelectionOptions<'a>)>, LayoutError> {
    let mut current = None;
    for text in texts {
        for key in placeholders(text).map_err(|failure| error(failure.to_string()))? {
            let Some((&key, &options)) = selectors.get_key_value(key) else {
                continue;
            };
            if current.is_some_and(|(previous, _)| previous != key) {
                return Err(error("a cell may follow only one selector"));
            }
            current = Some((key, options));
        }
    }
    Ok(current)
}

fn compile_graph(
    cell: &Cell,
    binding: &GraphBinding,
    labels: &GraphLabels,
    selector: Option<(&str, SelectionOptions<'_>)>,
    choice_labels: Option<&[Labels]>,
    variant_names: Option<&[Labels]>,
    resolve_id: &mut impl FnMut(&ParamId) -> Result<u32, LayoutError>,
) -> Result<Value, LayoutError> {
    if cell.widget != WidgetKind::Graph
        || cell.half == Some(Half::Bottom)
        || cell.carrier.is_some()
        || cell.disabled_by.is_some()
        || cell.enabled_when.is_some()
        || binding
            .select
            .is_some_and(|key| key != BAND || !matches!(binding.config, GraphConfig::Eq { .. }))
    {
        return Err(error(
            "the native layout requires an unconditional graph with fixed bindings",
        ));
    }
    let mut graph = json!({"name": labels.name, "description": labels.description});
    if binding.select.is_some() {
        graph["select_band"] = Value::Bool(true);
    }
    if labels.hide_title {
        graph["hide_title"] = json!(true);
    }
    if !labels.signal_taps.is_empty() {
        graph["signal_taps"] = json!(labels.signal_taps);
    }
    if let Some(slot) = labels.asset_slot {
        graph["asset_slot"] = json!(slot);
    }
    if labels.waveform_markers {
        graph["waveform_markers"] = json!(true);
    }
    if labels.waveform_toolbar {
        graph["waveform_toolbar"] = json!(true);
    }
    if let Some(ids) = &labels.waveform_slice_controls {
        let ids = ids
            .iter()
            .map(&mut *resolve_id)
            .collect::<Result<Vec<_>, _>>()?;
        graph["waveform_slice_controls"] = json!(ids);
    }
    if let Some(note) = &labels.audition_note {
        graph["audition_note"] = json!(resolve_id(note)?);
    }
    if let Some(unit) = labels.trim_unit {
        graph["trim_unit"] = json!(unit);
    }
    if !labels.title_params.is_empty() {
        let ids = labels
            .title_params
            .iter()
            .map(&mut *resolve_id)
            .collect::<Result<Vec<_>, _>>()?;
        graph["title_params"] = json!(ids);
    }
    if let Some(key) = &binding.actions {
        graph["actions"] = json!(key);
    }
    let kind = match binding.config {
        GraphConfig::Envelope => GraphKind::Envelope,
        GraphConfig::Eq { bands } => {
            graph["bands"] = json!(bands);
            GraphKind::Eq
        }
        GraphConfig::Filter => GraphKind::Filter,
        GraphConfig::Transfer => GraphKind::Transfer,
        GraphConfig::Waveform => GraphKind::Waveform,
        GraphConfig::Xy => GraphKind::Xy,
        GraphConfig::Lfo { points } => {
            graph["points"] = json!(points);
            GraphKind::Lfo
        }
        GraphConfig::Compressor => GraphKind::Compressor,
        GraphConfig::GrHistory => GraphKind::GrHistory,
        GraphConfig::FilterVa => GraphKind::FilterVa,
        GraphConfig::LfoShape => GraphKind::LfoShape,
        GraphConfig::Wavetable => GraphKind::Wavetable,
        GraphConfig::Signal => GraphKind::Signal,
        GraphConfig::Steps => GraphKind::Steps,
        GraphConfig::SampleGrid => GraphKind::SampleGrid,
        GraphConfig::Quantize => GraphKind::Quantize,
    };
    graph["kind"] = json!(kind);
    let mut bindings = BTreeMap::new();
    for (slot, author) in &binding.bind {
        if selector.is_some() && author.contains('{') {
            continue;
        }
        let wire = resolve_id(&ParamId::new(author))?;
        if bindings.insert(slot, wire).is_some() {
            return Err(error(format!("duplicate graph slot {slot}")));
        }
    }
    graph["slots"] = json!(bindings);
    let mut data = BTreeMap::new();
    for (role, key) in &binding.data {
        if selector.is_some() && key.contains('{') {
            continue;
        }
        if data.insert(role, key).is_some() {
            return Err(error(format!("duplicate graph data role {role}")));
        }
    }
    if !data.is_empty() {
        graph["data"] = json!(data);
    }
    let mut cell_value = json!({
        "widget": "graph",
        "col": cell.col,
        "row": cell.row,
        "cols": cell.cols,
        "rows": cell.rows,
        "graph": graph,
    });
    if let Some((key, options)) = selector {
        if variant_names.is_some_and(|names| names.len() != options.len()) {
            return Err(error("a graph needs one name per selector option"));
        }
        let mut variants = Vec::new();
        for (index, (value, label)) in options.iter().enumerate() {
            let ctx = ParamContext::new().with(key, value);
            let mut slots = BTreeMap::new();
            for (slot, author) in binding
                .bind
                .iter()
                .filter(|(_, author)| author.contains('{'))
            {
                let id = resolve(author, &ctx).map_err(|failure| error(failure.to_string()))?;
                if slots.insert(slot, resolve_id(&id)?).is_some() {
                    return Err(error(format!("duplicate graph slot {slot}")));
                }
            }
            let mut variant = json!({"slots": slots});
            let mut data = BTreeMap::new();
            for (role, template) in binding.data.iter().filter(|(_, key)| key.contains('{')) {
                let key = resolve(template, &ctx).map_err(|failure| error(failure.to_string()))?;
                if data.insert(role, key.as_str().to_owned()).is_some() {
                    return Err(error(format!("duplicate graph data role {role}")));
                }
            }
            if !data.is_empty() {
                variant["data"] = json!(data);
            }
            if let Some(names) = variant_names {
                variant["name"] = json!(names[index]);
            } else if labels
                .name
                .values()
                .any(|name| name.contains("{selection}"))
            {
                let names: Labels = labels
                    .name
                    .iter()
                    .map(|(locale, name)| {
                        let translated = choice_labels
                            .and_then(|labels| labels.get(index))
                            .and_then(|labels| labels.get(locale))
                            .map_or(*label, String::as_str);
                        (locale.clone(), name.replace("{selection}", translated))
                    })
                    .collect();
                variant["name"] = json!(names);
            }
            variants.push(variant);
        }
        if let Some(name) = variants.first().and_then(|variant| variant.get("name")) {
            cell_value["graph"]["name"] = name.clone();
        }
        cell_value["follows"] = json!(key);
        cell_value["graph"]["variants"] = json!(variants);
    }
    if cell.half.is_some() {
        cell_value["half"] = json!("top");
    }
    Ok(cell_value)
}

fn compile_action_menu(
    cell: &Cell,
    panel: &Panel,
    (key, label): (&str, &str),
    follows: Option<&'static str>,
    lists: &[Vec<(u32, &'static str)>],
    selectors: &BTreeMap<&'static str, SelectionOptions<'_>>,
) -> Result<Value, LayoutError> {
    let Some(half) = cell.half.filter(|_| cell.widget == WidgetKind::ActionMenu) else {
        return Err(error(
            "an action menu needs an action menu widget in a half cell",
        ));
    };
    if cell.carrier.is_some() || cell.disabled_by.is_some() {
        return Err(error("an action menu has no parameter bindings"));
    }
    let expected = match follows {
        Some(selection) => selectors
            .get(selection)
            .ok_or_else(|| error(format!("action menu follows unknown selector {selection}")))?
            .len(),
        None => 1,
    };
    if lists.len() != expected {
        return Err(error("an action menu needs one list per selector option"));
    }
    let localized = |text: &str| {
        [(panel.default_locale.clone(), text.to_owned())]
            .into_iter()
            .collect::<Labels>()
    };
    let lists: Vec<Vec<Value>> = lists
        .iter()
        .map(|list| {
            list.iter()
                .map(|(id, text)| {
                    let labels = panel
                        .device_data
                        .action_labels
                        .get(id)
                        .cloned()
                        .unwrap_or_else(|| localized(text));
                    json!({"id": id, "labels": labels})
                })
                .collect()
        })
        .collect();
    let labels = panel
        .parameter_labels
        .get(&ParamId::new(key))
        .cloned()
        .unwrap_or_else(|| localized(label));
    let mut value = json!({
        "widget": "action_menu", "col": cell.col, "row": cell.row,
        "cols": cell.cols, "rows": cell.rows,
        "half": match half {
            Half::Top => "top",
            Half::Bottom => "bottom",
        },
        "key": key, "labels": labels, "actions": lists,
    });
    if let Some(selection) = follows {
        value["follows"] = json!(selection);
    }
    Ok(value)
}

fn compile_control_binding(
    id: &ParamId,
    widget: WidgetKind,
    panel: &Panel,
    full: Option<&[Labels]>,
    inventory: &[ParamInfo],
    resolve_id: &mut impl FnMut(&ParamId) -> Result<u32, LayoutError>,
) -> Result<serde_json::Map<String, Value>, LayoutError> {
    let mut binding = serde_json::Map::new();
    let param_id = resolve_id(id)?;
    binding.insert("param_id".into(), json!(param_id));
    if let Some(labels) = panel.parameter_labels.get(id) {
        binding.insert("labels".into(), json!(compact(labels.clone(), panel)));
    }
    if matches!(widget, WidgetKind::Segment | WidgetKind::Dropdown) {
        let param = inventory
            .iter()
            .find(|param| param.id == param_id)
            .ok_or_else(|| error(format!("missing CLAP inventory entry for {id}")))?;
        let labels = panel
            .choice_labels
            .get(id)
            .ok_or_else(|| error(format!("missing choice labels for {id}")))?;
        let mut choices = compile_choices(param, labels)?;
        if let Some(settings) = panel.choice_settings.get(id) {
            if widget != WidgetKind::Dropdown || settings.len() != choices.len() {
                return Err(error(format!(
                    "choice settings of {id} need a dropdown and one list per choice"
                )));
            }
            for (choice, settings) in choices.iter_mut().zip(settings) {
                let settings = settings
                    .iter()
                    .map(|(param, value)| {
                        Ok(json!({"param_id": resolve_id(param)?, "value": value}))
                    })
                    .collect::<Result<Vec<_>, LayoutError>>()?;
                choice["settings"] = Value::Array(settings);
            }
        }
        if let Some(glyphs) = panel.choice_glyphs.get(id) {
            if glyphs.len() > choices.len() {
                return Err(error("choice glyph count exceeds choice count"));
            }
            for (choice, glyph) in choices.iter_mut().zip(glyphs) {
                choice["glyph"] = json!(glyph);
            }
        }
        if let Some(full) = full {
            if full.len() != choices.len() {
                return Err(error("full and short band choice counts must match"));
            }
            for (choice, labels) in choices.iter_mut().zip(full) {
                choice["full_labels"] = json!(labels);
            }
        }
        binding.insert("choices".into(), Value::Array(choices));
    }
    Ok(binding)
}

/// Sets the card labels of the control cell `wire_cell` from [`Panel::card_labels`] of the
/// parameters `bound` it binds: on the cell where they all agree, else on each binding of its
/// `variants` or `value_variants` that has its own (a binding without one shows its parameter's
/// name). Band controls share their card labels or have none.
fn card_labels(
    wire_cell: &mut Value,
    panel: &Panel,
    bound: impl IntoIterator<Item = ParamId>,
    resolve_id: &mut impl FnMut(&ParamId) -> Result<u32, LayoutError>,
    carded: &mut BTreeSet<ParamId>,
) -> Result<(), LayoutError> {
    let bound: Vec<ParamId> = bound.into_iter().collect();
    let own = own_card_labels(panel, &bound, carded);
    if let Some(shared) = shared_card_labels(&own) {
        if let Some(labels) = shared {
            wire_cell["card_labels"] = json!(compact(labels.clone(), panel));
        }
        return Ok(());
    }
    if wire_cell.get("band_controls").is_some() {
        return Err(error("band controls need the same card labels"));
    }
    // Each parameter's compact labels by its CLAP id, compacted once.
    let mut by_wire = BTreeMap::new();
    for (id, labels) in bound.iter().zip(own) {
        if let Some(labels) = labels {
            by_wire.insert(resolve_id(id)?, json!(compact(labels.clone(), panel)));
        }
    }
    label_variant_bindings(wire_cell, &by_wire);
    Ok(())
}

/// The card labels of each parameter in `bound` (`None` without), recording in `carded` the
/// parameters that have some.
fn own_card_labels<'a>(
    panel: &'a Panel,
    bound: &[ParamId],
    carded: &mut BTreeSet<ParamId>,
) -> Vec<Option<&'a Labels>> {
    let own: Vec<Option<&Labels>> = bound.iter().map(|id| panel.card_labels.get(id)).collect();
    carded.extend(
        bound
            .iter()
            .zip(&own)
            .filter(|(_, labels)| labels.is_some())
            .map(|(id, _)| id.clone()),
    );
    own
}

/// The card labels every binding shares (`Some(None)`: none has any), or `None` where they
/// differ.
fn shared_card_labels<'a>(own: &[Option<&'a Labels>]) -> Option<Option<&'a Labels>> {
    own.windows(2)
        .all(|pair| pair[0] == pair[1])
        .then(|| own.first().copied().flatten())
}

/// Sets `card_labels` on every binding of the cell's `variants` and `value_variants` whose
/// parameter has an entry in `by_wire`, visiting each binding once in place.
fn label_variant_bindings(wire_cell: &mut Value, by_wire: &BTreeMap<u32, Value>) {
    let Value::Object(cell) = wire_cell else {
        return;
    };
    let mut label = |binding: &mut Value| {
        let labels = binding
            .get("param_id")
            .and_then(Value::as_u64)
            .and_then(|id| by_wire.get(&(id as u32)));
        if let Some(labels) = labels {
            binding["card_labels"] = labels.clone();
        }
    };
    for (key, list) in cell.iter_mut() {
        match (key.as_str(), list) {
            ("variants", Value::Array(list)) => list.iter_mut().for_each(&mut label),
            ("value_variants", Value::Array(entries)) => entries
                .iter_mut()
                .filter_map(|entry| entry.get_mut("variants")?.as_array_mut())
                .flatten()
                .for_each(&mut label),
            _ => {}
        }
    }
}

fn fixed_binding(cell: &Cell) -> Result<&ParamId, LayoutError> {
    match &cell.param {
        CellParam::Id(id) if cell.carrier.is_none() => Ok(id),
        _ => Err(error("unsupported native parameter binding")),
    }
}

fn widget_name(widget: WidgetKind) -> Result<&'static str, LayoutError> {
    match widget {
        WidgetKind::Knob => Ok("knob"),
        WidgetKind::KnobLarge => Ok("knob_large"),
        WidgetKind::Number => Ok("number"),
        WidgetKind::ToggleButton => Ok("toggle_button"),
        WidgetKind::Segment => Ok("segment"),
        WidgetKind::Dropdown => Ok("dropdown"),
        WidgetKind::MiniFader => Ok("mini_fader"),
        _ => Err(error("widget is unavailable in the native layout")),
    }
}

fn compile_choices(param: &ParamInfo, labels: &[Labels]) -> Result<Vec<Value>, LayoutError> {
    // The final validator checks the flags and the full sequence against the live inventory.
    let first = param.min as i32;
    labels
        .iter()
        .enumerate()
        .map(|(index, labels)| {
            let value = i32::try_from(index)
                .ok()
                .and_then(|index| first.checked_add(index))
                .ok_or_else(|| error("choice value outside the CLAP layout integer range"))?;
            Ok(json!({"value": value, "labels": labels}))
        })
        .collect()
}

unsafe fn inventory(plugin: *const clap_plugin) -> Result<Vec<ParamInfo>, LayoutError> {
    // SAFETY: The instance and its C extension table remain live for this main-thread call.
    let plugin_ref = unsafe { plugin.as_ref() }.ok_or_else(|| error("null CLAP instance"))?;
    let get_extension = plugin_ref
        .get_extension
        .ok_or_else(|| error("missing CLAP extension callback"))?;
    // SAFETY: `plugin` is the live instance whose own `get_extension` this is, and the id is a
    // NUL-terminated static string. The returned pointer is null or an extension table of the plugin.
    let table = unsafe { get_extension(plugin, CLAP_EXT_PARAMS.as_ptr()) };
    // SAFETY: For `CLAP_EXT_PARAMS` the table is a `clap_plugin_params` that stays valid as long as the
    // instance; `as_ref` turns a null pointer into `None`, which is rejected here.
    let table = unsafe { table.cast::<clap_plugin_params>().as_ref() }
        .ok_or_else(|| error("missing CLAP parameter extension"))?;
    let (Some(count), Some(get_info)) = (table.count, table.get_info) else {
        return Err(error("incomplete CLAP parameter extension"));
    };
    let mut result = Vec::new();
    // SAFETY: `count` comes from the plugin's own parameter table and takes the instance it belongs to.
    for index in 0..unsafe { count(plugin) } {
        let mut info = MaybeUninit::uninit();
        // SAFETY: `index` is below the count just reported, and `info.as_mut_ptr()` points to writable
        // storage for one `clap_param_info`; the plugin only writes it and returns false on failure.
        if !unsafe { get_info(plugin, index, info.as_mut_ptr()) } {
            return Err(error("CLAP parameter info unavailable"));
        }
        // SAFETY: get_info returned true and initialized the output.
        let info = unsafe { info.assume_init() };
        if !info.default_value.is_finite()
            || !(info.min_value..=info.max_value).contains(&info.default_value)
        {
            return Err(error(format!(
                "invalid CLAP default for parameter {}",
                info.id
            )));
        }
        let mut flags = 0;
        for (clap, wire) in [
            (CLAP_PARAM_IS_STEPPED, param_flags::STEPPED),
            (CLAP_PARAM_IS_HIDDEN, param_flags::HIDDEN),
            (CLAP_PARAM_IS_READONLY, param_flags::READ_ONLY),
            (CLAP_PARAM_IS_BYPASS, param_flags::BYPASS),
            (CLAP_PARAM_IS_AUTOMATABLE, param_flags::AUTOMATABLE),
            (CLAP_PARAM_IS_ENUM, param_flags::ENUM),
        ] {
            if info.flags & clap != 0 {
                flags |= wire;
            }
        }
        let step_count = if flags & param_flags::STEPPED != 0 {
            (info.max_value - info.min_value).round() as u32
        } else {
            0
        };
        result.push(ParamInfo {
            id: info.id,
            name: String::new(),
            module: String::new(),
            min: info.min_value,
            max: info.max_value,
            default: info.default_value,
            step_count,
            flags,
        });
    }
    Ok(result)
}

unsafe extern "C" fn get_layout<P: NativeClapLayout>(
    plugin: *const clap_plugin,
    destination: *mut u8,
    capacity: u32,
    required_or_written: *mut u32,
) -> u32 {
    if required_or_written.is_null() {
        return ERROR;
    }
    // SAFETY: The caller supplies a writable length pointer and a separate destination.
    unsafe { required_or_written.write(0) };
    if plugin.is_null() || (destination.is_null() && capacity != 0) {
        return ERROR;
    }
    // SAFETY: The caller supplies the initialized Wrapper<P> that returned this table.
    let result = unsafe { compile::<P>(plugin, &P::panel()) };
    let Ok(bytes) = result else {
        return ERROR;
    };
    let Ok(len) = u32::try_from(bytes.len()) else {
        return ERROR;
    };
    if len > MAX_BYTES {
        return ERROR;
    }
    // SAFETY: `required_or_written` was checked non-null above and is the caller's writable length
    // pointer (already written once with 0 under the same contract).
    unsafe { required_or_written.write(len) };
    if len > capacity {
        return BUFFER_TOO_SMALL;
    }
    // SAFETY: On success the destination covers the full document.
    unsafe { ptr::copy_nonoverlapping(bytes.as_ptr(), destination, bytes.len()) };
    OK
}

#[cfg(test)]
mod tests;
