//! Owned metadata for the device-layout extension contract. Used on control threads only.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::CStr;
use std::fmt;

use komponist_model::params::layout::PageLimit;
use serde::de::{self, MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Number, Value};

use crate::params::{ParamInfo, param_flags};

mod canvas;
mod option_variants;
mod slider_list;

pub const EXTENSION_ID: &CStr = c"org.klang-studio.komponist.device-layout";
/// Required capability for layouts using source-fraction trim.
pub const CAP_SOURCE_FRACTION_TRIM: &str = "source-fraction-trim";
/// Required capability for panels whose pages are selected from a pad grid.
pub const CAP_PAD_BANK: &str = "pad-bank";
/// Required capability for panels that show physical values for normalized parameters.
pub const CAP_PARAMETER_DISPLAY: &str = "parameter-display";
/// Required capability for Boolean-controlled knobs.
pub const CAP_CONDITIONAL_CONTROLS: &str = "conditional-controls";
/// Required capability for controls following the selected band of an EQ graph.
pub const CAP_EQ_BAND_CONTROLS: &str = "eq-band-controls";
/// Layout selections that change the bindings of other cells without editing a parameter.
pub const CAP_CELL_SELECTIONS: &str = "cell-selections";
/// Supports six-operator-style selectors, panel-wide state and column overlays.
pub const CAP_PANEL_SELECTIONS: &str = "panel-selections";
/// A host-rendered FM topology with linked operator controls.
pub const CAP_FM_TOPOLOGY: &str = "fm-topology";
/// Device-data arrays shown by graphs and action menus run through the device-data extension.
pub const CAP_DEVICE_DATA: &str = "device-data";
/// Shared value tables (#462): an enumeration's texts, menu groups and units, declared once and
/// referred to by every parameter that uses them.
pub const CAP_VALUE_TABLES: &str = "value-tables";
/// Parameter lists (#462): rows of parameters, such as the routes of a modulation matrix.
pub const CAP_PARAM_LISTS: &str = "param-lists";
/// Parameter grids (#460): parameters in named rows and columns, such as the FM routing of an
/// operator synth.
pub const CAP_PARAM_GRIDS: &str = "param-grids";
/// Device canvases (#585) in the device's own coordinates (`view_box`), with the texts their
/// display lists name by key and live channels from a signal tap.
pub const CAP_DEVICE_CANVAS: &str = "device-canvas";
/// Selector option labels that follow the value of a stepped parameter (#585).
pub const CAP_OPTION_VARIANTS: &str = "option-variants";
/// Slider lists (#585): labelled horizontal sliders in rows, by the followed selector's option.
pub const CAP_SLIDER_LISTS: &str = "slider-lists";
/// Required when a stepped parameter determines which tabs are visible.
pub const CAP_SLIDER_TAB_SETS: &str = "slider-tab-sets";
/// Parameter groups with factory part presets (#579): parts the host loads and saves on their
/// own.
pub const CAP_PARAM_GROUPS: &str = "param-groups";
/// A persistent segmented enum in the device frame.
pub const CAP_HEADER_CHOICE: &str = "header-choice";
/// Capabilities one document requires: room for every capability above.
pub const MAX_CAPABILITIES: usize = 18;
/// Value tables in one document.
pub const MAX_VALUE_TABLES: usize = 8;
/// Entries of one value table.
pub const MAX_TABLE_ENTRIES: usize = 256;
/// Groups (submenus) of one value table.
pub const MAX_TABLE_GROUPS: usize = 64;
/// Units of one value table.
pub const MAX_TABLE_UNITS: usize = 16;
/// Nesting of a value table's groups: an entry lies at most this many submenus deep.
pub const MAX_TABLE_DEPTH: usize = komponist_model::params::layout::MAX_TABLE_DEPTH;
/// Rows of one parameter list.
pub const MAX_LIST_ROWS: usize = komponist_model::params::layout::MAX_LIST_ROWS;
/// Rows a parameter list shows at a time.
pub const MAX_LIST_VISIBLE_ROWS: u8 = komponist_model::params::layout::MAX_LIST_VISIBLE_ROWS;
/// Pages of rows of a parameter list.
pub const MAX_LIST_PAGES: usize = komponist_model::params::layout::MAX_LIST_PAGES;
/// Columns of one parameter list.
pub const MAX_LIST_COLUMNS: usize = komponist_model::params::layout::MAX_LIST_COLUMNS;
/// Rows of one parameter grid.
pub const MAX_GRID_ROWS: usize = komponist_model::params::layout::MAX_GRID_ROWS;
/// Columns of one parameter grid.
pub const MAX_GRID_COLUMNS: usize = komponist_model::params::layout::MAX_GRID_COLUMNS;
/// Kinds of cells of one parameter grid.
pub const MAX_GRID_KINDS: usize = komponist_model::params::layout::MAX_GRID_KINDS;
/// Maximum number of declared device-data arrays.
pub const MAX_DATA_ARRAYS: usize = 16;
/// Maximum length of one device-data array.
pub const MAX_DATA_VALUES: usize = 256;
/// Maximum sum of the lengths of all device-data arrays.
pub const MAX_DATA_TOTAL_VALUES: usize = 1024;
/// Maximum number of labelled rows of a `rows` array (one per value).
pub const MAX_DATA_ROWS: usize = 16;
/// Maximum number of display modes of an array.
pub const MAX_DATA_MODES: usize = 8;
/// Maximum number of entries in one list of an action menu.
pub const MAX_ACTIONS: usize = 32;
/// Maximum number of pads, and of the pages of a pad-selected panel (pads plus overview).
pub const MAX_PADS: usize = PageLimit::PadBank.max_pages();
/// Maximum number of articulations of one pad.
pub const MAX_PAD_ARTICULATIONS: usize = 8;
/// Maximum number of parameter groups (one per part of a drum kit, with room to grow).
pub const MAX_PARAM_GROUPS: usize = 16;
/// Maximum number of factory group presets in one document (a part of each of 16 kits for each
/// of 16 groups).
pub const MAX_GROUP_PRESETS: usize = 256;
/// Maximum number of values a control's bindings can follow (`value_variants`), as many as a
/// segment or dropdown has choices.
pub const MAX_VALUE_VARIANTS: usize = 16;
/// Maximum number of options of a selector (and of the bindings that follow it) without the
/// panel-selections capability.
pub const MAX_CELL_SELECTION_OPTIONS: usize = 4;
/// Maximum number of options of a selector with the panel-selections capability (hexa's
/// envelope dropdown: six operators and eight modulation envelopes, #461).
pub const MAX_SELECTION_OPTIONS: usize = 16;

/// The maximum JSON document size, in bytes: Hexa's three pages with fourteen envelopes and
/// eight LFOs behind dropdowns need about 85 KB (#461), with room to grow.
// Kessel's bilingual slider text and stable author IDs both fit in this bound.
pub const MAX_BYTES: u32 = 147_456;
/// The maximum number of optional author IDs in a layout (and of parameter display entries):
/// one per parameter of the largest bundled device (Hexa: 506, #458) with room to grow.
pub const MAX_AUTHOR_IDS: usize = 1024;

/// Whether a key fits the optional author-ID map.
pub fn valid_author_id(key: &str) -> bool {
    !key.is_empty() && key.chars().count() <= 128 && !key.chars().any(char::is_control)
}

/// A descriptor rejected by the host. Diagnostics contain only host-defined text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayoutError {
    /// A malformed descriptor or transfer.
    Invalid(&'static str),
    /// An unsupported schema or required capability.
    Unsupported,
}
impl fmt::Display for LayoutError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Invalid(reason) => write!(f, "invalid native layout: {reason}"),
            Self::Unsupported => f.write_str("unsupported native layout capability"),
        }
    }
}

/// Localized labels keyed by a document locale tag.
pub type Labels = BTreeMap<String, String>;

/// Mapping between a parameter's display value and the position of its control.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DisplayScale {
    Linear,
    Logarithmic,
    DecibelTaper,
    Pan,
}

impl DisplayScale {
    pub fn model_scale(self) -> komponist_model::params::Scale {
        use komponist_model::params::Scale;
        match self {
            Self::Linear => Scale::Lin,
            Self::Logarithmic => Scale::Log,
            Self::DecibelTaper => Scale::Db,
            Self::Pan => Scale::Pan,
        }
    }
}

/// Unit used when describing the physical display value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DisplayUnit {
    None,
    Hertz,
    Milliseconds,
    Percent,
    Decibels,
    DecibelWidth,
    Ratio,
    Seconds,
    Semitones,
    Cents,
    Octaves,
    Meters,
}

/// Presentation of a physical value for a CLAP parameter referenced by a device panel.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct ParameterDisplay {
    min: Number,
    max: Number,
    default: Number,
    pub scale: DisplayScale,
    pub unit: DisplayUnit,
    /// A positive interval count describes stepped CLAP indices with an evenly spaced display range.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub steps: Option<u32>,
    /// Use integer number formatting for whole-valued displays.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub integer: bool,
    /// Prefer the plugin's CLAP text to deterministic unit formatting.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub plugin_text: bool,
    /// A localized suffix for a display with no standard unit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit_labels: Option<Labels>,
    /// A localized text for a named endpoint, such as the Off position of a time control.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub minimum_label: Option<Labels>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub maximum_label: Option<Labels>,
    /// Optional localized names for individual CLAP step indices.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub step_labels: BTreeMap<u32, Labels>,
}

impl ParameterDisplay {
    pub fn new(
        min: f64,
        max: f64,
        default: f64,
        scale: DisplayScale,
        unit: DisplayUnit,
    ) -> Option<Self> {
        let display = Self {
            min: Number::from_f64(min)?,
            max: Number::from_f64(max)?,
            default: Number::from_f64(default)?,
            scale,
            unit,
            steps: None,
            integer: false,
            plugin_text: false,
            unit_labels: None,
            minimum_label: None,
            maximum_label: None,
            step_labels: BTreeMap::new(),
        };
        display.valid().then_some(display)
    }

    /// Describe a physical range mapped over consecutive CLAP step indices.
    pub fn stepped(mut self, steps: u32, integer: bool) -> Option<Self> {
        self.steps = Some(steps);
        self.integer = integer;
        self.valid().then_some(self)
    }

    pub fn range(&self) -> (f64, f64) {
        (
            self.min.as_f64().expect("JSON number"),
            self.max.as_f64().expect("JSON number"),
        )
    }

    pub fn default_value(&self) -> f64 {
        self.default.as_f64().expect("JSON number")
    }

    fn valid(&self) -> bool {
        let (min, max) = self.range();
        min < max
            && (max - min).is_finite()
            && (min..=max).contains(&self.default_value())
            && (self.scale != DisplayScale::Logarithmic || min > 0.0 && (max / min).is_finite())
            && self.steps.is_none_or(|steps| {
                let index = self.default_step(steps);
                steps > 0 && (index - index.round()).abs() <= 8.0 * f64::EPSILON * f64::from(steps)
            })
            && (self.unit_labels.is_none() || self.unit == DisplayUnit::None)
            && self.step_labels.len() <= 64
            && self
                .step_labels
                .keys()
                .all(|&step| self.steps.is_some_and(|last| step <= last))
            && (!self.integer
                || self
                    .steps
                    .is_some_and(|steps| max - min == f64::from(steps))
                    && min >= f64::from(i32::MIN)
                    && max <= f64::from(i32::MAX)
                    && min.fract() == 0.0
                    && self.default_value().fract() == 0.0)
    }

    fn default_step(&self, steps: u32) -> f64 {
        let (min, max) = self.range();
        ((self.default_value() - min) / (max - min)) * f64::from(steps)
    }

    fn wire_default(&self) -> f64 {
        let (min, max) = self.range();
        let default = self.default_value();
        if let Some(steps) = self.steps {
            self.default_step(steps).round()
        } else {
            komponist_model::params::to_normalized(self.scale.model_scale(), min, max, default)
        }
    }
}

/// Display metadata from a validated layout, carried with a scanned descriptor.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Deserialize, Serialize)]
pub struct LocalizedPlugin {
    pub default_locale: String,
    pub names: Labels,
    pub descriptions: Labels,
}

impl LocalizedPlugin {
    pub fn name(&self, language: &str) -> Option<&str> {
        localized_label(&self.names, language, &self.default_locale)
    }

    pub fn description(&self, language: &str) -> Option<&str> {
        localized_label(&self.descriptions, language, &self.default_locale)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
struct Metadata {
    names: Labels,
    #[serde(default)]
    descriptions: Labels,
}

/// The supported controls and display widgets.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Widget {
    Knob,
    KnobLarge,
    Number,
    ToggleButton,
    Segment,
    Dropdown,
    MiniFader,
    Selector,
    /// A selector drawn as a dropdown, optionally with headings in its list (#461).
    DropdownSelector,
    ColumnSelector,
    PadGrid,
    Graph,
    Canvas,
    MeterGr,
    /// Runs a device action instead of setting a parameter.
    ActionMenu,
    /// Rows of parameters over the full height, such as the routes of a modulation matrix (#462).
    ParamList,
    /// Parameters in named rows and columns over the full height, such as an FM routing (#460).
    ParamGrid,
    /// Labelled horizontal sliders in rows, such as the controls of an instrument's selected
    /// part (#585).
    SliderList,
}

/// How a step graph draws the values of a device-data array.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DataStyle {
    /// Stacked blocks from the minimum up to the value.
    Stack,
    /// Stacked blocks from zero up or down to the value.
    Bipolar,
    /// One block at the value, labelled with its number.
    Value,
    /// One labelled row per value.
    Rows,
}

/// How a value of a device-data array is written.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DataFormat {
    /// A signed integer.
    Number,
    /// A MIDI note name (60 = C4).
    Note,
}

/// A display range and format of an array for one plain value of its graph's `mode` slot.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct DataMode {
    pub min: i16,
    pub max: i16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format: Option<DataFormat>,
}

/// The declaration of one device-data array. The values come from the device-data extension
/// in the order of the declarations.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct DataArray {
    /// Unique key, lowercase with digits, `-`, `_` and `.`.
    pub key: String,
    /// The stored length; every snapshot carries exactly this many values.
    pub len: u16,
    /// The domain of every value.
    pub min: i16,
    pub max: i16,
    pub default: i16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<DataStyle>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format: Option<DataFormat>,
    /// One display range per plain value of the graph's `mode` slot, inside the domain.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub modes: Vec<DataMode>,
    /// The labels of a `rows` array, one per value from `min` to `max`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rows: Vec<Labels>,
}

/// One entry of an action menu.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct DeviceAction {
    /// Opaque, unique per device; the host sends it back unchanged.
    pub id: u32,
    pub labels: Labels,
}

/// One pad, selecting the corresponding page in the document.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct Pad {
    pub note: u8,
    /// The audio sample slot of a sample pad; `None` for a synthesized pad.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asset_slot: Option<u32>,
    /// The pad's localized name for its tab, controls and default step row. Required without
    /// an asset slot.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<Labels>,
    /// An optional localized name for the primary note in the step sequencer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note_name: Option<Labels>,
    /// Further notes that play this pad, such as a rimshot next to a snare hit.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub articulations: Vec<PadNote>,
}

impl Pad {
    /// The primary note, then the articulation notes in declared order.
    pub fn notes(&self) -> impl Iterator<Item = u8> + '_ {
        std::iter::once(self.note).chain(self.articulations.iter().map(|a| a.note))
    }
}

/// A further note of a pad (an articulation).
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct PadNote {
    pub note: u8,
    /// The articulation's localized name („Rimshot“).
    pub name: Labels,
    /// Whether a new step clip gets a row for this note, right after its pad's row and the
    /// pad's earlier `default_row` articulations. The others stay reachable from the step
    /// sequencer's row menu.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub default_row: bool,
}

/// How a pad-selected panel shows its pads.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PadPresentation {
    /// A `pad_grid` cell on every page.
    #[default]
    Grid,
    /// The card header's page switch, one tab per pad with an activity lamp.
    Tabs,
}

/// The pads shared by all pages of a pad-selected panel.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct PadBank {
    pub pads: Vec<Pad>,
    #[serde(default)]
    pub presentation: PadPresentation,
    /// One leading page that belongs to no pad (a kit overview); only with `Tabs`, whose header
    /// page switch is the way back to it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub overview: bool,
    /// Optional named pad-activity signal.
    pub activity_tap: Option<String>,
    /// Optional toggle controlling selection by incoming notes.
    pub follow_param: Option<u32>,
}

impl PadBank {
    /// The index of the first pad page: 1 behind an overview page, else 0.
    pub fn first_pad_page(&self) -> usize {
        usize::from(self.overview)
    }

    /// The pad shown on page `page`, `None` for the overview page.
    pub fn pad_of_page(&self, page: usize) -> Option<usize> {
        page.checked_sub(self.first_pad_page())
            .filter(|&pad| pad < self.pads.len())
    }

    /// The pad that note `note` plays: its primary note or one of its articulations.
    pub fn pad_of_note(&self, note: u8) -> Option<usize> {
        self.pads
            .iter()
            .position(|pad| pad.notes().any(|n| n == note))
    }

    /// The authored labels of `note`: its articulation name, its primary note name, or the
    /// pad name as a fallback for the primary note.
    pub fn note_labels(&self, note: u8) -> Option<&Labels> {
        self.pads.iter().find_map(|pad| {
            if pad.note == note {
                pad.note_name.as_ref().or(pad.name.as_ref())
            } else {
                pad.articulations
                    .iter()
                    .find(|a| a.note == note)
                    .map(|a| &a.name)
            }
        })
    }
}

/// A parameter group: parameters a user loads and saves together as a part (a drum kit's snare,
/// its toms), independently of the device preset. Groups are disjoint.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct ParamGroup {
    /// Stable key, independent of language; user part files store it.
    pub key: String,
    /// The localized name („Snare“), in the part menu and its accessible name.
    pub name: Labels,
    /// The CLAP parameter IDs of the group.
    pub params: Vec<u32>,
    /// The page whose header (or drawing) offers the group's part menu; `None`: no menu.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page: Option<usize>,
}

/// One parameter's CLAP plain value.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize, Serialize)]
pub struct ParamValue {
    pub param_id: u32,
    pub value: f64,
}

// The validator rejects non-finite values, so equality is reflexive.
impl Eq for ParamValue {}

/// A factory preset of a parameter group (a part of a factory kit). Loading it sets every
/// parameter of the group: the listed ones to their values, the others to their defaults.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct GroupPreset {
    /// The key of its group.
    pub group: String,
    /// The localized name in the part menu („Funk“).
    pub name: Labels,
    /// Values of parameters of the group; a parameter not listed takes its default.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub values: Vec<ParamValue>,
}

/// The localized presentation of a display-only canvas.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct Canvas {
    pub key: String,
    pub name: Labels,
    pub description: Labels,
    /// Paint the localized canvas name in the same style as a graph title.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub show_title: bool,
    /// Allow the host to zoom and pan the display along its horizontal axis.
    #[serde(default)]
    pub horizontal_viewport: bool,
    /// Use host-rendered operator nodes instead of a display list.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fm_topology: Option<FmDiagram>,
    /// The display list's coordinates, `[width, height]` in the device's units: the host fits
    /// them into the cell at one scale for both axes and centres them. Without it, 0…1 spans
    /// the cell on each axis.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub view_box: Option<[u16; 2]>,
    /// The texts the display list names by key: shape texts and the accessible names of its
    /// targets.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub labels: BTreeMap<String, Labels>,
    /// The signal tap whose frames give the display list's live channels.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub live: Option<LiveSource>,
}

/// Live channels for a canvas: a [`LIVE_VALUES`](crate::signal_taps::LIVE_VALUES) tap and the
/// names of its channels in frame order.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct LiveSource {
    pub tap: String,
    pub channels: Vec<String>,
}

/// Texts a canvas's display list may name, including distinct visible captions and
/// accessible names for multi-mode controls. The document byte limit still applies.
pub const MAX_CANVAS_LABELS: usize = 96;

/// Selection and carrier styling for a host-rendered FM diagram.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct FmDiagram {
    /// The operator selector on this page, in operator order.
    pub selector: String,
    /// Mini faders styled from the displayed operator routing.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub carriers: Vec<FmCarrier>,
}

/// A mini fader's grid position and its zero-based operator index.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct FmCarrier {
    pub col: u8,
    pub row: u8,
    pub operator: u8,
}

/// The host's declarative graph configurations available to plugins.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum GraphKind {
    Envelope,
    Eq,
    Filter,
    Transfer,
    Waveform,
    Xy,
    Lfo,
    Compressor,
    GrHistory,
    FilterVa,
    LfoShape,
    Wavetable,
    Signal,
    Steps,
    SampleGrid,
    Quantize,
}

/// Units of the two waveform trim bindings as sent to the CLAP parameters.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TrimUnit {
    Milliseconds,
    SourceFraction,
}

/// Localized presentation and numeric CLAP parameter IDs for one graph.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Graph {
    pub kind: GraphKind,
    pub name: Labels,
    pub description: Labels,
    /// Keep the accessible name but omit the painted title.
    #[serde(default)]
    pub hide_title: bool,
    #[serde(default)]
    pub slots: BTreeMap<String, u32>,
    /// Named streaming data used by this graph's host-rendered layers.
    #[serde(default)]
    pub signal_taps: BTreeMap<String, String>,
    /// Host-managed audio file slot shown by a waveform graph.
    pub asset_slot: Option<u32>,
    /// Show a marker list supplied for the graph's audio asset slot.
    #[serde(default)]
    pub waveform_markers: bool,
    /// Show file and zoom controls for the graph's audio asset slot.
    #[serde(default)]
    pub waveform_toolbar: bool,
    /// Three fixed parameter controls replaced by the options of the selected slice.
    pub waveform_slice_controls: Option<[u32; 3]>,
    /// Parameter supplying a MIDI note for press-and-release audition.
    pub audition_note: Option<u32>,
    /// Defaults to milliseconds. Source fractions require a bound audio asset.
    pub trim_unit: Option<TrimUnit>,
    pub bands: Option<u8>,
    #[serde(default)]
    pub select_band: bool,
    pub points: Option<u8>,
    #[serde(default)]
    pub variants: Vec<GraphVariant>,
    /// Data role to device-data array key.
    #[serde(default)]
    pub data: BTreeMap<String, String>,
    /// The key of an action menu on the same page offered in the graph's context menu.
    pub actions: Option<String>,
    /// Parameters whose current value texts the host appends to the title („Welle · Puls“).
    #[serde(default)]
    pub title_params: Vec<u32>,
}

/// The most parameters a graph title names.
pub const MAX_TITLE_PARAMS: usize = 2;
/// The most parameters one choice sets.
pub const MAX_CHOICE_SETTINGS: usize = 8;

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct GraphVariant {
    pub name: Option<Labels>,
    #[serde(default)]
    pub slots: BTreeMap<String, u32>,
    #[serde(default)]
    pub data: BTreeMap<String, String>,
}

impl Graph {
    fn has_slot(&self, slot: &str) -> bool {
        match self.kind {
            GraphKind::Envelope => {
                matches!(slot, "attack" | "decay" | "sustain" | "release" | "curve")
            }
            GraphKind::Eq => {
                slot == "spectrum_enabled"
                    || slot.split_once('_').is_some_and(|(band, suffix)| {
                        let Some(band) = band.strip_prefix('b') else {
                            return false;
                        };
                        let Ok(index) = band.parse::<u8>() else {
                            return false;
                        };
                        band == index.to_string()
                            && (1..=self.bands.unwrap_or_default()).contains(&index)
                            && matches!(suffix, "freq" | "gain" | "q" | "type" | "on")
                    })
            }
            GraphKind::Filter => matches!(
                slot,
                "cutoff" | "resonance" | "type" | "slope" | "spectrum_enabled"
            ),
            GraphKind::Transfer | GraphKind::Compressor => {
                matches!(slot, "threshold" | "ratio" | "knee")
            }
            GraphKind::Waveform => matches!(slot, "start" | "end"),
            GraphKind::Xy => matches!(slot, "x" | "y"),
            GraphKind::Lfo => slot.strip_prefix(['x', 'y']).is_some_and(|point| {
                (1..=self.points.unwrap_or_default()).any(|index| point == index.to_string())
            }),
            GraphKind::GrHistory => false,
            GraphKind::FilterVa => {
                matches!(slot, "cutoff" | "resonance" | "type" | "at_cut")
                    || synth_modulation_slot(slot)
            }
            GraphKind::Wavetable => {
                matches!(slot, "table" | "position") || synth_modulation_slot(slot)
            }
            GraphKind::LfoShape => matches!(slot, "shape" | "delay" | "fade"),
            GraphKind::Steps => matches!(
                slot,
                "on" | "len" | "loop_start" | "loop_end" | "release" | "mode"
            ),
            GraphKind::SampleGrid => false,
            GraphKind::Quantize => matches!(slot, "bits" | "rate"),
            GraphKind::Signal => matches!(
                slot,
                "wave_a" | "wave_b" | "pw_a" | "pw_b" | "b_oct" | "b_fine" | "mix" | "sub"
            ),
        }
    }

    fn has_data_role(&self, role: &str) -> bool {
        matches!(self.kind, GraphKind::Steps | GraphKind::SampleGrid) && role == "values"
    }

    /// The array keys this graph's data roles name, in the graph and every variant.
    pub fn data_keys(&self) -> impl Iterator<Item = &str> {
        self.data
            .values()
            .chain(
                self.variants
                    .iter()
                    .flat_map(|variant| variant.data.values()),
            )
            .map(String::as_str)
    }
}

/// Named inputs of the four-slot modulation matrix and the two LFO polarities.
fn synth_modulation_slot(slot: &str) -> bool {
    matches!(slot, "lfo1_uni" | "lfo2_uni")
        || slot
            .strip_prefix("mod")
            .and_then(|slot| slot.split_once('_'))
            .is_some_and(|(entry, role)| {
                matches!(entry, "1" | "2" | "3" | "4") && matches!(role, "src" | "dst" | "amt")
            })
}

/// The occupied half of a cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Half {
    Top,
    Bottom,
}

/// An optional icon for the painted choice. The localized label remains its accessible name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ChoiceGlyph {
    WaveSine,
    WaveTriangle,
    WaveSaw,
    WaveSquare,
}

/// Text for one plain CLAP enumeration value.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Choice {
    pub value: i32,
    pub labels: Labels,
    pub full_labels: Option<Labels>,
    pub glyph: Option<ChoiceGlyph>,
    /// Parameters the host sets together with this choice when the user picks it, in the same
    /// undo step (a character preset of an output stage). While one of them differs, the
    /// dropdown marks the choice as changed.
    #[serde(default)]
    pub settings: Vec<ChoiceSetting>,
}

/// One parameter a choice sets: its CLAP plain value.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize, Serialize)]
pub struct ChoiceSetting {
    pub param_id: u32,
    pub value: f64,
}

// The validator rejects non-finite values, so equality is reflexive.
impl Eq for ChoiceSetting {}

/// The range of CLAP plain values of a separate parameter in which a control is used. Outside
/// it the host dims the control and ignores input (pulse width while the shape is no pulse).
#[derive(Clone, Copy, Debug, PartialEq, Deserialize, Serialize)]
pub struct EnabledWhen {
    pub param_id: u32,
    pub min: f64,
    pub max: f64,
}

// The validator rejects non-finite bounds, so equality is reflexive.
impl Eq for EnabledWhen {}

impl EnabledWhen {
    /// Whether a control is used while its driver has the CLAP plain value `value`.
    pub fn enabled_at(&self, value: f64) -> bool {
        (self.min..=self.max).contains(&value)
    }
}

/// A control's binding for one selection, in the selection's order.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ControlBinding {
    pub param_id: u32,
    pub labels: Option<Labels>,
    /// A shorter text the card shows for the control while this binding is in use, instead of
    /// the cell's `card_labels` and the parameter's name: one per model of a model-dependent
    /// control („Klick“ for an analog kick, „Größe“ for an acoustic one). Only in `variants` and
    /// `value_variants`.
    pub card_labels: Option<Labels>,
    pub choices: Option<Vec<Choice>>,
}

impl ControlBinding {
    /// The labels the card shows for the control while this binding is in use: its own card
    /// labels, else the cell's (`cell_card`), else the parameter's name.
    pub fn card_text<'a>(&'a self, cell_card: Option<&'a Labels>) -> Option<&'a Labels> {
        self.card_labels
            .as_ref()
            .or(cell_card)
            .or(self.labels.as_ref())
    }
}

/// A control's bindings by the value of a separate stepped parameter (#459): the control edits the
/// binding of the value the parameter has now (an operator's ratio, semitones or frequency by its
/// pitch mode).
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ValueVariants {
    /// The parameter whose value picks the binding.
    pub param_id: u32,
    /// One binding per CLAP plain value of the parameter, from its minimum; `null` where the
    /// control has no parameter under that value (the host shows it dimmed and empty).
    pub variants: Vec<Option<ControlBinding>>,
}

impl ValueVariants {
    /// The binding while the parameter, whose lowest CLAP plain value is `minimum`, has the value
    /// `value` (the bindings start at the minimum), `None` for a value without one or outside the
    /// list.
    pub fn binding_at(&self, value: f64, minimum: f64) -> Option<&ControlBinding> {
        let index = (value - minimum).round();
        if !(0.0..self.variants.len() as f64).contains(&index) {
            return None;
        }
        self.variants[index as usize].as_ref()
    }
}

/// A page-local segmented control or dropdown that picks which bindings its followers use.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Selector {
    pub key: String,
    pub labels: Labels,
    pub options: Vec<Labels>,
    #[serde(default)]
    pub shared: bool,
    /// Headings in a dropdown selector's list, ascending by the option they stand above.
    #[serde(default)]
    pub option_headings: Vec<OptionHeading>,
    /// The key of another selector of the panel whose options are this selector's first
    /// options, in order: picking one of them here picks it there, and picking an option there
    /// picks it here (hexa's operator columns and the "Op 1" … "Op 6" of its envelope dropdown).
    pub linked: Option<String>,
    /// Option labels by the value of a separate stepped parameter, which replace `options`
    /// while the parameter has that value (an instrument's parts named by its model).
    pub option_variants: Option<OptionVariants>,
}

/// A selector's option labels by the value of a stepped parameter (#585).
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct OptionVariants {
    pub param_id: u32,
    /// One list of option labels per CLAP plain value of the parameter, from its minimum, each
    /// as long as the selector's `options`; values past the list keep `options`.
    pub variants: Vec<Vec<Labels>>,
}

