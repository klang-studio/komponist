use clap_sys::plugin::clap_plugin;
use komponist_plugin_api::device_canvas::{DisplayList, EXTENSION_ID, MAX_BYTES};

#[repr(C)]
struct Extension {
    revision: Option<unsafe extern "C" fn(*const clap_plugin) -> u64>,
    draw: Option<unsafe extern "C" fn(*const clap_plugin, *mut u8, u32) -> u32>,
}

/// The device's revision, and its display list unless the revision is `drawn`.
pub(super) fn poll(plugin: &clap_plugin, drawn: Option<u64>) -> Option<(u64, Option<DisplayList>)> {
    // SAFETY: The initialized plugin owns this immutable extension table.
    let table = unsafe {
        plugin.get_extension?(plugin, EXTENSION_ID.as_ptr())
            .cast::<Extension>()
            .as_ref()
    }?;
    let (revision, draw) = (table.revision?, table.draw?);
    // SAFETY: Called on the main thread of the initialized plugin that owns the table.
    let revision = unsafe { revision(plugin) };
    if drawn == Some(revision) {
        return Some((revision, None));
    }
    let mut bytes = vec![0; MAX_BYTES];
    // SAFETY: The buffer has the advertised capacity, is writable, and is dropped after the call.
    let written = unsafe { draw(plugin, bytes.as_mut_ptr(), MAX_BYTES as u32) };
    Some((
        revision,
        bytes.get(..written as usize).and_then(DisplayList::decode),
    ))
}
