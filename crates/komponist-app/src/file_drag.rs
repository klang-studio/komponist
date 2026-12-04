//! File drags from other applications (#451): the pointer position egui does not get.
//!
//! winit 0.30 reports a file drag from the desktop file manager as `HoveredFile` and `DroppedFile`
//! without a position on every platform (X11 ignores the coordinates of `XdndPosition`, Windows the
//! point of `IDropTarget`, macOS has no `draggingUpdated`), and while the drag runs the file manager
//! holds the pointer, so the window gets no cursor moves either. The pointer left the window to
//! start the drag, so egui has no pointer position and the drop targets (audio clips on a track,
//! sampler pads, asset slots) cannot tell where the files are.
//!
//! [`FileDrag`] runs in `eframe::App::raw_input_hook`. While files hover over the window it asks
//! the OS where the cursor is ([`CursorProbe`]) and adds that as a pointer move, so the drop
//! targets see the drag like a drag inside the app. A probe whose position does not follow the
//! drag (XWayland may report where the pointer last was over an X11 window) is not trusted: it
//! counts only once it has moved during the drag. Without a trusted position, a drop is held back
//! until the first real pointer event after it (the window gets one when the file manager lets go
//! of the pointer) and delivered with it.

use std::time::Duration;

use egui::{DroppedFileHandle, Event, Pos2, RawInput};

/// How long a drop without a pointer position waits for the first real pointer event before it is
/// delivered anyway (and then reaches no drop target that needs a position).
pub const HOLD: Duration = Duration::from_millis(750);

/// The pointer side of file drags from other applications, for `raw_input_hook`.
pub struct FileDrag {
    probe: Option<CursorProbe>,
    state: DragState,
    /// What the probe reported during the current drag, logged once when it ends.
    trace: Option<ProbeTrace>,
}

/// The probe's answers during one drag, for the log line that tells whether it followed the cursor
/// (a stale probe means no drop preview on that platform, e.g. XWayland).
#[derive(Debug, Default)]
struct ProbeTrace {
    frames: u32,
    unknown: u32,
    first: Option<Pos2>,
    last: Option<Pos2>,
    moves: u32,
    dropped: bool,
}

impl FileDrag {
    /// A drag helper for the window behind `window` (eframe's creation context); without a native
    /// window it never probes and only holds drops back.
    pub fn new(window: Option<raw_window_handle::RawWindowHandle>) -> Self {
        Self {
            probe: window.and_then(CursorProbe::new),
            state: DragState::default(),
            trace: None,
        }
    }

    /// Adds the probed pointer to `raw` while files hover or drop, and holds back drops without one.
    pub fn hook(&mut self, ctx: &egui::Context, raw: &mut RawInput) {
        let active = !raw.hovered_files.is_empty() || !raw.dropped_files.is_empty();
        let probed = if active {
            let ppp = ctx.pixels_per_point();
            self.probe
                .as_mut()
                .and_then(CursorProbe::cursor)
                .map(|[x, y]| Pos2::new(x / ppp, y / ppp))
        } else {
            None
        };
        if active {
            let trace = self.trace.get_or_insert_with(ProbeTrace::default);
            trace.frames += 1;
            trace.dropped |= !raw.dropped_files.is_empty();
            match probed {
                Some(pos) => {
                    trace.first.get_or_insert(pos);
                    trace.moves += u32::from(trace.last.is_some_and(|last| last != pos));
                    trace.last = Some(pos);
                }
                None => trace.unknown += 1,
            }
        } else if let Some(trace) = self.trace.take() {
            log::info!(
                "file drag: {} frames ({} without a cursor), cursor {:?} to {:?}, {} moves, {}",
                trace.frames,
                trace.unknown,
                trace.first,
                trace.last,
                trace.moves,
                if trace.dropped { "dropped" } else { "left" },
            );
        }
        let now = raw.time.unwrap_or_default();
        if let Some(wait) = self.state.apply(raw, probed, now) {
            ctx.request_repaint_after(wait);
        }
        // XDND position messages and their kin reach no event loop: keep polling the cursor.
        if !raw.hovered_files.is_empty() {
            ctx.request_repaint();
        }
    }
}

