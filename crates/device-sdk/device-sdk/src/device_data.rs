//! Device data (#424) for nice-plug devices: small arrays of state values (step sequences, a
//! drawn wave) that the layout's `steps` and `sample_grid` graphs show and edit, and the actions
//! of action menus. Declare the arrays in [`crate::Panel::device_data`]; implement
//! [`DataSource`] on the instance data and register [`extension`].

use std::ffi::{CStr, c_void};
use std::ptr;

use clap_sys::plugin::clap_plugin;
use nice_plug::prelude::{ClapPlugin, PluginState};
use nice_plug::wrapper::clap::Wrapper;

pub use komponist_plugin_contract::device_data::{
    Array, EXTENSION_ID, Edit, EditStatus, MAX_EDIT_BYTES, MAX_SNAPSHOT_BYTES, Request, Snapshot,
};

/// The instance data returned by the plugin's `clap_custom_extension_data`. Both methods run on
/// the CLAP main thread, possibly while audio is processing: hand new values to the processor
/// through the device's own lock-free path.
pub trait DataSource: Send + Sync + 'static {
    /// The current values of every declared array in declaration order, each exactly its
    /// declared length, with a revision that changes with every value change.
    fn snapshot(&self) -> Snapshot;

    /// Apply one decoded edit. Return [`EditStatus::Stale`] when `request.revision` is not the
    /// current revision, [`EditStatus::Applied`] after a change (change the revision and mark
    /// the state dirty), [`EditStatus::Unchanged`] when nothing changed. An action may also set
    /// the device's own parameters through `state` (a template that sets its lane's length).
    fn edit(&self, request: &Request, state: &dyn OwnState) -> EditStatus;
}

/// The whole state of the instance an edit runs on, for an action that sets the device's own
/// parameters: change the parameters in [`OwnState::get`]'s object and hand it back to
/// [`OwnState::set`]. The wrapper applies it like a state load (waiting for an audio block in
/// flight) and asks the host to read the parameter values again, so the host's captured state
/// after the edit and its controls both have them.
pub trait OwnState {
    /// The instance's state: its parameters and persisted fields.
    fn get(&self) -> PluginState;
    /// Applies `state`; false when the wrapper rejected it or could not get exclusive access.
    fn set(&self, state: PluginState) -> bool;
}

/// [`OwnState`] of a live instance of the wrapper for `P`.
struct InstanceState<P: ClapPlugin> {
    plugin: *const clap_plugin,
    plugin_type: std::marker::PhantomData<P>,
}

impl<P: ClapPlugin> InstanceState<P> {
    fn wrapper(&self) -> &Wrapper<P> {
        // SAFETY: `plugin` is the live instance of `Wrapper<P>` whose extension table the host
        // called (checked non-null there); the wrapper stores itself as the instance's
        // `plugin_data`, as `Wrapper::with_custom_extension_data` reads it.
        unsafe { &*(*self.plugin).plugin_data.cast::<Wrapper<P>>() }
    }
}

impl<P: ClapPlugin> OwnState for InstanceState<P> {
    fn get(&self) -> PluginState {
        self.wrapper().get_state_object()
    }

    fn set(&self, mut state: PluginState) -> bool {
        self.wrapper().set_state_inner(&mut state)
    }
}

#[repr(C)]
struct Extension {
    snapshot: unsafe extern "C" fn(*const clap_plugin, *mut u8, u32) -> u32,
    edit: unsafe extern "C" fn(*const clap_plugin, *const u8, u32) -> u32,
}

/// Register the device-data callbacks for a plugin with custom data of type `D`.
pub fn extension<P: ClapPlugin, D: DataSource>(id: &CStr) -> *const c_void {
    if id != EXTENSION_ID {
        return ptr::null();
    }
    let table: &'static Extension = &Extension {
        snapshot: snapshot::<P, D>,
        edit: edit::<P, D>,
    };
    ptr::from_ref(table).cast()
}

unsafe extern "C" fn snapshot<P: ClapPlugin, D: DataSource>(
    plugin: *const clap_plugin,
    destination: *mut u8,
    capacity: u32,
) -> u32 {
    if plugin.is_null() || destination.is_null() {
        return 0;
    }
    // SAFETY: This table is registered for the initialized instance of Wrapper<P>.
    let snapshot =
        unsafe { Wrapper::<P>::with_custom_extension_data::<D, _>(plugin, |data| data.snapshot()) };
    let Some(snapshot) = snapshot else {
        return 0;
    };
    // SAFETY: The host supplies a destination writable for `capacity` bytes.
    let out = unsafe { std::slice::from_raw_parts_mut(destination, capacity as usize) };
    snapshot.encode(out).map_or(0, |len| len as u32)
}

unsafe extern "C" fn edit<P: ClapPlugin, D: DataSource>(
    plugin: *const clap_plugin,
    source: *const u8,
    length: u32,
) -> u32 {
    if plugin.is_null() || source.is_null() {
        return EditStatus::Invalid as u32;
    }
    // SAFETY: The host supplies a readable request of `length` bytes for this call.
    let bytes = unsafe { std::slice::from_raw_parts(source, length as usize) };
    let Some(request) = Request::decode(bytes) else {
        return EditStatus::Invalid as u32;
    };
    let state = InstanceState::<P> {
        plugin,
        plugin_type: std::marker::PhantomData,
    };
    // SAFETY: This table is registered for the initialized instance of Wrapper<P>.
    unsafe {
        Wrapper::<P>::with_custom_extension_data::<D, _>(plugin, |data| data.edit(&request, &state))
    }
    .unwrap_or(EditStatus::Unavailable) as u32
}
