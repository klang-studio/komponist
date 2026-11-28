//! Shared harness of the integration tests: spawns the real `komponist-bridge` binary the way the
//! plugin manager will (inherited control socket, memfd over SCM_RIGHTS, pidfd watcher) and plays
//! the app's side of the protocol with komponist-ipc's `AppChannel` and `BridgeClient`.
//!
//! Bridges get `RLIMIT_CORE = 0` on top of their own `PR_SET_DUMPABLE = 0`: some are crashed on
//! purpose (systemd-coredump is active on this machine).

#![allow(dead_code)]

#[allow(dead_code)]
#[path = "../../../../scripts/test-fixtures.rs"]
mod test_fixtures;

#[cfg(unix)]
use std::os::fd::{AsFd, AsRawFd, BorrowedFd};
#[cfg(unix)]
use std::os::unix::process::CommandExt;
#[cfg(windows)]
use std::os::windows::io::AsHandle;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

use komponist_ipc::control::{PROTOCOL_VERSION, socket_pair};
use komponist_ipc::shm::MAX_BLOCK;
use komponist_ipc::{
    AppChannel, BlockError, BlockResult, BlockSpec, BridgeClient, BridgeMonitor, BridgeMsg,
    BridgeState, ControlMsg, LoadedInfo, LogLevel, PluginFormat, ProcessExit, ProcessWatcher,
    ShmRegion, WireEvent, WireEventKind, WireTransport,
};
#[cfg(unix)]
use rustix::event::{PollFd, PollFlags, Timespec};

/// The binary under test.
pub const BRIDGE: &str = env!("CARGO_BIN_EXE_komponist-bridge");

pub const SAMPLE_RATE: f64 = 48_000.0;
/// Frames per block in the tests.
pub const BLOCK: usize = 256;
/// 60 % of a 256-frame block at 48 kHz, the engine's deadline (ARCHITECTURE §8.1).
pub const RT_DEADLINE: Duration = Duration::from_micros(3_200);
/// For blocks whose data is checked, not their timing (the machine is shared with other builds);
/// scaled with `KOMPONIST_TEST_TIME_SCALE` (#231).
pub fn generous() -> Duration {
    komponist_testkit::scaled(Duration::from_secs(2))
}
/// How long to wait for a control answer or a state change of the bridge (the test patience,
/// scaled).
pub fn answer_timeout() -> Duration {
    komponist_testkit::scaled(komponist_testkit::PATIENCE)
}

/// The `Log` prefix of the bridge's RT priority report (`instance::RT_LOG_PREFIX`).
pub const RT_LOG_PREFIX: &str = "RT priority:";

pub const SYNTH: &str = "de.klang-studio.kp-test-synth";
pub const FX: &str = "de.klang-studio.kp-test-fx";
pub const CRASH: &str = "de.klang-studio.kp-test-crash";
pub const SLOW: &str = "de.klang-studio.kp-test-slow";
pub const SC: &str = "de.klang-studio.kp-test-sc";

/// VST3 class ids of the fixtures (their 16 ASCII bytes in hex, test-plugins/README.md).
pub const SYNTH_VST3: &str = "6B705465737453796E74683030303031";
pub const FX_VST3: &str = "6B705465737446783030303030303031";
pub const CRASH_VST3: &str = "6B705465737443726173683030303031";
pub const SLOW_VST3: &str = "6B7054657374536C6F77303030303031";
pub const SC_VST3: &str = "6B705465737453633030303030303031";

/// A WP-27 fixture bundle (`scripts/build-test-plugins.sh`), or `None` with a note on stderr.
pub fn fixture(name: &str) -> Option<PathBuf> {
    fixture_in("clap", name)
}

/// A fixture bundle of `format` ("clap" or "vst3").
pub fn fixture_in(format: &str, name: &str) -> Option<PathBuf> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/test-plugins")
        .join(std::env::consts::OS)
        .join(format)
        .join(format!("{name}.{format}"));
    if test_fixtures::available(&path) {
        Some(std::fs::canonicalize(path).unwrap())
    } else {
        None
    }
}