/// The input logic of [`FileDrag`], without the OS (tests drive it with made-up probes).
#[derive(Default)]
pub struct DragState {
    /// Files hovered over the window in the last call.
    hovering: bool,
    /// The first probed position of this drag.
    first: Option<Pos2>,
    /// The probe has moved during this drag, so it follows the cursor; its positions go to egui.
    live: bool,
    /// egui got a pointer position during this drag (probed or real).
    known: bool,
    /// A drop without a pointer position, waiting for the first real pointer event.
    held: Vec<DroppedFileHandle>,
    /// When the held drop goes out anyway, in `RawInput::time` seconds.
    held_until: f64,
}

impl DragState {
    /// Applies one frame's input: `probed` is the cursor in points (when files hover or drop and
    /// the OS knows it), `now` the input time in seconds. Returns how long to wait for the next
    /// frame while a drop is held back.
    pub fn apply(
        &mut self,
        raw: &mut RawInput,
        probed: Option<Pos2>,
        now: f64,
    ) -> Option<Duration> {
        let hovering = !raw.hovered_files.is_empty();
        let dropping = !raw.dropped_files.is_empty();
        let real = raw
            .events
            .iter()
            .any(|e| matches!(e, Event::PointerMoved(_)));
        if hovering || dropping {
            if let Some(pos) = probed {
                let first = *self.first.get_or_insert(pos);
                self.live |= pos != first;
                if self.live && !real {
                    raw.events.push(Event::PointerMoved(pos));
                }
            }
            self.known |= self.live || real;
        }
        if dropping && !self.known {
            self.held.append(&mut raw.dropped_files);
            self.held_until = now + HOLD.as_secs_f64();
        }
        if !self.held.is_empty() && (real || now >= self.held_until) {
            raw.dropped_files.append(&mut self.held);
        }
        if self.hovering && !hovering && !dropping && self.live && !real {
            // The drag left the window: forget the position this helper gave egui.
            raw.events.push(Event::PointerGone);
        }
        if !hovering {
            self.first = None;
            self.live = false;
            self.known = false;
        }
        self.hovering = hovering;
        (!self.held.is_empty()).then(|| Duration::from_secs_f64((self.held_until - now).max(0.0)))
    }
}

pub use probe::CursorProbe;

/// X11 (komponist forces X11 on Linux): `QueryPointer` on the app's window. It follows the cursor
/// during an XDND drag on an X server; under XWayland it may stay where the pointer last was.
#[cfg(target_os = "linux")]
mod probe {
    use raw_window_handle::RawWindowHandle;
    use x11rb::protocol::xproto::ConnectionExt;
    use x11rb::rust_connection::RustConnection;

    /// The cursor position relative to the app's window, physical pixels.
    pub struct CursorProbe {
        window: u32,
        /// Opened at the first drag; `Err` after a failed connect (not tried again).
        conn: Option<Result<RustConnection, ()>>,
    }

    impl CursorProbe {
        pub(super) fn new(handle: RawWindowHandle) -> Option<Self> {
            let window = match handle {
                RawWindowHandle::Xlib(h) => u32::try_from(h.window).ok()?,
                RawWindowHandle::Xcb(h) => h.window.get(),
                _ => return None,
            };
            Some(Self { window, conn: None })
        }

        /// The cursor relative to the window, or `None` when the X server cannot tell.
        pub fn cursor(&mut self) -> Option<[f32; 2]> {
            let conn = self
                .conn
                .get_or_insert_with(|| {
                    x11rb::connect(None).map(|(conn, _)| conn).map_err(|e| {
                        log::warn!("file drags: no X connection for the cursor: {e}");
                    })
                })
                .as_ref()
                .ok()?;
            let reply = conn.query_pointer(self.window).ok()?.reply().ok()?;
            reply
                .same_screen
                .then(|| [f32::from(reply.win_x), f32::from(reply.win_y)])
        }
    }
}

