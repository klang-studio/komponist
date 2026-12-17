//! Geometry of layout C with the inspector as a right sidebar (inspector-sidebar proposal, variant
//! R1, internal notes). Both rails always consume width: the S2 rail on the left edge, the inspector's
//! level tabs on the right. An open inspector sits between its tabs and the right edge, so the tabs
//! move inwards with it, as in Blender's Properties editor. On a compact window a sidebar's content
//! overlays the centre instead of resizing it.

use egui::{Rect, pos2};
use komponist_tokens::size;

use crate::metrics::layout as m;
use crate::ui_state::{DockTab, Overlay, Panel, PanelLayout, SidebarArea};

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

    /// The left sidebar's visible area: docked, or the overlay on a compact window.
    pub fn sidebar(self, layout: &PanelLayout) -> Option<SidebarArea> {
        if self == Self::Compact {
            match layout.overlay {
                Some(Overlay::Sidebar(area)) => Some(area),
                _ => None,
            }
        } else {
            layout.sidebar
        }
    }

    /// Whether the inspector is visible: docked, or the overlay on a compact window.
    pub fn inspector(self, layout: &PanelLayout) -> bool {
        if self == Self::Compact {
            layout.overlay == Some(Overlay::Inspector)
        } else {
            layout.inspector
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
    /// The inspector's level tabs: at the right edge, or left of the open inspector.
    pub levels: Rect,
    /// The open inspector's fields, right of `levels`.
    pub inspector: Option<Rect>,
    pub arrangement: Option<Rect>,
    pub dock: Rect,
    pub status: Rect,
    pub edges: Vec<Edge>,
}

fn min_dock(tab: DockTab) -> f32 {
    if tab == DockTab::Devices {
        m::DEVICE_DOCK
    } else {
        size::dock::MIN
    }
}

/// The open dock's height before the user drags it: the device chain fits its cards, the editors
/// and the mixer take a share of the body (#593).
fn default_dock(tab: DockTab, body_height: f32) -> f32 {
    if tab == DockTab::Devices {
        m::DEVICE_DOCK
    } else {
        body_height * m::DOCK_FRACTION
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

pub fn clamp_inspector(width: f32) -> f32 {
    width.clamp(size::inspector::MIN, size::inspector::MAX)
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
    let reserved_left = match sidebar {
        Some((_, rect)) if class != SizeClass::Compact => rect.right(),
        _ => rail.right(),
    };
    let levels_at = |left: f32| {
        Rect::from_min_max(
            pos2(left, body.top()),
            pos2((left + m::RAIL_WIDTH).min(x1), body.bottom()),
        )
    };
    let inspector_width = clamp_inspector(
        sizes
            .inspector
            .unwrap_or(m::INSPECTOR_WIDTHS[class.index()]),
    );
    let open_left = (x1 - inspector_width).max(reserved_left);
    let (levels, inspector, reserved_right) = if class.inspector(layout) {
        let levels = levels_at(open_left);
        let fields = Rect::from_min_max(pos2(levels.right(), body.top()), pos2(x1, body.bottom()));
        let reserved = if class == SizeClass::Compact {
            x1 - m::RAIL_WIDTH
        } else {
            levels.left()
        };
        (levels, Some(fields), reserved)
    } else {
        let levels = levels_at((x1 - m::RAIL_WIDTH).max(reserved_left));
        (levels, None, levels.left())
    };
    let center = Rect::from_min_max(
        pos2((reserved_left + m::GAP).min(x1), body.top()),
        pos2(
            (reserved_right - m::GAP)
                .max(reserved_left + m::GAP)
                .min(x1),
            body.bottom(),
        ),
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
            sizes
                .dock_tabs
                .get(layout.dock_tab)
                .unwrap_or_else(|| default_dock(layout.dock_tab, body.height())),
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
    if inspector.is_some() && class != SizeClass::Compact {
        let x = levels.left() - m::GAP / 2.0;
        edges.push(Edge {
            panel: Panel::Inspector,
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
        levels,
        inspector,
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
        Panel::Inspector => clamp_inspector(screen.right() - pointer.x),
        Panel::Browser | Panel::Files => clamp_sidebar(pointer.x - screen.left()),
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
    fn both_sidebars_frame_the_centre_in_layout_c() {
        for (window, side) in [(1600.0, 300.0), (1280.0, 260.0)] {
            let frame = compute(screen(window, 1000.0), &PanelLayout::default());
            assert_eq!(frame.rail.width(), 32.0);
            assert_eq!(frame.sidebar.unwrap().1.right(), side);
            assert_eq!(frame.arrangement.unwrap().left(), side + m::GAP);
            // The level tabs sit on the inner side of the open inspector (R1).
            assert_eq!(frame.levels.left(), window - side);
            assert_eq!(frame.levels.width(), 32.0);
            let fields = frame.inspector.unwrap();
            assert_eq!(fields.left(), frame.levels.right());
            assert_eq!(fields.right(), window);
            assert_eq!(frame.arrangement.unwrap().right(), window - side - m::GAP);
            assert_eq!(frame.dock.width(), window - 2.0 * side - 2.0 * m::GAP);
            assert!((frame.dock.height() - frame.rail.height() * 0.45).abs() < 0.01);
            let panels: Vec<_> = frame.edges.iter().map(|edge| edge.panel).collect();
            assert_eq!(panels, [Panel::Browser, Panel::Inspector, Panel::Dock]);
        }
    }

    #[test]
    fn a_folded_inspector_keeps_its_level_tabs_at_the_right_edge() {
        let state = PanelLayout {
            inspector: false,
            ..PanelLayout::default()
        };
        let frame = compute(screen(1600.0, 1000.0), &state);
        assert_eq!(frame.inspector, None);
        assert_eq!(frame.levels.right(), 1600.0);
        assert_eq!(frame.levels.width(), 32.0);
        assert_eq!(frame.dock.right(), 1600.0 - 32.0 - m::GAP);
        assert!(
            frame
                .edges
                .iter()
                .all(|edge| edge.panel != Panel::Inspector)
        );
    }

    #[test]
    fn compact_inspector_overlays_from_the_right_without_covering_track_headers() {
        let viewport = screen(1024.0, 700.0);
        let mut state = PanelLayout::default();
        let closed = compute(viewport, &state);
        assert_eq!(closed.inspector, None);
        assert_eq!(closed.levels.right(), 1024.0);
        state.overlay = Some(Overlay::Inspector);
        let open = compute(viewport, &state);
        assert_eq!(open.arrangement, closed.arrangement);
        assert_eq!(open.dock, closed.dock);
        assert_eq!(open.inspector.unwrap().right(), 1024.0);
        assert_eq!(open.levels.left(), 1024.0 - 260.0);
        let headers = closed.arrangement.unwrap().left() + SizeClass::Compact.track_header_width();
        assert!(open.levels.left() > headers);
        assert!(open.sidebar.is_none());
    }

    #[test]
    fn compact_sidebar_overlays_the_centre_without_resizing_it() {
        let viewport = screen(1024.0, 700.0);
        let mut state = PanelLayout::default();
        let closed = compute(viewport, &state);
        assert!(closed.sidebar.is_none());
        state.overlay = Some(Overlay::Sidebar(SidebarArea::Files));
        let open = compute(viewport, &state);
        assert_eq!(open.sidebar.unwrap().0, SidebarArea::Files);
        assert_eq!(open.dock, closed.dock);
        assert_eq!(open.arrangement, closed.arrangement);
        assert_eq!(open.edges.len(), 1);
    }

    #[test]
    fn overrides_are_per_class_and_per_tab() {
        let mut state = PanelLayout::default();
        let medium = &mut state.sizes[SizeClass::Medium.index()];
        medium.sidebar = Some(280.0);
        medium.dock_tabs.editor = Some(210.0);
        medium.inspector = Some(340.0);
        assert_eq!(compute(screen(1280.0, 800.0), &state).dock.height(), 210.0);
        // The mixer keeps the default share, the device chain its cards' height.
        state.dock_tab = DockTab::Mixer;
        let mixer = compute(screen(1280.0, 800.0), &state);
        assert!((mixer.dock.height() - mixer.rail.height() * m::DOCK_FRACTION).abs() < 0.01);
        state.dock_tab = DockTab::Devices;
        let medium = compute(screen(1280.0, 800.0), &state);
        assert_eq!(medium.dock.height(), m::DEVICE_DOCK);
        assert_eq!(medium.sidebar.unwrap().1.right(), 280.0);
        assert_eq!(medium.levels.left(), 1280.0 - 340.0);
        assert_eq!(
            compute(screen(1600.0, 1000.0), &state)
                .sidebar
                .unwrap()
                .1
                .right(),
            300.0
        );
    }

    #[test]
    fn the_device_dock_fits_one_card_at_chain_height() {
        use komponist_tokens::device;
        let state = PanelLayout {
            dock_tab: DockTab::Devices,
            ..PanelLayout::default()
        };
        for (width, height) in [(1024.0, 700.0), (1600.0, 1000.0), (2560.0, 1440.0)] {
            let dock = compute(screen(width, height), &state).dock;
            let body = dock.height() - crate::metrics::dock::ROW_HEIGHT;
            assert_eq!(body, device::frame::TOTAL_H + 2.0 * device::chain::PADDING);
        }
        // A dragged device dock never cuts the cards.
        let mut state = state;
        state.sizes[SizeClass::Wide.index()].dock_tabs.devices = Some(size::dock::MIN);
        let dock = compute(screen(1600.0, 1000.0), &state).dock;
        assert_eq!(dock.height(), m::DEVICE_DOCK);
    }
}
