//! Device chain sizes. The frame, the grid and the chain come from `komponist_tokens::device`
//! (`design/device-tokens.json`); this module holds what the handoff gives only in its generator
//! (`geraete_page_generator.py` `frame()`, `collapsed()`, `foreign()`) or in the older chain
//! design (`Screens.dc.html` `devicesChain()`), with the source. Values equal to a token use it.

use komponist_tokens::{device, size, space};

/// The chain head's height (`device.chain.header_h`).
pub const HEADER_HEIGHT: f32 = device::chain::HEADER_H;
/// Horizontal padding of the chain head (`devicesChain()` `padding:0 8px`).
pub const HEADER_PAD_X: f32 = space::SPACE_2;
/// Gap between colour mark, track name and the chain (`devicesChain()` `gap:10px`).
pub const HEADER_GAP: f32 = space::SPACE_2 + space::SPACE_0_5;
/// The track's colour mark (`devicesChain()` `width:8px; height:8px; border-radius:2px`).
pub const MARK: f32 = space::SPACE_2;
/// Padding of a name in the chain head (`surface.3` chip behind a visible device; not in the
/// design, the chip needs some air): horizontal …
pub const CHIP_PAD_X: f32 = space::SPACE_1_5;
/// … and the gap around the „›“ between two names.
pub const CHAIN_SEPARATOR_GAP: f32 = space::SPACE_1_5;
/// The chain head's name separator (HANDOFF §9 `hexa › eq › presse`).
pub const CHAIN_SEPARATOR: &str = "\u{203a}";

/// Padding of the chain (`device.chain.padding`).
pub const BODY_PAD: f32 = device::chain::PADDING;
/// Gap between the frames (`device.chain.gap`).
pub const CARD_GAP: f32 = device::chain::GAP;
/// The drop slot at the end (`device.chain.drop_slot_w`).
pub const DROP_AREA_WIDTH: f32 = device::chain::DROP_SLOT_W;
/// The scrollbars' thickness (`device.chain.scrollbar_h`).
pub const SCROLLBAR: f32 = device::chain::SCROLLBAR_H;
/// The height below which the chain scrolls vertically: head, padding above and below, frame
/// (`28 + 2·10 + 244 = 292`; with the dock's tab strip `size.tab` 28 that is the 320 px of the
/// default dock, HANDOFF §3; owner 2026-11-14: below it the area scrolls).
pub const CHAIN_MIN_HEIGHT: f32 = HEADER_HEIGHT + 2.0 * BODY_PAD + device::frame::TOTAL_H;

/// Parameter columns of the auto-layout (`foreign()` `cols=4`; `params::AUTO_COLUMNS`).
pub const COLUMNS: usize = 4;
/// The file selector and time readout share the waveform toolbar with navigation.
pub const SAMPLER_FILE_WIDTH: f32 = 144.0;
pub const SAMPLER_FILE_INFO_WIDTH: f32 = 144.0;
/// A 20 ms waveform window is narrow enough to place transient and loop markers by eye.
pub const WAVEFORM_MIN_ZOOM: f64 = 0.020;
/// Four divisions across the proposed waveform.
pub const SAMPLER_TICK_COUNT: u8 = 4;
/// Columns of a frame that shows a message (loading, crashed, missing): `foreign()`'s 252 px.
pub const MESSAGE_COLUMNS: u8 = 4;

