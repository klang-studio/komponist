//! Take rows and text formatting and parsing for inspector fields.

use komponist_i18n::Lang;
use komponist_model::format::MINUS;
use komponist_model::{ClipContent, Meter, TICKS_PER_STEP, Tick};

/// Units of the number fields: the same in every language (`docs/I18N.md` §5).
pub mod units {
    /// Unit of the transposition.
    pub const SEMITONES: &str = "st";
    /// Unit of velocity and swing.
    pub const PERCENT: &str = "%";
    /// Unit of the tempo.
    pub const BPM: &str = "BPM";
    /// Unit of the sample rate.
    pub const KHZ: &str = "kHz";
}

/// One take of a MIDI clip: name, note count, whether it plays.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TakeRow {
    /// Shown name ("Take 2").
    pub name: String,
    /// Notes in the take.
    pub notes: usize,
    /// The active take.
    pub active: bool,
}

/// The takes of `content` if there is more than one (after loop recording), else none.
pub fn take_rows(lang: Lang, content: &ClipContent) -> Vec<TakeRow> {
    let ClipContent::Midi(m) = content else {
        return Vec::new();
    };
    if m.takes.len() < 2 {
        return Vec::new();
    }
    m.takes
        .iter()
        .enumerate()
        .map(|(i, t)| TakeRow {
            name: if t.name.is_empty() {
                lang.inspector_take(i + 1)
            } else {
                t.name.clone()
            },
            notes: t.notes.len(),
            active: i == m.active_take,
        })
        .collect()
}

/// A signed whole number with U+2212 for the minus: "+3", "−12"; zero as "0", or "+0" with
/// `plus_zero` (the design's "Velocity +0 %", "Transponieren 0 st").
pub fn signed(value: i32, plus_zero: bool) -> String {
    match value {
        0 if plus_zero => "+0".to_owned(),
        0 => "0".to_owned(),
        v if v > 0 => format!("+{v}"),
        v => format!("{MINUS}{}", -v),
    }
}

/// Parses a signed whole number: "+3", "-3", "−3", "3".
pub fn parse_signed(text: &str) -> Option<f64> {
    let t: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    let t = t.replace(MINUS, "-");
    let t = t.strip_prefix('+').unwrap_or(&t);
    t.parse::<i32>().ok().map(f64::from)
}

fn parts(text: &str) -> Option<Vec<i64>> {
    let t: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    if t.is_empty() {
        return None;
    }
    t.split('.')
        .map(|p| p.parse::<i64>().ok().filter(|v| *v >= 0))
        .collect()
}

/// Parses a position as bar, beat and 1/16 (1-based, "9.1.1"; "9.2" and "9" are allowed) into
/// ticks; `None` if a part is out of range.
pub fn parse_bar_pos(text: &str, meter: Meter) -> Option<Tick> {
    let p = parts(text)?;
    let (bar, beat, six) = match p.as_slice() {
        [bar] => (*bar, 1, 1),
        [bar, beat] => (*bar, *beat, 1),
        [bar, beat, six] => (*bar, *beat, *six),
        _ => return None,
    };
    let per_beat = meter.ticks_per_beat();
    let steps = per_beat / TICKS_PER_STEP;
    let beats = i64::from(meter.num);
    if bar < 1 || !(1..=beats).contains(&beat) || !(1..=steps.max(1)).contains(&six) {
        return None;
    }
    Some(Tick(
        (bar - 1) * meter.ticks_per_bar() + (beat - 1) * per_beat + (six - 1) * TICKS_PER_STEP,
    ))
}

/// Parses a length as bars, beats and display ticks (0-based, "2.0.0", "1.2.96"; "2.2" and "2"
/// are allowed) into ticks; `None` if a part is out of range.
pub fn parse_length(text: &str, meter: Meter) -> Option<Tick> {
    let p = parts(text)?;
    let (bars, beats, ticks) = match p.as_slice() {
        [bars] => (*bars, 0, 0),
        [bars, beats] => (*bars, *beats, 0),
        [bars, beats, ticks] => (*bars, *beats, *ticks),
        _ => return None,
    };
    let per_beat = meter.ticks_per_beat();
    if beats >= i64::from(meter.num) || ticks >= komponist_model::DISPLAY_TICKS_PER_BEAT {
        return None;
    }
    Some(Tick(
        bars * meter.ticks_per_bar()
            + beats * per_beat
            + ticks * per_beat / komponist_model::DISPLAY_TICKS_PER_BEAT,
    ))
}

