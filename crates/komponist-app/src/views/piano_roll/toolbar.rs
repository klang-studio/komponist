//! The piano-roll tools and exact note edits in the shared dock row.

use egui::{Align, Event, Key, Layout, Rect, Ui, UiBuilder, pos2, vec2};
use komponist_i18n::Lang;
use komponist_model::edits::VelocityChange;
use komponist_model::{ClipId, MAX_DOC_TICK, Meter, Note, NoteId, Tick};
use komponist_tokens::egui_support::color32;
use komponist_tokens::{Icon, color};
use komponist_ui::px;
use komponist_ui::widgets::button::Button;
use komponist_ui::widgets::dropdown::{Dropdown, Item};
use komponist_ui::widgets::metrics::base;
use komponist_ui::widgets::number_field::NumberField;
use komponist_ui::widgets::tabs::Segmented;
use komponist_ui::widgets::tooltip::Tip;

use super::edit;
use super::metrics as m;
use crate::actions::{Action, EditAction, GridTarget, UiAction};
use crate::ui_state::Tool;
use crate::views::{ViewCtx, grid};

/// What the toolbar shows about the open clip.
pub struct Info {
    /// The open clip.
    pub clip: ClipId,
    /// Selected notes in clip order.
    pub selected: Vec<NoteId>,
    /// The selected note values, when there is a selection.
    pub values: Option<SelectionValues>,
    /// Grid ticks (one "Länge" step).
    pub grid: Tick,
    /// The editor shows the take being recorded, with automation disabled.
    pub live: bool,
}

/// Extents and edit anchors of a field. Velocity retains typed edits relative to the mean.
#[derive(Clone, Copy)]
struct Values {
    low: i64,
    high: i64,
    anchor: i64,
}

impl Values {
    fn new(value: i64) -> Self {
        Self {
            low: value,
            high: value,
            anchor: value,
        }
    }

    fn include(&mut self, value: i64) {
        self.low = self.low.min(value);
        self.high = self.high.max(value);
    }
}

pub struct SelectionValues {
    pitch: Values,
    length: Values,
    has_successor: bool,
    velocity: Values,
}

impl SelectionValues {
    pub fn from_notes(mut notes: impl Iterator<Item = Note>) -> Option<Self> {
        let first = notes.next()?;
        let mut values = Self {
            pitch: Values::new(first.pitch.into()),
            length: Values::new(first.length.0),
            has_successor: false,
            velocity: Values::new(first.velocity.into()),
        };
        let mut sum = i64::from(first.velocity);
        let mut count = 1;
        for note in notes {
            values.has_successor |= note.start != first.start;
            values.pitch.include(note.pitch.into());
            values.length.include(note.length.0);
            values.velocity.include(note.velocity.into());
            sum += i64::from(note.velocity);
            count += 1;
        }
        values.velocity.anchor = (sum + count / 2) / count;
        Some(values)
    }
}

/// A drag on a field in progress: the field and the steps sent last.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FieldDrag {
    field: Field,
    /// The value when the drag started.
    start: i64,
    min: i64,
    max: i64,
    steps: i64,
    /// Esc cancelled the gesture (the app restored the document): nothing more is sent.
    cancelled: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Field {
    Velocity,
    Length,
    Note,
}