impl Selector {
    /// The option labels while the parameter of `option_variants`, whose lowest CLAP plain value
    /// is `minimum`, has the value `value`.
    pub fn options_at(&self, value: Option<f64>, minimum: f64) -> &[Labels] {
        self.option_variants
            .as_ref()
            .zip(value)
            .and_then(|(variants, value)| {
                let index = (value - minimum).round();
                (0.0..variants.variants.len() as f64)
                    .contains(&index)
                    .then(|| variants.variants[index as usize].as_slice())
            })
            .unwrap_or(&self.options)
    }
}

/// A heading in a dropdown selector's list.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct OptionHeading {
    /// The zero-based option the heading stands above.
    pub before: u8,
    pub labels: Labels,
}

/// A shared list of an enumeration's values (#462): their texts, the submenus a menu shows them
/// in and the units the values give a depth. Declared once at the top level and referred to by
/// every parameter whose values these are (`parameter_value_tables`), so a matrix with 32 target
/// parameters carries its 182 targets once.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ValueTable {
    /// One entry per CLAP plain value, from 0.
    pub entries: Vec<TableEntry>,
    /// The submenus, each after its parent.
    #[serde(default)]
    pub groups: Vec<TableGroup>,
    /// The units entries refer to.
    #[serde(default)]
    pub units: Vec<EntryUnit>,
}

/// One value of a [`ValueTable`].
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct TableEntry {
    /// The full text, shown in a closed field and read by screen readers („Op 2 · Level“). A
    /// document may leave it out for an entry with menu texts in a group with a prefix: the
    /// parser fills in the innermost such group's prefix and the menu text, per language.
    #[serde(default)]
    pub labels: Labels,
    /// The shorter text inside its submenu („Level“); the full text without it.
    pub menu_labels: Option<Labels>,
    /// The submenu the entry is in; the top level without it.
    pub group: Option<u16>,
    /// The unit of a depth towards this value (a modulation target's semitones).
    pub unit: Option<u8>,
}

/// A submenu of a [`ValueTable`]: it stands in its parent's menu where its first entry is.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct TableGroup {
    pub labels: Labels,
    /// The enclosing submenu, an earlier group; the top level without it.
    pub parent: Option<u16>,
    /// What the full text of an entry inside starts with („Op 2 · “), for entries without
    /// their own full text.
    pub prefix: Option<Labels>,
}

/// The unit of a depth towards an entry: a list's bipolar column shows its full range as
/// ± `max` in `unit`.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct EntryUnit {
    max: Number,
    pub unit: DisplayUnit,
}

impl EntryUnit {
    /// The value at the end of the range.
    pub fn max(&self) -> f64 {
        self.max.as_f64().expect("JSON number")
    }
}

impl ValueTable {
    /// The enclosing groups of group `group`, innermost first, the group itself included.
    pub fn group_chain(&self, group: usize) -> impl Iterator<Item = usize> + '_ {
        // A parent comes before its group in a valid table; a chain that does not go down ends
        // there, so a loop in a document that is not validated yet ends too.
        std::iter::successors(Some(group), |&g| {
            self.groups
                .get(g)?
                .parent
                .map(usize::from)
                .filter(|&parent| parent < g)
        })
    }

    /// The groups entry `entry` lies in, outermost first.
    pub fn path(&self, entry: usize) -> Vec<usize> {
        let mut path: Vec<usize> = self
            .entries
            .get(entry)
            .and_then(|e| e.group)
            .map(|g| self.group_chain(usize::from(g)).collect())
            .unwrap_or_default();
        path.reverse();
        path
    }

    /// The unit of a depth towards entry `entry`.
    pub fn unit(&self, entry: usize) -> Option<&EntryUnit> {
        self.units.get(usize::from(self.entries.get(entry)?.unit?))
    }
}

/// How a column of a [`ParamList`] edits its parameters.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ListColumnKind {
    /// A dropdown over the parameter's value table.
    Choice,
    /// A bar from the centre of a continuous parameter whose range is symmetric around zero.
    Bipolar,
}

/// A column of a [`ParamList`].
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ListColumn {
    pub kind: ListColumnKind,
    /// The column title („Ziel“).
    pub labels: Labels,
    /// The share of the row's width, relative to the other columns.
    pub weight: u8,
    /// A bipolar column only: the choice column whose entry's unit the value is shown in (a
    /// depth in the target's semitones). Without it, or for an entry without a unit, percent.
    pub unit_from: Option<u8>,
}

/// Rows of parameters (#462): one parameter per row and column, a page of `visible_rows` at a
/// time. A row whose first parameter is at its lowest value is empty: it shows a dash, picking a
/// value fills it, and picking the lowest value again resets all its parameters.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ParamList {
    /// The list title („Modulation“).
    pub labels: Labels,
    /// The name of a row, with `{n}` for its 1-based number („Route {n}“).
    pub row_labels: Labels,
    /// What a screen reader says about a filled row after its name, with `{0}` … for the
    /// columns' value texts; a `[…]` part is left out while a column in it is at its lowest
    /// value („{0}[ × {1}] → {2}, {3}“). Without it the value texts joined with " · ".
    pub row_text: Option<Labels>,
    pub visible_rows: u8,
    pub columns: Vec<ListColumn>,
    /// The parameters, one list per row, one per column.
    pub rows: Vec<Vec<u32>>,
}

/// Whether `template` uses only the placeholders `{0}` … `{columns - 1}` (or `{n}` when `row`),
/// with balanced, unnested `[…]` parts that each hold a placeholder.
fn list_template(template: &str, columns: usize, row: bool) -> bool {
    let mut chars = template.chars();
    let mut placeholders = 0;
    let mut part: Option<usize> = None;
    while let Some(c) = chars.next() {
        match c {
            '{' => {
                let mut name = String::new();
                let mut closed = false;
                for c in chars.by_ref() {
                    if c == '}' {
                        closed = true;
                        break;
                    }
                    name.push(c);
                }
                let known = closed
                    && if row {
                        name == "n"
                    } else {
                        name.parse::<usize>()
                            .is_ok_and(|i| i < columns && i.to_string() == name)
                    };
                if !known {
                    return false;
                }
                placeholders += 1;
            }
            '}' => return false,
            '[' if !row && part.is_none() => part = Some(placeholders),
            ']' if part.is_some_and(|start| placeholders > start) => part = None,
            '[' | ']' => return false,
            _ => {}
        }
    }
    part.is_none() && placeholders > 0
}

/// A column of a [`ParamGrid`].
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct GridColumn {
    /// The column title („→1“).
    pub labels: Labels,
    /// The column's name in the cells' accessible names („Op 1“); without it the title.
    pub names: Option<Labels>,
}

/// The colour a [`GridKind`]'s cells are filled in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum GridTone {
    /// The track colour.
    #[default]
    Track,
    /// A neutral grey (a feedback beside routes).
    Neutral,
}

/// A kind of cell of a [`ParamGrid`]: how it is named and drawn.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct GridKind {
    /// The accessible name of a cell, with `{row}` and `{column}` for the names of its row and
    /// column („{row} → {column}“).
    pub names: Labels,
    /// A short mark before the value text („FB“).
    pub marks: Option<Labels>,
    #[serde(default)]
    pub tone: GridTone,
}

/// Parameters in named rows and columns (#460), each cell a field filled to its parameter's
/// value with the value as text: a continuous parameter is dragged, a click sets it to its lowest
/// value and back; a Boolean one is switched by a click. With `selects`, a click on a row picks
/// the option of that shared selector, and the picked option's row is outlined.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ParamGrid {
    /// The title, with `{0}` for the value text of `title_param` („FM-Routing · Algorithmus {0}“).
    pub labels: Labels,
    pub title_param: Option<u32>,
    /// The name of each row („Op 2“).
    pub row_labels: Vec<Labels>,
    pub columns: Vec<GridColumn>,
    pub kinds: Vec<GridKind>,
    /// One list per row, one entry per column: `[parameter ID, kind]` or `null`.
    pub cells: Vec<Vec<Option<(u32, u8)>>>,
    /// The key of a shared selector with one option per row.
    pub selects: Option<String>,
}

impl ParamGrid {
    /// The parameters of the grid's cells.
    pub fn parameter_ids(&self) -> impl Iterator<Item = u32> + '_ {
        self.cells.iter().flatten().flatten().map(|&(id, _)| id)
    }
}

/// Whether every placeholder of `template` is one of `names` (`{row}`, `{column}`, `{0}`), each
/// brace closed and none nested, and it holds `required` if given.
fn grid_template(template: &str, names: &[&str], required: Option<&str>) -> bool {
    let mut rest = template;
    let mut found = false;
    while let Some(open) = rest.find(['{', '}']) {
        if rest[open..].starts_with('}') {
            return false;
        }
        let after = &rest[open + 1..];
        let Some(close) = after
            .find(['{', '}'])
            .filter(|&c| after[c..].starts_with('}'))
        else {
            return false;
        };
        let name = &after[..close];
        if !names.contains(&name) {
            return false;
        }
        found |= required == Some(name);
        rest = &after[close + 1..];
    }
    required.is_none() || found
}

/// A single parameter binding and its position.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Cell {
    /// Let the two preceding knobs share this dropdown's space when its binding is absent.
    #[serde(default)]
    pub expand_knobs: bool,
    pub widget: Widget,
    pub col: u8,
    pub row: u8,
    pub cols: u8,
    pub rows: u8,
    pub half: Option<Half>,
    pub param_id: Option<u32>,
    /// Boolean toggle on the same page that disables this knob when on.
    pub disabled_by: Option<u32>,
    /// The values of another parameter in which this control is used; dimmed outside them.
    pub enabled_when: Option<EnabledWhen>,
    /// The parameter's name, also in every view outside the card (inspector, automation, undo).
    pub labels: Option<Labels>,
    /// A shorter text the card shows for the control instead of the parameter's name, under
    /// every selection whose binding has no card labels of its own (#471: „Resonanz“ under the
    /// filter curve for „Filter Resonanz“).
    pub card_labels: Option<Labels>,
    pub choices: Option<Vec<Choice>>,
    #[serde(default)]
    pub band_controls: Vec<ControlBinding>,
    pub selector: Option<Selector>,
    pub follows: Option<String>,
    /// One binding per option of the followed selector; `null` where the control has no
    /// parameter under that option (the host shows it dimmed and empty).
    #[serde(default)]
    pub variants: Vec<Option<ControlBinding>>,
    /// Bindings by the value of a separate parameter: one entry, or one per option of the
    /// followed selector.
    #[serde(default)]
    pub value_variants: Vec<ValueVariants>,
    pub graph: Option<Graph>,
    pub canvas: Option<Canvas>,
    /// Signal tap key providing the latest gain reduction in positive dB.
    pub reduction_tap: Option<String>,
    /// An action menu's key, unique on its page.
    pub key: Option<String>,
    /// An action menu's lists: one per option of the followed selector, else exactly one.
    #[serde(default)]
    pub actions: Vec<Vec<DeviceAction>>,
    /// A parameter list's rows and columns.
    pub param_list: Option<ParamList>,
    /// A parameter grid's rows, columns and cells.
    pub param_grid: Option<ParamGrid>,
    /// A slider list's sections and rows.
    pub slider_list: Option<SliderList>,
}

/// Stable slider option indices visible at each step of a parameter.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct SliderTabSets {
    pub param_id: u32,
    pub variants: Vec<Vec<usize>>,
}

/// Labelled horizontal sliders in rows (#585). The cell's height is divided among the
/// sections; a section with a heading starts with it, and its rows share the rest evenly. The
/// cell either follows a selector of the page or carries its own `selector`, which the host
/// draws as tabs above the sections.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct SliderList {
    /// A canvas selects the option. Show its heading instead of a second tab bar.
    #[serde(default)]
    pub canvas_navigation: bool,
    pub tab_sets: Option<SliderTabSets>,
    /// One list of sections per option of the followed selector, else exactly one.
    pub sections: Vec<Vec<SliderSection>>,
    /// The rows a section's height is divided into at least, so a short section keeps the
    /// spacing of a longer one.
    #[serde(default = "one_row")]
    pub min_rows: u8,
}

fn one_row() -> u8 {
    1
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct SliderSection {
    /// Optional part menu for this selector option.
    pub part: Option<String>,
    pub labels: Option<Labels>,
    pub rows: Vec<SliderRow>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct SliderRow {
    /// An independent on/off parameter exposed as the first choice of a flat value table.
    pub bypass: Option<RowBypass>,
    pub param_id: u32,
    /// The parameter's name, as a control cell's `labels`: it names the parameter in every view.
    pub labels: Option<Labels>,
    /// The card-only label, as for a regular control cell.
    pub card_labels: Option<Labels>,
    /// The row shows only while another parameter has a value in this range; the rows after
    /// it move up.
    pub shown_when: Option<EnabledWhen>,
}

/// Selecting this entry bypasses the control without losing its selected value.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct RowBypass {
    pub param_id: u32,
    pub labels: Labels,
}

/// Sections of one slider list's option.
pub const MAX_SLIDER_SECTIONS: usize = 4;
/// Rows of one slider section.
pub const MAX_SLIDER_ROWS: usize = 12;

/// The heights a slider list draws with, in points: the layout accepts only lists whose every
/// option fits its cell, and the host draws with the same values (`komponist-ui`'s
/// `metrics::device::slider_list`).
pub mod slider_metrics {
    /// A section's header row (stereo combo proposal: 24).
    pub const HEADER: f32 = 24.0;
    /// A slider row's pointer area (proposal: label height 20).
    pub const ROW: f32 = 20.0;
    /// A tab of the list's own selector and the gutter around the tabs (Forte proposal: two
    /// 19-point rows with a two-point gutter and inset).
    pub const TAB_HEIGHT: f32 = 19.0;
    pub const TAB_GAP: f32 = 2.0;

    /// Keep fixed grids unchanged. Variable sets use three columns for compact odd counts.
    pub fn tab_columns(options: usize, variable: bool) -> usize {
        if options == 6 || (variable && matches!(options, 3 | 5)) {
            3
        } else {
            2
        }
    }

    /// The height the tabs of `options` take, with the gap below them; 0 without tabs.
    pub fn tabs_height(options: usize, variable: bool) -> f32 {
        if options == 0 {
            return 0.0;
        }
        let rows = options.div_ceil(tab_columns(options, variable)) as f32;
        // Inset above the well, the well (rows and their gutters), the gap below it.
        2.0 * TAB_GAP + rows * (TAB_HEIGHT + TAB_GAP) + TAB_GAP + TAB_GAP
    }
}

impl SliderList {
    /// Every parameter the list shows or depends on.
    pub fn parameter_ids(&self) -> impl Iterator<Item = u32> + '_ {
        self.tab_sets.iter().map(|sets| sets.param_id).chain(
            self.sections.iter().flatten().flat_map(|section| {
                section.rows.iter().flat_map(|row| {
                    std::iter::once(row.param_id)
                        .chain(row.bypass.as_ref().map(|b| b.param_id))
                        .chain(row.shown_when.map(|when| when.param_id))
                })
            }),
        )
    }
}

impl Cell {
    /// Every numeric parameter referenced by this cell.
    pub fn parameter_ids(&self) -> impl Iterator<Item = u32> + '_ {
        self.param_id
            .into_iter()
            .chain(self.disabled_by)
            .chain(self.enabled_when.map(|condition| condition.param_id))
            .chain(self.value_variants.iter().map(|entry| entry.param_id))
            .chain(self.variant_bindings().map(|binding| binding.param_id))
            .chain(
                self.param_list
                    .iter()
                    .flat_map(|list| list.rows.iter().flatten().copied()),
            )
            .chain(
                self.param_grid
                    .iter()
                    .flat_map(|grid| grid.parameter_ids().chain(grid.title_param)),
            )
            .chain(self.slider_list.iter().flat_map(SliderList::parameter_ids))
            .chain(
                self.selector
                    .iter()
                    .filter_map(|selector| selector.option_variants.as_ref())
                    .map(|variants| variants.param_id),
            )
            .chain(
                self.choices
                    .iter()
                    .flatten()
                    .chain(
                        self.variant_bindings()
                            .flat_map(|binding| binding.choices.iter().flatten()),
                    )
                    .flat_map(|choice| choice.settings.iter().map(|setting| setting.param_id)),
            )
            .chain(self.graph.iter().flat_map(|graph| {
                graph
                    .slots
                    .values()
                    .copied()
                    .chain(graph.title_params.iter().copied())
                    .chain(graph.audition_note)
                    .chain(
                        graph
                            .variants
                            .iter()
                            .flat_map(|variant| variant.slots.values().copied()),
                    )
            }))
    }

    /// Every binding the control may edit under some selection or value.
    pub fn variant_bindings(&self) -> impl Iterator<Item = &ControlBinding> {
        self.band_controls
            .iter()
            .chain(self.variants.iter().flatten())
            .chain(
                self.value_variants
                    .iter()
                    .flat_map(|entry| entry.variants.iter().flatten()),
            )
    }
}

/// A page of native parameter controls.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Page {
    pub key: String,
    pub labels: Labels,
    pub columns: u8,
    pub cells: Vec<Cell>,
    /// V2 separators identified by the zero-based column before each gap.
    #[serde(default)]
    pub dividers: Vec<u8>,
    /// Read-only labels in an otherwise empty top half of the control grid.
    #[serde(default)]
    pub headings: Vec<Heading>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct Heading {
    pub col: u8,
    pub row: u8,
    pub cols: u8,
    pub labels: Labels,
}

/// A replacement for a control while a separate Boolean parameter is on.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ParameterAlternate {
    pub when: u32,
    #[serde(flatten)]
    pub binding: ControlBinding,
}

/// The localized name of a MIDI controller accepted by an instrument.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct ControllerLabel {
    pub kind: komponist_model::ControllerKind,
    pub labels: Labels,
}

/// A zero-based enum with localized labels in parameter order and a display permutation.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct HeaderChoice {
    pub param_id: u32,
    pub labels: Labels,
    pub options: Vec<Labels>,
    pub order: Vec<usize>,
}

/// A parsed native descriptor. The raw IPC payload is bounded and parsed independently on
/// both sides before use. Parameter bindings must also pass `validate_params` for the inventory.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct NativeLayout {
    pub header_choice: Option<HeaderChoice>,
    pub default_locale: String,
    locales: Vec<String>,
    pub pages: Vec<Page>,
    pub pad_bank: Option<PadBank>,
    #[serde(default)]
    pub controllers: Vec<ControllerLabel>,
    #[serde(default)]
    author_ids: Option<BTreeMap<String, u32>>,
    #[serde(default)]
    parameter_display: BTreeMap<u32, ParameterDisplay>,
    #[serde(default)]
    parameter_alternates: BTreeMap<u32, ParameterAlternate>,
    #[serde(default)]
    device_data: Vec<DataArray>,
    #[serde(default)]
    value_tables: BTreeMap<String, ValueTable>,
    #[serde(default)]
    parameter_value_tables: BTreeMap<u32, String>,
    #[serde(default)]
    param_groups: Vec<ParamGroup>,
    #[serde(default)]
    group_presets: Vec<GroupPreset>,
    #[serde(skip)]
    eq_band_controls: bool,
    #[serde(skip)]
    cell_selections: bool,
    #[serde(skip)]
    panel_selections: bool,
    metadata: Option<Metadata>,
}

fn check(condition: bool, reason: &'static str) -> Result<(), LayoutError> {
    if condition {
        Ok(())
    } else {
        Err(LayoutError::Invalid(reason))
    }
}

impl NativeLayout {
    pub fn parameter_display(&self, id: u32) -> Option<&ParameterDisplay> {
        self.parameter_display.get(&id)
    }

    pub fn parameter_alternate(&self, id: u32) -> Option<&ParameterAlternate> {
        self.parameter_alternates.get(&id)
    }

    pub fn parameter_alternates(&self) -> impl Iterator<Item = &ParameterAlternate> {
        self.parameter_alternates.values()
    }

    pub fn has_parameter_display(&self) -> bool {
        !self.parameter_display.is_empty()
    }

    pub fn has_eq_band_controls(&self) -> bool {
        self.eq_band_controls
    }

    pub fn has_cell_selections(&self) -> bool {
        self.cell_selections
    }

    /// The value table `key`.
    pub fn value_table(&self, key: &str) -> Option<&ValueTable> {
        self.value_tables.get(key)
    }

    /// The value tables by key, in key order.
    pub fn value_tables(&self) -> impl Iterator<Item = (&str, &ValueTable)> {
        self.value_tables
            .iter()
            .map(|(key, table)| (key.as_str(), table))
    }

    /// The parameters that use value table `key`, in id order.
    pub fn value_table_parameters<'a>(&'a self, key: &'a str) -> impl Iterator<Item = u32> + 'a {
        self.parameter_value_tables
            .iter()
            .filter(move |(_, table)| table.as_str() == key)
            .map(|(&id, _)| id)
    }

    /// The value table of parameter `id`.
    pub fn parameter_value_table(&self, id: u32) -> Option<&ValueTable> {
        self.value_tables.get(self.parameter_value_tables.get(&id)?)
    }

    /// Whether some parameter has a value table.
    pub fn has_value_tables(&self) -> bool {
        !self.parameter_value_tables.is_empty()
    }

    /// The declared device-data arrays, in wire order.
    pub fn device_data(&self) -> &[DataArray] {
        &self.device_data
    }

    /// The wire index and declaration of the array `key`.
    pub fn data_array(&self, key: &str) -> Option<(usize, &DataArray)> {
        self.device_data
            .iter()
            .enumerate()
            .find(|(_, array)| array.key == key)
    }

    /// The layout uses the device-data extension: it declares arrays or an action menu.
    pub fn uses_device_data(&self) -> bool {
        !self.device_data.is_empty()
            || self
                .pages
                .iter()
                .flat_map(|page| &page.cells)
                .any(|cell| cell.widget == Widget::ActionMenu)
    }

    /// The parameter groups, in declared order.
    pub fn param_groups(&self) -> &[ParamGroup] {
        &self.param_groups
    }

    /// The group `key`.
    pub fn param_group(&self, key: &str) -> Option<&ParamGroup> {
        self.param_groups.iter().find(|group| group.key == key)
    }

    /// The group whose part menu page `page` offers.
    pub fn param_group_on_page(&self, page: usize) -> Option<&ParamGroup> {
        self.param_groups
            .iter()
            .find(|group| group.page == Some(page))
    }

    /// The factory presets of group `key`, in declared order.
    pub fn group_presets<'a>(&'a self, key: &'a str) -> impl Iterator<Item = &'a GroupPreset> {
        self.group_presets
            .iter()
            .filter(move |preset| preset.group == key)
    }

    /// The editor uses host-managed audio files for a waveform or its sample pads.
    pub fn has_audio_asset_editor(&self) -> bool {
        self.pad_bank
            .as_ref()
            .is_some_and(|bank| bank.pads.iter().any(|pad| pad.asset_slot.is_some()))
            || self.pages.iter().flat_map(|page| &page.cells).any(|cell| {
                cell.graph
                    .as_ref()
                    .is_some_and(|graph| graph.asset_slot.is_some())
            })
    }

