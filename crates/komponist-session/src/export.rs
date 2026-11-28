//! Control-thread runtime for a detached, asynchronous offline render.

use std::io;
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
use komponist_model::Project;

use crate::Session;
use crate::device_host::OfflineRenderHost;
use crate::engine_sync::DetachedEngine;

/// The render could not take ownership of the engine.
#[derive(Debug)]
pub enum ExportStartError {
    /// The session has no compiled program.
    NoProgram,
    /// The render thread could not start.
    Spawn(io::Error),
    /// The stream could not hand over its engine.
    Detach(AudioError),
    /// The thread stopped before it could receive the detached engine.
    WorkerGone,
}

/// One detached offline render, from sample-rate preparation through engine return.
#[must_use = "poll the render and restore its engine, including after cancellation"]
pub struct ExportRender {
    thread: Option<JoinHandle<()>>,
    messages: Receiver<Message>,
    go: Option<Sender<Result<(), ExportError>>>,
    prepared: Option<Instant>,
    cancel: Arc<AtomicBool>,
    progress: Arc<SharedProgress>,
    started: Instant,
}

impl ExportRender {
    /// Starts the worker and hands over the engine. The caller supplies the host render-mode
    /// policy. It runs on the control thread and is rolled back if handoff fails.
    pub fn start(
        session: &mut Session,
        job: ExportJob,
        track: Option<Arc<TrackExport>>,
        set_render_mode: impl Fn(&mut dyn OfflineRenderHost, RenderMode),
    ) -> Result<Self, ExportStartError> {
        let program = session
            .engine()
            .program()
            .cloned()
            .ok_or(ExportStartError::NoProgram)?;
        let input = Input {
            project: Arc::clone(session.document().project()),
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
        set_render_mode(engine.host_mut(), RenderMode::Offline);
        if let Err(error) = send_engine.send(detached) {
            set_render_mode(engine.host_mut(), RenderMode::Realtime);
            engine.attach(error.0);
            return Err(ExportStartError::WorkerGone);
        }
        Ok(Self {
            thread: Some(thread),
            messages,
            go: Some(go),
            prepared: None,
            cancel,
            progress,
            started: Instant::now(),
        })
    }

    /// Observes preparation and takes the completion once. Keep polling until the engine returns,
    /// even if cancellation was requested.
    pub fn poll(&mut self) -> Option<ExportCompletion> {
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
        Some(ExportCompletion(completion))
    }

    /// When the worker began waiting for the host, as observed by the control thread.
    pub fn waiting_since(&self) -> Option<Instant> {
        self.go.as_ref().and(self.prepared)
    }

    /// Lets the prepared worker render or reports a host preparation failure.
    pub fn release(&mut self, ready: Result<(), ExportError>) {
        if self.prepared.is_some()
            && let Some(go) = self.go.take()
        {
            let _ = go.send(ready);
            self.started = Instant::now();
        }
    }

    /// Requests cancellation, including while the worker is waiting for the host.
    pub fn cancel(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
        if let Some(go) = self.go.take() {
            let _ = go.send(Err(ExportError::Cancelled));
        }
    }

    /// Whether cancellation has been requested.
    pub fn is_cancelling(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }

    /// Whether the worker still requires a response from the caller.
    pub fn awaiting_release(&self) -> bool {
        self.go.is_some()
    }

    /// Time since the render was released, or since handoff if it is still preparing.
    pub fn elapsed(&self) -> Duration {
        self.started.elapsed()
    }

    /// Most recently published progress and sample peak.
    pub fn progress(&self) -> Progress {
        self.progress.load()
    }
}

impl Drop for ExportRender {
    fn drop(&mut self) {
        self.cancel();
    }
}

/// A completed render whose engine is ready to be returned to its session.
#[must_use = "restore the engine to the session that started the render"]
pub struct ExportCompletion(WorkerCompletion);

impl ExportCompletion {
    /// Whether the WAV was published and the worker returned normally.
    pub fn succeeded(&self) -> bool {
        matches!(self.0, WorkerCompletion::Done { result: Ok(_), .. })
    }

    /// Returns the engine to the session or rebuilds it after a worker crash. The caller restores
    /// its host render mode before calling this.
    pub fn restore(self, session: &mut Session) -> ExportOutcome {
        let engine_sync = session.engine_mut();
        match self.0 {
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
        }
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
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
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
    use komponist_engine::export::BitDepth;
    use komponist_model::Document;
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

    fn start(session: &mut Session, path: &Path) -> ExportRender {
        ExportRender::start(
            session,
            ExportJob {
                path: path.to_path_buf(),
                sample_rate: 44_100,
                range: 0..128,
                tail: 32,
                bit_depth: BitDepth::Float32,
                normalize: None,
                dither: false,
            },
            None,
            |_, _| {},
        )
        .unwrap()
    }

    fn finish(session: &mut Session, mut render: ExportRender) -> ExportOutcome {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if let Some(completion) = render.poll() {
                assert!(
                    render.poll().is_none(),
                    "a completion can only be taken once"
                );
                return completion.restore(session);
            }
            if render.waiting_since().is_some() {
                render.release(Ok(()));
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
        let render = start(&mut session, &path);
        assert!(session.engine().is_detached());

        let ExportOutcome::Finished { result, failed } = finish(&mut session, render) else {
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
        let mut render = start(&mut session, &path);
        render.cancel();
        assert!(render.is_cancelling());

        let ExportOutcome::Finished { result, .. } = finish(&mut session, render) else {
            panic!("the export worker crashed");
        };
        assert!(matches!(result, Err(ExportError::Cancelled)));
        assert_eq!(std::fs::read(path).unwrap(), b"previous export");
        assert!(!session.engine().is_detached());
        assert!(session.engine_mut().run_held(1, &[], 0));
    }
}
