//! Geometry of layout C. The sidebar rail always consumes width. On a compact window its content
//! overlays the centre instead of resizing it.

use egui::{Rect, pos2};
use komponist_tokens::size;

use crate::metrics::layout as m;
use crate::ui_state::{DockTab, Panel, PanelLayout, SidebarArea};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum SizeClass {
    Compact,
    Medium,
    #[default]
    Wide,
}

impl SizeClass {
    pub fn for_width(width: f32) -> Self {
        if width < m::MEDIUM_WIDTH {
            Self::Compact
        } else if width < m::WIDE_WIDTH {
            Self::Medium
        } else {
            Self::Wide
        }
    }

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn track_header_width(self) -> f32 {
        m::TRACK_HEADER_WIDTHS[self.index()]
    }

    pub fn mixer_strip_width(self) -> f32 {
        m::MIXER_STRIP_WIDTHS[self.index()]
    }

    pub fn sidebar(self, layout: &PanelLayout) -> Option<SidebarArea> {
        if self == Self::Compact {
            layout.overlay
        } else {
            layout.sidebar
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Edge {
    pub panel: Panel,
    pub grab: Rect,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Layout {
    pub transport: Rect,
    pub rail: Rect,
    pub sidebar: Option<(SidebarArea, Rect)>,
    pub arrangement: Option<Rect>,
    pub dock: Rect,
    pub status: Rect,
    pub edges: Vec<Edge>,
}

fn min_dock(tab: DockTab) -> f32 {
    if tab == DockTab::Devices {
        m::DEVICE_DOCK_MIN
    } else {
        size::dock::MIN
    }
}

pub fn clamp_dock(height: f32, window_height: f32, tab: DockTab) -> f32 {
    height
        .min(window_height * size::dock::MAX_VIEWPORT_HEIGHT_FRACTION)
        .max(min_dock(tab))
}

pub fn clamp_sidebar(width: f32) -> f32 {
    width.clamp(size::browser::MIN, size::browser::MAX)
}

pub fn compute(screen: Rect, layout: &PanelLayout) -> Layout {
    let class = SizeClass::for_width(screen.width());
    let sizes = layout.sizes[class.index()];
    let (x0, x1) = (screen.left(), screen.right());
    let transport = Rect::from_min_max(
        screen.min,
        pos2(x1, screen.top() + crate::metrics::transport::HEIGHT),
    );
    let status = Rect::from_min_max(pos2(x0, screen.bottom() - size::STATUSBAR), screen.max);
    let body = Rect::from_min_max(
        pos2(x0, transport.bottom() + m::GAP),
        pos2(x1, (status.top() - m::GAP).max(transport.bottom() + m::GAP)),
    );

    let rail = Rect::from_min_max(body.min, pos2((x0 + m::RAIL_WIDTH).min(x1), body.bottom()));
    let sidebar = class.sidebar(layout).map(|area| {
        let width = clamp_sidebar(sizes.sidebar.unwrap_or(m::SIDEBAR_WIDTHS[class.index()]));
        let rect = Rect::from_min_max(
            pos2(rail.right(), body.top()),
            pos2((x0 + width).clamp(rail.right(), x1), body.bottom()),
        );
        (area, rect)
    });
    let reserved_right = match sidebar {
        Some((_, rect)) if class != SizeClass::Compact => rect.right(),
        _ => rail.right(),
    };
    let center = Rect::from_min_max(
        pos2((reserved_right + m::GAP).min(x1), body.top()),
        body.max,
    );

    let dock_open = if layout.mixer_view {
        layout.mixer_overlay
    } else {
        layout.dock_open
    };
    let maximized = !layout.mixer_view && dock_open && layout.dock_maximized;
    let dock_height = match (dock_open, maximized) {
        (false, _) => size::dock::COLLAPSED,
        (_, true) => center.height(),
        (true, false) => clamp_dock(
            sizes.dock.unwrap_or(body.height() * m::DOCK_FRACTION),
            screen.height(),
            layout.dock_tab,
        ),
    };
    let dock = Rect::from_min_max(
        pos2(
            center.left(),
            center.bottom() - dock_height.min(center.height()),
        ),
        center.max,
    );
    let arrangement = if layout.mixer_view {
        Some(center)
    } else {
        (!maximized).then(|| {
            Rect::from_min_max(
                center.min,
                pos2(center.right(), (dock.top() - m::GAP).max(center.top())),
            )
        })
    };

    let mut edges = Vec::new();
    if let Some((area, rect)) = sidebar
        && class != SizeClass::Compact
    {
        let x = rect.right() + m::GAP / 2.0;
        edges.push(Edge {
            panel: area.panel(),
            grab: Rect::from_x_y_ranges(x - m::GRAB..=x + m::GRAB, body.y_range()),
        });
    }
    if dock_open && !maximized {
        let y = dock.top() - m::GAP / 2.0;
        edges.push(Edge {
            panel: Panel::Dock,
            grab: Rect::from_x_y_ranges(center.x_range(), y - m::GRAB..=y + m::GRAB),
        });
    }
    Layout {
        transport,
        rail,
        sidebar,
        arrangement,
        dock,
        status,
        edges,
    }
}

pub fn size_at(panel: Panel, pointer: egui::Pos2, screen: Rect, tab: DockTab) -> f32 {
    match panel {
        Panel::Dock => clamp_dock(
            screen.bottom() - size::STATUSBAR - m::GAP - pointer.y,
            screen.height(),
            tab,
        ),
        _ => clamp_sidebar(pointer.x - screen.left()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::vec2;

    fn screen(width: f32, height: f32) -> Rect {
        Rect::from_min_size(egui::Pos2::ZERO, vec2(width, height))
    }

    #[test]
    fn sidebar_widths_and_dock_default_follow_layout_c() {
        for (window, sidebar) in [(1600.0, 300.0), (1280.0, 260.0)] {
            let frame = compute(screen(window, 1000.0), &PanelLayout::default());
            assert_eq!(frame.rail.width(), 32.0);
            assert_eq!(frame.sidebar.unwrap().1.right(), sidebar);
            assert_eq!(frame.arrangement.unwrap().left(), sidebar + m::GAP);
            assert_eq!(frame.dock.width(), window - sidebar - m::GAP);
            assert!((frame.dock.height() - frame.rail.height() * 0.45).abs() < 0.01);
        }
    }

    #[test]
    fn compact_sidebar_overlays_the_centre_without_resizing_it() {
        let viewport = screen(1024.0, 700.0);
        let mut state = PanelLayout::default();
        let closed = compute(viewport, &state);
        assert!(closed.sidebar.is_none());
        state.overlay = Some(SidebarArea::Files);
        let open = compute(viewport, &state);
        assert_eq!(open.sidebar.unwrap().0, SidebarArea::Files);
        assert_eq!(open.dock, closed.dock);
        assert_eq!(open.arrangement, closed.arrangement);
        assert_eq!(open.edges.len(), 1);
    }

    #[test]
    fn overrides_are_per_class_and_devices_keep_their_minimum() {
        let mut state = PanelLayout::default();
        state.sizes[SizeClass::Medium.index()].sidebar = Some(280.0);
        state.sizes[SizeClass::Medium.index()].dock = Some(210.0);
        assert_eq!(compute(screen(1280.0, 800.0), &state).dock.height(), 210.0);
        state.dock_tab = DockTab::Devices;
        let medium = compute(screen(1280.0, 800.0), &state);
        assert_eq!(medium.dock.height(), 290.0);
        assert_eq!(medium.sidebar.unwrap().1.right(), 280.0);
        assert_eq!(
            compute(screen(1600.0, 1000.0), &state)
                .sidebar
                .unwrap()
                .1
                .right(),
            300.0
        );
    }
}
