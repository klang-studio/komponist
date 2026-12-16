//! Colours, strokes and texts: token roles and canvas label keys, never literal colours or
//! words.

use serde::{Deserialize, Serialize};

use super::*;

/// The role of the device's track colour in a [`Paint`].
pub const INK: &str = "ink";

/// A colour: a host colour token or the device's track colour, optionally mixed towards the
/// track colour (or another role) and faded.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct Paint {
    /// A colour token without `color.` („surface.3“, „text.2“, „canvas.white-key“), or
    /// [`INK`] for the track colour.
    pub role: String,
    /// How far towards `toward`, 0…1.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub mix: f32,
    /// The role `mix` moves towards: the track colour unless named (wood: a surface towards
    /// `meter.loud`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub toward: Option<String>,
    /// 0…1.
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub opacity: Value,
}

impl Paint {
    /// The colour role `role`, fully opaque and unmixed.
    pub fn role(role: impl Into<String>) -> Self {
        Self {
            role: role.into(),
            mix: 0.0,
            toward: None,
            opacity: one(),
        }
    }

    /// The same colour mixed `mix` towards the track colour.
    pub fn mix(mut self, mix: f32) -> Self {
        self.mix = mix;
        self
    }

    /// The same colour mixed `mix` towards the role `toward`.
    pub fn blend(mut self, toward: impl Into<String>, mix: f32) -> Self {
        self.toward = Some(toward.into());
        self.mix = mix;
        self
    }

    /// The same colour faded to `opacity`.
    pub fn opacity(mut self, opacity: impl Into<Value>) -> Self {
        self.opacity = opacity.into();
        self
    }

    pub(super) fn valid(&self) -> bool {
        let role = |role: &str| role == INK || komponist_tokens::color::by_name(role).is_some();
        role(&self.role)
            && self.toward.as_deref().is_none_or(role)
            && unit(self.mix)
            && self.opacity.valid(unit)
    }
}

/// Fill and outline of a closed shape, or the stroke of an open one.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
pub struct Style {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill: Option<Paint>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stroke: Option<Paint>,
    /// The stroke's width in points, independent of the canvas's scale; 0 for one physical
    /// pixel.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub width: f32,
    /// Dash and gap lengths in canvas units: the stroke is dashed along the outline.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dash: Option<[f32; 2]>,
}

impl Style {
    /// Filled with `paint`, without an outline.
    pub fn fill(paint: Paint) -> Self {
        Self {
            fill: Some(paint),
            ..Self::default()
        }
    }

    /// Outlined with `paint`, `width` points wide (0: one physical pixel).
    pub fn stroke(paint: Paint, width: f32) -> Self {
        Self {
            stroke: Some(paint),
            width,
            ..Self::default()
        }
    }

    pub(super) fn valid(&self) -> bool {
        (self.fill.is_some() || self.stroke.is_some())
            && self.fill.as_ref().is_none_or(Paint::valid)
            && self.stroke.as_ref().is_none_or(Paint::valid)
            && (0.0..=MAX_WIDTH).contains(&self.width)
            && self.dash.is_none_or(|dash| {
                self.stroke.is_some() && dash.into_iter().all(|d| coordinate(d) && d > 0.0)
            })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Alignment {
    Left,
    #[default]
    Center,
    Right,
}

/// The host type styles a canvas text may use.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TextStyle {
    #[default]
    Label,
    Ui,
    Small,
    ValueXs,
    ValueXxs,
    GraphTitle,
}

/// What a text shows.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Text {
    /// A key of the canvas's labels, shown in the panel's language.
    Label(String),
    /// A number with its unit as the device formats it („1.2 s“, „−6 dB“): no words, which
    /// belong in the labels.
    Value(String),
}

impl Text {
    pub(super) fn valid(&self) -> bool {
        match self {
            Self::Label(key) => canvas_key(key),
            Self::Value(text) => {
                text.chars().count() <= MAX_TEXT
                    && !text.chars().any(char::is_control)
                    && text.chars().filter(|c| c.is_alphabetic()).count() <= 3
            }
        }
    }
}
