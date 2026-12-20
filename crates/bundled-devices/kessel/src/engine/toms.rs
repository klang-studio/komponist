//! The three toms: resynthesized recordings (acoustic) or bridged-T drums (analog). Tom 1's
//! block holds the toms' model; each tom has its own block for the rest.

use super::part::{Part, PartParameters};
use crate::circuit::BridgedT;
use crate::filter::{semis, undb};
use crate::fm;
use crate::params::{BLOCK, ModelKind, common, tom};
use crate::resynth;
use crate::sampler::Store;
use crate::toms::Tom;

pub(super) type TomPart = Part<Tom, BridgedT, fm::Voice>;

/// The toms' defaults of damping, strike position and pitch drop, at which they play their
/// recordings unchanged; damping 1 shortens the decay by 0.3^0.7, strike position 1 (the edge)
/// tilts the spectrum by `TOM_TILT` × 0.65 dB per octave.
const TOM_DAMPING: f32 = 0.3;
const TOM_STRIKE: f32 = 0.35;
const TOM_DROP: f32 = 0.4;
const TOM_TILT: f32 = 4.0;

/// The analog toms' pitches (Hz), high to low.
const ANALOG_F0: [f32; 3] = [196.0, 147.0, 98.0];

pub(super) fn new(index: usize, fs: f32, store: Option<&'static Store>) -> TomPart {
    Part::with_fm(
        fs,
        Tom::with_store(index, fs, store),
        BridgedT::new(fs, 43 + index as u32),
        fm::Voice::new(fs),
    )
}

/// The acoustic tom's controls for the values `v`.
fn controls(v: &[f32; BLOCK]) -> resynth::Controls {
    resynth::Controls {
        tune: 0.0,
        decay: v[tom::DECAY] * 0.3f32.powf(v[tom::DAMPING] - TOM_DAMPING),
        bright: TOM_TILT * (v[tom::STRIKE] - TOM_STRIKE),
        attack: undb((v[tom::ATTACK] - 0.5) * 12.0),
        glide: v[tom::DROP] / TOM_DROP,
    }
}

/// Configures tom `index`'s acoustic model for the sympathetic resonance with its changed
/// acoustic parameters (allocation-free), before the resonance excites it: so it resonates with
/// its own tuning and controls before its first hit and after a change of one of them, a preset
/// change or a reset (which marks the toms stale). An acoustic strike configures the tom itself;
/// a write that changes no acoustic sound parameter leaves the strike's configuration.
pub(super) fn configure(part: &mut TomPart, params: &mut PartParameters, kit_tuning: f32) {
    let Some(v) = params.take_acoustic() else {
        return;
    };
    part.acoustic
        .configure(v[common::TUNE] + kit_tuning, controls(&v));
}

/// A strike of tom `index` with force `force`, in `model` (tom 1's selection). The analog model
/// takes the parameters at every strike; an acoustic strike configures the acoustic tom for its
/// velocity, which its sympathetic resonance follows until a parameter changes.
pub(super) fn strike(
    part: &mut TomPart,
    index: usize,
    params: &mut PartParameters,
    model: ModelKind,
    kit_tuning: f32,
    force: f32,
) {
    let v = params.values;
    let tune = v[common::TUNE] + kit_tuning;
    part.latch(model);
    let an = &mut part.analog;
    an.f0 = ANALOG_F0[index] * semis(tune);
    an.decay = v[tom::A_DECAY];
    an.depth = semis(v[tom::A_DEPTH]) - 1.0;
    an.time = v[tom::A_TIME] * 1e-3;
    an.noise = 0.48 * v[tom::A_NOISE];
    an.click = 0.15;
    an.drive = 1.2;
    an.tone = 7000.0;
    match model {
        ModelKind::Acoustic => {
            params.acoustic_dirty = false;
            part.acoustic.strike(force, tune, controls(&v));
        }
        ModelKind::Analog => part.analog.strike(force),
        ModelKind::Fm => part.fm.strike(
            fm::Patch {
                frequency: [150.0, 112.0, 80.0][index] * semis(tune),
                ratio: v[tom::F_RATIO],
                index: v[tom::F_INDEX],
                mod_decay: 0.06,
                decay: v[tom::F_DECAY],
                pitch_factor: semis(v[tom::F_DEPTH]),
                pitch_time: v[tom::F_TIME] * 1e-3,
            },
            force,
        ),
    }
}
