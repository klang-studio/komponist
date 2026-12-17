//! The komponist widgets.
//!
//! Controls and navigation (WP-20): [`button`], [`toggle`] (track toggles M S R I), [`switch`],
//! [`dropdown`], [`tabs`] (tab bar and segmented control), [`panel_header`], [`context_menu`] and
//! [`tooltip`] (hover tooltip with shortcut); [`tree_menu`] (dropdown with nested group menus,
//! #462).
//!
//! Value controls and meters (WP-21): [`number_field`] (draggable number field), [`knob`],
//! [`fader`] (with the DBT taper and the value under it) and [`meter`] (level meter with peak
//! hold and clip latch). [`number_field`] also holds what the value controls share: drag
//! gesture, text entry, keyboard and wheel steps, AccessKit values.
//!
//! Every widget
//!
//! - computes its [`State`](crate::State) with [`State::of`](crate::State::of) and its colours
//!   in one `look(…, State)` function of its module, which the snapshot tests cover state by
//!   state;
//! - gives AccessKit a role and a German accessible name (`AGENTS.md` rule 12);
//! - is a still picture when a state is forced around it ([`crate::state::force`]): it senses
//!   hover only, so it takes no clicks and no keyboard focus ([`sense`]). The gallery shows its
//!   samples that way, so Tab skips them; every gallery card also has a live row.
//!
//! Inline rename (WP #37): [`rename_field`], the one field of the track header, the inspector and
//! the mixer strip.
//!
//! Suggestions (#454): [`suggestion`], the chip and the row surface of a value the app found and
//! offers to apply (the detected tempo of an audio source).
//!
//! Floating parts (dropdown list, context menu) are egui [`Area`](egui::Area)s on the
//! foreground layer; at most one is open at a time ([`floating`]).

pub mod button;
pub mod context_menu;
pub mod device;
pub mod dropdown;
pub mod fader;
pub mod knob;
pub mod meter;
pub mod number_field;
pub mod panel_header;
pub mod popover;
pub mod problem;
pub mod rename_field;
pub mod suggestion;
pub mod surface;
pub mod switch;
pub mod tabs;
pub mod text_field;
pub mod toggle;
pub mod tooltip;
pub mod tree_menu;
pub mod value_menu;

use std::sync::Arc;

use egui::text::{LayoutJob, TextFormat};
use egui::{
    Color32, Event, FontId, Galley, Id, MouseWheelUnit, Pos2, Rect, Response, Sense, Stroke, Ui,
    Vec2, pos2,
};
use komponist_tokens::egui_support::color32;
use komponist_tokens::typography::{self, TypeStyle};
use komponist_tokens::{color, radius, shadow, space};

use crate::theme::{corner_radius, egui_shadow};
use crate::{fonts, px, state};

/// Sizes and weights the design system uses (`Designsystem.dc.html`) for which `tokens.json` has
/// no token. Where a value is an exact sum of spacing tokens, it is written that way; the rest are
/// the design's numbers. All of them are contract change requests of WP-20.
pub mod metrics {
    use komponist_tokens::{size, space};

    /// Caret ▾ (CSS borders 4 / 4 / 5): width and height. ▸ is the same triangle turned.
    pub const CARET: [f32; 2] = [8.0, 5.0];
    /// Compact dropdown and disclosure caret (`W_drop`: CSS borders 3 / 3 / 4).
    pub const DROPDOWN_CARET: [f32; 2] = [6.0, 4.0];
    /// Horizontal padding of buttons and segments ("px 10").
    pub const BUTTON_PADDING_X: f32 = space::SPACE_2 + space::SPACE_0_5;
    /// Horizontal padding of a 24 px button in `type.small` (the piano roll toolbar's "Snap" and
    /// "Falten": `height:24px; padding:0 9px; font-size:11px`, S01).
    pub const SMALL_BUTTON_PADDING_X: f32 = 9.0;
    /// Gap between an icon and the value after it in an icon button (the count-in's bar
    /// number). Not in the design data: owner's icon-button decision (2026-11-15), 2 like the
    /// gap between the dock's "Maximieren" and its caret.
    pub const ICON_BADGE_GAP: f32 = space::SPACE_0_5;
    /// Horizontal padding of a tab (`padding: 0 14px`).
    pub const TAB_PADDING_X: f32 = space::SPACE_3 + space::SPACE_0_5;
    /// Width of the ✓ column in dropdown lists and menus.
    pub const CHECK_COLUMN: f32 = space::SPACE_3 + space::SPACE_0_5;
    /// Size of the ✓ icon: the design sets ✓ as an 11 px glyph, about 12 px of icon box.
    pub const CHECK_ICON: f32 = 12.0;
    /// Gap between a tooltip's text and its shortcut.
    pub const SHORTCUT_GAP: f32 = space::SPACE_2 + space::SPACE_0_5;
    /// A colour swatch of the "Farbe" submenu: width and height.
    pub const SWATCH: [f32; 2] = [20.0, 16.0];
    /// Columns of the colour grid (14 hues in two rows).
    pub const SWATCH_COLUMNS: usize = 7;
    /// Action button in a panel header: 24 × 20.
    pub const PANEL_ACTION: [f32; 2] = [size::CONTROL, size::CONTROL_COMPACT];
    /// Gap between a dropdown's label and its value (`gap:10px` in the toolbars' "Raster 1/16").
    pub const DROPDOWN_LABEL_GAP: f32 = space::SPACE_2 + space::SPACE_0_5;
    /// Height of dialog buttons (S06 `height:28px`).
    pub const DIALOG_BUTTON_HEIGHT: f32 = 28.0;
    /// Height of the start screen's buttons (S09 `height:32px`).
    pub const LARGE_BUTTON_HEIGHT: f32 = space::SPACE_8;
    /// Horizontal padding of dialog and start-screen buttons (`padding:0 12px`).
    pub const DIALOG_BUTTON_PADDING_X: f32 = space::SPACE_3;
    /// Extra gap before R in a row of track toggles, so M S and R I read as two groups (owner
    /// decision 2026-11-14, ARCHITECTURE §13 item 8; a step of the 4 px grid).
    pub const TOGGLE_GROUP_GAP: f32 = space::SPACE_1;
    /// A button in a track header (M S R I and the automation toggle): 20 × 20, larger than
    /// `size.toggle` (18 × 16); letter and symbol keep their size (button reference design,
    /// owner, 2026-12-10).
    pub const HEADER_TOGGLE: [f32; 2] = [20.0, 20.0];
    /// How far a plastic button's letter, symbol or icon sits below the button's centre: the
    /// light top edge and the drop shadow make the button read heavier at the bottom, so content
    /// centred exactly reads too high (owner, 2026-12-10). Half a point is one device pixel at
    /// 2× and rounds to one pixel at 1×.
    pub const PLASTIC_INK_DROP: f32 = 0.5;
    /// The even gap between the buttons of a track header, without the group gap of
    /// [`TOGGLE_GROUP_GAP`] (button reference design, owner, 2026-12-10).
    pub const HEADER_TOGGLE_GAP: f32 = 3.0;
    /// Diameter of the filled record circle that replaces the letter R on the arm toggle.
    pub const TOGGLE_RECORD_DOT: f32 = 8.0;
    /// Box of the speaker icon that replaces the letter I on the monitoring toggle (the
    /// 18 × 16 toggle leaves no room for the 16 px icon).
    pub const TOGGLE_MONITOR_ICON: f32 = 12.0;
    /// Regular CSS weight.
    pub const REGULAR: u16 = 400;
    /// Medium CSS weight.
    pub const MEDIUM: u16 = 500;
    /// Semibold CSS weight.
    pub const SEMIBOLD: u16 = 600;

