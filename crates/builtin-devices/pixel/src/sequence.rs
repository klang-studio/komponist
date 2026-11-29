//! The step sequence runner: one per voice and lane (Pixel proposal §3.3).
//!
//! A runner counts the samples left in its step, so a step lasts exactly as many samples as its
//! tempo says (60 Hz at 48 kHz: 800) however the host splits the blocks. While the key is held a
//! loop repeats, and a sequence with a release step stops in front of it. Note off jumps to the
//! release step, or continues past the loop end if there is none, and plays to the end. A finished
//! sequence holds its last value.

use crate::data::STEPS;

/// The settings of one lane, from its parameters.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LaneSettings {
    /// On.
    pub on: bool,
    /// Length 1 … 64.
    pub len: usize,
    /// Loop start, 0 = none, else 1-based.
    pub loop_start: usize,
    /// Loop end, 0 = none, else 1-based.
    pub loop_end: usize,
    /// Release step, 0 = none, else 1-based.
    pub release: usize,
    /// Steps per second when not synced.
    pub rate: f64,
    /// Synced to the tempo.
    pub sync: bool,
    /// The length of a synced step in quarter notes.
    pub beats: f64,
}

impl Default for LaneSettings {
    fn default() -> Self {
        LaneSettings {
            on: false,
            len: 16,
            loop_start: 0,
            loop_end: 0,
            release: 0,
            rate: 60.0,
            sync: false,
            beats: 0.25,
        }
    }
}

impl LaneSettings {
    /// The loop as 0-based first and last step, if it is set and inside the length.
    pub fn looped(&self) -> Option<(usize, usize)> {
        (self.loop_start >= 1 && self.loop_start <= self.loop_end && self.loop_end <= self.len)
            .then(|| (self.loop_start - 1, self.loop_end - 1))
    }

    /// The 0-based release step, if it is set and inside the length.
    pub fn release_step(&self) -> Option<usize> {
        (self.release >= 1 && self.release <= self.len).then(|| self.release - 1)
    }

    /// The length of a step in samples at `rate` Hz and `bpm`.
    pub fn step_samples(&self, sample_rate: f64, bpm: f64) -> f64 {
        let samples = if self.sync {
            self.beats * 60.0 / bpm.max(1.0) * sample_rate
        } else {
            sample_rate / self.rate.max(1.0)
        };
        samples.max(1.0)
    }
}

/// Where one voice is in one sequence.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Runner {
    step: usize,
    /// Samples left in the step.
    left: f64,
    /// The step length `left` counts in (a change of tempo scales what is left).
    length: f64,
    /// Played to the end: holds the last value.
    done: bool,
    /// Note off happened.
    released: bool,
    /// The running sum of the steps entered (cumulative modes).
    sum: i32,
}

impl Default for Runner {
    fn default() -> Self {
        Runner {
            step: 0,
            left: 1.0,
            length: 1.0,
            done: false,
            released: false,
            sum: 0,
        }
    }
}

/// The cumulative sum stays within ± this (far beyond any audible pitch).
const SUM_LIMIT: i32 = 1 << 12;

impl Runner {
    /// The 0-based step it plays.
    pub fn step(&self) -> usize {
        self.step
    }

    /// Whether it played to the end.
    pub fn done(&self) -> bool {
        self.done
    }

    /// The 0-based step it plays: [`Runner::step`] within the lane's length, which an edit can
    /// shorten under it (it moves to the end at its next step).
    pub fn position(&self, settings: &LaneSettings) -> usize {
        self.step.min(settings.len.max(1) - 1).min(STEPS - 1)
    }

    /// The value of the step it plays.
    pub fn value(&self, values: &[i8; STEPS], settings: &LaneSettings) -> i8 {
        values[self.position(settings)]
    }

    /// The sum of the values of every step entered since the start.
    pub fn sum(&self) -> i32 {
        self.sum
    }

    /// Starts at step 1 with `samples` per step; `phase` (−0.5 … 0.5) of the first step has
    /// already passed (negative: the first step is longer), to stay on the transport's grid.
    pub fn start(&mut self, values: &[i8; STEPS], samples: f64, phase: f64) {
        *self = Runner {
            step: 0,
            left: (samples * (1.0 - phase)).max(1.0),
            length: samples,
            done: false,
            released: false,
            sum: i32::from(values[0]),
        };
    }

    /// Note off: jumps to the release step, if there is one and it lies ahead.
    pub fn release(&mut self, values: &[i8; STEPS], settings: &LaneSettings, samples: f64) {
        if self.released {
            return;
        }
        self.released = true;
        if self.done {
            return;
        }
        if let Some(release) = settings.release_step()
            && self.step <= release
        {
            self.enter(release, values);
            self.left = samples;
            self.length = samples;
        }
    }

    fn enter(&mut self, step: usize, values: &[i8; STEPS]) {
        self.step = step;
        self.sum = (self.sum + i32::from(values[step.min(STEPS - 1)])).clamp(-SUM_LIMIT, SUM_LIMIT);
    }

    /// Moves one sample on, with steps of `samples` samples now. Returns whether the step changed.
    pub fn tick(&mut self, values: &[i8; STEPS], settings: &LaneSettings, samples: f64) -> bool {
        if self.done {
            return false;
        }
        if samples != self.length {
            self.left *= samples / self.length;
            self.length = samples;
        }
        self.left -= 1.0;
        let mut changed = false;
        // A step of at least one sample: at most one step per sample.
        if self.left <= 0.0 {
            self.left += samples;
            changed = self.next(values, settings);
        }
        changed
    }

    fn next(&mut self, values: &[i8; STEPS], settings: &LaneSettings) -> bool {
        let len = settings.len.clamp(1, STEPS);
        let at = self.step;
        let next = if self.released {
            at + 1
        } else if let Some((first, last)) = settings.looped()
            && at == last
        {
            first
        } else if let Some(release) = settings.release_step()
            && at + 1 >= release
        {
            // Held in front of the release part.
            return false;
        } else {
            at + 1
        };
        if next >= len {
            self.done = true;
            self.step = len - 1;
            return at != self.step;
        }
        self.enter(next, values);
        true
    }
}