/// Draws the toolbar into `rect`; `drag` keeps a field drag between frames.
pub fn show(
    ui: &mut Ui,
    rect: Rect,
    ctx: &mut ViewCtx<'_>,
    info: &Info,
    drag: &mut Option<FieldDrag>,
    automation_shown: bool,
) -> Option<egui::Response> {
    let ppp = ui.pixels_per_point();
    px::hline(
        ui.painter(),
        rect.x_range(),
        rect.bottom() - px::line_width(ppp),
        color32(color::SURFACE_0),
    );
    let inner = Rect::from_min_max(
        pos2(rect.left() + m::TOOLBAR_PAD_X, rect.top()),
        pos2(
            rect.right() - m::TOOLBAR_PAD_X,
            rect.bottom() - px::line_width(ppp),
        ),
    );
    let mut row = ui.new_child(
        UiBuilder::new()
            .max_rect(inner)
            .id_salt("komponist_piano_roll_toolbar")
            .layout(Layout::left_to_right(Align::Center)),
    );
    row.set_clip_rect(rect.intersect(ui.clip_rect()));
    row.spacing_mut().item_spacing = vec2(m::TOOLBAR_GAP, 0.0);

    // Tools.
    let tools = [Tool::Pointer, Tool::Pencil, Tool::Eraser];
    let t = ctx.lang;
    let items = [
        Item::new(t.piano_roll_pointer()),
        Item::new(t.piano_roll_pencil()),
        Item::new(t.piano_roll_eraser()),
    ];
    let pr = ctx.ui.piano_roll;
    let mut tool = tools.iter().position(|t| *t == pr.tool).unwrap_or(0);
    let tool_tips: Vec<(String, Option<String>)> = tools
        .iter()
        .zip(&items)
        .map(|(t, item)| {
            (
                item.label.to_owned(),
                ctx.keymap
                    .label_for(&Action::Ui(UiAction::SetTool(*t)), ctx.lang),
            )
        })
        .collect();
    let tips: Vec<Tip<'_>> = tool_tips
        .iter()
        .map(|(name, sc)| match sc {
            Some(sc) => Tip::new(name).shortcut(sc),
            None => Tip::new(name),
        })
        .collect();
    if row
        .add(
            Segmented::new(t.piano_roll_tools(), &mut tool, &items)
                .icons(&[Icon::MousePointer, Icon::Pencil, Icon::Eraser])
                .tips(&tips),
        )
        .changed()
    {
        ctx.send(Action::Ui(UiAction::SetTool(tools[tool])));
    }

    // Grid, snap, quantise.
    let docked = ctx.dock_tools.is_some();
    let labels = grid::items(t);
    let mut selected = grid::index(pr.grid);
    if row
        .add(
            Dropdown::new(t.view_grid(), &mut selected, &labels)
                .icon(Icon::Grid3x3)
                .compact()
                .width(base::GRID_FIELD_WIDTH),
        )
        .changed()
    {
        ctx.send(Action::Ui(UiAction::SetGrid {
            target: GridTarget::PianoRoll,
            grid: grid::GRIDS[selected],
        }));
    }
    if row
        .add(
            Button::icon(Icon::Magnet, t.view_snap())
                .compact()
                .on(pr.snap),
        )
        .clicked()
    {
        ctx.send(Action::Ui(UiAction::ToggleSnap(GridTarget::PianoRoll)));
    }
    let quantize = Action::Edit(EditAction::QuantizeSelection);
    let shortcut = ctx
        .keymap
        .label_for(&quantize, ctx.lang)
        .unwrap_or_default();
    let mut button = Button::icon(Icon::AlignStartVertical, t.piano_roll_quantize()).compact();
    if !shortcut.is_empty() {
        button = button.shortcut(&shortcut);
    }
    if row.add(button).clicked() {
        ctx.send(quantize);
    }

    if let Some(values) = &info.values {
        if values.has_successor && !info.live {
            let tip = Tip::new(t.piano_roll_legato()).detail(t.piano_roll_legato_hint());
            if row
                .add(
                    Button::new(t.piano_roll_legato())
                        .compact()
                        .small()
                        .tip(tip),
                )
                .clicked()
            {
                ctx.send(Action::Edit(EditAction::LegatoSelection));
            }
        }
        fields(&mut row, ctx, info, values, drag);
    } else if drag.take().is_some() {
        // The selection went away during a field drag (Esc, undo): close its undo step.
        ctx.send(Action::Edit(EditAction::EndGesture));
    }

    // Zoom buttons on the right.
    row.with_layout(Layout::right_to_left(Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = m::ZOOM_GAP;
        for (icon, name, steps) in [
            (Icon::Plus, t.view_zoom_in(), 1),
            (Icon::Minus, t.view_zoom_out(), -1),
        ] {
            let action = Action::Ui(UiAction::Zoom {
                vertical: false,
                steps,
            });
            let shortcut = ctx.keymap.label_for(&action, ctx.lang);
            let tip = match shortcut.as_deref() {
                Some(sc) => Tip::new(name).shortcut(sc),
                None => Tip::new(name),
            };
            let b = Button::icon(icon, name).compact().tip(tip);
            if ui.add(b).clicked() {
                ctx.send(action);
            }
        }
        (!info.live)
            .then(|| crate::views::automation::toolbar_button(ui, t, automation_shown, docked))
    })
    .inner
}

