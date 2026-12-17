//! The electric action of the Tine and Reed models (Forte mechanism proposal, internal notes):
//! hammer, tine or reed, damper and pickup, each part a target that selects it, and the pickup
//! a handle that moves it.

mod controls;
mod damper;
mod geometry;
mod hammer;
mod pickup;
mod resonator;

use komponist_device_sdk::display::{Paint, Painter, Point, Style};

use super::Values;
use geometry::Geometry;

/// Draws the action back to front: leader pins, mount, tine or reed, hammer, damper, the part
/// labels and the pickup on top.
pub(super) fn paint(painter: &mut Painter, values: &Values<'_>) {
    let geometry = Geometry::from_values(values);
    controls::draw_leaders(painter, &geometry);
    resonator::draw_mount(painter);
    if !geometry.reed {
        resonator::draw_tine_bar(painter);
    }
    resonator::draw_resonance(painter, &geometry, values);
    resonator::draw_resonator(painter, &geometry, values);
    hammer::draw_hammer(painter, &geometry, values);
    hammer::draw_velocity_cue(painter, &geometry, values);
    damper::draw_damper(painter, &geometry, values);
    if geometry.reed {
        pickup::draw_reed_frame(painter, &geometry);
    }
    controls::draw_part_selectors(painter, &geometry);
    pickup::draw_pickup(painter, &geometry, values);
}

/// A filled outline whose last edge it shares with a neighbour: filled, outlined open.
fn attached(painter: &mut Painter, points: Vec<Point>, fill: Paint, stroke: Paint) {
    painter.polygon(points.clone(), Style::fill(fill));
    painter.path(points, stroke, 0.0);
}

fn rect(painter: &mut Painter, [x, y, w, h]: [f32; 4], radius: f32, style: Style) {
    painter.rectangle([x, y], [x + w, y + h], radius, style);
}