/// A sample rate in kHz as S10 shows it: "48", "44.1", "96".
pub fn khz(rate: u32) -> String {
    let khz = f64::from(rate) / 1000.0;
    if khz.fract() == 0.0 {
        format!("{khz:.0}")
    } else {
        format!("{khz}")
    }
}

/// Ticks as 1/16 steps (the unit the clip's number fields drag in: 1 px = one 1/16).
pub fn to_steps(tick: Tick) -> f64 {
    tick.0 as f64 / TICKS_PER_STEP as f64
}

/// 1/16 steps back to ticks, on whole steps.
pub fn from_steps(steps: f64) -> Tick {
    Tick((steps.round() as i64) * TICKS_PER_STEP)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The device row names the failure like the device card does.
    use komponist_model::format::{fmt_bar_pos, fmt_length};
    use komponist_model::{MidiClip, Take};
    use std::sync::Arc;

    #[test]
    fn takes_show_after_loop_recording() {
        let take = |name: &str, n: usize| Take {
            name: name.into(),
            controllers: Vec::new(),
            notes: Arc::new(
                (0..n)
                    .map(|i| komponist_model::Note {
                        id: komponist_model::NoteId(i as u64 + 100),
                        start: Tick(i as i64 * 240),
                        length: Tick(240),
                        pitch: 60,
                        velocity: 100,
                    })
                    .collect(),
            ),
        };
        let one = ClipContent::Midi(MidiClip {
            takes: vec![take("", 3)],
            active_take: 0,
        });
        assert!(take_rows(Lang::De, &one).is_empty());
        let two = ClipContent::Midi(MidiClip {
            takes: vec![take("Take 1", 2), take("Take 2", 1)],
            active_take: 1,
        });
        assert_eq!(
            take_rows(Lang::De, &two),
            [
                TakeRow {
                    name: "Take 1".into(),
                    notes: 2,
                    active: false
                },
                TakeRow {
                    name: "Take 2".into(),
                    notes: 1,
                    active: true
                }
            ]
        );
        assert_eq!(Lang::De.inspector_take_notes(1), "1 Note");
    }

    #[test]
    fn signed_values() {
        assert_eq!(signed(0, true), "+0");
        assert_eq!(signed(0, false), "0");
        assert_eq!(signed(12, false), "+12");
        assert_eq!(signed(-5, true), "\u{2212}5");
        assert_eq!(parse_signed("−5"), Some(-5.0));
        assert_eq!(parse_signed("+12"), Some(12.0));
        assert_eq!(parse_signed(" 3 "), Some(3.0));
        assert_eq!(parse_signed("x"), None);
    }

    #[test]
    fn positions_and_lengths_round_trip() {
        let m = Meter::FOUR_FOUR;
        // "9.1.1" = bar 9.
        assert_eq!(parse_bar_pos("9.1.1", m), Some(Tick(8 * 3840)));
        assert_eq!(parse_bar_pos("9.2", m), Some(Tick(8 * 3840 + 960)));
        assert_eq!(parse_bar_pos("1.1.3", m), Some(Tick(480)));
        assert_eq!(parse_bar_pos("0.1.1", m), None);
        assert_eq!(parse_bar_pos("1.5.1", m), None);
        assert_eq!(parse_bar_pos("1.1.5", m), None);
        assert_eq!(parse_bar_pos("a", m), None);
        for t in [0, 240, 3840 + 720, 8 * 3840] {
            assert_eq!(parse_bar_pos(&fmt_bar_pos(Tick(t), m), m), Some(Tick(t)));
        }
        assert_eq!(parse_length("2.0.0", m), Some(Tick(2 * 3840)));
        assert_eq!(parse_length("1.2.96", m), Some(Tick(3840 + 1920 + 384)));
        assert_eq!(parse_length("2", m), Some(Tick(7680)));
        assert_eq!(parse_length("1.4.0", m), None);
        for t in [240, 3840, 3840 + 2160, 4 * 3840] {
            assert_eq!(parse_length(&fmt_length(Tick(t), m), m), Some(Tick(t)));
        }
        assert_eq!(to_steps(Tick(3840)), 16.0);
        assert_eq!(khz(48_000), "48");
        assert_eq!(khz(44_100), "44.1");
        assert_eq!(khz(96_000), "96");
        assert_eq!(from_steps(16.4), Tick(3840));
    }
}