/// Windows: `GetCursorPos` in the window's client coordinates; it follows the cursor during an
/// OLE drag.
#[cfg(windows)]
mod probe {
    use raw_window_handle::RawWindowHandle;
    use windows_sys::Win32::Foundation::{HWND, POINT};
    use windows_sys::Win32::Graphics::Gdi::ScreenToClient;
    use windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos;

    /// The cursor position relative to the app's client area, physical pixels.
    pub struct CursorProbe {
        hwnd: HWND,
    }

    impl CursorProbe {
        pub(super) fn new(handle: RawWindowHandle) -> Option<Self> {
            match handle {
                RawWindowHandle::Win32(h) => Some(Self {
                    hwnd: h.hwnd.get() as HWND,
                }),
                _ => None,
            }
        }

        /// The cursor relative to the client area, or `None` when Windows cannot tell.
        pub fn cursor(&mut self) -> Option<[f32; 2]> {
            let mut point = POINT { x: 0, y: 0 };
            // SAFETY: `point` is a valid out pointer; `hwnd` is winit's window, alive with the app.
            let ok = unsafe {
                GetCursorPos(&mut point) != 0 && ScreenToClient(self.hwnd, &mut point) != 0
            };
            ok.then_some([point.x as f32, point.y as f32])
        }
    }
}

/// macOS: `NSEvent.mouseLocation` in the coordinates of winit's view; it follows the cursor during
/// a drag session.
#[cfg(target_os = "macos")]
mod probe {
    use objc2::Message;
    use objc2::rc::Retained;
    use objc2_app_kit::{NSEvent, NSView};
    use raw_window_handle::RawWindowHandle;

    /// The cursor position relative to winit's view, physical pixels.
    pub struct CursorProbe {
        view: Retained<NSView>,
    }

    impl CursorProbe {
        pub(super) fn new(handle: RawWindowHandle) -> Option<Self> {
            let RawWindowHandle::AppKit(h) = handle else {
                return None;
            };
            // SAFETY: winit's view of the app's window, alive while the window is; retained here.
            let view = unsafe { h.ns_view.cast::<NSView>().as_ref() };
            Some(Self {
                view: view.retain(),
            })
        }

        /// The cursor relative to the view, or `None` when the view has no window.
        pub fn cursor(&mut self) -> Option<[f32; 2]> {
            let window = self.view.window()?;
            let in_window = window.convertPointFromScreen(NSEvent::mouseLocation());
            let point = self.view.convertPoint_fromView(in_window, None);
            let y = if self.view.isFlipped() {
                point.y
            } else {
                self.view.bounds().size.height - point.y
            };
            let scale = window.backingScaleFactor();
            Some([(point.x * scale) as f32, (y * scale) as f32])
        }
    }
}

/// Other platforms: no probe; drops wait for the first real pointer event.
#[cfg(not(any(target_os = "linux", windows, target_os = "macos")))]
mod probe {
    use raw_window_handle::RawWindowHandle;

    /// No cursor position.
    pub struct CursorProbe;

    impl CursorProbe {
        pub(super) fn new(_handle: RawWindowHandle) -> Option<Self> {
            None
        }

        /// Never known.
        pub fn cursor(&mut self) -> Option<[f32; 2]> {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};
    use std::sync::Arc;

    use egui::{HoveredFile, pos2};

    use super::*;

    #[derive(Debug)]
    struct File(PathBuf);

    impl egui::DroppedFile for File {
        fn path(&self) -> &Path {
            &self.0
        }

        fn bytes(&self) -> Result<Vec<u8>, String> {
            Err("unused".into())
        }
    }

    fn hovering() -> RawInput {
        RawInput {
            hovered_files: vec![HoveredFile {
                path: Some("/tmp/loop.wav".into()),
                ..Default::default()
            }],
            ..Default::default()
        }
    }

    fn dropping() -> RawInput {
        RawInput {
            dropped_files: vec![Arc::new(File("/tmp/loop.wav".into()))],
            ..Default::default()
        }
    }

