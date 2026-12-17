use super::*;

use crate::Session;
use crate::device_host::{
    AssetHost, DevicePresentationHost, DeviceStateHost, OfflineRenderHost, ParameterHost,
    PluginCatalogHost, PluginWindowHost, PresetHost, ProcessorHost,
};
use komponist_engine::EngineEvent;
use komponist_engine::export::BitDepth;
use komponist_model::fixtures::demo_project;
use komponist_model::{Device, DeviceId, DeviceRole, Document, PluginRef, Tick, TickRange};
use komponist_plugin_contract::device_assets::OfflineStatus;
use komponist_plugin_manager::{
    Catalog, DeviceStatus, PluginManagerConfig, PluginManagerEvent, ProcessorSetup,
};
use komponist_processor::Processor;
use komponist_testkit::{PATIENCE, wait_for, wait_until};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::Path;
use std::rc::Rc;

use crate::device_host::PluginHost;
use crate::engine_sync::EngineSync;

fn session(dir: &Path) -> Session {
    let host = PluginHost::without_bundled_devices(PluginManagerConfig::defaults(dir));
    let mut session = Session::new(
        Document::new(Project::new("Export")),
        EngineSync::null(Box::new(host)),
    );
    session.engine_mut().hold_engine().unwrap();
    session.sync_committed();
    session
}

fn job(path: &Path) -> ExportJob {
    ExportJob {
        path: path.to_path_buf(),
        sample_rate: 44_100,
        range: 0..128,
        tail: 32,
        bit_depth: BitDepth::Float32,
        normalize: None,
        dither: false,
    }
}

fn finish(session: &mut Session) -> ExportOutcome {
    // A preparation that never answers ends the render after `READY_TIMEOUT`.
    let outcome = wait_for(
        "the export to complete",
        READY_TIMEOUT + PATIENCE,
        Duration::from_millis(1),
        || session.poll_export(),
    );
    assert!(session.export_status().is_none());
    assert!(session.poll_export().is_none());
    outcome
}

#[test]
fn renders_a_wav_and_returns_the_engine_without_an_app() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("render.wav");
    let mut session = session(temp.path());
    session.start_export(job(&path), None).unwrap();
    assert!(session.engine().is_detached());

    let ExportOutcome::Finished { result, failed } = finish(&mut session) else {
        panic!("the export worker crashed");
    };
    assert!(failed.is_empty());
    assert_eq!(result.unwrap().frames, 160);
    let wav = hound::WavReader::open(path).unwrap();
    assert_eq!(wav.duration(), 160);
    assert_eq!(wav.spec().sample_rate, 44_100);
    assert!(!session.engine().is_detached());
    assert!(session.engine_mut().run_held(1, &[], 0));
}

#[test]
fn cancelling_before_release_keeps_the_destination_and_returns_the_engine() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("existing.wav");
    std::fs::write(&path, b"previous export").unwrap();
    let mut session = session(temp.path());
    session.start_export(job(&path), None).unwrap();
    assert!(matches!(
        session.start_export(job(&path), None),
        Err(ExportStartError::AlreadyRunning)
    ));
    session.cancel_export();
    assert!(session.export_status().unwrap().cancelling);

    let ExportOutcome::Finished { result, .. } = finish(&mut session) else {
        panic!("the export worker crashed");
    };
    assert!(matches!(result, Err(ExportError::Cancelled)));
    assert_eq!(std::fs::read(path).unwrap(), b"previous export");
    assert!(!session.engine().is_detached());
    assert!(session.engine_mut().run_held(1, &[], 0));
}

#[test]
fn a_scope_from_an_old_snapshot_is_rejected_before_detaching() {
    let temp = tempfile::tempdir().unwrap();
    let (mut session, _) = hosted_demo();
    let scope = session
        .track_render(renderable_track(session.document().project()))
        .unwrap();
    session
        .replace_project(Document::new(demo_project()), None)
        .unwrap();

    assert!(matches!(
        session.start_export(job(&temp.path().join("track.wav")), Some(scope)),
        Err(ExportStartError::Track(ExportError::InvalidTrack))
    ));
    assert!(session.export_status().is_none());
    assert!(!session.engine().is_detached());
}

