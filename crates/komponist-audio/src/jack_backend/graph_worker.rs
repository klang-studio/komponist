//! Runs the JACK graph reconciliation off the control thread (#279).
//!
//! The worker owns the graph source: the JACK client and the links it manages. The control thread
//! only asks for a run after a graph event and installs the latest result, so a slow or stalled
//! server never blocks the UI. Requests that arrive during a run coalesce into one more run.
//!
//! Dropping the worker never waits for a run. An idle worker exits at once and hands the source
//! back, so the client closes on the dropping thread as before; a worker inside a run closes the
//! source itself when the run ends. The engine does not wait for that: the stream's callback
//! keeps running until the client closes, and `AudioSystem::teardown` releases its slot
//! (`SlotHandle::release`), so the callback hands engine and MIDI to the next stream within a
//! period.

use std::io;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};

/// What the worker runs: one graph query and link repair per request.
pub(super) trait GraphSource: Send + 'static {
    /// What the control thread installs after a run.
    type Output: Send + 'static;

    /// Queries the graph and repairs the managed links. May block on the server.
    fn reconcile(&mut self) -> Self::Output;
}

struct State<O> {
    requested: bool,
    running: bool,
    stop: bool,
    result: Option<O>,
}

struct Shared<O> {
    state: Mutex<State<O>>,
    wake: Condvar,
}

impl<O> Shared<O> {
    fn lock(&self) -> MutexGuard<'_, State<O>> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

pub(super) struct GraphWorker<S: GraphSource> {
    shared: Arc<Shared<S::Output>>,
    thread: Option<JoinHandle<S>>,
}

impl<S: GraphSource> GraphWorker<S> {
    pub(super) fn spawn(source: S) -> io::Result<Self> {
        let shared = Arc::new(Shared {
            state: Mutex::new(State {
                requested: false,
                running: false,
                stop: false,
                result: None,
            }),
            wake: Condvar::new(),
        });
        let worker = Arc::clone(&shared);
        let thread = thread::Builder::new()
            .name("komponist-jack-graph".to_owned())
            .spawn(move || run(source, &worker))?;
        Ok(Self {
            shared,
            thread: Some(thread),
        })
    }

    /// Asks for a run. Never blocks on a running one: it is followed by one more.
    pub(super) fn request(&self) {
        self.shared.lock().requested = true;
        self.shared.wake.notify_one();
    }

