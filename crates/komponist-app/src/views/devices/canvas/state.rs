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
    let values = card.canvas_live.get(&canvas.key);
    let moving = super::motion(ui.ctx(), id);
    let now = ui.input(|input| input.time);
    source
        .channels
        .iter()
        .enumerate()
        .map(|(index, name)| {
            let raw = values.map_or(0.0, |values| values.0.get(index).copied().unwrap_or(0.0));
            let memory = id.with(("live", name));
            let previous = ui.data(|data| data.get_temp::<ChannelHistory>(memory));
            let (history, channel) = update_channel_state(previous, raw, moving, now);
            ui.data_mut(|data| data.insert_temp(memory, history));
            (name.clone(), channel)
        })
        .collect()
}

/// What a channel's memory keeps between frames.
#[derive(Clone, Copy, Debug)]
struct ChannelHistory {
    /// The last value the device sent.
    last: f32,
    /// When it last changed while the animation ran (`None`: not since the animation came on).
    changed_at: Option<f64>,
}

/// One channel's frame from the device's value `raw`. With the animation off it rests at 0 and
/// starts no envelope; the memory still follows the device, so neither switching off nor on
/// counts as an event (a `since` envelope would otherwise play when the user stops it).
fn update_channel_state(
    previous: Option<ChannelHistory>,
    raw: f32,
    moving: bool,
    now: f64,
) -> (ChannelHistory, Channel) {
    if !moving {
        let channel = Channel {
            value: 0.0,
            elapsed: None,
            changed: false,
        };
        let history = ChannelHistory {
            last: raw,
            changed_at: None,
        };
        return (history, channel);
    }
    let changed = previous.is_some_and(|h| h.last != raw);
    let changed_at = match previous {
        Some(h) if !changed => h.changed_at,
        Some(_) => Some(now),
        None => None,
    };
    let elapsed = changed_at.map(|at| ((now - at) * 1000.0) as f32);
    let channel = Channel {
        value: raw,
        elapsed,
        changed,
    };
    let history = ChannelHistory {
        last: raw,
        changed_at,
    };
    (history, channel)
}

#[cfg(test)]
mod channel_state_tests {
    use super::{ChannelHistory, update_channel_state};

    #[test]
    fn switching_the_animation_off_and_on_starts_no_envelope() {
        // A counter at 42 whose last change was a second ago.
        let history = ChannelHistory {
            last: 42.0,
            changed_at: Some(1.0),
        };
        let (history, off) = update_channel_state(Some(history), 42.0, false, 2.0);
        assert!(!off.changed && off.elapsed.is_none() && off.value == 0.0);
        // While off the device counts on; switched on again nothing has changed.
        let (history, off) = update_channel_state(Some(history), 43.0, false, 3.0);
        assert!(!off.changed);
        let (history, on) = update_channel_state(Some(history), 43.0, true, 4.0);
        assert!(!on.changed && on.elapsed.is_none() && on.value == 43.0);
        // A real event afterwards starts the envelope.
        let (_, struck) = update_channel_state(Some(history), 44.0, true, 5.0);
        assert!(struck.changed && struck.elapsed == Some(0.0));
    }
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
