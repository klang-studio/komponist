use crate::dsp::{FS, TAU};
pub use klang_dsp::biquad::Rbj as Kind;
use klang_dsp::biquad::{Biquad as FilterState, BiquadCoefs};

#[derive(Clone)]
pub struct Biquad {
    coefs: BiquadCoefs,
    state: FilterState,
}

impl Biquad {
    pub fn new(kind: Kind, f: f32, q: f32) -> Self {
        Self::new_fs(kind, f, q, FS)
    }

    pub fn new_fs(kind: Kind, f: f32, q: f32, fs: f32) -> Self {
        let w = TAU * f.clamp(5.0, 0.49 * fs) / fs;
        Self {
            coefs: kind.coefficients(w.sin_cos(), q, f32::powf, f32::sqrt),
            state: FilterState::default(),
        }
    }

    pub fn set(&mut self, kind: Kind, f: f32, q: f32) {
        self.coefs = Self::new(kind, f, q).coefs;
    }

    #[inline]
    pub fn tick(&mut self, x: f32) -> f32 {
        self.state.tick(x, &self.coefs)
    }

    pub fn update(&mut self, next: Self) {
        self.coefs = next.coefs;
    }
}

impl Default for Biquad {
    fn default() -> Self {
        Self {
            coefs: BiquadCoefs {
                b0: 0.0,
                b1: 0.0,
                b2: 0.0,
                a1: 0.0,
                a2: 0.0,
            },
            state: FilterState::default(),
        }
    }
}
