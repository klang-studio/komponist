//! Access to the optional main-thread CLAP device-data callbacks (#424).

use clap_sys::plugin::clap_plugin;
use komponist_plugin_contract::device_data::{
    EXTENSION_ID, EditStatus, Extension, MAX_EDIT_BYTES, MAX_SNAPSHOT_BYTES, Request, Snapshot,
};

fn extension(plugin: &clap_plugin) -> Option<&Extension> {
    // SAFETY: The initialized plugin is queried on its main thread. The plugin owns the
    // immutable extension table until the instance is destroyed.
    let table = unsafe {
        plugin.get_extension?(plugin, EXTENSION_ID.as_ptr())
            .cast::<Extension>()
            .as_ref()
    }?;
    (table.snapshot.is_some() && table.edit.is_some()).then_some(table)
}

pub(super) fn snapshot(plugin: &clap_plugin) -> Option<Snapshot> {
    let read = extension(plugin)?.snapshot?;
    let mut bytes = [0; MAX_SNAPSHOT_BYTES];
    // SAFETY: This is the live originating plugin and the buffer is writable for the stated
    // capacity until the synchronous callback returns.
    let written = unsafe {
        read(
            std::ptr::from_ref(plugin).cast(),
            bytes.as_mut_ptr(),
            bytes.len() as u32,
        )
    };
    Snapshot::decode(bytes.get(..written as usize)?)
}

pub(super) fn edit(plugin: &clap_plugin, request: &Request) -> Option<EditStatus> {
    let edit = extension(plugin)?.edit?;
    let mut bytes = [0; MAX_EDIT_BYTES];
    let len = request.encode(&mut bytes)?;
    // SAFETY: This is the live originating plugin and the buffer contains one complete request
    // of the stated length until the synchronous callback returns.
    let status = unsafe {
        edit(
            std::ptr::from_ref(plugin).cast(),
            bytes.as_ptr(),
            len as u32,
        )
    };
    EditStatus::from_raw(status)
}

#[cfg(test)]
mod tests {
    use std::ffi::{CStr, c_char, c_void};
    use std::ptr;
    use std::sync::atomic::{AtomicU32, Ordering};

    use komponist_plugin_contract::device_data::{Array, Edit};

    use super::*;

    fn request() -> Request {
        Request {
            revision: 9,
            edit: Edit::Write {
                array: 0,
                offset: 2,
                values: vec![3, -3],
            },
        }
    }

    fn expected() -> Snapshot {
        Snapshot {
            revision: 9,
            arrays: vec![Array {
                editable: true,
                values: vec![1, 2, 3],
            }],
        }
    }

    /// 0: a valid snapshot; 1: one byte too long; 2: more than the capacity.
    static SNAPSHOT_MODE: AtomicU32 = AtomicU32::new(0);
    /// The status the edit callback answers for a valid request.
    static STATUS: AtomicU32 = AtomicU32::new(1);

    unsafe extern "C" fn read(_plugin: *const c_void, destination: *mut u8, capacity: u32) -> u32 {
        // SAFETY: The host supplied a writable buffer that lives through this call.
        let bytes = unsafe { std::slice::from_raw_parts_mut(destination, capacity as usize) };
        match SNAPSHOT_MODE.load(Ordering::Relaxed) {
            0 => expected().encode(bytes).map_or(0, |n| n as u32),
            1 => expected().encode(bytes).map_or(0, |n| n as u32 + 1),
            _ => capacity + 1,
        }
    }

    unsafe extern "C" fn write(_plugin: *const c_void, source: *const u8, length: u32) -> u32 {
        // SAFETY: The host supplied a readable buffer that lives through this call.
        let bytes = unsafe { std::slice::from_raw_parts(source, length as usize) };
        if Request::decode(bytes) != Some(request()) {
            return EditStatus::Invalid as u32;
        }
        STATUS.load(Ordering::Relaxed)
    }

    static COMPLETE: Extension = Extension {
        snapshot: Some(read),
        edit: Some(write),
    };
    static SNAPSHOT_ONLY: Extension = Extension {
        snapshot: Some(read),
        edit: None,
    };

    unsafe extern "C" fn get_extension(
        plugin: *const clap_plugin,
        id: *const c_char,
    ) -> *const c_void {
        // SAFETY: The host passes the live fixture and a static C string.
        unsafe {
            if CStr::from_ptr(id) == EXTENSION_ID {
                (*plugin).plugin_data.cast_const()
            } else {
                ptr::null()
            }
        }
    }

    fn fixture(table: Option<&'static Extension>) -> clap_plugin {
        clap_plugin {
            desc: ptr::null(),
            plugin_data: table.map_or(ptr::null_mut(), |table| {
                ptr::from_ref(table).cast_mut().cast()
            }),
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
        }
    }

    #[test]
    fn requires_both_callbacks_and_validates_bytes_and_status() {
        for table in [None, Some(&SNAPSHOT_ONLY)] {
            let plugin = fixture(table);
            assert_eq!(snapshot(&plugin), None);
            assert_eq!(edit(&plugin, &request()), None);
        }
        let plugin = fixture(Some(&COMPLETE));
        assert_eq!(snapshot(&plugin), Some(expected()));
        for mode in [1, 2] {
            SNAPSHOT_MODE.store(mode, Ordering::Relaxed);
            assert_eq!(snapshot(&plugin), None);
        }
        SNAPSHOT_MODE.store(0, Ordering::Relaxed);
        for status in [
            EditStatus::Invalid,
            EditStatus::Applied,
            EditStatus::Unchanged,
            EditStatus::Stale,
            EditStatus::Unavailable,
        ] {
            STATUS.store(status as u32, Ordering::Relaxed);
            assert_eq!(edit(&plugin, &request()), Some(status));
        }
        STATUS.store(u32::MAX, Ordering::Relaxed);
        assert_eq!(edit(&plugin, &request()), None);
        let empty = Request {
            revision: 1,
            edit: Edit::Write {
                array: 0,
                offset: 0,
                values: vec![],
            },
        };
        assert_eq!(
            edit(&plugin, &empty),
            None,
            "an unencodable request never reaches it"
        );
    }
}
