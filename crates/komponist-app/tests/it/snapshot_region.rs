//! Compare part of a settled app frame. Choose a stable parent when relative placement matters.
//! Resolve all targets and apply masks before capturing the frame.

use egui::Rect;
use egui_kittest::{Harness, SnapshotOptions, SnapshotResult, try_image_snapshot_options};
use image::RgbaImage;
use komponist_app::App;

/// Include the entire shadow, including its offset, on any side of the surface.
fn margin(shadow: &komponist_tokens::BoxShadow) -> f32 {
    shadow.blur + shadow.spread + shadow.offset[0].abs().max(shadow.offset[1].abs())
}

/// A moving crop would hide a misplaced dialog. Check centering to one physical pixel.
pub fn dialog_snapshot<S>(h: &mut Harness<'_, S>, name: &str) -> SnapshotResult {
    let dialog = h.ctx.memory(|m| {
        let layer = m.top_modal_layer().expect("expected an open dialog");
        assert!(m.areas().visible_last_frame(&layer));
        m.area_rect(layer.id).expect("dialog bounds")
    });
    let offset = (dialog.center() - h.ctx.content_rect().center()) * h.output().pixels_per_point;
    assert!(
        offset.abs().max_elem() <= 1.0,
        "{name}: dialog offset {offset:?}"
    );
    Frame::capture(h).compare(name, dialog, margin(&komponist_tokens::shadow::DIALOG))
}

/// Preserve the anchor and every open panel, including cascading submenus.
pub fn popup_snapshot<S>(h: &mut Harness<'_, S>, name: &str, trigger: Rect) -> SnapshotResult {
    let panels = h.ctx.memory(|m| {
        m.layer_ids()
            .filter(|layer| {
                layer.order == egui::Order::Foreground && m.areas().visible_last_frame(layer)
            })
            .map(|layer| m.area_rect(layer.id).expect("popup bounds"))
            .collect::<Vec<_>>()
    });
    let bounds = popup_bounds(name, trigger, &panels);
    Frame::capture(h).compare(name, bounds, margin(&komponist_tokens::shadow::FLOAT))
}

fn popup_bounds(name: &str, trigger: Rect, panels: &[Rect]) -> Rect {
    assert!(
        trigger.is_positive() && trigger.is_finite(),
        "{name}: invalid trigger"
    );
    assert!(!panels.is_empty(), "{name}: expected an open popup");
    // Layer order follows focus. A submenu can precede its parent.
    let mut regions = Vec::from([trigger]);
    regions.extend_from_slice(panels);
    for i in 1..regions.len() {
        let (attached, pending) = regions.split_at_mut(i);
        let index = pending
            .iter()
            .position(|panel| {
                let near = panel.expand(komponist_tokens::space::SPACE_2);
                attached.iter().any(|parent| near.intersects(*parent))
            })
            .unwrap_or_else(|| panic!("{name}: detached panels {pending:?} from {attached:?}"));
        pending.swap(0, index);
        assert!(pending[0].is_finite() && pending[0].is_positive());
    }
    regions.into_iter().fold(Rect::NOTHING, Rect::union)
}

/// Include the shared toolbar and all lanes, even when the editor is maximized.
pub fn dock_snapshot(h: &mut Harness<'_, App>, name: &str) -> SnapshotResult {
    let layout = komponist_app::layout::compute(h.ctx.content_rect(), &h.state().ui().layout);
    assert!(layout.dock.bottom() <= layout.status.top());
    if let Some(arrangement) = layout.arrangement {
        assert!(arrangement.bottom() <= layout.dock.top());
    }
    Frame::capture(h).compare(name, layout.dock, 0.0)
}

/// Keep the pixels, scale and comparison settings together for all regions of the same pass.
pub struct Frame {
    image: RgbaImage,
    scale: f32,
    options: SnapshotOptions,
}

impl Frame {
    pub fn capture<S>(h: &mut Harness<'_, S>) -> Self {
        // A direct render bypasses the accessibility check in Harness::try_snapshot.
        h.check_accessibility();
        Self {
            image: h.render().expect("render snapshot frame"),
            scale: h.output().pixels_per_point,
            options: h.options().clone(),
        }
    }

