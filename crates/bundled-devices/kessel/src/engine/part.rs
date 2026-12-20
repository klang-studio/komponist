//! What every part of the kit shares: its parameters, its model switch, its models and its
//! output, and the render step around the models (clear, render, fade the old model, release it,
//! fade a stop, trim).

use crate::grid::Span;
use crate::kit::Smooth;
use crate::modal::MAX_BLOCK;
use crate::params::{BLOCK, ModelKind, common};

/// Fade of the other model's tail after a model change (s), and of every tail after a stop.
pub(super) const MODEL_FADE: f32 = 0.010;

/// Multiplies `b` by the falling linear ramp of a fade of `len` frames with `left` frames to go,
/// which reaches 0 at the fade's end; returns the frames left after `b`.
pub(super) fn fade_out(b: &mut [f32], left: usize, len: usize) -> usize {
    for (i, v) in b.iter_mut().enumerate() {
        let left = left.saturating_sub(i) as f32;
        *v *= left / len as f32;
    }
    left.saturating_sub(b.len())
}

/// Plain parameter values of one part's block (by slot) and whether a sound parameter of each
/// model changed since the part last applied them to that model.
pub(super) struct PartParameters {
    pub(super) values: [f32; BLOCK],
    /// The acoustic model's configuration is stale.
    pub(super) acoustic_dirty: bool,
    /// The analog model's configuration is stale.
    pub(super) analog_dirty: bool,
}

impl PartParameters {
    pub(super) fn new(values: [f32; BLOCK]) -> Self {
        PartParameters {
            values,
            acoustic_dirty: true,
            analog_dirty: true,
        }
    }

    /// Marks all models' configurations stale.
    pub(super) fn invalidate(&mut self) {
        self.acoustic_dirty = true;
        self.analog_dirty = true;
    }

    /// The model the parameters select.
    pub(super) fn model(&self) -> ModelKind {
        ModelKind::from_plain(self.values[common::MODEL])
    }

    /// The values, if the acoustic model's configuration is stale (which clears the mark).
    pub(super) fn take_acoustic(&mut self) -> Option<[f32; BLOCK]> {
        std::mem::take(&mut self.acoustic_dirty).then_some(self.values)
    }

    /// The values, if the analog model's configuration is stale (which clears the mark).
    pub(super) fn take_analog(&mut self) -> Option<[f32; BLOCK]> {
        std::mem::take(&mut self.analog_dirty).then_some(self.values)
    }
}

/// The model transition of one part: the model that plays, latched at a strike, and the gain
/// of every model in frames of the fade (`levels[m] / len`).
///
/// The fade law: a model that is not selected falls linearly to 0 over the fade (`len` frames)
/// and is reset there, once; the selected model rises linearly to 1 from where it is. A model
/// that was reset (gain 0, silent) starts at 1 when it is selected, so a strike on it is not
/// faded in. A switch back during a fade therefore continues from the current gains, the
/// returning model's tail rises again from its faded level instead of jumping back.
#[derive(Clone, Copy, Debug)]
pub(super) struct ModelTransition {
    /// The model that plays.
    pub(super) model: ModelKind,
    /// Every model's gain in frames of the fade (0 … `len`).
    levels: [usize; ModelKind::COUNT],
    /// Frames of a whole fade.
    pub(super) len: usize,
}

impl ModelTransition {
    pub(super) fn new(fs: f32) -> Self {
        let len = ((MODEL_FADE * fs) as usize).max(1);
        let mut levels = [0; ModelKind::COUNT];
        levels[ModelKind::Acoustic.index()] = len;
        ModelTransition {
            model: ModelKind::Acoustic,
            levels,
            len,
        }
    }

    /// Latches `wanted`, which is `silent` when nothing of it rings: a silent model starts at
    /// full level (a fade it is still in has nothing left to fade), a ringing one continues its
    /// fade from where it is.
    pub(super) fn latch(&mut self, wanted: ModelKind, silent: bool) {
        if wanted == self.model {
            return;
        }
        self.model = wanted;
        if silent {
            self.levels[wanted.index()] = self.len;
        }
    }

    /// Plays `model` from now on, without a fade (after a reset, when nothing rings).
    pub(super) fn set(&mut self, model: ModelKind) {
        self.model = model;
        self.levels = [0; ModelKind::COUNT];
        self.levels[model.index()] = self.len;
    }

