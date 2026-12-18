//! Compare part of a settled app frame. Choose a stable parent when relative placement matters.
//! Resolve all targets and apply masks before capturing the frame.

use egui::Rect;
use egui_kittest::{Harness, SnapshotOptions, SnapshotResult, try_image_snapshot_options};
use image::RgbaImage;
use komponist_app::App;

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
