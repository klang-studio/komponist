use super::{
    filter::{Biquad, Kind},
    oversample::Oversampler,
};
use crate::dsp::{FS, TAU};
#[inline]
fn sat(x: f32) -> f32 {
    let x = x.clamp(-3.0, 3.0);
    x * (27.0 + x * x) / (27.0 + 9.0 * x * x)
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum AmpKind {
    Clean,
    Crunch,
    Lead,
    Bass,
}

#[derive(Default, Clone, Copy)]
struct Stage {
    gain: f32,
    bias: f32,
    idle: f32,
    hp_a: f32,
    hp_x: f32,
    hp_y: f32,
    lp_a: f32,
    lp_y: f32,
}
impl Stage {
    fn new(gain: f32, bias: f32, hp: f32, lp: f32, fs: f32) -> Self {
        Stage {
            gain,
            bias,
            idle: sat(bias),
            hp_a: (-TAU * hp / fs).exp(),
            hp_x: 0.0,
            hp_y: 0.0,
            lp_a: 1.0 - (-TAU * lp / fs).exp(),
            lp_y: 0.0,
        }
    }
    #[inline]
    fn process(&mut self, b: &mut [f32; 4]) {
        // The filters carry state across phases. Separate them so the four
        // independent nonlinear evaluations can run in parallel.
        for x in &mut *b {
            self.hp_y = self.hp_a * (self.hp_y + *x - self.hp_x);
            self.hp_x = *x;
            *x = self.hp_y;
        }
        let shaped = b.map(|x| sat(self.gain * x + self.bias) - self.idle);
        for (x, s) in b.iter_mut().zip(shaped) {
            self.lp_y += self.lp_a * (s - self.lp_y);
            *x = self.lp_y;
        }
    }
}

pub struct Amp {
    os: Oversampler,
    stages: [Stage; 3],
    count: usize,
    stack: [Biquad; 3],
    sag: f32,
    sag_a: f32,
    pub sag_amount: f32,
    power_drive: f32,
    out_gain: f32,
}

impl Amp {
    /// gain, bass, mid, treble in 0…1.
    pub fn new(kind: AmpKind, gain: f32, bass: f32, mid: f32, treble: f32) -> Self {
        let fs = FS * 4.;
        let g = 0.25 + 1.5 * gain;
        let mut stages = std::array::from_fn(|_| Stage::default());
        let active: &[Stage] = match kind {
            AmpKind::Clean => &[Stage::new(2.2 * g, 0.12, 25.0, 12000.0, fs)],
            AmpKind::Crunch => &[
                Stage::new(9.0 * g, 0.18, 60.0, 9000.0, fs),
                Stage::new(5.0, 0.12, 150.0, 7500.0, fs),
            ],
            AmpKind::Lead => &[
                Stage::new(22.0 * g, 0.2, 120.0, 8000.0, fs),
                Stage::new(11.0, 0.15, 300.0, 6500.0, fs),
                Stage::new(5.0, 0.1, 80.0, 6000.0, fs),
            ],
            AmpKind::Bass => &[Stage::new(3.0 * g, 0.1, 20.0, 9000.0, fs)],
        };
        let count = active.len();
        for (slot, s) in stages.iter_mut().zip(active) {
            *slot = *s;
        }
        let mid_c = if kind == AmpKind::Bass { 500.0 } else { 650.0 };
        let stack = [
            Biquad::new_fs(Kind::LowShelf((bass - 0.5) * 14.0), 110.0, 0.7, fs),
            Biquad::new_fs(Kind::Peak((mid - 0.5) * 14.0 - 3.0), mid_c, 0.8, fs),
            Biquad::new_fs(Kind::HighShelf((treble - 0.5) * 14.0), 2800.0, 0.7, fs),
        ];
        let (power_drive, out_gain) = match kind {
            AmpKind::Clean => (0.7, 1.4),
            AmpKind::Crunch => (1.3, 0.9),
            AmpKind::Lead => (1.6, 0.8),
            AmpKind::Bass => (0.8, 1.3),
        };
        Amp {
            count,
            os: Oversampler::default(),
            stages,
            stack,
            sag: 0.0,
            sag_a: 1.0 - (-1.0 / (0.06 * fs)).exp(),
            sag_amount: 1.2,
            power_drive,
            out_gain,
        }
    }
    #[inline]
    pub fn tick(&mut self, x: f32) -> f32 {
        let mut b = self.os.up(x);
        for stage in &mut self.stages[..self.count] {
            stage.process(&mut b);
        }
        for band in &mut self.stack {
            for y in &mut b {
                *y = band.tick(*y);
            }
        }
        let drive = b.map(|y| {
            // Power amp: push-pull (symmetric) with supply sag that lowers the drive after loud passages.
            self.sag += self.sag_a * (y.abs() - self.sag);
            1.0 + self.sag_amount * self.sag
        });
        for (v, d) in b.iter_mut().zip(drive) {
            *v = sat((self.power_drive / d) * *v) * self.out_gain;
        }

        self.os.down(b)
    }
}

impl Amp {
    pub fn update(&mut self, next: Self) {
        for (stage, other) in self.stages.iter_mut().zip(next.stages) {
            *stage = Stage {
                hp_x: stage.hp_x,
                hp_y: stage.hp_y,
                lp_y: stage.lp_y,
                ..other
            };
        }
        self.count = next.count;
        self.power_drive = next.power_drive;
        self.out_gain = next.out_gain;
        for (f, n) in self.stack.iter_mut().zip(next.stack) {
            f.update(n);
        }
    }
}

#[test]
fn four_phases_match_sequential_stage_processing() {
    let mut stage = Stage::new(22., 0.2, 120., 8000., FS * 4.);
    let mut reference = stage;
    for mut block in [[0., 0.01, -0.02, 0.3], [0.8, -0.4, 0., 0.], [0.; 4]] {
        let expected = block.map(|x| {
            let y = reference.hp_a * (reference.hp_y + x - reference.hp_x);
            reference.hp_x = x;
            reference.hp_y = y;
            let shaped = sat(reference.gain * y + reference.bias) - reference.idle;
            reference.lp_y += reference.lp_a * (shaped - reference.lp_y);
            reference.lp_y
        });
        stage.process(&mut block);
        assert_eq!(block, expected);
    }
}
