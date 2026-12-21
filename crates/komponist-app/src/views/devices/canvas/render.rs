//! Paints a display list's shapes: paths, rectangles, ellipses and text in token colours, with
//! dashed outlines and the opacity and clip of their groups.

use egui::epaint::RectShape;
use egui::{Align2, Color32, Painter, Pos2, Rect, Shape as EguiShape, Stroke, StrokeKind};
use komponist_plugin_contract::device_canvas::{
    Alignment, INK, Paint, Shape, Style, Text, TextStyle,
};
use komponist_tokens::egui_support::color32;
use komponist_tokens::typography;
use komponist_ui::fonts;

use super::geometry::{self, Affine};
use super::traversal::{Place, Scene};

/// The most dashes the host draws for one dashed outline.
const MAX_DASHES: usize = 2048;

impl Scene<'_> {
    fn colour(&self, paint: &Paint, opacity: f32) -> Color32 {
        let ink = color32(self.palette.base);
        let base = if paint.role == INK {
            ink
        } else {
            komponist_tokens::color::by_name(&paint.role).map_or(Color32::TRANSPARENT, color32)
        };
        let toward = match paint.toward.as_deref() {
            None | Some(INK) => ink,
            Some(role) => komponist_tokens::color::by_name(role).map_or(ink, color32),
        };
        let mixed = if paint.mix > 0.0 {
            base.lerp_to_gamma(toward, paint.mix)
        } else {
            base
        };
        mixed.gamma_multiply((self.value(&paint.opacity) * opacity).clamp(0.0, 1.0))
    }

    fn stroke(&self, style: &Style, opacity: f32) -> Stroke {
        style.stroke.as_ref().map_or(Stroke::NONE, |paint| {
            let width = if style.width > 0.0 {
                style.width
            } else {
                self.pixel
            };
            Stroke::new(width, self.colour(paint, opacity))
        })
    }

    pub(super) fn paint(&self, painter: &Painter, shape: &Shape, place: Place, opacity: f32) {
        let map = place.map;
        match shape {
            Shape::Path {
                points,
                closed,
                style,
            } => {
                let points: Vec<Pos2> = points.iter().map(|&point| map.apply(point)).collect();
                if *closed {
                    self.polygon(painter, map, points, style, opacity);
                } else {
                    self.outline(painter, map, points, false, style, opacity);
                }
            }
            Shape::Rectangle {
                min,
                max,
                radius,
                style,
            } => {
                if map.axis_scale().is_some() && style.dash.is_none() {
                    let fill = style
                        .fill
                        .as_ref()
                        .map_or(Color32::TRANSPARENT, |paint| self.colour(paint, opacity));
                    painter.add(RectShape::new(
                        Rect::from_two_pos(map.apply(*min), map.apply(*max)),
                        radius * map.scale(),
                        fill,
                        self.stroke(style, opacity),
                        StrokeKind::Middle,
                    ));
                } else {
                    let outline = geometry::rounded_rectangle(*min, *max, *radius);
                    self.polygon(
                        painter,
                        map,
                        outline.into_iter().map(|p| map.apply(p)).collect(),
                        style,
                        opacity,
                    );
                }
            }
            Shape::Ellipse {
                center,
                radius,
                style,
            } => {
                if let Some([sx, sy]) = map.axis_scale().filter(|_| style.dash.is_none()) {
                    let (center, radius) = (
                        map.apply(*center),
                        egui::vec2(radius[0] * sx.abs(), radius[1] * sy.abs()),
                    );
                    if let Some(paint) = &style.fill {
                        painter.add(EguiShape::ellipse_filled(
                            center,
                            radius,
                            self.colour(paint, opacity),
                        ));
                    }
                    if style.stroke.is_some() {
                        painter.add(EguiShape::ellipse_stroke(
                            center,
                            radius,
                            self.stroke(style, opacity),
                        ));
                    }
                } else {
                    let outline = geometry::ellipse(*center, *radius);
                    self.polygon(
                        painter,
                        map,
                        outline.into_iter().map(|p| map.apply(p)).collect(),
                        style,
                        opacity,
                    );
                }
            }
            Shape::Text {
                at,
                text,
                alignment,
                style,
                paint,
            } => {
                // The device supplies the digits, the panel locale supplies percent spacing.
                let localized;
                let text = match text {
                    Text::Label(key) => (self.label)(key),
                    Text::Value(value) if value.ends_with('%') => {
                        localized =
                            format!("{}{}", value[..value.len() - 1].trim_end(), self.percent);
                        Some(localized.as_str())
                    }
                    Text::Value(value) => Some(value.as_str()),
                };
                if let Some(text) = text {
                    painter.text(
                        map.apply(*at),
                        match alignment {
                            Alignment::Left => Align2::LEFT_CENTER,
                            Alignment::Center => Align2::CENTER_CENTER,
                            Alignment::Right => Align2::RIGHT_CENTER,
                        },
                        text,
                        fonts::font_id(type_style(*style)),
                        self.colour(paint, opacity),
                    );
                }
            }
            Shape::Group {
                opacity: group,
                clip,
                children,
                ..
            } => {
                if let Some(inner) = self.enter(shape, place) {
                    let opacity = opacity * self.value(group).clamp(0.0, 1.0);
                    let clipped = clip.map(|_| painter.with_clip_rect(inner.clip));
                    let painter = clipped.as_ref().unwrap_or(painter);
                    for child in children {
                        self.paint(painter, child, inner, opacity);
                    }
                }
            }
            Shape::Target { .. } => {}
        }
    }

    fn polygon(
        &self,
        painter: &Painter,
        map: Affine,
        points: Vec<Pos2>,
        style: &Style,
        opacity: f32,
    ) {
        let stroke = self.stroke(style, opacity);
        if let Some(paint) = &style.fill {
            let fill = self.colour(paint, opacity);
            if geometry::convex(&points) {
                painter.add(EguiShape::convex_polygon(
                    points.clone(),
                    fill,
                    Stroke::NONE,
                ));
            } else {
                painter.add(geometry::fill_mesh(&points, fill));
            }
        }
        if stroke != Stroke::NONE {
            self.outline(painter, map, points, true, style, opacity);
        }
    }

    /// The stroke of an outline, dashed when the style says so.
    fn outline(
        &self,
        painter: &Painter,
        map: Affine,
        mut points: Vec<Pos2>,
        closed: bool,
        style: &Style,
        opacity: f32,
    ) {
        let stroke = self.stroke(style, opacity);
        match style.dash {
            Some([dash, gap]) => {
                if closed && let Some(&first) = points.first() {
                    points.push(first);
                }
                // A device's list must not make the host draw without bound: dashes keep at
                // least a point, and an outline that would need too many is drawn solid.
                let scale = map.scale();
                let [dash, gap] = [dash, gap].map(|length| (length * scale).max(1.0));
                let length: f32 = points
                    .windows(2)
                    .map(|pair| pair[0].distance(pair[1]))
                    .sum();
                if length / (dash + gap) <= MAX_DASHES as f32 {
                    painter.extend(EguiShape::dashed_line(&points, stroke, dash, gap));
                } else {
                    painter.add(EguiShape::line(points, stroke));
                }
            }
            None if closed => {
                painter.add(EguiShape::closed_line(points, stroke));
            }
            None => {
                painter.add(EguiShape::line(points, stroke));
            }
        }
    }
}

fn type_style(style: TextStyle) -> &'static typography::TypeStyle {
    match style {
        TextStyle::Label => &typography::LABEL,
        TextStyle::Ui => &typography::UI,
        TextStyle::Small => &typography::SMALL,
        TextStyle::ValueXs => &typography::VALUE_XS,
        TextStyle::ValueXxs => &typography::VALUE_XXS,
        TextStyle::GraphTitle => &typography::GRAPH_TITLE,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_type_style_has_a_token() {
        for style in [
            TextStyle::Label,
            TextStyle::Ui,
            TextStyle::Small,
            TextStyle::ValueXs,
            TextStyle::ValueXxs,
            TextStyle::GraphTitle,
        ] {
            assert!(type_style(style).size > 0.0);
        }
    }
}