#[test]
fn project_replacement_waits_for_engine_return_and_discards_old_loop_events() {
    let temp = tempfile::tempdir().unwrap();
    let mut session = session(temp.path());
    let mut looping = Project::new("Looping");
    looping.loop_range = TickRange::new(Tick::ZERO, Tick(4));
    looping.loop_on = true;
    session
        .replace_project(Document::new(looping), None)
        .unwrap();
    session.sync_committed();
    session.engine_mut().send(Command::Play);
    assert!(session.engine_mut().run_held(256, &[], 0));
    let wrapped = |events: Vec<EngineEvent>| {
        events
            .iter()
            .any(|event| matches!(event, EngineEvent::LoopWrapped { .. }))
    };
    assert!(wrapped(session.engine_mut().poll_engine_events()));
    assert!(session.engine_mut().run_held(256, &[], 0));

    let path = temp.path().join("Next.komponist");
    let next = Document::new(Project::new("Next"));
    let output = job(&temp.path().join("render.wav"));
    session.start_export(output, None).unwrap();
    assert!(matches!(
        session.replace_project(next.clone(), Some(path.clone())),
        Err(AudioSystemError::Detached)
    ));
    assert_eq!(session.document().project().name, "Looping");
    assert!(session.project_path().is_none());
    session.cancel_export();
    assert!(matches!(
        finish(&mut session),
        ExportOutcome::Finished { .. }
    ));

    session.replace_project(next, Some(path.clone())).unwrap();
    assert_eq!(session.document().project().name, "Next");
    assert_eq!(session.project_path(), Some(path.as_path()));
    assert!(!wrapped(session.engine_mut().poll_engine_events()));
}

#[derive(Default)]
struct HostLog {
    explicit: Vec<DeviceId>,
    statuses: BTreeMap<DeviceId, DeviceStatus>,
    requests: Vec<(DeviceId, Option<OfflineRequest>)>,
    acknowledgements: BTreeMap<DeviceId, OfflineStatus>,
    modes: Vec<(Option<Vec<DeviceId>>, RenderMode)>,
    panic_mode: Option<RenderMode>,
}

struct Host {
    log: Rc<RefCell<HostLog>>,
    catalog: Catalog,
}

impl ProcessorHost for Host {
    fn create_processor(&mut self, _: &Device, _: ProcessorSetup) -> Option<Box<dyn Processor>> {
        None
    }

    fn release(&mut self, _: DeviceId) {}

    fn status(&self, device: DeviceId) -> DeviceStatus {
        self.log
            .borrow()
            .statuses
            .get(&device)
            .cloned()
            .unwrap_or(DeviceStatus::Ok)
    }

    fn latency(&self, _: DeviceId) -> u32 {
        0
    }

