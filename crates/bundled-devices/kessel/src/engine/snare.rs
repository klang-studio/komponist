//! The snare (a membrane with wires and rim, or the analog snare circuit) and the clap, which
//! shares the snare's parameter block but is a part of its own.

use super::Art;
use super::part::{Part, PartParameters};
use crate::circuit::{AnalogClap, AnalogSnare, Hit};
use crate::clap::{Clap, ClapEnsemble};
use crate::exciter::Contact;
use crate::filter::semis;
use crate::fm;
use crate::membrane::{Membrane, MembraneSpec, Stroke};
use crate::params::{BLOCK, ModelKind, common, snare};

pub(super) type Snare = Part<Membrane, AnalogSnare, fm::Voice>;
pub(super) type ClapPart = Part<ClapEnsemble, AnalogClap>;

pub(super) fn new(fs: f32) -> Snare {
    Part::with_fm(
        fs,
        Membrane::new(32, fs, 23),
        AnalogSnare::new(fs, 51),
        fm::Voice::new(fs),
    )
}

pub(super) fn new_clap(fs: f32, model: Option<&'static crate::resynth::Model>) -> ClapPart {
    let Clap { acoustic, analog } = Clap::new(fs, model);
    Part::new(fs, acoustic, analog)
}

/// The acoustic snare's membrane for the values `v`, tuned `tune` semitones.
pub(crate) fn snare_spec(v: &[f32; BLOCK], tune: f32) -> MembraneSpec {
    let size = v[snare::SIZE].clamp(12.0, 14.0);
    let depth = v[snare::DEPTH].clamp(4.0, 8.0);
    let dk = 5.5 / depth;
    let d = v[snare::DAMPING];
    let shell = match v[snare::SHELL].round() as i32 {
        0 => [(420.0, 4.0, 0.05), (900.0, 5.0, 0.03), (1700.0, 5.0, 0.02)],
        1 => [
            (480.0, 7.0, 0.07),
            (1050.0, 8.0, 0.05),
            (2100.0, 9.0, 0.035),
        ],
        _ => [
            (520.0, 8.0, 0.06),
            (1200.0, 10.0, 0.05),
            (2600.0, 10.0, 0.04),
        ],
    }
    .map(|(f, q, g)| (f * dk, q, g));
    let stick = v[snare::STICK];
    MembraneSpec {
        f0: 205.0 * 14.0 / size * semis(tune),
        modes: 32,
        t60: 0.5 * 0.35f32.powf(d) * (1.0 / dk).powf(0.3),
        slope: 0.9 + 1.2 * v[snare::HEAD],
        damping: 0.05 + 0.6 * d,
        pitch_drop: 0.035,
        reso: 1.45 * dk.powf(0.3),
        reso_gain: 0.45,
        coupling: 0.5,
        pairs: 4,
        strike_r: 0.05 + 0.65 * v[snare::STRIKE],
        mic_r: 0.65,
        mic_theta: 0.5,
        contact: Contact::new(1.5, 0.0006 + 0.0008 * stick),
        click: 0.08 * (0.5 + stick),
        shell,
        wires: 0.14 * v[snare::WIRES],
        wire_tension: v[snare::WIRE_TENSION],
        rim: true,
        rim_tone: v[snare::RIM],
        tilt: 0.8 * (0.5 - v[snare::OVERTONES]),
        ..MembraneSpec::default()
    }
}

/// Applies the snare's changed acoustic parameters to its membrane (allocation-free): at a
/// strike, and before the sympathetic resonance excites its head, so that resonates with the
/// snare's own configuration before its first hit and after a change of a sound parameter.
pub(super) fn configure_acoustic(part: &mut Snare, params: &mut PartParameters, kit_tuning: f32) {
    if let Some(v) = params.take_acoustic() {
        part.acoustic
            .configure(snare_spec(&v, v[common::TUNE] + kit_tuning));
    }
}