    /// Suggestion chip and row (#454): `.chip.sug` and `.sugrow` of the tempo-suggestion proposal's
    /// mockups (variant A, internal notes).
    pub mod suggestion {
        use komponist_tokens::space;

        /// Horizontal padding of the chip (`padding:0 7px`).
        pub const PADDING_X: f32 = 7.0;
        /// Gap between the chip's text and its caret (`gap:6px`).
        pub const CARET_GAP: f32 = space::SPACE_1_5;
        /// Opacity of `accent` for the border at rest: the mockup's `#2b4f6b` is `accent` at about
        /// 25 % over `accent.surface`.
        pub const BORDER_OPACITY: f32 = 0.25;
        /// Padding of the inspector row: left before the text, right after the last button
        /// (`.sugrow` `padding: 5px 6px 5px 8px`).
        pub const ROW_PADDING_X: [f32; 2] = [space::SPACE_2, space::SPACE_1_5];
    }

    /// Parameter list rows (#462): the fields of the modulation matrix (Hexa parity proposal,
    /// mockup `4-matrix`, internal notes) and the menus of [`super::tree_menu`].
    pub mod param_list {
        use komponist_tokens::space;

        /// Height of a field in a row (`rect height="15"` in a 20 px row).
        pub const FIELD_H: f32 = 15.0;
        /// Horizontal padding of a field's text and caret (`x + 4`, the caret at `right − 8`
        /// with its 6 px).
        pub const FIELD_PADDING_X: f32 = space::SPACE_1;
        /// Room a group row keeps right of its text for the ▸ (the turned [`super::CARET`] and
        /// a 4 px gap, as the context menu's submenu rows).
        pub const MENU_CARET_ROOM: f32 = super::CARET[1] + space::SPACE_1;
    }

    /// Paint metrics from the new-look base widgets, inspector and device proposals.
    pub mod base {
        /// Locked fields retain 42% opacity (inspector I2 and devices W1).
        pub const LOCKED_OPACITY: f32 = 0.42;
        /// Opacity of the amber problem background (status bar M2).
        pub const PROBLEM_OPACITY: f32 = 0.10;
        /// Diameter of the lamp on a raised toggle (devices W1).
        pub const LAMP_DIAMETER: f32 = 4.0;
        /// Glyph size of the icon at the start of an editor field (piano-roll study).
        pub const FIELD_ICON: f32 = 14.0;
        /// Piano-roll grid resolution field (piano-roll decision, icon fields).
        pub const GRID_FIELD_WIDTH: f32 = 80.0;
        /// Piano-roll note field (piano-roll decision, icon fields).
        pub const PITCH_FIELD_WIDTH: f32 = 96.0;
        /// Piano-roll note length field (piano-roll decision, icon fields).
        pub const LENGTH_FIELD_WIDTH: f32 = 66.0;
        /// Piano-roll velocity field (piano-roll decision, icon fields).
        pub const VELOCITY_FIELD_WIDTH: f32 = 58.0;
    }

    /// Number field (WP-21): `nf` in `Designsystem.dc.html`.
    pub mod number_field {
        /// Default width of a number field (`nf`: `width: 96`).
        pub const WIDTH: f32 = 96.0;
    }

    /// Flat knob (WP-21): `pt`, `arc`, `knob()`, `knobs`; card spec "Ø 28 (klein 20) · Bogen
    /// 270° · Strich 2". The diameters are the tokens `size.knob` and `size.knob-small`.
    pub mod knob {
        /// The arc spans 270°, from −135° to +135°, 0° up, clockwise (`a = -135 + 270 * v`).
        pub const ARC_DEGREES: f32 = 270.0;
        /// Stroke of track and value arc (`strokeWidth: 2`).
        pub const ARC_STROKE: f32 = 2.0;
        /// Arc radius = half the size − this (`r = c - 2`).
        pub const ARC_INSET: f32 = 2.0;
        /// Cap radius = half the size − this (`capR: c - 5`).
        pub const CAP_INSET: f32 = 5.0;
        /// Indicator length = half the size − this (`pt(c, c - 6, a)`).
        pub const INDICATOR_INSET: f32 = 6.0;
        /// Stroke of the indicator, round caps (`strokeWidth: 1.5`).
        pub const INDICATOR_STROKE: f32 = 1.5;
        /// Minimum width of a sample column in the gallery (`min-width: 56px`).
        pub const SAMPLE_MIN_WIDTH: f32 = 56.0;
    }

    /// Fader (WP-21): `scale`, `fader()`, `faders`; card spec "Bahn 4 · Knopf 32 × 44 ·
    /// kompakt 24 × 28". The thumb shape is variant D "Tonne" of the owner-approved proposal
    /// the fader-thumb proposal (internal notes); its numbers are the `barrel()` function of
    /// its mockup generator `make_mockups.py`. Track width and thumb sizes are the tokens
    /// `size.fader-track`, `size.fader-thumb(-compact)`.
    pub mod fader {
        use komponist_tokens::space;

        /// Track length of the design's samples (`height: 200`); the default.
        pub const TRACK_LENGTH: f32 = 200.0;
        /// Width of the scale column, labels right-aligned in it (`width: 20`).
        pub const SCALE_WIDTH: f32 = space::SPACE_4 + space::SPACE_1;
        /// Gap between scale column and thumb (thumb `left: 22`).
        pub const SCALE_GAP: f32 = space::SPACE_0_5;
        /// Thickness of the value line ("Wertlinie", `midS` `strokeWidth: 2`).
        pub const VALUE_LINE: f32 = 2.0;
        /// Inset of the value line from the thumb's sides: normal, compact (proposal D:
        /// "Linien-Inset 5/4", `barrel()` `li`).
        pub const VALUE_LINE_INSET: [f32; 2] = [5.0, 4.0];
        /// Waist of the normal thumb, outer edge to outer edge (proposal D "Taille 26";
        /// `barrel()` `ins = 3`).
        pub const WAIST: f32 = 26.0;
        /// Waist of the compact thumb (proposal D "Taille 19" between the outline centres, 20 outer
        /// edge to outer edge; `barrel()` `ins = 2`).
        pub const WAIST_COMPACT: f32 = 20.0;
        /// Corner radius of the thumb body (proposal D "ca. `radius.s`"; `barrel()` `rounded_poly(…, 2, …)`).
        pub const CORNER_RADIUS: f32 = komponist_tokens::radius::S;
        /// Grooves of the normal thumb per half: (distance from the top or bottom edge, inset
        /// from the side), `barrel()` `for dy in (9, 14)` with `vline(8, w - 8, …)`.
        pub const GROOVES: [(f32, f32); 2] = [(9.0, 8.0), (14.0, 8.0)];
        /// The compact thumb has no grooves (proposal D "keine").
        pub const GROOVES_COMPACT: [(f32, f32); 0] = [];
        /// Gap between the sample columns of the card (`gap: 28px`).
        pub const SAMPLE_GAP: f32 = space::SPACE_6 + space::SPACE_1;
    }

