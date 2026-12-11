//! Track colours (`track.*`): hue list, auto-assign order, oklch formulas and [`TrackPalette`].
//!
//! All 14 hues share lightness and chroma, so every track colour is computed from its hue with the
//! formulas of `track.$formula` ([`formula`]); a hue may scale every chroma of the formulas with its
//! `chroma` factor (`track.colors.red.chroma`, a stronger red for the first track). Clip head = `clip-head`, clip body = `body`, content =
//! `ink`, muted = `dim`; note lightness follows velocity. `key-playing`, `note-muted` and
//! `clip-handle` are komponist additions taken from the design data (`design/README.md`).

use crate::{Srgba, oklch_to_srgb};

include!(concat!(env!("OUT_DIR"), "/track.rs"));

/// One track hue of the design system.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hue {
    /// Key in `track.colors` (`"red"`, `"vermilion"`, …).
    pub name: &'static str,
    /// oklch hue angle in degrees.
    pub degrees: u16,
    /// Factor on every chroma of the formulas (`track.colors.<name>.chroma`, default 1).
    pub chroma: f64,
}

/// The chroma factor of track hue `hue`; 1 for a hue that is not in [`HUES`].
pub fn chroma_scale(hue: u16) -> f64 {
    HUES.iter()
        .find(|h| h.degrees == hue)
        .map_or(1.0, |h| h.chroma)
}

/// Lightness and chroma of an oklch colour whose hue is the track hue.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LightnessChroma {
    /// Oklab lightness, 0–1.
    pub l: f64,
    /// Chroma.
    pub c: f64,
}

/// Note colour as a function of velocity: `oklch(L(vel), C(vel), h)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NoteFormula {
    /// Lightness at velocity 0.
    pub l_min: f64,
    /// Lightness added at velocity 127.
    pub l_range: f64,
    /// Chroma at velocity 0.
    pub c_min: f64,
    /// Chroma added at velocity 127.
    pub c_range: f64,
}

impl NoteFormula {
    /// Lightness of a note with `velocity` (0–127).
    pub fn lightness(&self, velocity: u8) -> f64 {
        self.l_min + self.l_range * f64::from(velocity) / 127.0
    }

    /// Chroma of a note with `velocity` (0–127).
    pub fn chroma(&self, velocity: u8) -> f64 {
        self.c_min + self.c_range * f64::from(velocity) / 127.0
    }
}

/// The colours `tokens.json` lists precomputed for one hue (see [`PRECOMPUTED`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PrecomputedColors {
    /// Hue in degrees.
    pub hue: u16,
    /// Track colour bar.
    pub base: Srgba,
    /// Clip body.
    pub body: Srgba,
    /// Muted clip.
    pub dim: Srgba,
    /// Clip content.
    pub ink: Srgba,
    /// Secondary clip content.
    pub ink_dim: Srgba,
    /// Playing note (`track.$formula.note-playing`).
    pub play: Srgba,
    /// Note colours for some velocities, `(velocity, colour)`, ascending.
    pub note_velocity: &'static [(u8, Srgba)],
}

/// The `base` colour of track hue `hue` (colour bar, chips, swatches), without building a whole
/// `TrackPalette` (which computes 256 note colours).
pub fn base_color(hue: u16) -> Srgba {
    track_color(hue, formula::BASE)
}

/// The `dim` colour of track hue `hue` (the bar of a muted strip).
pub fn dim_color(hue: u16) -> Srgba {
    track_color(hue, formula::DIM)
}

/// Tint a neutral surface with a track colour, without allocating a note palette.
pub fn base_tint(hue: u16, gray: u8, share: f64, muted: bool) -> Srgba {
    let tint = if muted { formula::DIM } else { formula::BASE };
    neutral_tint(hue, gray, tint, share)
}