    /// Decode one bounded document, rejecting duplicate object keys even in optional metadata.
    pub fn parse(bytes: &[u8]) -> Result<Self, LayoutError> {
        check(
            !bytes.is_empty() && bytes.len() <= MAX_BYTES as usize,
            "document size",
        )?;
        let Unique(mut value) = serde_json::from_slice(bytes)
            .map_err(|_| LayoutError::Invalid("JSON syntax or duplicate keys"))?;
        check(value.is_object(), "document object")?;
        if let Some(metadata) = value.get("metadata") {
            check(metadata_object(metadata), "plugin metadata")?;
        }
        let mut fractional_trim_supported = false;
        let mut pad_bank_supported = false;
        let mut parameter_display_supported = false;
        let mut conditional_controls_supported = false;
        let mut eq_band_controls_supported = false;
        let mut cell_selections_supported = false;
        let mut panel_selections_supported = false;
        let mut fm_topology_supported = false;
        let mut device_data_supported = false;
        let mut value_tables_supported = false;
        let mut param_lists_supported = false;
        let mut param_grids_supported = false;
        let mut device_canvas_supported = false;
        let mut option_variants_supported = false;
        let mut slider_lists_supported = false;
        let mut tab_sets_supported = false;
        let mut param_groups_supported = false;
        let mut header_supported = false;
        if let Some(caps) = value.get("required_capabilities") {
            let caps = caps
                .as_array()
                .ok_or(LayoutError::Invalid("capability list"))?;
            let mut seen = BTreeSet::new();
            check(
                caps.len() <= MAX_CAPABILITIES
                    && caps.iter().all(|cap| {
                        cap.as_str()
                            .is_some_and(|cap| identifier(cap, true) && seen.insert(cap))
                    }),
                "capability list",
            )?;
            if seen.iter().any(|cap| {
                !matches!(
                    *cap,
                    CAP_SOURCE_FRACTION_TRIM
                        | CAP_PAD_BANK
                        | CAP_PARAMETER_DISPLAY
                        | CAP_CONDITIONAL_CONTROLS
                        | CAP_EQ_BAND_CONTROLS
                        | CAP_CELL_SELECTIONS
                        | CAP_PANEL_SELECTIONS
                        | CAP_FM_TOPOLOGY
                        | CAP_DEVICE_DATA
                        | CAP_VALUE_TABLES
                        | CAP_PARAM_LISTS
                        | CAP_PARAM_GRIDS
                        | CAP_DEVICE_CANVAS
                        | CAP_OPTION_VARIANTS
                        | CAP_SLIDER_LISTS
                        | CAP_HEADER_CHOICE
                        | CAP_SLIDER_TAB_SETS
                        | CAP_PARAM_GROUPS
                )
            }) {
                return Err(LayoutError::Unsupported);
            }
            fractional_trim_supported = seen.contains(CAP_SOURCE_FRACTION_TRIM);
            pad_bank_supported = seen.contains(CAP_PAD_BANK);
            parameter_display_supported = seen.contains(CAP_PARAMETER_DISPLAY);
            conditional_controls_supported = seen.contains(CAP_CONDITIONAL_CONTROLS);
            eq_band_controls_supported = seen.contains(CAP_EQ_BAND_CONTROLS);
            cell_selections_supported = seen.contains(CAP_CELL_SELECTIONS);
            panel_selections_supported = seen.contains(CAP_PANEL_SELECTIONS);
            fm_topology_supported = seen.contains(CAP_FM_TOPOLOGY);
            device_data_supported = seen.contains(CAP_DEVICE_DATA);
            value_tables_supported = seen.contains(CAP_VALUE_TABLES);
            param_lists_supported = seen.contains(CAP_PARAM_LISTS);
            param_grids_supported = seen.contains(CAP_PARAM_GRIDS);
            device_canvas_supported = seen.contains(CAP_DEVICE_CANVAS);
            option_variants_supported = seen.contains(CAP_OPTION_VARIANTS);
            slider_lists_supported = seen.contains(CAP_SLIDER_LISTS);
            header_supported = seen.contains(CAP_HEADER_CHOICE);
            tab_sets_supported = seen.contains(CAP_SLIDER_TAB_SETS);
            param_groups_supported = seen.contains(CAP_PARAM_GROUPS);
        }
        check(
            !param_lists_supported || value_tables_supported,
            "parameter lists require value tables",
        )?;
        check(
            header_supported == value.get("header_choice").is_some_and(Value::is_object)
                && (header_supported || value.get("header_choice").is_none()),
            "header choice capability",
        )?;
        let tables = value.get("value_tables");
        check(
            tables.is_some() == value_tables_supported
                && tables.is_none_or(|tables| {
                    tables.as_object().is_some_and(|tables| {
                        (1..=MAX_VALUE_TABLES).contains(&tables.len())
                            && tables.iter().all(|(key, table)| {
                                identifier(key, true)
                                    && table.is_object()
                                    && table
                                        .get("entries")
                                        .is_some_and(|entries| array_of(entries, Value::is_object))
                                    && table
                                        .get("groups")
                                        .is_none_or(|groups| array_of(groups, Value::is_object))
                                    && table
                                        .get("units")
                                        .is_none_or(|units| array_of(units, Value::is_object))
                            })
                    })
                }),
            "value tables",
        )?;
        let table_parameters = value.get("parameter_value_tables");
        check(
            table_parameters.is_some() == value_tables_supported
                && table_parameters.is_none_or(|entries| {
                    entries.as_object().is_some_and(|entries| {
                        (1..=MAX_AUTHOR_IDS).contains(&entries.len())
                            && entries.iter().all(|(key, table)| {
                                key.parse::<u32>()
                                    .is_ok_and(|id| id != u32::MAX && id.to_string() == *key)
                                    && table.is_string()
                            })
                    })
                }),
            "parameter value tables",
        )?;
        check(
            !panel_selections_supported || cell_selections_supported,
            "panel selections require cell selections",
        )?;
        let max_selection_options = if panel_selections_supported {
            MAX_SELECTION_OPTIONS
        } else {
            MAX_CELL_SELECTION_OPTIONS
        };
        let display = value.get("parameter_display");
        check(
            display.is_some() == parameter_display_supported
                && display.is_none_or(|display| {
                    display.as_object().is_some_and(|entries| {
                        (1..=MAX_AUTHOR_IDS).contains(&entries.len())
                            && entries.iter().all(|(key, entry)| {
                                key.parse::<u32>()
                                    .is_ok_and(|id| id != u32::MAX && id.to_string() == *key)
                                    && entry.is_object()
                            })
                    })
                }),
            "parameter display map",
        )?;
        if let Some(alternates) = value.get("parameter_alternates") {
            check(
                conditional_controls_supported
                    && alternates.as_object().is_some_and(|entries| {
                        (1..=MAX_AUTHOR_IDS).contains(&entries.len())
                            && entries.keys().all(|key| {
                                key.parse::<u32>().is_ok_and(|id| id.to_string() == *key)
                            })
                    }),
                "parameter alternates",
            )?;
        }
        if let Some(arrays) = value.get("device_data") {
            check(
                device_data_supported
                    && arrays.as_array().is_some_and(|arrays| {
                        (1..=MAX_DATA_ARRAYS).contains(&arrays.len())
                            && arrays.iter().all(|array| {
                                array.is_object()
                                    && array
                                        .get("modes")
                                        .is_none_or(|modes| array_of(modes, Value::is_object))
                                    && array
                                        .get("rows")
                                        .is_none_or(|rows| array_of(rows, Value::is_object))
                            })
                    }),
                "device data arrays",
            )?;
        }
        if let Some(bank) = value.get("pad_bank") {
            check(
                bank.is_object()
                    && bank.get("presentation").is_none_or(Value::is_string)
                    && bank["pads"].as_array().is_some_and(|pads| {
                        (1..=MAX_PADS).contains(&pads.len())
                            && pads.iter().all(|pad| {
                                pad.is_object()
                                    && pad.get("name").is_none_or(Value::is_object)
                                    && pad.get("note_name").is_none_or(Value::is_object)
                                    && pad.get("articulations").is_none_or(|notes| {
                                        notes.as_array().is_some_and(|notes| {
                                            notes.len() <= MAX_PAD_ARTICULATIONS
                                                && notes.iter().all(|note| {
                                                    note.is_object() && note["name"].is_object()
                                                })
                                        })
                                    })
                            })
                    }),
                "pad bank object",
            )?;
        }
        let groups = value.get("param_groups");
        check(
            groups.is_some() == param_groups_supported
                && groups.is_none_or(|groups| {
                    groups.as_array().is_some_and(|groups| {
                        (1..=MAX_PARAM_GROUPS).contains(&groups.len())
                            && groups.iter().all(|group| {
                                group.is_object()
                                    && group["name"].is_object()
                                    && group["params"].as_array().is_some_and(|params| {
                                        (1..=MAX_AUTHOR_IDS).contains(&params.len())
                                    })
                            })
                    })
                }),
            "parameter groups",
        )?;
        check(
            value.get("group_presets").is_none_or(|presets| {
                param_groups_supported
                    && presets.as_array().is_some_and(|presets| {
                        presets.len() <= MAX_GROUP_PRESETS
                            && presets.iter().all(|preset| {
                                preset.is_object()
                                    && preset["name"].is_object()
                                    && preset.get("values").is_none_or(|values| {
                                        values.as_array().is_some_and(|values| {
                                            values.len() <= MAX_AUTHOR_IDS
                                                && values.iter().all(Value::is_object)
                                        })
                                    })
                            })
                    })
            }),
            "group presets",
        )?;
        // Serde also accepts positional structs and externally tagged enum objects. The contract
        // requires named objects and string tags, while allowing unknown object members.
        if let Some(pages) = value.get_mut("pages").and_then(Value::as_array_mut) {
            for page in pages {
                let page = page
                    .as_object_mut()
                    .ok_or(LayoutError::Invalid("page object"))?;
                if let Some(headings) = page.get("headings") {
                    check(
                        headings.as_array().is_some_and(|items| {
                            items.len() <= 14 && items.iter().all(Value::is_object)
                        }),
                        "page headings",
                    )?;
                }
                if let Some(cells) = page.get_mut("cells").and_then(Value::as_array_mut) {
                    for cell in cells {
                        let cell = cell
                            .as_object_mut()
                            .ok_or(LayoutError::Invalid("cell object"))?;
                        if !eq_band_controls_supported
                            && let Some(choices) =
                                cell.get_mut("choices").and_then(Value::as_array_mut)
                        {
                            for choice in choices.iter_mut().filter_map(Value::as_object_mut) {
                                choice.remove("full_labels");
                            }
                        }
                        let widget = cell
                            .get("widget")
                            .and_then(Value::as_str)
                            .ok_or(LayoutError::Invalid("widget tag"))?;
                        let band_controls = cell.get("band_controls");
                        check(
                            band_controls.is_none_or(|bindings| {
                                eq_band_controls_supported
                                    && bindings.as_array().is_some_and(|bindings| {
                                        (1..=8).contains(&bindings.len())
                                            && bindings.iter().all(control_binding_object)
                                    })
                            }),
                            "EQ band controls",
                        )?;
                        let variants = cell.get("variants");
                        check(
                            cell.get("selector").is_none_or(|selector| {
                                cell_selections_supported
                                    && selector.is_object()
                                    && selector.get("shared").is_none_or(|shared| {
                                        shared.as_bool() == Some(false)
                                            || panel_selections_supported
                                    })
                                    && selector.get("option_variants").is_none_or(|variants| {
                                        option_variants::option_variants_object(
                                            variants,
                                            option_variants_supported,
                                        )
                                    })
                            }) && cell.get("follows").is_none_or(|follows| {
                                cell_selections_supported && follows.is_string()
                            }) && variants.is_none_or(|bindings| {
                                cell_selections_supported
                                    && bindings.as_array().is_some_and(|bindings| {
                                        (2..=max_selection_options).contains(&bindings.len())
                                            && bindings.iter().all(|binding| {
                                                binding.is_null() || control_binding_object(binding)
                                            })
                                            && bindings.iter().any(control_binding_object)
                                    })
                            }),
                            "cell selections",
                        )?;
                        let value_variants = cell.get("value_variants");
                        check(
                            value_variants.is_none_or(|entries| {
                                conditional_controls_supported
                                    && entries.as_array().is_some_and(|entries| {
                                        (1..=max_selection_options).contains(&entries.len())
                                            && entries.iter().all(|entry| {
                                                entry.is_object()
                                                    && entry["param_id"].is_u64()
                                                    && entry["variants"].as_array().is_some_and(
                                                        |bindings| {
                                                            (2..=MAX_VALUE_VARIANTS)
                                                                .contains(&bindings.len())
                                                                && bindings.iter().all(|binding| {
                                                                    binding.is_null()
                                                                        || control_binding_object(
                                                                            binding,
                                                                        )
                                                                })
                                                                && bindings
                                                                    .iter()
                                                                    .any(control_binding_object)
                                                        },
                                                    )
                                            })
                                    })
                            }),
                            "value variants",
                        )?;
                        check(
                            if band_controls.is_some()
                                || variants.is_some()
                                || value_variants.is_some()
                                || matches!(
                                    widget,
                                    "graph"
                                        | "canvas"
                                        | "meter_gr"
                                        | "pad_grid"
                                        | "selector"
                                        | "dropdown_selector"
                                        | "column_selector"
                                        | "action_menu"
                                        | "param_list"
                                        | "param_grid"
                                        | "slider_list"
                                )
                            {
                                !cell.contains_key("param_id")
                            } else {
                                cell.get("param_id").is_some_and(Value::is_u64)
                            },
                            "parameter ID",
                        )?;
                        check(
                            cell.get("reduction_tap").is_none_or(Value::is_string),
                            "reduction tap key",
                        )?;
                        check(
                            (widget == "slider_list") == cell.contains_key("slider_list")
                                && cell.get("slider_list").is_none_or(|list| {
                                    slider_list::slider_list_object(
                                        list,
                                        slider_lists_supported,
                                        tab_sets_supported,
                                    )
                                }),
                            "slider list",
                        )?;
                        check(
                            (widget == "param_list") == cell.contains_key("param_list")
                                && cell.get("param_list").is_none_or(|list| {
                                    param_lists_supported
                                        && list.is_object()
                                        && list["labels"].is_object()
                                        && list["row_labels"].is_object()
                                        && list.get("row_text").is_none_or(Value::is_object)
                                        && list.get("columns").is_some_and(|columns| {
                                            array_of(columns, |column| {
                                                column.is_object() && column["labels"].is_object()
                                            })
                                        })
                                        && list.get("rows").is_some_and(|rows| {
                                            array_of(rows, |row| array_of(row, Value::is_u64))
                                        })
                                }),
                            "parameter list",
                        )?;
                        check(
                            (widget == "param_grid") == cell.contains_key("param_grid")
                                && cell.get("param_grid").is_none_or(|grid| {
                                    let labels = |value: &Value| array_of(value, Value::is_object);
                                    param_grids_supported
                                        && grid.is_object()
                                        && grid["labels"].is_object()
                                        && grid.get("title_param").is_none_or(Value::is_u64)
                                        && grid.get("selects").is_none_or(Value::is_string)
                                        && grid.get("row_labels").is_some_and(labels)
                                        && grid.get("columns").is_some_and(|columns| {
                                            array_of(columns, |column| {
                                                column.is_object()
                                                    && column["labels"].is_object()
                                                    && column
                                                        .get("names")
                                                        .is_none_or(Value::is_object)
                                            })
                                        })
                                        && grid.get("kinds").is_some_and(|kinds| {
                                            array_of(kinds, |kind| {
                                                kind.is_object()
                                                    && kind["names"].is_object()
                                                    && kind
                                                        .get("marks")
                                                        .is_none_or(Value::is_object)
                                                    && kind.get("tone").is_none_or(Value::is_string)
                                            })
                                        })
                                        && grid.get("cells").is_some_and(|rows| {
                                            array_of(rows, |row| {
                                                array_of(row, |cell| {
                                                    cell.is_null()
                                                        || cell.as_array().is_some_and(|pair| {
                                                            pair.len() == 2
                                                                && pair.iter().all(Value::is_u64)
                                                        })
                                                })
                                            })
                                        })
                                }),
                            "parameter grid",
                        )?;
                        check(
                            (widget == "action_menu")
                                == (cell.contains_key("key") || cell.contains_key("actions"))
                                && (widget != "action_menu"
                                    || device_data_supported
                                        && cell.get("key").is_some_and(Value::is_string)
                                        && cell.get("actions").is_some_and(|lists| {
                                            array_of(lists, |list| {
                                                array_of(list, |action| {
                                                    action.is_object()
                                                        && action["id"].is_u64()
                                                        && action["labels"].is_object()
                                                })
                                            })
                                        })),
                            "action menu",
                        )?;
                        check(
                            cell.get("disabled_by").is_none_or(|binding| {
                                conditional_controls_supported && binding.is_u64()
                            }) && cell.get("enabled_when").is_none_or(|condition| {
                                conditional_controls_supported
                                    && condition.is_object()
                                    && condition["param_id"].is_u64()
                                    && condition["min"].is_number()
                                    && condition["max"].is_number()
                            }),
                            "conditional control binding",
                        )?;
                        if let Some(graph) = cell.get("graph") {
                            check(
                                graph.is_object()
                                    && graph["kind"].is_string()
                                    && graph["name"].is_object()
                                    && graph["description"].is_object()
                                    && graph.get("slots").is_none_or(Value::is_object)
                                    && graph.get("signal_taps").is_none_or(Value::is_object)
                                    && graph
                                        .get("title_params")
                                        .is_none_or(|ids| array_of(ids, Value::is_u64)),
                                "graph object",
                            )?;
                            check(
                                graph.get("data").is_none_or(|data| {
                                    device_data_supported
                                        && data
                                            .as_object()
                                            .is_some_and(|data| data.values().all(Value::is_string))
                                }) && graph.get("actions").is_none_or(|actions| {
                                    device_data_supported && actions.is_string()
                                }),
                                "graph device data",
                            )?;
                            check(
                                graph.get("variants").is_none_or(|variants| {
                                    cell_selections_supported
                                        && variants.as_array().is_some_and(|variants| {
                                            (2..=max_selection_options).contains(&variants.len())
                                                && variants.iter().all(|variant| {
                                                    variant.is_object()
                                                        && variant
                                                            .get("slots")
                                                            .is_none_or(Value::is_object)
                                                        && variant.get("data").is_none_or(|data| {
                                                            device_data_supported
                                                                && data.as_object().is_some_and(
                                                                    |data| {
                                                                        data.values()
                                                                            .all(Value::is_string)
                                                                    },
                                                                )
                                                        })
                                                })
                                        })
                                }),
                                "graph binding variants",
                            )?;
                            check(
                                eq_band_controls_supported
                                    || (graph
                                        .get("select_band")
                                        .is_none_or(|select| select.as_bool() == Some(false))
                                        && (graph["kind"] != "eq"
                                            || graph["slots"].get("spectrum_enabled").is_none())),
                                "EQ band controls capability",
                            )?;
                        }
                        if let Some(canvas) = cell.get("canvas") {
                            check(
                                canvas::canvas_object(
                                    canvas,
                                    device_canvas_supported,
                                    fm_topology_supported,
                                ),
                                "canvas object",
                            )?;
                        }
                        check(cell.get("half").is_none_or(Value::is_string), "half tag")?;
                        check(
                            cell.get("labels").is_none_or(Value::is_object)
                                && cell.get("card_labels").is_none_or(Value::is_object),
                            "cell labels",
                        )?;
                        if let Some(choices) = cell.get("choices") {
                            check(choice_objects(choices), "choice objects")?;
                        }
                    }
                }
            }
        }
        if let Some(author_ids) = value.get("author_ids") {
            check(
                author_ids.as_object().is_some_and(|map| {
                    (1..=MAX_AUTHOR_IDS).contains(&map.len())
                        && map.keys().all(|id| valid_author_id(id))
                }),
                "author ID map",
            )?;
        }
        let mut layout: Self =
            serde_json::from_value(value).map_err(|_| LayoutError::Invalid("document fields"))?;
        layout.eq_band_controls = eq_band_controls_supported;
        layout.cell_selections = cell_selections_supported;
        layout.panel_selections = panel_selections_supported;
        check(
            layout.pad_bank.is_some() == pad_bank_supported,
            "pad bank capability",
        )?;
        check(
            layout.uses_device_data() == device_data_supported,
            "device data capability",
        )?;
        check(
            layout
                .pages
                .iter()
                .flat_map(|page| &page.cells)
                .any(|cell| cell.widget == Widget::ParamList)
                == param_lists_supported,
            "parameter list capability",
        )?;
        check(
            layout
                .pages
                .iter()
                .flat_map(|page| &page.cells)
                .any(|cell| cell.widget == Widget::ParamGrid)
                == param_grids_supported,
            "parameter grid capability",
        )?;
        layout.complete_table_labels()?;
        layout.validate_geometry()?;
        check(
            fractional_trim_supported
                || !layout
                    .pages
                    .iter()
                    .flat_map(|page| &page.cells)
                    .filter_map(|cell| cell.graph.as_ref())
                    .any(|graph| graph.trim_unit == Some(TrimUnit::SourceFraction)),
            "waveform source fraction capability",
        )?;
        if let Some(author_ids) = &layout.author_ids {
            let mut seen = BTreeSet::new();
            check(
                author_ids
                    .values()
                    .all(|id| *id != u32::MAX && seen.insert(id)),
                "ambiguous author ID map",
            )?;
        }
        Ok(layout)
    }

    /// Optional author IDs to live CLAP parameter numbers. Call after validating
    /// the layout against the authoritative inventory.
    pub fn author_ids(&self) -> Option<&BTreeMap<String, u32>> {
        self.author_ids.as_ref()
    }

    pub fn has_canvas(&self) -> bool {
        self.pages
            .iter()
            .flat_map(|page| &page.cells)
            .any(|cell| cell.canvas.is_some())
    }

    pub fn localized_plugin(&self) -> Option<LocalizedPlugin> {
        let metadata = self.metadata.as_ref()?;
        Some(LocalizedPlugin {
            default_locale: self.default_locale.clone(),
            names: metadata.names.clone(),
            descriptions: metadata.descriptions.clone(),
        })
    }

    fn locale_set(&self) -> BTreeSet<String> {
        self.locales
            .iter()
            .map(|tag| tag.to_ascii_lowercase())
            .collect()
    }

    fn validate_metadata(&self, locales: &BTreeSet<String>) -> Result<(), LayoutError> {
        if let Some(metadata) = &self.metadata {
            self.validate_labels(&metadata.names, locales, true)?;
            if !metadata.descriptions.is_empty() {
                self.validate_labels(&metadata.descriptions, locales, true)?;
            }
        }
        Ok(())
    }

    fn validate_geometry(&self) -> Result<(), LayoutError> {
        check(
            self.parameter_display.values().all(ParameterDisplay::valid),
            "parameter display range",
        )?;
        let locales = self.locale_set();
        check(
            (1..=8).contains(&self.locales.len())
                && self.locales.iter().all(|tag| locale_tag(tag))
                && locales.len() == self.locales.len()
                && locale_tag(&self.default_locale)
                && locales.contains(&self.default_locale.to_ascii_lowercase()),
            "locale tags",
        )?;
        if let Some(choice) = &self.header_choice {
            let count = choice.options.len();
            check(
                (2..=8).contains(&count)
                    && choice.order.len() == count
                    && choice
                        .order
                        .iter()
                        .copied()
                        .collect::<BTreeSet<_>>()
                        .into_iter()
                        .eq(0..count),
                "header choice order",
            )?;
            self.validate_labels(&choice.labels, &locales, true)?;
            for labels in &choice.options {
                self.validate_labels(labels, &locales, true)?;
            }
        }
        if let Some(bank) = &self.pad_bank {
            self.validate_pad_bank(bank, &locales)?;
        } else {
            check(
                (1..=PageLimit::Standard.max_pages()).contains(&self.pages.len()),
                "page count",
            )?;
        }
        self.validate_metadata(&locales)?;
        let mut controller_kinds = std::collections::HashSet::new();
        for controller in &self.controllers {
            check(
                !matches!(controller.kind, komponist_model::ControllerKind::Cc(number) if number > 127)
                    && controller_kinds.insert(controller.kind),
                "controller kinds",
            )?;
            self.validate_labels(&controller.labels, &locales, true)?;
        }
        self.validate_param_groups(&locales)?;
        self.validate_device_data(&locales)?;
        self.validate_value_tables(&locales)?;
        for display in self.parameter_display.values() {
            for labels in [
                &display.unit_labels,
                &display.minimum_label,
                &display.maximum_label,
            ]
            .into_iter()
            .flatten()
            .chain(display.step_labels.values())
            {
                self.validate_labels(labels, &locales, true)?;
            }
        }
        for (&id, alternate) in &self.parameter_alternates {
            let binding = &alternate.binding;
            check(
                id != alternate.when
                    && id != binding.param_id
                    && alternate.when != binding.param_id
                    && self.parameter_alternate(binding.param_id).is_none()
                    && self.pages.iter().flat_map(|page| &page.cells).any(|cell| {
                        matches!(
                            cell.widget,
                            Widget::Knob | Widget::KnobLarge | Widget::Number
                        ) && (cell.param_id == Some(id)
                            || cell
                                .variant_bindings()
                                .any(|binding| binding.param_id == id))
                    }),
                "alternate requires a distinct knob or number binding",
            )?;
            check(
                binding.card_labels.is_none(),
                "card labels of a parameter alternate",
            )?;
            if let Some(labels) = &binding.labels {
                self.validate_labels(labels, &locales, true)?;
            }
            if binding.choices.is_some() {
                self.validate_control_choices(
                    Widget::Segment,
                    binding.choices.as_deref(),
                    &locales,
                )?;
            }
        }
        let mut keys = BTreeSet::new();
        let mut canvas_keys = BTreeSet::new();
        let mut action_ids = BTreeSet::new();
        let max_columns = 14;
        let max_selection_options = if self.panel_selections {
            MAX_SELECTION_OPTIONS
        } else {
            MAX_CELL_SELECTION_OPTIONS
        };
        let mut shared_counts = BTreeMap::new();
        // Every selector of the panel (key → option count) and the links to check against them.
        let mut panel_selectors = BTreeMap::new();
        let mut links = Vec::new();
        // The shared selectors parameter grids select, with their row counts.
        let mut grid_selects = Vec::new();
        for page in &self.pages {
            check(
                identifier(&page.key, false) && keys.insert(&page.key),
                "page key",
            )?;
            self.validate_labels(&page.labels, &locales, true)?;
            check(
                (1..=max_columns).contains(&page.columns)
                    && (1..=6 * usize::from(max_columns)).contains(&page.cells.len()),
                "page dimensions",
            )?;
            let mut dividers = BTreeSet::new();
            check(
                page.dividers
                    .iter()
                    .all(|&col| col < page.columns - 1 && dividers.insert(col)),
                "page dividers",
            )?;
            let mut slots = [[0u8; 14]; 3];
            for heading in &page.headings {
                self.validate_labels(&heading.labels, &locales, true)?;
                check(
                    heading.row < 3
                        && heading.cols > 0
                        && heading.col.saturating_add(heading.cols) <= page.columns,
                    "heading geometry",
                )?;
                let start = usize::from(heading.col);
                let end = start + usize::from(heading.cols);
                for slot in &mut slots[usize::from(heading.row)][start..end] {
                    check(*slot == 0, "overlapping headings")?;
                    *slot = 1;
                }
            }
            let mut selections = page
                .cells
                .iter()
                .filter_map(|cell| cell.graph.as_ref().filter(|graph| graph.select_band));
            let selection = selections.next();
            check(
                selections.next().is_none(),
                "one selectable EQ graph per page",
            )?;
            let mut selectors = BTreeMap::new();
            let mut carrier_cells = BTreeSet::new();
            // Action menu key → the selector it follows.
            let mut menus = BTreeMap::new();
            for cell in page
                .cells
                .iter()
                .filter(|cell| cell.widget == Widget::ActionMenu)
            {
                let key = cell.key.as_deref().unwrap_or_default();
                check(
                    identifier(key, false) && menus.insert(key, cell.follows.as_deref()).is_none(),
                    "action menu key",
                )?;
            }
            for selector in page.cells.iter().filter_map(|cell| cell.selector.as_ref()) {
                check(
                    identifier(&selector.key, false)
                        && (2..=max_selection_options).contains(&selector.options.len())
                        && selectors
                            .insert(selector.key.as_str(), selector.options.len())
                            .is_none(),
                    "selection key or options",
                )?;
                self.validate_option_variants(selector, &locales)?;
                if selector.shared {
                    let count = selector.options.len();
                    check(
                        shared_counts
                            .insert(selector.key.as_str(), count)
                            .is_none_or(|previous| previous == count),
                        "shared selector option count",
                    )?;
                }
                self.validate_labels(&selector.labels, &locales, true)?;
                for labels in &selector.options {
                    self.validate_labels(labels, &locales, true)?;
                }
                let mut previous = None;
                for heading in &selector.option_headings {
                    check(
                        usize::from(heading.before) < selector.options.len()
                            && previous.is_none_or(|before| before < heading.before),
                        "selector option headings",
                    )?;
                    previous = Some(heading.before);
                    self.validate_labels(&heading.labels, &locales, true)?;
                }
                panel_selectors
                    .entry(selector.key.as_str())
                    .or_insert(selector.options.len());
                if let Some(linked) = &selector.linked {
                    check(
                        self.panel_selections && *linked != selector.key,
                        "linked selector",
                    )?;
                    links.push((linked.as_str(), selector.options.len()));
                }
            }
            check(
                page.cells.iter().all(|cell| {
                    cell.selector.as_ref().is_none_or(|selector| {
                        selector.option_headings.is_empty()
                            || cell.widget == Widget::DropdownSelector
                    })
                }),
                "selector option headings",
            )?;
            for (cell_index, cell) in page.cells.iter().enumerate() {
                if cell.expand_knobs {
                    check(
                        cell.widget == Widget::Dropdown
                            && cell.half.is_none()
                            && cell.follows.is_none()
                            && cell.value_variants.len() == 1
                            && [1, 2].iter().all(|offset| {
                                page.cells.iter().any(|other| {
                                    other.widget == Widget::Knob
                                        && other.row == cell.row
                                        && other.col.checked_add(*offset) == Some(cell.col)
                                })
                            }),
                        "expanding knob pair",
                    )?;
                }
                let (min, max, half, rows) = match cell.widget {
                    Widget::Knob => (1, 1, false, 1..=1),
                    Widget::KnobLarge => (2, 2, false, 1..=1),
                    Widget::Number => (1, 2, true, 1..=1),
                    Widget::Dropdown | Widget::ActionMenu => (2, 2, !cell.expand_knobs, 1..=1),
                    Widget::DropdownSelector => (2, max_columns, true, 1..=1),
                    Widget::Segment | Widget::ToggleButton | Widget::Selector => {
                        (1, max_columns, true, 1..=1)
                    }
                    Widget::Graph | Widget::Canvas => (1, max_columns, false, 1..=3),
                    Widget::ColumnSelector => (2, 8, false, 1..=3),
                    Widget::MeterGr => (1, 1, false, 3..=3),
                    Widget::MiniFader => (1, 1, false, 1..=3),
                    Widget::PadGrid => (1, max_columns, false, 1..=3),
                    Widget::ParamList => (4, max_columns, false, 3..=3),
                    Widget::ParamGrid => (3, max_columns, false, 3..=3),
                    Widget::SliderList => (2, max_columns, false, 1..=3),
                };
                let half_graph = cell.widget == Widget::Graph && cell.half == Some(Half::Top);
                check(
                    rows.contains(&cell.rows)
                        && cell.row.saturating_add(cell.rows) <= 3
                        && (half_graph || cell.half.is_some() == half)
                        && (min..=max).contains(&cell.cols)
                        && cell.col.saturating_add(cell.cols) <= page.columns,
                    "cell geometry",
                )?;
                if let Some(driver) = cell.disabled_by {
                    check(
                        matches!(cell.widget, Widget::Knob | Widget::KnobLarge)
                            && cell.param_id != Some(driver)
                            && page.cells.iter().any(|control| {
                                control.widget == Widget::ToggleButton
                                    && control.param_id == Some(driver)
                            }),
                        "conditional control requires a separate toggle on the same page",
                    )?;
                }
                if let Some(condition) = cell.enabled_when {
                    check(
                        matches!(
                            cell.widget,
                            Widget::Knob
                                | Widget::KnobLarge
                                | Widget::Number
                                | Widget::Segment
                                | Widget::ToggleButton
                                | Widget::Dropdown
                                | Widget::MiniFader
                                | Widget::ActionMenu
                        ) && condition.min.is_finite()
                            && condition.max.is_finite()
                            && condition.min <= condition.max
                            && cell.param_id != Some(condition.param_id)
                            && cell
                                .variant_bindings()
                                .all(|binding| binding.param_id != condition.param_id),
                        "conditional control range",
                    )?;
                }
                if cell.widget == Widget::ColumnSelector {
                    check(
                        cell_index == 0
                            && cell.selector.as_ref().is_some_and(|selector| {
                                selector.options.len() == usize::from(cell.cols)
                            }),
                        "column selector overlay",
                    )?;
                } else {
                    let rows = &mut slots[usize::from(cell.row)..usize::from(cell.row + cell.rows)];
                    let last = rows.len() - 1;
                    for (index, row) in rows.iter_mut().enumerate() {
                        let mask = match cell.half {
                            Some(Half::Top) if index == last => 1,
                            Some(Half::Bottom) => 2,
                            _ => 3,
                        };
                        for slot in
                            &mut row[usize::from(cell.col)..usize::from(cell.col + cell.cols)]
                        {
                            check(*slot & mask == 0, "overlapping cells")?;
                            *slot |= mask;
                        }
                    }
                }
                if let Some(labels) = &cell.labels {
                    self.validate_labels(labels, &locales, false)?;
                }
                if let Some(labels) = &cell.card_labels {
                    self.validate_labels(labels, &locales, false)?;
                    check(
                        cell.param_id.is_some() || cell.variant_bindings().next().is_some(),
                        "card labels without a parameter control",
                    )?;
                }
                self.validate_selection(cell, &selectors, &locales)?;
                self.validate_value_variants(cell, &selectors, &locales)?;
                check(
                    cell.widget == Widget::ActionMenu
                        || cell.key.is_none() && cell.actions.is_empty(),
                    "action menu",
                )?;
                if !cell.band_controls.is_empty() {
                    self.validate_band_controls(cell, selection, &locales)?;
                } else if cell.variants.is_empty() && cell.value_variants.is_empty() {
                    self.validate_control_choices(cell.widget, cell.choices.as_deref(), &locales)?;
                }
                check(
                    if cell.widget == Widget::MeterGr {
                        cell.reduction_tap
                            .as_deref()
                            .is_some_and(crate::signal_taps::valid_key)
                    } else {
                        cell.reduction_tap.is_none()
                    },
                    "reduction tap binding",
                )?;
                if cell.widget == Widget::Graph {
                    check(
                        cell.param_id.is_none() && cell.labels.is_none(),
                        "graph binding",
                    )?;
                    check(cell.canvas.is_none(), "unexpected canvas")?;
                    let graph = cell
                        .graph
                        .as_ref()
                        .ok_or(LayoutError::Invalid("missing graph"))?;
                    self.validate_labels(&graph.name, &locales, true)?;
                    self.validate_labels(&graph.description, &locales, true)?;
                    check(
                        match graph.kind {
                            GraphKind::Eq => {
                                graph.bands.is_some_and(|count| (1..=8).contains(&count))
                            }
                            _ => graph.bands.is_none(),
                        } && match graph.kind {
                            GraphKind::Lfo => {
                                graph.points.is_some_and(|count| (2..=16).contains(&count))
                            }
                            _ => graph.points.is_none(),
                        },
                        "graph dimensions",
                    )?;
                    check(
                        (graph.kind != GraphKind::Xy || graph.slots.len() == 2)
                            && graph.slots.keys().all(|slot| graph.has_slot(slot))
                            && graph.title_params.len() <= MAX_TITLE_PARAMS,
                        "graph slots",
                    )?;
                    let values_bound = graph.data.contains_key("values")
                        || !graph.variants.is_empty()
                            && graph
                                .variants
                                .iter()
                                .all(|variant| variant.data.contains_key("values"));
                    check(
                        graph.data.keys().all(|role| graph.has_data_role(role))
                            && graph.data_keys().all(|key| self.data_array(key).is_some())
                            && (!matches!(graph.kind, GraphKind::Steps | GraphKind::SampleGrid)
                                || values_bound),
                        "graph data binding",
                    )?;
                    check(
                        graph.actions.as_deref().is_none_or(|key| {
                            matches!(graph.kind, GraphKind::Steps | GraphKind::SampleGrid)
                                && menus.get(key) == Some(&cell.follows.as_deref())
                        }),
                        "graph action menu",
                    )?;
                    if graph.select_band {
                        check(
                            graph.kind == GraphKind::Eq
                                && (1..=graph.bands.unwrap_or_default()).all(|band| {
                                    ["freq", "gain", "q", "on", "type"].into_iter().all(|slot| {
                                        graph.slots.contains_key(&format!("b{band}_{slot}"))
                                    })
                                }),
                            "selectable EQ graph slots",
                        )?;
                    }
                    if graph.slots.contains_key("spectrum_enabled") {
                        check(
                            graph.signal_taps.contains_key("spectrum"),
                            "spectrum switch without tap",
                        )?;
                    }
                    check(
                        graph.asset_slot.is_none() || graph.kind == GraphKind::Waveform,
                        "graph asset slot",
                    )?;
                    check(
                        !graph.waveform_markers
                            || graph.kind == GraphKind::Waveform && graph.asset_slot.is_some(),
                        "waveform markers require an asset slot",
                    )?;
                    check(
                        !graph.waveform_toolbar
                            || graph.kind == GraphKind::Waveform
                                && graph.asset_slot.is_some()
                                && cell.cols >= 6,
                        "waveform toolbar requires an asset slot and six columns",
                    )?;
                    if let Some(hidden) = graph.waveform_slice_controls {
                        check(
                            graph.waveform_markers
                                && graph.waveform_toolbar
                                && graph.audition_note.is_some()
                                && graph.slots.contains_key("start")
                                && graph.slots.contains_key("end")
                                && cell.row == 0
                                && cell.rows == 2
                                && cell.cols == 10
                                && hidden.iter().copied().collect::<BTreeSet<_>>().len() == 3
                                && hidden.iter().all(|&id| {
                                    page.cells.iter().any(|other| other.param_id == Some(id))
                                })
                                && page.cells.iter().all(|other| {
                                    let horizontal = (cell.col..cell.col + cell.cols).any(|col| {
                                        (other.col..other.col.saturating_add(other.cols))
                                            .contains(&col)
                                    });
                                    let row_after = other.row.saturating_add(other.rows) > 2;
                                    let is_trim = other.row == 2
                                        && other.half == Some(Half::Top)
                                        && other.col.saturating_add(other.cols) <= cell.col + 2;
                                    !horizontal
                                        || !row_after
                                        || is_trim
                                        || other.param_id.is_some_and(|id| hidden.contains(&id))
                                }),
                            "waveform slice control geometry",
                        )?;
                    }
                    check(
                        graph.audition_note.is_none()
                            || graph.kind == GraphKind::Waveform && graph.asset_slot.is_some(),
                        "waveform audition requires an asset slot",
                    )?;
                    check(
                        graph.trim_unit.is_none()
                            || graph.kind == GraphKind::Waveform
                                && (graph.trim_unit != Some(TrimUnit::SourceFraction)
                                    || graph.asset_slot.is_some()),
                        "waveform trim unit",
                    )?;
                    check(
                        graph.signal_taps.iter().all(|(role, name)| {
                            crate::signal_taps::valid_key(name)
                                && match (graph.kind, role.as_str()) {
                                    (GraphKind::Eq | GraphKind::Filter, "spectrum")
                                    | (GraphKind::Compressor | GraphKind::GrHistory, "level")
                                    | (GraphKind::GrHistory, "reduction") => true,
                                    (GraphKind::Waveform, "playhead") => graph.asset_slot.is_some(),
                                    (GraphKind::Steps, "playheads") => true,
                                    _ => false,
                                }
                        }),
                        "graph signal taps",
                    )?;
                } else if cell.widget == Widget::Canvas {
                    self.validate_canvas(
                        page,
                        cell,
                        &selectors,
                        &mut canvas_keys,
                        &mut carrier_cells,
                        &locales,
                    )?;
                } else if cell.widget == Widget::ActionMenu {
                    check(
                        cell.param_id.is_none()
                            && cell.graph.is_none()
                            && cell.canvas.is_none()
                            && cell.choices.is_none()
                            && cell.variants.is_empty()
                            && cell.band_controls.is_empty()
                            && cell.disabled_by.is_none()
                            && cell.labels.is_some(),
                        "action menu binding",
                    )?;
                    let labels = cell.labels.as_ref().expect("checked menu labels");
                    self.validate_labels(labels, &locales, true)?;
                    let lists = cell
                        .follows
                        .as_deref()
                        .map_or(Some(1), |key| selectors.get(key).copied());
                    check(
                        lists == Some(cell.actions.len())
                            && cell
                                .actions
                                .iter()
                                .all(|list| (1..=MAX_ACTIONS).contains(&list.len())),
                        "action menu lists",
                    )?;
                    for action in cell.actions.iter().flatten() {
                        self.validate_labels(&action.labels, &locales, true)?;
                        check(action_ids.insert(action.id), "duplicate action ID")?;
                    }
                } else if cell.widget == Widget::ParamList {
                    self.validate_param_list(cell, &locales)?;
                } else if cell.widget == Widget::SliderList {
                    let options = match (&cell.selector, cell.follows.as_deref()) {
                        (Some(selector), _) => Some(selector.options.len()),
                        (None, Some(key)) => selectors.get(key).copied(),
                        (None, None) => Some(1),
                    };
                    self.validate_slider_list(cell, options, &locales)?;
                } else if cell.widget == Widget::ParamGrid {
                    let grid = self.validate_param_grid(cell, &locales)?;
                    if let Some(key) = &grid.selects {
                        grid_selects.push((key.as_str(), grid.row_labels.len()));
                    }
                } else if matches!(
                    cell.widget,
                    Widget::MeterGr
                        | Widget::PadGrid
                        | Widget::Selector
                        | Widget::DropdownSelector
                        | Widget::ColumnSelector
                ) {
                    check(
                        (cell.widget != Widget::PadGrid || self.pad_bank.is_some())
                            && cell.param_id.is_none()
                            && cell.labels.is_none()
                            && cell.graph.is_none()
                            && cell.canvas.is_none(),
                        "display binding",
                    )?;
                } else {
                    check(
                        (cell.param_id.is_some() || cell.variant_bindings().next().is_some())
                            && cell.graph.is_none()
                            && cell.canvas.is_none(),
                        "control binding",
                    )?;
                }
            }
        }
        check(
            links.iter().all(|(linked, count)| {
                panel_selectors
                    .get(linked)
                    .is_some_and(|options| options <= count)
            }),
            "linked selector",
        )?;
        check(
            grid_selects
                .iter()
                .all(|(key, rows)| shared_counts.get(key) == Some(rows)),
            "parameter grid selector",
        )
    }

