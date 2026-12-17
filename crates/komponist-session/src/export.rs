//! Control-thread runtime for a detached, asynchronous offline render.

use std::io;
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use komponist_audio::AudioSystemError;
use komponist_bridge_protocol::RenderMode;
use komponist_engine::export::{
    ExportError, ExportJob, ExportReport, Progress, TrackExport, export, export_track, recompile,
};
use komponist_engine::{Command, Program, SlotId};
use komponist_model::Project;
use komponist_plugin_contract::device_assets::OfflineRequest;

use crate::engine_sync::{DetachedEngine, EngineSync};

mod preparation;
use preparation::OfflinePreparation;
pub use preparation::{READY_TIMEOUT, RenderAssetIssue, RenderDevice, TrackRender};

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
    Detach(AudioSystemError),
    /// The thread stopped before it could receive the detached engine.
    WorkerGone,
}

/// Status of a render that has the engine.
#[derive(Clone, Copy)]
pub struct ExportStatus {
    /// Most recently published render progress and sample peak.
    pub progress: Progress,
    /// Whether the worker still requires a response, including before it signals readiness.
    pub awaiting_release: bool,
    /// Time since render release, or since handoff while it is still preparing.
    pub elapsed: Duration,
    /// Whether the caller requested cancellation.
    pub cancelling: bool,
}

/// One detached worker owned by the session from start through engine return.
pub(crate) struct ExportRender {
    offline: OfflinePreparation,
    thread: Option<JoinHandle<()>>,
    messages: Receiver<Message>,
    go: Option<Sender<Result<(), ExportError>>>,
    prepared: Option<Instant>,
    cancel: Arc<AtomicBool>,
    progress: Arc<SharedProgress>,
    started: Instant,
}

impl ExportRender {
    pub(crate) fn start(
        engine: &mut EngineSync,
        project: Arc<Project>,
        track: Option<Arc<TrackExport>>,
        job: ExportJob,
        request_id: u32,
    ) -> Result<Self, ExportStartError> {
        let program = engine
            .program()
            .cloned()
            .ok_or(ExportStartError::NoProgram)?;
        let request = OfflineRequest {
            id: request_id,
            sample_rate: f64::from(job.sample_rate),
            tempo: project.tempo.bpm,
        };
        let offline = OfflinePreparation::new(engine.host(), &project, track.clone(), request);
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
        let detached = engine.detach().map_err(ExportStartError::Detach)?;
        let preparation = catch_unwind(AssertUnwindSafe(|| {
            offline.set_mode(engine.host_mut(), RenderMode::Offline);
        }));
        let (detached, preparation_panic) = match preparation {
            Ok(()) => match send_engine.send(detached) {
                Ok(()) => {
                    return Ok(Self {
                        offline,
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
            offline.finish(engine.host_mut());
        }));
        engine.attach(detached);
        resume_host_panic(preparation_panic, rollback);
        Err(ExportStartError::WorkerGone)
    }

    pub(crate) fn advance(
        &mut self,
        engine: &mut EngineSync,
        project: &Project,
    ) -> Option<ExportOutcome> {
        if let Some(completion) = self.poll() {
            return Some(self.restore(engine, project, completion));
        }
        if let Some(prepared) = self.go.as_ref().and(self.prepared) {
            let readiness = catch_unwind(AssertUnwindSafe(|| {
                self.offline.ready(
                    engine.host_mut(),
                    project,
                    prepared.elapsed() >= READY_TIMEOUT,
                )
            }));
            match readiness {
                Ok(Some(ready)) => self.release(ready),
                Ok(None) => {}
                Err(payload) => {
                    self.cancel();
                    resume_unwind(payload);
                }
            }
        }
        None
    }

    fn restore(
        &self,
        engine_sync: &mut EngineSync,
        project: &Project,
        mut completion: WorkerCompletion,
    ) -> ExportOutcome {
        let validation = catch_unwind(AssertUnwindSafe(|| {
            if let WorkerCompletion::Done { result, .. } = &mut completion
                && result.is_ok()
                && let Err(error) = self.offline.validate_track(
                    engine_sync.host(),
                    project,
                    self.cancel.load(Ordering::Relaxed),
                )
            {
                *result = Err(error);
            }
        }));
        let cleanup = catch_unwind(AssertUnwindSafe(|| {
            self.offline.finish(engine_sync.host_mut())
        }));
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
        resume_host_panic(validation.err(), cleanup);
        outcome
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

    pub(crate) fn cancel(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
        if let Some(go) = self.go.take() {
            let _ = go.send(Err(ExportError::Cancelled));
        }
    }

    pub(crate) fn status(&self) -> ExportStatus {
        ExportStatus {
            progress: self.progress.load(),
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

fn resume_host_panic(
    primary: Option<Box<dyn std::any::Any + Send>>,
    cleanup: std::thread::Result<()>,
) {
    match (primary, cleanup) {
        (Some(payload), Err(cleanup_panic)) => {
            // Preserve the original panic if host cleanup panicked as well.
            std::mem::forget(cleanup_panic);
            resume_unwind(payload);
        }
        (Some(payload), Ok(())) | (None, Err(payload)) => resume_unwind(payload),
        (None, Ok(())) => {}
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
    track: Option<Arc<TrackExport>>,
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
mod tests;