    /// The result of the latest finished run, once.
    pub(super) fn take_result(&self) -> Option<S::Output> {
        self.shared.lock().result.take()
    }
}

fn run<S: GraphSource>(mut source: S, shared: &Shared<S::Output>) -> S {
    let mut state = shared.lock();
    loop {
        while !state.stop && !state.requested {
            state = shared
                .wake
                .wait(state)
                .unwrap_or_else(PoisonError::into_inner);
        }
        if state.stop {
            break;
        }
        state.requested = false;
        state.running = true;
        drop(state);
        let output = source.reconcile();
        state = shared.lock();
        state.running = false;
        state.result = Some(output);
    }
    drop(state);
    source
}

impl<S: GraphSource> Drop for GraphWorker<S> {
    fn drop(&mut self) {
        let idle = {
            let mut state = self.shared.lock();
            state.stop = true;
            !state.running
        };
        self.shared.wake.notify_one();
        // `running` and `stop` change under one lock: an idle worker starts no further run.
        if idle && let Some(thread) = self.thread.take() {
            drop(thread.join());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    const WAIT: Duration = Duration::from_secs(10);
    /// Far below the gate's wait: the control thread did not wait for the run.
    const PROMPT: Duration = Duration::from_secs(1);

    /// A graph whose runs wait for a gate, like a JACK server that answers slowly.
    struct SlowGraph {
        gate: mpsc::Receiver<()>,
        runs: Arc<AtomicU32>,
        dropped: mpsc::Sender<thread::ThreadId>,
    }

    impl GraphSource for SlowGraph {
        type Output = u32;

        fn reconcile(&mut self) -> u32 {
            let run = self.runs.fetch_add(1, Ordering::AcqRel) + 1;
            let _ = self.gate.recv_timeout(WAIT);
            run
        }
    }

    impl Drop for SlowGraph {
        fn drop(&mut self) {
            let _ = self.dropped.send(thread::current().id());
        }
    }

    struct Rig {
        worker: GraphWorker<SlowGraph>,
        gate: mpsc::Sender<()>,
        runs: Arc<AtomicU32>,
        dropped: mpsc::Receiver<thread::ThreadId>,
    }

    fn rig() -> Rig {
        let (gate, wait) = mpsc::channel();
        let (dropped_tx, dropped) = mpsc::channel();
        let runs = Arc::new(AtomicU32::new(0));
        let worker = GraphWorker::spawn(SlowGraph {
            gate: wait,
            runs: Arc::clone(&runs),
            dropped: dropped_tx,
        })
        .unwrap();
        Rig {
            worker,
            gate,
            runs,
            dropped,
        }
    }

    fn until(mut done: impl FnMut() -> bool) {
        let deadline = Instant::now() + WAIT;
        while !done() {
            assert!(Instant::now() < deadline, "timed out");
            thread::sleep(Duration::from_millis(1));
        }
    }

    #[test]
    fn a_slow_graph_run_does_not_block_the_control_thread() {
        let rig = rig();
        rig.worker.request();
        until(|| rig.runs.load(Ordering::Acquire) == 1);
        // The server is still busy: asking again and polling return at once, without a result.
        let started = Instant::now();
        rig.worker.request();
        assert_eq!(rig.worker.take_result(), None);
        assert!(started.elapsed() < PROMPT);
        rig.gate.send(()).unwrap();
        let mut first = None;
        until(|| {
            first = rig.worker.take_result();
            first.is_some()
        });
        assert_eq!(first, Some(1));
        rig.gate.send(()).unwrap();
        let mut second = None;
        until(|| {
            second = rig.worker.take_result();
            second.is_some()
        });
        assert_eq!(second, Some(2), "the request during the run ran afterwards");
    }

    #[test]
    fn graph_events_during_a_run_coalesce_into_one_more_run() {
        let rig = rig();
        rig.worker.request();
        until(|| rig.runs.load(Ordering::Acquire) == 1);
        for _ in 0..5 {
            rig.worker.request();
        }
        rig.gate.send(()).unwrap();
        rig.gate.send(()).unwrap();
        until(|| rig.runs.load(Ordering::Acquire) == 2);
        let mut result = None;
        until(|| {
            result = rig.worker.take_result();
            result == Some(2)
        });
        thread::sleep(Duration::from_millis(20));
        assert_eq!(rig.runs.load(Ordering::Acquire), 2);
        assert_eq!(rig.worker.take_result(), None);
    }

    #[test]
    fn an_idle_worker_releases_the_graph_on_the_dropping_thread() {
        let rig = rig();
        rig.worker.request();
        rig.gate.send(()).unwrap();
        until(|| rig.worker.take_result().is_some());
        drop(rig.worker);
        // The client closes before drop returns, as it did on the control thread.
        assert_eq!(rig.dropped.try_recv(), Ok(thread::current().id()));
    }

    #[test]
    fn dropping_during_a_run_does_not_wait_and_the_worker_releases_the_graph() {
        let rig = rig();
        rig.worker.request();
        until(|| rig.runs.load(Ordering::Acquire) == 1);
        let started = Instant::now();
        drop(rig.worker);
        assert!(started.elapsed() < PROMPT);
        assert!(rig.dropped.try_recv().is_err(), "still inside its run");
        rig.gate.send(()).unwrap();
        let on = rig.dropped.recv_timeout(WAIT).unwrap();
        assert_ne!(on, thread::current().id());
        assert_eq!(rig.runs.load(Ordering::Acquire), 1, "no run after the drop");
    }
}