    /// Fills in the full texts a document left out: the prefix of the entry's innermost group
    /// with one, then its menu text, in every language either has.
    fn complete_table_labels(&mut self) -> Result<(), LayoutError> {
        // The sizes and the texts the full labels are made of first: a document within the byte
        // limit could otherwise make the host copy one long prefix into thousands of entries, or
        // into more locales than a layout may have.
        let locales = self.locale_set();
        check(
            (1..=8).contains(&self.locales.len()) && locales.len() == self.locales.len(),
            "locale tags",
        )?;
        for table in self.value_tables.values() {
            check(
                table.entries.len() <= MAX_TABLE_ENTRIES && table.groups.len() <= MAX_TABLE_GROUPS,
                "value table",
            )?;
            for labels in table
                .entries
                .iter()
                .filter_map(|entry| entry.menu_labels.as_ref())
                .chain(
                    table
                        .groups
                        .iter()
                        .filter_map(|group| group.prefix.as_ref()),
                )
            {
                self.validate_labels(labels, &locales, true)?;
            }
        }
        let default = self.default_locale.clone();
        for table in self.value_tables.values_mut() {
            for index in 0..table.entries.len() {
                if !table.entries[index].labels.is_empty() {
                    continue;
                }
                let prefix = table
                    .path(index)
                    .into_iter()
                    .rev()
                    .find_map(|group| table.groups.get(group)?.prefix.as_ref())
                    .cloned();
                let entry = &mut table.entries[index];
                let (Some(prefix), Some(menu)) = (prefix, entry.menu_labels.as_ref()) else {
                    return Err(LayoutError::Invalid("value table entry labels"));
                };
                // One label per locale, however the two maps spell its tag („DE“, „de“).
                let mut tags: BTreeMap<String, &String> = BTreeMap::new();
                for tag in prefix.keys().chain(menu.keys()) {
                    tags.entry(tag.to_ascii_lowercase()).or_insert(tag);
                }
                entry.labels = tags
                    .into_values()
                    .map(|tag| {
                        let text = |labels: &Labels| {
                            localized_label(labels, tag, &default)
                                .unwrap_or_default()
                                .to_owned()
                        };
                        (tag.clone(), text(&prefix) + &text(menu))
                    })
                    .collect();
            }
        }
        Ok(())
    }

    fn validate_value_tables(&self, locales: &BTreeSet<String>) -> Result<(), LayoutError> {
        for table in self.value_tables.values() {
            let groups = table.groups.len();
            check(
                (2..=MAX_TABLE_ENTRIES).contains(&table.entries.len())
                    && groups <= MAX_TABLE_GROUPS
                    && table.units.len() <= MAX_TABLE_UNITS
                    && table
                        .groups
                        .iter()
                        .enumerate()
                        .all(|(index, group)| group.parent.is_none_or(|p| usize::from(p) < index))
                    && (0..groups).all(|group| table.group_chain(group).count() <= MAX_TABLE_DEPTH)
                    && table.entries.iter().all(|entry| {
                        entry.group.is_none_or(|g| usize::from(g) < groups)
                            && entry
                                .unit
                                .is_none_or(|u| usize::from(u) < table.units.len())
                    })
                    && table
                        .units
                        .iter()
                        .all(|unit| unit.max().is_finite() && unit.max() > 0.0),
                "value table",
            )?;
            // A group holds an entry, and its entries (its subgroups' included) follow each other,
            // so it stands in its parent's menu in one place.
            let paths: Vec<Vec<usize>> = (0..table.entries.len()).map(|e| table.path(e)).collect();
            for group in 0..groups {
                let inside: Vec<usize> = (0..paths.len())
                    .filter(|&entry| paths[entry].contains(&group))
                    .collect();
                check(
                    inside
                        .first()
                        .zip(inside.last())
                        .is_some_and(|(first, last)| last - first + 1 == inside.len()),
                    "value table groups",
                )?;
            }
            for entry in &table.entries {
                self.validate_labels(&entry.labels, locales, true)?;
                if let Some(labels) = &entry.menu_labels {
                    self.validate_labels(labels, locales, true)?;
                }
            }
            for group in &table.groups {
                self.validate_labels(&group.labels, locales, true)?;
                if let Some(prefix) = &group.prefix {
                    self.validate_labels(prefix, locales, true)?;
                }
            }
        }
        check(
            self.parameter_value_tables
                .values()
                .all(|key| self.value_tables.contains_key(key))
                && self
                    .value_tables
                    .keys()
                    .all(|key| self.parameter_value_tables.values().any(|used| used == key)),
            "value table references",
        )
    }

    fn validate_param_list(
        &self,
        cell: &Cell,
        locales: &BTreeSet<String>,
    ) -> Result<(), LayoutError> {
        let list = cell
            .param_list
            .as_ref()
            .ok_or(LayoutError::Invalid("missing parameter list"))?;
        check(
            cell.param_id.is_none()
                && cell.labels.is_none()
                && cell.graph.is_none()
                && cell.canvas.is_none()
                && cell.choices.is_none()
                && cell.selector.is_none()
                && cell.follows.is_none()
                && cell.variant_bindings().next().is_none()
                && cell.value_variants.is_empty(),
            "parameter list binding",
        )?;
        let columns = list.columns.len();
        let mut ids = BTreeSet::new();
        check(
            (1..=MAX_LIST_VISIBLE_ROWS).contains(&list.visible_rows)
                && (1..=MAX_LIST_ROWS).contains(&list.rows.len())
                && list
                    .rows
                    .len()
                    .div_ceil(usize::from(list.visible_rows.max(1)))
                    <= MAX_LIST_PAGES
                && (1..=MAX_LIST_COLUMNS).contains(&columns)
                && list.columns[0].kind == ListColumnKind::Choice
                && list.columns.iter().all(|column| {
                    (1..=32).contains(&column.weight)
                        && match column.kind {
                            ListColumnKind::Choice => column.unit_from.is_none(),
                            ListColumnKind::Bipolar => column.unit_from.is_none_or(|from| {
                                list.columns
                                    .get(usize::from(from))
                                    .is_some_and(|other| other.kind == ListColumnKind::Choice)
                            }),
                        }
                })
                && list.rows.iter().all(|row| {
                    row.len() == columns && row.iter().all(|&id| id != u32::MAX && ids.insert(id))
                }),
            "parameter list",
        )?;
        self.validate_labels(&list.labels, locales, true)?;
        self.validate_labels(&list.row_labels, locales, true)?;
        check(
            list.row_labels
                .values()
                .all(|text| list_template(text, columns, true))
                && list.row_text.as_ref().is_none_or(|labels| {
                    labels
                        .values()
                        .all(|text| list_template(text, columns, false))
                }),
            "parameter list texts",
        )?;
        if let Some(labels) = &list.row_text {
            self.validate_labels(labels, locales, true)?;
        }
        for column in &list.columns {
            self.validate_labels(&column.labels, locales, true)?;
        }
        Ok(())
    }

    /// Checks the grid of `cell` apart from the selector it selects, and returns it.
    fn validate_param_grid<'c>(
        &self,
        cell: &'c Cell,
        locales: &BTreeSet<String>,
    ) -> Result<&'c ParamGrid, LayoutError> {
        let grid = cell
            .param_grid
            .as_ref()
            .ok_or(LayoutError::Invalid("missing parameter grid"))?;
        check(
            cell.param_id.is_none()
                && cell.labels.is_none()
                && cell.graph.is_none()
                && cell.canvas.is_none()
                && cell.choices.is_none()
                && cell.selector.is_none()
                && cell.follows.is_none()
                && cell.param_list.is_none()
                && cell.disabled_by.is_none()
                && cell.enabled_when.is_none()
                && cell.variant_bindings().next().is_none()
                && cell.value_variants.is_empty(),
            "parameter grid binding",
        )?;
        let columns = grid.columns.len();
        let mut ids = BTreeSet::new();
        check(
            (1..=MAX_GRID_ROWS).contains(&grid.row_labels.len())
                && (1..=MAX_GRID_COLUMNS).contains(&columns)
                && (1..=MAX_GRID_KINDS).contains(&grid.kinds.len())
                && grid.cells.len() == grid.row_labels.len()
                && grid.cells.iter().all(|row| {
                    row.len() == columns
                        && row.iter().flatten().all(|&(id, kind)| {
                            id != u32::MAX && usize::from(kind) < grid.kinds.len() && ids.insert(id)
                        })
                })
                && grid.cells.iter().flatten().any(Option::is_some)
                && grid
                    .selects
                    .as_deref()
                    .is_none_or(|key| self.panel_selections && identifier(key, false)),
            "parameter grid",
        )?;
        let title = if grid.title_param.is_some() {
            &["0"][..]
        } else {
            &[]
        };
        check(
            grid.labels
                .values()
                .all(|text| grid_template(text, title, None))
                && grid.kinds.iter().all(|kind| {
                    kind.names
                        .values()
                        .all(|text| grid_template(text, &["row", "column"], Some("row")))
                })
                && grid
                    .row_labels
                    .iter()
                    .chain(grid.columns.iter().map(|column| &column.labels))
                    .chain(
                        grid.columns
                            .iter()
                            .filter_map(|column| column.names.as_ref()),
                    )
                    .chain(grid.kinds.iter().filter_map(|kind| kind.marks.as_ref()))
                    .flat_map(|labels| labels.values())
                    .all(|text| !text.contains(['{', '}'])),
            "parameter grid texts",
        )?;
        for labels in std::iter::once(&grid.labels)
            .chain(&grid.row_labels)
            .chain(grid.columns.iter().map(|column| &column.labels))
            .chain(
                grid.columns
                    .iter()
                    .filter_map(|column| column.names.as_ref()),
            )
            .chain(grid.kinds.iter().map(|kind| &kind.names))
            .chain(grid.kinds.iter().filter_map(|kind| kind.marks.as_ref()))
        {
            self.validate_labels(labels, locales, true)?;
        }
        Ok(grid)
    }

    fn validate_device_data(&self, locales: &BTreeSet<String>) -> Result<(), LayoutError> {
        let mut keys = BTreeSet::new();
        let mut total = 0;
        for array in &self.device_data {
            total += usize::from(array.len);
            let span =
                usize::try_from(i32::from(array.max) - i32::from(array.min) + 1).unwrap_or(0);
            check(
                identifier(&array.key, true)
                    && keys.insert(array.key.as_str())
                    && (1..=MAX_DATA_VALUES).contains(&usize::from(array.len))
                    && array.min < array.max
                    && (array.min..=array.max).contains(&array.default)
                    && (array.modes.is_empty()
                        || (2..=MAX_DATA_MODES).contains(&array.modes.len())
                            && array.modes.iter().all(|mode| {
                                array.min <= mode.min
                                    && mode.min < mode.max
                                    && mode.max <= array.max
                            }))
                    && if array.style == Some(DataStyle::Rows) {
                        span <= MAX_DATA_ROWS && array.rows.len() == span
                    } else {
                        array.rows.is_empty()
                    },
                "device data array",
            )?;
            for labels in &array.rows {
                self.validate_labels(labels, locales, true)?;
            }
        }
        check(total <= MAX_DATA_TOTAL_VALUES, "device data size")
    }

    fn validate_selection(
        &self,
        cell: &Cell,
        selectors: &BTreeMap<&str, usize>,
        locales: &BTreeSet<String>,
    ) -> Result<(), LayoutError> {
        let graph_variants = cell
            .graph
            .as_ref()
            .map_or(&[][..], |graph| graph.variants.as_slice());
        check(
            if cell.widget == Widget::SliderList {
                // A slider list may carry its own selector, drawn as tabs, or follow one.
                cell.selector.is_none() || cell.follows.is_none()
            } else {
                cell.selector.is_some()
                    == matches!(
                        cell.widget,
                        Widget::Selector | Widget::DropdownSelector | Widget::ColumnSelector
                    )
            },
            "selector binding",
        )?;
        let Some(key) = &cell.follows else {
            return check(
                cell.variants.is_empty() && graph_variants.is_empty(),
                "variants require a selector",
            );
        };
        let count = selectors
            .get(key.as_str())
            .ok_or(LayoutError::Invalid("missing selector"))?;
        check(
            cell.selector.is_none()
                && cell.param_id.is_none()
                && (cell.labels.is_none() || cell.widget == Widget::ActionMenu)
                && cell.choices.is_none()
                && cell.disabled_by.is_none()
                && cell.band_controls.is_empty(),
            "mixed selection bindings",
        )?;
        if let Some(graph) = &cell.graph {
            check(
                cell.variants.is_empty()
                    && matches!(
                        graph.kind,
                        GraphKind::Envelope
                            | GraphKind::LfoShape
                            | GraphKind::Wavetable
                            | GraphKind::Steps
                            | GraphKind::SampleGrid
                    )
                    && (graph.kind != GraphKind::Wavetable || *count == 2)
                    && graph_variants.len() == *count
                    && graph_variants.iter().all(|variant| {
                        !(variant.slots.is_empty() && variant.data.is_empty())
                            && variant
                                .slots
                                .keys()
                                .all(|slot| graph.has_slot(slot) && !graph.slots.contains_key(slot))
                            && variant.data.keys().all(|role| {
                                graph.has_data_role(role) && !graph.data.contains_key(role)
                            })
                    })
                    && graph_variants.windows(2).all(|pair| {
                        pair[0].slots.keys().eq(pair[1].slots.keys())
                            && pair[0].data.keys().eq(pair[1].data.keys())
                    }),
                "graph variant slots",
            )?;
            for variant in graph_variants {
                if let Some(name) = &variant.name {
                    self.validate_labels(name, locales, true)?;
                }
            }
        } else if matches!(cell.widget, Widget::ActionMenu | Widget::SliderList)
            || !cell.value_variants.is_empty()
        {
            // The menu's and the slider list's lists are checked with them, value variants on
            // their own.
            check(cell.variants.is_empty(), "control variants")?;
        } else {
            check(
                cell.variants.len() == *count && cell.variants.iter().any(Option::is_some),
                "control variants",
            )?;
            for binding in cell.variants.iter().flatten() {
                for labels in [&binding.labels, &binding.card_labels]
                    .into_iter()
                    .flatten()
                {
                    self.validate_labels(labels, locales, false)?;
                }
                self.validate_control_choices(cell.widget, binding.choices.as_deref(), locales)?;
            }
        }
        Ok(())
    }

    /// A control with bindings by the value of a separate parameter: one entry, or one per option
    /// of the selector it follows, each with a binding for at least one value; nothing else binds
    /// it.
    fn validate_value_variants(
        &self,
        cell: &Cell,
        selectors: &BTreeMap<&str, usize>,
        locales: &BTreeSet<String>,
    ) -> Result<(), LayoutError> {
        if cell.value_variants.is_empty() {
            return Ok(());
        }
        let entries = match &cell.follows {
            Some(key) => selectors.get(key.as_str()).copied(),
            None => Some(1),
        };
        check(
            matches!(
                cell.widget,
                Widget::Knob
                    | Widget::KnobLarge
                    | Widget::Number
                    | Widget::Segment
                    | Widget::ToggleButton
                    | Widget::Dropdown
                    | Widget::MiniFader
            ) && cell.param_id.is_none()
                && cell.labels.is_none()
                && cell.choices.is_none()
                && cell.variants.is_empty()
                && cell.band_controls.is_empty()
                && cell.disabled_by.is_none()
                && entries == Some(cell.value_variants.len())
                && cell.value_variants.iter().all(|entry| {
                    (2..=MAX_VALUE_VARIANTS).contains(&entry.variants.len())
                        && entry.variants.iter().any(Option::is_some)
                        && entry
                            .variants
                            .iter()
                            .flatten()
                            .all(|binding| binding.param_id != entry.param_id)
                }),
            "value variants",
        )?;
        for binding in cell
            .value_variants
            .iter()
            .flat_map(|entry| entry.variants.iter().flatten())
        {
            for labels in [&binding.labels, &binding.card_labels]
                .into_iter()
                .flatten()
            {
                self.validate_labels(labels, locales, false)?;
            }
            self.validate_control_choices(cell.widget, binding.choices.as_deref(), locales)?;
        }
        Ok(())
    }

    fn validate_control_choices(
        &self,
        widget: Widget,
        choices: Option<&[Choice]>,
        locales: &BTreeSet<String>,
    ) -> Result<(), LayoutError> {
        if matches!(widget, Widget::Segment | Widget::Dropdown) {
            let choices = choices.ok_or(LayoutError::Invalid("missing choices"))?;
            check((2..=16).contains(&choices.len()), "choice count")?;
            for choice in choices {
                check(
                    choice.settings.len() <= MAX_CHOICE_SETTINGS
                        && choice
                            .settings
                            .iter()
                            .all(|setting| setting.value.is_finite())
                        && (widget == Widget::Dropdown || choice.settings.is_empty()),
                    "choice settings",
                )?;
                self.validate_labels(&choice.labels, locales, true)?;
                if let Some(labels) = &choice.full_labels {
                    self.validate_labels(labels, locales, true)?;
                }
            }
        } else {
            check(choices.is_none(), "unexpected choices")?;
        }
        Ok(())
    }

    fn validate_band_controls(
        &self,
        cell: &Cell,
        graph: Option<&Graph>,
        locales: &BTreeSet<String>,
    ) -> Result<(), LayoutError> {
        let graph = graph.ok_or(LayoutError::Invalid(
            "band controls require a selectable EQ graph",
        ))?;
        let roles: &[&str] = match cell.widget {
            Widget::Knob | Widget::KnobLarge => &["freq", "gain", "q"],
            Widget::ToggleButton => &["on"],
            Widget::Segment => &["type"],
            _ => &[],
        };
        check(
            cell.param_id.is_none()
                && cell.labels.is_none()
                && cell.choices.is_none()
                && cell.disabled_by.is_none()
                && cell.band_controls.len() == usize::from(graph.bands.unwrap_or_default())
                && roles.iter().any(|role| {
                    cell.band_controls
                        .iter()
                        .enumerate()
                        .all(|(index, binding)| {
                            graph.slots.get(&format!("b{}_{role}", index + 1))
                                == Some(&binding.param_id)
                        })
                }),
            "invalid EQ band control binding",
        )?;
        for binding in &cell.band_controls {
            check(
                binding.card_labels.is_none(),
                "card labels of a band control",
            )?;
            if let Some(labels) = &binding.labels {
                self.validate_labels(labels, locales, false)?;
            }
            self.validate_control_choices(cell.widget, binding.choices.as_deref(), locales)?;
            if let Some(choices) = &binding.choices {
                check(
                    choices.len() == 5 && choices[0].value == 0,
                    "EQ band type choices",
                )?;
            }
        }
        Ok(())
    }

    /// Groups have unique keys and disjoint parameters, offer their menu on distinct pages, and
    /// every preset names a group and sets only its parameters, each at most once.
    fn validate_param_groups(&self, locales: &BTreeSet<String>) -> Result<(), LayoutError> {
        let mut keys = BTreeSet::new();
        let mut params = BTreeSet::new();
        let mut pages = BTreeSet::new();
        for group in &self.param_groups {
            self.validate_labels(&group.name, locales, true)?;
            check(
                identifier(&group.key, false)
                    && keys.insert(group.key.as_str())
                    && group
                        .params
                        .iter()
                        .all(|&id| id != u32::MAX && params.insert(id))
                    && group
                        .page
                        .is_none_or(|page| page < self.pages.len() && pages.insert(page)),
                "parameter group bindings",
            )?;
        }
        for preset in &self.group_presets {
            self.validate_labels(&preset.name, locales, true)?;
            let group = self
                .param_group(&preset.group)
                .ok_or(LayoutError::Invalid("group preset group"))?;
            let mut set = BTreeSet::new();
            check(
                preset.values.iter().all(|value| {
                    value.value.is_finite()
                        && group.params.contains(&value.param_id)
                        && set.insert(value.param_id)
                }),
                "group preset values",
            )?;
        }
        Ok(())
    }

    fn validate_pad_bank(
        &self,
        bank: &PadBank,
        locales: &BTreeSet<String>,
    ) -> Result<(), LayoutError> {
        check(
            self.pages.len() == bank.pads.len() + bank.first_pad_page()
                && (1..=MAX_PADS).contains(&self.pages.len())
                && !bank.pads.is_empty(),
            "pad bank page count",
        )?;
        // Only a tab bank's header page switch leads back to an overview page.
        check(
            !bank.overview || bank.presentation == PadPresentation::Tabs,
            "pad bank overview",
        )?;
        let mut notes = BTreeSet::new();
        check(
            bank.pads.iter().all(|pad| {
                pad.articulations.len() <= MAX_PAD_ARTICULATIONS
                    && pad.notes().all(|note| note < 128 && notes.insert(note))
            }),
            "pad bank notes",
        )?;
        for pad in &bank.pads {
            check(
                pad.asset_slot.is_some() || pad.name.is_some(),
                "pad bank names",
            )?;
            for name in [&pad.name, &pad.note_name].into_iter().flatten() {
                self.validate_labels(name, locales, true)?;
            }
            for articulation in &pad.articulations {
                self.validate_labels(&articulation.name, locales, true)?;
            }
        }
        let mut slots = BTreeSet::new();
        check(
            bank.pads.iter().all(|pad| {
                pad.asset_slot
                    .is_none_or(|slot| slot != u32::MAX && slots.insert(slot))
            }) && bank
                .activity_tap
                .as_deref()
                .is_none_or(crate::signal_taps::valid_key)
                && (bank.follow_param.is_none() || bank.activity_tap.is_some()),
            "pad bank bindings",
        )?;
        let follow_toggle = |page: &Page| {
            bank.follow_param.is_none_or(|id| {
                page.cells
                    .iter()
                    .any(|cell| cell.widget == Widget::ToggleButton && cell.param_id == Some(id))
            })
        };
        if bank.presentation == PadPresentation::Tabs {
            // The header's page switch shows the pads; a page draws no pad grid of its own.
            for page in &self.pages {
                check(
                    page.cells.iter().all(|cell| cell.widget != Widget::PadGrid)
                        && follow_toggle(page),
                    "pad tab bindings",
                )?;
            }
            return Ok(());
        }
        let mut geometry = None;
        for page in &self.pages {
            let mut grids = page
                .cells
                .iter()
                .filter(|cell| cell.widget == Widget::PadGrid);
            let grid = grids
                .next()
                .ok_or(LayoutError::Invalid("missing pad grid"))?;
            let position = (grid.col, grid.row, grid.cols, grid.rows);
            let columns = usize::from(grid.cols);
            let rows = usize::from(grid.rows);
            check(
                grids.next().is_none()
                    && geometry.is_none_or(|previous| previous == position)
                    && columns > 0
                    && bank.pads.len().div_ceil(columns) == rows
                    && follow_toggle(page),
                "pad grid bindings",
            )?;
            geometry = Some(position);
        }
        Ok(())
    }

    fn validate_labels(
        &self,
        labels: &Labels,
        locales: &BTreeSet<String>,
        default: bool,
    ) -> Result<(), LayoutError> {
        let mut seen = BTreeSet::new();
        check(
            !labels.is_empty()
                && labels.iter().all(|(tag, text)| {
                    let tag = tag.to_ascii_lowercase();
                    locales.contains(&tag)
                        && seen.insert(tag)
                        && text.len() <= 128
                        && !text.trim().is_empty()
                        && !text.chars().any(char::is_control)
                })
                && (!default || seen.contains(&self.default_locale.to_ascii_lowercase())),
            "labels",
        )
    }

    /// Validate every binding against the live CLAP inventory, including duplicate IDs.
    pub fn validate_params(&self, params: &[ParamInfo]) -> Result<(), LayoutError> {
        let mut ids = BTreeMap::new();
        for p in params {
            check(
                p.id != u32::MAX && ids.insert(p.id, p).is_none(),
                "ambiguous parameter IDs",
            )?;
        }
        if let Some(author_ids) = &self.author_ids {
            check(
                author_ids.len() == ids.len() && author_ids.values().all(|id| ids.contains_key(id)),
                "author ID map inventory mismatch",
            )?;
        }
        if let Some(choice) = &self.header_choice {
            let param = ids
                .get(&choice.param_id)
                .ok_or(LayoutError::Invalid("unknown header parameter"))?;
            check(
                param.flags & (param_flags::STEPPED | param_flags::ENUM)
                    == param_flags::STEPPED | param_flags::ENUM
                    && param.flags
                        & (param_flags::HIDDEN | param_flags::READ_ONLY | param_flags::BYPASS)
                        == 0
                    && param.min == 0.0
                    && param.max == f64::from(param.step_count)
                    && param.step_count as usize == choice.options.len() - 1,
                "header enum inventory",
            )?;
        }
        for alternate in self.parameter_alternates() {
            let toggle = ids
                .get(&alternate.when)
                .ok_or(LayoutError::Invalid("unknown alternate toggle"))?;
            let binding = &alternate.binding;
            let param = ids
                .get(&binding.param_id)
                .ok_or(LayoutError::Invalid("unknown alternate parameter"))?;
            check(
                toggle.is_toggle()
                    && toggle.flags
                        & (param_flags::ENUM | param_flags::HIDDEN | param_flags::BYPASS)
                        == 0
                    && param.flags
                        & (param_flags::HIDDEN | param_flags::READ_ONLY | param_flags::BYPASS)
                        == 0
                    && param.min.is_finite()
                    && param.max.is_finite()
                    && param.min < param.max,
                "alternate parameter inventory",
            )?;
            if let Some(choices) = &binding.choices {
                check(
                    param.flags & (param_flags::STEPPED | param_flags::ENUM)
                        == param_flags::STEPPED | param_flags::ENUM
                        && param.min == 0.0
                        && param.step_count == (choices.len() - 1) as u32
                        && param.max == f64::from(param.step_count)
                        && choices
                            .iter()
                            .enumerate()
                            .all(|(i, choice)| i as i32 == choice.value),
                    "alternate enum values",
                )?;
            }
        }
        for (&id, display) in &self.parameter_display {
            let param = ids
                .get(&id)
                .ok_or(LayoutError::Invalid("unknown parameter display ID"))?;
            check(
                (param.min, param.max, param.step_count)
                    == (
                        0.0,
                        f64::from(display.steps.unwrap_or(1)),
                        display.steps.unwrap_or(0),
                    )
                    && (param.default - display.wire_default()).abs() <= f64::from(f32::EPSILON)
                    && self.pages.iter().flat_map(|page| &page.cells).any(|cell| {
                        cell.parameter_ids().any(|bound| bound == id)
                            || self
                                .parameter_alternates()
                                .any(|alternate| alternate.binding.param_id == id)
                    }),
                "normalized parameter display",
            )?;
        }
        for (&id, key) in &self.parameter_value_tables {
            let p = ids
                .get(&id)
                .ok_or(LayoutError::Invalid("unknown value table parameter"))?;
            let entries = self.value_tables[key].entries.len();
            check(
                p.flags & (param_flags::STEPPED | param_flags::ENUM)
                    == param_flags::STEPPED | param_flags::ENUM
                    && p.min == 0.0
                    && p.step_count as usize + 1 == entries
                    && p.max == f64::from(p.step_count)
                    // Entry n is CLAP step n: a display may not rescale it.
                    && !self.parameter_display.contains_key(&id)
                    && self
                        .pages
                        .iter()
                        .flat_map(|page| &page.cells)
                        .any(|cell| cell.parameter_ids().any(|bound| bound == id)),
                "value table parameter",
            )?;
        }
        for &id in self.param_groups.iter().flat_map(|group| &group.params) {
            let p = ids
                .get(&id)
                .ok_or(LayoutError::Invalid("unknown parameter group ID"))?;
            check(
                p.flags & (param_flags::HIDDEN | param_flags::READ_ONLY | param_flags::BYPASS) == 0
                    && p.min.is_finite()
                    && p.max.is_finite()
                    && p.min < p.max,
                "unsupported parameter group parameter",
            )?;
        }
        for value in self.group_presets.iter().flat_map(|preset| &preset.values) {
            let p = ids[&value.param_id];
            check(
                (p.min..=p.max).contains(&value.value),
                "group preset value outside its parameter",
            )?;
        }
        for cell in self.pages.iter().flat_map(|page| &page.cells) {
            let audition_note = cell.graph.as_ref().and_then(|graph| graph.audition_note);
            let spectrum_enabled = cell
                .graph
                .as_ref()
                .and_then(|graph| graph.slots.get("spectrum_enabled"))
                .copied();
            let fractional_trim = cell
                .graph
                .as_ref()
                .is_some_and(|graph| graph.trim_unit == Some(TrimUnit::SourceFraction));
            for id in cell.parameter_ids() {
                let p = ids
                    .get(&id)
                    .ok_or(LayoutError::Invalid("unknown parameter ID"))?;
                check(
                    p.flags & (param_flags::HIDDEN | param_flags::READ_ONLY | param_flags::BYPASS)
                        == 0
                        && p.min.is_finite()
                        && p.max.is_finite()
                        && p.min < p.max,
                    "unsupported parameter",
                )?;
                if Some(id) == audition_note {
                    check(
                        p.min == 0.0
                            && p.max == 127.0
                            && p.step_count == 127
                            && p.flags & param_flags::STEPPED != 0,
                        "waveform audition note range",
                    )?;
                }
                if Some(id) == spectrum_enabled {
                    check(
                        p.is_toggle() && p.flags & param_flags::ENUM == 0,
                        "spectrum switch requires a Boolean parameter",
                    )?;
                }
                if fractional_trim
                    && cell
                        .graph
                        .as_ref()
                        .is_some_and(|graph| graph.slots.values().any(|&slot| slot == id))
                {
                    check(
                        p.min == 0.0 && p.max == 1.0 && p.flags & param_flags::STEPPED == 0,
                        "waveform source fraction range",
                    )?;
                }
            }
            if let Some(graph) = &cell.graph {
                let bindings: Vec<_> = if graph.variants.is_empty() {
                    vec![(graph.slots.get("mode"), graph.data.get("values"))]
                } else {
                    graph
                        .variants
                        .iter()
                        .map(|variant| {
                            (
                                variant.slots.get("mode").or(graph.slots.get("mode")),
                                variant.data.get("values").or(graph.data.get("values")),
                            )
                        })
                        .collect()
                };
                for (mode, values) in bindings {
                    let modes = values
                        .and_then(|key| self.data_array(key))
                        .map_or(0, |(_, array)| array.modes.len());
                    if let (Some(mode), true) = (mode, modes > 0) {
                        let p = ids[mode];
                        check(
                            p.flags & param_flags::STEPPED != 0
                                && p.min == 0.0
                                && p.step_count as usize + 1 == modes,
                            "data modes require a matching stepped mode parameter",
                        )?;
                    }
                }
            }
            if let Some(list) = &cell.param_list {
                for row in &list.rows {
                    for (column, &id) in list.columns.iter().zip(row) {
                        let p = ids[&id];
                        match column.kind {
                            ListColumnKind::Choice => check(
                                self.parameter_value_tables.contains_key(&id),
                                "a choice column needs value tables",
                            )?,
                            ListColumnKind::Bipolar => {
                                let symmetric = match self.parameter_display(id) {
                                    Some(display) => {
                                        let (min, max) = display.range();
                                        display.steps.is_none() && min == -max
                                    }
                                    None => p.min == -p.max,
                                };
                                check(
                                    p.flags & param_flags::STEPPED == 0 && symmetric,
                                    "a bipolar column needs a range symmetric around zero",
                                )?;
                            }
                        }
                    }
                }
            }
            if let Some(grid) = &cell.param_grid {
                for id in grid.parameter_ids() {
                    let p = ids[&id];
                    check(
                        p.is_toggle() && p.flags & param_flags::ENUM == 0
                            || p.flags & param_flags::STEPPED == 0
                                && self.parameter_display(id).is_none_or(|d| d.steps.is_none()),
                        "a grid cell needs a continuous or a Boolean parameter",
                    )?;
                }
            }
            if let Some(driver) = cell.disabled_by {
                check(
                    ids[&driver].flags & param_flags::ENUM == 0,
                    "conditional control requires a Boolean parameter",
                )?;
            }
            if let Some(condition) = cell.enabled_when {
                let p = ids[&condition.param_id];
                check(
                    condition.max >= p.min && condition.min <= p.max,
                    "conditional control range outside its parameter",
                )?;
            }
            for entry in &cell.value_variants {
                let p = ids[&entry.param_id];
                check(
                    p.flags & param_flags::STEPPED != 0
                        && p.step_count as usize + 1 == entry.variants.len(),
                    "value variants require one binding per value of a stepped parameter",
                )?;
            }
            option_variants::validate_option_variant_params(cell.selector.as_ref(), &ids)?;
            slider_list::validate_slider_rows(cell, &ids)?;
            for setting in cell
                .choices
                .iter()
                .flatten()
                .chain(
                    cell.variant_bindings()
                        .flat_map(|binding| binding.choices.iter().flatten()),
                )
                .flat_map(|choice| &choice.settings)
            {
                let p = ids[&setting.param_id];
                check(
                    (p.min..=p.max).contains(&setting.value),
                    "choice setting outside its parameter",
                )?;
            }
            let bindings = cell
                .param_id
                .into_iter()
                .map(|id| (id, cell.choices.as_deref()))
                .chain(
                    cell.variant_bindings()
                        .map(|binding| (binding.param_id, binding.choices.as_deref())),
                );
            for (id, choices) in bindings {
                let p = ids[&id];
                if cell.widget == Widget::ToggleButton {
                    check(p.is_toggle(), "toggle range")?;
                }
                if let Some(choices) = choices {
                    check((2..=16).contains(&choices.len()), "choice count")?;
                    check(
                        choices.iter().all(|choice| {
                            choice.settings.iter().all(|setting| {
                                setting.param_id != id || f64::from(choice.value) == setting.value
                            })
                        }),
                        "choice setting changes its own parameter",
                    )?;
                    let steps = choices.len() as u32 - 1;
                    check(
                        p.flags & (param_flags::STEPPED | param_flags::ENUM)
                            == param_flags::STEPPED | param_flags::ENUM
                            && p.step_count == steps
                            && choices
                                .last()
                                .is_some_and(|choice| p.max == f64::from(choice.value))
                            && choices
                                .iter()
                                .enumerate()
                                .all(|(i, choice)| f64::from(choice.value) == p.min + i as f64),
                        "enum values",
                    )?;
                }
            }
        }
        Ok(())
    }

    /// Resolve exact language, primary language and then the document default.
    pub fn label<'a>(&self, labels: &'a Labels, requested: &str) -> Option<&'a str> {
        localized_label(labels, requested, &self.default_locale)
    }

    /// The localized name of parameter `id`: the `labels` of the first control binding it that
    /// has some (a cell, a variant, a band control, then an alternate), `None` for the CLAP name.
    /// It names the parameter in every view; a cell's `card_labels` only change the card.
    pub fn parameter_labels(&self, id: u32) -> Option<&Labels> {
        if let Some(header) = &self.header_choice
            && header.param_id == id
        {
            return Some(&header.labels);
        }
        self.pages
            .iter()
            .flat_map(|page| &page.cells)
            .find_map(|cell| {
                if cell.param_id == Some(id) {
                    cell.labels.as_ref()
                } else {
                    cell.variant_bindings()
                        .filter(|binding| binding.param_id == id)
                        .find_map(|binding| binding.labels.as_ref())
                }
            })
            .or_else(|| {
                self.parameter_alternates()
                    .map(|alternate| &alternate.binding)
                    .filter(|binding| binding.param_id == id)
                    .find_map(|binding| binding.labels.as_ref())
            })
            .or_else(|| {
                self.pages
                    .iter()
                    .flat_map(|page| &page.cells)
                    .filter_map(|cell| cell.slider_list.as_ref())
                    .flat_map(|list| list.sections.iter().flatten())
                    .flat_map(|section| &section.rows)
                    .filter(|row| row.param_id == id)
                    .find_map(|row| row.labels.as_ref())
            })
    }

    /// The name in `requested`. Explicit control labels take precedence over names
    /// composed from a parameter grid or list. A grid uses its accessible cell name;
    /// a list joins the numbered row name and the column title.
    pub fn parameter_name(&self, id: u32, requested: &str) -> Option<Cow<'_, str>> {
        let label = |labels| self.label(labels, requested);
        if let Some(name) = self.parameter_labels(id).and_then(label) {
            return Some(Cow::Borrowed(name));
        }
        let name = self
            .pages
            .iter()
            .flat_map(|page| &page.cells)
            .find_map(|cell| {
                if let Some(grid) = &cell.param_grid {
                    let (row, column, kind) =
                        grid.cells.iter().enumerate().find_map(|(row, cells)| {
                            cells.iter().enumerate().find_map(|(column, cell)| {
                                let (parameter, kind) = (*cell)?;
                                (parameter == id).then_some((row, column, usize::from(kind)))
                            })
                        })?;
                    let row = label(grid.row_labels.get(row)?)?;
                    let column = grid.columns.get(column)?;
                    let column = label(column.names.as_ref().unwrap_or(&column.labels))?;
                    let template = label(&grid.kinds.get(kind)?.names)?;
                    Some(template.replace("{row}", row).replace("{column}", column))
                } else if let Some(list) = &cell.param_list {
                    let (row, column) = list.rows.iter().enumerate().find_map(|(row, ids)| {
                        ids.iter()
                            .position(|&parameter| parameter == id)
                            .map(|column| (row, column))
                    })?;
                    let row = label(&list.row_labels)?.replace("{n}", &(row + 1).to_string());
                    let column = label(&list.columns.get(column)?.labels)?;
                    Some(format!("{row} · {column}"))
                } else {
                    None
                }
            })?;
        Some(Cow::Owned(name))
    }
}