    fn moves(raw: &RawInput) -> Vec<Pos2> {
        raw.events
            .iter()
            .filter_map(|e| match e {
                Event::PointerMoved(p) => Some(*p),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_probe_that_follows_the_drag_moves_the_pointer_and_drops_at_once() {
        let mut state = DragState::default();
        let mut raw = hovering();
        assert_eq!(state.apply(&mut raw, Some(pos2(10.0, 20.0)), 0.0), None);
        // The first position alone could be stale (XWayland).
        assert!(moves(&raw).is_empty());
        let mut raw = hovering();
        state.apply(&mut raw, Some(pos2(40.0, 25.0)), 0.1);
        assert_eq!(moves(&raw), [pos2(40.0, 25.0)]);
        let mut raw = dropping();
        assert_eq!(state.apply(&mut raw, Some(pos2(42.0, 25.0)), 0.2), None);
        assert_eq!(moves(&raw), [pos2(42.0, 25.0)]);
        assert_eq!(raw.dropped_files.len(), 1);
    }

    #[test]
    fn a_stale_probe_holds_the_drop_until_the_first_real_pointer_event() {
        let mut state = DragState::default();
        for t in 0..3 {
            let mut raw = hovering();
            state.apply(&mut raw, Some(pos2(5.0, 5.0)), f64::from(t) * 0.1);
            assert!(moves(&raw).is_empty());
        }
        let mut raw = dropping();
        let wait = state.apply(&mut raw, Some(pos2(5.0, 5.0)), 0.3);
        assert_eq!(wait, Some(HOLD));
        assert!(raw.dropped_files.is_empty());
        assert!(moves(&raw).is_empty());
        // A frame without pointer news keeps waiting.
        let mut raw = RawInput::default();
        assert!(state.apply(&mut raw, None, 0.4).is_some());
        assert!(raw.dropped_files.is_empty());
        // The file manager lets go of the pointer: the window gets its position, and the drop with it.
        let mut raw = RawInput {
            events: vec![Event::PointerMoved(pos2(300.0, 120.0))],
            ..Default::default()
        };
        assert_eq!(state.apply(&mut raw, None, 0.5), None);
        assert_eq!(raw.dropped_files.len(), 1);
        assert_eq!(moves(&raw), [pos2(300.0, 120.0)]);
    }

    #[test]
    fn a_held_drop_goes_out_after_the_hold_time_without_a_pointer() {
        let mut state = DragState::default();
        let mut raw = dropping();
        state.apply(&mut raw, None, 1.0);
        assert!(raw.dropped_files.is_empty());
        let mut raw = RawInput::default();
        state.apply(&mut raw, None, 1.0 + HOLD.as_secs_f64());
        assert_eq!(raw.dropped_files.len(), 1);
    }

    #[test]
    fn a_drop_with_a_real_pointer_event_is_not_held() {
        let mut state = DragState::default();
        let mut raw = dropping();
        raw.events.push(Event::PointerMoved(pos2(8.0, 9.0)));
        assert_eq!(state.apply(&mut raw, Some(pos2(1.0, 1.0)), 0.0), None);
        assert_eq!(raw.dropped_files.len(), 1);
        // The real event wins over the probe.
        assert_eq!(moves(&raw), [pos2(8.0, 9.0)]);
    }

    #[test]
    fn a_drag_that_leaves_the_window_clears_the_probed_pointer() {
        let mut state = DragState::default();
        for (t, x) in [(0.0, 10.0), (0.1, 30.0)] {
            let mut raw = hovering();
            state.apply(&mut raw, Some(pos2(x, 10.0)), t);
        }
        let mut raw = RawInput::default();
        state.apply(&mut raw, None, 0.2);
        assert!(matches!(raw.events.as_slice(), [Event::PointerGone]));
        // The next drag starts over: its first position is not trusted yet.
        let mut raw = hovering();
        state.apply(&mut raw, Some(pos2(30.0, 10.0)), 0.3);
        assert!(moves(&raw).is_empty());
    }

    #[test]
    fn no_files_no_change() {
        let mut state = DragState::default();
        let mut raw = RawInput::default();
        assert_eq!(state.apply(&mut raw, Some(pos2(1.0, 2.0)), 0.0), None);
        assert!(raw.events.is_empty());
    }
}
