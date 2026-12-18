//! The acoustic toms (concept §4.3, spike round 5, variant b): resynthesized from CC0 recordings
//! of a 14″, 18″ and 22″ tom (Karoryfer Samples, Big Rusty Drums, centre hits, close mic), about
//! 60 partials per layer with two-slope decays, noise bands, the recorded attack and the measured
//! pitch glide.
//!
//! Tom 1/2/3 play the 14/18/22″ at their recorded pitch. Tuning moves a tom by up to about
//! ±3 semitones on its own size; beyond that it crossfades (equal power) to the neighbouring size,
//! retuned to the same pitch, so a tom tuned an octave down sounds like a bigger drum, not a
//! slowed-down small one.

use crate::grid::Span;
use crate::resynth::{Controls, Voice};
use crate::sampler::store;

/// The fundamentals of the recorded 14″, 18″ and 22″ toms (Hz, spike round 5).
pub const NOMINAL: [f32; 3] = [95.5, 63.5, 44.5];
/// Semitones a size plays alone around its own pitch (narrower where two sizes are closer).
const OWN: f32 = 3.0;

/// One tom: a voice per recorded size, the ones its tuning selects sound.
pub struct Tom {
    /// Which tom (0 … 2): its own size and pitch.
    index: usize,
    voices: Vec<Box<Voice>>,
    /// The sizes' gains at the last strike or configuration, which the sympathetic input
    /// follows too.
    weights: [f32; 3],
}

impl Tom {
    /// Tom `index` at rate `fs` (non-RT); silent if the recordings are missing.
    pub fn new(index: usize, fs: f32) -> Self {
        let voices = store()
            .map(|s| s.toms.iter().map(|m| Voice::new(m, fs)).collect())
            .unwrap_or_default();
        let mut weights = [0.0; 3];
        weights[index] = 1.0;
        Tom {
            index,
            voices,
            weights,
        }
    }

    /// Tunes the tom `tune` semitones from its own pitch, with `c`, for the sympathetic
    /// resonance before (or without) a strike: the sizes' weights, and the sounding sizes' modes at
    /// their middle layer (allocation-free).
    pub fn configure(&mut self, tune: f32, c: Controls) {
        let f = self.tune(tune);
        for (k, voice) in self.voices.iter_mut().enumerate() {
            let w = self.weights[k];
            if w > 0.0 {
                voice.prepare(
                    w.sqrt(),
                    Controls {
                        tune: size_tune(f, k),
                        ..c
                    },
                );
            }
        }
    }

    /// A strike at velocity `v` (0 … 1), tuned `tune` semitones from the tom's own pitch.
    pub fn strike(&mut self, v: f32, tune: f32, c: Controls) {
        let f = self.tune(tune);
        for (k, voice) in self.voices.iter_mut().enumerate() {
            let w = self.weights[k];
            if w > 0.0 {
                voice.strike(
                    v,
                    w.sqrt(),
                    Controls {
                        tune: size_tune(f, k),
                        ..c
                    },
                );
            }
        }
    }

    /// The pitch (Hz) `tune` semitones from the tom's own; sets the sizes' weights for it.
    fn tune(&mut self, tune: f32) -> f32 {
        let f = NOMINAL[self.index] * crate::filter::semis(tune);
        self.weights = weights(f);
        f
    }

    /// Adds the frames of `span` to `out`; `input` (as many frames, or none) excites the
    /// sounding sizes.
    pub fn render(&mut self, input: &[f32], out: &mut [f32], span: Span) {
        for (voice, &w) in self.voices.iter_mut().zip(&self.weights) {
            if w > 0.0 {
                voice.render_with(input, out, span);
            } else {
                voice.render(out, span);
            }
        }
    }

    pub fn idle(&self) -> bool {
        self.voices.iter().all(|v| v.idle())
    }

    pub fn reset(&mut self) {
        for v in &mut self.voices {
            v.reset();
        }
    }

    /// Whether the recordings are there.
    #[cfg(test)]
    pub fn loaded(&self) -> bool {
        !self.voices.is_empty()
    }
}

/// The tuning (semitones) of size `k` that plays pitch `f` (Hz).
fn size_tune(f: f32, k: usize) -> f32 {
    12.0 * (f / NOMINAL[k]).log2()
}

/// The sizes' gains (summing to 1, equal power when rooted) for a pitch `f` (Hz).
pub fn weights(f: f32) -> [f32; 3] {
    let mut w = [0.0; 3];
    if f >= NOMINAL[0] {
        w[0] = 1.0;
        return w;
    }
    if f <= NOMINAL[2] {
        w[2] = 1.0;
        return w;
    }
    // Between a higher size a and a lower size b.
    let a = if f >= NOMINAL[1] { 0 } else { 1 };
    let b = a + 1;
    let gap = 12.0 * (NOMINAL[a] / NOMINAL[b]).log2();
    let own = OWN.min((gap - 1.0) / 2.0);
    let below_a = 12.0 * (NOMINAL[a] / f).log2();
    let u = ((below_a - own) / (gap - 2.0 * own)).clamp(0.0, 1.0);
    w[a] = 1.0 - u;
    w[b] = u;
    w
}
