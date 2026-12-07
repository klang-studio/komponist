//! Publication of JACK capture readiness, latency and discontinuities across the graph and RT threads.

use std::sync::atomic::{AtomicU32, AtomicU64, Ordering, fence};

use crate::input::MAX_INPUT_CHANNELS;

// Bounded history for aligning two differently delayed JACK ports, in frames.
pub(super) const CAPTURE_HISTORY_FRAMES: usize = 8192;

#[derive(Clone, Copy, Default)]
pub(super) struct LaneSnapshot(u64);

impl LaneSnapshot {
    pub(super) fn is_ready(self) -> bool {
        self.0 & CAPTURE_READY != 0
    }

    fn latency(self) -> Option<u32> {
        self.is_ready().then_some((self.0 >> 32) as u32)
    }
}

// Keep readiness, a pending discontinuity and the graph revision in one atomic. A
// control-thread reconciliation must never overwrite a newer capture-port event.
const CAPTURE_READY: u64 = 1;
const CAPTURE_GAP: u64 = 2;
const CAPTURE_REVISION: u32 = 4;

#[derive(Default)]
pub(super) struct CaptureLane {
    state: AtomicU64,
    // The canonical peer expected for the upcoming graph operation.
    peer: AtomicU32,
}

impl CaptureLane {
    pub(super) fn changed(&self) {
        let _ = self
            .state
            .try_update(Ordering::AcqRel, Ordering::Relaxed, |state| {
                let revision = (state as u32).wrapping_add(CAPTURE_REVISION);
                let flags = if state & (CAPTURE_READY | CAPTURE_GAP) != 0 {
                    CAPTURE_GAP
                } else {
                    0
                };
                Some((state & !u64::from(u32::MAX)) | (u64::from(revision) & !3) | flags)
            });
    }

    pub(super) fn connection_event(&self, peer: u32, connected: bool) {
        // A delayed notification for the intended initial connection cannot invalidate the
        // controller's verification. Any other connection invalidates it before the next period.
        if !connected || self.peer.load(Ordering::Acquire) != peer {
            self.changed();
        }
    }

    pub(super) fn replace_peer(&self, peer: u32) -> u32 {
        self.peer.swap(peer, Ordering::AcqRel)
    }

    pub(super) fn snapshot(&self) -> LaneSnapshot {
        LaneSnapshot(self.state.load(Ordering::Acquire))
    }

    pub(super) fn publish(&self, before: LaneSnapshot, latency: Option<u32>) -> bool {
        let before = before.0;
        let mut next = u64::from(before as u32) & !CAPTURE_READY;
        if before & CAPTURE_READY != 0 && latency.is_none() {
            next |= CAPTURE_GAP;
        }
        if let Some(latency) = latency {
            next |= (u64::from(latency) << 32) | CAPTURE_READY;
        }
        self.state
            .compare_exchange(before, next, Ordering::AcqRel, Ordering::Relaxed)
            .is_ok()
    }

    pub(super) fn take_period(&self) -> (Option<u32>, bool) {
        let mut state = self.state.load(Ordering::Acquire);
        if state & CAPTURE_GAP != 0 {
            state = self.state.fetch_and(!CAPTURE_GAP, Ordering::AcqRel);
        }
        (LaneSnapshot(state).latency(), state & CAPTURE_GAP != 0)
    }
}

#[derive(Clone, Copy)]
pub(super) struct CapturePeriod {
    pub(super) latencies: [u32; MAX_INPUT_CHANNELS],
    pub(super) available: u64,
    pub(super) discontinuous: u64,
}

impl Default for CapturePeriod {
    fn default() -> Self {
        Self {
            latencies: [0; MAX_INPUT_CHANNELS],
            available: 0,
            discontinuous: 0,
        }
    }
}

/// Shared lane state and the revision that brackets whole graph publications.
#[derive(Default)]
pub(super) struct CaptureProtocol {
    lanes: Vec<CaptureLane>,
    revision: AtomicU64,
}

impl CaptureProtocol {
    pub(super) fn new(channels: usize) -> Self {
        Self {
            lanes: (0..channels).map(|_| CaptureLane::default()).collect(),
            revision: AtomicU64::default(),
        }
    }

    pub(super) fn lanes(&self) -> &[CaptureLane] {
        &self.lanes
    }

    /// The graph thread publishes resolved latencies together. The closure must only perform
    /// bounded publication work; graph queries and repairs that can block happen before it.
    pub(super) fn publish_batch(&self, publish: impl FnOnce()) {
        self.revision.fetch_add(1, Ordering::AcqRel);
        publish();
        self.revision.fetch_add(1, Ordering::Release);
    }

    pub(super) fn begin_read(&self) -> u64 {
        self.revision.load(Ordering::Acquire)
    }

    fn read_matches(&self, before: u64) -> bool {
        fence(Ordering::Acquire);
        let after = self.revision.load(Ordering::Relaxed);
        before == after && before.is_multiple_of(2)
    }

    /// Keep the last whole latency update if this callback overlapped the control thread's
    /// publication. Never restore a lane that a graph notification just made unavailable.
    pub(super) fn finish_period(
        &self,
        before: u64,
        period: &mut CapturePeriod,
        committed: &mut CapturePeriod,
    ) {
        if self.read_matches(before) {
            *committed = *period;
        } else {
            period.available &= committed.available;
            period.latencies = committed.latencies;
        }
    }

