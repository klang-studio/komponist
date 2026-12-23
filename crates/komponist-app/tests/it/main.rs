//! One integration-test binary per crate (WP-66): every former `tests/<name>.rs` is a module here,
//! so egui/wgpu link once. Binaries that need their own process stay next to this folder.

// Debug builds only: in release builds `assert_no_alloc` is a no-op without its allocator.
#[cfg(debug_assertions)]
#[global_allocator]
static ALLOC: assert_no_alloc::AllocDisabler = assert_no_alloc::AllocDisabler;

#[path = "../acceptance_support/mod.rs"]
mod acceptance_support;
#[path = "../common/mod.rs"]
mod common;
#[path = "../fake_host/mod.rs"]
mod fake_host;

mod acceptance_flow1;
mod acceptance_flow2;
mod acceptance_flow2_realtime;
mod acceptance_flow3;
mod acceptance_flow4;
mod acceptance_flow5;
mod application_menu;
mod arrangement;
mod audio_editor;
mod audio_import;
mod audio_recording_ui;
mod bridge_mode;
mod browser;
mod bundled_current;
mod bundled_sampler;
mod bundled_synth_ui;
mod device_data;
mod device_events;
mod device_frame;
mod device_integration;
mod devices;
mod dialogs;
mod dispatch;
mod export;
mod export_bridges;
mod flatten;
mod general_sampler_ui;
// Virtual MIDI ports (ALSA sequencer, CoreMIDI).
mod forte;
#[cfg(any(target_os = "linux", target_os = "macos"))]
mod hardware_midi;
mod hexa_device;
mod i18n;
mod i18n_dialogs;
mod i18n_views;
mod inspector;
mod internal_devices;
mod internal_presets;
mod kessel;
mod keyboard_notes;
mod master_scope;
mod midi_files;
mod mixer;
mod packaging;
mod pad_tabs;
mod param_undo;
mod part_presets;
mod piano_roll;
mod pick;
mod pipe;
mod pixel;
mod plugin_frame;
mod plugins;
mod quartett;
mod record;
mod recovery;
mod routing;
mod sampler;
mod shell;
mod showcase;
mod sidechain;
mod snapshot_region;
mod state_sync;
mod step_seq;
mod surf;
mod surface_errors;
mod volt;
mod wind;

mod audio_warp;
mod automation_curve;