    /// Device widgets (WP-83): what `device-tokens.json` does not give, from the generator
    /// `geraete_page_generator.py` (`W_*`) of the device handoff.
    pub mod device {
        use komponist_tokens::{radius, space};

        /// Height of a device label line (`lbl()`: `line-height:12px`; token `widget.number.label_h`).
        pub const LABEL_H: f32 = komponist_tokens::widget::number::LABEL_H;
        /// Corner radius of fields, segment tracks, toggle buttons, displays (`border-radius:3px`).
        pub const FIELD_RADIUS: f32 = radius::M;
        /// Corner radius of one segment (`W_seg` `border-radius:2px`).
        pub const SEGMENT_RADIUS: f32 = radius::S;
        /// Track height of a compact segment switch (#462, mockup `4-matrix`: the rows switch
        /// `height="16"` with 14 px segments inside its 1 px padding).
        pub const COMPACT_SEGMENT_TRACK_H: f32 = 16.0;
        /// Horizontal padding of a dropdown field (`W_drop` `padding:0 6px`).
        pub const DROPDOWN_PADDING_X: f32 = space::SPACE_1_5;
        /// Space above the knob in a knob cell (`W_knob` `padding-top:2px`).
        pub const KNOB_CELL_PAD_TOP: f32 = space::SPACE_0_5;
        /// Gap between knob, name and value in a knob cell (`gap:2px`).
        pub const KNOB_CELL_GAP: f32 = space::SPACE_0_5;
        /// Room kept left and right of a knob name (`max-width:52px` in 56).
        pub const KNOB_CELL_NAME_INSET: f32 = space::SPACE_0_5;
        /// Horizontal padding of a toggle button's text (`padding` of `W_tbtn` is 0; the text is
        /// only cut before it touches the edge). 2 px, so „Lookahead“ and „Auto-Mkp.“ (51 and 49 px
        /// in `type.device-label` semibold) fit the 56 px of one column (WP-93).
        pub const BUTTON_PADDING_X: f32 = space::SPACE_0_5;
        /// Stroke of a wave icon (`wave_icon` `stroke-width="1.3"`).
        pub const GLYPH_STROKE: f32 = 1.3;
        /// Gap between knob and text of the large knob (`W_knobL` `gap:8px`, token layout).
        pub const KNOB_LARGE_GAP: f32 = space::SPACE_2;
        /// Left padding of the large knob (`W_knobL` `padding-left:2px`).
        pub const KNOB_LARGE_PAD_LEFT: f32 = space::SPACE_0_5;
        /// Gap between the lines of the large knob's text (`gap:2px`).
        pub const KNOB_LARGE_TEXT_GAP: f32 = space::SPACE_0_5;

        /// Mini fader (`W_fader`).
        pub mod mini_fader {
            /// Top of the thumb's travel (`trackT = 4`).
            pub const TRACK_TOP: f32 = 4.0;
            /// Gap between the name and the value under the fader (`gap:1px`).
            pub const TEXT_GAP: f32 = 1.0;
        }

        /// The bipolar bar of a parameter list row (#462, mockup `4-matrix`: `line x1="318"
        /// x2="358"` and its tick and fill).
        pub mod bipolar {
            /// Default width of the bar (`318 … 358`).
            pub const WIDTH: f32 = 40.0;
            /// Default height of its area: a list row (20).
            pub const HEIGHT: f32 = 20.0;
            /// Thickness of the track (`stroke-width="2"`).
            pub const TRACK_H: f32 = 2.0;
            /// Height of the centre tick (`y1 = y − 4`, `y2 = y + 4`).
            pub const TICK_H: f32 = 8.0;
            /// Thickness of the value (`stroke-width="3"`).
            pub const FILL_H: f32 = 3.0;
        }

        /// A cell of a parameter grid (#460, mockup `4-matrix`, `routing_svg`: `opacity
        /// 0.25 + 0.55·v` of a cell's fill).
        pub mod grid_cell {
            /// Opacity of the fill of a value just above zero.
            pub const FILL_ALPHA_MIN: f32 = 0.25;
            /// Opacity the fill gains up to the full value.
            pub const FILL_ALPHA_RANGE: f32 = 0.55;
        }

        /// Gain-reduction meter (`W_gr`).
        pub mod meter_gr {
            /// Left of the first bar (`x = 6 + i * 16`) and top of all bars (`top:6px`).
            pub const PAD: f32 = 6.0;
            /// Height kept free below the bars for names and read-out (`bh = h - 34`).
            pub const BELOW: f32 = 34.0;
            /// Top of a bar name below the bar (`top: bh + 10`).
            pub const NAME_GAP: f32 = 10.0;
            /// Width of a bar name's box (`width:14px`).
            pub const NAME_W: f32 = 14.0;
            /// Distance of the read-out from the bottom (`bottom:2px`).
            pub const READOUT_BOTTOM: f32 = 2.0;
            /// Where the meter turns `meter.loud` (`okh = min(l, .75)`).
            pub const LOUD_FROM: f32 = 0.75;
            /// Corner radius of a bar (`border-radius:1px`).
            pub const BAR_RADIUS: f32 = 1.0;
            /// The window of the held maximum reduction (handoff §4: "letzten 1,5 s").
            pub const HOLD_SECONDS: f64 = 1.5;
        }

        /// Pad grid (`W_pads`).
        pub mod pad_grid {
            use komponist_tokens::space;
            /// Padding of a pad (`padding:5px 6px`): vertical and horizontal.
            pub const PADDING: [f32; 2] = [5.0, space::SPACE_1_5];
            /// Height of the track-colour bar at the top (`height:3px`).
            pub const BAR_H: f32 = 3.0;
            /// Corner radius of the bar (`border-radius:1px`).
            pub const BAR_RADIUS: f32 = 1.0;
            /// Gap between name and note (`gap:1px`).
            pub const TEXT_GAP: f32 = 1.0;
            /// Opacity of the note (`opacity:.8`).
            pub const NOTE_OPACITY: f32 = 0.8;
        }

        /// FM algorithm display (`W_alg`).
        pub mod fm {
            /// Operator box (`bw, bh = 22, 18`).
            pub const NODE: [f32; 2] = [22.0, 18.0];
            /// Corner radius of a box (`rx="2"`).
            pub const NODE_RADIUS: f32 = 2.0;
            /// Distance of the carriers' baseline from the bottom (`h - 6`).
            pub const BASELINE: f32 = 6.0;
            /// Top of the carrier row above the bottom (`yc = h - 28`).
            pub const CARRIER_Y: f32 = 28.0;
            /// Distance between two rows (`yc - ym = 42`).
            pub const ROW_STEP: f32 = 42.0;
            /// The feedback loop (`h6 v-16 h-(bw/2+6) v7`): reach right of the box, rise, drop.
            pub const FEEDBACK: [f32; 3] = [6.0, 16.0, 7.0];
            /// Room kept free at the top for the title.
            pub const TITLE_ROOM: f32 = 18.0;
        }