/// Left padding of the head (`device.frame.head_padding` `[0,4,0,8]`).
pub const HEAD_PAD_LEFT: f32 = device::frame::HEAD_PADDING[3];
/// Right padding of the head.
pub const HEAD_PAD_RIGHT: f32 = device::frame::HEAD_PADDING[1];
/// Gap between the head's parts (`device.frame.head_gap`).
pub const HEAD_GAP: f32 = device::frame::HEAD_GAP;
/// The power square's hit area (the square is 10 px, too small to hit; not in the design).
pub const POWER_HIT: f32 = size::CONTROL_COMPACT;
/// The name keeps at least this much room in the head (not in the design: about what `foreign()`
/// leaves for a name next to tag and „Öffnen“); a narrow frame widens.
pub const NAME_MIN_WIDTH: f32 = 64.0;
/// Format tag padding (`foreign()` `padding:1px 4px`): horizontal …
pub const TAG_PAD_X: f32 = space::SPACE_1;
/// … and vertical.
pub const TAG_PAD_Y: f32 = 1.0;
/// The preset button's text padding (`frame()` `padding:0 6px`).
pub const PRESET_PAD_X: f32 = space::SPACE_1_5;
/// The page switch's frame padding (`frame()` `padding:1px`) …
pub const PAGES_PAD: f32 = 1.0;
/// … and the gap between its segments (`gap:1px`).
pub const PAGES_GAP: f32 = 1.0;
/// Radius of the page switch's frame and of the ⋯ and preset buttons (`border-radius:3px`).
pub const HEAD_RADIUS: f32 = komponist_tokens::radius::M;
/// Radius of a page segment (`border-radius:2px`).
pub const PAGE_SEGMENT_RADIUS: f32 = komponist_tokens::radius::S;
/// Body opacity of a bypassed device (`filter:saturate(0.15);opacity:0.5`) …
pub const BYPASS_OPACITY: f32 = 0.5;
/// … and its saturation.
pub const BYPASS_SATURATION: f32 = 0.15;
/// The red edge of a crashed frame (`boxShadow:'inset 0 2px 0 '+C.clip`).
pub const CRASH_EDGE: f32 = space::SPACE_0_5;
/// A collapsed frame: padding above the power square (`padding-top:9px`) …
pub const COLLAPSED_TOP: f32 = 9.0;
/// … and the gap to the vertical name (`gap:10px`).
pub const COLLAPSED_GAP: f32 = space::SPACE_2 + space::SPACE_0_5;

/// Padding of the message block ("Lädt …", "Abgestürzt": `msgS` `padding:12`) …
pub const MESSAGE_PAD: f32 = space::SPACE_3;
/// … and the gap between its parts (`gap:8`).
pub const MESSAGE_GAP: f32 = space::SPACE_2;
/// The progress bar of a loading card (`progS`: `height:4`).
pub const PROGRESS_HEIGHT: f32 = space::SPACE_1;
/// The progress bar's fill (`progFill`: `width:'40%'`); loading reports no progress, so the
/// design's still picture is kept (animations are off).
pub const PROGRESS_FILL: f32 = 0.4;

/// A knob cell: space above the knob (`W_knob` `padding-top:2px`), the gap between knob, name and
/// value (`gap:2px`).
pub const CELL_PAD_TOP: f32 = 2.0;
/// The gap between a knob, its name and its value.
pub const CELL_GAP: f32 = 2.0;

/// Dash and gap of the drop slot's 1 px dashed border (Chromium draws CSS `dashed` at 1 px as 3
/// on, 3 off).
pub const DASH: [f32; 2] = [3.0, 3.0];
/// Padding of the drop slot's hint (`dvDrop` `padding:12px`).
pub const DROP_AREA_PAD: f32 = space::SPACE_3;
/// The insert line while dragging (`dvDrop`: `width:2`, centred in the gap).
pub const INSERT_LINE: f32 = space::SPACE_0_5;

/// The add menu behind the drop slot (owner request 2026-11-15, not in the design): its width
/// (the slot is narrower than a device name plus format tag needs) …
pub const ADD_MENU_WIDTH: f32 = 240.0;
/// … its highest extent before the list scrolls …
pub const ADD_MENU_MAX_HEIGHT: f32 = 320.0;
/// … the space it keeps to the window edge …
pub const ADD_MENU_MARGIN: f32 = space::SPACE_2;
/// … and the gap between its search field and the list.
pub const ADD_MENU_GAP: f32 = space::SPACE_1;
/// The „+“ above the drop slot's hint: its size …
pub const ADD_GLYPH: f32 = 12.0;
/// … stroke …
pub const ADD_GLYPH_STROKE: f32 = 1.5;
/// … and the gap to the hint.
pub const ADD_GLYPH_GAP: f32 = space::SPACE_2;

