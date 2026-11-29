//! Shared worker determinism checks for test processors and device integrations, and the
//! [`Meeting`] that makes a worker take part in them.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use komponist_engine::{Command, MidiInEvent, MidiPort, Program, SlotId};
use komponist_model::{Tick, TrackId};
use komponist_processor::{
    Event, EventProcessor, ProcessContext, ProcessStatus, Processor, ProcessorError, StereoIo,
};

use super::engine_common::{BAR, RATE, Rig};

/// A program and the processors of its slots.
pub type Setup = (Program, Vec<(u32, Box<dyn Processor>)>);

/// Makes a worker thread take part in a parallel run instead of hoping for it (#231): the first
/// processor of a [`Rendezvous`] that runs waits until a second one runs, which can only happen on
/// another thread while the first one waits, so a worker ran a job. The engine is unchanged: the
/// dispatcher would run every job itself if no worker claimed one in time (its deadline
/// fallback), which is correct but leaves a parallel test vacuous.
pub struct Meeting {
    arrived: AtomicUsize,
    met: AtomicBool,
    /// The scaled test patience, read here: the environment lookup allocates.
    patience: Duration,
}

impl Meeting {
    pub fn new() -> Arc<Meeting> {
        Arc::new(Meeting {
            arrived: AtomicUsize::new(0),
            met: AtomicBool::new(false),
            patience: komponist_testkit::scaled(komponist_testkit::PATIENCE),
        })
    }

    /// RT (no allocation). The first caller waits until a second one arrives, or gives up after the
    /// test patience (the caller's `worker_jobs` assertion then fails; a panic here would allocate
    /// inside `assert_no_alloc`). Every later caller passes at once.
    fn meet(&self) {
        if self.met.load(Ordering::Acquire) {
            return;
        }
        if self.arrived.fetch_add(1, Ordering::AcqRel) > 0 {
            self.met.store(true, Ordering::Release);
            return;
        }
        let deadline = Instant::now() + self.patience;
        while !self.met.load(Ordering::Acquire) && Instant::now() < deadline {
            std::thread::yield_now();
        }
        self.met.store(true, Ordering::Release);
    }
}

/// A processor that joins a [`Meeting`] in its first `process` calls and otherwise is `inner`.
pub struct Rendezvous {
    inner: Box<dyn Processor>,
    meeting: Arc<Meeting>,
}

impl Rendezvous {
    pub fn wrap(inner: Box<dyn Processor>, meeting: &Arc<Meeting>) -> Box<dyn Processor> {
        Box::new(Rendezvous {
            inner,
            meeting: Arc::clone(meeting),
        })
    }
}

impl Processor for Rendezvous {
    fn activate(&mut self, sample_rate: f32, max_block: usize) -> Result<(), ProcessorError> {
        self.inner.activate(sample_rate, max_block)
    }

    fn prepare_offline(&mut self) {
        self.inner.prepare_offline();
    }

    fn process(
        &mut self,
        ctx: &ProcessContext,
        events: &[Event],
        io: &mut StereoIo<'_>,
    ) -> ProcessStatus {
        self.meeting.meet();
        self.inner.process(ctx, events, io)
    }

    fn process_sidechain(
        &mut self,
        ctx: &ProcessContext,
        events: &[Event],
        io: &mut StereoIo<'_>,
        sidechain: [&[f32]; 2],
    ) -> ProcessStatus {
        self.meeting.meet();
        self.inner.process_sidechain(ctx, events, io, sidechain)
    }

    fn begin(&mut self, ctx: &ProcessContext, events: &[Event], input: [&[f32]; 2]) -> bool {
        self.inner.begin(ctx, events, input)
    }

    fn latency(&self) -> u32 {
        self.inner.latency()
    }

    fn offline_failures(&self) -> u64 {
        self.inner.offline_failures()
    }

    fn pop_parameter_edit(&mut self) -> Option<komponist_processor::processor::ParameterEdit> {
        self.inner.pop_parameter_edit()
    }

    fn reset(&mut self) {
        self.inner.reset();
    }

    fn event_processor(&mut self) -> Option<&mut dyn EventProcessor> {
        self.inner.event_processor()
    }
}

/// Plays `make`'s program with `workers` worker threads: `frames` frames in calls of varying
/// length (with live MIDI, a locate and a solo change on the way) and then an offline render; returns
/// the output. With workers, the processors meet ([`Meeting`]) so that a worker surely takes part.
pub fn play(workers: usize, frames: usize, make: fn() -> Setup) -> (Vec<f32>, Vec<f32>) {
    play_with(workers, frames, make(), || {})
}

/// [`play`] of a built setup; `ready` runs once its processors are in the engine, before the first
/// block (a device host waits for its devices there).
pub fn play_with(
    workers: usize,
    frames: usize,
    (program, processors): Setup,
    ready: impl FnOnce(),
) -> (Vec<f32>, Vec<f32>) {
    let mut rig = Rig::new(RATE, 256);
    let status = rig.engine.set_workers(workers, None);
    assert_eq!(status.threads, workers);
    assert_eq!(rig.engine.workers(), workers);
    let meeting = Meeting::new();
    for (slot, processor) in processors {
        let processor = if workers > 0 {
            Rendezvous::wrap(processor, &meeting)
        } else {
            processor
        };
        rig.send(Command::InsertProcessor {
            slot: SlotId(slot),
            processor,
        });
    }
    ready();
    rig.set_program(&program);
    rig.send(Command::Play);
    let blocks = [256, 256, 100, 512, 37, 2048, 3000];
    let mut done = 0;
    let mut call = 0;
    while done < frames {
        let n = blocks[call % blocks.len()].min(frames - done);
        let midi = [MidiInEvent {
            frame: (n / 2) as u32,
            port: MidiPort(0),
            data: [0x90, 60 + (call % 12) as u8, 100],
        }];
        rig.process_with(n, &midi, 0);
        match call {
            7 => rig.send(Command::Locate(Tick(BAR / 3))),
            11 => rig.send(Command::SetTrackSolo {
                track: TrackId(4),
                solo: true,
            }),
            15 => rig.send(Command::SetTrackSolo {
                track: TrackId(4),
                solo: false,
            }),
            _ => {}
        }
        done += n;
        call += 1;
    }
    rig.render(frames / 2, 333);
    rig.send(Command::Stop);
    rig.process(1024, 256);
    // Not vacuous: the workers took part (forced by the meeting).
    let stats = rig.engine.worker_stats();
    assert_eq!(
        stats.worker_jobs() > 0,
        workers > 0,
        "{}",
        stats.worker_jobs()
    );
    (rig.l, rig.r)
}

pub fn assert_bit_exact(a: &(Vec<f32>, Vec<f32>), b: &(Vec<f32>, Vec<f32>), what: &str) {
    for (channel, (x, y)) in [(&a.0, &b.0), (&a.1, &b.1)].into_iter().enumerate() {
        assert_eq!(x.len(), y.len(), "{what}: channel {channel} length");
        if let Some(i) = x
            .iter()
            .zip(y)
            .position(|(p, q)| p.to_bits() != q.to_bits())
        {
            panic!("{what}: channel {channel} differs first at frame {i}");
        }
    }
    // Not vacuous: the material sounds.
    assert!(a.0.iter().any(|x| x.abs() > 0.01), "{what}: silent");
}
