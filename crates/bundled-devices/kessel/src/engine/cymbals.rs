//! The cymbals: hi-hat and ride play recordings (acoustic), the crash its resynthesis; each has
//! the six-square metallic cluster as its analog model. The ride's rivets ride on its acoustic
//! plate and are part of its acoustic model ([`AcousticRide`]), so they fade and stop with it.

use super::Art;
use super::part::{Model, Part, PartParameters};
use super::trim;
use crate::circuit::{Hit, Metal, MetalKind};
use crate::filter::{semis, undb};
use crate::fm;
use crate::params::{ModelKind, common, crash, hats, ride};
use crate::resynth::{self, Voice};
use crate::sampler::{Controls, Cymbal, Set, Store};
use crate::wires::{RIVET_BANDS, Rattle};

pub(super) type Hats = Part<Cymbal, Metal, fm::Voice>;
pub(super) type Ride = Part<AcousticRide, Metal, fm::Voice>;
pub(super) type Crash = Part<Option<Box<Voice>>, Metal, fm::Voice>;

/// The hand on the crash's edge: T60 (s) of its partials, noise and attack (spike round 4).
const CRASH_CHOKE_T60: f32 = 0.5;

/// The crash's brightness at ±1: spectral tilt in dB per octave around 1 kHz.
const CRASH_TILT: f32 = 3.0;

/// The trimmed ride's smoothed level after a full-force bow strike, which drives the rivets at 1.
const RIVET_REF: f32 = 0.15;

pub(super) fn new_hats(fs: f32, store: Option<&'static Store>) -> Hats {
    Part::with_fm(
        fs,
        Cymbal::with_store(fs, store),
        Metal::new(MetalKind::Hats, fs, 61),
        fm::Voice::new(fs),
    )
}

pub(super) fn new_ride(fs: f32, store: Option<&'static Store>) -> Ride {
    let acoustic = AcousticRide {
        cymbal: Cymbal::with_store(fs, store),
        rivets: Rivets::new(fs),
    };
    Part::with_fm(
        fs,
        acoustic,
        Metal::new(MetalKind::Ride, fs, 62),
        fm::Voice::new(fs),
    )
}

pub(super) fn new_crash(fs: f32, store: Option<&'static Store>) -> Crash {
    Part::with_fm(
        fs,
        store
            .and_then(|s| s.crash.as_ref())
            .map(|model| Voice::new(model, fs)),
        Metal::new(MetalKind::Crash, fs, 63),
        fm::Voice::with_seed(fs, 0xC581),
    )
}

/// The ride's acoustic model: the recorded plate with its rivets, which render, reset and fall
/// asleep together.
pub(super) struct AcousticRide {
    cymbal: Cymbal,
    rivets: Rivets,
}

impl AcousticRide {
    /// Adds the plate and its rivets to `out` (untrimmed).
    pub(super) fn render(&mut self, out: &mut [f32]) {
        self.cymbal.render(out);
        self.rivets
            .add(out, trim::RIDE[ModelKind::Acoustic.index()]);
    }
}

impl Model for AcousticRide {
    fn idle(&self) -> bool {
        self.cymbal.idle() && self.rivets.idle()
    }

    fn reset(&mut self) {
        self.cymbal.reset();
        self.rivets.reset();
    }
}

/// The ride's rivets: a rattle driven by the acoustic plate's smoothed level.
struct Rivets {
    rattle: Rattle,
    /// The plate's smoothed level.
    level: f32,
    /// The level's smoothing coefficient (20 ms).
    coef: f32,
}

impl Rivets {
    fn new(fs: f32) -> Self {
        let mut rattle = Rattle::new(64);
        rattle.configure(&RIVET_BANDS, 0.06, 0.02, 3.0, fs);
        Rivets {
            rattle,
            level: 0.0,
            coef: 1.0 - (-1.0 / (0.02 * fs)).exp(),
        }
    }