    fn poll(&mut self) -> Vec<PluginManagerEvent> {
        Vec::new()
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

impl OfflineRenderHost for Host {
    fn supports_offline_preparation(&self, device: DeviceId) -> bool {
        self.log.borrow().explicit.contains(&device)
    }

    fn set_offline_preparation(&mut self, device: DeviceId, request: Option<OfflineRequest>) {
        self.log.borrow_mut().requests.push((device, request));
    }

    fn offline_preparation_status(&self, device: DeviceId) -> Option<OfflineStatus> {
        self.log.borrow().acknowledgements.get(&device).copied()
    }

    fn set_render_mode(&mut self, mode: RenderMode) {
        self.record_mode(None, mode);
    }

    fn set_selected_render_mode(&mut self, devices: &[DeviceId], mode: RenderMode) {
        self.record_mode(Some(devices.to_vec()), mode);
    }
}

impl Host {
    fn record_mode(&self, devices: Option<Vec<DeviceId>>, mode: RenderMode) {
        let mut log = self.log.borrow_mut();
        log.modes.push((devices, mode));
        assert_ne!(log.panic_mode, Some(mode), "test render mode panic");
    }
}

impl ParameterHost for Host {}
impl DeviceStateHost for Host {}
impl PresetHost for Host {}
impl AssetHost for Host {}
impl PluginWindowHost for Host {}
impl DevicePresentationHost for Host {}

fn hosted_demo() -> (Session, Rc<RefCell<HostLog>>) {
    let log = Rc::new(RefCell::new(HostLog::default()));
    let host = Host {
        log: Rc::clone(&log),
        catalog: Catalog::default(),
    };
    let mut session = Session::new(
        Document::new(demo_project()),
        EngineSync::null(Box::new(host)),
    );
    session.engine_mut().hold_engine().unwrap();
    (session, log)
}

fn renderable_track(project: &Project) -> komponist_model::TrackId {
    project
        .tracks
        .iter()
        .find(|track| {
            TrackExport::new(project, track.id).is_ok_and(|scope| scope.devices().next().is_some())
        })
        .unwrap()
        .id
}

fn wait_for_requests(session: &mut Session, log: &RefCell<HostLog>, count: usize) {
    wait_until(
        "an offline preparation request",
        PATIENCE,
        Duration::from_millis(1),
        || {
            if log.borrow().requests.len() >= count {
                return true;
            }
            assert!(
                session.poll_export().is_none(),
                "render finished before sending a request"
            );
            false
        },
    );
}

#[test]
fn wav_waits_for_acknowledgement_and_clears_the_request_before_reattaching() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("render.wav");
    let (mut session, log) = hosted_demo();
    let device = session.document().project().tracks[0].channel.devices[0].id;
    log.borrow_mut().explicit.push(device);
    session.start_export(job(&path), None).unwrap();
    wait_for_requests(&mut session, &log, 1);

    assert!(session.export_status().unwrap().awaiting_release);
    assert!(!path.exists());
    let request = log.borrow().requests[0].1.unwrap();
    assert_ne!(request.id, 0);
    assert_eq!(request.sample_rate, 44_100.0);
    assert_eq!(request.tempo, session.document().project().tempo.bpm);
    assert_eq!(log.borrow().modes, vec![(None, RenderMode::Offline)]);

    log.borrow_mut()
        .acknowledgements
        .insert(device, OfflineStatus::Ready);
    assert!(matches!(
        finish(&mut session),
        ExportOutcome::Finished { result: Ok(_), .. }
    ));
    assert!(path.exists());
    assert!(!session.engine().is_detached());
    let log = log.borrow();
    assert_eq!(log.requests, vec![(device, Some(request)), (device, None)]);
    assert_eq!(
        log.modes,
        vec![(None, RenderMode::Offline), (None, RenderMode::Realtime)]
    );
}

#[test]
fn a_late_ready_device_gets_its_own_request_before_wav_rendering() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("render.wav");
    let (mut session, log) = hosted_demo();
    let project = session.document().project();
    let first = project.tracks[0].channel.devices[0].id;
    let late = project.tracks[1].channel.devices[0].id;
    {
        let mut host = log.borrow_mut();
        host.explicit = vec![first, late];
        host.statuses.insert(late, DeviceStatus::Loading);
        host.acknowledgements.insert(first, OfflineStatus::Ready);
    }
    session.start_export(job(&path), None).unwrap();
    wait_for_requests(&mut session, &log, 1);
    assert!(session.export_status().unwrap().awaiting_release);
    assert_eq!(log.borrow().requests[0].0, first);

    log.borrow_mut().statuses.insert(late, DeviceStatus::Ok);
    wait_for_requests(&mut session, &log, 2);
    assert!(session.export_status().unwrap().awaiting_release);
    assert!(!path.exists());
    let request = log.borrow().requests[0].1.unwrap();
    assert_eq!(log.borrow().requests[1], (late, Some(request)));

    log.borrow_mut()
        .acknowledgements
        .insert(late, OfflineStatus::Ready);
    assert!(matches!(
        finish(&mut session),
        ExportOutcome::Finished { result: Ok(_), .. }
    ));
    assert_eq!(
        log.borrow().requests,
        vec![
            (first, Some(request)),
            (late, Some(request)),
            (first, None),
            (late, None),
        ]
    );
}

