//! macOS: the bridge ends with the app (#218).
//!
//! A bridge leaves its main loop when the app closes the control socket, but only while that loop
//! runs: one stuck in a plugin call (loading, opening the editor) would outlive a crashed app,
//! with its RT thread and locked shared memory. Linux and Windows end such a bridge from the app's
//! side (`PR_SET_PDEATHSIG`, a job object; `komponist_bridge_protocol::process`). macOS has neither, so the
//! bridge watches the app itself: the app names its pid in
//! [`PARENT_PID_ENV`](komponist_bridge_protocol::process::PARENT_PID_ENV), and a thread waits on a kqueue
//! `EVFILT_PROC` / `NOTE_EXIT` filter for it, then ends the process with `_exit` (no plugin code
//! runs after that; the app is gone, nothing is left to save).
//!
//! With the variable set, a bridge that cannot watch the app (a bad value, no kqueue, no thread)
//! ends before any plugin code runs, and so does one whose watch fails later: the app then sees a
//! bridge that failed to start, or crashed, rather than one it might leave behind. Started
//! without the variable (a tool or a test running `komponist-plugin-bridge` directly), the bridge
//! watches nothing and ends on socket EOF only, as before.

use std::os::fd::OwnedFd;
use std::time::Duration;

use rustix::buffer::spare_capacity;
use rustix::event::kqueue::{Event, EventFilter, EventFlags, ProcessEvents, kevent, kqueue};
use rustix::io::Errno;
use rustix::process::Pid;

use crate::exit;

/// Starts watching the app named in the environment; ends the process at once if it is gone or
/// cannot be watched (module docs).
pub(crate) fn start() {
    let Some(value) = std::env::var_os(komponist_bridge_protocol::process::PARENT_PID_ENV) else {
        return;
    };
    let Some(app) = value
        .to_str()
        .and_then(|v| v.parse::<i32>().ok())
        .and_then(Pid::from_raw)
    else {
        fail(&format!("not a pid: {}", value.to_string_lossy()));
    };
    let kq = match watch(app) {
        Ok(kq) => kq,
        // The app died before the bridge got here.
        Err(Errno::SRCH) => gone(),
        Err(e) => fail(&format!("pid {}: {e}", app.as_raw_pid())),
    };
    let spawned = std::thread::Builder::new()
        .name("kp-app-watch".into())
        .spawn(move || wait(&kq));
    if let Err(e) = spawned {
        fail(&format!("no thread: {e}"));
    }
}

/// A kqueue with an exit filter on `app`.
fn watch(app: Pid) -> Result<OwnedFd, Errno> {
    let kq = kqueue()?;
    let filter = EventFilter::Proc {
        pid: app,
        flags: ProcessEvents::EXIT,
    };
    let change = Event::new(filter, EventFlags::ADD, core::ptr::null_mut());
    // SAFETY: the change refers to a pid, not to a file descriptor; the zero-capacity event list
    // makes this a pure registration that returns at once.
    unsafe {
        kevent::<_, &mut Vec<Event>>(&kq, &[change], &mut Vec::new(), Some(Duration::ZERO))?;
    }
    Ok(kq)
}

/// Blocks until the app has exited, then ends the bridge.
fn wait(kq: &OwnedFd) -> ! {
    let mut events: Vec<Event> = Vec::with_capacity(1);
    loop {
        events.clear();
        // SAFETY: the only registered filter refers to a pid.
        // The spare capacity is the event list (a `&mut Vec` would be its length, zero here,
        // and make `kevent` return at once).
        match unsafe { kevent(kq, &[], spare_capacity(&mut events), None) } {
            Ok(n) if n > 0 => gone(),
            // EINTR, or a spurious wake-up.
            Ok(_) | Err(Errno::INTR) => {}
            // Without the watch the bridge could outlive the app: end it now.
            Err(e) => fail(&format!("the watch failed: {e}")),
        }
    }
}

/// The app cannot be watched: end now, before (or whatever) plugin code runs. The message goes to
/// stderr, which the app logs.
fn fail(why: &str) -> ! {
    eprintln!("komponist-bridge: cannot watch the app: {why}");
    // SAFETY: as in `gone`.
    unsafe { libc::_exit(i32::from(exit::FAILURE)) }
}

/// The app is gone: end now, whatever the main thread is doing.
fn gone() -> ! {
    // SAFETY: ends the process without running exit handlers or plugin code; the app that would
    // need anything from this bridge is gone.
    unsafe { libc::_exit(i32::from(exit::FAILURE)) }
}