/// The name fill of a mixer strip.
pub fn mixer_name_color(hue: u16, muted: bool) -> Srgba {
    track_color(
        hue,
        if muted {
            formula::MIXER_NAME_MUTED
        } else {
            formula::MIXER_NAME
        },
    )
}

fn track_color(hue: u16, f: LightnessChroma) -> Srgba {
    oklch_to_srgb(f.l, f.c * chroma_scale(hue), f64::from(hue))
}

fn neutral_tint(hue: u16, gray: u8, tint: LightnessChroma, share: f64) -> Srgba {
    let gray = f64::from(gray) / 255.0;
    let linear = if gray <= 0.04045 {
        gray / 12.92
    } else {
        ((gray + 0.055) / 1.055).powf(2.4)
    };
    oklch_to_srgb(
        linear.cbrt() * (1.0 - share) + tint.l * share,
        tint.c * chroma_scale(hue) * share,
        f64::from(hue),
    )
}

/// All colours of one track hue, computed with [`oklch_to_srgb`] from [`formula`].
///
/// Build one per hue at startup (`HUES.iter().map(|h| TrackPalette::new(h.degrees))`); `new`
/// computes the note colours for each velocity.
#[derive(Clone, Debug, PartialEq)]
pub struct TrackPalette {
    /// Hue in degrees.
    pub hue: u16,
    /// Track colour bar (`base`).
    pub base: Srgba,
    /// Clip header.
    pub clip_head: Srgba,
    /// Body of a muted clip.
    pub muted_body: Srgba,
    /// Clip body (`body`).
    pub body: Srgba,
    /// Muted clip (`dim`).
    pub dim: Srgba,
    /// Clip content: notes and steps drawn inside a clip (`ink`).
    pub ink: Srgba,
    /// Secondary clip content (`ink-dim`).
    pub ink_dim: Srgba,
    /// Note that is playing right now (`note-playing`, precomputed as `play`).
    pub play: Srgba,
    /// A set step in the running-light column (`step-playing`).
    pub step_play: Srgba,
    /// Clip head under the mouse (`clip-head-hover`).
    pub clip_head_hover: Srgba,
    /// Trim handles at both ends of a hovered clip's body (`clip-handle`).
    pub clip_handle: Srgba,
    /// Piano-roll keyboard key of a pitch that is playing right now (`key-playing`).
    pub key_playing: Srgba,
    /// Contour of a muted note (`note-muted`).
    pub note_muted: Srgba,
    /// Peak envelope of a waveform clip (`wave-peak`: the note colour at velocity 50).
    pub wave_peak: Srgba,
    /// RMS core of a waveform clip (`wave-rms`: the note colour at velocity 105).
    pub wave_rms: Srgba,
    /// Source waveform outside the active clip window.
    pub wave_dim: Srgba,
    notes: [Srgba; 128],
    notes_hover: [Srgba; 128],
    piano_notes: [Srgba; 128],
    piano_notes_hover: [Srgba; 128],
}

