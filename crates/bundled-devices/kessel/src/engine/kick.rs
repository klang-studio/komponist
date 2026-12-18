//! The kick: a two-headed membrane (acoustic) a bridged-T drum (analog), or a two-operator FM drum.

use super::part::{Part, PartParameters};
use crate::circuit::BridgedT;
use crate::exciter::Contact;
use crate::filter::semis;
use crate::fm;
use crate::membrane::{Membrane, MembraneSpec, Stroke};
use crate::params::{BLOCK, ModelKind, common, kick};

pub(super) type Kick = Part<Membrane, BridgedT, fm::Voice>;

pub(super) fn new(fs: f32) -> Kick {
    Part::with_fm(
        fs,
        Membrane::new(24, fs, 11),
        BridgedT::new(fs, 41),
        fm::Voice::kick(fs),
    )
}

/// The acoustic kick's membrane for the values `v`, tuned `tune` semitones.
pub(crate) fn kick_spec(v: &[f32; BLOCK], tune: f32) -> MembraneSpec {
    let size = v[kick::SIZE].clamp(16.0, 26.0);
    let k = 22.0 / size;
    let (reso_gain, coupling, t60_mul, pairs) = match v[kick::RESO_HEAD].round() as i32 {
        0 => (0.9, 0.45, 1.0, 4),
        1 => (0.5, 0.25, 0.6, 4),
        _ => (0.0, 0.0, 0.45, 0),
    };
    let d = v[kick::DAMPING];
    let (contact, click) = match v[kick::BEATER].round() as i32 {
        0 => (Contact::new(2.5, 0.0028), 0.3),
        1 => (Contact::new(2.0, 0.0012), 0.8),
        _ => (Contact::new(1.8, 0.0007), 1.2),
    };
    let s = 2.0 * v[kick::SHELL];
    MembraneSpec {
        f0: 52.0 * k * semis(tune),
        modes: 24,
        t60: 2.0 * 0.28f32.powf(d) * t60_mul,
        slope: 0.9 + 1.6 * v[kick::HEAD],
        damping: 0.05 + 0.6 * d,
        pitch_drop: 0.25 * v[kick::DROP],
        reso: 1.07 * semis(v[kick::RESO_TUNE]),
        reso_gain,
        coupling,
        pairs,
        strike_r: 0.05 + 0.55 * v[kick::STRIKE],
        mic_r: 0.15 + 0.6 * v[kick::MIC],
        mic_theta: 0.6,
        contact,
        click: click * (1.3 - 0.6 * v[kick::HEAD]),
        shell: [
            (95.0 * k, 3.0, 0.08 * s),
            (180.0 * k, 4.0, 0.05 * s),
            (420.0 * k, 3.0, 0.03 * s),
        ],
        ..MembraneSpec::default()
    }
}

/// A strike with force `force`: latches the selected model and applies changed parameters.
pub(super) fn strike(part: &mut Kick, params: &mut PartParameters, kit_tuning: f32, force: f32) {
    let model = params.model();
    part.latch(model);
    if let Some(v) = params.take_acoustic() {
        let tune = v[common::TUNE] + kit_tuning;
        part.acoustic.configure(kick_spec(&v, tune));
    }
    if let Some(v) = params.take_analog() {
        let tune = v[common::TUNE] + kit_tuning;
        let an = &mut part.analog;
        an.f0 = 49.0 * semis(tune);
        an.decay = v[kick::A_DECAY];
        an.depth = semis(v[kick::A_DEPTH]) - 1.0;
        an.time = v[kick::A_TIME] * 1e-3;
        an.click = v[kick::A_CLICK];
        an.drive = 0.3 + 3.0 * v[kick::A_DRIVE];
        an.noise = 0.0;
        an.tone = v[kick::A_TONE];
    }
    match model {
        ModelKind::Acoustic => part.acoustic.strike(Stroke::Hit, force),
        ModelKind::Analog => part.analog.strike(force),
        ModelKind::Fm => {
            let v = &params.values;
            part.fm.strike(
                fm::Patch {
                    frequency: 47.0 * semis(v[common::TUNE] + kit_tuning),
                    ratio: v[kick::F_RATIO],
                    index: v[kick::F_INDEX],
                    mod_decay: v[kick::F_MOD_DECAY] * 1e-3,
                    decay: v[kick::F_DECAY],
                    pitch_factor: semis(v[kick::F_DEPTH]),
                    pitch_time: v[kick::F_TIME] * 1e-3,
                },
                force,
            );
        }
    }
}
