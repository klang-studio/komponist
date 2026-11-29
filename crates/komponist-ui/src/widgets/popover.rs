//! An anchored menu with the shared floating-element dismissal behavior.

use egui::{
    Align, Align2, Area, AreaState, Id, Key, Modifiers, Order, Pos2, Rect, Response, Ui, UiKind,
};
use komponist_tokens::space;

use super::{floating, menu_frame, pressed_outside};

/// Render an open floating menu, aligning its edge with the trigger.
/// Align::Min aligns left edges and Align::Max aligns right edges. Returns None and focuses
/// the trigger on dismissal. Callers decide whether picking a row should close the menu.
pub fn popover<T>(
    anchor: &Response,
    id: Id,
    name: &str,
    align: Align,
    contents: impl FnOnce(&mut Ui) -> T,
) -> Option<T> {
    let ctx = &anchor.ctx;
    if !ctx.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape)) {
        let height = AreaState::load(ctx, id)
            .and_then(|state| state.size)
            .map_or(0.0, |s| s.y);
        let (pos, pivot) = placement(anchor.rect, ctx.content_rect(), height, align);
        let area = Area::new(id)
            .order(Order::Foreground)
            .kind(UiKind::Menu)
            .pivot(pivot)
            .fixed_pos(pos)
            .constrain(true)
            .accessibility_parent(anchor.id)
            .accessible_name(name)
            .show(ctx, |ui| menu_frame().show(ui, contents).inner);
        if !pressed_outside(ctx, &[area.response.rect, anchor.rect]) {
            return Some(area.inner);
        }
    }
    floating::close(ctx, id);
    anchor.request_focus();
    None
}

fn placement(anchor: Rect, screen: Rect, height: f32, align: Align) -> (Pos2, Align2) {
    let gap = space::SPACE_1;
    let below = screen.bottom() - anchor.bottom() - gap;
    let above = anchor.top() - gap - screen.top();
    let (y, vertical) = if height > below && above > below {
        (anchor.top() - gap, Align::Max)
    } else {
        (anchor.bottom() + gap, Align::Min)
    };
    let pivot = Align2::new(align, vertical);
    (
        egui::pos2(align.to_factor().mul_add(anchor.width(), anchor.left()), y),
        pivot,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Context, Event, PointerButton, RawInput, Sense, pos2, vec2};

    fn input(events: Vec<Event>) -> RawInput {
        RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(400.0, 300.0))),
            events,
            ..Default::default()
        }
    }

    #[test]
    fn visible_menu_aligns_with_the_anchor_above_or_below() {
        let ctx = Context::default();
        let id = Id::unique("komponist_ui::widgets::popover::test_menu");
        let top = Rect::from_min_size(pos2(150.0, 40.0), vec2(100.0, 20.0));
        let bottom = top.translate(vec2(0.0, 210.0));
        let gap = space::SPACE_1;
        floating::open(&ctx, id);
        for (trigger, align) in [(top, Align::Min), (bottom, Align::Max)] {
            for _ in 0..2 {
                ctx.run_ui(input(vec![]), |ui| {
                    let anchor = ui.interact(trigger, id.with("anchor"), Sense::click());
                    let _ = popover(&anchor, id, "Menu", align, |ui| {
                        ui.allocate_space(vec2(120.0, 72.0));
                    });
                })
                .textures_delta
                .clear();
            }
            let shown = AreaState::load(&ctx, id).unwrap().rect();
            let (actual, expected) = if align == Align::Min {
                (shown.left_top(), top.left_bottom() + vec2(0.0, gap))
            } else {
                (shown.right_bottom(), bottom.right_top() - vec2(0.0, gap))
            };
            assert!(
                actual.distance(expected) <= 1.0,
                "{shown:?} vs {expected:?}"
            );
        }
    }

    #[test]
    fn dismisses_with_escape_or_an_outside_press_and_restores_focus() {
        let ctx = Context::default();
        let id = Id::unique("komponist_ui::widgets::popover::test_menu");
        let anchor_rect = Rect::from_min_size(pos2(32.0, 32.0), vec2(80.0, 24.0));
        let click_at = |pos| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed: true,
            modifiers: Modifiers::NONE,
        };
        let key = |key| Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        let pass = |events, expected_dismissed: bool| {
            ctx.run_ui(input(events), |ui| {
                let anchor = ui.interact(anchor_rect, id.with("anchor"), Sense::click());
                if floating::is_open(&ctx, id) {
                    let picked = popover(&anchor, id, "Menu", Align::Min, |ui| {
                        ui.label("A row");
                        ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter))
                    });
                    assert_eq!(picked, (!expected_dismissed).then_some(false));
                    if expected_dismissed {
                        assert!(anchor.has_focus());
                    }
                }
            })
            .textures_delta
            .clear();
            assert_eq!(floating::is_open(&ctx, id), !expected_dismissed);
        };
        floating::open(&ctx, id);
        pass(vec![], false);
        pass(vec![click_at(anchor_rect.center())], false);
        pass(vec![click_at(pos2(300.0, 200.0))], true);
        floating::open(&ctx, id);
        pass(vec![key(Key::Enter), key(Key::Escape)], true);
    }
}
