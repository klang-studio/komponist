use clap_sys::plugin::clap_plugin;
use komponist_plugin_contract::device_canvas::{DisplayList, DisplayPoll, EXTENSION_ID, MAX_BYTES};

#[repr(C)]
struct Extension {
    revision: Option<unsafe extern "C" fn(*const clap_plugin) -> u64>,
    draw: Option<unsafe extern "C" fn(*const clap_plugin, *mut u8, u32) -> u32>,
}

/// The device's canvases against `drawn`, the revision the host drew last (`None`: the device
/// has no display extension).
pub(super) fn poll(plugin: &clap_plugin, drawn: Option<u64>) -> Option<DisplayPoll> {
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
        return Some(DisplayPoll::Unchanged);
    }
    let mut bytes = vec![0; MAX_BYTES];
    // SAFETY: The buffer has the advertised capacity, is writable, and is dropped after the call.
    let written = unsafe { draw(plugin, bytes.as_mut_ptr(), MAX_BYTES as u32) };
    Some(match written {
        0 => DisplayPoll::Unavailable,
        _ => match bytes.get(..written as usize).and_then(DisplayList::decode) {
            Some(list) => DisplayPoll::Updated { revision, list },
            None => DisplayPoll::Rejected { revision },
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::{CStr, c_char, c_void};
    use std::sync::atomic::{AtomicU32, Ordering};

    static DRAWS: AtomicU32 = AtomicU32::new(0);

    unsafe extern "C" fn revision(_: *const clap_plugin) -> u64 {
        42
    }

    /// Fails once, as a device whose snapshot is not ready yet, then draws.
    unsafe extern "C" fn draw(_: *const clap_plugin, out: *mut u8, capacity: u32) -> u32 {
        let list: &[u8] = match DRAWS.fetch_add(1, Ordering::SeqCst) {
            0 => return 0,
            1 => br#"{"frames":[{"key":"scope","shapes":[{"kind":"path","points":[[0,0],[1,1]],"stroke":{"role":"ink"}}]}]}"#,
            _ => br#"{"frames":[{"key":"scope","shapes":[{"kind":"target","action":"unknown_action"}]}]}"#,
        };
        assert!(list.len() <= capacity as usize);
        // SAFETY: The host's buffer holds `capacity` bytes.
        unsafe { std::ptr::copy_nonoverlapping(list.as_ptr(), out, list.len()) };
        list.len() as u32
    }

    static TABLE: Extension = Extension {
        revision: Some(revision),
        draw: Some(draw),
    };

    unsafe extern "C" fn get_extension(_: *const clap_plugin, id: *const c_char) -> *const c_void {
        // SAFETY: The host passes a NUL-terminated extension ID.
        if unsafe { CStr::from_ptr(id) } == EXTENSION_ID {
            std::ptr::from_ref(&TABLE).cast()
        } else {
            std::ptr::null()
        }
    }

    #[test]
    fn a_failed_draw_is_asked_again_at_the_same_revision() {
        let plugin = clap_plugin {
            desc: std::ptr::null(),
            plugin_data: std::ptr::null_mut(),
            init: None,
            destroy: None,
            activate: None,
            deactivate: None,
            start_processing: None,
            stop_processing: None,
            reset: None,
            process: None,
            get_extension: Some(get_extension),
            on_main_thread: None,
        };
        assert_eq!(poll(&plugin, None), Some(DisplayPoll::Unavailable));
        // Nothing was drawn, so the host still asks for revision 42 and gets it.
        let Some(DisplayPoll::Updated { revision, list }) = poll(&plugin, None) else {
            panic!("the second draw delivers the list");
        };
        assert_eq!(revision, 42);
        assert_eq!(list.frames[0].key, "scope");
        assert_eq!(poll(&plugin, Some(42)), Some(DisplayPoll::Unchanged));
        assert_eq!(DRAWS.load(Ordering::SeqCst), 2);
        assert_eq!(
            poll(&plugin, None),
            Some(DisplayPoll::Rejected { revision })
        );
        assert_eq!(poll(&plugin, Some(revision)), Some(DisplayPoll::Unchanged));
        assert_eq!(DRAWS.load(Ordering::SeqCst), 3);
    }
}