fn array_of(value: &Value, item: impl Fn(&Value) -> bool) -> bool {
    value.as_array().is_some_and(|items| items.iter().all(item))
}

fn choice_objects(value: &Value) -> bool {
    value.as_array().is_some_and(|choices| {
        choices.iter().all(|choice| {
            choice.is_object()
                && choice.get("settings").is_none_or(|settings| {
                    array_of(settings, |setting| {
                        setting.is_object()
                            && setting["param_id"].is_u64()
                            && setting["value"].is_number()
                    })
                })
        })
    })
}

fn control_binding_object(value: &Value) -> bool {
    value.is_object()
        && value["param_id"].is_u64()
        && value.get("labels").is_none_or(Value::is_object)
        && value.get("card_labels").is_none_or(Value::is_object)
        && value.get("choices").is_none_or(choice_objects)
}

fn metadata_object(metadata: &Value) -> bool {
    metadata.is_object()
        && metadata["names"].is_object()
        && metadata.get("descriptions").is_none_or(Value::is_object)
}

/// The text of `labels` a reader asking for `requested` gets: the exact tag, then its primary
/// language, then `default`, each compared without case.
pub fn localized_label<'a>(labels: &'a Labels, requested: &str, default: &str) -> Option<&'a str> {
    let find = |tag: &str| {
        labels
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(tag))
            .map(|(_, value)| value.as_str())
    };
    find(requested)
        .or_else(|| {
            requested
                .split_once('-')
                .and_then(|(primary, _)| find(primary))
        })
        .or_else(|| find(default))
}

fn locale_tag(tag: &str) -> bool {
    let mut parts = tag.split('-');
    let primary = parts.next().unwrap_or_default();
    (2..=3).contains(&primary.len())
        && primary.bytes().all(|c| c.is_ascii_alphabetic())
        && parts
            .by_ref()
            .take(2)
            .all(|p| (2..=8).contains(&p.len()) && p.bytes().all(|c| c.is_ascii_alphanumeric()))
        && parts.next().is_none()
}

fn identifier(id: &str, dot: bool) -> bool {
    let mut chars = id.bytes();
    id.len() <= 32
        && chars.next().is_some_and(|b| b.is_ascii_lowercase())
        && chars.all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || b"-_".contains(&b) || dot && b == b'.'
        })
}

// serde_json::Value by itself silently keeps the last of duplicate object keys.
struct Unique(Value);
impl<'de> Deserialize<'de> for Unique {
    fn deserialize<D: de::Deserializer<'de>>(decoder: D) -> Result<Self, D::Error> {
        struct UniqueVisitor;
        impl<'de> Visitor<'de> for UniqueVisitor {
            type Value = Unique;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("JSON with unique keys")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Unique, A::Error> {
                let mut out = Map::new();
                while let Some((key, Unique(value))) = map.next_entry::<String, Unique>()? {
                    if out.insert(key, value).is_some() {
                        return Err(de::Error::custom("duplicate key"));
                    }
                }
                Ok(Unique(Value::Object(out)))
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Unique, A::Error> {
                let mut out = Vec::new();
                while let Some(Unique(value)) = seq.next_element()? {
                    out.push(value);
                }
                Ok(Unique(Value::Array(out)))
            }
            fn visit_unit<E: de::Error>(self) -> Result<Unique, E> {
                Ok(Unique(Value::Null))
            }
            fn visit_bool<E: de::Error>(self, v: bool) -> Result<Unique, E> {
                Ok(Unique(v.into()))
            }
            fn visit_str<E: de::Error>(self, v: &str) -> Result<Unique, E> {
                Ok(Unique(v.into()))
            }
            fn visit_i64<E: de::Error>(self, v: i64) -> Result<Unique, E> {
                Ok(Unique(v.into()))
            }
            fn visit_u64<E: de::Error>(self, v: u64) -> Result<Unique, E> {
                Ok(Unique(v.into()))
            }
            fn visit_f64<E: de::Error>(self, v: f64) -> Result<Unique, E> {
                Ok(Unique(v.into()))
            }
        }
        decoder.deserialize_any(UniqueVisitor)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXAMPLE: &[u8] =
        include_bytes!("../../../test-plugins/native-layout/c-fixture/controls.json");

    pub(super) fn parameter(id: u32, max: f64, step_count: u32, flags: u32) -> ParamInfo {
        ParamInfo {
            id,
            name: String::new(),
            module: String::new(),
            min: 0.0,
            max,
            default: 0.0,
            step_count,
            flags,
        }
    }

    #[test]
    fn midi_controller_labels_are_localized_and_unique() {
        let mut document: Value = serde_json::from_slice(EXAMPLE).unwrap();
        let fallback = document["default_locale"].as_str().unwrap().to_owned();
        document["controllers"] = serde_json::json!([
            { "kind": {"cc": 2}, "labels": {(fallback.clone()): "Breath"} },
            { "kind": "pitch_bend", "labels": {(fallback.clone()): "Bend"} }
        ]);
        let decode = |value: &Value| NativeLayout::parse(&serde_json::to_vec(value).unwrap());
        let layout = decode(&document).unwrap();
        assert_eq!(
            layout.controllers[0].kind,
            komponist_model::ControllerKind::Cc(2)
        );
        assert_eq!(
            localized_label(&layout.controllers[0].labels, "xx", &fallback),
            Some("Breath")
        );
        assert!(decode(&serde_json::json!({ "controllers": [] })).is_err());
        document["controllers"][1]["kind"] = serde_json::json!({"cc": 2});
        assert_eq!(
            decode(&document),
            Err(LayoutError::Invalid("controller kinds"))
        );
        document["controllers"][1]["kind"] = serde_json::json!({"cc": 128});
        assert_eq!(
            decode(&document),
            Err(LayoutError::Invalid("controller kinds"))
        );
    }

    #[test]
    fn header_choice_requires_an_enum_and_an_exact_permutation() {
        let mut document: Value = serde_json::from_slice(EXAMPLE).unwrap();
        document["header_choice"] = serde_json::json!({"param_id":8,"order":[1,0],
            "labels":{"en":"Range","de":"Bereich"},"options":[{"en":"Low","de":"Tief"},{"en":"High","de":"Hoch"}]});
        let parse = |v: &Value| NativeLayout::parse(&serde_json::to_vec(v).unwrap());
        assert!(parse(&document).is_err());
        document["required_capabilities"] = serde_json::json!([CAP_HEADER_CHOICE]);
        let layout = parse(&document).unwrap();
        let flags = param_flags::STEPPED | param_flags::ENUM;
        let mut params = [
            parameter(42, 1., 0, 0),
            parameter(7, 2., 2, flags),
            parameter(8, 1., 1, flags),
        ];
        layout.validate_params(&params).unwrap();
        params[2].flags |= param_flags::READ_ONLY;
        assert!(layout.validate_params(&params).is_err());
        for order in [[0, 0], [0, 2]] {
            document["header_choice"]["order"] = serde_json::json!(order);
            assert!(parse(&document).is_err());
        }
    }

    #[test]
    fn the_control_layout_binds_to_the_live_inventory() {
        let layout = NativeLayout::parse(EXAMPLE).unwrap();
        let gain = parameter(42, 1.0, 0, 0);
        let mode = parameter(7, 2.0, 2, param_flags::STEPPED | param_flags::ENUM);
        assert!(
            layout
                .validate_params(&[gain.clone(), mode.clone()])
                .is_ok()
        );
        assert_eq!(
            layout
                .validate_params(std::slice::from_ref(&gain))
                .unwrap_err(),
            LayoutError::Invalid("unknown parameter ID")
        );
        let mut hidden = mode.clone();
        hidden.flags |= param_flags::HIDDEN;
        assert_eq!(
            layout.validate_params(&[gain.clone(), hidden]).unwrap_err(),
            LayoutError::Invalid("unsupported parameter")
        );
        assert_eq!(
            layout
                .validate_params(&[gain.clone(), mode.clone(), mode.clone()])
                .unwrap_err(),
            LayoutError::Invalid("ambiguous parameter IDs")
        );
        assert!(layout.validate_params(&[mode, gain]).is_ok());
        let labels = &layout.pages[0].labels;
        assert_eq!(layout.label(labels, "de-CH"), Some("Übersicht"));
        assert_eq!(layout.label(labels, "fr"), Some("Main"));
    }

    /// #471: a cell's `card_labels` are the card's text for its control; the parameter keeps the
    /// name its `labels` give it, which the host shows in every other view.
    #[test]
    fn card_labels_shorten_the_card_and_leave_the_parameter_name() {
        let mut document: Value = serde_json::from_slice(EXAMPLE).unwrap();
        let knob = &mut document["pages"][0]["cells"][0];
        knob["labels"] = serde_json::json!({"en": "Input gain", "de": "Eingangspegel"});
        knob["card_labels"] = serde_json::json!({"en": "Gain", "de": "Pegel"});
        let layout = NativeLayout::parse(&serde_json::to_vec(&document).unwrap()).unwrap();
        let cell = &layout.pages[0].cells[0];
        assert_eq!(
            layout.label(cell.card_labels.as_ref().unwrap(), "de"),
            Some("Pegel")
        );
        assert_eq!(
            layout.parameter_name(42, "de").as_deref(),
            Some("Eingangspegel")
        );
        assert_eq!(
            layout.parameter_name(42, "fr").as_deref(),
            Some("Input gain")
        );
        assert_eq!(layout.parameter_name(7, "de").as_deref(), Some("Modus"));
        // Without labels the host uses the CLAP name.
        assert_eq!(layout.parameter_name(8, "de"), None);

        // Card labels need a parameter control and valid labels.
        let mut selector = document.clone();
        selector["pages"][0]["cells"][0]["card_labels"] = serde_json::json!({"fr": "Gain"});
        assert_eq!(
            NativeLayout::parse(&serde_json::to_vec(&selector).unwrap()).unwrap_err(),
            LayoutError::Invalid("labels")
        );
        let meter = serde_json::json!({
            "default_locale": "en", "locales": ["en"],
            "pages": [{"key": "main", "labels": {"en": "Main"}, "columns": 4, "cells": [
                {"widget": "meter_gr", "col": 3, "row": 0, "cols": 1, "rows": 3,
                 "reduction_tap": "limiter-gr", "card_labels": {"en": "GR"}}
            ]}]
        });
        assert_eq!(
            NativeLayout::parse(&serde_json::to_vec(&meter).unwrap()).unwrap_err(),
            LayoutError::Invalid("card labels without a parameter control")
        );
        let mut text = document;
        text["pages"][0]["cells"][0]["card_labels"] = serde_json::json!("Gain");
        assert_eq!(
            NativeLayout::parse(&serde_json::to_vec(&text).unwrap()).unwrap_err(),
            LayoutError::Invalid("cell labels")
        );
    }

    /// A binding of `variants` or `value_variants` can carry its own card labels, which the card
    /// shows while the binding is in use, before the cell's; band controls and parameter
    /// alternates have none.
    #[test]
    fn a_binding_carries_its_own_card_labels() {
        use serde_json::json;

        let mut value: Value = serde_json::from_slice(EXAMPLE).unwrap();
        value["required_capabilities"] = json!(["conditional-controls"]);
        value["pages"][0]["cells"] = json!([
            {"widget":"knob","col":0,"row":1,"cols":1,"rows":1,
             "card_labels":{"en":"Value"},
             "value_variants":[{"param_id":7,"variants":[
                 {"param_id":40,"labels":{"en":"Kick size"},
                  "card_labels":{"en":"Size","de":"Größe"}},
                 {"param_id":41,"labels":{"en":"Kick click"}},
                 null]}]}
        ]);
        let parse = |value: &Value| NativeLayout::parse(&serde_json::to_vec(value).unwrap());
        let layout = parse(&value).unwrap();
        let cell = &layout.pages[0].cells[0];
        let card = |index: usize| {
            let binding = cell.value_variants[0].variants[index].as_ref().unwrap();
            let labels = binding.card_text(cell.card_labels.as_ref()).unwrap();
            layout.label(labels, "de").map(str::to_owned)
        };
        assert_eq!(card(0).as_deref(), Some("Größe"));
        assert_eq!(card(1).as_deref(), Some("Value"), "the cell's card labels");
        // The parameter keeps its name in every other view.
        assert_eq!(
            layout.parameter_name(40, "en").as_deref(),
            Some("Kick size")
        );

        let mut bad = value.clone();
        bad["pages"][0]["cells"][0]["value_variants"][0]["variants"][0]["card_labels"] =
            json!({"fr": "Taille"});
        assert_eq!(parse(&bad).unwrap_err(), LayoutError::Invalid("labels"));
        bad["pages"][0]["cells"][0]["value_variants"][0]["variants"][0]["card_labels"] =
            json!("Size");
        assert!(parse(&bad).is_err(), "card labels are an object");
    }

    /// A matrix of two routes (source, target, depth) over shared tables: the sources 0 none,
    /// 1 velocity, 2–3 in group "LFO"; the targets 0 none, 1–2 in "Op 1", 3 in "Op 1 › Env".
    fn matrix_layout() -> Value {
        use serde_json::json;
        let l = |text: &str| json!({"en": text});
        json!({
            "default_locale": "en", "locales": ["en"],
            "required_capabilities": ["value-tables", "param-lists"],
            "value_tables": {
                "sources": {
                    "entries": [
                        {"labels": l("—"), "menu_labels": l("— (none)")},
                        {"labels": l("Velocity")},
                        {"labels": l("LFO 1"), "group": 0},
                        {"labels": l("LFO 2"), "group": 0},
                    ],
                    "groups": [{"labels": l("LFO")}],
                },
                "targets": {
                    "entries": [
                        {"labels": l("—")},
                        {"labels": l("Op 1 · Level"), "menu_labels": l("Level"), "group": 0},
                        {"labels": l("Op 1 · Pitch"), "menu_labels": l("Pitch"), "group": 0,
                         "unit": 0},
                        {"labels": l("Op 1 · Attack"), "menu_labels": l("Attack"), "group": 1},
                    ],
                    "groups": [{"labels": l("Op 1")}, {"labels": l("Env"), "parent": 0}],
                    "units": [{"max": 48, "unit": "semitones"}],
                },
            },
            "parameter_value_tables": {"1": "sources", "2": "targets", "4": "sources", "5": "targets"},
            "pages": [{"key": "matrix", "labels": l("Matrix"), "columns": 7, "cells": [{
                "widget": "param_list", "col": 0, "row": 0, "cols": 7, "rows": 3,
                "param_list": {
                    "labels": l("Modulation"),
                    "row_labels": l("Route {n}"),
                    "row_text": l("{0} → {1}[, {2}]"),
                    "visible_rows": 8,
                    "columns": [
                        {"kind": "choice", "labels": l("Source"), "weight": 9},
                        {"kind": "choice", "labels": l("Target"), "weight": 18},
                        {"kind": "bipolar", "labels": l("Depth"), "weight": 11, "unit_from": 1},
                    ],
                    "rows": [[1, 2, 3], [4, 5, 6]],
                },
            }]}],
        })
    }

    fn matrix_inventory() -> Vec<ParamInfo> {
        let choice = |id| parameter(id, 3.0, 3, param_flags::STEPPED | param_flags::ENUM);
        let depth = |id| {
            let mut p = parameter(id, 1.0, 0, 0);
            p.min = -1.0;
            p
        };
        vec![
            choice(1),
            choice(2),
            depth(3),
            choice(4),
            choice(5),
            depth(6),
        ]
    }

    #[test]
    fn a_parameter_list_shares_value_tables_with_groups_and_units() {
        let bytes = serde_json::to_vec(&matrix_layout()).unwrap();
        let layout = NativeLayout::parse(&bytes).unwrap();
        layout.validate_params(&matrix_inventory()).unwrap();
        let targets = layout.parameter_value_table(5).unwrap();
        assert_eq!(layout.parameter_value_table(2), Some(targets));
        assert_eq!(targets.path(3), vec![0, 1]);
        assert_eq!(targets.path(0), Vec::<usize>::new());
        assert_eq!(
            targets.unit(2).map(|unit| (unit.max(), unit.unit)),
            Some((48.0, DisplayUnit::Semitones))
        );
        assert!(targets.unit(1).is_none());
        let cell = &layout.pages[0].cells[0];
        assert_eq!(cell.parameter_ids().collect::<Vec<_>>(), [1, 2, 3, 4, 5, 6]);
        let list = cell.param_list.as_ref().unwrap();
        assert_eq!(list.columns[2].unit_from, Some(1));
    }