        /// Graph (`W_env`, `W_eq`, `W_wave`, `W_lfo`, `W_xy`, `W_transfer`, `handle()`, `display()`
        /// of `geraete_page_generator.py`): the numbers the device tokens do not carry.
        pub mod graph {
            /// Size and look of the cutoff modulation bar ([`MOD_BAR`]).
            #[derive(Clone, Copy, Debug)]
            pub struct MetricModBar {
                /// Height.
                pub height: f32,
                /// Distance of its bottom edge from the bottom of the graph.
                pub above_bottom: f32,
                /// Opacity of the track colour.
                pub opacity: f32,
                /// Corner radius.
                pub radius: f32,
            }

            /// Position of the title from the top left (`left:6px;top:4px`; token `widget.graph.title`).
            pub const TITLE_POS: [f32; 2] = [6.0, 4.0];
            /// Extra reach of a handle's hit area around its circle (interaction, not in the handoff).
            pub const HIT_PAD: f32 = 3.0;
            /// Half width of the hit strip of an edge handle (interaction, not in the handoff).
            pub const EDGE_HIT: f32 = 6.0;
            /// Stroke of a handle (token `widget.graph.handle.stroke` = `1.5 text.1`).
            pub const HANDLE_STROKE: f32 = 1.5;
            /// Stroke of the selected handle (token `widget.graph.handle.selected` = `2 accent`).
            pub const HANDLE_STROKE_SELECTED: f32 = 2.0;
            /// Radius of the level point marker (token `widget.graph.marker.point` = `r 3 text.1`).
            pub const POINT_R: f32 = 3.0;
            /// Dash and gap of the playhead (token `widget.graph.marker.playhead`: `dash 2 2`).
            pub const PLAYHEAD_DASH: [f32; 2] = [2.0, 2.0];
            /// Top of the playhead (`W_lfo` `y1="14"`, `W_env` `top - 4`).
            pub const PLAYHEAD_TOP: f32 = 14.0;
            /// Dash and gap of the transfer diagonal (`W_transfer` `stroke-dasharray="3 3"`).
            pub const DIAGONAL_DASH: [f32; 2] = [3.0, 3.0];
            /// Dash and gap of a threshold line (`W_transfer` `stroke-dasharray="2 2"`).
            pub const THRESHOLD_DASH: [f32; 2] = [2.0, 2.0];
            /// Left of the x axis labels from their tick and their distance from the bottom
            /// (`W_eq` `x + 3`, `y = h - 4`: the baseline).
            pub const LABEL_DX: f32 = 3.0;
            /// Baseline of the x axis labels above the bottom edge (`y = h - 4`).
            pub const LABEL_BASELINE: f32 = 4.0;
            /// Baseline of a number inside a handle below its centre (`y + 3`).
            pub const NUMBER_BASELINE: f32 = 3.0;
            /// The XY puck (`W_xy`): fill radius, ring radius (1 px accent when selected).
            pub const PUCK_R: [f32; 2] = [7.0, 9.0];
            /// Opacity of the region outside the sample's start–end (token `widget.graph.region_outside`
            /// = `surface.1 @ 75 %`).
            pub const REGION_OPACITY: f32 = 0.75;
            /// The bar under volt's filter curve that marks how far the matrix moves the cutoff
            /// (VA-synth proposal, `standard-klang` mockup, internal notes: 3 px high, 12 px above the bottom
            /// edge of the graph, the track colour at 45 %).
            pub const MOD_BAR: MetricModBar = MetricModBar {
                height: 3.0,
                above_bottom: 12.0,
                opacity: 0.45,
                radius: 1.0,
            };
            /// surf's wavetable stack (proposal `107-wavetable`, variant B mockup `b-umschalter`,
            /// internal notes; owner decision 2026-11-21): nine frames from the front left to the
            /// back right, a cycle 64 % of the plot wide, a half amplitude of 15 % of its height,
            /// the frames inside the modulated range in the track colour at 50 %, the position axis
            /// along the back edge 2 px wide. The frames fade towards the back to 45 % (not in the
            /// mockup: nine crossing frames read better with depth, checked in the snapshots).
            pub const STACK: MetricStack = MetricStack {
                frames: 9,
                cycle_w: 0.64,
                amp: 0.15,
                range_opacity: 0.5,
                axis_w: 2.0,
                frame_stroke: 1.0,
                back_opacity: 0.45,
            };
            /// Look of [`STACK`].
            #[derive(Clone, Copy, Debug)]
            pub struct MetricStack {
                /// Frames drawn (the cycle at the position comes on top).
                pub frames: usize,
                /// Width of one cycle as a share of the plot width.
                pub cycle_w: f64,
                /// Half the height of a cycle as a share of the plot height.
                pub amp: f64,
                /// Opacity of the track colour on the frames inside the modulated range.
                pub range_opacity: f32,
                /// Width of the position axis and of the range on it.
                pub axis_w: f32,
                /// Stroke of the frames behind the one at the position (the mockup's 1 px).
                pub frame_stroke: f32,
                /// Opacity of the last frame's stroke; the first is opaque, the ones between fade.
                pub back_opacity: f32,
            }
            /// Gap between a readout's name and its value (the space between the spans of `W_xy`).
            pub const READOUT_GAP: f32 = 3.0;
            /// Distance of the XY readouts from the corners (`right:5px;bottom:3px`, `left:5px;top:3px`).
            pub const READOUT_INSET: [f32; 2] = [5.0, 3.0];
            /// The compressor graph: width of the strip right of the plot that holds the IN, OUT and
            /// GR readouts (`standard-1.svg`: 62 of the 184 px of a 3-column graph).
            pub const LEVELS_STRIP_W: f32 = 62.0;
            /// Gap between the plot and the readout strip, and the distance of the first readout
            /// from the top (`standard-1.svg`).
            pub const LEVELS_INSET: [f32; 2] = [8.0, 18.0];
            /// Vertical distance from one readout's name to the next one's.
            pub const LEVELS_PITCH: f32 = 30.0;
            /// Opacity of the XY crosshair (`stroke-opacity="0.5"`).
            pub const CROSSHAIR_OPACITY: f32 = 0.5;
            /// The flag of an edge handle (`W_wave`: `width 6, height 8` at `y = 14`).
            pub const EDGE_FLAG: [f32; 2] = [6.0, 8.0];
            /// Top of an edge handle's line and flag (`W_wave` `y1="14"`).
            pub const EDGE_TOP: f32 = 14.0;

