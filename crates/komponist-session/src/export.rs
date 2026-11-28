//! Control-thread runtime for a detached, asynchronous offline render.

use std::io;
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use komponist_audio::AudioError;
use komponist_engine::export::{
    ExportError, ExportJob, ExportReport, Progress, TrackExport, export, export_track, recompile,
};
use komponist_engine::{Command, Program, SlotId};
use komponist_ipc::RenderMode;
use komponist_model::{Project, TrackId};

use crate::Session;
use crate::device_host::{DeviceHost, OfflineRenderHost};
use crate::engine_sync::DetachedEngine;

/// The render could not take ownership of the engine.
#[derive(Debug)]
pub enum ExportStartError {
    /// The session is already running an export.
    AlreadyRunning,
    /// The requested track cannot be rendered from the current project.
    Track(ExportError),
    /// The session has no compiled program.
    NoProgram,
    /// The render thread could not start.
    Spawn(io::Error),
    /// The stream could not hand over its engine.
    Detach(AudioError),
    /// The thread stopped before it could receive the detached engine.
    WorkerGone,
}

/// Status of a render that has the engine.
#[derive(Clone, Copy)]
pub struct ExportStatus {
    /// Most recently published render progress and sample peak.
    pub progress: Progress,
    /// When the worker began waiting for the host, as observed by the control thread.
    pub waiting_since: Option<Instant>,
    /// Whether the worker still requires a response, including before it signals readiness.
    pub awaiting_release: bool,
    /// Time since render release, or since handoff while it is still preparing.
    pub elapsed: Duration,
    /// Whether the caller requested cancellation.
    pub cancelling: bool,
}

impl Session {
    /// Starts a render from the committed document. A track scope is built from the same
    /// project snapshot at handoff. If the handoff fails, the session restores realtime
    /// mode and returns the engine before propagating the error or host-policy panic.
    pub fn start_export(
        &mut self,
        job: ExportJob,
        track: Option<TrackId>,
        set_render_mode: impl Fn(&mut dyn OfflineRenderHost, RenderMode),
    ) -> Result<(), ExportStartError> {
        if self.export.is_some() {
            return Err(ExportStartError::AlreadyRunning);
        }
        self.sync_committed();
        self.export = Some(ExportRender::start(self, job, track, set_render_mode)?);
        Ok(())
    }

    /// Sends the host's preparation result. The worker receives it after its own preparation,
    /// including when the caller reports a failure before observing readiness.
    pub fn release_export(&mut self, ready: Result<(), ExportError>) {
        if let Some(render) = &mut self.export {
            render.release(ready);
        }
    }

    /// Requests cancellation. Keep polling for engine return.
    pub fn cancel_export(&mut self) {
        if let Some(render) = &mut self.export {
            render.cancel();
        }
    }

    /// A snapshot of the running export. This value can be dropped independently of the render.
    pub fn export_status(&self) -> Option<ExportStatus> {
        self.export.as_ref().map(ExportRender::status)
    }

    /// Advances the render and restores or rebuilds the engine before returning the outcome.
    /// The hook runs at completion, while the engine is still detached, so the caller can
    /// restore the host's render mode. Its boolean reports whether the worker published a WAV
    /// and returned normally. If the hook panics, the engine is restored before unwinding.
    pub fn poll_export(
        &mut self,
        before_return: impl FnOnce(&mut dyn DeviceHost, &Project, bool),
    ) -> Option<ExportOutcome> {
        let completion = self.export.as_mut()?.poll()?;
        let succeeded = matches!(completion, WorkerCompletion::Done { result: Ok(_), .. });
        let project = Arc::clone(self.document().project());
        let hook = catch_unwind(AssertUnwindSafe(|| {
            before_return(self.engine_mut().host_mut(), &project, succeeded);
        }));
        self.export = None;
        let engine_sync = self.engine_mut();
        let outcome = match completion {
            WorkerCompletion::Done {
                engine,
                result,
                failed,
            } => {
                engine_sync.attach(engine);
                ExportOutcome::Finished { result, failed }
            }
            WorkerCompletion::Crashed { engine, finished } => {
                engine_sync.recover(engine);
                ExportOutcome::Crashed { finished }
            }
        };
        if let Err(payload) = hook {
            resume_unwind(payload);
        }
        Some(outcome)
    }
}

