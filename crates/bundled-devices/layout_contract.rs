//! Common native-layout ABI checks for the bundled plugins.

use std::ffi::{c_char, c_void};
use std::ptr;
use std::sync::Arc;

use clap_sys::host::clap_host;
use clap_sys::plugin::clap_plugin;
use clap_sys::version::CLAP_VERSION;
use komponist_device_sdk::{EXTENSION_ID, NativeClapLayout};
use nice_plug::prelude::ClapPlugin;
use nice_plug::wrapper::clap::Wrapper;

unsafe extern "C" fn no_extension(_: *const clap_host, _: *const c_char) -> *const c_void {
    ptr::null()
}

unsafe extern "C" fn ignore_request(_: *const clap_host) {}

/// The host of the bundled plugins' tests: no extensions, requests ignored.
pub(crate) static HOST: clap_host = clap_host {
    clap_version: CLAP_VERSION,
    host_data: ptr::null_mut(),
    name: c"Bundled device test host".as_ptr(),
    vendor: c"klang-studio".as_ptr(),
    url: c"https://github.com/klang-studio/komponist".as_ptr(),
    version: c"1".as_ptr(),
    get_extension: Some(no_extension),
    request_restart: Some(ignore_request),
    request_process: Some(ignore_request),
    request_callback: Some(ignore_request),
};

pub(crate) struct Instance(pub(crate) *const clap_plugin);

impl Instance {
    pub(crate) fn new<P: ClapPlugin>() -> Self {
        // SAFETY: The static host remains live for the instance. Transfer the returned Arc to
        // CLAP; the destroy callback consumes it.
        unsafe {
            let wrapper = Arc::into_raw(Wrapper::<P>::new(&HOST).unwrap());
            let instance = Self((*wrapper).clap_plugin.as_ptr());
            assert!(((*instance.0).init.unwrap())(instance.0));
            instance
        }
    }
}

impl Drop for Instance {
    fn drop(&mut self) {
        // SAFETY: This Instance owns the reference transferred during construction.
        unsafe { ((*self.0).destroy.unwrap())(self.0) };
    }
}

#[repr(C)]
struct LayoutExtension {
    get_layout: unsafe extern "C" fn(*const clap_plugin, *mut u8, u32, *mut u32) -> u32,
}

fn layout_bytes(instance: &Instance) -> Vec<u8> {
    let plugin = instance.0;
    // SAFETY: The plugin is initialized and this table follows the published C layout.
    unsafe {
        let extension = ((*plugin).get_extension.unwrap())(plugin, EXTENSION_ID.as_ptr());
        assert!(!extension.is_null());
        let layout = &*extension.cast::<LayoutExtension>();
        let mut size = 0;
        assert_eq!(
            (layout.get_layout)(plugin, ptr::null_mut(), 0, &mut size),
            2
        );
        assert!((1..=komponist_device_sdk::MAX_LAYOUT_BYTES).contains(&size));
        let mut bytes = vec![0; size as usize];
        let mut written = 0;
        assert_eq!(
            (layout.get_layout)(plugin, bytes.as_mut_ptr(), size, &mut written),
            0
        );
        assert_eq!(written, size);
        bytes
    }
}

/// Check the exported native layout on two instances.
pub(crate) fn read_layout<P: NativeClapLayout>() -> serde_json::Value {
    let first = Instance::new::<P>();
    let second = Instance::new::<P>();
    let bytes = layout_bytes(&first);
    assert_eq!(bytes, layout_bytes(&second));
    let layout: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    for locale in ["en", "de"] {
        for label in ["names", "descriptions"] {
            assert!(
                layout["metadata"][label][locale]
                    .as_str()
                    .is_some_and(|text| !text.is_empty()),
                "{} has no {locale} {label} in its CLAP layout",
                P::NAME,
            );
        }
    }
    layout
}

pub(crate) fn assert_localized_bindings<P: NativeClapLayout>(count: usize) {
    let layout = read_layout::<P>();
    assert_eq!(layout["locales"], serde_json::json!(["en", "de"]));
    let ids = layout["author_ids"].as_object().unwrap();
    assert_eq!(ids.len(), count);
}
