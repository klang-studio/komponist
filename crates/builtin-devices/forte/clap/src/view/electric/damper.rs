//! The damper: stem, felt holder and felt, dropping away from the tine or reed as it opens.

use komponist_device_sdk::display::{Group, Painter};
use komponist_forte::motion::channel;

use super::super::{Values, active, draw_part_states, fill_and_stroke, live, part_fill, role};
use super::{Geometry, attached, rect};

pub(super) fn draw_damper(painter: &mut Painter, g: &Geometry, values: &Values<'_>) {
    let Geometry {
        damper,
        drop,
        stem_end,
        damper_half_width,
        felt,
        damper_left,
        damper_right,
        ..
    } = *g;
    let marks = (10.0 * values.get("noise")).round() as usize;
    painter.group(
        Group::default().translate(0.0, live(channel::DAMPER, [0.0, drop])),
        |p| {
            draw_part_states(p, 2, |p, on| {
                attached(
                    p,
                    vec![
                        [219.0, damper + 11.0],
                        [219.0, stem_end],
                        [229.0, stem_end],
                        [229.0, damper + 11.0],
                    ],
                    part_fill(on),
                    active(on),
                );
                p.polygon(
                    vec![
                        [damper_left - 6.0, damper + 11.0],
                        [damper_left, damper + felt],
                        [damper_right, damper + felt],
                        [damper_right + 6.0, damper + 11.0],
                    ],
                    fill_and_stroke(part_fill(on), active(on), 0.0),
                );
                let pad = if on {
                    role("surface.3").mix(1.0 - 0.88 * 0.28)
                } else {
                    role("surface.3").blend("text.2", 0.72)
                };
                rect(
                    p,
                    [damper_left, damper, damper_half_width * 2.0, felt],
                    0.0,
                    fill_and_stroke(pad, active(on), 0.0),
                );
                // The noise marks on the felt.
                for i in 0..marks {
                    let mx =
                        damper_left + damper_half_width * 2.0 * (i as f32 + 0.5) / marks as f32;
                    p.line(
                        [mx + 0.5, damper + 0.5],
                        [mx - 0.5, damper + felt - 0.5],
                        part_fill(on),
                        0.0,
                    );
                }
            });
        },
    );
}
