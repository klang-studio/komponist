//! One `SPECTRUM_SOURCE` signal tap for a device with its own CLAP plugin type (#472), the path
//! [`Effect`](crate::Effect) takes for its DSP's tap: the audio thread records the mono mix of the
//! tapped signal into a [`SampleTap`] while the host leases the stream, and the host reads the
//! block's samples after `process` and draws the spectrum under a graph (`signal_taps.spectrum`
//! of an `eq` or `filter` graph).
//!
//! The device keeps a [`SpectrumTap`] in the data it returns from `clap_custom_extension_data`,
//! implements [`SpectrumSource`] for that data, records with [`SpectrumTap::record`] in `process`
//! and answers the extension with [`extension`].

use core::ffi::{CStr, c_void};
use std::marker::PhantomData;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use komponist_native_clap_sdk::signal_taps;
use komponist_processor::SampleTap;
use komponist_processor::tap::DEFAULT_CAPACITY;
use nice_plug::prelude::ClapPlugin;
use nice_plug::wrapper::clap::{Wrapper, clap_plugin};

/// The samples one host read may take from `tap`: those written since `start`, at most `out`'s
/// length and half the ring. Copies them into `out` and returns their count. RT-safe.
pub(crate) fn read_since(tap: &SampleTap, start: u64, out: &mut [f32]) -> u32 {
    let available = tap.written().saturating_sub(start) as usize;
    let count = available.min(out.len()).min(tap.capacity() / 2);
    if count > 0 && tap.read_latest(&mut out[..count]).is_some() {
        count as u32
    } else {
        0
    }
}

/// The ring of one spectrum stream and the host's current request.
#[derive(Debug)]
pub struct SpectrumTap {
    tap: SampleTap,
    /// The written count when the host began the current block.
    start: AtomicU64,
    /// The host began a block and has not read it yet.
    pending: AtomicBool,
}

impl Default for SpectrumTap {
    fn default() -> Self {
        Self::new()
    }
}

impl SpectrumTap {
    /// A tap with the default ring ([`DEFAULT_CAPACITY`] samples). Allocates: build it with the
    /// plugin instance.
    pub fn new() -> Self {
        Self {
            tap: SampleTap::new(DEFAULT_CAPACITY),
            start: AtomicU64::new(0),
            pending: AtomicBool::new(false),
        }
    }

    /// RT. Records the mono mix of one span of the tapped signal while the host leases the
    /// stream; does nothing otherwise. A block may be recorded in several spans.
    pub fn record(&self, left: &[f32], right: &[f32]) {
        if self.tap.begin(left.len().min(right.len())) {
            self.tap.push_mono(left, right);
        }
    }

    /// RT (host, before `process`). Opens the request for one block.
    fn begin(&self) {
        self.start.store(self.tap.written(), Ordering::Relaxed);
        self.tap.want_frames(signal_taps::MAX_BLOCK_SAMPLES as u32);
        self.pending.store(true, Ordering::Relaxed);
    }

    /// RT (host, after `process`). Copies the block's samples into `out` and closes the request.
    fn read(&self, out: &mut [f32]) -> u32 {
        if !self.pending.swap(false, Ordering::Relaxed) {
            return 0;
        }
        self.tap.want_frames(0);
        read_since(&self.tap, self.start.load(Ordering::Relaxed), out)
    }
}

/// The data a plugin returns from `clap_custom_extension_data`, holding its spectrum tap.
pub trait SpectrumSource: Send + Sync + 'static {
    /// The stream's key: the inventory's only entry, named by the layout's `signal_taps`.
    const KEY: &'static str;

    /// The tap.
    fn spectrum(&self) -> &SpectrumTap;
}

struct Table<P, D>(PhantomData<(P, D)>);

impl<P: ClapPlugin, D: SpectrumSource> Table<P, D> {
    const DESCRIPTOR: signal_taps::Descriptor = signal_taps::Descriptor::new(
        D::KEY,
        signal_taps::SPECTRUM_SOURCE,
        1,
        DEFAULT_CAPACITY as u32,
    );
    const EXTENSION: signal_taps::Extension = signal_taps::Extension {
        count: Some(count),
        info: Some(info::<P, D>),
        begin: Some(begin::<P, D>),
        read: Some(read::<P, D>),
    };
}

/// The signal-tap extension of a plugin `P` with custom data `D`: one spectrum stream.
pub fn extension<P: ClapPlugin, D: SpectrumSource>(id: &CStr) -> *const c_void {
    if id == signal_taps::EXTENSION_ID && signal_taps::valid_inventory(&[Table::<P, D>::DESCRIPTOR])
    {
        (&Table::<P, D>::EXTENSION as *const signal_taps::Extension).cast()
    } else {
        core::ptr::null()
    }
}

unsafe extern "C" fn count(_: *const c_void) -> u32 {
    1
}

unsafe extern "C" fn info<P: ClapPlugin, D: SpectrumSource>(
    _: *const c_void,
    index: u32,
    out: *mut signal_taps::Descriptor,
) -> u32 {
    if index != 0 || out.is_null() {
        return 0;
    }
    // SAFETY: A non-null host output points to one writable descriptor.
    unsafe { out.write(Table::<P, D>::DESCRIPTOR) };
    1
}

unsafe extern "C" fn begin<P: ClapPlugin, D: SpectrumSource>(plugin: *const c_void, mask: u32) {
    if mask & 1 == 0 {
        return;
    }
    // SAFETY: The extension is only registered for live instances of Wrapper<P> with data D.
    unsafe {
        Wrapper::<P>::with_custom_extension_data::<D, _>(plugin.cast::<clap_plugin>(), |data| {
            data.spectrum().begin()
        })
    };
}

unsafe extern "C" fn read<P: ClapPlugin, D: SpectrumSource>(
    plugin: *const c_void,
    index: u32,
    out: *mut f32,
    capacity: u32,
) -> u32 {
    if index != 0 || out.is_null() || capacity == 0 {
        return 0;
    }
    let capacity = (capacity as usize).min(signal_taps::MAX_BLOCK_SAMPLES);
    // SAFETY: A live host supplies this instance's audio handle and unique output samples.
    unsafe {
        let out = core::slice::from_raw_parts_mut(out, capacity);
        Wrapper::<P>::with_custom_extension_data::<D, _>(plugin.cast::<clap_plugin>(), |data| {
            data.spectrum().read(out)
        })
    }
    .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_block_records_only_while_the_host_asks_and_reads_once() {
        let spectrum = SpectrumTap::new();
        let mut out = [0.0; 8];
        // Nobody asked: nothing is recorded, nothing is read.
        spectrum.record(&[1.0; 4], &[1.0; 4]);
        assert_eq!(spectrum.read(&mut out), 0);
        spectrum.begin();
        // Two spans of one block, as Hexa renders around its events.
        spectrum.record(&[1.0, 0.5], &[0.0, 0.5]);
        spectrum.record(&[-1.0], &[-0.5]);
        assert_eq!(spectrum.read(&mut out), 3);
        assert_eq!(out[..3], [0.5, 0.5, -0.75]);
        // The request is closed: the next block records nothing until the host asks again.
        spectrum.record(&[1.0; 4], &[1.0; 4]);
        assert_eq!(spectrum.read(&mut out), 0);
    }
}
