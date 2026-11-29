use egui::Rect;
use komponist_ui::timeline::{TimeAxis, Wheel};

/// Visible horizontal range of a plot, in the plot's source coordinates.
#[derive(Clone, Default)]
pub(super) struct Viewport {
    pub start: f64,
    pub end: f64,
}

impl Viewport {
    pub fn fit(length: f64) -> Self {
        Self {
            start: 0.0,
            end: length,
        }
    }

    pub fn width(&self) -> f64 {
        self.end - self.start
    }

    pub fn centre(&self) -> f64 {
        (self.start + self.end) * 0.5
    }

    pub fn contains(&self, position: f64) -> bool {
        (self.start..=self.end).contains(&position)
    }

    pub fn set(&mut self, centre: f64, width: f64, length: f64, min_width: f64) {
        self.set_anchored(centre, 0.5, width, length, min_width);
    }

    fn set_anchored(
        &mut self,
        anchor: f64,
        fraction: f64,
        width: f64,
        length: f64,
        min_width: f64,
    ) {
        let width = width.clamp(min_width.min(length), length);
        self.start = (anchor - width * fraction).clamp(0.0, length - width);
        self.end = self.start + width;
    }

    /// Zoom around the pointer or pan horizontally with either wheel axis.
    pub fn wheel(&self, input: Wheel, plot: Rect, length: f64, min_width: f64) -> Option<Self> {
        let width = self.width();
        if width <= 0.0 || plot.width() <= 0.0 {
            return None;
        }
        let mut next = self.clone();
        match input {
            Wheel::Zoom { x, factor } => {
                let x = x.clamp(plot.left(), plot.right());
                let next_width = (width / f64::from(factor)).clamp(min_width.min(length), length);
                // Use the visible range as one axis unit. The absolute source start stays in f64.
                let axis = TimeAxis {
                    x0: plot.left(),
                    px_per_tick: plot.width(),
                };
                let scale = plot.width() * (width / next_width) as f32;
                let shift = axis.zoom_around(x, scale).tick_at(plot.left()) * width;
                next.set_anchored(self.start + shift, 0.0, next_width, length, min_width);
                Some(next)
            }
            Wheel::Pan(delta) => {
                let pixels = delta.x + delta.y;
                if (pixels > 0.0 && self.start > 0.0) || (pixels < 0.0 && self.end < length) {
                    let shift = f64::from(pixels / plot.width()) * width;
                    next.set(self.centre() - shift, width, length, min_width);
                    return (next.start != self.start).then_some(next);
                }
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::metrics::WAVEFORM_MIN_ZOOM;
    use super::*;

    #[test]
    fn waveform_zoom_keeps_a_sample_in_view_and_pans_to_both_ends() {
        let mut view = Viewport::fit(10.0);
        view.set(5.0, 2.0, 10.0, WAVEFORM_MIN_ZOOM);
        assert_eq!((view.start, view.end), (4.0, 6.0));
        view.set(0.0, view.width(), 10.0, WAVEFORM_MIN_ZOOM);
        assert_eq!((view.start, view.end), (0.0, 2.0));
        view.set(10.0, view.width(), 10.0, WAVEFORM_MIN_ZOOM);
        assert_eq!((view.start, view.end), (8.0, 10.0));
        view.set(10.0, 0.0, 10.0, WAVEFORM_MIN_ZOOM);
        assert!(view.width() > 0.0 && view.end == 10.0);
    }
}