            /// Axis padding in px at the low and the high end of the axis, per configuration.
            pub mod pad {
                /// `W_env`: `pad = 8`, `top = 18`, `bot = h - 8` (x, y).
                pub const ENVELOPE: ([f32; 2], [f32; 2]) = ([8.0, 8.0], [8.0, 18.0]);
                /// surf's wavetable stack (`b-umschalter` mockup): 8 px at the sides and the bottom,
                /// 18 px at the top under the title.
                pub const STACK: ([f32; 2], [f32; 2]) = ([8.0, 8.0], [6.0, 18.0]);
                /// `W_eq`: x over the full width, y `h/2 ∓ (h/2 - 10)`.
                pub const EQ: ([f32; 2], [f32; 2]) = ([0.0, 0.0], [10.0, 10.0]);
                /// `W_wave`: amplitude `h/2 - 12` around `h/2 + 4` → 8 below, 16 above.
                pub const WAVEFORM: ([f32; 2], [f32; 2]) = ([0.0, 0.0], [8.0, 16.0]);
                /// `W_lfo`: `X = 8 + t(w - 16)`, `Y = h/2 + 4 - v(h/2 - 16)` → 12 below, 20 above.
                pub const LFO: ([f32; 2], [f32; 2]) = ([8.0, 8.0], [12.0, 20.0]);
                /// `W_xy`: `8 + x(w - 16)`, `8 + (1 - y)(h - 16)`.
                pub const XY: ([f32; 2], [f32; 2]) = ([8.0, 8.0], [8.0, 8.0]);
                /// `W_transfer`: the full area.
                pub const TRANSFER: ([f32; 2], [f32; 2]) = ([0.0, 0.0], [0.0, 0.0]);
                /// `graph::compressor` (`standard-1.svg`): 4 px left of the plot, the readout strip
                /// ([`super::LEVELS_STRIP_W`]) right of it; 14 px below for the x labels, 4 above.
                pub const COMPRESSOR: ([f32; 2], [f32; 2]) = ([4.0, 62.0], [14.0, 4.0]);
                /// `graph::gr_history`: the time axis over the full width, 4 px above and below the
                /// dB range (`standard-1.svg`).
                pub const GR_HISTORY: ([f32; 2], [f32; 2]) = ([0.0, 0.0], [4.0, 4.0]);
            }

            /// The envelope (`W_env`): the sustain hold between decay and release is `.22` of the
            /// width; a segment's share of the width per unit of its normalised time.
            pub const ENVELOPE_HOLD: f64 = 0.22;
            /// Share of the width one unit of normalised attack, decay or release time takes
            /// (komponist: `W_env` takes fractions of the width directly; times of 0–1 would
            /// overlap, so the sum of the three plus the hold stays below 1).
            pub const ENVELOPE_SEGMENT: f64 = 0.26;

            /// The LFO shape with delay and fade (Pixel proposal §6.4, mockup `vibSvg`, internal
            /// notes): the longest delay takes this share of the width, the longest fade as much
            /// again after it (the mockup draws 22 % and 18 %; komponist: shares grow with the
            /// square root of the time, so 250 ms and 120 ms of 2 s take 11 % and 7 %).
            pub const LFO_TIME_SHARE: f64 = 0.3;
            /// Width of one LFO cycle after the delay as a share of the width (`vibSvg`: four
            /// cycles over the plot).
            pub const LFO_TIMED_CYCLE: f64 = 0.25;

            /// The quantize graph `graph::quantize` (Pixel proposal §6.3, mockup `chipSvg`,
            /// internal notes).
            pub mod quantize {
                /// Axis padding (x, y): `x0 = 6`, `pw = w − 12`; the sine from `y0 + 2 = 24` to
                /// `y0 + ph − 2 = h − 10`.
                pub const PAD: ([f32; 2], [f32; 2]) = ([6.0, 6.0], [10.0, 24.0]);
                /// Share of the plot's half height the sine swings (the handle's bits axis is the
                /// whole plot).
                pub const AMPLITUDE: f64 = 0.92;
                /// The reference sine: 1 px `text.4` (`stroke-width="1"`).
                pub const REFERENCE_STROKE: f32 = 1.0;
                /// The frequency of the sine the graph quantizes, in Hz: at 48 kHz one cycle
                /// holds 64 samples (the mockup's `6 + 58` holds at full rate).
                pub const SINE_HZ: f64 = 750.0;
            }

            /// The step-sequence editor `graph::steps` (Pixel proposal §6.1, mockups `02-steps`
            /// and `03-sequences`, `pixel.js` `stepsSvg`, internal notes).
            pub mod steps {
                /// Left gutter for the value labels: number styles, row style (`gl = 24 | 30`).
                pub const GUTTER: [f32; 2] = [24.0, 30.0];
                /// Space right of the plot (`pw = w − gl − 6`).
                pub const PAD_RIGHT: f32 = 6.0;
                /// Top of the marker strip (`sy0 = 19`).
                pub const STRIP_TOP: f32 = 19.0;
                /// Height of the marker strip above the plot (`py0 − sy0`; proposal §6: 14 px).
                pub const STRIP_H: f32 = 14.0;
                /// Room below the plot for the ruler (`py1 = h − 16`).
                pub const PAD_BOTTOM: f32 = 16.0;
                /// Gap between blocks: 1 px on each side of a step and between stacked blocks
                /// (`x + 1`, `w − 2`, `lh − 1`).
                pub const BLOCK_GAP: f32 = 1.0;
                /// Steps shown at least; more are shown in groups of [`STEP_GROUP`]
                /// (`max(16, ceil(len / 8) · 8)`).
                pub const MIN_STEPS: usize = 16;
                /// See [`MIN_STEPS`].
                pub const STEP_GROUP: usize = 8;
                /// Beat shading: the first 4 of every 8 steps, `text.1` at 2 %.
                pub const SHADE: (usize, f32) = (4, 0.02);
                /// Past the length: `surface.0` at 55 %, hatching every 6 px in `text.1` at 4 %.
                pub const HATCH: (f32, f32, f32) = (0.55, 6.0, 0.04);
                /// The loop region: the track's `body` at 70 %.
                pub const LOOP_OPACITY: f32 = 0.7;
                /// The loop bracket: its line and its ends below the strip top (`sy0 + 6`,
                /// `sy0 + 10`), stroke 1.5.
                pub const BRACKET: [f32; 2] = [6.0, 10.0];
                /// See [`BRACKET`].
                pub const BRACKET_STROKE: f32 = 1.5;
                /// Baseline of the strip labels below the strip top and their distance from
                /// their line (`y = sy0 + 3`, `x + 3`).
                pub const STRIP_LABEL: [f32; 2] = [3.0, 3.0];
                /// The release line: dash 2 2 from `sy0 + 2` down.
                pub const RELEASE_DASH: [f32; 2] = [2.0, 2.0];
                /// See [`RELEASE_DASH`].
                pub const RELEASE_TOP: f32 = 2.0;
                /// A playing step: `note-playing` at 16 % over the column.
                pub const PLAYHEAD_OPACITY: f32 = 0.16;
                /// The playhead triangle above the plot: width, height and gap to the plot
                /// (`M x−3 py0−5 h6 l−3 4`).
                pub const PLAYHEAD_HEAD: [f32; 3] = [6.0, 4.0, 1.0];
                /// Blocks below the top one: the track's `base` at 55 %.
                pub const BODY_OPACITY: f32 = 0.55;
                /// Value style: the zero row in `text.1` at 5 %.
                pub const ZERO_ROW_OPACITY: f32 = 0.05;
                /// Value style: the numbers above the blocks need steps this wide (`sw ≥ 14`)
                /// and sit this far above (or below) the block.
                pub const VALUE_LABEL: [f32; 2] = [14.0, 2.0];
                /// Value style: rows shown of a wider range; the window scrolls with the values
                /// (proposal: ±12 shown, "view scrolls past ±12") and grows to hold all shown
                /// values when they span more (komponist, review of #434).
                pub const VALUE_WINDOW: i16 = 25;
                /// Value style: the lowest row height that draws a value's block in its row
                /// (a 2 px block and the 1 px gap; the mockup's 25 rows have 4.7 px). A window
                /// with lower rows draws each block this high on its value's row centre
                /// (komponist, review of #434).
                pub const VALUE_ROW_MIN: f32 = 3.0;
                /// Bipolar style: blocks per half at most (the mockup's 8 for ±64).
                pub const BIPOLAR_BLOCKS: i16 = 8;
                /// The column under the pointer: a 1 px outline in `text.1` at 60 %.
                pub const HOVER_OPACITY: f32 = 0.6;
                /// Right edge of the gutter labels left of the plot (`gl − 4`).
                pub const GUTTER_LABEL_GAP: f32 = 4.0;
                /// The ruler: label left of its step, baseline above the bottom (`x + 2`,
                /// `h − 4`).
                pub const RULER: [f32; 2] = [2.0, 4.0];
                /// Ruler labels every 4 steps, every 8 above 32 visible steps.
                pub const RULER_EVERY: (usize, usize, usize) = (4, 8, 32);
                /// A sequence that is off (`.off { opacity: .38 }`).
                pub const OFF_OPACITY: f32 = 0.38;
                /// Half width of the hit strip of the loop and release handles (interaction,
                /// not in the mockup).
                pub const HANDLE_HIT: f32 = 4.0;
            }