/// One detached worker owned by the session from start through engine return.
pub(crate) struct ExportRender {
    thread: Option<JoinHandle<()>>,
    messages: Receiver<Message>,
    go: Option<Sender<Result<(), ExportError>>>,
    prepared: Option<Instant>,
    cancel: Arc<AtomicBool>,
    progress: Arc<SharedProgress>,
    started: Instant,
}

impl ExportRender {
    fn start(
        session: &mut Session,
        job: ExportJob,
        track: Option<TrackId>,
        set_render_mode: impl Fn(&mut dyn OfflineRenderHost, RenderMode),
    ) -> Result<Self, ExportStartError> {
        let program = session
            .engine()
            .program()
            .cloned()
            .ok_or(ExportStartError::NoProgram)?;
        let project = Arc::clone(session.document().project());
        let track = track
            .map(|id| TrackExport::new(&project, id))
            .transpose()
            .map_err(ExportStartError::Track)?;
        let input = Input {
            project,
            program,
            track,
        };
        let cancel = Arc::new(AtomicBool::new(false));
        let progress = Arc::new(SharedProgress::new());
        let (to_control, messages) = mpsc::channel();
        let (go, from_control) = mpsc::channel();
        // Spawn before detaching, so a failed thread start leaves the engine with the stream.
        let (send_engine, receive_engine) = mpsc::channel();
        let thread = {
            let (cancel, progress) = (Arc::clone(&cancel), Arc::clone(&progress));
            std::thread::Builder::new()
                .name("komponist-export".into())
                .spawn(move || {
                    if let Ok(engine) = receive_engine.recv() {
                        run_worker(
                            engine,
                            input,
                            job,
                            cancel,
                            progress,
                            to_control,
                            from_control,
                        );
                    }
                })
        }
        .map_err(ExportStartError::Spawn)?;
        let engine = session.engine_mut();
        let detached = engine.detach().map_err(ExportStartError::Detach)?;
        let preparation = catch_unwind(AssertUnwindSafe(|| {
            set_render_mode(engine.host_mut(), RenderMode::Offline);
        }));
        let (detached, preparation_panic) = match preparation {
            Ok(()) => match send_engine.send(detached) {
                Ok(()) => {
                    return Ok(Self {
                        thread: Some(thread),
                        messages,
                        go: Some(go),
                        prepared: None,
                        cancel,
                        progress,
                        started: Instant::now(),
                    });
                }
                Err(error) => (error.0, None),
            },
            Err(payload) => (detached, Some(payload)),
        };

        let rollback = catch_unwind(AssertUnwindSafe(|| {
            set_render_mode(engine.host_mut(), RenderMode::Realtime);
        }));
        engine.attach(detached);
        match (preparation_panic, rollback) {
            (Some(payload), Err(rollback_panic)) => {
                // Keep the original panic even if the host also panics during rollback.
                std::mem::forget(rollback_panic);
                resume_unwind(payload);
            }
            (Some(payload), Ok(())) | (None, Err(payload)) => resume_unwind(payload),
            (None, Ok(())) => Err(ExportStartError::WorkerGone),
        }
    }

    fn poll(&mut self) -> Option<WorkerCompletion> {
        self.thread.as_ref()?;
        let completion = loop {
            match self.messages.try_recv() {
                Ok(Message::Prepared) => self.prepared = Some(Instant::now()),
                Ok(Message::Completed(completion)) => break completion,
                Err(TryRecvError::Empty) => return None,
                Err(TryRecvError::Disconnected) => {
                    break WorkerCompletion::Crashed {
                        engine: None,
                        finished: None,
                    };
                }
            }
        };
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
        Some(completion)
    }