    #[test]
    fn value_tables_and_parameter_lists_are_validated() {
        let reject = |change: &dyn Fn(&mut Value), reason: &'static str| {
            let mut document = matrix_layout();
            change(&mut document);
            let bytes = serde_json::to_vec(&document).unwrap();
            let result = NativeLayout::parse(&bytes)
                .and_then(|layout| layout.validate_params(&matrix_inventory()));
            assert_eq!(
                result.unwrap_err(),
                LayoutError::Invalid(reason),
                "{reason}"
            );
        };
        fn list(d: &mut Value) -> &mut Value {
            &mut d["pages"][0]["cells"][0]["param_list"]
        }
        fn targets(d: &mut Value) -> &mut Value {
            &mut d["value_tables"]["targets"]
        }
        reject(
            &|d| d["required_capabilities"] = serde_json::json!(["param-lists"]),
            "parameter lists require value tables",
        );
        reject(
            &|d| d["required_capabilities"] = serde_json::json!(["value-tables"]),
            "parameter list",
        );
        // A group whose entries do not follow each other: Op 1 holds entries 1 and 3 (through its
        // subgroup), entry 2 between them lies outside.
        reject(
            &|d| {
                targets(d)["entries"][2]
                    .as_object_mut()
                    .unwrap()
                    .remove("group");
            },
            "value table groups",
        );
        // A group that holds no entry.
        reject(
            &|d| targets(d)["entries"][3]["group"] = serde_json::json!(0),
            "value table groups",
        );
        reject(
            &|d| targets(d)["groups"][1]["parent"] = serde_json::json!(1),
            "value table",
        );
        reject(
            &|d| targets(d)["entries"][2]["unit"] = serde_json::json!(1),
            "value table",
        );
        reject(
            &|d| d["parameter_value_tables"]["2"] = serde_json::json!("missing"),
            "value table references",
        );
        reject(
            &|d| d["parameter_value_tables"]["3"] = serde_json::json!("targets"),
            "value table parameter",
        );
        reject(
            &|d| {
                let entries = d["value_tables"]["sources"]["entries"]
                    .as_array_mut()
                    .unwrap();
                entries.pop();
            },
            "value table parameter",
        );
        reject(
            &|d| list(d)["row_text"] = serde_json::json!({"en": "{0} → {3}"}),
            "parameter list texts",
        );
        reject(
            &|d| list(d)["row_text"] = serde_json::json!({"en": "[{0} [→ {1}]]"}),
            "parameter list texts",
        );
        reject(
            &|d| list(d)["row_labels"] = serde_json::json!({"en": "Route"}),
            "parameter list texts",
        );
        reject(
            &|d| list(d)["visible_rows"] = serde_json::json!(9),
            "parameter list",
        );
        reject(
            &|d| list(d)["rows"][1][0] = serde_json::json!(1),
            "parameter list",
        );
        reject(
            &|d| list(d)["columns"][0]["kind"] = serde_json::json!("bipolar"),
            "parameter list",
        );
        reject(
            &|d| list(d)["columns"][2]["unit_from"] = serde_json::json!(2),
            "parameter list",
        );
        reject(
            &|d| d["pages"][0]["cells"][0]["rows"] = serde_json::json!(2),
            "cell geometry",
        );
        reject(
            &|d| d["pages"][0]["cells"][0]["param_id"] = serde_json::json!(1),
            "parameter ID",
        );
        reject(
            &|d| {
                list(d)["columns"][2]["kind"] = serde_json::json!("choice");
                list(d)["columns"][2]
                    .as_object_mut()
                    .unwrap()
                    .remove("unit_from");
            },
            "a choice column needs value tables",
        );
        // A loop in the groups of an entry whose full text is completed ends with an error.
        reject(
            &|d| {
                let entry = &mut targets(d)["entries"][3];
                entry.as_object_mut().unwrap().remove("labels");
                targets(d)["groups"][1]["parent"] = serde_json::json!(1);
                targets(d)["groups"][1]["prefix"] = serde_json::json!({"en": "Env · "});
            },
            "value table",
        );
        // More pages of rows than the switch shows.
        reject(
            &|d| {
                list(d)["visible_rows"] = serde_json::json!(1);
                list(d)["rows"] = serde_json::json!([
                    [1, 2, 3],
                    [4, 5, 6],
                    [7, 8, 9],
                    [10, 11, 12],
                    [13, 14, 15]
                ]);
            },
            "parameter list",
        );
        // Entry n is CLAP step n: a display may not rescale a table's parameter.
        reject(
            &|d| {
                d["required_capabilities"] =
                    serde_json::json!(["value-tables", "param-lists", "parameter-display"]);
                d["parameter_display"] = serde_json::json!({"2": {
                    "min": 0, "max": 30, "default": 0, "steps": 3, "integer": false,
                    "scale": "linear", "unit": "none"
                }});
            },
            "value table parameter",
        );
        // Table keys may hold dots, as the schema says.
        let mut document = matrix_layout();
        let tables = document["value_tables"].as_object_mut().unwrap();
        let sources = tables.remove("sources").unwrap();
        tables.insert("mod.sources".into(), sources);
        for id in ["1", "4"] {
            document["parameter_value_tables"][id] = serde_json::json!("mod.sources");
        }
        let bytes = serde_json::to_vec(&document).unwrap();
        NativeLayout::parse(&bytes)
            .unwrap()
            .validate_params(&matrix_inventory())
            .unwrap();
        // Every capability fits the list.
        let mut document = matrix_layout();
        document["required_capabilities"] = serde_json::json!([
            CAP_SOURCE_FRACTION_TRIM,
            CAP_PAD_BANK,
            CAP_PARAMETER_DISPLAY,
            CAP_CONDITIONAL_CONTROLS,
            CAP_EQ_BAND_CONTROLS,
            CAP_CELL_SELECTIONS,
            CAP_PANEL_SELECTIONS,
            CAP_FM_TOPOLOGY,
            CAP_DEVICE_DATA,
            CAP_VALUE_TABLES,
            CAP_PARAM_LISTS,
            CAP_PARAM_GRIDS
        ]);
        // The document lacks the data of the other features: it fails on the first of them,
        // which it reaches only once every capability is recognised.
        let bytes = serde_json::to_vec(&document).unwrap();
        assert_eq!(
            NativeLayout::parse(&bytes).unwrap_err(),
            LayoutError::Invalid("parameter display map")
        );
        let mut document = matrix_layout();
        list(&mut document)["rows"] = serde_json::json!([[1, 2, 3]]);
        document["parameter_value_tables"] = serde_json::json!({"1": "sources", "2": "targets"});
        let bytes = serde_json::to_vec(&document).unwrap();
        let mut inventory = matrix_inventory();
        inventory[2].min = 0.0;
        assert_eq!(
            NativeLayout::parse(&bytes)
                .unwrap()
                .validate_params(&inventory[..3]),
            Err(LayoutError::Invalid(
                "a bipolar column needs a range symmetric around zero"
            ))
        );
    }

    #[test]
    fn an_entry_without_a_full_text_takes_its_groups_prefix() {
        use serde_json::json;
        let mut document = matrix_layout();
        let targets = &mut document["value_tables"]["targets"];
        targets["groups"][0]["prefix"] = json!({"en": "Op 1 · "});
        for entry in [1, 3] {
            targets["entries"][entry]
                .as_object_mut()
                .unwrap()
                .remove("labels");
        }
        targets["entries"][3]["menu_labels"] = json!({"en": "Attack"});
        let layout = NativeLayout::parse(&serde_json::to_vec(&document).unwrap()).unwrap();
        let table = layout.value_table("targets").unwrap();
        assert_eq!(table.entries[1].labels["en"], "Op 1 · Level");
        assert_eq!(
            table.entries[3].labels["en"], "Op 1 · Attack",
            "the innermost prefix"
        );
        document["value_tables"]["sources"]["entries"][1]
            .as_object_mut()
            .unwrap()
            .remove("labels");
        assert_eq!(
            NativeLayout::parse(&serde_json::to_vec(&document).unwrap()),
            Err(LayoutError::Invalid("value table entry labels"))
        );
    }

    #[test]
    fn a_full_text_names_a_locale_once_however_its_parts_spell_it() {
        use serde_json::json;
        let mut document = matrix_layout();
        document["locales"] = json!(["en", "de"]);
        let targets = &mut document["value_tables"]["targets"];
        targets["groups"][0]["prefix"] = json!({"en": "Op 1 · ", "DE": "Op 1 · "});
        targets["entries"][1]
            .as_object_mut()
            .unwrap()
            .remove("labels");
        targets["entries"][1]["menu_labels"] = json!({"en": "Level", "de": "Pegel"});
        let layout = NativeLayout::parse(&serde_json::to_vec(&document).unwrap()).unwrap();
        let labels = &layout.value_table("targets").unwrap().entries[1].labels;
        assert_eq!(labels.len(), 2, "{labels:?}");
        assert_eq!(localized_label(labels, "de", "en"), Some("Op 1 · Pegel"));
        assert_eq!(localized_label(labels, "en", "en"), Some("Op 1 · Level"));
    }

    #[test]
    fn a_prefix_too_long_fails_before_it_is_copied_into_the_entries() {
        use serde_json::json;
        let mut document = matrix_layout();
        let targets = &mut document["value_tables"]["targets"];
        targets["groups"][0]["prefix"] = json!({"en": "x".repeat(129)});
        targets["entries"][1]
            .as_object_mut()
            .unwrap()
            .remove("labels");
        // Too many entries fail before their full texts are made, too.
        let mut many = document.clone();
        let entry = json!({"menu_labels": {"en": "Level"}, "group": 0});
        many["value_tables"]["targets"]["entries"] = json!(vec![entry; MAX_TABLE_ENTRIES + 1]);
        assert_eq!(
            NativeLayout::parse(&serde_json::to_vec(&document).unwrap()),
            Err(LayoutError::Invalid("labels"))
        );
        assert_eq!(
            NativeLayout::parse(&serde_json::to_vec(&many).unwrap()),
            Err(LayoutError::Invalid("value table"))
        );
        // More than eight locales fail before a label is built for each of them.
        let mut locales = matrix_layout();
        let tags: Vec<String> = (0..9).map(|n| format!("x{}", (b'a' + n) as char)).collect();
        locales["locales"] = json!(tags);
        let prefix: serde_json::Map<String, Value> = tags
            .iter()
            .chain(["en".to_owned()].iter())
            .map(|tag| (tag.clone(), json!("Op 1 · ")))
            .collect();
        let targets = &mut locales["value_tables"]["targets"];
        targets["groups"][0]["prefix"] = Value::Object(prefix);
        targets["entries"][1]
            .as_object_mut()
            .unwrap()
            .remove("labels");
        assert_eq!(
            NativeLayout::parse(&serde_json::to_vec(&locales).unwrap()),
            Err(LayoutError::Invalid("locale tags"))
        );
    }

    /// A 2 × 3 FM routing grid: depths, a feedback on the diagonal and an output column, its
    /// rows selecting the shared operator selector of the first page, its title the algorithm.
    fn grid_layout() -> Value {
        use serde_json::json;
        let l = |text: &str| json!({"en": text});
        let selector = json!({"key": "op", "labels": l("Operator"), "options": [l("1"), l("2")],
            "shared": true});
        json!({
            "default_locale": "en", "locales": ["en"],
            "required_capabilities": [CAP_CELL_SELECTIONS, CAP_PANEL_SELECTIONS, CAP_PARAM_GRIDS],
            "pages": [
                {"key": "operators", "labels": l("Operators"), "columns": 4, "cells": [
                    {"widget": "selector", "col": 0, "row": 0, "cols": 2, "rows": 1, "half": "top",
                     "selector": selector},
                    {"widget": "number", "col": 2, "row": 0, "cols": 1, "rows": 1, "half": "top",
                     "param_id": 6},
                ]},
                {"key": "matrix", "labels": l("Matrix"), "columns": 5, "cells": [{
                    "widget": "param_grid", "col": 0, "row": 0, "cols": 5, "rows": 3,
                    "param_grid": {
                        "labels": l("FM routing · Algorithm {0}"),
                        "title_param": 6,
                        "row_labels": [l("Op 1"), l("Op 2")],
                        "columns": [
                            {"labels": l("→1"), "names": l("Op 1")},
                            {"labels": l("→2"), "names": l("Op 2")},
                            {"labels": l("OUT")},
                        ],
                        "kinds": [
                            {"names": l("{row} → {column}")},
                            {"names": l("Feedback {row}"), "marks": l("FB"), "tone": "neutral"},
                            {"names": l("{row} audible")},
                        ],
                        "cells": [[[1, 1], [2, 0], [3, 2]], [[4, 0], null, [5, 2]]],
                        "selects": "op",
                    },
                }]},
            ],
        })
    }

    fn grid_inventory() -> Vec<ParamInfo> {
        let depth = |id| parameter(id, 1.0, 0, 0);
        let toggle = |id| parameter(id, 1.0, 1, param_flags::STEPPED);
        vec![
            depth(1),
            depth(2),
            toggle(3),
            depth(4),
            toggle(5),
            parameter(6, 32.0, 32, param_flags::STEPPED),
        ]
    }

    #[test]
    fn a_parameter_grid_binds_its_cells_and_title_and_selects_a_shared_selector() {
        let bytes = serde_json::to_vec(&grid_layout()).unwrap();
        let layout = NativeLayout::parse(&bytes).unwrap();
        layout.validate_params(&grid_inventory()).unwrap();
        let cell = &layout.pages[1].cells[0];
        assert_eq!(cell.parameter_ids().collect::<Vec<_>>(), [1, 2, 3, 4, 5, 6]);
        let grid = cell.param_grid.as_ref().unwrap();
        assert_eq!(grid.cells[1][1], None);
        assert_eq!(grid.kinds[1].tone, GridTone::Neutral);
        assert_eq!(grid.kinds[0].tone, GridTone::Track);
        assert_eq!(grid.selects.as_deref(), Some("op"));
    }

