//! Bounded control-thread snapshots and edits of a device's small data arrays (#424): step
//! sequences, a drawn wave. The native layout declares the arrays and the action menus; this
//! extension carries their values and the edits. Both callbacks are CLAP `[main-thread]` and may
//! run while audio is processing; the device hands its new values to its processor itself.

use std::ffi::{CStr, c_void};

use serde::{Deserialize, Serialize};

use crate::native_layout::{DataArray, NativeLayout, Widget};
use crate::waveform_markers::{bounded_list, decode, encode};

pub use crate::native_layout::{MAX_DATA_ARRAYS, MAX_DATA_TOTAL_VALUES, MAX_DATA_VALUES};
/// The edit outcome codes and the captured result are shared with the waveform-marker extension.
pub use crate::waveform_markers::{EditResult, EditStatus, MAX_STATE_BYTES};

pub const EXTENSION_ID: &CStr = c"org.klang-studio.komponist.device-data";
/// Largest encoded snapshot: every declared value at its widest encoding plus headers.
pub const MAX_SNAPSHOT_BYTES: usize = 4096;
/// Largest encoded request: one write of a whole array.
pub const MAX_EDIT_BYTES: usize = 1024;

/// Plugin-owned immutable CLAP extension table. The opaque argument is the CLAP plugin pointer.
#[repr(C)]
pub struct Extension {
    /// Writes the current [`Snapshot`] into the buffer and returns its length; 0 when there is
    /// none or it does not fit.
    pub snapshot: Option<unsafe extern "C" fn(*const c_void, *mut u8, u32) -> u32>,
    /// Applies one encoded [`Request`] and returns an [`EditStatus`].
    pub edit: Option<unsafe extern "C" fn(*const c_void, *const u8, u32) -> u32>,
}

/// The values of every declared array, in the order of the layout's `device_data`.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
pub struct Snapshot {
    /// Changes with every value change: an edit, a state load, a preset, the device's own GUI.
    pub revision: u64,
    #[serde(deserialize_with = "bounded_list::<_, _, MAX_DATA_ARRAYS>")]
    pub arrays: Vec<Array>,
}

/// One array's values.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
pub struct Array {
    /// The device accepts writes to this array now.
    pub editable: bool,
    /// Exactly the declared length, each value inside the declared domain.
    #[serde(deserialize_with = "bounded_list::<_, _, MAX_DATA_VALUES>")]
    pub values: Vec<i16>,
}

/// One edit against the revision the user saw.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
pub struct Request {
    pub revision: u64,
    pub edit: Edit,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
pub enum Edit {
    /// Replace one contiguous range of an array.
    Write {
        array: u8,
        offset: u16,
        #[serde(deserialize_with = "bounded_list::<_, _, MAX_DATA_VALUES>")]
        values: Vec<i16>,
    },
    /// Run an action from one of the layout's action menus.
    Action { id: u32 },
}

impl Snapshot {
    fn bounded(&self) -> bool {
        self.arrays.len() <= MAX_DATA_ARRAYS
            && self
                .arrays
                .iter()
                .all(|a| a.values.len() <= MAX_DATA_VALUES)
            && self.arrays.iter().map(|a| a.values.len()).sum::<usize>() <= MAX_DATA_TOTAL_VALUES
    }

    /// Whether the snapshot has the shape and the domains of `declared`.
    pub fn matches(&self, declared: &[DataArray]) -> bool {
        self.arrays.len() == declared.len()
            && self.arrays.iter().zip(declared).all(|(array, declared)| {
                array.values.len() == usize::from(declared.len)
                    && array
                        .values
                        .iter()
                        .all(|value| (declared.min..=declared.max).contains(value))
            })
    }

    pub fn encode(&self, out: &mut [u8]) -> Option<usize> {
        encode(self, self.bounded(), MAX_SNAPSHOT_BYTES, out)
    }

    pub fn decode(bytes: &[u8]) -> Option<Self> {
        decode(bytes, MAX_SNAPSHOT_BYTES, Self::bounded)
    }
}

impl Request {
    fn bounded(&self) -> bool {
        match &self.edit {
            Edit::Write {
                array,
                offset,
                values,
            } => {
                usize::from(*array) < MAX_DATA_ARRAYS
                    && !values.is_empty()
                    && usize::from(*offset) + values.len() <= MAX_DATA_VALUES
            }
            Edit::Action { .. } => true,
        }
    }

    /// Whether the edit addresses a declared array range with values in its domain, or an
    /// action of one of the layout's menus.
    pub fn matches(&self, layout: &NativeLayout) -> bool {
        match &self.edit {
            Edit::Write {
                array,
                offset,
                values,
            } => layout
                .device_data()
                .get(usize::from(*array))
                .is_some_and(|declared| {
                    !values.is_empty()
                        && usize::from(*offset) + values.len() <= usize::from(declared.len)
                        && values
                            .iter()
                            .all(|value| (declared.min..=declared.max).contains(value))
                }),
            Edit::Action { id } => layout
                .pages
                .iter()
                .flat_map(|page| &page.cells)
                .filter(|cell| cell.widget == Widget::ActionMenu)
                .flat_map(|cell| cell.actions.iter().flatten())
                .any(|action| action.id == *id),
        }
    }