impl TrackPalette {
    /// Computes the palette of `hue` (degrees).
    pub fn new(hue: u16) -> Self {
        let h = f64::from(hue);
        let scale = chroma_scale(hue);
        let lc = |f| track_color(hue, f);
        let note_colors = |formula: NoteFormula, hover: f64| {
            std::array::from_fn(|v| {
                let v = v as u8;
                oklch_to_srgb(formula.lightness(v) + hover, formula.chroma(v) * scale, h)
            })
        };
        let notes = note_colors(formula::NOTE, 0.0);
        Self {
            hue,
            base: lc(formula::BASE),
            clip_head: lc(formula::CLIP_HEAD),
            muted_body: lc(formula::MUTED_BODY),
            body: lc(formula::BODY),
            dim: lc(formula::DIM),
            ink: lc(formula::INK),
            ink_dim: lc(formula::INK_DIM),
            play: lc(formula::NOTE_PLAYING),
            step_play: lc(formula::STEP_PLAYING),
            clip_head_hover: lc(formula::CLIP_HEAD_HOVER),
            clip_handle: lc(formula::CLIP_HANDLE),
            key_playing: lc(formula::KEY_PLAYING),
            note_muted: lc(formula::NOTE_MUTED),
            wave_peak: notes[usize::from(formula::WAVE_PEAK_VELOCITY)],
            wave_rms: notes[usize::from(formula::WAVE_RMS_VELOCITY)],
            wave_dim: {
                let overlay = formula::WAVE_DIM_OVERLAY;
                let peak = notes[usize::from(formula::WAVE_PEAK_VELOCITY)];
                let a = u32::from(overlay[3]);
                [0, 1, 2, 3].map(|i| {
                    if i == 3 {
                        255
                    } else {
                        ((u32::from(overlay[i]) * a + u32::from(peak[i]) * (255 - a) + 127) / 255)
                            as u8
                    }
                })
            },
            notes,
            notes_hover: note_colors(formula::NOTE, formula::NOTE_HOVER_L_DELTA),
            piano_notes: note_colors(formula::PIANO_NOTE, 0.0),
            piano_notes_hover: note_colors(formula::PIANO_NOTE, formula::NOTE_HOVER_L_DELTA),
        }
    }

    /// Mixes the track hue into a neutral header surface in OKLCH.
    pub fn header_tint(&self, gray: u8) -> Srgba {
        neutral_tint(
            self.hue,
            gray,
            formula::HEADER_TINT,
            formula::HEADER_TINT_SHARE,
        )
    }

    /// Mixes the base track colour into a neutral surface in OKLCH.
    pub fn base_tint(&self, gray: u8, share: f64) -> Srgba {
        base_tint(self.hue, gray, share, false)
    }

    /// Note colour for `velocity`; velocities above 127 count as 127.
    pub fn note(&self, velocity: u8) -> Srgba {
        self.notes[usize::from(velocity.min(127))]
    }

    /// Note colour under the mouse (`note-hover`: note lightness + 0.08).
    pub fn note_hover(&self, velocity: u8) -> Srgba {
        self.notes_hover[usize::from(velocity.min(127))]
    }

    /// Piano-roll N2 note colour, interpolated from quiet to loud in OKLCH.
    pub fn piano_note(&self, velocity: u8) -> Srgba {
        self.piano_notes[usize::from(velocity.min(127))]
    }

