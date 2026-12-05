//! A patch's modulation routing as bit masks.

use crate::Patch;
use crate::operator::{ModulationMode, OPERATORS};

/// The routing of a patch as bit masks (bit `i` = operator `i`).
#[derive(Clone, Copy)]
pub(super) struct Routing {
    /// Operators that are heard.
    pub(super) outputs: u8,
    /// Per operator: the other operators modulating it, by their mode.
    pub(super) phase: [u8; OPERATORS],
    pub(super) frequency: [u8; OPERATORS],
    pub(super) pulse_width: [u8; OPERATORS],
    pub(super) sync: [u8; OPERATORS],
    pub(super) ring: [u8; OPERATORS],
    /// Operators that are heard or modulate another operator; the rest is skipped.
    pub(super) active: u8,
}

impl Routing {
    pub(super) fn new(patch: &Patch) -> Self {
        let mut routing = Routing {
            outputs: 0,
            phase: [0; OPERATORS],
            frequency: [0; OPERATORS],
            pulse_width: [0; OPERATORS],
            sync: [0; OPERATORS],
            ring: [0; OPERATORS],
            active: 0,
        };
        for (i, op) in patch.operators.iter().enumerate() {
            if op.output {
                routing.outputs |= 1 << i;
                routing.active |= 1 << i;
            }
            for (target, &depth) in op.depths.iter().enumerate() {
                if depth > 0.0 {
                    routing.connect(op.mode, i, target);
                }
            }
        }
        routing
    }

    /// Keeps the routes whose smoothed depth has not reached 0 yet (`depths[target][source]`),
    /// so a route that a patch removes fades out over the smoothing time instead of stopping in
    /// one block. Call once per block on a copy of the patch's routing.
    pub(super) fn keep_fading(&mut self, patch: &Patch, depths: &[[f32; OPERATORS]; OPERATORS]) {
        for (source, op) in patch.operators.iter().enumerate() {
            for (target, row) in depths.iter().enumerate() {
                if row[source] > 0.0 {
                    self.connect(op.mode, source, target);
                }
            }
        }
    }

    /// Lets `source` modulate `target` in `mode`; a connection to itself is feedback, not a route.
    fn connect(&mut self, mode: ModulationMode, source: usize, target: usize) {
        if source == target {
            return;
        }
        let sources = match mode {
            ModulationMode::Phase => &mut self.phase,
            ModulationMode::Frequency => &mut self.frequency,
            ModulationMode::PulseWidth => &mut self.pulse_width,
            ModulationMode::Sync => &mut self.sync,
            ModulationMode::Ring => &mut self.ring,
        };
        sources[target] |= 1 << source;
        self.active |= 1 << source;
    }
}

/// Bits of `mask` as indices, lowest first.
pub(super) fn bits(mut mask: u8) -> impl Iterator<Item = usize> {
    core::iter::from_fn(move || {
        (mask != 0).then(|| {
            let i = mask.trailing_zeros() as usize;
            mask &= mask - 1;
            i
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_removed_route_stays_until_its_smoothed_depth_reaches_zero() {
        let mut patch = Patch::default();
        for op in &mut patch.operators {
            op.depths = [0.0; OPERATORS];
        }
        patch.operators[1].mode = ModulationMode::Frequency;
        let routing = Routing::new(&patch);
        assert_eq!((routing.phase[0], routing.frequency[0]), (0, 0));

        // Operator 2 still reaches operator 1 with a smoothed depth of 0.3; operator 3's depth
        // on itself is feedback, not a route.
        let mut depths = [[0.0; OPERATORS]; OPERATORS];
        depths[0][1] = 0.3;
        depths[2][2] = 0.5;
        let mut fading = routing;
        fading.keep_fading(&patch, &depths);
        assert_eq!(fading.frequency[0], 1 << 1);
        assert_eq!(fading.phase[0], 0);
        assert_ne!(fading.active & (1 << 1), 0);
        assert_eq!(fading.active & (1 << 2), routing.active & (1 << 2));
        assert_eq!(fading.phase[2] | fading.frequency[2], 0);

        // At 0 the route is gone.
        let mut done = routing;
        done.keep_fading(&patch, &[[0.0; OPERATORS]; OPERATORS]);
        assert_eq!(done.frequency, routing.frequency);
        assert_eq!(done.active, routing.active);
    }
}