            /// The sample grid `graph::sample_grid` (Pixel proposal §6.2, mockup `05-wave-chip`,
            /// `pixel.js` `waveSvg`, internal notes).
            pub mod sample_grid {
                /// Padding left, top, right, bottom (`x0 = 6`, `y0 = 20`, `pw = w − 12`,
                /// `ph = h − 26`).
                pub const PAD: [f32; 4] = [6.0, 20.0, 6.0, 6.0];
                /// Gap between neighbouring cells (`+ 0.5`, `− 1`).
                pub const CELL_GAP: f32 = 1.0;
                /// Blocks below the top one: the track's `base` at 50 %.
                pub const BODY_OPACITY: f32 = 0.5;
                /// The column under the pointer: `text.1` at 7 %; the cell gets a 1 px
                /// `text.1` outline.
                pub const HOVER_OPACITY: f32 = 0.07;
                /// Cells need this size for the 1 px grid dots in `line.1`.
                pub const DOT_MIN_CELL: f32 = 3.0;
                /// The size note of a drawable grid ("32 × 16"): right edge and baseline from
                /// the top right corner (`x = w − 6`, `y = 13`).
                pub const SIZE_NOTE: [f32; 2] = [6.0, 13.0];
            }

            /// What the step editor and the sample grid share.
            pub mod data {
                /// How long a drawn stroke stays on screen while the device's reply is due
                /// (device-data note §3: the overlay stays until the new revision arrives; an
                /// edit that changes nothing never brings one).
                pub const PENDING_SECONDS: f64 = 1.0;
            }
        }

        /// A slider list (#585): sections of labelled horizontal sliders, from the Forte card
        /// proposal (internal notes, proposals/devices/forte), whose mechanism and amp cards
        /// introduced it.
        pub mod slider_list {
            /// Header and row heights: part of the layout contract, which accepts only lists
            /// that fit their cell with them.
            pub use komponist_plugin_contract::native_layout::slider_metrics::{
                HEADER, ROW, TAB_GAP, TAB_HEIGHT,
            };
            /// Left edge of the name, the start and end of the rail, and the right edge of the
            /// value, as fractions of the cell's width (proposal: 3.5 %, 38 %, 76 %, 98 %).
            pub const NAME_X: f32 = 0.035;
            pub const RAIL: [f32; 2] = [0.38, 0.76];
            pub const VALUE_X: f32 = 0.98;
            /// Least room between a name and the rail, and between the rail and the value, so a
            /// longer name (English) moves the section's rails right instead of under the text.
            pub const GAP: f32 = komponist_tokens::space::SPACE_1_5;
            /// The least width of the rail: in a narrow cell with long names the names give way
            /// (cut with „…“), not the value or the slider (third review: two and a half thumbs,
            /// so "Hardness" still fits beside "0.50" in a two-column cell).
            pub const RAIL_MIN_W: f32 = 20.0;
            /// Rail stroke and thumb radius (proposal: 3 and 4).
            pub const RAIL_WIDTH: f32 = 3.0;
            pub const THUMB: f32 = 4.0;
            /// How far one arrow key moves a slider, normalized.
            pub const KEY_STEP: f64 = 0.01;
            /// How far the selected tab's fill moves towards the track colour, and the
            /// opacity of its outline (Forte proposal: 0.09 and 0.65).
            pub const TAB_SELECTED_MIX: f32 = 0.09;
            pub const TAB_OUTLINE_OPACITY: f32 = 0.65;
        }
    }

    /// Timeline elements: track header, clip, note, ruler (WP-22).
    pub mod timeline;

    /// Level meter (WP-21): `meterV`, `meterH`, `meters`; card spec "Pegel 2 × 4, Abstand 1".
    pub mod meter {
        /// Bar width of the mixer meter (`meterV`: `width: 4`).
        pub const BAR_WIDTH: f32 = 4.0;
        /// Bar width of the track header meter (`meterH`: `width: 3`).
        pub const HEADER_BAR_WIDTH: f32 = 3.0;
        /// Gap between the bars (`gap: 1px`).
        pub const BAR_GAP: f32 = 1.0;
        /// Corner radius of bars and LED (`borderRadius: 1`).
        pub const BAR_RADIUS: f32 = 1.0;
        /// Height of the clip LED (`led`: `height: 4`).
        pub const LED_HEIGHT: f32 = 4.0;
        /// Gap between LED and bars (`gap: 2px`).
        pub const LED_GAP: f32 = 2.0;
        /// The clip block at the top of a header bar (`meterH` `clip`: `height: 3`).
        pub const CLIP_BLOCK: f32 = 3.0;
        /// Length of the design's samples (`height: 124px`); the default.
        pub const LENGTH: f32 = 124.0;
    }
}

/// The sense of a widget that wants `sense`: hover only while a state is forced around it
/// ([`state::force`]), so gallery samples and snapshot scenes take no clicks and no focus.
pub fn sense(ui: &Ui, sense: Sense) -> Sense {
    if state::forced(ui).is_some() {
        Sense::hover()
    } else {
        sense
    }
}