/// An installed bundle (`~/` expanded: `$HOME`, on Windows `%USERPROFILE%`), or `None` with a
/// note if it is not installed.
pub fn installed(path: &str) -> Option<PathBuf> {
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" });
    let path = match path.strip_prefix("~/") {
        Some(rest) => Path::new(&home?).join(rest),
        None => PathBuf::from(path),
    };
    if path.exists() {
        Some(path)
    } else {
        eprintln!("skipped: {} is not installed", path.display());
        None
    }
}

/// kp-test-slow sleeps this long inside `process` per note-on of key 126.
pub const SLOW_STALL: Duration = Duration::from_millis(50);
/// Note-ons of key 126 in the block of the slow-plugin tests: they keep the bridge's RT thread
/// busy for 400 ms (scaled with `KOMPONIST_TEST_TIME_SCALE`, #231), far longer than a main-loop
/// wake-up takes even on a QoS-clamped CI runner, whose wake-ups come up to ~80 ms late (#94), so
/// "answered while the RT thread was busy" stays distinguishable from "answered after it".
pub fn slow_notes() -> u32 {
    (8.0 * komponist_testkit::time_scale()).ceil() as u32
}

/// Gives the calling test thread the time-constraint policy (macOS) for the callback period of
/// `BLOCK` frames, as komponist's audio thread has when it waits for a block: a timeshare thread's
/// deadline wait wakes late on a QoS-clamped CI runner (#94). Elsewhere a no-op.
pub fn realtime_test_thread() {
    #[cfg(target_os = "macos")]
    komponist_rt::policy::set_current_thread_time_constraint(Duration::from_secs_f64(
        BLOCK as f64 / SAMPLE_RATE,
    ))
    .expect("time-constraint policy");
}

/// [`slow_notes`] note-ons of key 126, one per frame from the start of the block.
pub fn stalling_notes() -> Vec<WireEvent> {
    (0..slow_notes()).map(|i| note_on(i, 126)).collect()
}

pub fn note_on(offset: u32, key: u8) -> WireEvent {
    WireEvent::new(
        offset,
        WireEventKind::NoteOn {
            channel: 0,
            key,
            velocity: 127,
            note_id: u32::MAX,
        },
    )
}

pub fn note_off(offset: u32, key: u8) -> WireEvent {
    WireEvent::new(
        offset,
        WireEventKind::NoteOff {
            channel: 0,
            key,
            note_id: u32::MAX,
        },
    )
}

pub fn param(offset: u32, id: u32, value: f64) -> WireEvent {
    WireEvent::new(offset, WireEventKind::ParamValue { id, value })
}

/// How to start a bridge.
#[derive(Debug, Default, Clone)]
pub struct SpawnOptions {
    /// Extra command-line arguments.
    pub args: Vec<String>,
    /// Extra environment variables.
    pub env: Vec<(String, String)>,
    /// `RLIMIT_RTPRIO` for the bridge (`Some(0)` forbids SCHED_FIFO).
    pub rtprio_limit: Option<u64>,
}