    fn release(&mut self, ready: Result<(), ExportError>) {
        if let Some(go) = self.go.take() {
            let _ = go.send(ready);
            self.started = Instant::now();
        }
    }

    fn cancel(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
        if let Some(go) = self.go.take() {
            let _ = go.send(Err(ExportError::Cancelled));
        }
    }

    fn status(&self) -> ExportStatus {
        ExportStatus {
            progress: self.progress.load(),
            waiting_since: self.go.as_ref().and(self.prepared),
            awaiting_release: self.go.is_some(),
            elapsed: self.started.elapsed(),
            cancelling: self.cancel.load(Ordering::Relaxed),
        }
    }
}

impl Drop for ExportRender {
    fn drop(&mut self) {
        self.cancel();
    }
}

/// The outcome after the engine has been returned or rebuilt.
pub enum ExportOutcome {
    /// The worker returned normally.
    Finished {
        /// Result of rendering and publishing the WAV.
        result: Result<ExportReport, ExportError>,
        /// Slots that failed to re-activate during the handoff.
        failed: Vec<SlotId>,
    },
    /// The worker panicked or disconnected.
    Crashed {
        /// A report exists if publication finished before the crash.
        finished: Option<ExportReport>,
    },
}

enum Message {
    Prepared,
    Completed(WorkerCompletion),
}

enum WorkerCompletion {
    Done {
        engine: DetachedEngine,
        result: Result<ExportReport, ExportError>,
        failed: Vec<SlotId>,
    },
    Crashed {
        engine: Option<DetachedEngine>,
        finished: Option<ExportReport>,
    },
}

/// Progress and peak as f32 bits.
struct SharedProgress {
    fraction: AtomicU32,
    peak_db: AtomicU32,
}

impl SharedProgress {
    fn new() -> SharedProgress {
        SharedProgress {
            fraction: AtomicU32::new(0.0_f32.to_bits()),
            peak_db: AtomicU32::new(klang_dsp::units::gain_to_db(0.0).to_bits()),
        }
    }

    fn store(&self, p: Progress) {
        self.fraction.store(p.fraction.to_bits(), Ordering::Relaxed);
        self.peak_db.store(p.peak_db.to_bits(), Ordering::Relaxed);
    }

    fn load(&self) -> Progress {
        Progress {
            fraction: f32::from_bits(self.fraction.load(Ordering::Relaxed)),
            peak_db: f32::from_bits(self.peak_db.load(Ordering::Relaxed)),
        }
    }
}

/// What the worker renders: the document's project and the program the engine plays.
struct Input {
    project: Arc<Project>,
    program: Program,
    track: Option<TrackExport>,
}

/// The worker's side of its conversation with the control thread.
struct Link<'a> {
    to_control: &'a Sender<Message>,
    go: &'a Receiver<Result<(), ExportError>>,
    /// Set when the export itself is over, before the steps a panic could still interrupt.
    finished: &'a mut Option<ExportReport>,
}

