//! Wheel routing shared by the timeline editors and sample waveform.

use egui::{Id, Rect, Ui, Vec2};

/// Wheel or pinch input over a timeline. A zoom takes priority over a simultaneous pan.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Wheel {
    /// A scale factor and the pointer x in screen points.
    Zoom { x: f32, factor: f32 },
    /// A scroll delta in points, with egui's modifiers already applied.
    Pan(Vec2),
}

impl Wheel {
    /// Keeps surrounding scroll views from handling an input that this timeline used.
    pub fn consume(self, ui: &Ui) {
        ui.input_mut(|input| input.smooth_scroll_delta = Vec2::ZERO);
        let pass = ui.ctx().cumulative_pass_nr();
        let id = consumed_id(ui);
        ui.data_mut(|data| data.insert_temp(id, pass));
    }
}

/// Reads input without claiming it. The caller consumes it after choosing to handle it.
/// This lets a waveform at its pan limit leave the wheel to the containing device chain.
pub fn wheel(ui: &Ui, hit: Rect) -> Option<Wheel> {
    if !ui.rect_contains_pointer(hit) {
        return None;
    }
    let pass = ui.ctx().cumulative_pass_nr();
    let id = consumed_id(ui);
    if ui.data(|data| data.get_temp(id)) == Some(pass) {
        return None;
    }
    ui.input(|input| {
        let factor = input.zoom_delta();
        if factor.is_finite() && factor > 0.0 && factor != 1.0 {
            input.pointer.hover_pos().map(|pointer| Wheel::Zoom {
                x: pointer.x,
                factor,
            })
        } else {
            let delta = input.smooth_scroll_delta;
            (delta != Vec2::ZERO).then_some(Wheel::Pan(delta))
        }
    })
}

fn consumed_id(ui: &Ui) -> Id {
    Id::unique("komponist_ui::timeline::wheel").with(ui.ctx().viewport_id())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::timeline::TimeAxis;
    use egui::{Context, Event, Modifiers, MouseWheelUnit, RawInput, pos2, vec2};
    use komponist_model::Meter;

    #[test]
    fn zoom_keeps_a_fractional_tick_fixed_with_nonzero_origin() {
        let old = TimeAxis::per_bar(-198.5, 150.0, Meter::FOUR_FOUR);
        let pointer = 37.25;
        let tick = old.tick_at(pointer);
        let next = old.zoom_around(pointer, old.px_per_tick * 1.8);
        assert!((next.tick_at(pointer) - tick).abs() < 0.001);
        assert_eq!(next.zoom_around(pointer, next.px_per_tick), next);
    }

    #[test]
    fn wheel_can_be_probed_then_consumed_and_respects_the_hit_area() {
        let ctx = Context::default();
        let hit = Rect::from_min_size(pos2(10.0, 10.0), vec2(100.0, 100.0));
        let pointer = pos2(52.0, 60.0);
        for expected_zoom in [true, false] {
            let event = if expected_zoom {
                Event::Zoom(1.5)
            } else {
                Event::MouseWheel {
                    unit: MouseWheelUnit::Point,
                    delta: vec2(9.0, -13.0),
                    modifiers: Modifiers::NONE,
                    phase: egui::TouchPhase::Move,
                    source: egui::MouseWheelSource::Wheel,
                }
            };
            ctx.run_ui(
                RawInput {
                    events: vec![Event::PointerMoved(pointer), event],
                    ..Default::default()
                },
                |ui| {
                    assert!(
                        wheel(ui, Rect::from_min_size(pos2(120.0, 10.0), vec2(50.0, 50.0)))
                            .is_none()
                    );
                    let input = wheel(ui, hit).unwrap();
                    if expected_zoom {
                        assert_eq!(
                            input,
                            Wheel::Zoom {
                                x: pointer.x,
                                factor: 1.5
                            }
                        );
                    } else {
                        assert!(
                            matches!(input, Wheel::Pan(delta) if delta.x > 0.0 && delta.y < 0.0)
                        );
                    }
                    assert_eq!(wheel(ui, hit), Some(input));
                    input.consume(ui);
                    assert!(wheel(ui, hit).is_none());
                    assert_eq!(ui.input(|input| input.smooth_scroll_delta), Vec2::ZERO);
                },
            )
            .textures_delta
            .clear();
        }
    }
}