/// Starts the bridge process with the bridge end of a fresh control channel: an inherited fd
/// (`--control-fd`) on Unix, its stdin on Windows (the plugin manager's way, komponist-ipc
/// `socket_pair`).
#[cfg(unix)]
fn spawn_process(options: &SpawnOptions) -> (AppChannel, ProcessWatcher) {
    let (channel, bridge_fd) = socket_pair().unwrap();
    let raw = bridge_fd.as_raw_fd();
    let mut command = Command::new(BRIDGE);
    command
        .args(["--instance", "--control-fd", &raw.to_string()])
        .args(&options.args)
        .stdout(Stdio::null());
    for (key, value) in &options.env {
        command.env(key, value);
    }
    let rtprio = options.rtprio_limit;
    // SAFETY: runs between fork and exec and only makes async-signal-safe syscalls.
    unsafe {
        command.pre_exec(move || {
            let limit = |n| rustix::process::Rlimit {
                current: Some(n),
                maximum: Some(n),
            };
            rustix::process::setrlimit(rustix::process::Resource::Core, limit(0))?;
            // RLIMIT_RTPRIO is Linux only; macOS has no equivalent to limit.
            #[cfg(target_os = "linux")]
            if let Some(n) = rtprio {
                rustix::process::setrlimit(rustix::process::Resource::Rtprio, limit(n))?;
            }
            #[cfg(target_os = "macos")]
            let _ = rtprio;
            // Let the bridge end of the socket survive exec.
            let fd = BorrowedFd::borrow_raw(raw);
            rustix::io::fcntl_setfd(fd, rustix::io::FdFlags::empty())?;
            Ok(())
        });
    }
    let child = command.spawn().expect("spawn komponist-bridge");
    let watcher = ProcessWatcher::new(child.id()).expect("pidfd");
    // The watcher reaps the child; our copy of the bridge end must go, or a dead bridge would
    // never close the socket.
    drop(child);
    drop(bridge_fd);
    (channel, watcher)
}

#[cfg(windows)]
fn spawn_process(options: &SpawnOptions) -> (AppChannel, ProcessWatcher) {
    let (channel, bridge_end) = socket_pair().unwrap();
    let mut command = Command::new(BRIDGE);
    command
        .arg("--instance")
        .args(&options.args)
        .stdin(Stdio::from(bridge_end))
        .stdout(Stdio::null());
    for (key, value) in &options.env {
        command.env(key, value);
    }
    // No RLIMIT_RTPRIO on Windows (MMCSS needs no privilege).
    let _ = options.rtprio_limit;
    let child = command.spawn().expect("spawn komponist-bridge");
    let watcher = ProcessWatcher::new(child.id()).expect("process handle");
    // The `Command` holds the bridge end of the pipe: it must go, or a dead bridge would never
    // close the pipe.
    drop(child);
    drop(command);
    (channel, watcher)
}

/// How a test waits for the next control message on Windows, where a pipe cannot be waited on
/// for "readable": a short sleep between two `try_recv`s.
#[cfg(windows)]
const RECV_POLL: Duration = Duration::from_micros(500);

/// A running bridge and the app's ends of it.
pub struct Bridge {
    pub channel: AppChannel,
    pub watcher: ProcessWatcher,
    pub client: BridgeClient,
    pub monitor: BridgeMonitor,
    /// Messages `expect` passed over (logs, values), in order.
    pub seen: Vec<BridgeMsg>,
    pub input: [Vec<f32>; 2],
    /// The sidechain sent with every block (`None`: none, #6).
    pub sidechain: Option<[Vec<f32>; 2]>,
    pub output: [Vec<f32>; 2],
    pub steady_time: u64,
    /// `BLOCK_FLAG_*` bits for the next block only.
    pub next_flags: u32,
    ping_seq: u32,
}

impl Bridge {
    pub fn spawn() -> Bridge {
        Bridge::spawn_with(SpawnOptions::default())
    }

    /// Spawns the binary and runs the start-up protocol up to the shared memory: `Hello`, memfd
    /// (Windows: the section and its events, duplicated into the bridge).
    pub fn spawn_with(options: SpawnOptions) -> Bridge {
        let (channel, watcher) = spawn_process(&options);
        match channel.recv().expect("Hello") {
            BridgeMsg::Hello { protocol, pid } => {
                assert_eq!(protocol, PROTOCOL_VERSION);
                assert_eq!(pid, watcher.pid());
            }
            other => panic!("expected Hello, got {other:?}"),
        }
        let region = Arc::new(ShmRegion::create().unwrap());
        #[cfg(unix)]
        channel.send_fd(region.fd()).unwrap();
        #[cfg(windows)]
        channel.send_region(&region, watcher.as_handle()).unwrap();
        Bridge {
            channel,
            watcher,
            client: BridgeClient::new(Arc::clone(&region)),
            monitor: BridgeMonitor::new(region),
            seen: Vec::new(),
            input: [vec![0.0; MAX_BLOCK], vec![0.0; MAX_BLOCK]],
            sidechain: None,
            output: [vec![0.0; MAX_BLOCK], vec![0.0; MAX_BLOCK]],
            steady_time: 0,
            next_flags: 0,
            ping_seq: 0,
        }
    }