/// The worker: export rate, wait for the caller, render, device rate. The thread sends the engine
/// back with the outcome, also after a panic ([`run_worker`]).
fn work(
    engine: &mut DetachedEngine,
    input: Input,
    job: ExportJob,
    cancel: &AtomicBool,
    progress: &SharedProgress,
    link: Link<'_>,
) -> (Result<ExportReport, ExportError>, Vec<SlotId>) {
    let Link {
        to_control,
        go,
        finished,
    } = link;
    let mut failed = Vec::new();
    let device_rate = engine.engine().sample_rate();
    let export_rate = job.sample_rate as f32;
    let changed = device_rate != export_rate;
    if let Err(errors) = engine.engine().prepare_offline(export_rate) {
        failed.extend(errors.into_iter().map(|(slot, _)| slot));
    }
    let Input {
        project,
        program,
        track,
    } = input;
    let flattening = track.is_some();
    let _ = to_control.send(Message::Prepared);
    let ready = loop {
        match go.recv_timeout(Duration::from_millis(5)) {
            Ok(result) => break result,
            Err(RecvTimeoutError::Disconnected) => break Err(ExportError::Cancelled),
            Err(RecvTimeoutError::Timeout) => {
                // The host can finish preparing an earlier revision while we request a new
                // sample rate. Return such an activation too, while the engine is detached.
                if let Err(errors) = engine.engine().prepare_offline(export_rate) {
                    failed.extend(errors.into_iter().map(|(slot, _)| slot));
                }
            }
        }
    };
    let result = ready.and_then(|()| {
        // The caller waited until the devices run at the export rate: now the compensation and the
        // skip come from the same processors, in frames of the export rate.
        if let Some(track) = track {
            let (e, h) = engine.parts();
            export_track(e, h, &program, (&track, &project), &job, cancel, |p| {
                progress.store(p)
            })
        } else {
            let export_program = recompile(engine.engine(), &project, &program);
            let (e, h) = engine.parts();
            export(e, h, &export_program, &job, cancel, |p| progress.store(p))
        }
    });
    // The export itself is over: a panic below, while the devices go back to the device rate or
    // in the closing render, keeps its outcome ([`run_worker`]).
    *finished = result.as_ref().ok().copied();
    if changed && let Err(errors) = engine.engine().set_sample_rate(device_rate) {
        failed.extend(errors.into_iter().map(|(slot, _)| slot));
    }
    if !flattening {
        // Full export queued the program at the export rate; restore the original program.
        let _ = engine
            .parts()
            .1
            .send(Command::SetProgram(Box::new(program)));
    }
    // `export` queued Stop, the program and the old playhead; one frame lets them take
    // effect here, so the transport and the playhead the caller reads are right as soon as the
    // engine is back (else a Play right after the export could see the export's "playing" and
    // stop instead).
    engine.engine().render(1);
    (result, failed)
}

/// The worker thread's body: [`work`] under `catch_unwind`, so the engine always goes back to
/// the control thread. A panic can poison the engine or leave its rate and program
/// half-changed. [`WorkerCompletion::Crashed`] asks the control thread to rebuild it.
fn run_worker(
    mut engine: DetachedEngine,
    input: Input,
    job: ExportJob,
    cancel: Arc<AtomicBool>,
    progress: Arc<SharedProgress>,
    to_control: Sender<Message>,
    go: Receiver<Result<(), ExportError>>,
) {
    let mut finished = None;
    let outcome = catch_unwind(AssertUnwindSafe(|| {
        work(
            &mut engine,
            input,
            job,
            &cancel,
            &progress,
            Link {
                to_control: &to_control,
                go: &go,
                finished: &mut finished,
            },
        )
    }));
    let completion = match outcome {
        Ok((result, failed)) => WorkerCompletion::Done {
            engine,
            result,
            failed,
        },
        Err(payload) => {
            // The payload may own device state; the control thread must not wait for it.
            std::mem::forget(payload);
            WorkerCompletion::Crashed {
                engine: Some(engine),
                finished,
            }
        }
    };
    let _ = to_control.send(Message::Completed(completion));
}

#[cfg(test)]
mod tests {
    use super::*;
    use komponist_engine::EngineEvent;
    use komponist_engine::export::BitDepth;
    use komponist_model::fixtures::demo_project;
    use komponist_model::{DeviceId, Document, Tick, TickRange};
    use komponist_plugins::PluginManagerConfig;
    use std::path::Path;

    use crate::device_host::PluginHost;
    use crate::engine_sync::EngineSync;