/// Applies the snare's changed analog parameters to its circuit, at a strike.
fn configure_analog(part: &mut Snare, params: &mut PartParameters, kit_tuning: f32) {
    let Some(v) = params.take_analog() else {
        return;
    };
    let tune = v[common::TUNE] + kit_tuning;
    let an = &mut part.analog;
    an.f1 = 185.0 * semis(tune);
    an.interval = v[snare::A_INTERVAL];
    an.decay = v[snare::A_DECAY];
    an.noise = 1.6 * v[snare::A_NOISE];
    an.noise_decay = v[snare::A_NOISE_DECAY];
    an.bright = v[snare::A_BRIGHT];
}

/// A hit, rimshot or cross-stick (`art`) with force `force`.
pub(super) fn strike(
    part: &mut Snare,
    params: &mut PartParameters,
    kit_tuning: f32,
    art: Art,
    force: f32,
) {
    let model = params.model();
    configure_acoustic(part, params, kit_tuning);
    configure_analog(part, params, kit_tuning);
    part.latch(model);
    let (stroke, hit) = match art {
        Art::Rimshot => (Stroke::Rimshot, Hit::Rimshot),
        Art::CrossStick => (Stroke::CrossStick, Hit::CrossStick),
        _ => (Stroke::Hit, Hit::Plain),
    };
    match model {
        ModelKind::Acoustic => part.acoustic.strike(stroke, force),
        ModelKind::Analog => part.analog.strike(hit, force),
        ModelKind::Fm => {
            let v = &params.values;
            let tune = semis(v[common::TUNE] + kit_tuning);
            let (pitch, index, decay, depth, time, noise) = match art {
                Art::Rimshot => (190.0, 1.8, 0.56, 1.8, 0.008, 1.0),
                Art::CrossStick => (520.0, 0.73, 0.22, 1.0, 0.008, 0.08),
                _ => (185.0, 1.0, 1.0, 1.6, 0.01, 0.75),
            };
            part.fm.strike_colored(
                fm::Patch {
                    frequency: pitch * tune,
                    ratio: v[snare::F_RATIO],
                    index: (v[snare::F_INDEX] * index).min(6.0),
                    mod_decay: 0.05 * decay,
                    decay: v[snare::F_DECAY] * decay,
                    pitch_factor: depth,
                    pitch_time: time,
                },
                fm::Color {
                    noise: (
                        v[snare::F_NOISE] * noise,
                        v[snare::F_NOISE_DECAY] * decay,
                        1200.0,
                    ),
                    ..Default::default()
                },
                force,
            );
        }
    }
}

/// The electronic clap uses one noise circuit in either electronic model.
pub(super) fn clap_model(model: ModelKind) -> ModelKind {
    match model {
        ModelKind::Acoustic => ModelKind::Acoustic,
        ModelKind::Analog | ModelKind::Fm => ModelKind::Analog,
    }
}

/// A clap with force `force`, from the snare block's clap parameters (latched at every clap).
pub(super) fn clap(part: &mut ClapPart, params: &PartParameters, kit_tuning: f32, force: f32) {
    let model = clap_model(params.model());
    let v = &params.values;
    let tune = v[common::TUNE] + kit_tuning;
    part.latch(model);
    if model == ModelKind::Acoustic {
        let c = &mut part.acoustic;
        c.hands = v[snare::CLAP_HANDS].round().clamp(1.0, 8.0) as usize;
        c.spread = v[snare::CLAP_SPREAD] * 1e-3;
        c.cavity = v[snare::CLAP_CAVITY];
        c.strike(force, tune);
    } else {
        let c = &mut part.analog;
        c.spread = v[snare::A_CLAP_SPREAD] * 1e-3;
        c.bright = v[snare::A_CLAP_BRIGHT];
        c.decay = v[snare::A_CLAP_DECAY];
        c.strike(force, tune);
    }
}
