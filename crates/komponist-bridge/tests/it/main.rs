//! One integration-test binary per crate (WP-66): every former `tests/<name>.rs` is a module here,
//! so egui/wgpu link once. Binaries that need their own process stay next to this folder.

#[path = "../common/mod.rs"]
mod common;

#[cfg(target_os = "macos")]
mod frame_mac;
#[cfg(windows)]
mod frame_win;
#[cfg(x11_embed)]
mod gui;
mod device_data;
mod installed;
mod instance;
mod scan;
mod vst3;
