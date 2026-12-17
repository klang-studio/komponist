//! Runtime cache of a device's data arrays (#424). There is no polling: the cache is read again
//! only while a view requests it and something may have changed it since (a load, a restore, a
//! preset, the device's own `mark_dirty`, a parameter change, an edit).

use std::sync::atomic::{AtomicU64, Ordering};

use komponist_plugin_contract::device_data::{Edit, EditStatus, MAX_EDIT_BYTES, Request, Snapshot};
use komponist_plugin_contract::native_layout::NativeLayout;

static NEXT_REVISION: AtomicU64 = AtomicU64::new(1);

#[derive(Debug)]
struct Current {
    provider_revision: u64,
    view: Snapshot,
}

#[derive(Debug)]
pub(crate) struct DataCache {
    requested: bool,
    dirty: bool,
    current: Option<Current>,
}

impl Default for DataCache {
    fn default() -> Self {
        Self {
            requested: false,
            dirty: true,
            current: None,
        }
    }
}

impl DataCache {
    /// A visible view wants the values; may be called every frame.
    pub(crate) fn request(&mut self) {
        self.requested = true;
    }

    /// Something may have changed the values; the next request reads them again.
    pub(crate) fn mark_dirty(&mut self) {
        self.dirty = true;
    }

    /// The device's values are unknown (a new instance, a restore).
    pub(crate) fn invalidate(&mut self) {
        self.current = None;
        self.dirty = true;
    }

    /// Whether to read a snapshot now: requested since the last call and possibly changed.
    /// Clears the request, and the change mark when it reads.
    pub(crate) fn due(&mut self) -> bool {
        let due = std::mem::take(&mut self.requested) && self.dirty;
        if due {
            self.dirty = false;
        }
        due
    }

    /// Stores a snapshot read from the device. One that does not match the layout's
    /// declarations counts as none. The view gets a host revision that changes whenever the
    /// provider's revision or the values change, so a revision of another instance never passes.
    pub(crate) fn report(&mut self, snapshot: Option<Snapshot>, layout: Option<&NativeLayout>) {
        let snapshot = snapshot
            .filter(|snapshot| layout.is_some_and(|layout| snapshot.matches(layout.device_data())));
        self.current = snapshot.map(|mut view| {
            let provider_revision = view.revision;
            view.revision = self
                .current
                .as_ref()
                .filter(|previous| {
                    previous.provider_revision == provider_revision
                        && previous.view.arrays == view.arrays
                })
                .map_or_else(
                    || NEXT_REVISION.fetch_add(1, Ordering::Relaxed),
                    |previous| previous.view.revision,
                );
            Current {
                provider_revision,
                view,
            }
        });
    }

    pub(crate) fn snapshot(&self) -> Option<&Snapshot> {
        self.current.as_ref().map(|current| &current.view)
    }

    /// Checks a view's edit against the declarations and the current values, and gives it the
    /// provider's revision.
    pub(crate) fn checked_edit(
        &self,
        mut request: Request,
        layout: Option<&NativeLayout>,
    ) -> Result<Request, EditStatus> {
        if request.encode(&mut [0; MAX_EDIT_BYTES]).is_none()
            || !layout.is_some_and(|layout| request.matches(layout))
        {
            return Err(EditStatus::Invalid);
        }
        let current = self.current.as_ref().ok_or(EditStatus::Unavailable)?;
        if current.view.revision != request.revision {
            return Err(EditStatus::Stale);
        }
        if let Edit::Write { array, .. } = &request.edit
            && !current.view.arrays[usize::from(*array)].editable
        {
            return Err(EditStatus::Unavailable);
        }
        request.revision = current.provider_revision;
        Ok(request)
    }
}

#[cfg(test)]
mod tests {
    use komponist_plugin_contract::device_data::Array;

    use super::*;

    const LAYOUT: &[u8] =
        include_bytes!("../../../docs/device-extensions/device-data-example.json");

    fn snapshot(layout: &NativeLayout, revision: u64) -> Snapshot {
        Snapshot {
            revision,
            arrays: layout
                .device_data()
                .iter()
                .enumerate()
                .map(|(index, declared)| Array {
                    editable: index != 2,
                    values: vec![declared.default; usize::from(declared.len)],
                })
                .collect(),
        }
    }

    #[test]
    fn reads_only_when_requested_and_changed() {
        let mut cache = DataCache::default();
        assert!(!cache.due(), "nobody asked");
        cache.request();
        assert!(cache.due());
        cache.request();
        assert!(!cache.due(), "nothing changed since");
        cache.mark_dirty();
        assert!(!cache.due(), "not requested again yet");
        cache.request();
        assert!(cache.due());
    }

    #[test]
    fn edits_need_the_shown_revision_an_editable_array_and_a_declared_target() {
        let layout = NativeLayout::parse(LAYOUT).unwrap();
        let mut cache = DataCache::default();
        let write = |revision, array| Request {
            revision,
            edit: Edit::Write {
                array,
                offset: 0,
                values: vec![1],
            },
        };
        assert_eq!(
            cache.checked_edit(write(1, 0), Some(&layout)),
            Err(EditStatus::Unavailable)
        );
        cache.report(Some(snapshot(&layout, 40)), Some(&layout));
        let shown = cache.snapshot().unwrap().revision;
        assert_eq!(
            cache
                .checked_edit(write(shown, 0), Some(&layout))
                .unwrap()
                .revision,
            40,
            "the provider gets its own revision"
        );
        assert_eq!(
            cache.checked_edit(write(shown + 1, 0), Some(&layout)),
            Err(EditStatus::Stale)
        );
        assert_eq!(
            cache.checked_edit(write(shown, 2), Some(&layout)),
            Err(EditStatus::Unavailable),
            "the grid is read-only now"
        );
        assert_eq!(
            cache.checked_edit(write(shown, 9), Some(&layout)),
            Err(EditStatus::Invalid)
        );
        let action = Request {
            revision: shown,
            edit: Edit::Action { id: 20 },
        };
        assert!(cache.checked_edit(action, Some(&layout)).is_ok());

        // The same values keep the host revision; other values or another provider revision
        // get a new one; a snapshot that does not match the declarations is none.
        cache.report(Some(snapshot(&layout, 40)), Some(&layout));
        assert_eq!(cache.snapshot().unwrap().revision, shown);
        let mut changed = snapshot(&layout, 40);
        changed.arrays[0].values[0] = 3;
        cache.report(Some(changed), Some(&layout));
        assert_ne!(cache.snapshot().unwrap().revision, shown);
        let mut wrong = snapshot(&layout, 41);
        wrong.arrays.pop();
        cache.report(Some(wrong), Some(&layout));
        assert!(cache.snapshot().is_none());
    }
}