    /// The live per-lane mask, including link changes since the last graph publication.
    pub(super) fn available_channels(&self) -> u64 {
        self.lanes
            .iter()
            .enumerate()
            .fold(0, |mask, (index, lane)| {
                mask | (u64::from(lane.snapshot().is_ready()) << index)
            })
    }

    /// Whether capture lanes `first..first + count` form a usable route from one whole graph
    /// publication. A read that overlaps a publication says no (the next poll asks again).
    pub(super) fn route_available(&self, first: u16, count: u16) -> bool {
        let first = usize::from(first);
        let end = first + usize::from(count);
        let Some(lanes) = self.lanes.get(first..end) else {
            return false;
        };
        let before = self.begin_read();
        if !before.is_multiple_of(2) {
            return false;
        }
        let states: [LaneSnapshot; 2] = std::array::from_fn(|index| {
            lanes
                .get(index)
                .map_or_else(LaneSnapshot::default, CaptureLane::snapshot)
        });
        if !self.read_matches(before) {
            return false;
        }
        match (count, states[0].latency(), states[1].latency()) {
            (1, Some(_), _) => true,
            (2, Some(left), Some(right)) => left.abs_diff(right) as usize <= CAPTURE_HISTORY_FRAMES,
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capture_uses_a_whole_latency_update_and_keeps_link_gaps_immediate() {
        let protocol = CaptureProtocol::default();
        let mut committed = CapturePeriod {
            available: 3,
            ..CapturePeriod::default()
        };
        committed.latencies[..2].copy_from_slice(&[64, 256]);
        let mut partial = committed;
        partial.latencies[0] = 128;
        let before = protocol.begin_read();
        protocol.publish_batch(|| protocol.finish_period(before, &mut partial, &mut committed));
        assert_eq!(&partial.latencies[..2], &[64, 256]);
        assert_eq!(partial.available, 3);

        let mut link_lost = partial;
        link_lost.available = 1;
        link_lost.discontinuous = 2;
        protocol.publish_batch(|| {
            protocol.finish_period(protocol.begin_read(), &mut link_lost, &mut committed);
        });
        assert_eq!((link_lost.available, link_lost.discontinuous), (1, 2));

        let mut settled = partial;
        settled.latencies[..2].copy_from_slice(&[128, 320]);
        protocol.finish_period(protocol.begin_read(), &mut settled, &mut committed);
        assert_eq!(&committed.latencies[..2], &[128, 320]);
    }

    #[test]
    fn an_updated_latency_keeps_the_same_connected_capture_continuous() {
        let lane = CaptureLane::default();
        assert!(lane.publish(lane.snapshot(), Some(64)));
        assert!(lane.publish(lane.snapshot(), Some(256)));
        assert_eq!(lane.take_period(), (Some(256), false));
        assert!(lane.publish(lane.snapshot(), None));
        assert_eq!(lane.take_period(), (None, true));
    }

    /// #279: the graph worker publishes stereo latencies inside an odd revision. A control-thread
    /// read during or across a publication must not combine one new and one old lane.
    #[test]
    fn a_stereo_route_reads_both_lanes_from_one_publication() {
        let protocol = CaptureProtocol::new(2);
        let publish = |left, right| {
            for (lane, latency) in protocol.lanes().iter().zip([left, right]) {
                assert!(lane.publish(lane.snapshot(), Some(latency)));
            }
        };
        publish(64, 128);
        assert!(protocol.route_available(0, 2));
        assert!(protocol.route_available(1, 1));
        assert!(!protocol.route_available(1, 2), "no third lane");
        // A publication in progress: the pair may be torn.
        protocol.publish_batch(|| {
            publish(9000, 9000);
            assert!(!protocol.route_available(0, 2));
            assert!(!protocol.route_available(0, 1));
            assert_eq!(protocol.available_channels(), 3);
            protocol.lanes()[0].changed();
            assert_eq!(
                protocol.available_channels(),
                0b10,
                "the live lane mask still reports link loss in lane order"
            );
            publish(9000, 9000);
        });
        assert!(protocol.route_available(0, 2));
        publish(0, 9000);
        assert!(!protocol.route_available(0, 2), "too far apart");
    }

    #[test]
    fn capture_link_loss_invalidates_an_in_flight_graph_result_and_records_a_gap() {
        let lane = CaptureLane::default();
        lane.replace_peer(7);
        assert!(lane.publish(lane.snapshot(), Some(64)));
        assert_eq!(lane.take_period(), (Some(64), false));
        lane.connection_event(7, true);
        assert_eq!(lane.take_period(), (Some(64), false), "late initial link");
        let before = lane.snapshot();
        lane.connection_event(8, true);
        assert!(!lane.publish(before, Some(64)));
        assert_eq!(lane.take_period(), (None, true), "incoming mix rejected");

        let other_lane = CaptureLane::default();
        assert!(other_lane.publish(other_lane.snapshot(), Some(256)));
        assert_eq!(other_lane.take_period(), (Some(256), false));
        assert!(lane.publish(lane.snapshot(), Some(64)));
        lane.connection_event(7, false);
        assert_eq!(lane.take_period(), (None, true));
        assert_eq!(other_lane.take_period(), (Some(256), false));
    }

    #[test]
    fn reconnected_capture_delivers_the_pending_gap_once() {
        let lane = CaptureLane::default();
        assert!(lane.publish(lane.snapshot(), Some(64)));
        lane.changed();
        let before = lane.snapshot();
        assert!(!before.is_ready());
        assert!(lane.publish(before, Some(128)));

        assert_eq!(lane.take_period(), (Some(128), true));
        assert_eq!(lane.take_period(), (Some(128), false));
    }
}
