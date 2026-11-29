//! One chip channel: the 32-step tables (pulse, triangle, the drawn wave), the 15-bit LFSR noise,
//! the 4-bit volume table, and the oscillator that plays them with or without band-limited steps.

use crate::data::WAVE_LEN;
use crate::params::PULSE_EIGHTHS;

/// The 4-bit triangle: 16 steps up, 16 down.
pub const TRIANGLE: [u8; WAVE_LEN] = [
    0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 15, 14, 13, 12, 11, 10, 9, 8, 7, 6, 5, 4,
    3, 2, 1, 0,
];

/// The pulse of width `width` (index into [`PULSE_EIGHTHS`]: 12.5, 25, 50, 75 %) as a 32-step
/// table: high (15) for the first eighths, low (0) for the rest.
pub const fn pulse_table(width: usize) -> [u8; WAVE_LEN] {
    let high = PULSE_EIGHTHS[width] * (WAVE_LEN / 8);
    let mut table = [0; WAVE_LEN];
    let mut i = 0;
    while i < high {
        table[i] = 15;
        i += 1;
    }
    table
}

/// The four pulse tables.
pub const PULSES: [[u8; WAVE_LEN]; 4] = [
    pulse_table(0),
    pulse_table(1),
    pulse_table(2),
    pulse_table(3),
];

/// The channel volume (4 bit) as a gain: linear in amplitude like the chips, not in dB.
pub const GAIN: [f32; 16] = {
    let mut gain = [0.0; 16];
    let mut i = 0;
    while i < 16 {
        gain[i] = i as f32 / 15.0;
        i += 1;
    }
    gain
};

/// The noise clock periods in clock ticks of [`NOISE_CLOCK`], fastest first: the 16 coarse noise
/// pitches.
pub const NOISE_PERIODS: [u16; 16] = [
    4, 8, 16, 32, 64, 96, 128, 160, 202, 254, 380, 508, 762, 1016, 2034, 4068,
];

/// The clock the noise periods count, in Hz (the classic console's 1.79 MHz).
pub const NOISE_CLOCK: f64 = 1_789_773.0;

/// The LFSR clock rate of noise pitch `index` (0 = highest) in Hz.
pub fn noise_rate(index: usize) -> f64 {
    NOISE_CLOCK / f64::from(NOISE_PERIODS[index.min(15)])
}

/// The noise pitch of a (fractional) MIDI note: the 16 pitches over C1 … C6 in steps of four
/// semitones, higher notes give faster clocks (index 0).
pub fn noise_index(note: f32) -> usize {
    15 - ((note - 24.0) / 4.0).round().clamp(0.0, 15.0) as usize
}

/// The 15-bit linear-feedback shift register of the noise channel. Long mode feeds back bits 0 and
/// 1 (period 32767), short mode bits 0 and 6 (a loop of 93 from the start state).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lfsr(u16);

impl Default for Lfsr {
    fn default() -> Self {
        Lfsr(1)
    }
}

impl Lfsr {
    /// The register's state.
    pub fn state(self) -> u16 {
        self.0
    }

    /// One clock.
    pub fn clock(&mut self, short: bool) {
        let tap = if short { 6 } else { 1 };
        let feedback = (self.0 ^ (self.0 >> tap)) & 1;
        self.0 = (self.0 >> 1) | (feedback << 14);
    }

    /// The output level: 15 while bit 0 is clear, else 0.
    pub fn level(self) -> u8 {
        if self.0 & 1 == 0 { 15 } else { 0 }
    }
}

/// A 4-bit level as a sample: 0 → −1, 15 → +1.
#[inline]
pub fn sample(level: u8) -> f32 {
    (f32::from(level) - 7.5) / 7.5
}

/// What the oscillator plays this sample.
#[derive(Clone, Copy, Debug)]
pub enum Source<'a> {
    /// A 32-step table at `steps` table steps per sample.
    Table(&'a [u8; WAVE_LEN], f64),
    /// LFSR noise at `clocks` clocks per sample, long or short (`true`).
    Noise(f64, bool),
}

/// One chip channel's oscillator. With `smooth` every step is band-limited (a two-sample polyBLEP,
/// so the output is one sample late); without it the raw steps alias on purpose.
#[derive(Clone, Copy, Debug, Default)]
pub struct Osc {
    /// Position in the table, in steps (0 ≤ phase < 32).
    phase: f64,
    /// Position between two noise clocks (0 ≤ noise < 1).
    noise: f64,
    lfsr: Lfsr,
    /// The raw level now (−1 … 1).
    level: f32,
    /// The previous sample with its corrections, output next (smooth only).
    pending: f32,
    /// Whether the phases have moved since the last restart (the first sample plays step 0).
    running: bool,
}

impl Osc {
    /// Starts a note: table and noise phase at 0, the output continues from where it is.
    pub fn restart(&mut self) {
        self.phase = 0.0;
        self.noise = 0.0;
        self.running = false;
    }

    /// Back to the state of a new oscillator.
    pub fn reset(&mut self) {
        *self = Osc::default();
    }

    /// The next sample.
    pub fn next(&mut self, source: Source<'_>, smooth: bool) -> f32 {
        let mut before = 0.0f32;
        let mut after = 0.0f32;
        let mut step = |level: f32, past: f64, osc_level: &mut f32| {
            let height = level - *osc_level;
            if height != 0.0 {
                // `past`: how much of this sample lies after the step (0 … 1).
                let t = past as f32;
                before += height * 0.5 * t * t;
                after -= height * 0.5 * (1.0 - t) * (1.0 - t);
                *osc_level = level;
            }
        };
        // The first sample after a restart plays the position 0; from then on the phase moves
        // first, so a step between two samples lands on the later one.
        let moving = std::mem::replace(&mut self.running, true);
        match source {
            Source::Table(table, inc) => {
                let inc = if moving { inc } else { 0.0 };
                let start = self.phase;
                let end = start + inc;
                let mut boundary = start.floor() + 1.0;
                while boundary <= end {
                    let index = (boundary as usize) % WAVE_LEN;
                    let past = if inc > 0.0 {
                        (end - boundary) / inc
                    } else {
                        0.0
                    };
                    step(sample(table[index]), past, &mut self.level);
                    boundary += 1.0;
                }
                self.phase = end % WAVE_LEN as f64;
                // A new note or table: the level follows the table even without a step.
                let index = (self.phase as usize) % WAVE_LEN;
                let want = sample(table[index]);
                if want != self.level {
                    step(want, 0.0, &mut self.level);
                }
            }
            Source::Noise(clocks, short) => {
                let clocks = if moving { clocks } else { 0.0 };
                let end = self.noise + clocks;
                let mut boundary = 1.0;
                while boundary <= end {
                    self.lfsr.clock(short);
                    let past = if clocks > 0.0 {
                        (end - boundary) / clocks
                    } else {
                        0.0
                    };
                    step(sample(self.lfsr.level()), past, &mut self.level);
                    boundary += 1.0;
                }
                self.noise = end - (boundary - 1.0);
                let want = sample(self.lfsr.level());
                if want != self.level {
                    step(want, 0.0, &mut self.level);
                }
            }
        }
        if smooth {
            let out = self.pending + before;
            self.pending = self.level + after;
            out
        } else {
            self.pending = self.level;
            self.level
        }
    }
}
