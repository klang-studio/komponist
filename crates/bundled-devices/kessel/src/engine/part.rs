//! What every part of the kit shares: its parameters, its model switch, its two models and its
//! output, and the render step around the models (clear, render, fade the old model, release it,
//! trim).

use crate::kit::Smooth;
use crate::modal::MAX_BLOCK;
use crate::params::{ACOUSTIC, ANALOG, BLOCK, common};

/// Fade of the other model's tail after a model change (s).
pub(super) const MODEL_FADE: f32 = 0.010;

/// Plain parameter values of one part's block (by slot) and whether they changed since the part
/// last applied them.
pub(super) struct PartParameters {
    pub(super) values: [f32; BLOCK],
    pub(super) changed: bool,
}

impl PartParameters {
    pub(super) fn new() -> Self {
        PartParameters {
            values: [0.0; BLOCK],
            changed: true,
        }
    }

    /// The model the parameters select.
    pub(super) fn model(&self) -> usize {
        if self.values[common::MODEL].round() as usize == ANALOG {
            ANALOG
        } else {
            ACOUSTIC
        }
    }

    /// The values, if they changed since the last call (which clears the mark).
    pub(super) fn take_changed(&mut self) -> Option<[f32; BLOCK]> {
        std::mem::take(&mut self.changed).then_some(self.values)
    }
}

/// The model switch of one part: latched at a strike, the old model's tail fades.
#[derive(Clone, Copy, Debug)]
pub(super) struct ModelSwitch {
    /// The model that plays.
    pub(super) model: usize,
    /// The model that fades out.
    pub(super) old: usize,
    /// Frames left of the fade.
    pub(super) left: usize,
    /// Frames of a whole fade.
    pub(super) len: usize,
}

impl ModelSwitch {
    pub(super) fn new(fs: f32) -> Self {
        ModelSwitch {
            model: ACOUSTIC,
            old: ACOUSTIC,
            left: 0,
            len: ((MODEL_FADE * fs) as usize).max(1),
        }
    }

    /// Latches `wanted`; true when it changed.
    pub(super) fn latch(&mut self, wanted: usize) -> bool {
        if wanted == self.model {
            return false;
        }
        self.old = self.model;
        self.model = wanted;
        self.left = self.len;
        true
    }

    /// Fades the old model's buffer for `n` frames; returns the old model when its fade ended.
    /// The ramp reaches 0 at the fade's end, so the frames after it in the last block are
    /// already silent and the frames before it keep their faded tail.
    pub(super) fn fade(&mut self, bufs: &mut [[f32; MAX_BLOCK]; 2], n: usize) -> Option<usize> {
        if self.left == 0 {
            return None;
        }
        let b = &mut bufs[self.old];
        for (i, v) in b.iter_mut().take(n).enumerate() {
            let left = self.left.saturating_sub(i) as f32;
            *v *= left / self.len as f32;
        }
        self.left = self.left.saturating_sub(n);
        (self.left == 0).then_some(self.old)
    }
}

/// Close-signal level and pan of a part, smoothed, and its models' output of the current block.
pub(super) struct PartOutput {
    pub(super) gain: Smooth,
    pub(super) pan: Smooth,
    /// Acoustic and analog output of the current block.
    pub(super) buffers: [[f32; MAX_BLOCK]; 2],
}

impl PartOutput {
    pub(super) fn new() -> Self {
        PartOutput {
            gain: Smooth::new(1.0),
            pan: Smooth::new(0.0),
            buffers: [[0.0; MAX_BLOCK]; 2],
        }
    }
}

/// A sound source of a part.
pub(super) trait Model {
    /// Whether it has fallen silent.
    fn idle(&self) -> bool;
    /// Clears its tail.
    fn reset(&mut self);
}

/// Implements [`Model`] by the type's own `idle` and `reset`.
macro_rules! model {
    ($($t:ty),*) => {$(
        impl Model for $t {
            fn idle(&self) -> bool {
                <$t>::idle(self)
            }
            fn reset(&mut self) {
                <$t>::reset(self)
            }
        }
    )*};
}

model!(
    crate::membrane::Membrane,
    crate::circuit::BridgedT,
    crate::circuit::AnalogSnare,
    crate::circuit::Metal,
    crate::clap::ClapEnsemble,
    crate::circuit::AnalogClap,
    crate::toms::Tom,
    crate::sampler::Cymbal
);

/// The crash's resynthesis, absent without the recordings.
impl Model for Option<Box<crate::resynth::Voice>> {
    fn idle(&self) -> bool {
        self.as_ref().is_none_or(|v| v.idle())
    }
    fn reset(&mut self) {
        if let Some(v) = self.as_mut() {
            v.reset();
        }
    }
}

/// One part: its model switch, its acoustic and its analog model, and its output.
pub(super) struct Part<A, B> {
    pub(super) switch: ModelSwitch,
    pub(super) acoustic: A,
    pub(super) analog: B,
    pub(super) output: PartOutput,
}

impl<A: Model, B: Model> Part<A, B> {
    pub(super) fn new(fs: f32, acoustic: A, analog: B) -> Self {
        Part {
            switch: ModelSwitch::new(fs),
            acoustic,
            analog,
            output: PartOutput::new(),
        }
    }

    /// One block of `n` frames: clears both buffers, lets each model render into its own, fades
    /// the old model after a switch (and releases it at the fade's end) and applies `trim`.
    pub(super) fn render(
        &mut self,
        n: usize,
        trim: [f32; 2],
        acoustic: impl FnOnce(&mut A, &mut [f32]),
        analog: impl FnOnce(&mut B, &mut [f32]),
    ) {
        let [a, b] = &mut self.output.buffers;
        a[..n].fill(0.0);
        b[..n].fill(0.0);
        acoustic(&mut self.acoustic, &mut a[..n]);
        analog(&mut self.analog, &mut b[..n]);
        if let Some(old) = self.switch.fade(&mut self.output.buffers, n) {
            if old == ACOUSTIC {
                self.acoustic.reset();
            } else {
                self.analog.reset();
            }
        }
        scale(&mut self.output.buffers, n, trim);
    }

    /// Clears both models' tails and ends a fade.
    pub(super) fn reset(&mut self) {
        self.acoustic.reset();
        self.analog.reset();
        self.switch.left = 0;
    }

    /// Whether both models are silent.
    pub(super) fn idle(&self) -> bool {
        self.acoustic.idle() && self.analog.idle()
    }
}

fn scale(bufs: &mut [[f32; MAX_BLOCK]; 2], n: usize, t: [f32; 2]) {
    for (b, g) in bufs.iter_mut().zip(t) {
        if g != 1.0 {
            for v in &mut b[..n] {
                *v *= g;
            }
        }
    }
}