fn fields(
    row: &mut Ui,
    ctx: &mut ViewCtx<'_>,
    info: &Info,
    selection: &SelectionValues,
    drag: &mut Option<FieldDrag>,
) {
    let t = ctx.lang;
    let meter = ctx.project.meter;
    let grid = info.grid.0.max(1);
    let esc = escape_pressed(row);
    for (field, values, step, low, high) in [
        (Field::Note, selection.pitch, 1, 0, 127),
        (Field::Length, selection.length, grid, 1, MAX_DOC_TICK.0),
        (Field::Velocity, selection.velocity, 1, 1, 127),
    ] {
        let value = values.anchor;
        // Restrict the offset to what every selected note can take in full steps.
        let (min, max) = drag.filter(|d| d.field == field).map_or_else(
            || {
                (
                    value - (values.low - low) / step * step,
                    value + (high - values.high) / step * step,
                )
            },
            |d| (d.min, d.max),
        );
        let mut shown = value as f64;
        let widget = NumberField::new(&mut shown, field.name(t))
            .icon(field.icon())
            .compact_icon()
            .range(min as f64..=max as f64)
            .step(step as f64)
            .default_value(value as f64)
            .width(field.width())
            .format(move |shown| {
                let delta = ((shown - value as f64) / step as f64).round() as i64 * step;
                let low = field.display(values.low + delta, meter);
                if values.low == values.high {
                    low
                } else {
                    format!("{low}–{}", field.display(values.high + delta, meter))
                }
            });
        let response = row.add(if field == Field::Velocity {
            widget
        } else {
            widget.no_text_entry()
        });
        let dragging = drag.is_some_and(|d| d.field == field);
        if response.drag_started() && !dragging {
            ctx.send(Action::Edit(EditAction::BeginGesture {
                label: field.label().to_owned(),
            }));
            *drag = Some(FieldDrag {
                field,
                start: value,
                min,
                max,
                steps: 0,
                cancelled: false,
            });
        }
        if dragging
            && esc
            && let Some(d) = drag.as_mut()
            && !d.cancelled
        {
            // The focused field has the keyboard, so the app's Esc shortcut does not run:
            // cancel the gesture here; the field sends nothing more.
            d.cancelled = true;
            ctx.send(Action::Edit(EditAction::CancelGesture));
        }
        if response.changed() {
            let base = match drag {
                Some(d) if d.field == field => d.start,
                _ => value,
            };
            let steps = ((shown - base as f64) / step as f64).round() as i64;
            match drag {
                Some(d) if d.field == field => {
                    if !d.cancelled && steps != d.steps {
                        d.steps = steps;
                        ctx.send(field.action(info, steps));
                    }
                }
                _ if steps != 0 => ctx.send(field.action(info, steps)),
                _ => {}
            }
        }
        if response.drag_stopped()
            && let Some(d) = drag.filter(|d| d.field == field)
        {
            if !d.cancelled {
                ctx.send(Action::Edit(if d.steps != 0 {
                    EditAction::EndGesture
                } else {
                    EditAction::CancelGesture
                }));
            }
            *drag = None;
        }
    }
}

/// Esc pressed in this frame's raw input (the app maps it to `CancelGesture` before the views).
fn escape_pressed(ui: &Ui) -> bool {
    ui.input(|i| {
        i.raw.events.iter().any(|e| {
            matches!(
                e,
                Event::Key {
                    key: Key::Escape,
                    pressed: true,
                    ..
                }
            )
        })
    })
}

impl Field {
    fn icon(self) -> Icon {
        match self {
            Field::Velocity => Icon::Velocity,
            Field::Length => Icon::Length,
            Field::Note => Icon::Pitch,
        }
    }

    fn display(self, value: i64, meter: Meter) -> String {
        match self {
            Field::Velocity => value.to_string(),
            Field::Length => edit::fmt_note_length(Tick(value), meter),
            Field::Note => edit::key_name(value as u8),
        }
    }

    /// The accessible name of the field.
    fn name(self, t: Lang) -> &'static str {
        match self {
            Field::Velocity => t.piano_roll_velocity(),
            Field::Length => t.piano_roll_length(),
            Field::Note => t.piano_roll_note(),
        }
    }

    /// The width of the field.
    fn width(self) -> f32 {
        match self {
            Field::Velocity => base::VELOCITY_FIELD_WIDTH,
            Field::Length => base::LENGTH_FIELD_WIDTH,
            Field::Note => base::PITCH_FIELD_WIDTH,
        }
    }

    /// Undo label of a drag on the field.
    fn label(self) -> &'static str {
        match self {
            Field::Velocity => "undo-velocity",
            Field::Length => "undo-note-length",
            Field::Note => "undo-transpose-notes",
        }
    }

    /// The edit for `steps` steps from the value at the drag start (or now, for single steps).
    fn action(self, info: &Info, steps: i64) -> Action {
        let clip = info.clip;
        let notes = info.selected.clone();
        Action::Edit(match self {
            Field::Velocity => EditAction::SetNotesVelocity {
                clip,
                notes,
                change: VelocityChange::Offset(steps.clamp(-127, 127) as i16),
            },
            Field::Length => EditAction::ResizeNotes {
                clip,
                notes,
                delta: Tick(info.grid.0 * steps),
            },
            Field::Note => EditAction::MoveNotes {
                clip,
                notes,
                delta: Tick::ZERO,
                pitch_delta: steps.clamp(-127, 127) as i32,
            },
        })
    }
}