/// `true` if the widgets here are still pictures ([`sense`]).
pub fn is_still(ui: &Ui) -> bool {
    state::forced(ui).is_some()
}

/// `style` set in another bundled `weight` of its family (the design varies the weight of a type
/// token, e.g. `type.ui` at 600 for the primary button); falls back to the style's own face.
pub fn font_at(style: &TypeStyle, weight: u16) -> FontId {
    match komponist_tokens::font::face(style.family, weight) {
        Some(face) => FontId::new(style.size, fonts::face_family(face)),
        None => fonts::font_id(style),
    }
}

/// The font of the letters M S R I of track toggles: `type.value.s` at semibold, as
/// `tgl` sets them (`fontWeight: 600`).
pub fn toggle_letter_font() -> FontId {
    font_at(&typography::VALUE_S, metrics::SEMIBOLD)
}

/// Lays out `text` on one line in `font` with line height `line_height` (no wrapping).
pub fn galley(ui: &Ui, text: &str, font: FontId, line_height: f32) -> Arc<Galley> {
    ui.painter().layout_job(LayoutJob::single_section(
        text.to_owned(),
        TextFormat {
            font_id: font,
            line_height: Some(line_height),
            color: Color32::PLACEHOLDER,
            ..Default::default()
        },
    ))
}

/// Lays out `text` in a type style (case and letter spacing applied).
pub fn styled_galley(ui: &Ui, text: &str, style: &TypeStyle) -> Arc<Galley> {
    ui.painter()
        .layout_job(fonts::layout_job(text, style, Color32::PLACEHOLDER))
}

/// The pixel-snapped top-left position that centres `galley` vertically in `rect`, its left
/// edge at `x`.
pub fn text_pos(rect: Rect, galley: &Galley, x: f32, pixels_per_point: f32) -> Pos2 {
    let y = rect.center().y - galley.size().y / 2.0;
    pos2(px::snap(x, pixels_per_point), px::snap(y, pixels_per_point))
}

/// The pixel-snapped top-left position that centres `galley` in `rect`.
pub fn text_pos_centered(rect: Rect, galley: &Galley, pixels_per_point: f32) -> Pos2 {
    text_pos(
        rect,
        galley,
        rect.center().x - galley.size().x / 2.0,
        pixels_per_point,
    )
}

/// Paints ✓ ([`Icon::Check`](komponist_tokens::Icon::Check) at [`metrics::CHECK_ICON`])
/// centred in the 14 px check column that starts at `left` in the row `row`.
pub fn paint_check(ui: &Ui, row: Rect, left: f32, color: Color32) {
    let center = pos2(left + metrics::CHECK_COLUMN / 2.0, row.center().y);
    let rect = Rect::from_center_size(center, Vec2::splat(metrics::CHECK_ICON));
    let rect = px::snap_rect(rect, ui.pixels_per_point());
    crate::icons::image(komponist_tokens::Icon::Check, color)
        .fit_to_exact_size(rect.size())
        .paint_at(ui, rect);
}

/// The frame of floating lists and menus: `surface.3`, `radius.l`, `shadow.float` plus the 1 px
/// `shadow.edge`, padding `space.1` (`menuBox`, the context menu). The edge lies outside the
/// content box, as the CSS `box-shadow` does.
pub fn menu_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(color32(color::SURFACE_3))
        .corner_radius(corner_radius(radius::L))
        .shadow(egui_shadow(&shadow::FLOAT))
        .stroke(Stroke::new(
            shadow::EDGE.spread,
            color32(shadow::EDGE.color),
        ))
        .inner_margin(egui::Margin::same(space::SPACE_1 as i8))
}

/// Mouse-wheel notches over a widget in this pass: + up, − down. Line-based wheels count their
/// lines; pixel-based ones (touchpads) accumulate in `ui` memory under `id` until a full line
/// (`InputOptions::line_scroll_speed`) is reached. Swallows the scroll, so a surrounding scroll
/// area stays put.
pub fn wheel_steps(ui: &mut Ui, id: Id) -> i32 {
    let line = ui.ctx().options(|o| o.input_options.line_scroll_speed);
    let mut acc: f32 = ui.data(|d| d.get_temp(id)).unwrap_or(0.0);
    let mut steps = 0.0_f32;
    ui.input_mut(|i| {
        for event in &i.events {
            if let Event::MouseWheel { unit, delta, .. } = event {
                match unit {
                    MouseWheelUnit::Line | MouseWheelUnit::Page => steps += delta.y.signum(),
                    MouseWheelUnit::Point => acc += delta.y / line,
                }
            }
        }
        i.smooth_scroll_delta = Vec2::ZERO;
    });
    let whole = acc.trunc();
    acc -= whole;
    ui.data_mut(|d| d.insert_temp(id, acc));
    (steps + whole) as i32
}

/// Index of the next enabled entry from `from` in direction `dir` (+1 / −1), without wrapping;
/// `None` if there is none. `from = None` starts before the first (or after the last) entry.
pub fn step_enabled(enabled: &[bool], from: Option<usize>, dir: i32) -> Option<usize> {
    let n = enabled.len() as i64;
    let mut i = match from {
        Some(i) => i as i64,
        None if dir > 0 => -1,
        None => n,
    };
    loop {
        i += i64::from(dir.signum());
        if i < 0 || i >= n {
            return None;
        }
        if enabled[i as usize] {
            return Some(i as usize);
        }
    }
}

/// The first enabled entry whose label starts with `prefix` (case-insensitive), searching from
/// `start` and wrapping around.
pub fn type_ahead<'a>(
    labels: impl ExactSizeIterator<Item = (&'a str, bool)> + Clone,
    prefix: &str,
    start: usize,
) -> Option<usize> {
    let prefix = prefix.to_lowercase();
    if prefix.is_empty() {
        return None;
    }
    let n = labels.len();
    let all: Vec<(&str, bool)> = labels.collect();
    (0..n)
        .map(|k| (start + k) % n)
        .find(|&i| all[i].1 && all[i].0.to_lowercase().starts_with(&prefix))
}

/// Typed text of this pass (`Event::Text`), for type-ahead.
pub fn typed_text(ui: &Ui) -> String {
    ui.input(|i| {
        i.events
            .iter()
            .filter_map(|e| match e {
                Event::Text(t) => Some(t.as_str()),
                _ => None,
            })
            .collect()
    })
}

/// Pause after which type-ahead starts a new prefix (interaction timing, not a design token).
pub const TYPE_AHEAD_RESET_S: f64 = 1.0;

/// A type-ahead buffer: characters typed within [`TYPE_AHEAD_RESET_S`] of each other form one
/// prefix.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TypeAhead {
    prefix: String,
    last: f64,
}

impl TypeAhead {
    /// Adds `typed` at time `now` (seconds); returns the prefix to search for.
    pub fn push(&mut self, typed: &str, now: f64) -> &str {
        if now - self.last > TYPE_AHEAD_RESET_S {
            self.prefix.clear();
        }
        self.prefix.push_str(typed);
        self.last = now;
        &self.prefix
    }
}

/// The open floating element and any parent menus that contain it.
pub mod floating {
    use egui::{Context, Id, Ui};

