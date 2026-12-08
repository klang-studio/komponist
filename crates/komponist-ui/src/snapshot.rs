//! Snapshot tests with `egui_kittest` (feature `snapshot`, on for this crate's tests).
//!
//! Snapshots use the wgpu renderer, the komponist setup ([`crate::install`]) and no mouse cursor.
//! The default is 1× (`pixels_per_point`), written to `tests/snapshots/<name>-1x.png`.
//! Use [`Snapshots::at_both_scales`] for scenes that exercise device-pixel alignment at 2×.
//!
//! ```ignore
//! use komponist_ui::{State, snapshot};
//!
//! #[test]
//! fn button_states() {
//!     let mut shots = snapshot::Snapshots::new();
//!     for (_, state) in State::CONTROL_STATES {
//!         // tests/snapshots/button-<state>-1x.png
//!         shots.add_state("button", state, None, |ui| {
//!             button(ui, "Quantisieren");
//!         });
//!     }
//!     shots.finish();
//! }
//! ```
//!
//! [`Snapshots::add_state`] renders a widget in a forced [`State`] ([`crate::state::force`]), so no
//! input has to be simulated. A new or changed snapshot fails the test and leaves
//! `<name>.new.png` (and `<name>.diff.png`) next to it; `UPDATE_SNAPSHOTS=1 cargo test` accepts
//! them. Look at the PNGs before committing them (rule 7).

use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use eframe::egui_wgpu::{RenderState, Renderer, RendererOptions};
use egui::mutex::RwLock;
use egui::{ColorImage, Frame, FullOutput, Margin, TexturesDelta, Ui, Vec2};
use egui_kittest::wgpu::{WgpuTestRenderer, create_render_state, default_wgpu_setup};
use egui_kittest::{
    Harness, HarnessBuilder, LazyRenderer, SnapshotOptions, SnapshotResults, TestRenderer,
};
use image::RgbaImage;
use komponist_tokens::space;

use crate::state::{self, State};

pub use egui_kittest;

/// The reference scales for tests that exercise device-pixel alignment.
pub const SCALES: [f32; 2] = [1.0, 2.0];

/// `crates/komponist-ui/tests/snapshots`.
pub fn snapshot_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/snapshots")
}

/// Snapshot options: the komponist snapshot directory, kittest's default thresholds.
pub fn options() -> SnapshotOptions {
    SnapshotOptions::new().output_path(snapshot_dir())
}

/// The file stem of a snapshot at a scale: `button-hovered` at 2× → `button-hovered-2x`.
pub fn file_stem(name: &str, pixels_per_point: f32) -> String {
    format!("{name}-{pixels_per_point}x")
}

/// The wgpu instance, adapter, device and queue every [`renderer`] of this test process shares,
/// created on first use with kittest's default setup (software rasterizer preferred).
fn shared_render_state() -> &'static RenderState {
    static STATE: OnceLock<RenderState> = OnceLock::new();
    STATE.get_or_init(|| create_render_state(default_wgpu_setup(), RendererOptions::PREDICTABLE))
}

/// A wgpu test renderer on the process-wide device ([`shared_render_state`]), with an egui
/// renderer (pipelines, textures) of its own.
///
/// kittest's default renderer creates a new wgpu instance, adapter and device for every harness,
/// and every snapshot here is a harness per scale. Hundreds of software devices created and
/// dropped by parallel tests made the suites slow, and on Windows CI the DX12 WARP driver ended
/// the test process (exit 2173) under that load, so the UI suite ran one test at a time (#260).
/// The renderer is built from the shared parts directly: `RenderState::create` would enumerate
/// the adapters again, which probes a device per adapter on DX12.
pub fn renderer() -> SharedRenderer {
    let shared = shared_render_state();
    let options = RendererOptions::PREDICTABLE;
    SharedRenderer(WgpuTestRenderer::from_render_state(RenderState {
        adapter: shared.adapter.clone(),
        available_adapters: Vec::new(),
        instance: shared.instance.clone(),
        device: shared.device.clone(),
        queue: shared.queue.clone(),
        target_format: shared.target_format,
        renderer: Arc::new(RwLock::new(Renderer::new(
            &shared.device,
            shared.target_format,
            options,
        ))),
    }))
}

/// The test renderer [`renderer`] returns: kittest's wgpu renderer on the shared device. On
/// Windows its renders take turns (`RENDER_TURN`).
pub struct SharedRenderer(WgpuTestRenderer);

/// Held for the whole of a render on Windows: queueing the frame, waiting for it and reading it
/// back. kittest waits for the shared queue with a fixed 10 s timeout, and its first wait covers
/// every frame queued on the device, other tests' too. On the Windows runner (no GPU: DX12 falls
/// back to WARP, the software rasterizer, on 4 vCPUs that the other test binaries share) whole-window
/// frames of parallel tests piled up behind each other until that wait timed out ("PollError: The
/// requested Wait timed out", #466). One frame at a time keeps each wait to its own frame; WARP
/// still renders a frame on all cores, and the tests' own work stays parallel.
#[cfg(windows)]
static RENDER_TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());

impl TestRenderer for SharedRenderer {
    fn setup_eframe(&self, cc: &mut eframe::CreationContext<'_>, frame: &mut eframe::Frame) {
        self.0.setup_eframe(cc, frame);
    }