#[test]
fn flatten_limits_preparation_to_its_scope_and_clears_requests_on_timeout() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("flatten.wav");
    let (mut session, log) = hosted_demo();
    let project = session.document().project();
    let track = session.track_render(renderable_track(project)).unwrap();
    let selected: Vec<_> = track.scope().devices().collect();
    let device = selected[0];
    let unrelated = project
        .tracks
        .iter()
        .flat_map(|track| &track.channel.devices)
        .find(|device| !selected.contains(&device.id))
        .unwrap()
        .id;
    log.borrow_mut().explicit = vec![device, unrelated];

    session.start_export(job(&path), Some(track)).unwrap();
    wait_for_requests(&mut session, &log, 1);
    assert!(matches!(
        finish(&mut session),
        ExportOutcome::Finished { result: Err(ExportError::DeviceFailed(id)), .. } if id == device
    ));
    assert!(!path.exists());
    assert!(!session.engine().is_detached());
    let log = log.borrow();
    assert_eq!(log.requests.len(), 2);
    assert_eq!(log.requests[0].0, device);
    assert_eq!(log.requests[1], (device, None));
    assert_eq!(
        log.modes,
        vec![
            (Some(selected.clone()), RenderMode::Offline),
            (Some(selected), RenderMode::Realtime),
        ]
    );
}

#[test]
fn wav_can_render_without_a_missing_device_that_flatten_requires() {
    let temp = tempfile::tempdir().unwrap();
    let (mut session, log) = hosted_demo();
    let track = session
        .track_render(renderable_track(session.document().project()))
        .unwrap();
    let device = track.scope().devices().next().unwrap();
    log.borrow_mut()
        .statuses
        .insert(device, DeviceStatus::Missing);

    session
        .start_export(job(&temp.path().join("song.wav")), None)
        .unwrap();
    assert!(matches!(
        finish(&mut session),
        ExportOutcome::Finished { result: Ok(_), .. }
    ));

    let path = temp.path().join("track.wav");
    session.start_export(job(&path), Some(track)).unwrap();
    assert!(matches!(
        finish(&mut session),
        ExportOutcome::Finished { result: Err(ExportError::DeviceFailed(id)), .. } if id == device
    ));
    assert!(!path.exists());
    assert!(!session.engine().is_detached());
}

#[test]
fn cancelling_with_a_posted_request_clears_it_and_restores_realtime() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("render.wav");
    let (mut session, log) = hosted_demo();
    let device = session.document().project().tracks[0].channel.devices[0].id;
    log.borrow_mut().explicit.push(device);
    session.start_export(job(&path), None).unwrap();
    wait_for_requests(&mut session, &log, 1);
    session.cancel_export();

    assert!(matches!(
        finish(&mut session),
        ExportOutcome::Finished {
            result: Err(ExportError::Cancelled),
            ..
        }
    ));
    assert_eq!(log.borrow().requests.last(), Some(&(device, None)));
    assert_eq!(
        log.borrow().modes.last(),
        Some(&(None, RenderMode::Realtime))
    );
    assert!(!session.engine().is_detached());
    assert!(!path.exists());
}

#[test]
fn a_host_panic_at_start_restores_realtime_mode_and_the_engine() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("render.wav");
    let (mut session, log) = hosted_demo();
    log.borrow_mut().panic_mode = Some(RenderMode::Offline);

    assert!(catch_unwind(AssertUnwindSafe(|| session.start_export(job(&path), None))).is_err());
    assert_eq!(
        log.borrow().modes,
        vec![(None, RenderMode::Offline), (None, RenderMode::Realtime)]
    );
    assert!(!path.exists());
    assert!(session.export_status().is_none());
    assert!(!session.engine().is_detached());
    assert!(session.engine_mut().run_held(1, &[], 0));
}

#[test]
fn a_host_panic_at_completion_still_returns_the_engine() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("render.wav");
    let (mut session, log) = hosted_demo();
    log.borrow_mut().panic_mode = Some(RenderMode::Realtime);
    session.start_export(job(&path), None).unwrap();

    assert!(catch_unwind(AssertUnwindSafe(|| finish(&mut session))).is_err());
    assert_eq!(
        log.borrow().modes.last(),
        Some(&(None, RenderMode::Realtime))
    );
    assert!(path.exists());
    assert!(session.export_status().is_none());
    assert!(!session.engine().is_detached());
    assert!(session.engine_mut().run_held(1, &[], 0));
}