    pub fn pid(&self) -> u32 {
        self.watcher.pid()
    }

    pub fn region(&self) -> &Arc<ShmRegion> {
        self.client.region()
    }

    pub fn send(&self, msg: ControlMsg) {
        self.channel.send(&msg).unwrap();
    }

    /// The next message within `timeout`.
    pub fn recv_timeout(&self, timeout: Duration) -> Option<BridgeMsg> {
        let deadline = Instant::now() + timeout;
        loop {
            if let Some(msg) = self.channel.try_recv().expect("control channel") {
                return Some(msg);
            }
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return None;
            }
            #[cfg(windows)]
            std::thread::sleep(left.min(RECV_POLL));
            #[cfg(unix)]
            let ts = Timespec {
                tv_sec: left.as_secs() as i64,
                tv_nsec: i64::from(left.subsec_nanos()),
            };
            #[cfg(unix)]
            {
                let mut fds = [PollFd::from_borrowed_fd(
                    self.channel.as_fd(),
                    PollFlags::IN,
                )];
                let _ = rustix::event::poll(&mut fds, Some(&ts));
            }
        }
    }

    /// Waits for the first message `pick` accepts; the messages before it go to `seen`. Panics on
    /// a timeout and on an `Error` that `pick` does not accept.
    pub fn expect<T>(&mut self, what: &str, mut pick: impl FnMut(&BridgeMsg) -> Option<T>) -> T {
        let timeout = answer_timeout();
        let deadline = Instant::now() + timeout;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            let Some(msg) = self.recv_timeout(left) else {
                panic!("no {what} within {timeout:?}; seen {:?}", self.seen);
            };
            if let Some(picked) = pick(&msg) {
                return picked;
            }
            if let BridgeMsg::Error { .. } = msg {
                panic!("waiting for {what}: unexpected {msg:?}");
            }
            self.seen.push(msg);
        }
    }

    /// Expects an `Error` of `context` and returns its message.
    pub fn expect_error(&mut self, context: komponist_ipc::ErrorContext) -> String {
        self.expect("an error", |m| match m {
            BridgeMsg::Error {
                context: c,
                message,
                fatal: false,
            } if *c == context => Some(message.clone()),
            _ => None,
        })
    }

    /// Waits until the bridge has handled everything sent before (a `Ping` round trip); the
    /// messages before the `Pong` go to `seen`.
    pub fn sync(&mut self) {
        self.heartbeat();
    }

    /// The watchdog heartbeat: `Ping` → the `Pong` with the same `seq`; returns the round trip.
    pub fn heartbeat(&mut self) -> Duration {
        self.ping_seq = self.ping_seq.wrapping_add(1);
        let seq = self.ping_seq;
        let t0 = Instant::now();
        self.send(ControlMsg::Ping { seq });
        self.expect("Pong", |m| (*m == BridgeMsg::Pong { seq }).then_some(()));
        t0.elapsed()
    }

    /// `RtPriority` messages seen so far: (granted, priority, detail).
    pub fn rt_status(&self) -> Vec<(bool, u32, String)> {
        self.seen
            .iter()
            .filter_map(|m| match m {
                BridgeMsg::RtPriority {
                    granted,
                    priority,
                    detail,
                } => Some((*granted, *priority, detail.clone())),
                _ => None,
            })
            .collect()
    }

    /// Loads `plugin_id` from `bundle`; the format comes from the extension (`.clap`, `.vst3`).
    pub fn load(&mut self, bundle: &Path, plugin_id: &str) -> LoadedInfo {
        self.send(ControlMsg::Load {
            format: komponist_hosting::bundle_format(bundle).unwrap_or(PluginFormat::Clap),
            bundle: bundle.to_path_buf(),
            plugin_id: plugin_id.into(),
        });
        self.expect("Loaded", |m| match m {
            BridgeMsg::Loaded(info) => Some((**info).clone()),
            _ => None,
        })
    }

    /// Activates at 48 kHz for blocks up to `MAX_BLOCK`; returns the reported latency.
    pub fn activate(&mut self) -> u32 {
        self.activate_at(SAMPLE_RATE)
    }

    pub fn activate_at(&mut self, sample_rate: f64) -> u32 {
        self.activate_with(sample_rate, MAX_BLOCK as u32)
    }

    pub fn activate_with(&mut self, sample_rate: f64, max_block: u32) -> u32 {
        self.send(ControlMsg::Activate {
            sample_rate,
            max_block,
        });
        self.expect("Activated", |m| match m {
            BridgeMsg::Activated { latency } => Some(*latency),
            _ => None,
        })
    }

    /// Id of the parameter called `name` in `info`.
    pub fn param_id(info: &LoadedInfo, name: &str) -> u32 {
        info.params
            .iter()
            .find(|p| p.name == name)
            .unwrap_or_else(|| panic!("no parameter {name} in {:?}", info.params))
            .id
    }

    /// Waits for a `ParamValues` that carries parameter `id`; returns its value and text.
    pub fn expect_value(&mut self, id: u32) -> (f64, String) {
        self.expect("ParamValues", |m| match m {
            BridgeMsg::ParamValues(values) => values
                .iter()
                .find(|v| v.id == id)
                .map(|v| (v.value, v.text.clone())),
            _ => None,
        })
    }

    /// Waits for a live report for the parameter at `value` within 1e-6.
    pub fn expect_value_of(&mut self, id: u32, value: f64) -> String {
        self.expect("ParamValues", |m| match m {
            BridgeMsg::ParamValues(values) => values
                .iter()
                .find(|v| v.id == id && (v.value - value).abs() < 1e-6)
                .map(|v| v.text.clone()),
            _ => None,
        })
    }

    /// Waits for the result of this particular state restore.
    pub fn expect_restore(
        &mut self,
        request: u32,
    ) -> Result<
        Vec<komponist_plugin_api::params::ParamValue>,
        komponist_ipc::control::StateRestoreError,
    > {
        self.expect(
            &format!("StateApplied for request {request}"),
            |m| match m {
                BridgeMsg::StateApplied {
                    request: reply,
                    result,
                } if *reply == request => Some(result.clone()),
                _ => None,
            },
        )
    }

    /// `RT priority` log lines seen so far.
    pub fn rt_logs(&self) -> Vec<(LogLevel, String)> {
        self.seen
            .iter()
            .filter_map(|m| match m {
                BridgeMsg::Log { level, message } if message.starts_with(RT_LOG_PREFIX) => {
                    Some((*level, message.clone()))
                }
                _ => None,
            })
            .collect()
    }

    /// Publishes one block of `BLOCK` frames with `events` and waits up to `timeout` for it.
    pub fn block_with(
        &mut self,
        events: &[WireEvent],
        timeout: Duration,
    ) -> Result<BlockResult, BlockError> {
        let seq = self.begin(events)?;
        let [left, right] = &mut self.output;
        self.client
            .wait_done(seq, Instant::now() + timeout, [left, right])
    }

    /// Publishes one block and returns its sequence number.
    pub fn begin(&mut self, events: &[WireEvent]) -> Result<u32, BlockError> {
        let spec = BlockSpec {
            frames: BLOCK as u32,
            flags: std::mem::take(&mut self.next_flags),
            steady_time: self.steady_time,
            // Marks the block's work interval in the bridge (macOS); the waits use their own.
            deadline: Some(Instant::now() + generous()),
            transport: WireTransport {
                tempo_bpm: 120.0,
                meter_num: 4,
                meter_den: 4,
                ..WireTransport::default()
            },
        };
        let seq = self.client.begin_block(
            &spec,
            [&self.input[0][..BLOCK], &self.input[1][..BLOCK]],
            self.sidechain
                .as_ref()
                .map(|[l, r]| [&l[..BLOCK], &r[..BLOCK]]),
            events,
        )?;
        self.steady_time += BLOCK as u64;
        Ok(seq)
    }

    /// One block whose data matters; it must succeed.
    pub fn block(&mut self, events: &[WireEvent]) -> BlockResult {
        self.block_with(events, generous())
            .unwrap_or_else(|e| panic!("block: {e:?}"))
    }

    /// Largest absolute output sample of both channels in `range` of the last block.
    pub fn peak(&self, range: std::ops::Range<usize>) -> f32 {
        self.output
            .iter()
            .flat_map(|c| c[range.clone()].iter())
            .fold(0.0f32, |m, s| m.max(s.abs()))
    }

    /// `Shutdown` and the exit status.
    pub fn shutdown(&mut self) -> ProcessExit {
        self.send(ControlMsg::Shutdown);
        self.wait_exit()
    }

    /// Closes the app's end of the control channel, as if the app died.
    pub fn close_channel(&mut self) {
        #[cfg(unix)]
        rustix::net::shutdown(&self.channel, rustix::net::Shutdown::Both).unwrap();
        // Windows: a pipe has no half-close; replacing the end drops (closes) it.
        #[cfg(windows)]
        drop(std::mem::replace(
            &mut self.channel,
            socket_pair().unwrap().0,
        ));
    }

    pub fn wait_exit(&mut self) -> ProcessExit {
        self.watcher
            .wait_exit(Some(answer_timeout()))
            .unwrap()
            .expect("the bridge did not exit within the test patience")
    }

    /// Waits until the bridge publishes `state` (it changes asynchronously to control messages).
    pub fn wait_state(&self, state: BridgeState) {
        komponist_testkit::wait_until(
            &format!("the bridge state becomes {state:?}"),
            komponist_testkit::PATIENCE,
            Duration::from_millis(1),
            || self.region().bridge_state() == state,
        );
    }
}

