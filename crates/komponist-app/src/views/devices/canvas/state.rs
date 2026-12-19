//! What a display list's conditions and live values read in one frame: the panel's selections,
//! the pointer's targets, the edited parameters and the live channels.

use std::collections::BTreeMap;

use egui::{Id, Ui};
use komponist_plugin_contract::device_canvas::PanelState;
use komponist_plugin_contract::native_layout::Canvas;

use crate::views::devices::cells;
use crate::views::devices::model::Card;

/// One live channel in this frame: its value, and how long ago (ms) it last changed.
pub(super) struct Channel {
    pub(super) value: f32,
    pub(super) previous: [f32; 3],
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
            // No values at all: the device sends none now (bypassed).
            let raw = values.map(|values| values.0.get(index).copied().unwrap_or(0.0));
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
    previous: [f32; 3],
    /// When it last changed while the animation ran (`None`: not since the animation came on).
    changed_at: Option<f64>,
    /// The device sent no value last frame (bypassed): its next value starts no envelope.
    paused: bool,
}

/// One channel's frame from the device's value `raw`. With the animation off it rests at 0 and
/// starts no envelope; the memory still follows the device, so neither switching off nor on
/// counts as an event (a `since` envelope would otherwise play when the user stops it). Without
/// a value (`None`: the device is bypassed) the channel keeps its last value and its motion
/// pauses: neither the gap nor the first value after it counts as an event.
fn update_channel_state(
    previous: Option<ChannelHistory>,
    raw: Option<f32>,
    moving: bool,
    now: f64,
) -> (ChannelHistory, Channel) {
    let Some(raw) = raw else {
        let last = previous.map_or(0.0, |h| h.last);
        let channel = Channel {
            value: if moving { last } else { 0.0 },
            previous: [if moving { last } else { 0. }; 3],
            elapsed: None,
            changed: false,
        };
        let history = ChannelHistory {
            last,
            previous: [last; 3],
            changed_at: None,
            paused: true,
        };
        return (history, channel);
    };
    if !moving {
        let channel = Channel {
            value: 0.0,
            previous: [0.; 3],
            elapsed: None,
            changed: false,
        };
        let history = ChannelHistory {
            last: raw,
            previous: [raw; 3],
            changed_at: None,
            paused: false,
        };
        return (history, channel);
    }
    let changed = previous.is_some_and(|h| !h.paused && h.last != raw);
    let changed_at = match previous {
        Some(h) if !changed => h.changed_at,
        Some(_) => Some(now),
        None => None,
    };
    let elapsed = changed_at.map(|at| ((now - at) * 1000.0) as f32);
    let trail = previous
        .filter(|h| !h.paused)
        .map_or([raw; 3], |h| [h.last, h.previous[0], h.previous[1]]);
    let channel = Channel {
        previous: trail,
        value: raw,
        elapsed,
        changed,
    };
    let history = ChannelHistory {
        previous: trail,
        last: raw,
        changed_at,
        paused: false,
    };
    (history, channel)
}

#[cfg(test)]
mod channel_state_tests {
    use super::{ChannelHistory, update_channel_state};

    #[test]
    fn history_is_newest_first_and_does_not_cross_a_pause() {
        let (first, _) = update_channel_state(None, Some(1.), true, 0.);
        let (second, _) = update_channel_state(Some(first), Some(2.), true, 1.);
        let (third, _) = update_channel_state(Some(second), Some(3.), true, 2.);
        let (last, channel) = update_channel_state(Some(third), Some(4.), true, 3.);
        assert_eq!(channel.previous, [3., 2., 1.]);
        let (paused, _) = update_channel_state(Some(last), None, true, 4.);
        let (back, channel) = update_channel_state(Some(paused), Some(6.), true, 5.);
        assert_eq!(channel.previous, [6.; 3]);
        let (_, off) = update_channel_state(Some(back), Some(7.), false, 6.);
        assert_eq!(off.previous, [0.; 3]);
    }

    #[test]
    fn switching_the_animation_off_and_on_starts_no_envelope() {
        // A counter at 42 whose last change was a second ago.
        let history = ChannelHistory {
            last: 42.0,
            previous: [42.; 3],
            changed_at: Some(1.0),
            paused: false,
        };
        let (history, off) = update_channel_state(Some(history), Some(42.0), false, 2.0);
        assert!(!off.changed && off.elapsed.is_none() && off.value == 0.0);
        // While off the device counts on; switched on again nothing has changed.
        let (history, off) = update_channel_state(Some(history), Some(43.0), false, 3.0);
        assert!(!off.changed);
        let (history, on) = update_channel_state(Some(history), Some(43.0), true, 4.0);
        assert!(!on.changed && on.elapsed.is_none() && on.value == 43.0);
        // A real event afterwards starts the envelope.
        let (_, struck) = update_channel_state(Some(history), Some(44.0), true, 5.0);
        assert!(struck.changed && struck.elapsed == Some(0.0));
    }

    /// Eighth review: a bypassed device sends no live values, which read as 0, so a counter at
    /// 42 seemed to change to 0 and back: two envelopes the device never started.
    #[test]
    fn a_bypass_pauses_the_motion_and_starts_no_envelope() {
        let history = ChannelHistory {
            last: 42.0,
            previous: [42.; 3],
            changed_at: Some(1.0),
            paused: false,
        };
        // Bypassed: the picture keeps the last value, the envelope stops.
        let (history, bypassed) = update_channel_state(Some(history), None, true, 2.0);
        assert!(!bypassed.changed && bypassed.elapsed.is_none() && bypassed.value == 42.0);
        let (history, bypassed) = update_channel_state(Some(history), None, true, 3.0);
        assert!(!bypassed.changed && bypassed.value == 42.0);
        // Back: the first value is no event, even if it differs.
        let (history, back) = update_channel_state(Some(history), Some(43.0), true, 4.0);
        assert!(!back.changed && back.elapsed.is_none() && back.value == 43.0);
        let (_, struck) = update_channel_state(Some(history), Some(44.0), true, 5.0);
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
    use komponist_plugin_contract::device_canvas::Condition;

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
        assert!(shown.holds(&state, &|_| 0.));
        assert!(
            !Condition::Selected {
                selector: "model".into(),
                option: 0
            }
            .holds(&state, &|_| 0.)
        );
    }
}