    fn handle_delta(&mut self, delta: &mut TexturesDelta) {
        self.0.handle_delta(delta);
    }

    fn render(&mut self, ctx: &egui::Context, output: &FullOutput) -> Result<RgbaImage, String> {
        // A test that panicked while rendering leaves the lock poisoned; the next render is fine.
        #[cfg(windows)]
        let _turn = RENDER_TURN
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        self.0.render(ctx, output)
    }
}

/// A harness builder with the komponist setup at `pixels_per_point`: komponist installed, wgpu
/// renderer on the shared device ([`renderer`], created on the first render, as kittest's
/// default), no cursor in the image, snapshots in [`snapshot_dir`]. Harnesses that need the
/// renderer from the first pass on set `.renderer(snapshot::renderer())` instead of kittest's
/// `.wgpu()`, which would create a device of its own.
pub fn builder<S>(pixels_per_point: f32) -> HarnessBuilder<S> {
    HarnessBuilder::default()
        .with_pixels_per_point(pixels_per_point)
        .with_context_setup(crate::install)
        .with_render_cursor(false)
        .with_options(options())
        .renderer(LazyRenderer::new(renderer))
}

/// A harness running `app` at `pixels_per_point`; `size` in points, or `None` to fit the
/// contents. The contents get `space.2` of room on every side (on `surface.1`, the panel
/// colour), so focus rings and selection rings outside a widget's rect are in the picture.
pub fn harness<'a>(
    size: Option<Vec2>,
    pixels_per_point: f32,
    mut app: impl FnMut(&mut Ui) + 'a,
) -> Harness<'a> {
    let b = builder(pixels_per_point);
    let b = match size {
        Some(size) => b.with_size(size),
        None => b.with_fit_contents(),
    };
    let mut h = b.build_ui(move |ui| {
        padded(ui, &mut app);
    });
    h.run();
    h
}

/// Runs `add` with `space.2` of room on every side, as [`harness`] does; for harnesses built
/// with [`builder`] directly.
pub fn padded<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    Frame::new()
        .inner_margin(Margin::same(space::SPACE_2 as i8))
        .show(ui, add)
        .inner
}

/// Collects the results of several snapshots, so that one test reports (and with
/// `UPDATE_SNAPSHOTS=1` writes) all of them before it fails.
pub struct Snapshots {
    scales: &'static [f32],
    results: SnapshotResults,
}

impl Default for Snapshots {
    fn default() -> Self {
        Self::new()
    }
}

impl Snapshots {
    /// Collects snapshots at 1×.
    pub fn new() -> Self {
        Self {
            scales: &[1.0],
            results: SnapshotResults::new(),
        }
    }

    /// Collects snapshots at 1× and 2× for a scene where pixel alignment matters.
    pub fn at_both_scales() -> Self {
        Self {
            scales: &SCALES,
            results: SnapshotResults::new(),
        }
    }

    /// Renders `app` at the configured scales. `size` is in points, or `None` to fit the contents.
    pub fn add(&mut self, name: &str, size: Option<Vec2>, mut app: impl FnMut(&mut Ui)) {
        for &ppp in self.scales {
            let mut h = harness(size, ppp, &mut app);
            h.snapshot(file_stem(name, ppp));
            self.results.extend_harness(&mut h);
        }
    }

    /// Renders a widget in a forced `state` at the configured scales, using [`State::slug`] in
    /// the snapshot name.
    pub fn add_state(
        &mut self,
        name: &str,
        state: State,
        size: Option<Vec2>,
        mut app: impl FnMut(&mut Ui),
    ) {
        let name = format!("{name}-{}", state.slug());
        self.add(&name, size, |ui| state::force(ui, state, &mut app));
    }

    /// Panics if any snapshot is missing or differs.
    #[track_caller]
    pub fn finish(self) {
        self.results.unwrap();
    }
}

/// One snapshot at 1× ([`Snapshots::add`]); panics if it is missing or differs.
#[track_caller]
pub fn snapshot(name: &str, size: Option<Vec2>, app: impl FnMut(&mut Ui)) {
    let mut s = Snapshots::new();
    s.add(name, size, app);
    s.finish();
}

/// One widget in a forced state at 1× ([`Snapshots::add_state`]).
#[track_caller]
pub fn snapshot_state(name: &str, state: State, size: Option<Vec2>, app: impl FnMut(&mut Ui)) {
    let mut s = Snapshots::new();
    s.add_state(name, state, size, app);
    s.finish();
}

/// Renders `app` once at `pixels_per_point` and returns the image (physical pixels), for
/// assertions on pixels.
pub fn render(size: Vec2, pixels_per_point: f32, app: impl FnMut(&mut Ui)) -> ColorImage {
    let mut h = harness(Some(size), pixels_per_point, app);
    let image = h.render().expect("wgpu render");
    let (w, hgt) = (image.width() as usize, image.height() as usize);
    ColorImage::from_rgba_unmultiplied([w, hgt], image.as_raw())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert_eq!(file_stem("button-hovered", 2.0), "button-hovered-2x");
        assert_eq!(file_stem("x", 1.0), "x-1x");
        assert!(snapshot_dir().ends_with("komponist-ui/tests/snapshots"));
    }
}