    /// Adds the rivets to the ride's acoustic output `plate` (untrimmed; `trim` is the ride's
    /// acoustic trim): they ride on the plate's motion, its smoothed level, about 1 after a
    /// full-force strike (spike: driven by the low modes' energy).
    fn add(&mut self, plate: &mut [f32], trim: f32) {
        if self.rattle.amount <= 0.0 && !self.rattle.busy() {
            return;
        }
        let g = trim / RIVET_REF;
        for v in plate {
            // Without an amount they rest once the rattle is quiet (per frame, so the block
            // partition does not matter).
            if self.rattle.amount <= 0.0 && !self.rattle.busy() {
                continue;
            }
            self.level += (v.abs() * g - self.level) * self.coef;
            *v += self.rattle.run(self.level) / trim;
        }
    }

    fn reset(&mut self) {
        self.rattle.reset();
        self.level = 0.0;
    }

    fn idle(&self) -> bool {
        !self.rattle.busy()
    }
}

/// A closed, open or pedal hit (`art`) with force `force`. A closed or pedal hit closes the
/// plates of either model.
pub(super) fn hats(
    part: &mut Hats,
    params: &PartParameters,
    kit_tuning: f32,
    art: Art,
    force: f32,
) {
    let model = params.model();
    let v = &params.values;
    part.latch(model);
    let c = Controls {
        tune: v[common::TUNE] + kit_tuning,
        decay: v[hats::DECAY],
        bright: v[hats::BRIGHT],
    };
    let an = &mut part.analog;
    an.spread = v[hats::A_SPREAD];
    an.tune = v[common::TUNE] + kit_tuning;
    an.bright = v[hats::A_BRIGHT];
    an.reso = v[hats::A_RESO];
    an.closed = v[hats::A_CLOSED];
    an.open = v[hats::A_OPEN];
    let hit = match art {
        Art::Open => Hit::Open,
        Art::Pedal => Hit::Pedal,
        _ => Hit::Closed,
    };
    if model == ModelKind::Analog || hit != Hit::Open {
        an.strike(
            hit,
            if model == ModelKind::Analog {
                force
            } else {
                0.0
            },
        );
    }
    let fa = if model == ModelKind::Acoustic {
        force
    } else {
        0.0
    };
    let ac = &mut part.acoustic;
    if hit != Hit::Open {
        part.fm.choke(0.025);
    }
    if model == ModelKind::Fm {
        let decay = match hit {
            Hit::Open => v[hats::F_OPEN],
            Hit::Pedal => 0.66 * v[hats::F_CLOSED],
            _ => v[hats::F_CLOSED],
        };
        part.fm.strike_colored(
            cymbal_patch(
                2900.0 * semis(c.tune),
                v[hats::F_RATIO],
                v[hats::F_INDEX],
                decay,
            ),
            fm::Color {
                feedback: v[hats::F_FEEDBACK],
                highpass: 3100.0 * semis(12.0 * v[hats::F_BRIGHT]),
                ..Default::default()
            },
            if hit == Hit::Pedal {
                0.4 * force
            } else {
                force
            },
        );
    }
    match hit {
        Hit::Open => {
            if model == ModelKind::Acoustic {
                ac.hat_open(fa, v[hats::OPENING], 1.0, c);
            }
        }
        Hit::Pedal => ac.hat_pedal(fa, undb((v[hats::PEDAL] - 0.6) * 20.0), c),
        _ => ac.hat_closed(fa, v[hats::PRESSURE], v[hats::TIP], 1.0, c),
    }
}