    /// Applies every model's gain for `n` frames to its buffer; returns the models whose gain
    /// reached 0 in these frames, which the part resets. A falling ramp reaches 0 at the fade's
    /// end, so the frames after it in the last block are already silent.
    pub(super) fn apply(
        &mut self,
        bufs: &mut [[f32; MAX_BLOCK]; ModelKind::COUNT],
        n: usize,
    ) -> [bool; ModelKind::COUNT] {
        let mut ended = [false; ModelKind::COUNT];
        for (kind, buf) in ModelKind::ALL.into_iter().zip(bufs) {
            let m = kind.index();
            let level = self.levels[m];
            if kind == self.model {
                if level < self.len {
                    // Continues from the gain of the falling ramp's last frame, (level + 1) / len.
                    for (i, v) in buf[..n].iter_mut().enumerate() {
                        *v *= (level + 1 + i).min(self.len) as f32 / self.len as f32;
                    }
                    self.levels[m] = (level + n).min(self.len);
                }
            } else if level > 0 {
                self.levels[m] = fade_out(&mut buf[..n], level, self.len);
                ended[m] = self.levels[m] == 0;
            }
        }
        ended
    }

    /// Every model's gain, 0 … 1.
    #[cfg(test)]
    pub(super) fn gains(&self) -> [f32; ModelKind::COUNT] {
        self.levels.map(|l| l as f32 / self.len as f32)
    }
}

/// Close-signal level and pan of a part, smoothed, and its models' output of the current block.
pub(super) struct PartOutput {
    pub(super) gain: Smooth,
    pub(super) pan: Smooth,
    /// Per-model output of the current block.
    pub(super) buffers: [[f32; MAX_BLOCK]; ModelKind::COUNT],
}

