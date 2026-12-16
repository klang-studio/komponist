//! What a display list's conditions and live values read in one frame: the panel's selections,
//! the pointer's targets, the edited parameters and the live channels.

use std::collections::BTreeMap;

use egui::{Id, Ui};
use komponist_plugin_api::device_canvas::PanelState;
use komponist_plugin_api::native_layout::Canvas;

use crate::views::devices::cells;
use crate::views::devices::model::Card;

/// One live channel in this frame: its value, and how long ago (ms) it last changed.
pub(super) struct Channel {
    pub(super) value: f32,
    pub(super) elapsed: Option<f32>,
    pub(super) changed: bool,
}

/// The canvas's live channels, with the time each last changed kept in the card's memory.
pub(super) fn channels(ui: &Ui, card: &Card, canvas: &Canvas, id: Id) -> BTreeMap<String, Channel> {
    let Some(source) = &canvas.live else {
        return BTreeMap::new();
    };
    // With the animation off every channel rests at 0, as before the first frame.
    let values = card
        .canvas_live
        .get(&canvas.key)
        .filter(|_| super::motion(ui.ctx(), id));
    let now = ui.input(|input| input.time);
    source
        .channels
        .iter()
        .enumerate()
        .map(|(index, name)| {
            let value = values.map_or(0.0, |values| values.0.get(index).copied().unwrap_or(0.0));
            let memory = id.with(("live", name));
            let previous = ui.data(|data| data.get_temp::<(f32, Option<f64>)>(memory));
            let changed = previous.is_some_and(|(last, _)| last != value);
            let at = match previous {
                Some((_, at)) if !changed => at,
                Some(_) => Some(now),
                None => None,
            };
            ui.data_mut(|data| data.insert_temp(memory, (value, at)));
            let elapsed = at.map(|at| ((now - at) * 1000.0) as f32);
            (
                name.clone(),
                Channel {
                    value,
                    elapsed,
                    changed,
                },
            )
        })
        .collect()
}

/// The option each selector of the shown page has.
pub(super) fn selections(ctx: &egui::Context, card: &Card) -> BTreeMap<String, u8> {
    card.native_page()
        .into_iter()
        .flat_map(|page| &page.cells)
        .filter_map(|cell| cell.selector.as_ref())
        .map(|selector| {
            let slot = cells::native_selection_id(card, &selector.key);
            let index = cells::native_selection(ctx, slot, selector.options.len());
            (selector.key.clone(), u8::try_from(index).unwrap_or(u8::MAX))
        })
        .collect()
}

pub(super) struct State {
    pub(super) selected: BTreeMap<String, u8>,
    pub(super) hovered: Option<String>,
    pub(super) dragged: Option<String>,
    /// The parameters a gesture on the card edits now: a two-axis drag edits two.
    pub(super) editing: Vec<u32>,
}

impl PanelState for State {
    fn selected(&self, selector: &str) -> Option<u8> {
        self.selected.get(selector).copied()
    }

    fn hovered(&self, target: &str) -> bool {
        self.hovered.as_deref() == Some(target)
    }

    fn dragged(&self, target: &str) -> bool {
        self.dragged.as_deref() == Some(target)
    }

    fn editing(&self, param_id: u32) -> bool {
        self.editing.contains(&param_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use komponist_plugin_api::device_canvas::Condition;

    #[test]
    fn panel_state_answers_conditions() {
        let state = State {
            selected: [("part".to_owned(), 1)].into(),
            hovered: Some("pickup".into()),
            dragged: None,
            editing: vec![2, 4],
        };
        let shown = Condition::All(vec![
            Condition::Selected {
                selector: "part".into(),
                option: 1,
            },
            Condition::Hovered {
                target: "pickup".into(),
            },
            Condition::Editing { param_id: 4 },
            Condition::Not(Box::new(Condition::Dragged {
                target: "pickup".into(),
            })),
        ]);
        assert!(shown.holds(&state));
        assert!(
            !Condition::Selected {
                selector: "model".into(),
                option: 0
            }
            .holds(&state)
        );
    }
}