/// A bow or bell strike (`art`) with force `force`; an acoustic strike sets the rivets' amount.
pub(super) fn ride(
    part: &mut Ride,
    params: &PartParameters,
    kit_tuning: f32,
    art: Art,
    force: f32,
) {
    let model = params.model();
    let v = &params.values;
    part.latch(model);
    if model == ModelKind::Acoustic {
        let c = Controls {
            tune: v[common::TUNE] + kit_tuning,
            decay: v[ride::DECAY],
            bright: v[ride::BRIGHT],
        };
        let ac = &mut part.acoustic;
        if art == Art::Bell {
            ac.cymbal
                .play(Set::Bell, force, undb((v[ride::BELL] - 0.5) * 12.0), c);
        } else {
            ac.cymbal.play(Set::Bow, force, 1.0, c);
        }
        ac.rivets.rattle.amount = 2.5 * v[ride::RIVETS];
    }
    let an = &mut part.analog;
    an.spread = v[ride::A_SPREAD];
    an.tune = v[common::TUNE] + kit_tuning;
    an.bright = v[ride::A_BRIGHT];
    an.bell = v[ride::A_BELL];
    an.open = v[ride::A_DECAY];
    if model == ModelKind::Analog {
        an.strike(
            if art == Art::Bell {
                Hit::Bell
            } else {
                Hit::Bow
            },
            force,
        );
    }
    if model == ModelKind::Fm {
        let tune = semis(v[common::TUNE] + kit_tuning);
        let bell = art == Art::Bell;
        let decay = v[ride::F_DECAY];
        part.fm.strike_colored(
            cymbal_patch(
                560.0 * tune,
                v[ride::F_RATIO],
                v[ride::F_INDEX] * if bell { 0.625 } else { 1.0 },
                decay,
            ),
            fm::Color {
                feedback: v[ride::F_FEEDBACK],
                highpass: 500.0,
                bell: (
                    v[ride::F_BELL] * if bell { 1.0 } else { 0.2 },
                    1691.2 * tune,
                    1.35 * decay,
                ),
                ..Default::default()
            },
            force,
        );
    }
}

/// A crash strike with force `force`.
pub(super) fn crash(part: &mut Crash, params: &PartParameters, kit_tuning: f32, force: f32) {
    let model = params.model();
    let v = &params.values;
    part.latch(model);
    if let Some(ac) = part
        .acoustic
        .as_mut()
        .filter(|_| model == ModelKind::Acoustic)
    {
        let c = resynth::Controls {
            tune: v[common::TUNE] + kit_tuning,
            decay: v[crash::DECAY],
            bright: CRASH_TILT * v[crash::BRIGHT],
            attack: undb((v[crash::ATTACK] - 0.5) * 12.0),
            glide: 0.0,
        };
        ac.strike(force, 1.0, c);
    }
    let an = &mut part.analog;
    an.spread = v[crash::A_SPREAD];
    an.tune = v[common::TUNE] + kit_tuning;
    an.bright = v[crash::A_BRIGHT];
    an.noise = v[crash::A_NOISE];
    an.open = v[crash::A_DECAY];
    if model == ModelKind::Analog {
        an.strike(Hit::Plain, force);
    }
    if model == ModelKind::Fm {
        let tune = semis(v[common::TUNE] + kit_tuning);
        let decay = v[crash::F_DECAY];
        part.fm.strike_colored(
            cymbal_patch(390.0 * tune, v[crash::F_RATIO], v[crash::F_INDEX], decay),
            fm::Color {
                feedback: v[crash::F_FEEDBACK],
                highpass: 400.0,
                noise: (v[crash::F_NOISE], 0.68 * decay, 3000.0),
                ..Default::default()
            },
            force,
        );
    }
}

/// The cymbals keep their modulation for much of the carrier's ring.
fn cymbal_patch(frequency: f32, ratio: f32, index: f32, decay: f32) -> fm::Patch {
    fm::Patch {
        frequency,
        ratio,
        index,
        mod_decay: 0.55 * decay,
        decay,
        pitch_factor: 1.0,
        pitch_time: 0.02,
    }
}

/// The hand on the crash's edge.
pub(super) fn choke_crash(part: &mut Crash) {
    part.analog.choke();
    part.fm.choke(CRASH_CHOKE_T60);
    if let Some(c) = part.acoustic.as_mut() {
        c.choke(CRASH_CHOKE_T60);
    }
}