impl PartOutput {
    pub(super) fn new() -> Self {
        PartOutput {
            gain: Smooth::new(1.0),
            pan: Smooth::new(0.0),
            buffers: [[0.0; MAX_BLOCK]; ModelKind::COUNT],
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
    crate::fm::Voice,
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

/// The empty source for parts that currently offer acoustic and analog models only.
impl Model for () {
    fn idle(&self) -> bool {
        true
    }

    fn reset(&mut self) {}
}

/// One part: its sound sources, model switch and output.
pub(super) struct Part<A, B, F = ()> {
    pub(super) switch: ModelTransition,
    /// Frames left of a stop's fade of all models (0: none runs).
    stop_frames_left: usize,
    /// A stop's fade ended in the current cell ([`crate::grid`]): the part is silent and is
    /// cleared at the cell's end.
    stop_ended: bool,
    /// The models whose fade after a switch ended in the current cell: they are released at the
    /// cell's end (or at the next strike, if that comes first).
    released: [bool; ModelKind::COUNT],
    /// Whether it feeds the kit bus's overheads and room: not while it fades out of a stop after
    /// the bus started afresh for a new strike; again from the cell after the one its fade ends
    /// in.
    bus_sends_enabled: bool,
    pub(super) acoustic: A,
    pub(super) analog: B,
    pub(super) fm: F,
    pub(super) output: PartOutput,
}

impl<A: Model, B: Model> Part<A, B> {
    pub(super) fn new(fs: f32, acoustic: A, analog: B) -> Self {
        Self::with_fm(fs, acoustic, analog, ())
    }

    pub(super) fn render(
        &mut self,
        span: Span,
        trim: [f32; ModelKind::COUNT],
        acoustic: impl FnOnce(&mut A, &mut [f32]),
        analog: impl FnOnce(&mut B, &mut [f32]),
    ) {
        self.render_with_fm(span, trim, acoustic, analog, |(), _| {});
    }
}

impl<A: Model, B: Model, F: Model> Part<A, B, F> {
    pub(super) fn with_fm(fs: f32, acoustic: A, analog: B, fm: F) -> Self {
        Part {
            switch: ModelTransition::new(fs),
            stop_frames_left: 0,
            stop_ended: false,
            released: [false; ModelKind::COUNT],
            bus_sends_enabled: true,
            acoustic,
            analog,
            fm,
            output: PartOutput::new(),
        }
    }

    /// Renders each model, applies model and stop fades, releases tails at the end of the
    /// cell and applies per-model trim.
    pub(super) fn render_with_fm(
        &mut self,
        span: Span,
        trim: [f32; ModelKind::COUNT],
        acoustic: impl FnOnce(&mut A, &mut [f32]),
        analog: impl FnOnce(&mut B, &mut [f32]),
        fm: impl FnOnce(&mut F, &mut [f32]),
    ) {
        let n = span.len;
        let [a, b, f] = &mut self.output.buffers;
        a[..n].fill(0.0);
        b[..n].fill(0.0);
        f[..n].fill(0.0);
        acoustic(&mut self.acoustic, &mut a[..n]);
        analog(&mut self.analog, &mut b[..n]);
        fm(&mut self.fm, &mut f[..n]);
        // A model whose fade ended earlier in the cell stays silent until its release.
        for (buf, released) in self.output.buffers.iter_mut().zip(self.released) {
            if released {
                buf[..n].fill(0.0);
            }
        }
        let ended = self.switch.apply(&mut self.output.buffers, n);
        for (released, ended) in self.released.iter_mut().zip(ended) {
            *released |= ended;
        }
        if self.stop_frames_left > 0 {
            let len = self.switch.len;
            let left = self.stop_frames_left;
            for buffer in &mut self.output.buffers {
                fade_out(&mut buffer[..n], left, len);
            }
            self.stop_frames_left = left.saturating_sub(n);
            self.stop_ended = self.stop_frames_left == 0;
        } else if self.stop_ended {
            for buffer in &mut self.output.buffers {
                buffer[..n].fill(0.0);
            }
        }
        if span.last {
            if self.stop_ended {
                // Its sends stay as they are: a part released from a fresh bus feeds it again
                // only from its next strike.
                self.clear();
            } else {
                self.release();
            }
        }
        scale(&mut self.output.buffers, n, trim);
    }

    /// Resets the models whose fade after a switch ended.
    fn release(&mut self) {
        for model in ModelKind::ALL {
            if std::mem::take(&mut self.released[model.index()]) {
                self.source(model).reset();
            }
        }
    }

    /// Clears all models' tails and ends a fade; it feeds the bus again.
    pub(super) fn reset(&mut self) {
        self.clear();
        self.bus_sends_enabled = true;
    }

    /// Clears all models' tails and ends a fade.
    fn clear(&mut self) {
        for model in ModelKind::ALL {
            self.source(model).reset();
        }
        self.switch.set(self.switch.model);
        self.stop_frames_left = 0;
        self.stop_ended = false;
        self.released = [false; ModelKind::COUNT];
    }

    /// Latches `model` for a strike (see [`ModelTransition::latch`]); a model whose fade ended
    /// earlier in the cell is released first.
    pub(super) fn latch(&mut self, model: ModelKind) {
        self.release();
        let silent = self.source(model).idle();
        self.switch.latch(model, silent);
    }

    fn source(&mut self, model: ModelKind) -> &mut dyn Model {
        match model {
            ModelKind::Acoustic => &mut self.acoustic,
            ModelKind::Analog => &mut self.analog,
            ModelKind::Fm => &mut self.fm,
        }
    }

    /// Whether a stop fades it out (or its fade ended in the current cell).
    pub(super) fn stopping(&self) -> bool {
        self.stop_frames_left > 0 || self.stop_ended
    }

    /// Whether all models are silent.
    pub(super) fn idle(&self) -> bool {
        self.acoustic.idle() && self.analog.idle() && self.fm.idle()
    }
}

/// A part, whatever its models: what the engine does with every part alike.
pub(super) trait AnyPart {
    /// Stops all models: their tails fade out over the model fade and are cleared at its end
    /// (a silent part is cleared at once).
    fn stop(&mut self);
    /// Before a strike: a stop that still fades ends now, so the new strike is not faded out
    /// with the old tail (which is cleared, already lowered by the fade).
    fn end_stop(&mut self);
    /// Clears all models' tails and ends a fade.
    fn reset(&mut self);
    /// Whether this block feeds the kit bus's overheads and room (asked once per block, after
    /// the render). A part that a restarted bus left out feeds it again from the cell after the
    /// one its stop's fade ends in, so the last faded frames stay out too.
    fn sends(&mut self) -> bool;
    /// While it fades out of a stop, it feeds the bus no more: the bus started afresh.
    fn release_sends(&mut self);
    /// Whether all models are silent.
    #[cfg(test)]
    fn idle(&self) -> bool;
    /// Whether it feeds the kit bus or fades out of a stop.
    #[cfg(test)]
    fn sends_or_stops(&self) -> bool;
    fn switch(&mut self) -> &mut ModelTransition;
    fn output(&mut self) -> &mut PartOutput;
}

impl<A: Model, B: Model, F: Model> AnyPart for Part<A, B, F> {
    fn stop(&mut self) {
        if Part::idle(self) {
            Part::reset(self);
        } else if !self.stopping() {
            self.stop_frames_left = self.switch.len;
        }
    }

    fn end_stop(&mut self) {
        if self.stopping() {
            Part::clear(self);
        }
        self.bus_sends_enabled = true;
    }

    fn reset(&mut self) {
        Part::reset(self);
    }

    fn sends(&mut self) -> bool {
        let sends = self.bus_sends_enabled;
        if !self.stopping() {
            self.bus_sends_enabled = true;
        }
        sends
    }

    fn release_sends(&mut self) {
        if self.stopping() {
            self.bus_sends_enabled = false;
        }
    }

    #[cfg(test)]
    fn idle(&self) -> bool {
        Part::idle(self)
    }

    #[cfg(test)]
    fn sends_or_stops(&self) -> bool {
        self.bus_sends_enabled || self.stopping()
    }

    fn switch(&mut self) -> &mut ModelTransition {
        &mut self.switch
    }

    fn output(&mut self) -> &mut PartOutput {
        &mut self.output
    }
}

fn scale(bufs: &mut [[f32; MAX_BLOCK]; ModelKind::COUNT], n: usize, t: [f32; ModelKind::COUNT]) {
    for (b, g) in bufs.iter_mut().zip(t) {
        if g != 1.0 {
            for v in &mut b[..n] {
                *v *= g;
            }
        }
    }
}
