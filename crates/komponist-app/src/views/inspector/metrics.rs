//! Layout metrics of the inspector (`Screens.dc.html` `sec`, `F`, `nf`, `swatchesFor`, `D`,
//! `trackSec`, `faderScale` and the inspector markup; `ks-view.js` `inspView`). Sums of spacing
//! tokens are written that way; the rest are the design's numbers.

use komponist_tokens::{size, space};

/// Horizontal padding of a section (`padding:14px 12px`).
pub const PAD_X: f32 = space::SPACE_3;
/// Vertical padding of a section.
pub const PAD_Y: f32 = space::SPACE_3 + space::SPACE_0_5;
/// Gap between the parts of a section (`gap:10px`).
pub const GAP: f32 = space::SPACE_2 + space::SPACE_0_5;
/// Gap between a name's chip and the name (`gap:8px`).
pub const NAME_GAP: f32 = space::SPACE_2;
/// K4b's 14-point level glyph and track colour swatch.
pub const HEAD_ICON: f32 = 14.0;
/// K4b's two-row colour picker uses seven columns.
pub const PICKER_COLUMNS: usize = 7;
/// Gap between field rows, from the I2 field layout.
pub const FIELD_GAP: f32 = space::SPACE_1_5;
/// Fixed I2 label width.
pub const LABEL_WIDTH: f32 = 84.0;
/// I2 field width when the sidebar has room.
pub const FIELD_WIDTH: f32 = 152.0;
/// I2 gap between the label and field.
pub const FIELD_COLUMN_GAP: f32 = space::SPACE_2;
/// Distance of the current swatch's ring (`0 0 0 1px f1, 0 0 0 2px t1`).
pub const SWATCH_RING_OFFSET: f32 = 1.0;
/// Ghost button size in the I2 Mixer section.
pub const MIXER_BUTTON: f32 = 22.0;
/// A take row: as high as a menu row (not in the design, which names the takes list only in the
/// S02 notes).
pub const TAKE_ROW: f32 = size::MENU_ROW;
/// Gap between the take rows (as the device rows).
pub const TAKE_GAP: f32 = space::SPACE_0_5;
/// Horizontal padding of a take row.
pub const TAKE_PAD_X: f32 = space::SPACE_2;
/// Audio-take row with two text lines and a miniature waveform (audio proposal mockup 10).
pub(super) const AUDIO_TAKE_ROW: f32 = 44.0;
/// Height of the take's miniature waveform (audio proposal mockup 10).
pub(super) const AUDIO_TAKE_WAVE: f32 = 18.0;
