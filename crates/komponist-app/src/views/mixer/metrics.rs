//! Geometry of compact and fullscreen mixer strips (mixer proposal, internal notes).

use komponist_tokens::typography;
use komponist_tokens::{line, size, space};
use komponist_ui::widgets::meter::Style as MeterStyle;
use komponist_ui::widgets::metrics::meter as meter_metrics;

/// Gap between the strips (mixer proposal).
pub const STRIP_GAP: f32 = line::WIDTH;
/// Height of the colour bar at the top (`bar:{height:3}`).
pub const COLOR_BAR: f32 = 3.0;
/// Horizontal padding of the strip's rows (`padding:'… 6px'`).
pub const PAD_X: f32 = space::SPACE_1_5;
/// Padding above the name (design `padding:'8px 6px 0'`; tightened to 4 px, the bar already
/// separates the name from the strip's edge).
pub const NAME_TOP: f32 = space::SPACE_1;
/// Padding below the name (`nameS` `paddingBottom:2`).
pub const NAME_BOTTOM: f32 = space::SPACE_0_5;
/// Padding above "Inserts" (design `padding:8px 6px 4px`; tightened to 4 px).
pub const INSERTS_LABEL_TOP: f32 = space::SPACE_1;
/// Padding below a section label ("Inserts", "Sends": `… 4px`).
pub const LABEL_BOTTOM: f32 = space::SPACE_1;
/// Fullscreen device section: matching space for four devices and the add row.
pub const DEVICE_ROWS: usize = 4;
/// Compact mixer device section: one line.
pub const COMPACT_DEVICE_ROWS: usize = 1;
/// Height of an insert slot and of a send placeholder (`height:20`).
pub const SLOT_HEIGHT: f32 = size::CONTROL_COMPACT;
/// Gap between the slots (`gap:2px`).
pub const SLOT_GAP: f32 = space::SPACE_0_5;
/// Diameter of a device's status dot in the fullscreen list (mixer proposal, X1).
pub const DEVICE_DOT: f32 = space::SPACE_1;
/// Horizontal padding of the text in a slot (`padding:'0 6px'`).
pub const SLOT_PAD_X: f32 = space::SPACE_1_5;
/// Thickness of the insert line while a slot or a plugin is dragged over the inserts (S05 notes
/// "blaue 2-px-Linie zeigt die Einfügestelle").
pub const INSERT_LINE: f32 = 2.0;
/// Dashes of the "+" slot's and the sends' border (`1px dashed`): dash and gap.
pub const DASH: [f32; 2] = [3.0, 2.0];
/// Padding above "Sends" (`padding:10px 6px 4px`).
pub const SENDS_LABEL_TOP: f32 = space::SPACE_2 + space::SPACE_0_5;
/// Number of sends shown before the add or overflow row in the fullscreen mixer.
pub const SEND_ROWS: usize = 2;
/// Width of the pinned master strip in all three size classes (mixer proposal).
pub const MASTER_WIDTH: f32 = 112.0;
/// Gutter for the single dB scale (mixer proposal).
pub const SCALE_WIDTH: f32 = komponist_ui::widgets::metrics::fader::SCALE_WIDTH + space::SPACE_1;

/// The label band over pinned effect buses (mixer proposal), shared by both modes.
pub const BUS_LABEL_BAND: f32 = typography::LABEL.line_height + space::SPACE_1;
/// Height of one group nesting level (mixer proposal, G1).
pub const GROUP_TAB_HEIGHT: f32 = 18.0;
/// Tint of the body of a group strip (mixer proposal, G1).
pub const GROUP_BODY_TINT: f64 = 0.16;
/// Diameter of a folded member's colour dot (mixer proposal, G1).
pub const GROUP_DOT: f32 = space::SPACE_1;
/// Room beyond a folded strip for its label, dots and count (mixer proposal, folded G1).
pub const GROUP_FOLD_ALLOWANCE: f32 = space::SPACE_8 + space::SPACE_2;
/// Additional members appear in the accessible count once the folded tab fills.
pub const GROUP_MAX_DOTS: usize = 6;
/// The free space between the scrolling tracks and the buses (`02-mixer-voll`: the buses do not
/// move when tracks are added).
pub const BUS_GAP: f32 = space::SPACE_2;

/// Height of the output section below the values, including the gap.
pub const OUTPUT_ROW: f32 = SLOT_HEIGHT + space::SPACE_1;
/// Padding above the pan knob (design `padding:12px 0 6px`; tightened to 4 px).
pub const PAN_TOP: f32 = space::SPACE_1;
/// Gap between the knob and its value, which now stands right of the knob (design: below it,
/// `gap:2px`).
pub const PAN_GAP: f32 = space::SPACE_1;
/// Width of a pan value up to “R 50” (mixer proposal).
pub const PAN_VALUE_WIDTH: f32 = space::SPACE_6;
/// Padding below the pan row.
pub const PAN_BOTTOM: f32 = space::SPACE_1;
/// The M S R toggles of a strip (`tgl(k, …, 22, 18)`).
pub const TOGGLE: [f32; 2] = [22.0, 18.0];
/// Gap between the toggles (`gap:2px`).
pub const TOGGLE_GAP: f32 = space::SPACE_0_5;
/// Padding below the toggles (design `padding-bottom:8px`; tightened to 4 px).
pub const TOGGLES_BOTTOM: f32 = space::SPACE_1;
/// Offset of the fader from the strip centre (mixer proposal, Fader cap).
pub const FADER_OFFSET: f32 = 10.0;
/// Gap from the edge of the Tonne cap to the stereo meter (mixer proposal).
pub const FADER_METER_GAP: f32 = space::SPACE_1_5;
/// Width of each strip's unity-gain tick (mixer proposal).
pub const UNITY_TICK: f32 = space::SPACE_1_5;
/// Lightness contribution of the track colour in a selected strip (mixer proposal).
pub const SELECTION_TINT: f64 = 0.12;
/// Padding above the values row (design `padding:8px 6px 10px`; tightened to 4 px).
pub const VALUES_TOP: f32 = space::SPACE_1;
/// Padding below the values row (tightened to 6 px).
pub const VALUES_BOTTOM: f32 = space::SPACE_1_5;
/// The meter of a strip: the mixer meter (2 × 4, LED).
pub const METER: MeterStyle = MeterStyle::MIXER;

/// Height of `n` slot rows with their gaps.
pub fn rows_height(n: usize) -> f32 {
    n as f32 * SLOT_HEIGHT + n.saturating_sub(1) as f32 * SLOT_GAP
}

/// Where the meter's LED sits above the fader's track: the bars span the track, so the meter
/// reads on the fader's scale.
pub const METER_LED: f32 = meter_metrics::LED_HEIGHT + meter_metrics::LED_GAP;

/// Four-button audio strip controls (audio proposal D8A).
pub const AUDIO_TOGGLE: [f32; 2] = [18.0, 16.0];
