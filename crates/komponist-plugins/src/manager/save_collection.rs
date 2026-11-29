//! Collecting plug-in states for a project save without blocking the caller (#279).
//!
//! A [`StateRound`] asks running devices for their state under one deadline and takes the
//! answers in non-blocking passes. A [`SaveCollection`] runs rounds until every device whose
//! persistent edit needs a fresh state has answered, or the deadline passes. The blocking
//! [`PluginManager::snapshot_states`] and [`PluginManager::snapshot_for_save`] wait between the
//! passes; [`PluginManager::begin_snapshot_for_save`] and
//! [`PluginManager::poll_snapshot_for_save`] let the UI thread take one pass per frame.
//!
//! While a save collection runs, answers to its requests that [`PluginManager::poll`] or another
//! round reads go to the collection, not out as `StateSnapshot` events.

use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

use komponist_model::DeviceId;
use komponist_model::project::SavedPluginState;
#[cfg(unix)]
use rustix::event::{PollFd, PollFlags, Timespec};

use super::{DeviceSnapshots, PluginManager, PluginManagerEvent, SaveSnapshots};
use crate::bridge::{Bridge, Collected, StatePurpose};
use crate::direct_device::DirectDevice;

/// How long a save waits before it asks a device with an unsaved persistent edit again.
const SAVE_RETRY: Duration = Duration::from_millis(30);

/// Longest single wait of a blocking round, so a closed bridge is noticed.
const ROUND_WAIT: Duration = Duration::from_millis(50);

/// One request per running device, all under one deadline.
#[derive(Debug)]
pub(super) struct StateRound {
    deadline: Instant,
    /// Bridged devices and the request their answer carries.
    waiting: BTreeMap<DeviceId, u32>,
    direct_waiting: BTreeSet<DeviceId>,
    states: DeviceSnapshots,
}

impl StateRound {
    /// Takes `state` if it answers this round's request of `device`; gives it back otherwise.
    fn accept(
        &mut self,
        device: DeviceId,
        answer: u32,
        state: SavedPluginState,
    ) -> Result<(), SavedPluginState> {
        if self.waiting.get(&device) != Some(&answer) {
            return Err(state);
        }
        self.waiting.remove(&device);
        self.states.push((device, state));
        Ok(())
    }

    fn is_answered(&self) -> bool {
        self.waiting.is_empty() && self.direct_waiting.is_empty()
    }
}

/// The states a save writes, collected over one or more rounds.
#[derive(Debug)]
pub(super) struct SaveCollection {
    deadline: Instant,
    /// Devices this collection covers; `None` covers every device.
    devices: Option<BTreeSet<DeviceId>>,
    expected: BTreeSet<DeviceId>,
    required: BTreeSet<DeviceId>,
    state_change_pending: BTreeSet<DeviceId>,
    captured: DeviceSnapshots,
    round: Option<StateRound>,
    /// When the next round asks the still required devices again.
    next_round: Option<Instant>,
}

impl SaveCollection {
    fn includes(&self, device: DeviceId) -> bool {
        self.devices
            .as_ref()
            .is_none_or(|devices| devices.contains(&device))
    }
}

/// Hands `state` to the round in flight of `save` if it answers that round's request.
pub(super) fn accept_save_answer(
    save: Option<&mut SaveCollection>,
    device: DeviceId,
    answer: u32,
    state: SavedPluginState,
) -> Result<(), SavedPluginState> {
    match save.and_then(|save| save.round.as_mut()) {
        Some(round) => round.accept(device, answer, state),
        None => Err(state),
    }
}

impl PluginManager {
    /// Starts collecting the states a project save writes; never waits. Devices that do not
    /// answer within `timeout` are left out as in [`Self::snapshot_for_save`]. A collection begun
    /// before is given up (its late answers arrive as `StateSnapshot` events).
    pub fn begin_snapshot_for_save(&mut self, timeout: Duration) {
        self.abandon_save_collection();
        let collection = self.begin_save_collection(timeout, None);
        self.save = Some(collection);
    }

    /// One non-blocking pass over the collection [`Self::begin_snapshot_for_save`] started: the
    /// outcome once every awaited device answered or the timeout passed, else `None`. Also `None`
    /// without a collection.
    pub fn poll_snapshot_for_save(&mut self) -> Option<SaveSnapshots> {
        let mut collection = self.save.take()?;
        if self.step_save_collection(&mut collection) {
            Some(self.finish_save_collection(collection))
        } else {
            self.save = Some(collection);
            None
        }
    }

