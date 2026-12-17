//! Sizes of the app shell that the handoff defines only in the screen data (`Screens.dc.html`
//! `tp`, `tab`, `dock`, the shell markup; `ks-view.js` `geo`; `Prototyp.dc.html`), with their
//! source. Rule 2: no inline literals in the shell code; sizes with a token use the token.
//!
//! These belong next to `komponist_ui::widgets::metrics`, which WP-30 may not change; the report
//! asks to move them there if the orchestrator prefers one place.

use komponist_tokens::{size, space};

/// H2 transport and project header (header proposal).
pub mod transport {
    use super::{size, space};

    /// H2's 48-point header, including the meter and project groups.
    pub const HEIGHT: f32 = 48.0;
    /// H2's outer gutter and the gap between the three groups.
    pub const GUTTER: f32 = space::SPACE_3;
    /// Project selector, including the tile, name, dirty dot and chevron.
    pub const PROJECT_WIDTH: f32 = 148.0;
    /// Icon and icon-and-text variants of the two-way view switch.
    pub const VIEW_WIDTH: [f32; 2] = [76.0, 194.0];
    /// Stable width of the display cells for position, BPM and time signature.
    pub const DISPLAY_WIDTHS: [f32; 3] = [118.0, 75.0, 59.0];
    /// The sunken display has room for a value and a small caption under it.
    pub const DISPLAY_HEIGHT: f32 = 36.0;
    /// H2 nudges the centre group to 52% at the minimum window width.
    pub const COMPACT_CENTRE: f32 = 0.52;
    /// The two editable display fields share one width-wise inset.
    pub const DISPLAY_INSET: f32 = space::SPACE_0_5;
    /// The dirty dot: `dirtyS` `width:5, height:5`.
    pub const DIRTY_DOT: f32 = 5.0;
    /// Play, stop and record buttons: `playS` / `recS` `width:30, height:28`.
    pub const BUTTON: [f32; 2] = [30.0, 28.0];
    /// The count-in's bars, superscript in its button: right and top inset (button reference
    /// design, owner, 2026-12-10).
    pub const BADGE_INSET: [f32; 2] = [3.0, 0.0];
    /// [`BADGE_INSET`] for a count of two digits, 1 px closer to the edge.
    pub const BADGE_INSET_WIDE: [f32; 2] = [2.0, 0.0];
    /// The play triangle: `triS` `borderLeft:9`, `borderTop/Bottom:6` → 9 × 12.
    pub const PLAY_TRIANGLE: [f32; 2] = [9.0, 12.0];
    /// The play triangle sits right of centre: `marginLeft:2`.
    pub const PLAY_TRIANGLE_OFFSET: f32 = space::SPACE_0_5;
    /// The stop square: `width:9px; height:9px; border-radius:1px`.
    pub const STOP_SQUARE: f32 = 9.0;
    /// The record dot: `dotS` `width:10, height:10`.
    pub const RECORD_DOT: f32 = 10.0;
    /// Separator between groups: `width:1px; height:20px`.
    pub const SEPARATOR_HEIGHT: f32 = size::CONTROL_COMPACT;
    /// Legacy status bar indicator diameter.
    pub const ERROR_DOT: f32 = 6.0;
    /// CPU bar: `width:48px`, as thick as a master meter bar, round ends (owner, 2026-12-10).
    pub const CPU_BAR: [f32; 2] = [48.0, MASTER_METER_BAR];
    /// CPU value column: `width:30px`.
    pub const CPU_VALUE_WIDTH: f32 = 30.0;
    /// Master meter: two bars, longer than the handoff's `width:72px` (owner, 2026-12-10).
    pub const MASTER_METER_LENGTH: f32 = 96.0;
    /// Bar width of the master meter: twice the track header meter's 3 px (owner, 2026-12-10).
    pub const MASTER_METER_BAR: f32 = 6.0;

    // The master display left of the CPU readout (#34): master-scope proposal, variant A
    // „Fenster“ (internal notes), chosen by the owner on 2026-11-15. Its gap to the CPU label is
    // `space.4` (the bar's item spacing).

    /// Width of the master display: „88 × 24 (`size.control`)“.
    pub const SCOPE_WIDTH: f32 = 88.0;
    /// Height of the master display: the bar's height less `space.1` above and below (36), taller
    /// than the bar's controls (owner, 2026-11-15: it need not keep their margins).
    pub const SCOPE_HEIGHT: f32 = HEIGHT - 2.0 * space::SPACE_1;
    /// Inset of the picture inside the 1 px frame: „Abstand 3 px zum Rahmen“.
    pub const SCOPE_INSET: f32 = 3.0;
    /// Length of the oscilloscope window in seconds: „Fenster 30 ms, Trigger auf steigenden
    /// Nulldurchgang“.
    pub const SCOPE_WINDOW_S: f32 = 0.030;
    /// Bottom of the spectrum in dBFS (top: 0 dBFS): „0 bis −72 dB“. Also the level below which
    /// the oscilloscope counts the signal as silence.
    pub const SCOPE_DB_FLOOR: f32 = -72.0;
    /// The spectrum's vertical grid: „vertikales Raster bei 100 Hz, 1 kHz, 10 kHz in `line.1`“.
    pub const SCOPE_GRID_HZ: [f32; 3] = [100.0, 1_000.0, 10_000.0];
}

