//! An anchored menu with the shared floating-element dismissal behavior.

use egui::{
    Align, Align2, Area, AreaState, Frame, Id, Key, Modifiers, Order, Pos2, Rect, Response, Role,
    Ui, UiKind,
};
use komponist_tokens::space;

use super::{floating, menu_frame, pressed_outside};

/// Render an open floating menu, aligning its edge with the trigger.
pub fn popover<T>(
    anchor: &Response,
    id: Id,
    name: &str,
    align: Align,
    contents: impl FnOnce(&mut Ui) -> T,
) -> Option<T> {
    Popover::new(anchor, id, name)
        .aligned(align)
        .show(|ui, _| contents(ui))
}

/// An anchored menu or editor. Its caller owns the contents and when to open it.
pub struct Popover<'a> {
    trigger: &'a Response,
    rect: Rect,
    id: Id,
    name: &'a str,
    align: Align,
    gap: f32,
    overlay: bool,
    role: Role,
    height: Option<(f32, f32)>,
    frame: Frame,
    focus_on_outside: bool,
}

/// Escape discards the contents result. An outside press may finish an editor's own blur action.
pub enum Outcome<T> {
    Shown(T),
    Escape,
    Outside(T),
}

impl<'a> Popover<'a> {
    pub fn new(trigger: &'a Response, id: Id, name: &'a str) -> Self {
        Self {
            trigger,
            rect: trigger.rect,
            id,
            name,
            align: Align::Min,
            gap: space::SPACE_1,
            overlay: false,
            role: Role::Menu,
            height: None,
            frame: menu_frame(),
            focus_on_outside: true,
        }
    }

    pub fn aligned(mut self, align: Align) -> Self {
        self.align = align;
        self
    }

    /// Draw from the top of `rect`, for inline editors or replacement controls.
    pub fn overlay(mut self, rect: Rect) -> Self {
        self.rect = rect;
        self.overlay = true;
        self
    }

    pub fn gap(mut self, gap: f32) -> Self {
        self.gap = gap;
        self
    }

    pub fn role(mut self, role: Role) -> Self {
        self.role = role;
        self
    }

    /// Bound scrollable contents before the first frame so placement can use their preferred size.
    pub fn max_height(mut self, height: f32, window_margin: f32) -> Self {
        self.height = Some((height, window_margin));
        self
    }

    pub fn frame(mut self, frame: Frame) -> Self {
        self.frame = frame;
        self
    }

    pub fn focus_on_outside(mut self, focus: bool) -> Self {
        self.focus_on_outside = focus;
        self
    }

    /// Returns the contents while open. Escape and outside presses dismiss the popover.
    pub fn show<T>(self, contents: impl FnOnce(&mut Ui, f32) -> T) -> Option<T> {
        match self.show_with_dismissal(contents) {
            Outcome::Shown(value) => Some(value),
            Outcome::Escape | Outcome::Outside(_) => None,
        }
    }

    pub fn show_with_dismissal<T>(self, contents: impl FnOnce(&mut Ui, f32) -> T) -> Outcome<T> {
        let ctx = &self.trigger.ctx;
        let escape = || ctx.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape));
        let child_was_open = floating::has_child(ctx, self.id);
        if !child_was_open && escape() {
            floating::close(ctx, self.id);
            self.trigger.request_focus();
            return Outcome::Escape;
        }

        floating::mark_shown(ctx, self.id);
        let (pos, pivot, height) = self.placement();
        let area = Area::new(self.id)
            .order(Order::Foreground)
            .kind(UiKind::Popup)
            .pivot(pivot)
            .fixed_pos(pos)
            .constrain(true)
            .accessibility_parent(self.trigger.id)
            .accessible_name(self.name)
            .role(self.role)
            .show(ctx, |ui| {
                self.frame.show(ui, |ui| contents(ui, height)).inner
            });

        let child_was_pruned = floating::prune_unshown_child(ctx, self.id);
        if child_was_pruned && escape() {
            floating::close(ctx, self.id);
            self.trigger.request_focus();
            return Outcome::Escape;
        }
        if (!child_was_open || child_was_pruned)
            && !floating::has_child(ctx, self.id)
            && pressed_outside(ctx, &[area.response.rect, self.rect])
        {
            floating::close(ctx, self.id);
            if self.focus_on_outside {
                self.trigger.request_focus();
            }
            Outcome::Outside(area.inner)
        } else {
            Outcome::Shown(area.inner)
        }
    }

    fn placement(&self) -> (Pos2, Align2, f32) {
        let ctx = &self.trigger.ctx;
        let (requested, margin) = self.height.unwrap_or((f32::INFINITY, 0.0));
        let window = ctx.content_rect().shrink(margin);
        let x = self
            .align
            .to_factor()
            .mul_add(self.rect.width(), self.rect.left());
        if self.overlay {
            return (
                egui::pos2(x, self.rect.top()),
                Align2::new(self.align, Align::Min),
                requested.min(window.height()).max(0.0),
            );
        }
        let height = self.height.map_or_else(
            || {
                AreaState::load(ctx, self.id)
                    .and_then(|state| state.size)
                    .map_or(0.0, |s| s.y)
            },
            |(height, _)| height,
        );
        let below = window.bottom() - self.rect.bottom() - self.gap;
        let above = self.rect.top() - self.gap - window.top();
        let (y, vertical, room) = if height > below && above > below {
            (self.rect.top() - self.gap, Align::Max, above)
        } else {
            (self.rect.bottom() + self.gap, Align::Min, below)
        };
        (
            egui::pos2(x, y),
            Align2::new(self.align, vertical),
            requested.min(room).max(0.0),
        )
    }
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
    #[test]
    fn a_removed_child_does_not_block_dismissal_of_its_parent() {
        let ctx = Context::default();
        let parent = Id::unique("remaining-popover-test-parent");
        let child = Id::unique("remaining-popover-test-child");
        let anchor_rect = Rect::from_min_size(pos2(32.0, 32.0), vec2(80.0, 24.0));
        floating::open(&ctx, parent);
        let frame = |events, render_child, expected_open| {
            ctx.run_ui(input(events), |ui| {
                let anchor = ui.interact(anchor_rect, parent.with("anchor"), Sense::click());
                let rendered = popover(&anchor, parent, "Parent", Align::Min, |ui| {
                    if render_child {
                        let trigger = ui.button("Show child");
                        floating::open_in(ui, child);
                        popover(&trigger, child, "Child", Align::Min, |ui| {
                            ui.label("A row");
                        });
                    }
                });
                assert_eq!(rendered.is_some(), expected_open);
            })
            .textures_delta
            .clear();
        };
        frame(vec![], true, true);
        assert!(floating::is_open(&ctx, child));
        frame(
            vec![Event::Key {
                key: Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }],
            false,
            false,
        );
        assert!(floating::current(&ctx).is_none());
    }
}