    /// Whether a save collection waits for answers.
    pub fn snapshot_for_save_pending(&self) -> bool {
        self.save.is_some()
    }

    fn abandon_save_collection(&mut self) {
        if let Some(round) = self.save.take().and_then(|collection| collection.round) {
            self.finish_state_round(round);
        }
    }

    pub(super) fn snapshot_for_save_if(
        &mut self,
        timeout: Duration,
        devices: Option<BTreeSet<DeviceId>>,
    ) -> SaveSnapshots {
        let mut collection = self.begin_save_collection(timeout, devices);
        while !self.step_save_collection(&mut collection) {
            match (&collection.round, collection.next_round) {
                (Some(round), _) => self.wait_state_round(round),
                (None, Some(at)) => {
                    std::thread::sleep(at.saturating_duration_since(Instant::now()));
                }
                (None, None) => {}
            }
        }
        self.finish_save_collection(collection)
    }

    fn begin_save_collection(
        &mut self,
        timeout: Duration,
        devices: Option<BTreeSet<DeviceId>>,
    ) -> SaveCollection {
        let mut collection = SaveCollection {
            deadline: Instant::now() + timeout,
            devices,
            expected: BTreeSet::new(),
            required: BTreeSet::new(),
            state_change_pending: BTreeSet::new(),
            captured: Vec::new(),
            round: None,
            next_round: None,
        };
        collection.state_change_pending = self
            .pending_live_state_commits()
            .filter(|&device| collection.includes(device))
            .collect();
        for (&device, bridge) in &self.bridges {
            if !collection.includes(device) {
                continue;
            }
            if bridge.is_editing_waveform_markers()
                || bridge.is_loading_clap_preset()
                || collection.state_change_pending.contains(&device)
            {
                collection.state_change_pending.insert(device);
                continue;
            }
            if bridge.expects_snapshot_for_save() {
                collection.expected.insert(device);
            }
            if bridge.needs_snapshot_for_save() {
                collection.required.insert(device);
            }
        }
        for (&device, direct) in &self.direct {
            if !collection.includes(device) {
                continue;
            }
            if direct.is_editing_waveform_markers()
                || direct.is_loading_clap_preset()
                || collection.state_change_pending.contains(&device)
            {
                collection.state_change_pending.insert(device);
                continue;
            }
            if direct.can_snapshot() {
                collection.expected.insert(device);
            }
            if direct.needs_snapshot() {
                collection.required.insert(device);
            }
        }
        collection.round = Some(self.start_state_round(collection.deadline, |device| {
            collection.includes(device) && !collection.state_change_pending.contains(&device)
        }));
        collection
    }

    /// One non-blocking pass; `true` once the collection is complete.
    fn step_save_collection(&mut self, collection: &mut SaveCollection) -> bool {
        loop {
            if let Some(round) = collection.round.as_mut() {
                if !self.poll_state_round(round) {
                    return false;
                }
                let round = collection.round.take().expect("polled round");
                let states = self.finish_state_round(round);
                for (device, _) in &states {
                    collection.expected.remove(device);
                    collection.required.remove(device);
                }
                collection.captured.extend(states);
                let now = Instant::now();
                if now >= collection.deadline
                    || !collection.required.iter().any(|device| {
                        self.bridges.get(device).is_some_and(Bridge::is_running)
                            || self
                                .direct
                                .get(device)
                                .is_some_and(DirectDevice::needs_snapshot)
                    })
                {
                    return true;
                }
                collection.next_round = Some(now + (collection.deadline - now).min(SAVE_RETRY));
            }
            match collection.next_round {
                Some(at) if Instant::now() >= at => {
                    collection.next_round = None;
                    let required = &collection.required;
                    collection.round =
                        Some(self.start_state_round(collection.deadline, |device| {
                            required.contains(&device)
                        }));
                }
                _ => return false,
            }
        }
    }

    fn finish_save_collection(&mut self, collection: SaveCollection) -> SaveSnapshots {
        let SaveCollection {
            devices,
            mut expected,
            mut required,
            mut state_change_pending,
            mut captured,
            ..
        } = collection;
        // A capture can service a plugin-side preset load or another state commit. Those
        // events still await the app, so this capture cannot safely replace the document state.
        state_change_pending.extend(self.pending_live_state_commits().filter(|device| {
            devices
                .as_ref()
                .is_none_or(|devices| devices.contains(device))
        }));
        captured.retain(|(device, _)| !state_change_pending.contains(device));
        captured.sort_by_key(|(device, _)| *device);
        required.append(&mut state_change_pending);
        expected.retain(|device| !required.contains(device));
        SaveSnapshots {
            captured,
            unavailable: expected.into_iter().collect(),
            blocked: required.into_iter().collect(),
        }
    }

