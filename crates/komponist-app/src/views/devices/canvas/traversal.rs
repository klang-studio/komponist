//! The one walk through a display list's groups. Drawing ([`super::render`]) and target
//! collection both enter groups through [`Scene::enter`], so transforms, conditions and clips
//! cannot drift apart between what the user sees and what takes input.

use std::cell::Cell as Flag;
use std::collections::BTreeMap;

use egui::{Painter, Pos2, Rect};
use komponist_plugin_api::device_canvas::{Action as TargetAction, Live, Shape, Value};
use komponist_tokens::TrackPalette;

use super::geometry::Affine;
use super::state::{Channel, State};

/// Where a shape lands: the map from its canvas units to the screen and the clip in effect.
/// Drawing and targets enter groups through [`Scene::enter`], so they agree on both.
#[derive(Clone, Copy)]
pub(super) struct Place {
    pub(super) map: Affine,
    pub(super) clip: Rect,
    /// The canvas's [`Affine::factor_limit`]: groups that scale beyond it draw nothing.
    factor_limit: f32,
}

impl Place {
    /// The whole canvas: `map` from its units to the screen, clipped to `clip`.
    pub(super) fn canvas(map: Affine, clip: Rect) -> Self {
        Self {
            map,
            clip,
            factor_limit: map.factor_limit(),
        }
    }
}

/// A target as it shows in this frame.
pub(super) struct Target<'a> {
    pub(super) id: &'a str,
    pub(super) outline: Vec<Pos2>,
    /// The part of the screen in which it shows: outside it the target takes no input.
    pub(super) clip: Rect,
    pub(super) label: &'a str,
    pub(super) action: &'a TargetAction,
}

pub(super) struct Scene<'a> {
    pub(super) painter: Painter,
    pub(super) palette: &'a TrackPalette,
    pub(super) channels: &'a BTreeMap<String, Channel>,
    /// An envelope of a live value still runs: the panel repaints in the next frame.
    pub(super) moving: Flag<bool>,
    pub(super) state: &'a State,
    /// One physical pixel in points.
    pub(super) pixel: f32,
    pub(super) label: &'a dyn Fn(&str) -> Option<&'a str>,
}

impl Scene<'_> {
    pub(super) fn value(&self, value: &Value) -> f32 {
        match value {
            Value::Fixed(value) => *value,
            Value::Live(live) => self.live(live),
        }
    }

    fn live(&self, live: &Live) -> f32 {
        let channel = self.channels.get(&live.live);
        let elapsed = channel.and_then(|channel| channel.elapsed);
        if live.moving(elapsed) {
            self.moving.set(true);
        }
        live.evaluate(channel.map_or(0.0, |channel| channel.value), elapsed)
    }

    /// Where a group's children land, or `None` while the group is hidden or clipped away.
    pub(super) fn enter(&self, shape: &Shape, place: Place) -> Option<Place> {
        let Shape::Group {
            transform,
            when,
            clip,
            ..
        } = shape
        else {
            return Some(place);
        };
        let map = place.map;
        if when.as_ref().is_some_and(|when| !when.holds(self.state)) {
            return None;
        }
        let mut inner = Affine::IDENTITY;
        if let Some([x, y]) = &transform.translate {
            inner = Affine::translation(self.value(x), self.value(y));
        }
        if let Some(rotate) = &transform.rotate {
            inner = inner.then(Affine::rotation(rotate.pivot, self.value(&rotate.degrees)));
        }
        if let Some(scale) = &transform.scale {
            inner = inner.then(Affine::scaling(
                scale.pivot,
                self.value(&scale.x),
                self.value(&scale.y),
            ));
        }
        // Live values and nested scales can push a group far off the canvas; such a group
        // draws nothing rather than geometry egui cannot handle.
        let map = Some(map.then(inner)).filter(|map| map.bounded(place.factor_limit))?;
        // The clip is in the parent's coordinates and narrows the one in effect.
        let clip = match clip {
            Some([min, max]) => place.clip.intersect(Rect::from_points(
                &[*min, [max[0], min[1]], *max, [min[0], max[1]]].map(|p| place.map.apply(p)),
            )),
            None => place.clip,
        };
        clip.is_positive().then_some(Place { map, clip, ..place })
    }

    /// The targets that show, in painter order.
    pub(super) fn collect<'s>(
        &self,
        shape: &'s Shape,
        place: Place,
        targets: &mut Vec<Target<'s>>,
    ) {
        match shape {
            Shape::Group { children, .. } => {
                if let Some(inner) = self.enter(shape, place) {
                    for child in children {
                        self.collect(child, inner, targets);
                    }
                }
            }
            Shape::Target {
                id,
                points,
                label,
                action,
            } => targets.push(Target {
                id,
                outline: points.iter().map(|&point| place.map.apply(point)).collect(),
                clip: place.clip,
                label,
                action,
            }),
            _ => {}
        }
    }
}