    fn key() -> Id {
        Id::unique("komponist_ui::widgets::floating")
    }

    /// Opens `id` and closes whatever else was open.
    pub fn open(ctx: &Context, id: Id) {
        ctx.data_mut(|d| d.insert_temp(key(), vec![id]));
    }

    /// Opens a child of the floating area that contains the trigger, or a root menu.
    pub fn open_in(ui: &Ui, id: Id) {
        let parent = ui.layer_id().id;
        ui.ctx().data_mut(|d| {
            let mut stack: Vec<Id> = d.get_temp(key()).unwrap_or_default();
            stack.truncate(
                stack
                    .iter()
                    .position(|&at| at == parent)
                    .map_or(0, |at| at + 1),
            );
            stack.push(id);
            d.insert_temp(key(), stack);
        });
    }

    /// Closes `id` and all its descendants.
    pub fn close(ctx: &Context, id: Id) {
        ctx.data_mut(|d| {
            let mut stack: Vec<Id> = d.get_temp(key()).unwrap_or_default();
            if let Some(at) = stack.iter().position(|&open| open == id) {
                stack.truncate(at);
                d.insert_temp(key(), stack);
            }
        });
    }

    /// Closes any floating element.
    pub fn close_all(ctx: &Context) {
        ctx.data_mut(|d| d.remove::<Vec<Id>>(key()));
    }

    /// Whether `id` is the active floating element.
    pub fn is_open(ctx: &Context, id: Id) -> bool {
        current(ctx) == Some(id)
    }

    /// Whether this menu, or one of its children, is active.
    pub fn contains(ctx: &Context, id: Id) -> bool {
        ctx.data(|d| {
            d.get_temp::<Vec<Id>>(key())
                .is_some_and(|stack| stack.contains(&id))
        })
    }

    pub(crate) fn has_child(ctx: &Context, id: Id) -> bool {
        ctx.data(|d| {
            d.get_temp::<Vec<Id>>(key()).is_some_and(|stack| {
                stack
                    .split_last()
                    .is_some_and(|(_, parents)| parents.contains(&id))
            })
        })
    }

    fn shown_key(id: Id) -> Id {
        id.with("komponist_ui::widgets::floating::shown")
    }

    pub(crate) fn mark_shown(ctx: &Context, id: Id) {
        let pass = ctx.cumulative_pass_nr();
        ctx.data_mut(|d| {
            if d.get_temp::<Vec<Id>>(key())
                .is_some_and(|stack| stack.contains(&id))
            {
                d.insert_temp(shown_key(id), pass);
            }
        });
    }

    /// Remove the child chain if its trigger did not render during the parent's contents.
    pub(crate) fn prune_unshown_child(ctx: &Context, id: Id) -> bool {
        let pass = ctx.cumulative_pass_nr();
        ctx.data_mut(|d| {
            let Some(mut stack) = d.get_temp::<Vec<Id>>(key()) else {
                return false;
            };
            let Some(at) = stack.iter().position(|&parent| parent == id) else {
                return false;
            };
            let Some(&child) = stack.get(at + 1) else {
                return false;
            };
            if d.get_temp(shown_key(child)) == Some(pass) {
                return false;
            }
            stack.truncate(at + 1);
            d.insert_temp(key(), stack);
            true
        })
    }

    /// The active floating element, if any.
    pub fn current(ctx: &Context) -> Option<Id> {
        ctx.data(|d| {
            d.get_temp::<Vec<Id>>(key())
                .and_then(|stack| stack.last().copied())
        })
    }
}

/// `true` if a pointer button went down this pass outside all of `rects`.
pub fn pressed_outside(ctx: &egui::Context, rects: &[Rect]) -> bool {
    ctx.input(|i| {
        i.events.iter().any(|e| match e {
            Event::PointerButton {
                pos, pressed: true, ..
            } => !rects.iter().any(|r| r.contains(*pos)),
            _ => false,
        })
    })
}

/// Sets AccessKit properties on the node of `response` that [`egui::WidgetInfo`] cannot express
/// (expanded, selected, description).
pub fn accesskit(response: &Response, f: impl FnOnce(&mut egui::accesskit::Node)) {
    response.ctx.accesskit_node_builder(response.id, f);
}

// ---------------------------------------------------------------------------------------------
// Gallery helpers

/// A gallery sample: the widget(s) drawn by `add`, the caption below in `type.value.s`, gap
/// `space.2` (the design's sample columns).
pub fn sample<R>(ui: &mut Ui, caption: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = space::SPACE_2;
        let r = add(ui);
        caption_text(ui, caption);
        r
    })
    .inner
}

/// The style of captions in the gallery (`type.value.s`).
pub fn knob_caption_style() -> TypeStyle {
    typography::VALUE_S
}

/// A caption in `type.value.s` (Mono 10, `text.3`).
pub fn caption_text(ui: &mut Ui, text: &str) -> Response {
    ui.label(fonts::rich_text(text, &typography::VALUE_S))
}

/// A row of samples, `gap` apart, aligned at their bottom edge like the design's
/// `align-items: flex-end` rows.
pub fn sample_row(ui: &mut Ui, gap: f32, add: impl FnOnce(&mut Ui)) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(gap, gap);
        add(ui);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stepping_skips_disabled() {
        let e = [true, false, true, true, false];
        assert_eq!(step_enabled(&e, Some(0), 1), Some(2));
        assert_eq!(step_enabled(&e, Some(3), 1), None);
        assert_eq!(step_enabled(&e, Some(2), -1), Some(0));
        assert_eq!(step_enabled(&e, None, 1), Some(0));
        assert_eq!(step_enabled(&e, None, -1), Some(3));
        assert_eq!(step_enabled(&[false, false], None, 1), None);
    }

    #[test]
    fn type_ahead_finds_prefixes() {
        let items = [
            ("1/4", true),
            ("1/8", true),
            ("1/16", true),
            ("Adaptiv", false),
        ];
        let it = || items.iter().map(|&(l, e)| (l, e));
        assert_eq!(type_ahead(it(), "1/1", 0), Some(2));
        assert_eq!(type_ahead(it(), "1", 1), Some(1));
        assert_eq!(type_ahead(it(), "1", 3), Some(0));
        assert_eq!(
            type_ahead(it(), "a", 0),
            None,
            "disabled entries are skipped"
        );
        assert_eq!(type_ahead(it(), "", 0), None);

        let mut t = TypeAhead::default();
        assert_eq!(t.push("1", 10.0), "1");
        assert_eq!(t.push("/", 10.5), "1/");
        assert_eq!(t.push("a", 12.0), "a");
    }

    #[test]
    fn floating_is_exclusive() {
        let ctx = egui::Context::default();
        let (a, b) = (Id::unique("a"), Id::unique("b"));
        floating::open(&ctx, a);
        assert!(floating::is_open(&ctx, a));
        floating::open(&ctx, b);
        assert!(!floating::is_open(&ctx, a));
        floating::close(&ctx, a);
        assert!(floating::is_open(&ctx, b));
        floating::close(&ctx, b);
        assert_eq!(floating::current(&ctx), None);
    }
}
