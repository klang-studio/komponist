//! Numbers the host animates from a canvas's live channels.

use serde::{Deserialize, Serialize};

use super::*;

/// A number the host may animate: fixed, or taken from a live channel of the canvas.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(untagged)]
pub enum Value {
    Fixed(f32),
    Live(Live),
}

impl Value {
    pub(super) fn valid(&self, check: impl Fn(f32) -> bool) -> bool {
        match self {
            Self::Fixed(value) => check(*value),
            Self::Live(live) => live.valid(),
        }
    }
}

impl From<f32> for Value {
    fn from(value: f32) -> Self {
        Self::Fixed(value)
    }
}

/// A live channel's value, evaluated by the host on every frame without asking the device.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct Live {
    /// The channel, by its name in the canvas's `live` source of the layout.
    pub live: String,
    /// Treat the channel as a counter that the device advances on an event (a hammer stroke):
    /// the value is this envelope over the milliseconds since the counter last changed, as
    /// `[ms, value]` breakpoints with rising times, linear between them and held after the
    /// last. Before the first change the envelope's last value holds.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub since: Vec<[f32; 2]>,
    /// Map the value (or the envelope's value) linearly from 0…1 onto this range; without it the
    /// value is used as it is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub map: Option<[f32; 2]>,
}

impl Live {
    pub(super) fn valid(&self) -> bool {
        canvas_key(&self.live)
            && self.since.len() <= MAX_ENVELOPE
            && self
                .since
                .iter()
                .all(|&[ms, value]| (0.0..=60_000.0).contains(&ms) && coordinate(value))
            && self.since.windows(2).all(|pair| pair[0][0] < pair[1][0])
            && self.map.is_none_or(point)
    }

    /// The value for the channel's `input`, whose counter changed `elapsed` ms ago (`None`: not
    /// since the host started reading it).
    pub fn evaluate(&self, input: f32, elapsed: Option<f32>) -> f32 {
        let value = if self.since.is_empty() {
            input
        } else {
            envelope(&self.since, elapsed.unwrap_or(f32::INFINITY))
        };
        match self.map {
            Some([from, to]) => from + (to - from) * value,
            None => value,
        }
    }

    /// The envelope still moves `elapsed` ms after its counter changed.
    pub fn moving(&self, elapsed: Option<f32>) -> bool {
        elapsed.is_some_and(|ms| self.since.last().is_some_and(|&[end, _]| ms < end))
    }
}

pub(super) fn envelope(points: &[[f32; 2]], at: f32) -> f32 {
    let Some(next) = points.iter().position(|&[ms, _]| ms > at) else {
        return points.last().map_or(0.0, |&[_, value]| value);
    };
    if next == 0 {
        return points[0][1];
    }
    let ([t0, v0], [t1, v1]) = (points[next - 1], points[next]);
    v0 + (v1 - v0) * (at - t0) / (t1 - t0)
}
