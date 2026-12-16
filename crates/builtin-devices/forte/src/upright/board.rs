//! The soundboard and case: a small feedback delay network.

use super::options::UprightOptions;

pub(super) const BOARD_LINES: usize = 8;
/// The board's level below which it counts as silent (−120 dBFS).
const BOARD_SILENCE: f32 = 1e-6;
/// Delay lengths at 48 kHz, 2.4 … 12 ms: dense, short and uncorrelated.
const BOARD_DELAYS: [f32; BOARD_LINES] = [113., 167., 229., 293., 359., 431., 503., 587.];

/// A small feedback delay network standing in for the soundboard and case.
pub(super) struct Board {
    /// Each line holds the longest delay at the board's rate, sized in [`Board::new`].
    lines: [Box<[f32]>; BOARD_LINES],
    pub(super) capacity: usize,
    pub(super) lengths: [usize; BOARD_LINES],
    cursor: usize,
    /// The largest output sample of the last rendered block.
    /// Samples since anything in the network rose above [`BOARD_SILENCE`]: the board is silent
    /// once a full turn of its longest line has passed without it.
    quiet: usize,
    gain: [f32; BOARD_LINES],
    lowpass: [f32; BOARD_LINES],
    pole: f32,
    input_hp: f32,
    hp_pole: f32,
    rate: f32,
    settings: (f32, f32),
}

impl Board {
    pub(super) fn new(rate: f32) -> Self {
        let scale = rate / 48_000.;
        // Every rate keeps the network's ratios: the lines grow with it instead of being cut.
        let lengths = BOARD_DELAYS.map(|d| ((d * scale) as usize).max(1));
        let capacity = lengths.iter().max().copied().unwrap_or(1) + 1;
        let mut board = Self {
            lines: [(); BOARD_LINES].map(|_| vec![0.; capacity].into_boxed_slice()),
            capacity,
            lengths,
            cursor: 0,
            quiet: usize::MAX,
            gain: [0.; BOARD_LINES],
            lowpass: [0.; BOARD_LINES],
            pole: 0.,
            input_hp: 0.,
            hp_pole: 1. - (-std::f32::consts::TAU * 90. / rate).exp(),
            rate,
            settings: (0., 0.),
        };
        let defaults = UprightOptions::default();
        board.tune(defaults.tail, defaults.warmth_hz);
        board
    }

    /// Low-frequency decay time `tail` (the calibrated body has 0.45 s); the
    /// loop lowpass at `warmth_hz` shortens the top.
    pub(super) fn tune(&mut self, tail: f32, warmth_hz: f32) {
        if self.settings == (tail, warmth_hz) {
            return;
        }
        self.settings = (tail, warmth_hz);
        let rate = self.rate;
        self.gain = self
            .lengths
            .map(|n| 10f32.powf(-3. * n as f32 / (tail.max(0.05) * rate)));
        let corner = warmth_hz.clamp(500., 0.45 * rate);
        self.pole = 1. - (-std::f32::consts::TAU * corner / rate).exp();
    }

    pub(super) fn reset(&mut self) {
        for line in self.lines.iter_mut() {
            line.fill(0.);
        }
        self.lowpass = [0.; BOARD_LINES];
        self.input_hp = 0.;
        self.cursor = 0;
        self.quiet = usize::MAX;
    }

    /// Whether the board's tail has died away.
    pub(super) fn is_silent(&self) -> bool {
        self.quiet >= self.capacity
    }

    pub(super) fn render(
        &mut self,
        send: &[f32],
        amount: f32,
        left: &mut [f32],
        right: &mut [f32],
    ) {
        let capacity = self.capacity;
        for ((&x, l), r) in send.iter().zip(left.iter_mut()).zip(right.iter_mut()) {
            self.input_hp += self.hp_pole * (x - self.input_hp);
            let x = (x - self.input_hp) * amount;
            let mut taps = [0f32; BOARD_LINES];
            for (i, tap) in taps.iter_mut().enumerate() {
                let read = (self.cursor + capacity - self.lengths[i]) % capacity;
                let y = self.lines[i][read] * self.gain[i];
                self.lowpass[i] += self.pole * (y - self.lowpass[i]);
                *tap = self.lowpass[i];
            }
            // Householder feedback: lossless and fully mixing.
            let sum: f32 = taps.iter().sum::<f32>() * (2. / BOARD_LINES as f32);
            let mut loudest = 0f32;
            for (i, &tap) in taps.iter().enumerate() {
                let written = tap - sum + x;
                self.lines[i][self.cursor] = written;
                loudest = loudest.max(written.abs()).max(tap.abs());
            }
            self.quiet = if loudest < BOARD_SILENCE {
                self.quiet.saturating_add(1)
            } else {
                0
            };
            self.cursor = (self.cursor + 1) % capacity;
            let out = [
                0.5 * (taps[0] - taps[2] + taps[4] - taps[6]),
                0.5 * (taps[1] - taps[3] + taps[5] - taps[7]),
            ];
            *l += out[0];
            *r += out[1];
        }
    }
}