/// The sidechain chip in a device head (WP-104, routing proposal 08-sidechain-kopf (internal notes),
/// variant C, not in the handoff): the source dot's diameter …
pub const SC_DOT: f32 = 6.0;

/// The parameter list of a device card (#462): the modulation matrix of the Hexa parity proposal
/// (mockup `4-matrix`, internal notes; the list is 416 × 200, its rows 20 high).
/// The parameter grid (#460, [`super::param_grid`]): mockup `4-matrix` of the Hexa parity proposal
/// (internal notes), `routing_svg` in its `gen.py`, in a grid of 296 × 208.
pub mod param_grid {
    use komponist_tokens::space;

    /// Left of the first column: room for the row names (`left = 34`).
    pub const COLUMNS_X: f32 = 34.0;
    /// Top of the first row: room for the title and the column titles (`top = 40`).
    pub const ROWS_Y: f32 = 40.0;
    /// Room right of the last column and below the last row (`w - left - 6`, `h - top - 6`).
    pub const PAD: f32 = 6.0;
    /// Centre of the column titles above the cells (8 px titles on the baseline `top - 8`).
    pub const COLUMN_TITLE_Y: f32 = 29.0;
    /// Left of the row names (`x="8"`).
    pub const ROW_NAME_X: f32 = space::SPACE_2;
    /// Inset of a cell in its slot, left and right (`x + 1.5`, `cw - 3`) …
    pub const CELL_INSET_X: f32 = 1.5;
    /// … and top and bottom (`y + 2`, `rh - 4`).
    pub const CELL_INSET_Y: f32 = 2.0;
    /// Inset of the selected row's outline from the grid's left and right edges (`x="2"`,
    /// `width="{w - 4}"`) …
    pub const SELECTED_INSET_X: f32 = 2.0;
    /// … and from its row's top and bottom (`y + 0.5`, `rh - 1`).
    pub const SELECTED_INSET_Y: f32 = 0.5;
}

pub mod param_list {
    use komponist_tokens::space;

    /// Height of the head: title, rows switch and column titles down to the line under them
    /// (`line y1="40"`).
    pub const HEADER_H: f32 = 40.0;
    /// Top of the column titles (`text y="34"` is the baseline of the 8 px titles).
    pub const COLUMN_TITLE_TOP: f32 = 26.0;
    /// Height of a row (`y = 40 + 20 · i`).
    pub const ROW_H: f32 = 20.0;
    /// Left of the row numbers and the „#“ (`x="8"`).
    pub const NUMBER_X: f32 = space::SPACE_2;
    /// Left of the first column (`rect x="20"`).
    pub const COLUMNS_X: f32 = 20.0;
    /// Room right of the last column (`text x="408"` in 416).
    pub const PAD_RIGHT: f32 = space::SPACE_2;
    /// Gap between two columns (`72` wide at `20`, the next at `96`).
    pub const COLUMN_GAP: f32 = space::SPACE_1;
    /// Inset of the lines under the head and between the rows (`x1="4"`, `x2="412"`).
    pub const LINE_INSET: f32 = space::SPACE_1;
    /// The rows switch: distance from the right edge and the top (`rect x="273" y="3"
    /// width="138"`) …
    pub const SWITCH_POS: [f32; 2] = [5.0, 3.0];
    /// … and the width of one of its pages (`138` for four, `34` a segment).
    pub const SWITCH_PAGE_W: f32 = 34.0;
    /// Least width of a column, whatever its weight: a dropdown's padding, caret and a dash, or
    /// a short bar (not in the mockup, whose columns are all wider; #462 review).
    pub const MIN_COLUMN_W: f32 = 28.0;
    /// Least gap between a depth bar and its readout in a narrow column (not in the mockup, where
    /// the bar ends at `358` and the readout ends right at `408` with room to spare; #462 review).
    pub const DEPTH_TEXT_GAP: f32 = space::SPACE_1;
    /// Least width of a depth bar beside its readout: below it the bar takes the column alone
    /// (not in the mockup, whose bar is 40 wide; #462 review).
    pub const DEPTH_BAR_MIN_W: f32 = space::SPACE_4;
}