/// Dock tab strip (`Screens.dc.html` shell markup, `dock`; `ks-view.js` `dockView`).
pub mod dock {
    use komponist_tokens::{size, space};

    /// T2 shares one row between the tabs, tools and dock actions, even when collapsed.
    pub const ROW_HEIGHT: f32 = size::dock::COLLAPSED;
    /// The dock proposal gives each editor-kind icon a 14-point square.
    pub const TAB_ICON: f32 = 14.0;
    /// Keep long, arbitrary clip names from crowding the editor tools.
    pub const TAB_LABEL_MAX: f32 = 5.0 * size::CONTROL;
    /// Reserve a small share of the row for the title at compact widths.
    pub const TAB_LABEL_FRACTION: f32 = 0.12;
    /// Inset and gap of the trailing dock actions, as in the header tool row.
    pub const ACTIONS_PADDING_RIGHT: f32 = space::SPACE_2;
    pub const ACTIONS_GAP: f32 = space::SPACE_1;
}

/// Layout C and sidebar S2 (internal layout and sidebar decisions).
pub mod layout {
    use super::{size, space};

    /// S2's permanent sidebar rail.
    pub const RAIL_WIDTH: f32 = 32.0;
    /// K4b uses an accent mark beside the active icon, clear of the icon's own colour.
    pub const RAIL_ACTIVE_MARK: f32 = space::SPACE_0_5;
    /// A dragged sidebar overlay leaves the drop target visible.
    pub const OVERLAY_DRAG_OPACITY: f32 = 0.35;
    /// Window widths at which layout C docks the sidebar.
    pub const MEDIUM_WIDTH: f32 = 1200.0;
    pub const WIDE_WIDTH: f32 = 1440.0;
    /// Total sidebar width, including the rail, in each width class.
    pub const SIDEBAR_WIDTHS: [f32; 3] = [260.0, 260.0, 300.0];
    /// Total inspector width, including its level tabs, in each width class: the same widths as
    /// the left sidebar (inspector-sidebar proposal R1, internal notes), within `size.inspector`.
    pub const INSPECTOR_WIDTHS: [f32; 3] = SIDEBAR_WIDTHS;
    /// Track header and mixer strip widths by size class.
    pub const TRACK_HEADER_WIDTHS: [f32; 3] = [180.0, 180.0, 224.0];
    pub const MIXER_STRIP_WIDTHS: [f32; 3] = [84.0, 92.0, 104.0];
    /// Layout C's minimum window.
    pub const MIN_WINDOW: [f32; 2] = [1024.0, 700.0];
    /// Explicitly opening an editor maximises the dock below this height.
    pub const MAXIMISE_EDITOR_BELOW: f32 = 860.0;
    /// Effect buses start folded below this window height (overview finding 10).
    pub const FOLD_BUSES_BELOW: f32 = 800.0;
    /// Default dock share of the body between transport and status, for the editor and mixer tabs.
    pub const DOCK_FRACTION: f32 = 0.45;
    /// Default and minimum height of the device chain's dock: the shared row above one card at
    /// chain height with the chain's padding, so the cards neither scroll nor leave a band below
    /// them (overview finding 12; per-tab dock height, #593).
    pub const DEVICE_DOCK: f32 = super::dock::ROW_HEIGHT
        + 2.0 * komponist_tokens::device::chain::PADDING
        + komponist_tokens::device::frame::TOTAL_H;
    /// Panel separation and the splitter's interactive hit zone.
    pub const GAP: f32 = size::PANEL_GAP;
    pub const GRAB: f32 = 3.0;
}

/// Arrangement view defaults (`Prototyp.dc.html` model: `barW:72`; zoom clamps `24 … 160`, factor
/// 1.25 per step in `key()`).
pub mod arrangement {
    /// Default horizontal zoom: px per bar.
    pub const PX_PER_BAR: f32 = 72.0;
    /// Smallest horizontal zoom.
    pub const PX_PER_BAR_MIN: f32 = 24.0;
    /// Largest horizontal zoom.
    pub const PX_PER_BAR_MAX: f32 = 160.0;
    /// Zoom factor per `+` / `−` step.
    pub const ZOOM_STEP: f32 = 1.25;
    /// Vertical zoom range (Alt + / Alt −) as a factor on the stored track heights. Not in the
    /// design; chosen so that the track height range 32 … 160 stays reachable.
    pub const V_ZOOM: [f32; 2] = [0.5, 3.0];
}

/// Piano roll view defaults until WP-41 tunes them.
pub mod piano_roll {
    /// Default horizontal zoom in px per bar (S01 shows bars 9–12 over about 1300 px).
    pub const PX_PER_BAR: f32 = 320.0;
    /// MIDI key at the top edge by default (C6; S01 shows the range around C4 … C5).
    pub const TOP_KEY: u8 = 84;
}