    pub(super) fn snapshot_states_if(
        &mut self,
        timeout: Duration,
        include: impl Fn(DeviceId) -> bool,
    ) -> DeviceSnapshots {
        let mut round = self.start_state_round(Instant::now() + timeout, include);
        while !self.poll_state_round(&mut round) {
            self.wait_state_round(&round);
        }
        self.finish_state_round(round)
    }

    fn start_state_round(
        &mut self,
        deadline: Instant,
        include: impl Fn(DeviceId) -> bool,
    ) -> StateRound {
        let waiting = self
            .bridges
            .iter_mut()
            .filter(|&(&device, _)| include(device))
            .filter_map(|(&device, bridge)| {
                Some((
                    device,
                    bridge.request_state(StatePurpose::Collect, Some(deadline))?,
                ))
            })
            .collect();
        let direct_waiting = self
            .direct
            .iter()
            .filter(|&(&device, direct)| include(device) && direct.awaits_snapshot())
            .map(|(&device, _)| device)
            .collect();
        StateRound {
            deadline,
            waiting,
            direct_waiting,
            states: Vec::new(),
        }
    }

    /// One non-blocking pass over `round`; `true` once it is answered or its deadline passed.
    fn poll_state_round(&mut self, round: &mut StateRound) -> bool {
        if round.is_answered() {
            return true;
        }
        round.direct_waiting.retain(|device| {
            let Some(direct) = self.direct.get_mut(device) else {
                return false;
            };
            direct.service(*device, &mut self.pending);
            if let Some(state) = direct.capture() {
                round.states.push((*device, state));
                false
            } else {
                direct.awaits_snapshot()
            }
        });
        // A device removed meanwhile does not answer.
        round
            .waiting
            .retain(|device, _| self.bridges.contains_key(device));
        let mut collected: Vec<Collected> = Vec::new();
        for (&device, bridge) in &mut self.bridges {
            let Some(&request) = round.waiting.get(&device) else {
                continue;
            };
            bridge.poll(&mut self.pending, &mut collected);
            for (answer, state) in collected.drain(..) {
                let Err(state) = round.accept(device, answer, state) else {
                    continue;
                };
                // The answer of a save collection that waits meanwhile, or of a round that gave
                // up on it.
                if let Err(state) = accept_save_answer(self.save.as_mut(), device, answer, state) {
                    self.pending
                        .push(PluginManagerEvent::StateSnapshot { device, state });
                }
            }
            if !bridge.is_running() || !bridge.state_request_pending(request) {
                round.waiting.remove(&device);
            }
        }
        round.is_answered() || Instant::now() >= round.deadline
    }

    /// Blocks until a bridge of `round` may have answered, at most [`ROUND_WAIT`].
    fn wait_state_round(&self, round: &StateRound) {
        let wait = round
            .deadline
            .saturating_duration_since(Instant::now())
            .min(ROUND_WAIT);
        #[cfg(unix)]
        {
            let mut fds: Vec<PollFd<'_>> = round
                .waiting
                .keys()
                .filter_map(|device| self.bridges.get(device))
                .map(|bridge| PollFd::from_borrowed_fd(bridge.socket(), PollFlags::IN))
                .collect();
            let ts = Timespec {
                tv_sec: wait.as_secs() as i64,
                tv_nsec: i64::from(wait.subsec_nanos()),
            };
            let _ = rustix::event::poll(&mut fds, Some(&ts));
        }
        // Windows: a pipe cannot be waited on for "readable"; look again shortly.
        #[cfg(windows)]
        std::thread::sleep(wait.min(Duration::from_millis(1)));
    }

    fn finish_state_round(&mut self, round: StateRound) -> DeviceSnapshots {
        let StateRound {
            waiting,
            mut states,
            ..
        } = round;
        for (device, request) in waiting {
            if let Some(bridge) = self.bridges.get_mut(&device) {
                // Report a late answer in wire order with any newer device state commits.
                bridge.report_late_snapshot_as_event(request);
            }
        }
        states.sort_by_key(|(device, _)| *device);
        states
    }
}
