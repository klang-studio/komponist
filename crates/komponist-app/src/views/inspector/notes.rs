//! Edit the selected notes together while preserving their differences.

use std::ops::RangeInclusive;

use egui::{Rangef, Rect, Ui};
use komponist_i18n::Lang;
use komponist_model::edits::VelocityChange;
use komponist_model::format::{fmt_bar_pos, note_name};
use komponist_model::{ClipContent, ClipId, Meter, Note, NoteId, Tick};
use komponist_ui::widgets::number_field::{NumberField, wheel_turned};

use super::{Levels, Meta, field_grid, field_key, frame, model, place};
use crate::actions::{Action, EditAction};
use crate::views::ViewCtx;
use crate::views::gesture::send_gesture;

#[derive(Clone, Copy, Debug, Hash)]
enum Field {
    Pitch,
    Start,
    Length,
    Velocity,
}

impl Field {
    fn label(self, lang: Lang) -> &'static str {
        match self {
            Self::Pitch => lang.piano_roll_note(),
            Self::Start => lang.inspector_clip_start(),
            Self::Length => lang.inspector_clip_length(),
            Self::Velocity => lang.piano_roll_velocity(),
        }
    }

    fn value(self, note: &Note) -> i64 {
        match self {
            Self::Pitch => i64::from(note.pitch),
            Self::Start => note.start.0,
            Self::Length => note.length.0,
            Self::Velocity => i64::from(note.velocity),
        }
    }

    fn text(self, value: i64, meter: Meter) -> String {
        match self {
            Self::Pitch => note_name(value.clamp(0, 127) as u8),
            Self::Start => fmt_bar_pos(Tick(value), meter),
            Self::Length => crate::views::piano_roll::edit::fmt_note_length(Tick(value), meter),
            Self::Velocity => value.to_string(),
        }
    }

    fn parse(self, text: &str, meter: Meter) -> Option<f64> {
        // A displayed range uses the lower endpoint as the reference value.
        let text = text.split('–').next()?.trim();
        match self {
            Self::Pitch => (0..=127u8)
                .find(|pitch| note_name(*pitch).eq_ignore_ascii_case(text))
                .map(f64::from),
            Self::Start => model::parse_bar_pos(text, meter).map(|pos| pos.0 as f64),
            Self::Length => {
                if let Some((num, den)) = text.split_once('/') {
                    let num = num.parse::<f64>().ok()?;
                    let den = den.parse::<f64>().ok()?;
                    (num > 0.0 && den > 0.0 && num.is_finite() && den.is_finite())
                        .then(|| (num * (4 * komponist_model::PPQ) as f64 / den).round())
                } else {
                    model::parse_length(text, meter).map(|length| length.0 as f64)
                }
            }
            Self::Velocity => text.parse().ok(),
        }
    }

    fn range(self, span: i64) -> RangeInclusive<f64> {
        match self {
            Self::Pitch => 0.0..=(127 - span) as f64,
            Self::Velocity => 1.0..=(127 - span) as f64,
            Self::Start | Self::Length => {
                let min = if matches!(self, Self::Start) {
                    0.0
                } else {
                    1.0
                };
                min..=(komponist_model::MAX_DOC_TICK.0 - span) as f64
            }
        }
    }

    fn undo(self) -> &'static str {
        match self {
            Self::Pitch => "undo-transpose-notes",
            Self::Start => "undo-move-notes",
            Self::Length => "undo-note-length",
            Self::Velocity => "undo-velocity",
        }
    }

    fn action(self, clip: ClipId, notes: Vec<NoteId>, delta: i64) -> EditAction {
        match self {
            Self::Pitch | Self::Start => EditAction::MoveNotes {
                clip,
                notes,
                delta: if matches!(self, Self::Start) {
                    Tick(delta)
                } else {
                    Tick::ZERO
                },
                pitch_delta: if matches!(self, Self::Pitch) {
                    delta as i32
                } else {
                    0
                },
            },
            Self::Length => EditAction::ResizeNotes {
                clip,
                notes,
                delta: Tick(delta),
            },
            Self::Velocity => EditAction::SetNotesVelocity {
                clip,
                notes,
                change: VelocityChange::Offset(delta as i16),
            },
        }
    }
}

pub(super) fn show(
    ui: &mut Ui,
    ctx: &mut ViewCtx<'_>,
    levels: &Levels<'_>,
    x: Rangef,
    y: &mut f32,
) {
    let [(_, clip)] = levels.clips.as_slice() else {
        return;
    };
    let ClipContent::Midi(midi) = &clip.content else {
        return;
    };
    let notes: Vec<_> = midi
        .active()
        .notes
        .iter()
        .filter(|note| ctx.ui.selection.notes.contains(&note.id))
        .collect();
    if notes.is_empty() {
        return;
    }
    let lang = ctx.lang;
    let meter = ctx.project.meter;
    frame(
        ui,
        x,
        y,
        lang.inspector_clip_notes(),
        Meta::None,
        |ui, col| {
            let fields = [Field::Pitch, Field::Start, Field::Length, Field::Velocity];
            for (field, (key, rect)) in fields.into_iter().zip(field_grid(col, fields.len())) {
                field_key(ui, key, field.label(lang));
                edit(ui, ctx, clip.id, &notes, field, rect, meter);
            }
        },
    );
}

fn edit(
    ui: &mut Ui,
    ctx: &mut ViewCtx<'_>,
    clip: ClipId,
    notes: &[&Note],
    field: Field,
    rect: Rect,
    meter: Meter,
) {
    let minimum = notes
        .iter()
        .map(|note| field.value(note))
        .min()
        .unwrap_or_default();
    let maximum = notes
        .iter()
        .map(|note| field.value(note))
        .max()
        .unwrap_or(minimum);
    let span = maximum - minimum;
    let mut value = minimum as f64;
    let step = match field {
        Field::Start | Field::Length => ctx.ui.piano_roll.grid.ticks(meter).0 as f64,
        _ => 1.0,
    };
    let name = field.label(ctx.lang);
    let response = place(ui, rect, (clip, field), |ui| {
        ui.add(
            NumberField::new(&mut value, name)
                .range(field.range(span))
                .step(step)
                .default_value(minimum as f64)
                .width(rect.width())
                .format(|value| {
                    let lower = value.round() as i64;
                    let start = field.text(lower, meter);
                    if span == 0 {
                        start
                    } else {
                        format!("{start}–{}", field.text(lower + span, meter))
                    }
                })
                .parse(|text| field.parse(text, meter)),
        )
    });
    let baseline = response.id.with("relative-note-edit");
    let wheel = response.id.with("komponist_wheel_gesture");
    let wheel_active = ui.data(|data| data.get_temp::<f64>(wheel).is_some());
    if response.drag_started() || (wheel_turned(&response) && !wheel_active) {
        ui.data_mut(|data| data.insert_temp(baseline, minimum));
    }
    let base = ui.data(|data| data.get_temp(baseline)).unwrap_or(minimum);
    let delta = value.round() as i64 - base;
    send_gesture(ctx, &response, field.undo(), || {
        Action::Edit(field.action(clip, notes.iter().map(|note| note.id).collect(), delta))
    });
    if response.drag_stopped()
        || (!response.dragged() && ui.data(|data| data.get_temp::<f64>(wheel).is_none()))
    {
        ui.data_mut(|data| data.remove::<i64>(baseline));
    }
}