    #[test]
    fn parameter_grids_are_validated() {
        use serde_json::json;
        let reject = |change: &dyn Fn(&mut Value), reason: &'static str| {
            let mut document = grid_layout();
            change(&mut document);
            let bytes = serde_json::to_vec(&document).unwrap();
            let result = NativeLayout::parse(&bytes)
                .and_then(|layout| layout.validate_params(&grid_inventory()));
            assert_eq!(
                result.unwrap_err(),
                LayoutError::Invalid(reason),
                "{reason}"
            );
        };
        fn grid(d: &mut Value) -> &mut Value {
            &mut d["pages"][1]["cells"][0]["param_grid"]
        }
        reject(
            &|d| d["required_capabilities"] = json!([CAP_CELL_SELECTIONS, CAP_PANEL_SELECTIONS]),
            "parameter grid",
        );
        reject(
            &|d| {
                d["required_capabilities"] =
                    json!([CAP_CELL_SELECTIONS, CAP_PANEL_SELECTIONS, CAP_PARAM_GRIDS]);
                d["pages"][1]["cells"][0]["widget"] = json!("graph");
            },
            "parameter grid",
        );
        reject(
            &|d| grid(d)["cells"][1][1] = json!([4, 0]),
            "parameter grid",
        );
        reject(
            &|d| grid(d)["cells"][1][1] = json!([7, 3]),
            "parameter grid",
        );
        reject(&|d| grid(d)["cells"][1][1] = json!([7]), "parameter grid");
        reject(
            &|d| grid(d)["cells"][1] = json!([[4, 0], null]),
            "parameter grid",
        );
        reject(
            &|d| grid(d)["cells"] = json!([[null, null, null], [null, null, null]]),
            "parameter grid",
        );
        reject(
            &|d| grid(d)["row_labels"] = json!([{"en": "Op 1"}]),
            "parameter grid",
        );
        reject(
            &|d| grid(d)["kinds"][2]["tone"] = json!("accent"),
            "document fields",
        );
        reject(
            &|d| grid(d)["kinds"][0]["names"] = json!({"en": "Route"}),
            "parameter grid texts",
        );
        reject(
            &|d| grid(d)["kinds"][0]["names"] = json!({"en": "{row} → {target}"}),
            "parameter grid texts",
        );
        reject(
            &|d| grid(d)["kinds"][0]["names"] = json!({"en": "{row → }"}),
            "parameter grid texts",
        );
        reject(
            &|d| grid(d)["columns"][0]["labels"] = json!({"en": "{0}"}),
            "parameter grid texts",
        );
        reject(
            &|d| {
                grid(d).as_object_mut().unwrap().remove("title_param");
            },
            "parameter grid texts",
        );
        reject(
            &|d| grid(d)["selects"] = json!("lfo"),
            "parameter grid selector",
        );
        reject(
            &|d| {
                d["pages"][0]["cells"][0]["selector"]["shared"] = json!(false);
            },
            "parameter grid selector",
        );
        reject(
            &|d| {
                d["pages"][0]["cells"][0]["selector"]["options"] =
                    json!([{"en": "1"}, {"en": "2"}, {"en": "3"}])
            },
            "parameter grid selector",
        );
        reject(
            &|d| d["pages"][1]["cells"][0]["rows"] = json!(2),
            "cell geometry",
        );
        reject(
            &|d| d["pages"][1]["cells"][0]["cols"] = json!(2),
            "cell geometry",
        );
        reject(
            &|d| d["pages"][1]["cells"][0]["param_id"] = json!(1),
            "parameter ID",
        );
        // A stepped parameter that is no Boolean has no fill to drag.
        let bytes = serde_json::to_vec(&grid_layout()).unwrap();
        let layout = NativeLayout::parse(&bytes).unwrap();
        let mut inventory = grid_inventory();
        inventory[1] = parameter(2, 4.0, 4, param_flags::STEPPED);
        assert_eq!(
            layout.validate_params(&inventory).unwrap_err(),
            LayoutError::Invalid("a grid cell needs a continuous or a Boolean parameter")
        );
        inventory[1] = parameter(2, 1.0, 1, param_flags::STEPPED | param_flags::ENUM);
        assert_eq!(
            layout.validate_params(&inventory).unwrap_err(),
            LayoutError::Invalid("a grid cell needs a continuous or a Boolean parameter")
        );
    }

    #[test]
    fn grid_templates_name_their_row_column_or_title_value() {
        assert!(grid_template(
            "{row} → {column}",
            &["row", "column"],
            Some("row")
        ));
        assert!(grid_template(
            "Feedback {row}",
            &["row", "column"],
            Some("row")
        ));
        assert!(!grid_template("{column}", &["row", "column"], Some("row")));
        assert!(!grid_template("{row", &["row"], Some("row")));
        assert!(!grid_template("{row}}", &["row"], Some("row")));
        assert!(!grid_template("{{row}", &["row"], Some("row")));
        assert!(grid_template("FM routing · Algorithm {0}", &["0"], None));
        assert!(grid_template("FM routing", &["0"], None));
        assert!(!grid_template("FM routing {0}", &[], None));
    }

    #[test]
    fn list_templates_name_columns_and_balance_optional_parts() {
        assert!(list_template("{0}[ × {1}] → {2}, {3}", 4, false));
        assert!(list_template("Route {n}", 4, true));
        assert!(!list_template("{n}", 4, false));
        assert!(!list_template("{0}", 4, true));
        assert!(!list_template("{4}", 4, false));
        assert!(!list_template("{01}", 4, false));
        assert!(!list_template("{0", 4, false));
        assert!(!list_template("{0}[ × ]", 4, false));
        assert!(!list_template("{0}[ × {1}", 4, false));
        assert!(!list_template("plain", 4, false));
    }

    #[test]
    fn column_overlays_share_six_options_across_pages() {
        use serde_json::json;

        let options: Vec<_> = (1..=6).map(|n| json!({"en":n.to_string()})).collect();
        let selector =
            json!({"key":"op","labels":{"en":"Operator"},"options":options,"shared":true});
        let variants: Vec<_> = (1..=6).map(|id| json!({"param_id":id})).collect();
        let mut value = json!({
            "default_locale":"en","locales":["en"],
            "required_capabilities":[CAP_CELL_SELECTIONS,CAP_PANEL_SELECTIONS],
            "pages":[
                {"key":"operators","labels":{"en":"Operators"},"columns":6,"cells":[
                    {"widget":"column_selector","col":0,"row":0,"cols":6,"rows":3,"selector":selector},
                    {"widget":"knob","col":0,"row":0,"cols":1,"rows":1,"param_id":10}
                ]},
                {"key":"envelopes","labels":{"en":"Envelopes"},"columns":6,"cells":[
                    {"widget":"selector","col":0,"row":0,"cols":6,"rows":1,"half":"top","selector":selector},
                    {"widget":"knob","col":0,"row":1,"cols":1,"rows":1,"follows":"op","variants":variants}
                ]}
            ]
        });
        let parse = |value: &Value| NativeLayout::parse(&serde_json::to_vec(value).unwrap());
        let layout = parse(&value).unwrap();
        assert_eq!(
            layout.pages[1].cells[1].parameter_ids().collect::<Vec<_>>(),
            [1, 2, 3, 4, 5, 6]
        );
        let mut invalid = value.clone();
        invalid["required_capabilities"] = json!([CAP_CELL_SELECTIONS]);
        assert_eq!(
            parse(&invalid).unwrap_err(),
            LayoutError::Invalid("cell selections")
        );
        let mut invalid = value.clone();
        invalid["pages"][0]["cells"]
            .as_array_mut()
            .unwrap()
            .swap(0, 1);
        assert_eq!(
            parse(&invalid),
            Err(LayoutError::Invalid("column selector overlay"))
        );
        value["pages"][1]["cells"][0]["selector"]["options"]
            .as_array_mut()
            .unwrap()
            .pop();
        assert_eq!(
            parse(&value),
            Err(LayoutError::Invalid("shared selector option count"))
        );
    }

    #[test]
    fn a_dropdown_selector_has_headings_and_links_to_a_smaller_selector() {
        use serde_json::json;

        let operators: Vec<_> = (1..=6).map(|n| json!({"en":n.to_string()})).collect();
        let envelopes: Vec<_> = (1..=6)
            .map(|n| json!({"en":format!("Op {n}")}))
            .chain((1..=8).map(|n| json!({"en":format!("Mod {n}")})))
            .collect();
        let variants: Vec<_> = (1..=14).map(|id| json!({"param_id":id})).collect();
        let value = json!({
            "default_locale":"en","locales":["en"],
            "required_capabilities":[CAP_CELL_SELECTIONS,CAP_PANEL_SELECTIONS],
            "pages":[
                {"key":"operators","labels":{"en":"Operators"},"columns":6,"cells":[
                    {"widget":"column_selector","col":0,"row":0,"cols":6,"rows":3,
                     "selector":{"key":"op","labels":{"en":"Operator"},"options":operators}},
                    {"widget":"knob","col":0,"row":0,"cols":1,"rows":1,"param_id":20}
                ]},
                {"key":"envelopes","labels":{"en":"Envelopes"},"columns":6,"cells":[
                    {"widget":"dropdown_selector","col":0,"row":0,"cols":3,"rows":1,"half":"top",
                     "selector":{"key":"env","labels":{"en":"Envelope"},"options":envelopes,
                                 "linked":"op",
                                 "option_headings":[{"before":0,"labels":{"en":"Operators"}},
                                                    {"before":6,"labels":{"en":"Modulation"}}]}},
                    {"widget":"knob","col":0,"row":1,"cols":1,"rows":1,"follows":"env",
                     "variants":variants}
                ]}
            ]
        });
        let parse = |value: &Value| NativeLayout::parse(&serde_json::to_vec(value).unwrap());
        let layout = parse(&value).unwrap();
        let selector = layout.pages[1].cells[0].selector.as_ref().unwrap();
        assert_eq!(selector.linked.as_deref(), Some("op"));
        assert_eq!(selector.options.len(), 14);
        assert_eq!(
            selector
                .option_headings
                .iter()
                .map(|heading| heading.before)
                .collect::<Vec<_>>(),
            [0, 6]
        );
        let reject = |path: &[&str], field: Value, reason: &'static str| {
            let mut invalid = value.clone();
            let mut at = &mut invalid["pages"][1]["cells"][0]["selector"];
            for key in path {
                at = &mut at[*key];
            }
            *at = field;
            assert_eq!(
                parse(&invalid),
                Err(LayoutError::Invalid(reason)),
                "{path:?}"
            );
        };
        reject(&["linked"], json!("gone"), "linked selector");
        reject(&["linked"], json!("env"), "linked selector");
        reject(
            &["option_headings"],
            json!([{"before":6,"labels":{"en":"B"}},{"before":0,"labels":{"en":"A"}}]),
            "selector option headings",
        );
        reject(
            &["option_headings"],
            json!([{"before":14,"labels":{"en":"A"}}]),
            "selector option headings",
        );
        // A selector may link only to one with as many options or fewer.
        let mut invalid = value.clone();
        invalid["pages"][1]["cells"][0]["selector"]["options"] = json!(operators[..4]);
        invalid["pages"][1]["cells"][0]["selector"]["option_headings"] = json!([]);
        invalid["pages"][1]["cells"][1]["variants"] = json!(variants[..4]);
        assert_eq!(
            parse(&invalid),
            Err(LayoutError::Invalid("linked selector"))
        );
        // Headings belong to a dropdown, and more than sixteen options need no capability less.
        let mut segment = value.clone();
        segment["pages"][1]["cells"][0]["widget"] = json!("selector");
        assert_eq!(
            parse(&segment),
            Err(LayoutError::Invalid("selector option headings"))
        );
        let mut cells_only = value.clone();
        cells_only["required_capabilities"] = json!([CAP_CELL_SELECTIONS]);
        assert!(parse(&cells_only).is_err());
        let mut many = value;
        let seventeen: Vec<_> = (1..=17).map(|n| json!({"en":n.to_string()})).collect();
        many["pages"][1]["cells"][0]["selector"]["options"] = json!(seventeen);
        assert_eq!(
            parse(&many),
            Err(LayoutError::Invalid("selection key or options"))
        );
    }

    #[test]
    fn a_selector_switches_graph_and_control_bindings_in_its_page() {
        use serde_json::json;

        let mut value: Value = serde_json::from_slice(EXAMPLE).unwrap();
        value["pages"][0]["cells"] = json!([
            {"widget":"graph","col":0,"row":0,"cols":2,"rows":2,"half":"top","follows":"osc",
             "graph":{"kind":"wavetable","name":{"en":"Wavetable"},"description":{"en":"Wavetable"},
                      "variants":[{"slots":{"table":1,"position":2}},{"slots":{"table":3,"position":4}}]}},
            {"widget":"selector","col":0,"row":1,"cols":1,"rows":1,"half":"bottom",
             "selector":{"key":"osc","labels":{"en":"Oscillator"},"options":[{"en":"A"},{"en":"B"}]}},
            {"widget":"knob","col":0,"row":2,"cols":1,"rows":1,"follows":"osc",
             "variants":[{"param_id":2},{"param_id":4}]}
        ]);
        let parse = |value: &Value| NativeLayout::parse(&serde_json::to_vec(value).unwrap());
        assert_eq!(
            parse(&value).unwrap_err(),
            LayoutError::Invalid("cell selections"),
            "selectors require a capability"
        );
        value["required_capabilities"] = json!([CAP_CELL_SELECTIONS]);
        let layout = parse(&value).unwrap();
        let params: Vec<_> = (1..=4).map(|id| parameter(id, 1.0, 0, 0)).collect();
        assert_eq!(layout.validate_params(&params), Ok(()));
        assert_eq!(
            layout.validate_params(&params[..3]).unwrap_err(),
            LayoutError::Invalid("unknown parameter ID")
        );
        for (key, field) in [
            ("cols", json!(2)),
            ("rows", json!(2)),
            ("half", json!("top")),
        ] {
            let mut invalid = value.clone();
            invalid["pages"][0]["cells"][2][key] = field;
            assert_eq!(parse(&invalid), Err(LayoutError::Invalid("cell geometry")));
        }
        value["pages"][0]["cells"][1]["row"] = json!(0);
        assert_eq!(
            parse(&value).unwrap_err(),
            LayoutError::Invalid("overlapping cells"),
            "the earlier row is full"
        );
        value["pages"][0]["cells"][1]["row"] = json!(1);
        value["pages"][0]["cells"][2]["follows"] = json!("unknown");
        assert_eq!(
            parse(&value).unwrap_err(),
            LayoutError::Invalid("missing selector"),
            "the selector belongs to this page"
        );
        value["pages"][0]["cells"][2]["follows"] = json!("osc");
        value["pages"][0]["cells"][0]["graph"]["variants"][1]["slots"] = json!({"position":4});
        assert_eq!(
            parse(&value).unwrap_err(),
            LayoutError::Invalid("graph variant slots"),
            "variants must have the same graph roles"
        );
    }

    const DEVICE_DATA: &[u8] =
        include_bytes!("../../../docs/device-extensions/device-data-example.json");

    fn device_data_layout() -> Value {
        serde_json::from_slice(DEVICE_DATA).unwrap()
    }

    #[test]
    fn device_data_arrays_bind_step_graphs_and_action_menus() {
        use serde_json::json;

        let value = device_data_layout();
        let parse = |value: &Value| NativeLayout::parse(&serde_json::to_vec(value).unwrap());
        let layout = parse(&value).unwrap();
        assert!(layout.uses_device_data());
        assert_eq!(layout.device_data().len(), 4);
        let (index, array) = layout.data_array("lane.b").unwrap();
        assert_eq!(
            (index, array.style, array.modes.len()),
            (1, Some(DataStyle::Bipolar), 2)
        );
        assert_eq!(array.modes[1].format, Some(DataFormat::Note));
        let steps = layout.pages[0].cells[0].graph.as_ref().unwrap();
        assert_eq!(steps.kind, GraphKind::Steps);
        assert_eq!(steps.data_keys().collect::<Vec<_>>(), ["lane.a", "lane.b"]);
        assert_eq!(steps.actions.as_deref(), Some("template"));
        let menu = &layout.pages[0].cells[4];
        assert_eq!(menu.widget, Widget::ActionMenu);
        assert_eq!(
            (menu.key.as_deref(), menu.actions.len()),
            (Some("template"), 2)
        );
        assert_eq!(menu.actions[1][0].id, 20);
        assert_eq!(menu.parameter_ids().count(), 0);
        // Every value of a `rows` array has a label.
        let declared = layout.data_array("shape").unwrap().1;
        assert_eq!(declared.rows.len(), 3);

        let mode = |id| parameter(id, 1.0, 1, param_flags::STEPPED);
        let mut params: Vec<_> = (1..=5)
            .chain(11..=15)
            .chain([30, 31, 40, 41, 42])
            .map(|id| parameter(id, 1.0, 0, 0))
            .collect();
        params.extend([mode(6), mode(16)]);
        assert_eq!(layout.validate_params(&params), Ok(()));
        let last = params.len() - 1;
        params[last] = parameter(16, 2.0, 2, param_flags::STEPPED);
        assert_eq!(
            layout.validate_params(&params).unwrap_err(),
            LayoutError::Invalid("data modes require a matching stepped mode parameter"),
            "lane B shows two modes"
        );

        let invalid = |edit: &dyn Fn(&mut Value), reason| {
            let mut changed = value.clone();
            edit(&mut changed);
            assert_eq!(
                parse(&changed),
                Err(LayoutError::Invalid(reason)),
                "{reason}"
            );
        };
        invalid(
            &|v| v["required_capabilities"] = json!([CAP_CELL_SELECTIONS]),
            "device data arrays",
        );
        invalid(
            &|v| {
                v.as_object_mut().unwrap().remove("device_data");
                v["pages"][0]["cells"][0]["graph"]["variants"][0]
                    .as_object_mut()
                    .unwrap()
                    .remove("data");
                v["pages"][0]["cells"][0]["graph"]["variants"][1]
                    .as_object_mut()
                    .unwrap()
                    .remove("data");
                v["pages"][0]["cells"][2]["graph"]
                    .as_object_mut()
                    .unwrap()
                    .remove("data");
                v["pages"][0]["cells"][0]["graph"]["variants"][0]["slots"] = json!({"len":2});
                v["pages"][0]["cells"][0]["graph"]["variants"][1]["slots"] = json!({"len":12});
            },
            "graph data binding",
        );
        invalid(
            &|v| v["device_data"][1]["key"] = json!("lane.a"),
            "device data array",
        );
        invalid(
            &|v| v["device_data"][0]["len"] = json!(0),
            "device data array",
        );
        invalid(
            &|v| v["device_data"][0]["len"] = json!(257),
            "device data array",
        );
        invalid(
            &|v| v["device_data"][0]["default"] = json!(16),
            "device data array",
        );
        invalid(
            &|v| v["device_data"][0]["min"] = json!(15),
            "device data array",
        );
        invalid(
            &|v| v["device_data"][1]["modes"][1]["max"] = json!(8),
            "device data array",
        );
        invalid(
            &|v| {
                v["device_data"][3]["rows"].as_array_mut().unwrap().pop();
            },
            "device data array",
        );
        invalid(
            &|v| v["device_data"][2]["rows"] = json!([{"en":"x"}]),
            "device data array",
        );
        invalid(
            &|v| {
                v["device_data"][0]["len"] = json!(256);
                v["device_data"][1]["len"] = json!(256);
                v["device_data"][2]["len"] = json!(256);
                v["device_data"][3]["len"] = json!(256);
                v["device_data"]
                    .as_array_mut()
                    .unwrap()
                    .push(json!({"key":"more","len":1,"min":0,"max":1,"default":0}));
            },
            "device data size",
        );
        invalid(
            &|v| v["pages"][0]["cells"][2]["graph"]["data"] = json!({"values":"missing"}),
            "graph data binding",
        );
        invalid(
            &|v| v["pages"][0]["cells"][3]["graph"]["data"] = json!({"values":"grid"}),
            "graph data binding",
        );
        invalid(
            &|v| v["pages"][0]["cells"][2]["graph"]["data"] = json!({"other":"grid"}),
            "graph data binding",
        );
        invalid(
            &|v| v["pages"][0]["cells"][0]["graph"]["variants"][1]["data"] = json!({}),
            "graph variant slots",
        );
        invalid(
            &|v| v["pages"][0]["cells"][3]["graph"]["slots"]["len"] = json!(5),
            "graph slots",
        );
        invalid(
            &|v| v["pages"][0]["cells"][2]["graph"]["signal_taps"] = json!({"playheads":"steps"}),
            "graph signal taps",
        );
        invalid(
            &|v| v["pages"][0]["cells"][0]["graph"]["actions"] = json!("wave"),
            "graph action menu",
        );
        invalid(
            &|v| v["pages"][0]["cells"][2]["graph"]["actions"] = json!("template"),
            "graph action menu",
        );
        invalid(
            &|v| {
                v["pages"][0]["cells"][4]["actions"]
                    .as_array_mut()
                    .unwrap()
                    .pop();
            },
            "action menu lists",
        );
        invalid(
            &|v| v["pages"][0]["cells"][4]["actions"][1] = json!([]),
            "action menu lists",
        );
        invalid(
            &|v| v["pages"][0]["cells"][4]["actions"][1][0]["id"] = json!(1),
            "duplicate action ID",
        );
        invalid(
            &|v| v["pages"][1]["cells"][1]["actions"][0][0]["id"] = json!(2),
            "duplicate action ID",
        );
        invalid(
            &|v| {
                v["pages"][0]["cells"][4]
                    .as_object_mut()
                    .unwrap()
                    .remove("labels");
            },
            "action menu binding",
        );
        invalid(
            &|v| v["pages"][0]["cells"][4]["param_id"] = json!(1),
            "parameter ID",
        );
        invalid(
            &|v| v["pages"][0]["cells"][4]["cols"] = json!(3),
            "cell geometry",
        );
        invalid(
            &|v| {
                v["pages"][0]["cells"][4]
                    .as_object_mut()
                    .unwrap()
                    .remove("half");
            },
            "cell geometry",
        );
        invalid(
            &|v| {
                v["pages"][0]["cells"][4]
                    .as_object_mut()
                    .unwrap()
                    .remove("key");
            },
            "action menu",
        );
        invalid(
            &|v| v["pages"][0]["cells"][3]["key"] = json!("chip"),
            "action menu",
        );
        invalid(
            &|v| v["pages"][1]["cells"][1]["key"] = json!("Wave"),
            "action menu key",
        );
        // A capability without any data or action menu is rejected like a pad bank capability
        // without a bank.
        let mut plain: Value = serde_json::from_slice(EXAMPLE).unwrap();
        plain["required_capabilities"] = json!([CAP_DEVICE_DATA]);
        assert_eq!(
            parse(&plain),
            Err(LayoutError::Invalid("device data capability"))
        );
    }

    #[test]
    fn an_alternate_knob_tracks_an_independent_clap_toggle() {
        use serde_json::json;

        let mut value: Value = serde_json::from_slice(EXAMPLE).unwrap();
        value["parameter_alternates"] = json!({
            "42": { "when": 8, "param_id": 9, "labels": {"en": "Division"} }
        });
        let parse = |value: &Value| NativeLayout::parse(&serde_json::to_vec(value).unwrap());
        assert_eq!(
            parse(&value).unwrap_err(),
            LayoutError::Invalid("parameter alternates"),
            "the alternate requires its capability"
        );
        value["required_capabilities"] = json!([CAP_CONDITIONAL_CONTROLS]);
        let layout = parse(&value).unwrap();
        let replacement = layout.parameter_alternate(42).unwrap();
        assert_eq!((replacement.when, replacement.binding.param_id), (8, 9));

        let mut params = [
            parameter(42, 1.0, 0, 0),
            parameter(7, 2.0, 2, param_flags::STEPPED | param_flags::ENUM),
            parameter(8, 1.0, 1, param_flags::STEPPED),
            parameter(9, 7.0, 7, param_flags::STEPPED),
        ];
        layout.validate_params(&params).unwrap();
        params[2].flags |= param_flags::ENUM;
        assert_eq!(
            layout.validate_params(&params).unwrap_err(),
            LayoutError::Invalid("alternate parameter inventory"),
            "the driver is Boolean"
        );

        value["parameter_alternates"]["42"]["param_id"] = json!(42);
        assert_eq!(
            parse(&value).unwrap_err(),
            LayoutError::Invalid("alternate requires a distinct knob or number binding"),
            "the alternate uses a different ID"
        );
    }

    #[test]
    fn a_selectable_eq_binds_controls_to_the_same_role_and_gates_its_spectrum() {
        use serde_json::json;

        let mut value: Value = serde_json::from_slice(EXAMPLE).unwrap();
        value["pages"][0]["columns"] = json!(2);
        value["pages"][0]["cells"] = json!([
            {"widget":"graph","col":0,"row":0,"cols":2,"rows":2,
             "graph":{"kind":"eq","name":{"en":"EQ"},"description":{"en":"EQ"},
                      "bands":2,"select_band":true,"signal_taps":{"spectrum":"output"},
                      "slots":{"b1_on":1,"b1_freq":2,"b1_gain":3,"b1_q":4,"b1_type":5,
                               "b2_on":6,"b2_freq":7,"b2_gain":8,"b2_q":9,"b2_type":10,
                               "spectrum_enabled":11}}},
            {"widget":"knob","col":0,"row":2,"cols":1,"rows":1,
             "band_controls":[{"param_id":2},{"param_id":7}]}
        ]);
        let parse = |value: &Value| NativeLayout::parse(&serde_json::to_vec(value).unwrap());
        assert_eq!(
            parse(&value).unwrap_err(),
            LayoutError::Invalid("EQ band controls capability"),
            "selection requires the capability"
        );
        value["required_capabilities"] = json!([CAP_EQ_BAND_CONTROLS]);
        let layout = parse(&value).unwrap();
        let mut conflicting = value.clone();
        conflicting["pages"][0]["cells"][1]["param_id"] = json!(2);
        assert_eq!(
            parse(&conflicting),
            Err(LayoutError::Invalid("parameter ID"))
        );
        let mut params: Vec<_> = (1..=11)
            .map(|id| match id {
                1 | 6 | 11 => parameter(id, 1.0, 1, param_flags::STEPPED),
                5 | 10 => parameter(id, 4.0, 4, param_flags::STEPPED | param_flags::ENUM),
                _ => parameter(id, 1.0, 0, 0),
            })
            .collect();
        assert_eq!(layout.validate_params(&params), Ok(()));
        params[10].step_count = 0;
        params[10].flags = 0;
        assert_eq!(
            layout.validate_params(&params).unwrap_err(),
            LayoutError::Invalid("spectrum switch requires a Boolean parameter")
        );
        value["pages"][0]["cells"][1]["band_controls"][1]["param_id"] = json!(8);
        assert_eq!(
            parse(&value).unwrap_err(),
            LayoutError::Invalid("invalid EQ band control binding"),
            "each band must use the same slot role"
        );
        value["pages"][0]["cells"][1]["band_controls"][1]["param_id"] = json!(7);
        value["pages"][0]["cells"][0]["graph"]["select_band"] = json!(false);
        assert_eq!(
            parse(&value).unwrap_err(),
            LayoutError::Invalid("band controls require a selectable EQ graph"),
            "band controls require a selected graph"
        );
    }

    #[test]
    fn a_filter_binds_its_slope_and_a_switched_spectrum_without_a_capability() {
        use serde_json::json;

        let mut value: Value = serde_json::from_slice(EXAMPLE).unwrap();
        value["pages"][0]["columns"] = json!(3);
        value["pages"][0]["cells"] = json!([
            {"widget":"graph","col":0,"row":0,"cols":3,"rows":2,
             "graph":{"kind":"filter","name":{"en":"Filter"},"description":{"en":"Filter"},
                      "signal_taps":{"spectrum":"filter"},
                      "slots":{"cutoff":1,"resonance":2,"type":3,"slope":4,
                               "spectrum_enabled":5}}}
        ]);
        let parse = |value: &Value| NativeLayout::parse(&serde_json::to_vec(value).unwrap());
        let layout = parse(&value).unwrap();
        let params: Vec<_> = (1..=5)
            .map(|id| match id {
                3 => parameter(id, 4.0, 4, param_flags::STEPPED | param_flags::ENUM),
                4 => parameter(id, 1.0, 1, param_flags::STEPPED | param_flags::ENUM),
                5 => parameter(id, 1.0, 1, param_flags::STEPPED),
                _ => parameter(id, 1.0, 0, 0),
            })
            .collect();
        assert!(layout.validate_params(&params).is_ok());
        // A filter has no level layer.
        let mut level = value.clone();
        level["pages"][0]["cells"][0]["graph"]["signal_taps"] = json!({"level": "filter"});
        assert_eq!(
            parse(&level).unwrap_err(),
            LayoutError::Invalid("spectrum switch without tap")
        );
        level["pages"][0]["cells"][0]["graph"]["slots"]
            .as_object_mut()
            .unwrap()
            .remove("spectrum_enabled");
        assert_eq!(
            parse(&level).unwrap_err(),
            LayoutError::Invalid("graph signal taps")
        );
    }

    #[test]
    fn a_conditional_knob_requires_a_distinct_boolean_toggle_on_the_same_page() {
        use serde_json::json;

        let mut value: Value = serde_json::from_slice(EXAMPLE).unwrap();
        value["pages"][0]["cells"] = json!([
            {"widget":"knob","col":0,"row":0,"cols":1,"rows":1,"param_id":42,"disabled_by":7},
            {"widget":"toggle_button","col":1,"row":0,"cols":1,"rows":1,"half":"top","param_id":7}
        ]);
        let parse = |value: &Value| NativeLayout::parse(&serde_json::to_vec(value).unwrap());
        assert_eq!(
            parse(&value).unwrap_err(),
            LayoutError::Invalid("conditional control binding"),
            "the capability must be declared"
        );
        value["required_capabilities"] = json!(["conditional-controls"]);
        let layout = parse(&value).unwrap();
        assert_eq!(layout.pages[0].cells[0].disabled_by, Some(7));
        let knob = parameter(42, 1.0, 0, 0);
        let mut toggle = parameter(7, 1.0, 1, param_flags::STEPPED);
        assert!(
            layout
                .validate_params(&[knob.clone(), toggle.clone()])
                .is_ok()
        );
        toggle.flags |= param_flags::ENUM;
        assert_eq!(
            layout.validate_params(&[knob, toggle]).unwrap_err(),
            LayoutError::Invalid("conditional control requires a Boolean parameter")
        );
        let toggle_on_page = "conditional control requires a separate toggle on the same page";
        for (invalid, message) in [
            (json!(42), toggle_on_page),
            (json!(8), toggle_on_page),
            (json!(null), "conditional control binding"),
        ] {
            value["pages"][0]["cells"][0]["disabled_by"] = invalid;
            assert_eq!(parse(&value).unwrap_err(), LayoutError::Invalid(message));
        }
    }

    #[test]
    fn a_control_can_be_enabled_by_a_range_of_another_parameter() {
        use serde_json::json;

        let mut value: Value = serde_json::from_slice(EXAMPLE).unwrap();
        let condition = json!({"param_id": 7, "min": 0, "max": 0});
        value["pages"][0]["cells"] = json!([
            {"widget":"segment","col":0,"row":0,"cols":2,"rows":1,"half":"top","param_id":42,
             "enabled_when":condition,
             "choices":[{"value":0,"labels":{"en":"A"}},{"value":1,"labels":{"en":"B"}}]},
            {"widget":"dropdown","col":0,"row":0,"cols":2,"rows":1,"half":"bottom","param_id":7,
             "choices":[{"value":0,"labels":{"en":"Pulse"}},
                        {"value":1,"labels":{"en":"Noise"},
                         "settings":[{"param_id":9,"value":0.25}]}]}
        ]);
        let parse = |value: &Value| NativeLayout::parse(&serde_json::to_vec(value).unwrap());
        assert_eq!(
            parse(&value).unwrap_err(),
            LayoutError::Invalid("conditional control binding"),
            "the capability must be declared"
        );
        value["required_capabilities"] = json!(["conditional-controls"]);
        let layout = parse(&value).unwrap();
        let enabled = layout.pages[0].cells[0].enabled_when.unwrap();
        assert!(enabled.enabled_at(0.0) && !enabled.enabled_at(1.0));
        let settings = &layout.pages[0].cells[1].choices.as_ref().unwrap()[1].settings;
        assert_eq!(settings[0].param_id, 9);
        let choice = |id| parameter(id, 1.0, 1, param_flags::STEPPED | param_flags::ENUM);
        let level = parameter(9, 1.0, 0, 0);
        assert!(
            layout
                .validate_params(&[choice(42), choice(7), level.clone()])
                .is_ok(),
            "the driver and the setting's parameter count as bound"
        );
        assert_eq!(
            layout
                .validate_params(&[choice(42), choice(7)])
                .unwrap_err(),
            LayoutError::Invalid("unknown parameter ID")
        );
        let mut far = value.clone();
        far["pages"][0]["cells"][1]["choices"][1]["settings"][0]["value"] = json!(2.0);
        assert_eq!(
            parse(&far)
                .unwrap()
                .validate_params(&[choice(42), choice(7), level])
                .unwrap_err(),
            LayoutError::Invalid("choice setting outside its parameter")
        );
        for (invalid, message) in [
            (
                json!({"param_id": 42, "min": 0, "max": 0}),
                "conditional control range",
            ),
            (
                json!({"param_id": 7, "min": 1, "max": 0}),
                "conditional control range",
            ),
            (
                json!({"param_id": 7, "min": 0}),
                "conditional control binding",
            ),
        ] {
            let mut value = value.clone();
            value["pages"][0]["cells"][0]["enabled_when"] = invalid;
            assert_eq!(parse(&value).unwrap_err(), LayoutError::Invalid(message));
        }
        let mut own = value.clone();
        own["pages"][0]["cells"][1]["choices"][1]["settings"][0]["param_id"] = json!(7);
        own["pages"][0]["cells"][1]["choices"][1]["settings"][0]["value"] = json!(0.0);
        assert_eq!(
            parse(&own)
                .unwrap()
                .validate_params(&[choice(42), choice(7), parameter(9, 1.0, 0, 0)])
                .unwrap_err(),
            LayoutError::Invalid("choice setting changes its own parameter"),
            "picking the choice would undo itself"
        );
        let mut segment = value.clone();
        segment["pages"][0]["cells"][1]["widget"] = json!("segment");
        assert_eq!(
            parse(&segment).unwrap_err(),
            LayoutError::Invalid("choice settings"),
            "only a dropdown's choice sets other parameters"
        );
    }

    #[test]
    fn a_selected_control_may_have_no_parameter_under_an_option_and_a_graph_names_values() {
        use serde_json::json;

        let mut value: Value = serde_json::from_slice(EXAMPLE).unwrap();
        value["required_capabilities"] = json!(["cell-selections"]);
        value["pages"][0]["cells"] = json!([
            {"widget":"selector","col":0,"row":0,"cols":2,"rows":1,"half":"top",
             "selector":{"key":"lane","labels":{"en":"Lane"},"options":[{"en":"A"},{"en":"B"}]}},
            {"widget":"number","col":0,"row":0,"cols":1,"rows":1,"half":"bottom",
             "follows":"lane","variants":[{"param_id":42}, null]},
            {"widget":"graph","col":0,"row":1,"cols":2,"rows":1,
             "graph":{"kind":"lfo_shape","name":{"en":"Vibrato"},"description":{"en":"Shape"},
                      "slots":{"shape":7},"title_params":[7]}}
        ]);
        let parse = |value: &Value| NativeLayout::parse(&serde_json::to_vec(value).unwrap());
        let layout = parse(&value).unwrap();
        assert_eq!(layout.pages[0].cells[1].variants[1], None);
        assert_eq!(
            layout.pages[0].cells[1]
                .variant_bindings()
                .map(|binding| binding.param_id)
                .collect::<Vec<_>>(),
            [42]
        );
        assert_eq!(
            layout.pages[0].cells[2]
                .graph
                .as_ref()
                .unwrap()
                .title_params,
            [7]
        );
        assert!(layout.pages[0].cells[2].parameter_ids().any(|id| id == 7));
        let mut empty = value.clone();
        empty["pages"][0]["cells"][1]["variants"] = json!([null, null]);
        assert_eq!(
            parse(&empty).unwrap_err(),
            LayoutError::Invalid("cell selections"),
            "a control needs a parameter under one option"
        );
        let mut titled = value.clone();
        titled["pages"][0]["cells"][2]["graph"]["title_params"] = json!([7, 7, 7]);
        assert_eq!(
            parse(&titled).unwrap_err(),
            LayoutError::Invalid("graph slots")
        );
    }

    #[test]
    fn a_control_can_follow_the_value_of_another_parameter_also_under_a_selection() {
        use serde_json::json;

        let mut value: Value = serde_json::from_slice(EXAMPLE).unwrap();
        // A fixed pitch knob by the pitch mode 7, and one per operator of the switch whose
        // resonance exists only for filter types (1 and 2 of the type 8 or 9).
        value["pages"][0]["cells"] = json!([
            {"widget":"selector","col":0,"row":0,"cols":2,"rows":1,"half":"top",
             "selector":{"key":"op","labels":{"en":"Operator"},"options":[{"en":"1"},{"en":"2"}]}},
            {"widget":"knob","col":0,"row":1,"cols":1,"rows":1,
             "value_variants":[{"param_id":7,"variants":[
                 {"param_id":40,"labels":{"en":"Ratio"}},{"param_id":41},{"param_id":42}]}]},
            {"widget":"knob","col":1,"row":1,"cols":1,"rows":1,"follows":"op",
             "value_variants":[{"param_id":8,"variants":[null,{"param_id":43},{"param_id":43}]},
                               {"param_id":9,"variants":[null,{"param_id":44},{"param_id":44}]}]}
        ]);
        let parse = |value: &Value| NativeLayout::parse(&serde_json::to_vec(value).unwrap());
        value["required_capabilities"] = json!(["cell-selections"]);
        assert_eq!(
            parse(&value).unwrap_err(),
            LayoutError::Invalid("value variants"),
            "the conditional controls capability must be declared"
        );
        value["required_capabilities"] = json!(["cell-selections", "conditional-controls"]);
        let layout = parse(&value).unwrap();
        let [_, pitch, resonance] = &layout.pages[0].cells[..] else {
            panic!("three cells")
        };
        let entry = &pitch.value_variants[0];
        assert_eq!(entry.binding_at(1.0, 0.0).map(|b| b.param_id), Some(41));
        assert_eq!(entry.binding_at(2.4, 0.0).map(|b| b.param_id), Some(42));
        assert_eq!(entry.binding_at(3.0, 0.0), None, "outside the list");
        assert_eq!(resonance.value_variants[1].binding_at(0.0, 0.0), None);
        // The bindings start at the parameter's minimum (an integer from 1).
        assert_eq!(entry.binding_at(1.0, 1.0).map(|b| b.param_id), Some(40));
        assert_eq!(entry.binding_at(3.0, 1.0).map(|b| b.param_id), Some(42));
        assert_eq!(entry.binding_at(0.0, 1.0), None, "below the minimum");
        assert_eq!(entry.binding_at(4.0, 1.0), None, "above the list");
        assert_eq!(
            resonance.parameter_ids().collect::<BTreeSet<_>>(),
            BTreeSet::from([8, 9, 43, 44]),
            "the followed parameters count as bound"
        );
        let stepped = |id, steps| parameter(id, f64::from(steps), steps, param_flags::STEPPED);
        let level = |id| parameter(id, 1.0, 0, 0);
        let inventory = [
            stepped(7, 2),
            stepped(8, 2),
            stepped(9, 2),
            level(40),
            level(41),
            level(42),
            level(43),
            level(44),
        ];
        assert!(layout.validate_params(&inventory).is_ok());
        let mut few = inventory.clone();
        few[0] = stepped(7, 3);
        assert_eq!(
            layout.validate_params(&few).unwrap_err(),
            LayoutError::Invalid(
                "value variants require one binding per value of a stepped parameter"
            )
        );
        few[0] = level(7);
        assert!(layout.validate_params(&few).is_err(), "a continuous driver");
        for (cell, field, invalid, message) in [
            (2, "value_variants", json!([]), "value variants"),
            (
                1,
                "value_variants",
                json!([{"param_id":7,"variants":[null,null]}]),
                "value variants",
            ),
            (1, "param_id", json!(40), "parameter ID"),
            (
                2,
                "value_variants",
                json!([{"param_id":8,"variants":[null,{"param_id":43}]}]),
                "value variants",
            ),
            (
                1,
                "value_variants",
                json!([{"param_id":40,"variants":[{"param_id":40},{"param_id":41}]}]),
                "value variants",
            ),
            (
                2,
                "variants",
                json!([{"param_id":43},{"param_id":44}]),
                "control variants",
            ),
        ] {
            let mut value = value.clone();
            value["pages"][0]["cells"][cell][field] = invalid;
            assert_eq!(
                parse(&value).unwrap_err(),
                LayoutError::Invalid(message),
                "{field} of cell {cell}"
            );
        }
    }

    #[test]
    fn physical_display_requires_a_normalized_parameter_with_the_same_default() {
        use serde_json::json;

        let mut value: Value = serde_json::from_slice(EXAMPLE).unwrap();
        value["parameter_display"] = json!({
            "42": {
                "min": 1, "max": 2000, "default": 375,
                "scale": "logarithmic", "unit": "milliseconds"
            }
        });
        let parse = |value: &Value| NativeLayout::parse(&serde_json::to_vec(value).unwrap());
        assert_eq!(
            parse(&value).unwrap_err(),
            LayoutError::Invalid("parameter display map"),
            "the capability must be declared"
        );
        value["required_capabilities"] = json!(["parameter-display"]);
        let layout = parse(&value).unwrap();
        let mut time = parameter(42, 1.0, 0, 0);
        time.default = 375.0_f64.ln() / 2000.0_f64.ln();
        let mode = parameter(7, 2.0, 2, param_flags::STEPPED | param_flags::ENUM);
        assert!(
            layout
                .validate_params(&[time.clone(), mode.clone()])
                .is_ok()
        );
        time.default = 0.5;
        assert_eq!(
            layout
                .validate_params(&[time.clone(), mode.clone()])
                .unwrap_err(),
            LayoutError::Invalid("normalized parameter display")
        );
        time.default = 375.0_f64.ln() / 2000.0_f64.ln();
        time.step_count = 1;
        assert_eq!(
            layout.validate_params(&[time, mode]).unwrap_err(),
            LayoutError::Invalid("normalized parameter display")
        );
        value["parameter_display"]["42"]["min"] = json!(0);
        assert_eq!(
            parse(&value).unwrap_err(),
            LayoutError::Invalid("parameter display range"),
            "logarithmic bounds must be positive"
        );
    }

    #[test]
    fn physical_steps_require_matching_inventory_and_valid_localized_labels() {
        use serde_json::json;

        let mut value: Value = serde_json::from_slice(EXAMPLE).unwrap();
        value["required_capabilities"] = json!(["parameter-display"]);
        value["parameter_display"] = json!({
            "42": {
                "min": -2, "max": 2, "default": 0, "steps": 4, "integer": true,
                "scale": "linear", "unit": "none",
                "unit_labels": {"en": "oct", "de": "Okt."},
                "step_labels": { "2": {"en": "Neutral", "de": "Mitte"} }
            }
        });
        let parse = |value: &Value| NativeLayout::parse(&serde_json::to_vec(value).unwrap());
        let layout = parse(&value).unwrap();
        let display = layout.parameter_display(42).unwrap();
        assert_eq!(layout.label(&display.step_labels[&2], "de"), Some("Mitte"));
        assert_eq!(
            layout.label(display.unit_labels.as_ref().unwrap(), "de"),
            Some("Okt.")
        );

        let mut position = parameter(42, 4.0, 4, param_flags::STEPPED);
        position.default = 2.0;
        let mode = parameter(7, 2.0, 2, param_flags::STEPPED | param_flags::ENUM);
        assert!(
            layout
                .validate_params(&[position.clone(), mode.clone()])
                .is_ok()
        );
        position.default = 0.0;
        assert_eq!(
            layout.validate_params(&[position, mode]).unwrap_err(),
            LayoutError::Invalid("normalized parameter display")
        );

        value["parameter_display"]["42"]["step_labels"] = json!({"5": {"en": "Outside"}});
        assert_eq!(
            parse(&value).unwrap_err(),
            LayoutError::Invalid("parameter display range")
        );
        value["parameter_display"]["42"]["step_labels"] = json!({"2": {"de": "Mitte"}});
        assert_eq!(
            parse(&value).unwrap_err(),
            LayoutError::Invalid("labels"),
            "a default-locale label is required"
        );
    }

    #[test]
    fn a_physical_default_must_be_on_its_step_grid() {
        let display = |default| {
            ParameterDisplay::new(0.0, 2.0, default, DisplayScale::Linear, DisplayUnit::None)
                .unwrap()
                .stepped(2, false)
        };
        assert!(display(0.5).is_none());
        assert_eq!(display(1.0 + f64::EPSILON).unwrap().wire_default(), 1.0);
    }

    #[test]
    fn wide_pages_support_number_fields_and_dividers() {
        let mut value: Value = serde_json::from_slice(EXAMPLE).unwrap();
        let page = &mut value["pages"][0];
        page["columns"] = 14.into();
        page["dividers"] = serde_json::json!([9, 11]);
        page["headings"] = serde_json::json!([
            {"col": 12, "row": 1, "cols": 2, "labels": {"en": "Level", "de": "Pegel"}}
        ]);
        page["cells"] = serde_json::json!([{
            "widget": "number", "col": 12, "row": 0, "cols": 2, "rows": 1,
            "half": "top", "param_id": 42,
        }]);
        let parse = |value: &Value| NativeLayout::parse(&serde_json::to_vec(value).unwrap());
        assert_eq!(parse(&value).unwrap().pages[0].dividers, [9, 11]);
        let layout = parse(&value).unwrap();
        assert_eq!(
            layout.label(&layout.pages[0].headings[0].labels, "de"),
            Some("Pegel")
        );
        let mut overlap = value.clone();
        overlap["pages"][0]["headings"][0]["row"] = 0.into();
        assert_eq!(
            parse(&overlap).unwrap_err(),
            LayoutError::Invalid("overlapping cells")
        );
        for dividers in [serde_json::json!([9, 9]), serde_json::json!([13])] {
            let mut invalid = value.clone();
            invalid["pages"][0]["dividers"] = dividers;
            assert_eq!(
                parse(&invalid).unwrap_err(),
                LayoutError::Invalid("page dividers")
            );
        }
    }

    #[test]
    fn graph_and_canvas_bindings_are_validated() {
        let source = include_bytes!("../../../docs/device-extensions/example.json");
        let layout = NativeLayout::parse(source).unwrap();
        assert!(layout.has_canvas());
        assert_eq!(
            layout.validate_params(&[]).unwrap_err(),
            LayoutError::Invalid("unknown parameter ID")
        );
        assert!(layout.validate_params(&[parameter(42, 1.0, 0, 0)]).is_ok());

        let value: Value = serde_json::from_slice(source).unwrap();
        for (path, invalid, message) in [
            ("/pages/0/cells/0/graph/bands", 9.into(), "graph dimensions"),
            (
                "/pages/0/cells/1/graph/slots",
                serde_json::json!({"unknown": 42}),
                "graph slots",
            ),
            ("/pages/0/cells/1/col", 2.into(), "overlapping cells"),
            (
                "/pages/1/cells/0/canvas/key",
                "Needs validation".into(),
                "canvas key",
            ),
            (
                "/pages/1/cells/0/canvas/description",
                serde_json::json!({"de":"Beschreibung"}),
                "labels",
            ),
        ] {
            let mut modified = value.clone();
            *modified.pointer_mut(path).unwrap() = invalid;
            assert_eq!(
                NativeLayout::parse(&serde_json::to_vec(&modified).unwrap()).unwrap_err(),
                LayoutError::Invalid(message),
                "{path}"
            );
        }
    }

    fn layout_with_waveform_asset() -> Value {
        let source = include_bytes!("../../../docs/device-extensions/example.json");
        let mut value: Value = serde_json::from_slice(source).unwrap();
        value["pages"][0]["cells"][2]["graph"]["asset_slot"] = 5.into();
        value
    }

    #[test]
    fn asset_slots_are_numeric_waveform_bindings() {
        let mut value = layout_with_waveform_asset();
        let layout = NativeLayout::parse(&serde_json::to_vec(&value).unwrap()).unwrap();
        assert_eq!(
            layout.pages[0].cells[2].graph.as_ref().unwrap().asset_slot,
            Some(5)
        );
        value["pages"][0]["cells"][0]["graph"]["asset_slot"] = 5.into();
        assert_eq!(
            NativeLayout::parse(&serde_json::to_vec(&value).unwrap()).unwrap_err(),
            LayoutError::Invalid("graph asset slot")
        );
        value["pages"][0]["cells"][0]["graph"]
            .as_object_mut()
            .unwrap()
            .remove("asset_slot");
        value["pages"][0]["cells"][2]["graph"]["asset_slot"] = (-1).into();
        assert_eq!(
            NativeLayout::parse(&serde_json::to_vec(&value).unwrap()).unwrap_err(),
            LayoutError::Invalid("document fields")
        );
    }

    #[test]
    fn tap_bindings_match_the_graph_role_and_key_syntax() {
        let source = include_bytes!("../../../docs/device-extensions/example.json");
        let mut value: Value = serde_json::from_slice(source).unwrap();
        let graph = value.pointer_mut("/pages/0/cells/0/graph").unwrap();
        graph["signal_taps"] = serde_json::json!({"spectrum": "main-output"});
        let layout = NativeLayout::parse(&serde_json::to_vec(&value).unwrap()).unwrap();
        let graph = layout.pages[0].cells[0].graph.as_ref().unwrap();
        assert_eq!(graph.signal_taps["spectrum"], "main-output");

        value["pages"][0]["cells"][0]["graph"]["signal_taps"] =
            serde_json::json!({"level": "main-output"});
        assert_eq!(
            NativeLayout::parse(&serde_json::to_vec(&value).unwrap()).unwrap_err(),
            LayoutError::Invalid("graph signal taps")
        );
        value["pages"][0]["cells"][0]["graph"]["signal_taps"] =
            serde_json::json!({"spectrum": "invalid key"});
        assert_eq!(
            NativeLayout::parse(&serde_json::to_vec(&value).unwrap()).unwrap_err(),
            LayoutError::Invalid("graph signal taps")
        );
    }

    #[test]
    fn gain_reduction_meter_requires_a_full_column_and_a_named_tap() {
        use serde_json::json;

        let document = json!({
            "default_locale": "en", "locales": ["en"],
            "pages": [{"key": "main", "labels": {"en": "Main"}, "columns": 4, "cells": [
                {"widget": "meter_gr", "col": 3, "row": 0, "cols": 1, "rows": 3,
                 "reduction_tap": "limiter-gr"}
            ]}]
        });
        let parse = |value: &Value| NativeLayout::parse(&serde_json::to_vec(value).unwrap());
        let layout = parse(&document).unwrap();
        let meter = &layout.pages[0].cells[0];
        assert_eq!(meter.widget, Widget::MeterGr);
        assert_eq!(meter.reduction_tap.as_deref(), Some("limiter-gr"));
        assert!(layout.validate_params(&[]).is_ok());
        for (field, value, message) in [
            ("col", json!(4), "cell geometry"),
            ("row", json!(1), "cell geometry"),
            ("rows", json!(2), "cell geometry"),
            ("cols", json!(2), "cell geometry"),
            ("half", json!("top"), "cell geometry"),
            (
                "reduction_tap",
                json!("invalid key"),
                "reduction tap binding",
            ),
            ("reduction_tap", Value::Null, "reduction tap key"),
            ("param_id", json!(42), "parameter ID"),
            ("labels", json!({"en": "Level"}), "display binding"),
        ] {
            let mut invalid = document.clone();
            invalid["pages"][0]["cells"][0][field] = value;
            assert_eq!(
                parse(&invalid).unwrap_err(),
                LayoutError::Invalid(message),
                "{field}"
            );
        }
        let mut invalid = document.clone();
        invalid["pages"][0]["cells"][0]
            .as_object_mut()
            .unwrap()
            .remove("reduction_tap");
        assert_eq!(
            parse(&invalid).unwrap_err(),
            LayoutError::Invalid("reduction tap binding")
        );
        let mut invalid = document.clone();
        invalid["pages"][0]["cells"].as_array_mut().unwrap().push(
            json!({"widget": "number", "col": 3, "row": 2, "cols": 1, "rows": 1,
                   "half": "bottom", "param_id": 42}),
        );
        assert_eq!(
            parse(&invalid).unwrap_err(),
            LayoutError::Invalid("overlapping cells")
        );
    }

    #[test]
    fn pad_banks_require_one_shared_grid_and_distinct_bindings() {
        use serde_json::json;
        let grid = json!({"widget": "pad_grid", "col": 0, "row": 0, "cols": 2, "rows": 1});
        let toggle = json!({"widget":"toggle_button", "col": 0, "row": 1, "cols": 2,
                            "rows": 1, "half": "top", "param_id": 7});
        let document = json!({
            "default_locale": "en", "locales": ["en", "de"],
            "required_capabilities": [CAP_PAD_BANK],
            "pad_bank": {
                "pads": [{"note": 36, "asset_slot": 4}, {"note": 42, "asset_slot": 9}],
                "activity_tap": "pad-activity", "follow_param": 7
            },
            "pages": [
                {"key": "left", "columns": 3, "labels": {"en": "Left", "de": "Links"},
                 "cells": [grid, toggle]},
                {"key": "right", "columns": 3, "labels": {"en": "Right", "de": "Rechts"},
                 "cells": [grid, toggle]}
            ]
        });
        let parse = |value: &Value| NativeLayout::parse(&serde_json::to_vec(value).unwrap());
        let layout = parse(&document).unwrap();
        assert!(
            layout
                .validate_params(&[parameter(7, 1.0, 1, param_flags::STEPPED)])
                .is_ok()
        );
        let bank = layout.pad_bank.unwrap();
        assert_eq!(
            bank.pads[1],
            Pad {
                note: 42,
                asset_slot: Some(9),
                name: None,
                note_name: None,
                articulations: Vec::new(),
            }
        );
        assert_eq!(bank.presentation, PadPresentation::Grid);
        assert!(!bank.overview);
        for (path, value, message) in [
            ("/required_capabilities", json!([]), "pad bank capability"),
            ("/pad_bank/pads/1/note", json!(36), "pad bank notes"),
            ("/pad_bank/pads/1/note", json!(128), "pad bank notes"),
            ("/pad_bank/overview", json!(true), "pad bank page count"),
            (
                "/pad_bank/presentation",
                json!({"tabs": null}),
                "pad bank object",
            ),
            ("/pad_bank/presentation", json!("tabs"), "pad tab bindings"),
            ("/pad_bank/pads/1/asset_slot", json!(4), "pad bank bindings"),
            ("/pad_bank/pads/0", json!([36, 4]), "pad bank object"),
            (
                "/pad_bank/activity_tap",
                json!("Invalid key"),
                "pad bank bindings",
            ),
            ("/pad_bank/follow_param", json!(8), "pad grid bindings"),
            ("/pages/1/cells/0/col", json!(1), "pad grid bindings"),
            ("/pages/1/cells/0/rows", json!(2), "pad grid bindings"),
        ] {
            let mut invalid = document.clone();
            match invalid.pointer_mut(path) {
                Some(slot) => *slot = value,
                None => {
                    let (parent, key) = path.rsplit_once('/').unwrap();
                    invalid.pointer_mut(parent).unwrap()[key] = value;
                }
            }
            assert_eq!(
                parse(&invalid).unwrap_err(),
                LayoutError::Invalid(message),
                "{path}"
            );
        }
    }

    /// A sample-less tab bank (Kessel's shape): an overview page, then one page per pad.
    fn tab_bank_document() -> Value {
        use serde_json::json;
        let knob = json!({"widget": "knob", "col": 0, "row": 0, "cols": 1, "rows": 1,
                          "param_id": 1});
        let page = |key: &str, en: &str| json!({"key": key, "columns": 2, "labels": {"en": en, "de": en}, "cells": [knob]});
        json!({
            "default_locale": "en", "locales": ["en", "de"],
            "required_capabilities": [CAP_PAD_BANK],
            "pad_bank": {
                "presentation": "tabs", "overview": true, "activity_tap": "pads",
                "pads": [
                    {"note": 36, "name": {"en": "Kick", "de": "Bassdrum"}},
                    {"note": 38, "name": {"en": "Snare", "de": "Snare"},
                     "articulations": [
                        {"note": 40, "name": {"en": "Rimshot", "de": "Rimshot"},
                         "default_row": true},
                        {"note": 37, "name": {"en": "Cross-stick", "de": "Rimclick"}}]}
                ]
            },
            "pages": [page("kit", "Kit"), page("kick", "Kick"), page("snare", "Snare")]
        })
    }

    #[test]
    fn a_primary_note_has_its_own_localized_name() {
        use serde_json::json;

        let mut document = tab_bank_document();
        let pad = "/pad_bank/pads/1";
        document.pointer_mut(pad).unwrap()["note_name"] =
            json!({"en": "Snare head", "de": "Snarefell"});
        let parse = |value: &Value| NativeLayout::parse(&serde_json::to_vec(value).unwrap());
        let layout = parse(&document).unwrap();
        let bank = layout.pad_bank.as_ref().unwrap();
        let name = |note, lang| {
            bank.note_labels(note)
                .and_then(|name| layout.label(name, lang))
        };
        assert_eq!(name(38, "en"), Some("Snare head"));
        assert_eq!(name(38, "de"), Some("Snarefell"));
        assert_eq!(name(40, "de"), Some("Rimshot"));
        assert_eq!(name(36, "de"), Some("Bassdrum"));
        assert_eq!(
            layout.label(bank.pads[1].name.as_ref().unwrap(), "en"),
            Some("Snare")
        );

        for (invalid, reason) in [
            (json!("Snare head"), "pad bank object"),
            (Value::Null, "pad bank object"),
            (json!({}), "labels"),
            (json!({"de": "Snarefell"}), "labels"),
            (json!({"en": "Snare head", "fr": "Caisse claire"}), "labels"),
        ] {
            document.pointer_mut(pad).unwrap()["note_name"] = invalid;
            assert_eq!(parse(&document).unwrap_err(), LayoutError::Invalid(reason));
        }
    }

    #[test]
    fn a_tab_bank_needs_no_samples_but_names_and_unique_notes() {
        use serde_json::json;
        let document = tab_bank_document();
        let parse = |value: &Value| NativeLayout::parse(&serde_json::to_vec(value).unwrap());
        let layout = parse(&document).unwrap();
        assert!(!layout.has_audio_asset_editor());
        let bank = layout.pad_bank.as_ref().unwrap();
        assert_eq!(bank.presentation, PadPresentation::Tabs);
        assert!(bank.overview);
        assert_eq!(bank.pads[0].asset_slot, None);
        assert_eq!(
            bank.pads[1].articulations[0],
            PadNote {
                note: 40,
                name: [("en", "Rimshot"), ("de", "Rimshot")]
                    .map(|(tag, text)| (tag.to_owned(), text.to_owned()))
                    .into(),
                default_row: true,
            }
        );
        assert!(!bank.pads[1].articulations[1].default_row);
        assert_eq!(bank.pads[1].notes().collect::<Vec<_>>(), [38, 40, 37]);
        assert_eq!(
            [36, 38, 40, 37, 42].map(|note| bank.pad_of_note(note)),
            [Some(0), Some(1), Some(1), Some(1), None]
        );
        assert_eq!(
            [0, 1, 2, 3].map(|page| bank.pad_of_page(page)),
            [None, Some(0), Some(1), None]
        );
        assert_eq!(
            bank.note_labels(37)
                .and_then(|name| layout.label(name, "de")),
            Some("Rimclick")
        );
        assert_eq!(
            bank.note_labels(36)
                .and_then(|name| layout.label(name, "de")),
            Some("Bassdrum")
        );
        // The parsed bank serializes to the same document members.
        assert_eq!(serde_json::to_value(bank).unwrap(), {
            let mut expected = document["pad_bank"].clone();
            expected["follow_param"] = Value::Null;
            expected
        });

        let removed = |path: &str| {
            let mut invalid = document.clone();
            let (parent, key) = path.rsplit_once('/').unwrap();
            invalid
                .pointer_mut(parent)
                .unwrap()
                .as_object_mut()
                .unwrap()
                .remove(key);
            parse(&invalid)
        };
        assert_eq!(
            removed("/pad_bank/pads/0/name").unwrap_err(),
            LayoutError::Invalid("pad bank names")
        );
        // Without the overview, the pages no longer match the pads.
        assert_eq!(
            removed("/pad_bank/overview").unwrap_err(),
            LayoutError::Invalid("pad bank page count")
        );
        // A grid bank has no page switch that leads back to an overview page.
        let mut grid = document.clone();
        grid["pad_bank"]["presentation"] = json!("grid");
        assert_eq!(
            parse(&grid).unwrap_err(),
            LayoutError::Invalid("pad bank overview")
        );
        for (path, value, message) in [
            // Articulation notes are unique across the bank, against primary notes too.
            (
                "/pad_bank/pads/1/articulations/1/note",
                json!(40),
                "pad bank notes",
            ),
            (
                "/pad_bank/pads/1/articulations/1/note",
                json!(36),
                "pad bank notes",
            ),
            (
                "/pad_bank/pads/1/articulations/0/note",
                json!(128),
                "pad bank notes",
            ),
            ("/pad_bank/pads/0/name", json!({}), "labels"),
            ("/pad_bank/pads/0/name", json!({"de": "Bassdrum"}), "labels"),
            (
                "/pad_bank/pads/0/name",
                json!({"fr": "Grosse caisse"}),
                "labels",
            ),
            ("/pad_bank/pads/0/name", json!("Kick"), "pad bank object"),
            (
                "/pad_bank/pads/1/articulations/0/name",
                json!({"de": "Rand"}),
                "labels",
            ),
            (
                "/pad_bank/pads/1/articulations/0",
                json!([40, {}]),
                "pad bank object",
            ),
            (
                "/pad_bank/pads/1/articulations",
                json!({}),
                "pad bank object",
            ),
            ("/pad_bank/presentation", json!("list"), "document fields"),
            (
                "/pad_bank/pads/0/asset_slot",
                json!(u32::MAX),
                "pad bank bindings",
            ),
            (
                "/pages/0/cells/0",
                json!({"widget": "pad_grid", "col": 0, "row": 0, "cols": 2, "rows": 1}),
                "pad tab bindings",
            ),
        ] {
            let mut invalid = document.clone();
            match invalid.pointer_mut(path) {
                Some(slot) => *slot = value,
                None => {
                    let (parent, key) = path.rsplit_once('/').unwrap();
                    invalid.pointer_mut(parent).unwrap()[key] = value;
                }
            }
            assert_eq!(
                parse(&invalid).unwrap_err(),
                LayoutError::Invalid(message),
                "{path}"
            );
        }
        let mut articulations = document.clone();
        articulations["pad_bank"]["pads"][0]["articulations"] = Value::Array(
            (0..=MAX_PAD_ARTICULATIONS)
                .map(|i| json!({"note": 60 + i, "name": {"en": "Hit"}}))
                .collect(),
        );
        assert_eq!(
            parse(&articulations).unwrap_err(),
            LayoutError::Invalid("pad bank object")
        );
        // A sample pad may carry a name as well; a tab bank may mix both.
        let mut mixed = document.clone();
        mixed["pad_bank"]["pads"][0]["asset_slot"] = json!(3);
        assert!(parse(&mixed).unwrap().has_audio_asset_editor());
    }

    /// A kit page and two part pages, each part a parameter group with factory presets.
    fn param_groups_document() -> Value {
        use serde_json::json;
        let page = |key: &str, en: &str, ids: &[u32]| {
            let cells: Vec<Value> = ids
                .iter()
                .enumerate()
                .map(|(col, id)| {
                    json!({"widget": "knob", "col": col, "row": 0, "cols": 1, "rows": 1,
                           "param_id": id})
                })
                .collect();
            json!({"key": key, "columns": 4, "labels": {"en": en}, "cells": cells})
        };
        json!({
            "default_locale": "en", "locales": ["en", "de"],
            "required_capabilities": [CAP_PARAM_GROUPS],
            "pages": [page("kit", "Kit", &[1]), page("kick", "Kick", &[2, 3]),
                      page("snare", "Snare", &[4, 5])],
            "param_groups": [
                {"key": "kick", "name": {"en": "Kick", "de": "Bassdrum"}, "params": [2, 3],
                 "page": 1},
                {"key": "snare", "name": {"en": "Snare"}, "params": [4, 5], "page": 2}
            ],
            "group_presets": [
                {"group": "kick", "name": {"en": "Studio"}},
                {"group": "kick", "name": {"en": "Funk"},
                 "values": [{"param_id": 2, "value": 0.25}]},
                {"group": "snare", "name": {"en": "Funk"},
                 "values": [{"param_id": 4, "value": 0.75}, {"param_id": 5, "value": 1.0}]}
            ]
        })
    }

    #[test]
    fn parameter_groups_are_disjoint_named_and_offer_their_presets() {
        use serde_json::json;
        let document = param_groups_document();
        let parse = |value: &Value| NativeLayout::parse(&serde_json::to_vec(value).unwrap());
        let layout = parse(&document).unwrap();
        let inventory: Vec<_> = (1..=5).map(|id| parameter(id, 1.0, 0, 0)).collect();
        layout.validate_params(&inventory).unwrap();
        assert_eq!(layout.param_groups().len(), 2);
        let kick = layout.param_group("kick").unwrap();
        assert_eq!((kick.params.as_slice(), kick.page), (&[2, 3][..], Some(1)));
        assert_eq!(layout.label(&kick.name, "de"), Some("Bassdrum"));
        assert_eq!(layout.param_group_on_page(2).unwrap().key, "snare");
        assert!(layout.param_group_on_page(0).is_none());
        let names = |key| {
            layout
                .group_presets(key)
                .map(|preset| layout.label(&preset.name, "de").unwrap())
                .collect::<Vec<_>>()
        };
        assert_eq!(names("kick"), ["Studio", "Funk"]);
        assert_eq!(names("snare"), ["Funk"]);
        let funk = layout.group_presets("kick").nth(1).unwrap();
        assert_eq!(
            funk.values,
            [ParamValue {
                param_id: 2,
                value: 0.25
            }]
        );
        assert!(
            layout
                .group_presets("kick")
                .next()
                .unwrap()
                .values
                .is_empty()
        );

        for (path, value, message) in [
            ("/required_capabilities", json!([]), "parameter groups"),
            ("/param_groups", json!([]), "parameter groups"),
            ("/param_groups/0", json!(["kick"]), "parameter groups"),
            ("/param_groups/0/name", json!("Kick"), "parameter groups"),
            ("/param_groups/0/params", json!([]), "parameter groups"),
            ("/param_groups/0/name", json!({"de": "Bassdrum"}), "labels"),
            (
                "/param_groups/1/key",
                json!("kick"),
                "parameter group bindings",
            ),
            (
                "/param_groups/1/key",
                json!("Snare"),
                "parameter group bindings",
            ),
            // Groups are disjoint.
            (
                "/param_groups/1/params/0",
                json!(3),
                "parameter group bindings",
            ),
            (
                "/param_groups/1/params/0",
                json!(u32::MAX),
                "parameter group bindings",
            ),
            // One group per page, on a page that exists.
            ("/param_groups/1/page", json!(1), "parameter group bindings"),
            ("/param_groups/1/page", json!(3), "parameter group bindings"),
            (
                "/group_presets/0/group",
                json!("toms"),
                "group preset group",
            ),
            ("/group_presets/0", json!(["kick", {}]), "group presets"),
            ("/group_presets/0/name", json!({"de": "Studio"}), "labels"),
            (
                "/group_presets/1/values/0/param_id",
                json!(4),
                "group preset values",
            ),
            (
                "/group_presets/2/values/1/param_id",
                json!(4),
                "group preset values",
            ),
            (
                "/group_presets/1/values/0",
                json!([2, 0.25]),
                "group presets",
            ),
        ] {
            let mut invalid = document.clone();
            *invalid.pointer_mut(path).unwrap() = value;
            assert_eq!(
                parse(&invalid).unwrap_err(),
                LayoutError::Invalid(message),
                "{path}"
            );
        }
        // Presets need the capability (and groups to belong to).
        let mut presets_only = document.clone();
        presets_only.as_object_mut().unwrap().remove("param_groups");
        presets_only["required_capabilities"] = json!([]);
        assert_eq!(
            parse(&presets_only).unwrap_err(),
            LayoutError::Invalid("group presets")
        );
        // A group without a page loads only through a preset of the device.
        let mut no_page = document.clone();
        no_page["param_groups"][1]
            .as_object_mut()
            .unwrap()
            .remove("page");
        assert!(parse(&no_page).unwrap().param_group_on_page(2).is_none());

        // The live inventory: group parameters exist and are writable, preset values fit.
        assert_eq!(
            layout.validate_params(&inventory[..4]).unwrap_err(),
            LayoutError::Invalid("unknown parameter group ID")
        );
        let mut hidden = inventory.clone();
        hidden[2].flags = param_flags::HIDDEN;
        assert_eq!(
            layout.validate_params(&hidden).unwrap_err(),
            LayoutError::Invalid("unsupported parameter group parameter")
        );
        let mut narrow = inventory.clone();
        narrow[3].max = 0.5;
        assert_eq!(
            layout.validate_params(&narrow).unwrap_err(),
            LayoutError::Invalid("group preset value outside its parameter")
        );
        let mut far = document.clone();
        far["group_presets"][1]["values"][0]["value"] = json!(f64::MAX);
        assert_eq!(
            parse(&far)
                .unwrap()
                .validate_params(&inventory)
                .unwrap_err(),
            LayoutError::Invalid("group preset value outside its parameter")
        );
    }

    #[test]
    fn source_fraction_trim_requires_an_asset_and_continuous_unit_parameters() {
        let mut value = layout_with_waveform_asset();
        let graph = &mut value["pages"][0]["cells"][2]["graph"];
        graph["trim_unit"] = "source_fraction".into();
        graph["slots"] = serde_json::json!({"end": 42});
        assert_eq!(
            NativeLayout::parse(&serde_json::to_vec(&value).unwrap()).unwrap_err(),
            LayoutError::Invalid("waveform source fraction capability")
        );
        value["required_capabilities"] = serde_json::json!([CAP_SOURCE_FRACTION_TRIM]);
        let layout = NativeLayout::parse(&serde_json::to_vec(&value).unwrap()).unwrap();
        assert!(layout.validate_params(&[parameter(42, 1.0, 0, 0)]).is_ok());
        assert_eq!(
            layout
                .validate_params(&[parameter(42, 500.0, 0, 0)])
                .unwrap_err(),
            LayoutError::Invalid("waveform source fraction range")
        );
        assert_eq!(
            layout
                .validate_params(&[parameter(42, 1.0, 1, param_flags::STEPPED)])
                .unwrap_err(),
            LayoutError::Invalid("waveform source fraction range")
        );
        value["pages"][0]["cells"][2]["graph"]
            .as_object_mut()
            .unwrap()
            .remove("asset_slot");
        assert_eq!(
            NativeLayout::parse(&serde_json::to_vec(&value).unwrap()).unwrap_err(),
            LayoutError::Invalid("waveform trim unit")
        );
    }

    #[test]
    fn waveform_audition_requires_a_numeric_midi_note_control() {
        let mut value = layout_with_waveform_asset();
        value["pages"][0]["cells"][2]["graph"]["audition_note"] = 43.into();
        let layout = NativeLayout::parse(&serde_json::to_vec(&value).unwrap()).unwrap();
        let trim = parameter(42, 1.0, 0, 0);
        assert_eq!(
            layout
                .validate_params(std::slice::from_ref(&trim))
                .unwrap_err(),
            LayoutError::Invalid("unknown parameter ID")
        );
        assert_eq!(
            layout
                .validate_params(&[trim.clone(), parameter(43, 127.0, 0, 0)])
                .unwrap_err(),
            LayoutError::Invalid("waveform audition note range")
        );
        assert!(
            layout
                .validate_params(&[trim, parameter(43, 127.0, 127, param_flags::STEPPED)])
                .is_ok()
        );
    }

    #[test]
    fn waveform_markers_require_an_asset_slot() {
        let mut value = layout_with_waveform_asset();
        value["pages"][0]["cells"][2]["graph"]["waveform_markers"] = true.into();
        let layout = NativeLayout::parse(&serde_json::to_vec(&value).unwrap()).unwrap();
        assert!(
            layout.pages[0].cells[2]
                .graph
                .as_ref()
                .unwrap()
                .waveform_markers
        );
        value["pages"][0]["cells"][2]["graph"]
            .as_object_mut()
            .unwrap()
            .remove("asset_slot");
        assert_eq!(
            NativeLayout::parse(&serde_json::to_vec(&value).unwrap()).unwrap_err(),
            LayoutError::Invalid("waveform markers require an asset slot")
        );
    }

    #[test]
    fn a_playhead_requires_a_waveform_with_an_asset_slot() {
        let mut value = layout_with_waveform_asset();
        value["pages"][0]["cells"][2]["graph"]["signal_taps"] =
            serde_json::json!({"playhead": "sample-position"});
        let layout = NativeLayout::parse(&serde_json::to_vec(&value).unwrap()).unwrap();
        let graph = layout.pages[0].cells[2].graph.as_ref().unwrap();
        assert_eq!(graph.signal_taps["playhead"], "sample-position");
        value["pages"][0]["cells"][2]["graph"]
            .as_object_mut()
            .unwrap()
            .remove("asset_slot");
        assert_eq!(
            NativeLayout::parse(&serde_json::to_vec(&value).unwrap()).unwrap_err(),
            LayoutError::Invalid("graph signal taps")
        );
    }

    #[test]
    fn rejects_positional_objects_and_non_string_tags() {
        use serde_json::json;
        let example: Value = serde_json::from_slice(EXAMPLE).unwrap();
        let array = json!([
            example["default_locale"],
            example["locales"],
            example["pages"]
        ]);
        assert_eq!(
            NativeLayout::parse(&serde_json::to_vec(&array).unwrap()),
            Err(LayoutError::Invalid("document object"))
        );
        let mut modified = example.clone();
        modified["pages"][0]["future"] = json!(true);
        modified["pages"][0]["cells"][0]["future"] = json!([]);
        modified["pages"][0]["cells"][1]["choices"][0]["future"] = json!({});
        assert!(NativeLayout::parse(&serde_json::to_vec(&modified).unwrap()).is_ok());

        for (pointer, invalid, message) in [
            (
                "/pages/0",
                json!(["main", {"en": "Main"}, 4, example["pages"][0]["cells"]]),
                "page object",
            ),
            (
                "/pages/0/cells/0",
                json!(["knob", 0, 0, 1, 1, null, 42, null, null]),
                "cell object",
            ),
            (
                "/pages/0/cells/0/widget",
                json!({"knob": null}),
                "widget tag",
            ),
            ("/pages/0/cells/1/half", json!({"top": null}), "half tag"),
            ("/pages/0/cells/1/half", Value::Null, "half tag"),
            (
                "/pages/0/cells/1/choices/0",
                json!([0, {"en": "Clean"}]),
                "choice objects",
            ),
        ] {
            let mut modified = example.clone();
            *modified.pointer_mut(pointer).unwrap() = invalid;
            assert_eq!(
                NativeLayout::parse(&serde_json::to_vec(&modified).unwrap()).unwrap_err(),
                LayoutError::Invalid(message),
                "{pointer}"
            );
        }
    }

    #[test]
    fn enum_bounds_match_the_choices_exactly() {
        let mut layout = NativeLayout::parse(EXAMPLE).unwrap();
        let choices = layout.pages[0].cells[1].choices.as_mut().unwrap();
        choices.truncate(2);
        choices[0].value = -1;
        choices[1].value = 0;
        let mut mode = parameter(7, 0.0, 1, param_flags::STEPPED | param_flags::ENUM);
        mode.min = -1.0;
        let gain = parameter(42, 1.0, 0, 0);
        assert!(
            layout
                .validate_params(&[gain.clone(), mode.clone()])
                .is_ok()
        );
        mode.max = 1e-20;
        assert_eq!(
            layout
                .validate_params(&[gain.clone(), mode.clone()])
                .unwrap_err(),
            LayoutError::Invalid("enum values")
        );
        mode.max = 0.0;
        layout.pages[0].cells[1].choices.as_mut().unwrap().clear();
        assert_eq!(
            layout.validate_params(&[gain, mode]),
            Err(LayoutError::Invalid("choice count"))
        );
    }

    #[test]
    fn rejects_bad_documents_and_unsupported_capabilities() {
        assert_eq!(
            NativeLayout::parse(&vec![b' '; MAX_BYTES as usize + 1]).unwrap_err(),
            LayoutError::Invalid("document size")
        );
        let mut example: Value = serde_json::from_slice(EXAMPLE).unwrap();
        example["required_capabilities"] = serde_json::json!(["extra"]);
        assert_eq!(
            NativeLayout::parse(&serde_json::to_vec(&example).unwrap()),
            Err(LayoutError::Unsupported)
        );
        example["required_capabilities"] = serde_json::json!([]);
        example["optional"] = serde_json::json!({"forward": true});
        assert!(NativeLayout::parse(&serde_json::to_vec(&example).unwrap()).is_ok());
        example["pages"][0]["cells"][1]["col"] = 0.into();
        assert_eq!(
            NativeLayout::parse(&serde_json::to_vec(&example).unwrap()).unwrap_err(),
            LayoutError::Invalid("overlapping cells")
        );
        let duplicate = br#"{"unknown":{"key":0,"key":1}}"#;
        assert_eq!(
            NativeLayout::parse(duplicate),
            Err(LayoutError::Invalid("JSON syntax or duplicate keys"))
        );
    }
}