    pub fn compare(&self, name: &str, target: Rect, padding: f32) -> SnapshotResult {
        let crop = self.crop(name, target, padding);
        try_image_snapshot_options(&crop, name, &self.options)
    }

    pub(crate) fn crop(&self, name: &str, target: Rect, padding: f32) -> RgbaImage {
        let (w, h) = self.image.dimensions();
        let scale = self.scale;
        let bounds = Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(w as f32, h as f32));
        let pixels = target * scale;
        assert!(
            scale.is_finite()
                && scale > 0.0
                && padding.is_finite()
                && padding >= 0.0
                && pixels.is_finite()
                && pixels.is_positive()
                && bounds.contains_rect(pixels),
            "{name}: invalid target {target:?} with padding {padding} at {scale}x in {w}x{h}"
        );
        // Only the optional margin may extend past the viewport. Include partial edge pixels.
        let area = pixels.expand(padding * scale).intersect(bounds);
        let x = area.left().floor() as u32;
        let y = area.top().floor() as u32;
        let width = area.right().ceil() as u32 - x;
        let height = area.bottom().ceil() as u32 - y;
        image::imageops::crop_imm(&self.image, x, y, width, height).to_image()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{pos2, vec2};

    #[test]
    fn popup_region_requires_an_attached_menu_and_includes_its_submenu() {
        let trigger = Rect::from_min_size(pos2(10.0, 10.0), vec2(20.0, 10.0));
        let menu = Rect::from_min_size(pos2(10.0, 22.0), vec2(30.0, 40.0));
        let sub = menu.translate(vec2(32.0, 10.0));
        assert_eq!(
            popup_bounds("chain", trigger, &[menu, sub]),
            trigger.union(menu).union(sub)
        );
        assert_eq!(
            popup_bounds("focused", trigger, &[sub, menu]),
            trigger.union(menu).union(sub)
        );
        for panels in [&[][..], &[sub][..]] {
            assert!(std::panic::catch_unwind(|| popup_bounds("invalid", trigger, panels)).is_err());
        }
    }

    fn frame(scale: f32) -> Frame {
        Frame {
            image: RgbaImage::from_fn(20, 20, |x, y| image::Rgba([x as u8, y as u8, 0, 255])),
            scale,
            options: SnapshotOptions::new(),
        }
    }

    #[test]
    fn rounds_outward_at_the_rendered_scale_and_clips_only_padding() {
        let target = Rect::from_min_max(pos2(1.0, 2.0), pos2(5.0, 5.0));
        for (scale, size, first) in [
            (1.0, (4, 3), [1, 2]),
            (1.5, (7, 5), [1, 3]),
            (2.0, (8, 6), [2, 4]),
        ] {
            let crop = frame(scale).crop("scale", target, 0.0);
            assert_eq!(crop.dimensions(), size);
            assert_eq!(crop.get_pixel(0, 0).0[..2], first);
        }
        assert_eq!(frame(2.0).crop("edge", target, 2.0).dimensions(), (14, 14));
    }

    #[test]
    fn rejects_empty_nonfinite_and_clipped_targets() {
        let f = frame(2.0);
        for target in [
            Rect::ZERO,
            Rect::NAN,
            Rect::from_min_size(pos2(-0.1, 0.0), vec2(1.0, 1.0)),
            Rect::from_min_size(pos2(9.0, 9.0), vec2(1.1, 1.0)),
        ] {
            assert!(std::panic::catch_unwind(|| f.crop("invalid", target, 0.0)).is_err());
        }
    }

    #[test]
    fn masks_affect_only_intersecting_regions_of_the_same_frame() {
        let mut h = komponist_ui::snapshot::harness(Some(vec2(80.0, 40.0)), 2.0, |_| {});
        let left = Rect::from_min_size(pos2(5.0, 5.0), vec2(20.0, 20.0));
        let right = left.translate(vec2(40.0, 0.0));
        let before = Frame::capture(&mut h);
        h.mask(left);
        let after = Frame::capture(&mut h);
        assert_ne!(
            before.crop("left", left, 0.0),
            after.crop("left", left, 0.0)
        );
        assert_eq!(
            before.crop("right", right, 0.0),
            after.crop("right", right, 0.0)
        );
    }
}
