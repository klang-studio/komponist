//! The one walk through a display list's groups. Drawing ([`super::render`]) and target
//! collection both enter groups through [`Scene::enter`], so transforms, conditions and clips
//! cannot drift apart between what the user sees and what takes input.

use std::cell::Cell as Flag;
use std::collections::BTreeMap;

use egui::{Painter, Pos2, Rect};
use komponist_plugin_contract::device_canvas::{Action as TargetAction, Live, Shape, Value};
use komponist_tokens::TrackPalette;

use super::geometry::Affine;
use super::state::{Channel, State};

/// Where a shape lands: the map from its canvas units to the screen and the clip in effect.
/// Drawing and targets enter groups through [`Scene::enter`], so they agree on both.
#[derive(Clone, Copy)]
pub(super) struct Place {
    pub(super) map: Affine,
    pub(super) clip: Rect,
    /// The transforms of the groups entered, in canvas units: the device's own part of `map`,
    /// which [`Affine::bounded`] checks apart from the host's fit and zoom.
    local: Affine,
    /// The canvas's size in its own units: the larger side of its view box, else 1.
    extent: f32,
}

impl Place {
    /// The whole canvas: `map` from its units to the screen (the host's fit and zoom), clipped to
    /// `clip`.
    pub(super) fn canvas(map: Affine, clip: Rect, view_box: Option<[u16; 2]>) -> Self {
        Self {
            map,
            clip,
            local: Affine::IDENTITY,
            extent: view_box.map_or(1.0, |[w, h]| f32::from(w.max(h).max(1))),
        }
    }

    /// Where a group with the transform `inner` lands, before its clip; `None` when the
    /// device's transforms run away (live values and nested scales can push a group far off the
    /// canvas; such a group draws nothing rather than geometry egui cannot handle). The host's
    /// zoom may push it far off the screen.
    fn within(&self, inner: Affine) -> Option<Self> {
        let local = self.local.then(inner);
        let map = self.map.then(inner);
        (local.bounded(self.extent) && map.is_finite()).then_some(Self {
            map,
            local,
            ..*self
        })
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
    pub(super) percent: &'static str,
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
        value.resolve(
            |v| self.live(v),
            |name, age| {
                self.channels.get(name).map_or(0., |c| match age {
                    0 => c.value,
                    _ => c
                        .previous
                        .get(usize::from(age) - 1)
                        .copied()
                        .unwrap_or_default(),
                })
            },
        )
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
        if when
            .as_ref()
            .is_some_and(|when| !when.holds(self.state, &|v| self.value(v)))
        {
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
        let entered = place.within(inner)?;
        // The clip is in the parent's coordinates and narrows the one in effect.
        let clip = match clip {
            Some([min, max]) => place.clip.intersect(Rect::from_points(
                &[*min, [max[0], min[1]], *max, [min[0], max[1]]].map(|p| place.map.apply(p)),
            )),
            None => place.clip,
        };
        clip.is_positive().then_some(Place { clip, ..entered })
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

#[cfg(test)]
mod tests {
    use egui::{Pos2, Rect, vec2};

    use super::{Affine, Place};

    /// Eighth review: the host zooms a canvas up to 200 times, so at the right end of a 600-point
    /// panel the map's offset passed the fixed limit and every group vanished.
    #[test]
    fn a_group_shows_at_either_end_of_the_deepest_zoom() {
        // A zoomable canvas has no view box: 0 … 1 spans the zoomed content, 200 panels wide.
        let panel = Rect::from_min_size(Pos2::ZERO, vec2(600.0, 200.0));
        let width = panel.width() * 200.0;
        for left in [panel.left(), panel.right() - width] {
            let content = Rect::from_min_size(Pos2::new(left, 0.0), vec2(width, 200.0));
            let place = Place::canvas(Affine::fit(content, None), panel, None);
            assert!(
                place.within(Affine::translation(0.01, 0.0)).is_some(),
                "a group with the content at {left}"
            );
        }
        // The device's own runaway transforms still draw nothing.
        let place = Place::canvas(Affine::fit(panel, None), panel, None);
        assert!(place.within(Affine::translation(1.0e4, 0.0)).is_none());
        assert!(
            place
                .within(Affine::scaling([0.0, 0.0], 1.0e4, 1.0))
                .is_none()
        );
    }
}
