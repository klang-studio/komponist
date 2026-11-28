# komponist-testkit

Waiting and timing helpers shared by komponist's tests (#231). A dev-dependency only; no shipped
crate depends on it.

## Structure

- [src/lib.rs](src/lib.rs) — `wait_until` / `wait_for` (poll a condition, fail with a name after a
  patience), `PATIENCE` (30 s), `scaled` and the one environment variable that scales them all,
  `KOMPONIST_TEST_TIME_SCALE`.

## How it works

Tests assert behaviour (counts, ordering), not wall-clock time. A test that waits for another
thread or process polls with `wait_until(what, patience, poll, condition)`, which returns as soon
as the condition holds and panics with `what` after `scaled(patience)`. A default test that must
bound a latency (a wait that ends early, a watchdog that fires) scales the bound with `scaled`.
`KOMPONIST_TEST_TIME_SCALE=4` gives every patience and bound four times as long on a slow machine;
tight measurements live in the ignored perf suites (`docs/PERFORMANCE.md`).