impl Drop for Bridge {
    fn drop(&mut self) {
        // Never leave a bridge behind, also when a test fails.
        let _ = self.watcher.kill();
        let _ = self.watcher.wait_exit(Some(answer_timeout()));
    }
}

/// How a null-pointer write ends a bridge: SIGSEGV, or on Windows the access violation
/// `0xC000_0005` (komponist-ipc reports an NTSTATUS crash as the signal).
#[cfg(unix)]
pub const SEGV: i32 = 11;
#[cfg(windows)]
pub const SEGV: i32 = 0xC000_0005_u32 as i32;

/// A clean exit.
pub const EXIT_OK: ProcessExit = ProcessExit {
    code: Some(0),
    signal: None,
};

/// Scheduling policy and RT priority of the bridge's RT thread (`kp-bridge-rt`), from
/// `/proc/<pid>/task/*/stat`.
pub fn rt_thread_policy(pid: u32) -> Option<(u32, u32)> {
    for entry in std::fs::read_dir(format!("/proc/{pid}/task")).ok()? {
        let dir = entry.ok()?.path();
        let comm = std::fs::read_to_string(dir.join("comm")).unwrap_or_default();
        if comm.trim() != "kp-bridge-rt" {
            continue;
        }
        let stat = std::fs::read_to_string(dir.join("stat")).ok()?;
        let fields: Vec<&str> = stat[stat.rfind(')')? + 2..].split_whitespace().collect();
        // Fields 41 (policy) and 40 (rt_priority); `fields[0]` is field 3.
        return Some((fields[38].parse().ok()?, fields[37].parse().ok()?));
    }
    None
}

/// CPU time of process `pid` (all threads) in seconds.
pub fn cpu_seconds(pid: u32) -> f64 {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap();
    let fields: Vec<&str> = stat[stat.rfind(')').unwrap() + 2..]
        .split_whitespace()
        .collect();
    // utime and stime: fields 14 and 15.
    let ticks: f64 = fields[11].parse::<f64>().unwrap() + fields[12].parse::<f64>().unwrap();
    ticks / 100.0
}
