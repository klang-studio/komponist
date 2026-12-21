//! What the panel state shows and what the user's pointer and keys do to targets.

use serde::{Deserialize, Serialize};

use super::*;

/// The panel state under which a group shows, evaluated by the host on every frame.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Condition {
    /// A selector of the page has this option (zero-based).
    Selected {
        selector: String,
        option: u8,
    },
    /// The pointer is over this target, or it has the keyboard focus.
    Hovered {
        target: String,
    },
    /// This target is being dragged.
    Dragged {
        target: String,
    },
    /// A gesture on this parameter is in progress on the device's card (a control held or
    /// dragged, a target dragged).
    Editing {
        param_id: u32,
    },
    /// A live value in a half-open interval. A hidden group has no targets.
    Range {
        value: Value,
        min: f32,
        max: f32,
    },
    Not(Box<Condition>),
    All(Vec<Condition>),
    Any(Vec<Condition>),
}

impl Condition {
    pub(super) fn valid(&self, depth: usize) -> bool {
        depth < MAX_DEPTH
            && match self {
                Self::Selected { selector, .. } => canvas_key(selector),
                Self::Hovered { target } | Self::Dragged { target } => canvas_key(target),
                Self::Editing { .. } => true,
                Self::Range { value, min, max } => {
                    value.valid(coordinate) && coordinate(*min) && coordinate(*max) && min < max
                }
                Self::Not(inner) => inner.valid(depth + 1),
                Self::All(all) | Self::Any(all) => {
                    (1..=8).contains(&all.len()) && all.iter().all(|c| c.valid(depth + 1))
                }
            }
    }

    /// Whether the condition holds for the state `state` answers.
    pub fn holds(&self, state: &impl PanelState, resolve: &impl Fn(&Value) -> f32) -> bool {
        match self {
            Self::Selected { selector, option } => state.selected(selector) == Some(*option),
            Self::Hovered { target } => state.hovered(target),
            Self::Dragged { target } => state.dragged(target),
            Self::Editing { param_id } => state.editing(*param_id),
            Self::Range { value, min, max } => (*min..*max).contains(&resolve(value)),
            Self::Not(inner) => !inner.holds(state, resolve),
            Self::All(all) => all.iter().all(|c| c.holds(state, resolve)),
            Self::Any(any) => any.iter().any(|c| c.holds(state, resolve)),
        }
    }
}

/// The host's answers for [`Condition::holds`].
pub trait PanelState {
    fn selected(&self, selector: &str) -> Option<u8>;
    fn hovered(&self, target: &str) -> bool;
    fn dragged(&self, target: &str) -> bool;
    fn editing(&self, param_id: u32) -> bool;
}

/// One axis of a drag on a target.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize, Serialize)]
pub struct Axis {
    pub param_id: u32,
    /// The change of the parameter's normalized value per canvas unit the pointer moves right
    /// (`x`) or down (`y`); negative to invert.
    pub per_unit: f32,
}

/// A selector option to apply on the destination pad's page.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct PadSelection {
    pub selector: String,
    pub option: u8,
}

/// What a target does.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    /// A click picks this option of a selector of the page.
    Select { selector: String, option: u8 },
    /// A click opens the page of this zero-based pad in the device's tab bank.
    SelectPad {
        pad: u8,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        selection: Option<PadSelection>,
    },
    /// A top-level target reserves a rectangle for the current page's part-preset menu.
    PartMenu,
    /// Non-interactive accessible label. An optional rounded reading
    /// replaces the {0} placeholder in the localized label.
    Describe { reading: Option<Value> },
    /// A click sets a parameter to this CLAP plain value, one undo step; the target reads as
    /// selected while the parameter has it.
    Set { param_id: u32, value: f64 },
    /// A click or Space flips a Boolean parameter between 0 and 1, one undo step; the
    /// target reads as a checkbox, checked while the parameter is on.
    Toggle { param_id: u32 },
    /// Reserve a rectangle for a host dropdown. Option label keys are in zero-based wire order.
    Dropdown { param_id: u32, options: Vec<String> },
    /// A click plays this MIDI key on the device, as the browser's audition does.
    Audition { key: u8 },
    /// A drag edits one or two parameters as one gesture and one undo step; the arrow keys
    /// step them while the target has the keyboard focus. The two axes edit different
    /// parameters.
    Drag {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        x: Option<Axis>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        y: Option<Axis>,
    },
}

impl Action {
    pub(super) fn valid(&self) -> bool {
        let axis = |axis: &Option<Axis>| {
            axis.is_none_or(|axis| {
                axis.per_unit.is_finite() && axis.per_unit != 0.0 && axis.per_unit.abs() <= 1000.0
            })
        };
        match self {
            Self::Describe { reading } => reading.as_ref().is_none_or(|v| v.valid(coordinate)),
            Self::Select { selector, .. } => canvas_key(selector),
            Self::Dropdown { options, .. } => {
                (2..=crate::native_layout::MAX_SELECTION_OPTIONS).contains(&options.len())
                    && options.iter().all(|key| canvas_key(key))
            }
            Self::Set { value, .. } => value.is_finite(),
            Self::Toggle { .. } | Self::PartMenu => true,
            Self::SelectPad { pad, selection } => {
                usize::from(*pad) < crate::native_layout::MAX_PADS
                    && selection.as_ref().is_none_or(|selection| {
                        canvas_key(&selection.selector)
                            && usize::from(selection.option)
                                < crate::native_layout::MAX_SELECTION_OPTIONS
                    })
            }
            Self::Audition { key } => *key <= 127,
            // One parameter on both axes would take two values in one move.
            Self::Drag { x, y } => {
                (x.is_some() || y.is_some())
                    && axis(x)
                    && axis(y)
                    && !matches!((x, y), (Some(x), Some(y)) if x.param_id == y.param_id)
            }
        }
    }

    /// The parameters the action edits.
    pub fn parameter_ids(&self) -> impl Iterator<Item = u32> {
        let ids = match self {
            Self::Select { .. }
            | Self::Audition { .. }
            | Self::SelectPad { .. }
            | Self::Describe { .. }
            | Self::PartMenu => [None, None],
            Self::Dropdown { param_id, .. }
            | Self::Set { param_id, .. }
            | Self::Toggle { param_id } => [Some(*param_id), None],
            Self::Drag { x, y } => [x.map(|axis| axis.param_id), y.map(|axis| axis.param_id)],
        };
        ids.into_iter().flatten()
    }
}