    pub fn encode(&self, out: &mut [u8]) -> Option<usize> {
        encode(self, self.bounded(), MAX_EDIT_BYTES, out)
    }

    pub fn decode(bytes: &[u8]) -> Option<Self> {
        decode(bytes, MAX_EDIT_BYTES, Self::bounded)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LAYOUT: &[u8] =
        include_bytes!("../../../docs/clap-device-layout/device-data-example.json");

    fn full() -> Snapshot {
        // Every array at the maximum length, every value at its widest encoding.
        Snapshot {
            revision: u64::MAX,
            arrays: (0..4)
                .map(|i| Array {
                    editable: i % 2 == 0,
                    values: vec![i16::MIN; MAX_DATA_VALUES],
                })
                .collect(),
        }
    }

    #[test]
    fn the_largest_snapshot_and_request_fit_their_buffers() {
        let snapshot = full();
        let mut out = [0; MAX_SNAPSHOT_BYTES];
        let len = snapshot.encode(&mut out).unwrap();
        assert_eq!(Snapshot::decode(&out[..len]), Some(snapshot));
        let request = Request {
            revision: u64::MAX,
            edit: Edit::Write {
                array: (MAX_DATA_ARRAYS - 1) as u8,
                offset: 0,
                values: vec![i16::MIN; MAX_DATA_VALUES],
            },
        };
        let mut out = [0; MAX_EDIT_BYTES];
        let len = request.encode(&mut out).unwrap();
        assert_eq!(Request::decode(&out[..len]), Some(request));
    }

    #[test]
    fn oversized_and_trailing_bytes_are_rejected() {
        let mut snapshot = full();
        snapshot.arrays.push(Array {
            editable: true,
            values: vec![0],
        });
        assert!(snapshot.encode(&mut [0; MAX_SNAPSHOT_BYTES]).is_none());
        assert!(Snapshot::decode(&postcard::to_stdvec(&snapshot).unwrap()).is_none());
        let long = Snapshot {
            revision: 1,
            arrays: vec![Array {
                editable: true,
                values: vec![0; MAX_DATA_VALUES + 1],
            }],
        };
        assert!(Snapshot::decode(&postcard::to_stdvec(&long).unwrap()).is_none());
        let many = Snapshot {
            revision: 1,
            arrays: (0..MAX_DATA_ARRAYS)
                .map(|_| Array {
                    editable: true,
                    values: vec![0; MAX_DATA_VALUES / 2],
                })
                .collect(),
        };
        assert!(Snapshot::decode(&postcard::to_stdvec(&many).unwrap()).is_none());
        let mut bytes = postcard::to_stdvec(&Request {
            revision: 1,
            edit: Edit::Action { id: 7 },
        })
        .unwrap();
        bytes.push(0);
        assert!(Request::decode(&bytes).is_none());
        for (offset, values) in [(0, vec![]), (MAX_DATA_VALUES as u16, vec![1])] {
            let request = Request {
                revision: 1,
                edit: Edit::Write {
                    array: 0,
                    offset,
                    values,
                },
            };
            assert!(request.encode(&mut [0; MAX_EDIT_BYTES]).is_none());
            assert!(Request::decode(&postcard::to_stdvec(&request).unwrap()).is_none());
        }
    }

    #[test]
    fn snapshots_and_requests_are_checked_against_the_declarations() {
        let layout = NativeLayout::parse(LAYOUT).unwrap();
        let mut snapshot = Snapshot {
            revision: 3,
            arrays: layout
                .device_data()
                .iter()
                .map(|declared| Array {
                    editable: true,
                    values: vec![declared.default; usize::from(declared.len)],
                })
                .collect(),
        };
        assert!(snapshot.matches(layout.device_data()));
        snapshot.arrays[1].values[0] = 8;
        assert!(!snapshot.matches(layout.device_data()), "outside −8…7");
        snapshot.arrays[1].values[0] = 0;
        snapshot.arrays[2].values.pop();
        assert!(
            !snapshot.matches(layout.device_data()),
            "shorter than declared"
        );
        snapshot.arrays.truncate(2);
        assert!(!snapshot.matches(layout.device_data()), "fewer arrays");

        let write = |array, offset, values: Vec<i16>| Request {
            revision: 3,
            edit: Edit::Write {
                array,
                offset,
                values,
            },
        };
        assert!(write(0, 14, vec![15, 0]).matches(&layout));
        assert!(
            !write(0, 15, vec![15, 0]).matches(&layout),
            "past the length"
        );
        assert!(
            !write(0, 0, vec![16]).matches(&layout),
            "outside the domain"
        );
        assert!(!write(4, 0, vec![0]).matches(&layout), "no fifth array");
        let action = |id| Request {
            revision: 3,
            edit: Edit::Action { id },
        };
        assert!(action(20).matches(&layout));
        assert!(action(100).matches(&layout), "a menu on another page");
        assert!(!action(3).matches(&layout));
    }
}
