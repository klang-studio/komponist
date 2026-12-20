//! Ordered control-thread delivery of engine, recording and device events.

use komponist_audio::{AudioState, HostKind};
use komponist_engine::automation::PluginParamBatch;
use komponist_engine::{EngineEvent, SlotId};
use komponist_model::{DeviceId, Tick, TrackId};
use komponist_plugin_manager::PluginManagerEvent;

use crate::Session;

/// Whether the drain may add to the automation pass. Discard still drains plugin
/// parameters and other events but must ignore queued writes from the discarded pass.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AutomationEvents {
    Capture,
    Discard,
}

#[derive(Debug, Clone, Copy)]
pub struct Notices {
    pub device_stream: bool,
    pub rebuilt: bool,
    pub no_realtime: bool,
    pub no_workgroup: bool,
}

/// A transport event that changes the active take.
pub enum TakeEvent<'a> {
    CountInDone(Tick),
    Interrupted {
        at: Tick,
        first_incomplete_lap: u32,
        triggering_track: Option<TrackId>,
    },
    Midi(&'a EngineEvent),
}

/// An event delivered synchronously at its point in the drain.
pub enum SessionEvent<'a> {
    /// Engine maintenance is done. MIDI and compile diagnostics are available.
    Notices(Notices),
    PluginParams {
        slot: SlotId,
        device: DeviceId,
        events: &'a PluginParamBatch,
        automation: AutomationEvents,
    },
    Automation(&'a EngineEvent),
    Take(TakeEvent<'a>),
    ProcessorFailed(SlotId),
    /// Close any old-engine capture after its last queued event, before polling devices.
    EngineRebuilt(Tick),
    Device(PluginManagerEvent),
    /// Advance capture previews and complete takes after the device events.
    AdvanceTake(Tick),
    /// The program was invalidated by the device events. Publish the client's current
    /// document and draft before processing any other work scheduled by the client.
    SyncRequired,
}

impl Session {
    /// Drains the control-thread event path for a client with a standalone session.
    pub fn poll_events(
        &mut self,
        automation: AutomationEvents,
        deliver: impl FnMut(&mut Self, SessionEvent<'_>),
    ) {
        drain(self, |session| session, automation, deliver);
    }
}

/// Drains engine and device events in transport order for a windowed or headless client.
/// The projection lets a client own the session together with its presentation or capture state.
/// Events are delivered synchronously so a handler can send commands, edit the document or
/// publish a new program before the next event is routed.
pub fn drain<C>(
    client: &mut C,
    session: impl Fn(&mut C) -> &mut Session,
    automation: AutomationEvents,
    mut deliver: impl FnMut(&mut C, SessionEvent<'_>),
) {
    let engine = session(client).engine_mut();
    let events = engine.poll_engine_events();
    let rebuilt = engine.take_rebuild_notice();
    let device_stream = matches!(
        engine.audio_state(),
        AudioState::Running { config, .. } if config.host != HostKind::Null
    );
    let notices = Notices {
        device_stream,
        rebuilt: rebuilt.is_some(),
        no_realtime: engine.take_worker_notice(),
        no_workgroup: engine.take_workgroup_notice(),
    };
    deliver(client, SessionEvent::Notices(notices));
    let playhead = session(client).engine().playhead();
    for event in &events {
        match event {
            EngineEvent::PluginParams {
                slot,
                device,
                events,
            } => deliver(
                client,
                SessionEvent::PluginParams {
                    slot: *slot,
                    device: *device,
                    events,
                    automation,
                },
            ),
            EngineEvent::AutomationTouch { .. }
            | EngineEvent::AutomationValue { .. }
            | EngineEvent::AutomationBoundary { .. }
                if automation == AutomationEvents::Capture =>
            {
                deliver(client, SessionEvent::Automation(event));
            }
            EngineEvent::ProcessorFailed { slot } => {
                deliver(client, SessionEvent::ProcessorFailed(*slot))
            }
            _ => {}
        }
        if let Some(event) = take_event(event) {
            deliver(client, SessionEvent::Take(event));
        }
    }
    if let Some(at) = rebuilt {
        deliver(client, SessionEvent::EngineRebuilt(at));
    }
    let mut recompile = false;
    for event in session(client).engine_mut().poll_device_events() {
        recompile |= matches!(
            event,
            PluginManagerEvent::LatencyChanged { .. }
                | PluginManagerEvent::ParamsChanged { .. }
                | PluginManagerEvent::StatusChanged { .. }
        );
        deliver(client, SessionEvent::Device(event));
    }
    deliver(client, SessionEvent::AdvanceTake(playhead));
    if recompile {
        session(client).engine_mut().invalidate_project();
        deliver(client, SessionEvent::SyncRequired);
    }
}

/// Translates the engine event into its take action, if any.
pub fn take_event(event: &EngineEvent) -> Option<TakeEvent<'_>> {
    Some(match *event {
        EngineEvent::CountInDone { at } => TakeEvent::CountInDone(at),
        EngineEvent::RecordingInterrupted {
            at,
            first_incomplete_lap,
            triggering_track,
        } => TakeEvent::Interrupted {
            at,
            first_incomplete_lap,
            triggering_track,
        },
        EngineEvent::RecordedNoteOn { .. }
        | EngineEvent::RecordedNoteOff { .. }
        | EngineEvent::RecordedController { .. }
        | EngineEvent::RecordingNoteLoss { .. }
        | EngineEvent::LoopWrapped { .. } => TakeEvent::Midi(event),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use komponist_engine::Command;
    use komponist_model::automation::{AutomationMode, AutomationOwner, AutomationTarget};
    use komponist_model::edits::automation as edits;
    use komponist_model::{Device, DeviceRole, Document, PluginRef, Project};
    use komponist_plugin_manager::{Catalog, DeviceStatus, ProcessorSetup};
    use komponist_processor::Processor;

    use crate::device_host::{
        AssetHost, DevicePresentationHost, DeviceStateHost, OfflineRenderHost, ParameterHost,
        PluginCatalogHost, PluginWindowHost, PresetHost, ProcessorHost,
    };
    use crate::engine_sync::EngineSync;
    use crate::recording::automation::AutomationCapture;

    use super::*;

    #[derive(Default)]
    struct Host {
        catalog: Catalog,
        pending: Rc<RefCell<Vec<PluginManagerEvent>>>,
    }

    impl ProcessorHost for Host {
        fn create_processor(
            &mut self,
            _: &Device,
            _: ProcessorSetup,
        ) -> Option<Box<dyn Processor>> {
            None
        }

        fn release(&mut self, _: DeviceId) {}

        fn status(&self, _: DeviceId) -> DeviceStatus {
            DeviceStatus::Ok
        }

        fn latency(&self, _: DeviceId) -> u32 {
            0
        }

        fn poll(&mut self) -> Vec<PluginManagerEvent> {
            std::mem::take(&mut *self.pending.borrow_mut())
        }
    }

    impl PluginCatalogHost for Host {
        fn role(&self, _: &PluginRef) -> Option<DeviceRole> {
            None
        }

        fn catalog(&self) -> &Catalog {
            &self.catalog
        }
    }

    impl ParameterHost for Host {}
    impl DeviceStateHost for Host {}
    impl PresetHost for Host {}
    impl AssetHost for Host {}
    impl OfflineRenderHost for Host {}
    impl PluginWindowHost for Host {}
    impl DevicePresentationHost for Host {}

    #[test]
    fn null_session_delivers_the_old_take_before_rebuild_and_device_poll() {
        let host = Host::default();
        let pending = Rc::clone(&host.pending);
        let engine = EngineSync::null(Box::new(host));
        let mut project = Project::new("Session event order");
        project.count_in_bars = 0;
        let mut session = Session::new(Document::new(project), engine);
        session.engine_mut().hold_engine().unwrap();
        session.sync_committed();
        let sent = session.engine().programs_sent();

        let start = Tick(480);
        session.engine_mut().send(Command::Record { from: start });
        assert!(session.engine_mut().run_held(256, &[], 0));
        let stopped_at = session.engine().playhead();
        let detached = session.engine_mut().detach().unwrap();
        session.engine_mut().recover(Some(detached));
        pending
            .borrow_mut()
            .push(PluginManagerEvent::LatencyChanged {
                device: DeviceId(1),
                latency: 24,
            });

        let mut calls = Vec::new();
        session.poll_events(AutomationEvents::Capture, |session, event| {
            calls.push(match event {
                SessionEvent::Notices(notices) => {
                    assert!(notices.rebuilt);
                    assert!(!notices.device_stream);
                    "notices"
                }
                SessionEvent::Take(TakeEvent::CountInDone(at)) => {
                    assert_eq!(at, start);
                    "count-in"
                }
                SessionEvent::EngineRebuilt(at) => {
                    assert_eq!(at, stopped_at);
                    assert_eq!(pending.borrow().len(), 1);
                    "rebuild"
                }
                SessionEvent::Device(PluginManagerEvent::LatencyChanged {
                    latency: 24, ..
                }) => "latency",
                SessionEvent::AdvanceTake(_) => "advance take",
                SessionEvent::SyncRequired => {
                    session.sync_committed();
                    "sync"
                }
                _ => panic!("unexpected routed event"),
            });
        });
        assert_eq!(
            calls,
            [
                "notices",
                "count-in",
                "rebuild",
                "latency",
                "advance take",
                "sync"
            ]
        );
        assert_eq!(session.engine().programs_sent(), sent + 1);
    }

    #[test]
    fn null_session_can_capture_automation_or_discard_the_same_event_path() {
        let owner = AutomationOwner::Master;
        let model = AutomationTarget::Pan;
        let (project, lane) =
            edits::add_lane(&Project::new("Capture"), owner, model.clone(), "Pan".into()).unwrap();
        let project = edits::set_lane_mode(&project, owner, lane, AutomationMode::Latch).unwrap();
        for automation in [AutomationEvents::Capture, AutomationEvents::Discard] {
            let mut session = Session::new(
                Document::new(project.clone()),
                EngineSync::null(Box::new(Host::default())),
            );
            session.engine_mut().hold_engine().unwrap();
            session.sync_committed();
            let target = session
                .engine()
                .program()
                .unwrap()
                .automation_target(owner, &model)
                .unwrap();
            session.engine_mut().send(Command::Play);
            assert!(session.engine_mut().run_held(256, &[], 0));
            session.engine_mut().send(Command::Touch {
                owner,
                target,
                begin: true,
            });
            session.engine_mut().send(Command::SetMasterPan(0.5));
            assert!(session.engine_mut().run_held(256, &[], 0));
            let mut pass = AutomationCapture::default();
            let mut intercepted = Default::default();
            session.poll_events(automation, |session, event| {
                if let SessionEvent::Automation(event) = event {
                    pass.capture_engine_event(
                        session.engine(),
                        session.document().project(),
                        &mut intercepted,
                        event,
                    );
                }
            });
            assert_eq!(
                pass.is_writing(owner, lane),
                automation == AutomationEvents::Capture
            );
        }
    }
}
