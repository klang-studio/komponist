use klang_dsp::biquad::BiquadCoefs;

use crate::dsp::{Noise, noise_step};

use super::bipolar_sample;

/// Independent transposed direct-form-II air filters, held in adjacent lanes.
pub(super) struct AirFilters {
    s1: [f32; 2],
    s2: [f32; 2],
    b0: [f32; 2],
    a1: [f32; 2],
    a2: [f32; 2],
}

impl AirFilters {
    pub(super) fn new(coefs: [BiquadCoefs; 2]) -> Self {
        debug_assert!(coefs.iter().all(|c| c.b1 == 0.0 && c.b2 == -c.b0));
        Self {
            s1: [0.0; 2],
            s2: [0.0; 2],
            b0: coefs.map(|c| c.b0),
            a1: coefs.map(|c| c.a1),
            a2: coefs.map(|c| c.a2),
        }
    }

    #[inline]
    pub(super) fn tick(&mut self, input: [f32; 2]) -> [f32; 2] {
        let feed: [f32; 2] = std::array::from_fn(|i| self.b0[i] * input[i]);
        let output = std::array::from_fn(|i| feed[i] + self.s1[i]);
        #[cfg(any(target_arch = "aarch64", target_feature = "fma"))]
        {
            self.s1 = std::array::from_fn(|i| (-self.a1[i]).mul_add(output[i], self.s2[i]));
            self.s2 = std::array::from_fn(|i| (-self.a2[i]).mul_add(output[i], -feed[i]));
        }
        #[cfg(not(any(target_arch = "aarch64", target_feature = "fma")))]
        {
            self.s1 = std::array::from_fn(|i| 0.0 * input[i] - self.a1[i] * output[i] + self.s2[i]);
            self.s2 = std::array::from_fn(|i| -feed[i] - self.a2[i] * output[i]);
        }
        output
    }
}

/// Separate xorshift states supply the four uniform draws of turbulent air
/// and the independent rush through the pallet.
pub(super) struct AirNoise {
    gust: [u32; 4],
    rush: Noise,
}

impl AirNoise {
    pub(super) fn new(seed: u32) -> Self {
        let start = |stream: u32| {
            let mut state = seed.wrapping_add(stream.wrapping_mul(0x9e37_79b9));
            state = (state ^ (state >> 16)).wrapping_mul(0x21f0_aaad);
            state = (state ^ (state >> 15)).wrapping_mul(0x735a_2d97);
            (state ^ (state >> 15)).max(1)
        };
        Self {
            gust: [1, 2, 3, 4].map(start),
            rush: Noise::new(start(5)),
        }
    }

    #[inline]
    pub(super) fn next(&mut self) -> (f32, f32) {
        self.gust = self.gust.map(noise_step);
        let [a, b, c, d] = self.gust.map(bipolar_sample);
        ((a + b + c + d) * 0.866, bipolar_sample(self.rush.next()))
    }
}
