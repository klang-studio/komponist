//! Waiting and timing helpers shared by komponist's tests (#231). A dev-dependency of the crates
//! whose tests wait for other threads or processes; never a dependency of shipped code.
//!
//! Tests assert behaviour (counts, ordering, "it happened"), not how fast it happened. Where a
//! test has to wait for another thread or process, it waits with [`wait_until`] or [`wait_for`]
//! (or a loop with a [`Deadline`] when its failure message needs more than a name) up to a
//! *patience* ([`PATIENCE`] unless the test needs less); where a latency bound is the
//! point of a default test, it is [`scaled`]. Both follow one factor, the environment variable
//! [`TIME_SCALE_VAR`] (`KOMPONIST_TEST_TIME_SCALE`, default 1): a slow machine or a sanitizer run
//! sets e.g. `KOMPONIST_TEST_TIME_SCALE=4` instead of every test growing its own deadline.
//! Measurements with tight bounds belong to the ignored perf suites (`docs/PERFORMANCE.md`).

#![forbid(unsafe_code)]

use std::sync::OnceLock;
use std::time::{Duration, Instant};

/// The environment variable that scales every patience and latency bound of the tests: a number
/// of at least 1 (`2`, `10`), default 1. It only gives a slow machine more time; tests keep fixed
/// delays (a retry interval, a fixture's sleep) below their unscaled bounds, not below shrunk ones.
pub const TIME_SCALE_VAR: &str = "KOMPONIST_TEST_TIME_SCALE";

/// How long a test waits for something that normally takes milliseconds (a thread, a child
/// process, a file) before it fails, before scaling. Generous on purpose: a wait ends as soon as
/// its condition holds, so only a broken test ever waits this long.
pub const PATIENCE: Duration = Duration::from_secs(30);

/// How often [`wait_until`] looks again when a test has no better poll interval.
pub const POLL: Duration = Duration::from_millis(2);

/// The factor of [`TIME_SCALE_VAR`]. Panics on a value that is not a finite number of at least 1,
/// so a typo does not silently run the suite unscaled.
pub fn time_scale() -> f64 {
    static SCALE: OnceLock<f64> = OnceLock::new();
    *SCALE.get_or_init(|| match std::env::var(TIME_SCALE_VAR) {
        Ok(value) => parse_scale(&value)
            .unwrap_or_else(|| panic!("{TIME_SCALE_VAR}={value:?} is not a number of at least 1")),
        Err(_) => 1.0,
    })
}

fn parse_scale(value: &str) -> Option<f64> {
    value
        .trim()
        .parse::<f64>()
        .ok()
        .filter(|scale| scale.is_finite() && *scale >= 1.0)
}

/// `bound` times [`time_scale`]: a patience or a latency bound as this machine may need it.
pub fn scaled(bound: Duration) -> Duration {
    bound.mul_f64(time_scale())
}

/// Waits until `done` returns true, calling it every `poll`; panics naming `what` once
/// [`scaled`]`(patience)` has passed. `done` may do work itself (process a block, pump a loop).
#[track_caller]
pub fn wait_until(what: &str, patience: Duration, poll: Duration, mut done: impl FnMut() -> bool) {
    wait_for(what, patience, poll, || done().then_some(()));
}

/// Waits until `ready` returns a value and returns it, calling `ready` every `poll`; panics naming
/// `what` once [`scaled`]`(patience)` has passed.
#[track_caller]
pub fn wait_for<T>(
    what: &str,
    patience: Duration,
    poll: Duration,
    mut ready: impl FnMut() -> Option<T>,
) -> T {
    let patience = scaled(patience);
    let deadline = Instant::now() + patience;
    loop {
        if let Some(value) = ready() {
            return value;
        }
        let now = Instant::now();
        assert!(now < deadline, "timed out after {patience:?}: {what}");
        std::thread::sleep(poll.min(deadline - now));
    }
}

/// The end of a [`scaled`] patience, for a wait loop that reports more than a name when it gives
/// up (the events it saw, a status): `assert!(!deadline.passed(), "… {seen:?}")`. Prefer
/// [`wait_until`] where a name says enough.
#[derive(Debug, Clone, Copy)]
pub struct Deadline(Instant);

impl Deadline {
    /// [`scaled`]`(patience)` from now.
    pub fn after(patience: Duration) -> Deadline {
        Deadline(Instant::now() + scaled(patience))
    }

    /// Whether the deadline has passed.
    pub fn passed(&self) -> bool {
        Instant::now() >= self.0
    }

    /// The instant itself (for APIs that take a deadline).
    pub fn instant(&self) -> Instant {
        self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scales_parse_as_finite_numbers_of_at_least_one() {
        assert_eq!(parse_scale("2"), Some(2.0));
        assert_eq!(parse_scale(" 1.5 "), Some(1.5));
        assert_eq!(parse_scale("1"), Some(1.0));
        for bad in ["0.5", "0", "-1", "inf", "NaN", "", "x"] {
            assert_eq!(parse_scale(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn a_wait_returns_the_value_once_ready() {
        let mut calls = 0;
        let value = wait_for("the third call", PATIENCE, Duration::ZERO, || {
            calls += 1;
            (calls == 3).then_some(calls * 10)
        });
        assert_eq!((value, calls), (30, 3));
    }

    #[test]
    #[should_panic(expected = "timed out after")]
    fn a_wait_that_never_ends_panics_with_its_name() {
        wait_until("never", Duration::ZERO, Duration::ZERO, || false);
    }
}
