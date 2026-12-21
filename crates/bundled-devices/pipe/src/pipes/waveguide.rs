//! Fractional waveguide delay and phase compensation.

use core::f32::consts::TAU;

use klang_dsp::dc_block::DcBlock as Blocker;

/// Storage belongs to the voice pool. A voice starting on a shorter pipe uses
/// a smaller power-of-two prefix so its buffer stays local in the cache.
pub(super) struct Line {
    data: Box<[f32]>,
    mask: usize,
    write: usize,
}

impl Line {
    pub(super) fn new(max_delay: f32) -> Self {
        let size = Self::size(max_delay);
        Self {
            data: vec![0.0; size + 3].into_boxed_slice(),
            mask: size - 1,
            write: 0,
        }
    }

    fn size(max_delay: f32) -> usize {
        (max_delay.ceil() as usize + 4).next_power_of_two()
    }

    pub(super) fn reset(&mut self, max_delay: f32) {
        let size = Self::size(max_delay).min(self.data.len() - 3);
        self.data[..size + 3].fill(0.0);
        self.mask = size - 1;
        self.write = 0;
    }

    #[inline]
    pub(super) fn push(&mut self, x: f32) {
        self.write = (self.write + 1) & self.mask;
        self.data[self.write] = x;
        if self.write < 3 {
            self.data[self.mask + 1 + self.write] = x;
        }
    }

    #[inline]
    pub(super) fn at(&self, delay: usize) -> f32 {
        self.data[self.write.wrapping_sub(delay) & self.mask]
    }

    #[inline]
    pub(super) fn read(&self, tap: Tap) -> f32 {
        let [d, c, b, a] = tap.weights;
        let n = tap.offset;
        let start = self.write.wrapping_sub(n + 2) & self.mask;
        // The three mirrored samples let the whole cubic tap cross the wrap
        // point as an ordinary contiguous slice.
        if n != 0 {
            let points: &[f32; 4] = self.data[start..start + 4]
                .try_into()
                .expect("four tap points");
            let product = std::array::from_fn::<_, 4, _>(|i| points[i] * tap.weights[i]);
            product[3] + product[2] + product[1] + product[0]
        } else {
            self.at(n.saturating_sub(1)) * a
                + self.at(n) * b
                + self.at(n + 1) * c
                + self.at(n + 2) * d
        }
    }
}

/// A cubic Lagrange tap with coefficients constant for the entire note.
#[derive(Clone, Copy)]
pub(super) struct Tap {
    offset: usize,
    weights: [f32; 4],
}

impl Tap {
    #[inline]
    pub(super) fn new(delay: f32) -> Self {
        // Match the mirrored line's memory order once per note.
        let tap = klang_dsp::interpolation::CubicTap::scaled_first(delay);
        let [a, b, c, d] = tap.weights;
        Self {
            offset: tap.offset,
            weights: [d, c, b, a],
        }
    }
}

pub(super) struct DcBlock(Blocker);

impl DcBlock {
    pub(super) fn new(cutoff: f32, rate: f32) -> Self {
        Self(Blocker::new(cutoff, rate))
    }

    #[inline]
    pub(super) fn tick(&mut self, input: f32) -> f32 {
        self.0.process(input, 1e-20)
    }
}

pub(super) fn dc_phase_delay(cutoff: f32, fundamental: f32, rate: f32) -> f32 {
    let w = TAU * fundamental / rate;
    let r = Blocker::pole(cutoff, rate);
    klang_synth::waveguide::Frequency::new(w, w.sin_cos()).dc_block_delay(r, f32::atan2)
}

pub(super) fn low_pass_phase_delay(pole: f32, fundamental: f32, rate: f32) -> f32 {
    let w = TAU * fundamental / rate;
    klang_synth::waveguide::Frequency::new(w, w.sin_cos()).one_pole_delay(pole, f32::atan2)
}
