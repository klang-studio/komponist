//! Optional main-thread companion to CLAP note-name. Entries share the CLAP
//! index, including its port and channel. Refresh both on note_names.changed.
use serde::{Deserialize, Serialize};
use std::ffi::{CStr, c_void};

/// ID passed to CLAP get_extension.
pub const EXTENSION_ID: &CStr = c"org.klang-studio.komponist.note-metadata";

/// What happens when the key is played.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[repr(u32)]
#[serde(rename_all = "lowercase")]
pub enum NoteKind {
    /// An ordinary sounding key, also the default for plain CLAP names.
    #[default]
    Note = 0,
    /// Silent articulation selector.
    KeySwitch = 1,
}

/// Same capacity as a CLAP name, including the terminating NUL.
pub type Translation = [u8; 256];

/// Plugin-owned table. The host passes the initialized CLAP plugin, the index
/// just read via CLAP and a zeroed buffer for an optional German translation.
/// Return a NoteKind discriminant. Unknown values mean a regular note.
#[repr(C)]
pub struct NoteMetadata {
    /// Called only on the main thread.
    pub get: unsafe extern "C" fn(*const c_void, u32, *mut Translation) -> u32,
}