    /// Piano-roll N2 note colour under the pointer.
    pub fn piano_note_hover(&self, velocity: u8) -> Srgba {
        self.piano_notes_hover[usize::from(velocity.min(127))]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Largest per-channel difference.
    fn diff(a: Srgba, b: Srgba) -> u8 {
        (0..4).map(|i| a[i].abs_diff(b[i])).max().unwrap()
    }

    #[test]
    fn single_colours_match_the_full_palette() {
        for hue in HUES {
            let p = TrackPalette::new(hue.degrees);
            assert_eq!(base_color(hue.degrees), p.base);
            assert_eq!(dim_color(hue.degrees), p.dim);
        }
    }

    #[test]
    fn palette_matches_every_precomputed_colour() {
        let mut checked = 0;
        for pre in &PRECOMPUTED {
            let p = TrackPalette::new(pre.hue);
            let pairs = [
                ("base", p.base, pre.base),
                ("body", p.body, pre.body),
                ("dim", p.dim, pre.dim),
                ("ink", p.ink, pre.ink),
                ("ink-dim", p.ink_dim, pre.ink_dim),
                ("play", p.play, pre.play),
            ];
            for (what, got, want) in pairs {
                assert!(
                    diff(got, want) <= 1,
                    "hue {} {what}: {got:?} vs {want:?}",
                    pre.hue
                );
                checked += 1;
            }
            assert_eq!(pre.note_velocity.len(), 5, "hue {}", pre.hue);
            for &(vel, want) in pre.note_velocity {
                let got = p.note(vel);
                assert!(
                    diff(got, want) <= 1,
                    "hue {} note {vel}: {got:?} vs {want:?}",
                    pre.hue
                );
                checked += 1;
            }
        }
        assert_eq!(checked, 14 * 11);
    }

    #[test]
    fn hues_and_auto_assign_order() {
        assert_eq!(HUES.len(), 14);
        assert_eq!(
            HUES[0],
            Hue {
                name: "red",
                degrees: 25,
                chroma: 1.3
            }
        );
        assert_eq!(
            HUES[13],
            Hue {
                name: "pink",
                degrees: 350,
                chroma: 1.0
            }
        );
        assert!(HUES.windows(2).all(|w| w[0].degrees < w[1].degrees));
        for (hue, pre) in HUES.iter().zip(&PRECOMPUTED) {
            assert_eq!(hue.degrees, pre.hue);
        }
        assert_eq!(
            AUTO_ASSIGN_HUE_ORDER,
            [150, 250, 300, 95, 200, 25, 325, 175, 70, 225, 125, 275, 350]
        );
        // ARCHITECTURE §13.4: vermilion (45) is manual-only.
        assert!(!AUTO_ASSIGN_HUE_ORDER.contains(&45));
    }

    #[test]
    fn formulas_from_tokens() {
        assert_eq!(formula::BASE, LightnessChroma { l: 0.72, c: 0.17 });
        assert_eq!(formula::CLIP_HEAD, LightnessChroma { l: 0.56, c: 0.14 });
        assert_eq!(formula::BODY, LightnessChroma { l: 0.48, c: 0.125 });
        assert_eq!(formula::MUTED_BODY.c, 0.03);
        assert_eq!(formula::HEADER_TINT_SHARE, 0.24);
        assert_eq!(formula::INK, LightnessChroma { l: 0.93, c: 0.05 });
        assert_eq!(
            formula::NOTE,
            NoteFormula {
                l_min: 0.40,
                l_range: 0.44,
                c_min: 0.12,
                c_range: 0.0,
            }
        );
        assert_eq!(formula::NOTE_HOVER_L_DELTA, 0.08);
        assert_eq!(formula::NOTE_PLAYING, LightnessChroma { l: 0.92, c: 0.06 });
        assert_eq!(
            formula::CLIP_HEAD_HOVER,
            LightnessChroma { l: 0.63, c: 0.14 }
        );
        assert_eq!(formula::KEY_PLAYING, LightnessChroma { l: 0.82, c: 0.10 });
        assert_eq!(formula::NOTE_MUTED, LightnessChroma { l: 0.55, c: 0.08 });
        assert_eq!(formula::CLIP_HANDLE, LightnessChroma { l: 0.40, c: 0.07 });
    }

    /// `(hue, key-playing, note-muted, clip-handle)` as the prototype's `hex()` prints them
    /// (`col.key` in `ks-engine.js`; `hex(.55,.08,h)` and `hex(.40,.07,h)` in
    /// `Designsystem.dc.html`), run with node on the original JavaScript for every hue. Red (25)
    /// has its chroma × 1.3 (`track.colors.red.chroma`): `hex()` with the scaled chroma.
    const ADDED: [(u16, u32, u32, u32); 14] = [
        (25, 0xffa299, 0xa65752, 0x71312e),
        (45, 0xfbb08e, 0x99624a, 0x673b26),
        (70, 0xeeb97b, 0x90693b, 0x604018),
        (95, 0xd8c477, 0x807137, 0x544714),
        (125, 0xb5d088, 0x677a44, 0x3f4e22),
        (150, 0x95d7a2, 0x4e7f58, 0x295233),
        (175, 0x78dac0, 0x36816f, 0x0e5445),
        (200, 0x6bd8de, 0x298084, 0x005356),
        (225, 0x77d2f5, 0x357b95, 0x0e4f64),
        (250, 0x92c9ff, 0x4c759f, 0x284a6c),
        (275, 0xb1bfff, 0x646ea0, 0x3d446d),
        (300, 0xceb6fc, 0x79679a, 0x4e3f68),
        (325, 0xe5aee8, 0x89618b, 0x5b3a5c),
        (350, 0xf6a9cd, 0x955e78, 0x64374d),
    ];

    #[test]
    fn added_formulas_match_the_prototype() {
        let rgb = |x: u32| -> Srgba { [(x >> 16) as u8, (x >> 8) as u8, x as u8, 255] };
        assert!(ADDED.iter().map(|a| a.0).eq(HUES.iter().map(|h| h.degrees)));
        for (hue, key, muted, handle) in ADDED {
            let p = TrackPalette::new(hue);
            assert_eq!(p.key_playing, rgb(key), "hue {hue} key-playing");
            assert_eq!(p.note_muted, rgb(muted), "hue {hue} note-muted");
            assert_eq!(p.clip_handle, rgb(handle), "hue {hue} clip-handle");
        }
    }

    #[test]
    fn chroma_factor_scales_every_formula_of_its_hue() {
        assert_eq!(chroma_scale(25), 1.3);
        assert_eq!(chroma_scale(45), 1.0);
        assert_eq!(chroma_scale(26), 1.0, "a hue outside the palette");
        let red = TrackPalette::new(25);
        let c = 1.3;
        assert_eq!(red.base, oklch_to_srgb(0.72, 0.17 * c, 25.0));
        assert_eq!(red.clip_head, oklch_to_srgb(0.56, 0.14 * c, 25.0));
        assert_eq!(
            red.note(127),
            oklch_to_srgb(0.40 + 0.44, 0.12 * c, 25.0),
            "note chroma"
        );
        assert_eq!(
            red.piano_note(0),
            oklch_to_srgb(0.36, 0.08 * c, 25.0),
            "piano-note chroma"
        );
        // On black the tint is the formula colour at its share of lightness and chroma.
        assert_eq!(
            red.header_tint(0),
            oklch_to_srgb(0.50 * 0.24, 0.14 * c * 0.24, 25.0)
        );
        assert_eq!(
            red.base_tint(0, 0.5),
            oklch_to_srgb(0.72 * 0.5, 0.17 * c * 0.5, 25.0)
        );
    }

    #[test]
    fn waveform_tones_use_the_approved_note_velocities() {
        for hue in HUES {
            let p = TrackPalette::new(hue.degrees);
            assert_eq!(p.wave_peak, p.note(50));
            assert_eq!(p.wave_rms, p.note(105));
        }
    }

    #[test]
    fn note_lightness_grows_with_velocity() {
        let p = TrackPalette::new(150);
        let luma = |c: Srgba| u32::from(c[0]) * 2 + u32::from(c[1]) * 7 + u32::from(c[2]);
        for v in 1..=127u8 {
            assert!(luma(p.note(v)) >= luma(p.note(v - 1)), "velocity {v}");
            assert!(luma(p.note_hover(v)) > luma(p.note(v)), "velocity {v}");
        }
        assert_eq!(p.note(200), p.note(127));
        assert_eq!(p.note_hover(255), p.note_hover(127));
    }

    #[test]
    fn note_hover_is_note_lightness_plus_delta() {
        let p = TrackPalette::new(250);
        let want = oklch_to_srgb(0.40 + 0.44 * 64.0 / 127.0 + 0.08, 0.12, 250.0);
        assert_eq!(p.note_hover(64), want);
    }

    #[test]
    fn piano_note_chroma_and_lightness_follow_velocity() {
        let palette = TrackPalette::new(150);
        assert_eq!(palette.piano_note(0), oklch_to_srgb(0.36, 0.08, 150.0));
        assert_eq!(palette.piano_note(127), oklch_to_srgb(0.82, 0.18, 150.0));
        assert_eq!(
            palette.piano_note_hover(127),
            oklch_to_srgb(0.90, 0.18, 150.0)
        );
    }
}
