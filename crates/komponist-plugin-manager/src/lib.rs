//! The app side of plugin hosting in komponist.
//!
//! The catalog of packaged and external CLAP and VST3 plugins, the scan
//! cache, the lifecycle of bridge processes, device status and the `ExternalProcessor` that feeds a
//! bridge from the engine.
//!
//! Module map (ARCHITECTURE §8):
//! - [`catalog`]: [`Catalog`], [`CatalogEntry`], [`PluginDirs`], scan cache and report.
//! - [`manager`]: [`PluginManager`], [`DeviceStatus`], [`PluginManagerEvent`], [`MissingPlugin`].
//! - [`params`]: bridged plugin parameters as `komponist_model::params::ParamInfo`.
//! - [`external`]: [`ExternalProcessor`], the engine's `Processor` for a bridge.
//!
//! Verified bundled devices can use the same hosting core without a bridge. No UI is linked.
//!
//! Internals: `bridge` (one bridge process: spawn, writer thread, messages, watchdog) and `scan`
//! (bundle discovery and scan processes).

const DISPLAY_REJECTED: &str = "komponist: rejected an invalid or incompatible device canvas display list; use matching host and plugin builds";

mod bridge;
pub mod bundled_devices;
pub mod bundled_initial_state;
mod captured_edit;
pub mod catalog;
mod device_assets;
mod device_data;
mod direct;
mod direct_device;
mod direct_session;
pub mod external;
pub mod manager;
pub mod params;
mod scan;
pub mod signal_taps;
mod verify_bundles;
mod waveform_markers;

pub use captured_edit::CapturedEditResult;
pub use catalog::{
    Catalog, CatalogEntry, EffectCategory, PluginDirs, PluginLocation, ScanCache, ScanProgress,
    ScanReport, SkippedBundleKind, requires_bundled,
};
pub use device_assets::{AssetEdit, AssetEditPreparation};
pub use external::ExternalProcessor;
pub use manager::{
    BRIDGE_FLAG, DeviceSnapshots, DeviceStatus, FailReason, MissingPlugin, PluginError,
    PluginManager, PluginManagerConfig, PluginManagerEvent, ProcessorSetup, SaveSnapshots,
};
pub use scan::PresetPreparation;
pub use verify_bundles::verify_bundled_devices;

/// How long a bridged device stays `Loading` after its bridge reported the plugin active (also
/// after a re-activation for another rate). Audio already flows meanwhile; the time covers plugins
/// that report active before they can sound: klopfer prepares its kit in the background (WP-54 saw
/// about 70 ms of silence; WP-61 measured 0.2–1 ms in realtime and 9 ms offline, see
/// `docs/PERFORMANCE.md`). Exports wait for `Ok`, so they do not miss the first hits.
pub const WARM_UP: std::time::Duration = std::time::Duration::from_millis(250);

// The shared-memory audio buffers must hold the engine's largest block.
const _: () = assert!(komponist_bridge_protocol::shm::MAX_BLOCK == komponist_engine::MAX_BLOCK);