    fn session(dir: &Path) -> Session {
        let host = PluginHost::without_bundled_clap(PluginManagerConfig::defaults(dir));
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
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if let Some(outcome) = session.poll_export(|_, _, _| {}) {
                assert!(session.export_status().is_none());
                assert!(session.poll_export(|_, _, _| {}).is_none());
                return outcome;
            }
            if session.export_status().unwrap().waiting_since.is_some() {
                session.release_export(Ok(()));
            }
            assert!(Instant::now() < deadline, "the export did not complete");
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    #[test]
    fn renders_a_wav_and_returns_the_engine_without_an_app() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("render.wav");
        let mut session = session(temp.path());
        session.start_export(job(&path), None, |_, _| {}).unwrap();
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
        session.start_export(job(&path), None, |_, _| {}).unwrap();
        assert!(matches!(
            session.start_export(job(&path), None, |_, _| {}),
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
    fn a_track_from_an_old_project_is_rejected_before_detaching() {
        let temp = tempfile::tempdir().unwrap();
        let previous = demo_project();
        let track = previous
            .tracks
            .iter()
            .find(|track| TrackExport::new(&previous, track.id).is_ok())
            .unwrap()
            .id;
        let mut session = session(temp.path());
        let output = job(&temp.path().join("track.wav"));

        assert!(matches!(
            session.start_export(output, Some(track), |_, _| {}),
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
        session.start_export(output, None, |_, _| {}).unwrap();
        assert!(matches!(
            session.replace_project(next.clone(), Some(path.clone())),
            Err(AudioError::Detached)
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

    #[test]
    fn an_early_host_failure_reaches_the_worker_and_returns_the_engine() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("render.wav");
        let mut session = session(temp.path());
        session.start_export(job(&path), None, |_, _| {}).unwrap();

        let device = DeviceId(42);
        session.release_export(Err(ExportError::DeviceFailed(device)));
        let ExportOutcome::Finished { result, .. } = finish(&mut session) else {
            panic!("the export worker crashed");
        };
        assert!(matches!(result, Err(ExportError::DeviceFailed(id)) if id == device));
        assert!(!path.exists());
        assert!(!session.engine().is_detached());
    }

    #[test]
    fn an_unwinding_completion_hook_still_returns_the_engine() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("render.wav");
        let mut session = session(temp.path());
        session.start_export(job(&path), None, |_, _| {}).unwrap();
        session.release_export(Ok(()));

        let deadline = Instant::now() + Duration::from_secs(5);
        let result = catch_unwind(AssertUnwindSafe(|| {
            loop {
                session.poll_export(|_, _, published| {
                    assert!(published);
                    panic!("test completion hook");
                });
                assert!(Instant::now() < deadline, "the export did not complete");
                std::thread::sleep(Duration::from_millis(1));
            }
        }));
        assert_eq!(
            result.unwrap_err().downcast_ref::<&str>().copied(),
            Some("test completion hook")
        );
        assert!(path.exists());
        assert!(session.export_status().is_none());
        assert!(!session.engine().is_detached());
        assert!(session.engine_mut().run_held(1, &[], 0));
    }

    #[test]
    fn an_unwinding_start_hook_restores_realtime_mode_and_the_engine() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("render.wav");
        let mut session = session(temp.path());
        let realtime = std::cell::Cell::new(false);
        let result = catch_unwind(AssertUnwindSafe(|| {
            let _ = session.start_export(job(&path), None, |_, mode| match mode {
                RenderMode::Offline => panic!("test start hook"),
                RenderMode::Realtime => realtime.set(true),
            });
        }));
        assert_eq!(
            result.unwrap_err().downcast_ref::<&str>().copied(),
            Some("test start hook")
        );
        assert!(realtime.get());
        assert!(!path.exists());
        assert!(session.export_status().is_none());
        assert!(!session.engine().is_detached());
        assert!(session.engine_mut().run_held(1, &[], 0));
    }
}
