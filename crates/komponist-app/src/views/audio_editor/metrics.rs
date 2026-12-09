//! Waveform editor metrics from audio §4 and the approved audio editor study.
use komponist_tokens::{size, space};
/// Default horizontal zoom (audio proposal §10).
pub const PPB_DEFAULT: f32 = 220.0;
/// Horizontal zoom bounds, matching the piano roll's useful source detail range.
pub const PPB_MIN: f32 = 24.0;
/// Maximum zoom for detailed source trimming.
pub const PPB_MAX: f32 = 3520.0;
/// Amplitude gutter, matching the piano-roll keyboard (§4).
pub const GUTTER: f32 = size::KEYBOARD;
/// Editor ruler, matching the piano-roll ruler.
pub const RULER_H: f32 = 18.0;
/// Gain well, including signed dB and the gain icon (A1).
pub const GAIN_W: f32 = 84.0;
/// Fade well, allowing four digits and ms beside the icon (A1).
pub const FADE_W: f32 = 86.0;
/// Source offset well, sized for the millisecond clock (A1).
pub const SOURCE_W: f32 = 108.0;
/// Playback-mode well, sized for Re-Pitch, the gauge and the caret (A1).
pub const MODE_W: f32 = 104.0;
/// Original-tempo well, sized for two decimals, BPM and the metronome (A1).
pub const TEMPO_W: f32 = 110.0;
/// Source bar count well, with the length icon and the unit (A1).
pub const BARS_W: f32 = 112.0;
/// Minimum dock width for the source bar count (A1).
pub const BARS_MIN_DOCK_W: f32 = 1040.0;
/// Required width for the six essential fields, the divider and the gaps between them.
pub const ESSENTIAL_W: f32 =
    GAIN_W + 2.0 * FADE_W + SOURCE_W + MODE_W + TEMPO_W + 7.0 * space::SPACE_1;
/// The compact File Actions button and two zoom buttons.
pub const ACTIONS_W: f32 = 3.0 * size::CONTROL + 2.0 * space::SPACE_0_5;
/// Waveform channel inset, matching arrangement envelope padding.
pub const WAVE_PAD: f32 = space::SPACE_2;
/// Edge-handle hit band from the approved editor mockup.
pub const TRIM_HIT: f32 = 6.0;
/// Missing-file banner inset.
pub const BANNER_PAD: f32 = space::SPACE_4;
/// Missing-file banner control gap.
pub const BANNER_GAP: f32 = space::SPACE_2;
/// Wheel zoom step, matching piano-roll zoom behavior.
pub const ZOOM_STEP: f32 = 1.25;
/// Centered missing-source recovery block, following mockup05.
pub const BANNER_CONTENT_W: f32 = 640.0;
/// Explicit recovery-button widths leave space for both catalog languages.
pub const BANNER_REPLACE_W: f32 = 160.0;
/// Copy-path recovery action width.
pub const BANNER_COPY_W: f32 = 128.0;

/// One compact row for a warp problem.
pub const PROBLEM_ROW_H: f32 = size::PANEL_HEADER;
/// Peak envelope opacity for the track-hued waveform (C2).
pub const PEAK_OPACITY: f32 = 0.5;
