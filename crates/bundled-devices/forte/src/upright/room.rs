//! Audience perspective from the listening study. The strings and body feed
//! one centred source. Opposite all-pass coefficients give the two ears
//! different phases with the same magnitude response at every frequency.

use klang_dsp::biquad::{Biquad, BiquadCoefs};

pub(super) struct Room {
    eq: [(Biquad, BiquadCoefs); 2],
    stages: [AllPass; 3],
    quiet: usize,
    drain: usize,
}

impl Room {
    pub(super) fn new(rate: f32) -> Self {
        // The study used these delays at 48 kHz. Their sum is the main
        // impulse's arrival time (about 28 ms), independent of block size.
        let stages = [(53., 0.28), (461., 0.25), (827., -0.18)].map(|(delay, gain)| {
            let frames = (delay * rate / 48_000.).round().max(1.) as usize;
            AllPass {
                gain,
                line: vec![[0.; 2]; frames].into_boxed_slice(),
                cursor: 0,
            }
        });
        // Wait for a complete traversal below threshold before sleeping.
        let drain = stages.iter().map(|s| s.line.len()).sum();
        Self {
            eq: [
                (Biquad::default(), BiquadCoefs::high_shelf(1800., 2., rate)),
                (
                    Biquad::default(),
                    BiquadCoefs::peaking(1000., 0.75, -7., rate),
                ),
            ],
            stages,
            quiet: drain,
            drain,
        }
    }

    pub(super) fn reset(&mut self) {
        for (filter, _) in &mut self.eq {
            filter.reset();
        }
        for stage in &mut self.stages {
            stage.line.fill([0.; 2]);
            stage.cursor = 0;
        }
        self.quiet = self.drain;
    }

    pub(super) fn is_silent(&self) -> bool {
        self.quiet >= self.drain
    }

    pub(super) fn tick(&mut self, input: f32) -> [f32; 2] {
        // Linear filters commute, so both channels share the EQ.
        let mut x = input;
        for (filter, coefs) in &mut self.eq {
            x = filter.tick(x, coefs);
        }
        let mut pair = [x; 2];
        let mut peak = pair[0].abs();
        for stage in &mut self.stages {
            pair = stage.tick(pair);
            peak = peak.max(pair[0].abs()).max(pair[1].abs());
        }
        self.quiet = if peak < 1e-7 {
            self.quiet.saturating_add(1)
        } else {
            0
        };
        pair
    }
}

struct AllPass {
    gain: f32,
    line: Box<[[f32; 2]]>,
    cursor: usize,
}

impl AllPass {
    fn tick(&mut self, [l, r]: [f32; 2]) -> [f32; 2] {
        let cell = &mut self.line[self.cursor];
        let left = self.gain * l + cell[0];
        let right = -self.gain * r + cell[1];
        *cell = [l - self.gain * left, r + self.gain * right];
        self.cursor += 1;
        if self.cursor == self.line.len() {
            self.cursor = 0;
        }
        [left, right]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn room_drains_and_resets_at_every_rate() {
        for rate in [8000., 44100., 48000., 96000., 192000., 384000.] {
            let mut room = Room::new(rate);
            assert!(room.is_silent());
            let first = room.tick(1.);
            assert!(!room.is_silent());
            let mut peak = (0, 0.);
            for i in 1..rate as usize {
                let [l, r] = room.tick(0.);
                assert!(l.is_finite() && r.is_finite());
                if l.abs() > peak.1 {
                    peak = (i, l.abs());
                }
            }
            assert!((peak.0 as f32 - 1341. * rate / 48000.).abs() <= 1.5);
            assert!(room.is_silent());
            room.tick(1.);
            room.reset();
            assert_eq!(room.tick(0.), [0.; 2]);
            assert_eq!(room.tick(1.), first);
        }
    }
}
