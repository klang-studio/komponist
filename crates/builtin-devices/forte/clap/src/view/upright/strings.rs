//! The strings: one in the wound bass, two in the tenor and three above.

use komponist_device_sdk::display::{Group, Painter};
use komponist_forte::motion::channel;

use super::super::metrics::upright as m;
use super::super::{Values, active, draw_part_states, fill_and_stroke, live, role};
use super::Materials;

/// The `bass` channel counts the strings the last key lacks. Each string swings about its
/// middle.
pub(super) fn draw_strings(painter: &mut Painter, values: &Values<'_>) {
    let spread = values.get("spread");
    for s in 0..3 {
        let x = 295.0 + s as f32 * (3.0 + 3.0 * spread);
        let swing = (m::STRING_SWING * (s as f32 * 0.5).cos() / 61.0)
            .atan()
            .to_degrees();
        let looks: &[(bool, [f32; 2])] = match s {
            0 => &[(false, [3.0, 1.0]), (true, [-3.0, -1.0])],
            1 => &[(false, [3.0, 1.0])],
            _ => &[(false, [1.0, -1.0])],
        };
        for &(bass, shown) in looks {
            painter.group(Group::default().opacity(live(channel::BASS, shown)), |p| {
                draw_part_states(p, 1, |p, on| draw_string(p, x, swing, bass, on));
            });
        }
    }
}

/// One string at `x`: the wound bass string or a plain one, in two halves that swing apart.
fn draw_string(p: &mut Painter, x: f32, swing: f32, bass: bool, on: bool) {
    let colour = if bass { Materials::grain() } else { active(on) };
    let width = if bass { 2.8 } else { 1.35 };
    p.group(
        Group::default().rotate([x, 12.0], live(channel::SWING, [0.0, -swing])),
        |p| p.line([x, 12.0], [x, 73.0], colour.clone(), width),
    );
    p.group(
        Group::default().rotate([x, 134.0], live(channel::SWING, [0.0, swing])),
        |p| p.line([x, 73.0], [x, 134.0], colour.clone(), width),
    );
    p.line([x, 134.0], [x + 10.0, 154.0], colour.clone(), width);
    p.circle(
        [x, 11.0],
        2.4,
        fill_and_stroke(role("well.default"), active(on), 0.0),
    );
    p.circle(
        [x + 10.0, 155.0],
        2.0,
        fill_and_stroke(role("well.default"), active(on), 0.0),
    );
}
