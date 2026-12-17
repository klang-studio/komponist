//! The engine: note map, the objects with their two models, the sympathetic send and the kit bus.
//!
//! - **Note map** (General MIDI, concept §3): kick 36; snare 38, rimshot 40, cross-stick 37,
//!   clap 39; toms 48, 45, 43; hi-hat closed 42, open 46, pedal 44; ride bow 51, bell 53;
//!   crash 49. Other notes are ignored. Note-offs are ignored too (drums ring out); a CLAP choke
//!   on key 49 (or a global one) chokes the crash, the hand on its edge.
//! - **Objects** ([`crate::params::Obj`]): one per component, strikes add energy to the running
//!   state, there is no voice stealing. Each holds its acoustic and its analog model, allocated at
//!   activation. A model change is latched at the object's next strike; the other model's tail
//!   fades out over 10 ms.
//! - **Parameters** of an object are latched at its next strike as well, except level and pan,
//!   which follow at once (smoothed).
//! - **Routing:** acoustic outputs feed the close signal, the overheads, the room and the
//!   sympathetic send; analog outputs feed the close signal and the room only (concept §4.9).
//! - **Sympathetic resonance** (concept §4.7): the kick's acoustic output excites the toms'
//!   partials (through the weights of their last strike), kick and toms together the snare head and its wires, scaled by the kit's resonance;
//!   feed-forward only (objects render in that order), so nothing can build up. At 0 the objects
//!   are independent. Only receivers that play their acoustic model take it (latched and
//!   selected); an analog snare or toms stay dry, an acoustic tail that fades after a switch
//!   rings out without new input.

use crate::circuit::{AnalogSnare, BridgedT, Hit, Metal, MetalKind};
use crate::clap::Clap;
use crate::exciter::Contact;
use crate::filter::{semis, undb};
use crate::kit::{Bus, Smooth, pan_gains};
use crate::membrane::{Membrane, MembraneSpec, Stroke};
use crate::modal::MAX_BLOCK;
use crate::params::{
    self, ACOUSTIC, ANALOG, BLOCK, Obj, common, crash, hats, kick, kit, ride, snare, tom,
};
use crate::resynth::{self, Voice};
use crate::sampler::{Controls, Cymbal, Set, store};
use crate::toms::Tom;
use crate::wires::{RIVET_BANDS, Rattle};

/// The articulations of the note map.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Art {
    Kick,
    Snare,
    Rimshot,
    CrossStick,
    Clap,
    Tom(usize),
    Closed,
    Open,
    Pedal,
    Bow,
    Bell,
    Crash,
}

/// The articulation General MIDI note `key` plays, if any.
pub fn art_of(key: u8) -> Option<Art> {
    Some(match key {
        36 => Art::Kick,
        38 => Art::Snare,
        40 => Art::Rimshot,
        37 => Art::CrossStick,
        39 => Art::Clap,
        48 => Art::Tom(0),
        45 => Art::Tom(1),
        43 => Art::Tom(2),
        42 => Art::Closed,
        46 => Art::Open,
        44 => Art::Pedal,
        51 => Art::Bow,
        53 => Art::Bell,
        49 => Art::Crash,
        _ => return None,
    })
}

/// The crash's key, which a CLAP choke addresses.
pub const CRASH_KEY: u8 = 49;

/// Fade of the other model's tail after a model change (s).
const MODEL_FADE: f32 = 0.010;

/// Position in the kit from the drummer's seat (−1 left … +1 right).
const POS_KICK: f32 = 0.0;
const POS_SNARE: f32 = -0.25;
const POS_TOMS: [f32; 3] = [-0.15, 0.2, 0.55];
const POS_HATS: f32 = -0.6;
const POS_RIDE: f32 = 0.6;
const POS_CRASH: f32 = -0.45;
const POS_CLAP: f32 = 0.0;

/// Output trims per object and model, so a reference strike (velocity 0.8, with its overheads)
/// meets the spike's loudness targets before the output gain (kick −14, snare −15, toms −16,
/// closed hat −23, ride −18, crash −18, clap −17 LUFS-like over the strike; `tests.rs` checks
/// them).
mod trim {
    pub const KICK: [f32; 2] = [2.134, 0.834];
    pub const SNARE: [f32; 2] = [1.494, 1.082];
    pub const TOM: [f32; 2] = [2.841, 0.436];
    pub const HATS: [f32; 2] = [1.321, 2.602];
    pub const RIDE: [f32; 2] = [18.288, 1.351];
    pub const CRASH: [f32; 2] = [9.827, 0.915];
    pub const CLAP: [f32; 2] = [7.708, 2.944];
}

/// The toms' defaults of damping, strike position and pitch drop, at which they play their
/// recordings unchanged; damping 1 shortens the decay by 0.3^0.7, strike position 1 (the edge)
/// tilts the spectrum by `TOM_TILT` × 0.65 dB per octave.
const TOM_DAMPING: f32 = 0.3;
const TOM_STRIKE: f32 = 0.35;
const TOM_DROP: f32 = 0.4;
const TOM_TILT: f32 = 4.0;

/// The hand on the crash's edge: T60 (s) of its partials, noise and attack (spike round 4).
const CRASH_CHOKE_T60: f32 = 0.5;

/// The crash's brightness at ±1: spectral tilt in dB per octave around 1 kHz.
const CRASH_TILT: f32 = 3.0;

/// The trimmed ride's smoothed level after a full-force bow strike, which drives the rivets at 1.
const RIVET_REF: f32 = 0.15;

/// The kit's output gain: the loudness targets are relative (the spike set them before a global
/// gain); this puts a full-force kick near −3 dBFS (`tests.rs` checks the headroom).
pub(crate) const OUTPUT: f32 = 0.1;

/// Sympathetic sends at full resonance: the kick's close signal into the toms' heads, kick and
/// toms into the snare's head and wires (as force per sample; at the default resonance they add a
/// few tenths of a dB, `tests.rs` checks it).
/// The kick drives the resynthesized toms through their strike weights (unit-area force), in the
/// polarity at which their low partials add to the kick's instead of thinning it.
const SYM_TOMS: f32 = -8.0e-4;
const SYM_SNARE: f32 = 1.8e-4;

/// The model switch of one object: latched at a strike, the old model's tail fades.
#[derive(Clone, Copy, Debug)]
struct Switch {
    model: usize,
    old: usize,
    left: usize,
    len: usize,
}

impl Switch {
    fn new(fs: f32) -> Self {
        Switch {
            model: ACOUSTIC,
            old: ACOUSTIC,
            left: 0,
            len: ((MODEL_FADE * fs) as usize).max(1),
        }
    }

    /// Latches `wanted`; true when it changed.
    fn latch(&mut self, wanted: usize) -> bool {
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
    fn fade(&mut self, bufs: &mut [[f32; MAX_BLOCK]; 2], n: usize) -> Option<usize> {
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

/// Plain parameter values of one block (by slot) and whether they changed since the last strike.
struct Vals {
    v: [f32; BLOCK],
    dirty: bool,
}

impl Vals {
    fn new() -> Self {
        Vals {
            v: [0.0; BLOCK],
            dirty: true,
        }
    }
}

/// Close-signal level and pan of an object, smoothed.
struct Out {
    gain: Smooth,
    pan: Smooth,
    /// Acoustic and analog output of the current block.
    buf: [[f32; MAX_BLOCK]; 2],
}

impl Out {
    fn new() -> Self {
        Out {
            gain: Smooth::new(1.0),
            pan: Smooth::new(0.0),
            buf: [[0.0; MAX_BLOCK]; 2],
        }
    }
}

fn level_gain(db: f32) -> f32 {
    if db <= -24.0 {
        0.0
    } else {
        10f32.powf(db / 20.0)
    }
}

/// Velocity 1 … 127 → strike force 0 … 1, `dynamics` 0 (every hit the same) … 1 (wide).
pub fn force(velocity: u8, dynamics: f32) -> f32 {
    let x = f32::from(velocity.clamp(1, 127)) / 127.0;
    x.powf(0.15 + 2.0 * dynamics.clamp(0.0, 1.0))
}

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

/// Kessel's engine.
pub struct Engine {
    fs: f32,
    routes: Vec<(Obj, usize)>,
    vals: [Vals; 9],
    kick: (Switch, Membrane, BridgedT, Out),
    snare: (Switch, Membrane, AnalogSnare, Out),
    clap: (Switch, Clap, Out),
    toms: [(Switch, Tom, BridgedT, Out); 3],
    hats: (Switch, Cymbal, Metal, Out),
    ride: (Switch, Cymbal, Metal, Out),
    rivets: Rattle,
    rivet_env: f32,
    rivet_c: f32,
    crash: (Switch, Option<Box<Voice>>, Metal, Out),
    bus: Bus,
    volume: Smooth,
    sym: [f32; MAX_BLOCK],
    sym2: [f32; MAX_BLOCK],
}

impl Default for Engine {
    fn default() -> Self {
        Self::new(48_000.0)
    }
}

impl Engine {
    /// An engine at rate `fs` with every parameter at its default (non-RT).
    pub fn new(fs: f32) -> Self {
        let routes = params::routes();
        let mut e = Engine {
            fs,
            vals: std::array::from_fn(|_| Vals::new()),
            kick: (
                Switch::new(fs),
                Membrane::new(24, fs, 11),
                BridgedT::new(fs, 41),
                Out::new(),
            ),
            snare: (
                Switch::new(fs),
                Membrane::new(32, fs, 23),
                AnalogSnare::new(fs, 51),
                Out::new(),
            ),
            clap: (Switch::new(fs), Clap::new(fs), Out::new()),
            toms: std::array::from_fn(|i| {
                (
                    Switch::new(fs),
                    Tom::new(i, fs),
                    BridgedT::new(fs, 43 + i as u32),
                    Out::new(),
                )
            }),
            hats: (
                Switch::new(fs),
                Cymbal::new(fs),
                Metal::new(MetalKind::Hats, fs, 61),
                Out::new(),
            ),
            ride: (
                Switch::new(fs),
                Cymbal::new(fs),
                Metal::new(MetalKind::Ride, fs, 62),
                Out::new(),
            ),
            rivets: Rattle::new(64),
            rivet_env: 0.0,
            rivet_c: 1.0 - (-1.0 / (0.02 * fs)).exp(),
            crash: (
                Switch::new(fs),
                store().ok().map(|s| Voice::new(&s.crash, fs)),
                Metal::new(MetalKind::Crash, fs, 63),
                Out::new(),
            ),
            bus: Bus::new(fs),
            volume: Smooth::new(1.0),
            sym: [0.0; MAX_BLOCK],
            sym2: [0.0; MAX_BLOCK],
            routes: Vec::new(),
        };
        for (wire, info) in params::params(komponist_i18n::Lang::De).iter().enumerate() {
            let (obj, slot) = routes[wire];
            e.vals[obj as usize].v[slot] = info.default as f32;
        }
        e.routes = routes;
        e.rivets.configure(&RIVET_BANDS, 0.06, 0.02, 3.0, fs);
        e.follow_outputs(true);
        e
    }

    /// Takes the parameters of another engine (after a rate change).
    pub fn take_values(&mut self, other: &Engine) {
        for (a, b) in self.vals.iter_mut().zip(&other.vals) {
            a.v = b.v;
            a.dirty = true;
        }
        self.follow_outputs(true);
    }

    pub fn sample_rate(&self) -> f32 {
        self.fs
    }

    /// Parameter `wire` is now `value` (plain).
    pub fn set_param(&mut self, wire: usize, value: f64) {
        let Some(&(obj, slot)) = self.routes.get(wire) else {
            return;
        };
        let vals = &mut self.vals[obj as usize];
        vals.v[slot] = value as f32;
        vals.dirty = true;
        if obj == Obj::Kit && slot == kit::TUNE {
            // The parts that cache a tuned configuration until their next strike follow the
            // kit's tuning as if their own tuning had changed.
            for part in [Obj::Kick, Obj::Snare, Obj::Tom1, Obj::Tom2, Obj::Tom3] {
                self.vals[part as usize].dirty = true;
            }
        }
        self.follow_outputs(false);
    }

    /// The plain values of object `obj` (by index).
    #[cfg(test)]
    pub(crate) fn values(&self, obj: usize) -> [f32; BLOCK] {
        self.vals[obj].v
    }

    fn v(&self, obj: Obj) -> &[f32; BLOCK] {
        &self.vals[obj as usize].v
    }

    /// Level and pan targets of every object (snap: jump there).
    fn follow_outputs(&mut self, snap: bool) {
        let k = self.v(Obj::Kit);
        let width = k[kit::WIDTH];
        let mirror = if k[kit::PERSPECTIVE].round() as i32 == 1 {
            -1.0
        } else {
            1.0
        };
        let vol = level_gain(k[kit::VOLUME]) * OUTPUT;
        let set = |out: &mut Out, v: &[f32; BLOCK], pos: f32| {
            out.gain.target = level_gain(v[common::LEVEL]);
            out.pan.target = (pos * mirror * width + v[common::PAN]).clamp(-1.0, 1.0);
            if snap {
                out.gain.value = out.gain.target;
                out.pan.value = out.pan.target;
            }
        };
        let vals: [[f32; BLOCK]; 9] = std::array::from_fn(|i| self.vals[i].v);
        set(&mut self.kick.3, &vals[Obj::Kick as usize], POS_KICK);
        set(&mut self.snare.3, &vals[Obj::Snare as usize], POS_SNARE);
        set(&mut self.clap.2, &vals[Obj::Snare as usize], POS_CLAP);
        for (i, t) in self.toms.iter_mut().enumerate() {
            set(&mut t.3, &vals[Obj::Tom1 as usize + i], POS_TOMS[i]);
        }
        set(&mut self.hats.3, &vals[Obj::Hats as usize], POS_HATS);
        set(&mut self.ride.3, &vals[Obj::Ride as usize], POS_RIDE);
        set(&mut self.crash.3, &vals[Obj::Crash as usize], POS_CRASH);
        self.volume.target = vol;
        if snap {
            self.volume.value = vol;
        }
    }

    /// The kit-relative position of an object as heard (perspective and width applied).
    fn heard(&self, pos: f32) -> f32 {
        let k = self.v(Obj::Kit);
        let mirror = if k[kit::PERSPECTIVE].round() as i32 == 1 {
            -1.0
        } else {
            1.0
        };
        pos * mirror * k[kit::WIDTH]
    }

    fn model(&self, obj: Obj) -> usize {
        let v = self.v(obj)[common::MODEL];
        if v.round() as usize == ANALOG {
            ANALOG
        } else {
            ACOUSTIC
        }
    }

    /// A strike of `art` with MIDI velocity `velocity`.
    pub fn strike(&mut self, art: Art, velocity: u8) {
        let kitv = *self.v(Obj::Kit);
        let f = force(velocity, kitv[kit::DYNAMICS]);
        let kt = kitv[kit::TUNE];
        match art {
            Art::Kick => {
                let m = self.model(Obj::Kick);
                let vals = &mut self.vals[Obj::Kick as usize];
                let v = vals.v;
                let tune = v[common::TUNE] + kt;
                let (sw, ac, an, _) = &mut self.kick;
                sw.latch(m);
                if std::mem::take(&mut vals.dirty) {
                    ac.configure(kick_spec(&v, tune));
                    an.f0 = 49.0 * semis(tune);
                    an.decay = v[kick::A_DECAY];
                    an.depth = semis(v[kick::A_DEPTH]) - 1.0;
                    an.time = v[kick::A_TIME] * 1e-3;
                    an.click = v[kick::A_CLICK];
                    an.drive = 0.3 + 3.0 * v[kick::A_DRIVE];
                    an.noise = 0.0;
                    an.tone = v[kick::A_TONE];
                }
                if m == ACOUSTIC {
                    ac.strike(Stroke::Hit, f);
                } else {
                    an.strike(f);
                }
            }
            Art::Snare | Art::Rimshot | Art::CrossStick => {
                let m = self.model(Obj::Snare);
                self.configure_snare();
                let (sw, ac, an, _) = &mut self.snare;
                sw.latch(m);
                let (stroke, hit) = match art {
                    Art::Rimshot => (Stroke::Rimshot, Hit::Rimshot),
                    Art::CrossStick => (Stroke::CrossStick, Hit::CrossStick),
                    _ => (Stroke::Hit, Hit::Hit),
                };
                if m == ACOUSTIC {
                    ac.strike(stroke, f);
                } else {
                    an.strike(hit, f);
                }
            }
            Art::Clap => {
                let m = self.model(Obj::Snare);
                let v = self.vals[Obj::Snare as usize].v;
                let tune = v[common::TUNE] + kt;
                let (sw, c, _) = &mut self.clap;
                sw.latch(m);
                if m == ACOUSTIC {
                    c.acoustic.hands = v[snare::CLAP_HANDS].round().clamp(1.0, 8.0) as usize;
                    c.acoustic.spread = v[snare::CLAP_SPREAD] * 1e-3;
                    c.acoustic.cavity = v[snare::CLAP_CAVITY];
                    c.acoustic.strike(f, tune);
                } else {
                    c.analog.spread = v[snare::A_CLAP_SPREAD] * 1e-3;
                    c.analog.bright = v[snare::A_CLAP_BRIGHT];
                    c.analog.decay = v[snare::A_CLAP_DECAY];
                    c.analog.strike(f, tune);
                }
            }
            Art::Tom(i) => {
                let m = self.model(Obj::Tom1);
                let obj = Obj::ALL[Obj::Tom1 as usize + i];
                let vals = &mut self.vals[obj as usize];
                let v = vals.v;
                let tune = v[common::TUNE] + kt;
                let (sw, ac, an, _) = &mut self.toms[i];
                sw.latch(m);
                if std::mem::take(&mut vals.dirty) {
                    an.f0 = [196.0, 147.0, 98.0][i] * semis(tune);
                    an.decay = v[tom::A_DECAY];
                    an.depth = semis(v[tom::A_DEPTH]) - 1.0;
                    an.time = v[tom::A_TIME] * 1e-3;
                    an.noise = 0.48 * v[tom::A_NOISE];
                    an.click = 0.15;
                    an.drive = 1.2;
                    an.tone = 7000.0;
                }
                if m == ACOUSTIC {
                    let c = resynth::Controls {
                        tune: 0.0,
                        decay: v[tom::DECAY] * 0.3f32.powf(v[tom::DAMPING] - TOM_DAMPING),
                        bright: TOM_TILT * (v[tom::STRIKE] - TOM_STRIKE),
                        attack: undb((v[tom::ATTACK] - 0.5) * 12.0),
                        glide: v[tom::DROP] / TOM_DROP,
                    };
                    ac.strike(f, tune, c);
                } else {
                    an.strike(f);
                }
            }
            Art::Closed | Art::Open | Art::Pedal => {
                let m = self.model(Obj::Hats);
                let v = self.vals[Obj::Hats as usize].v;
                let (sw, ac, an, _) = &mut self.hats;
                sw.latch(m);
                let c = Controls {
                    tune: v[common::TUNE] + kt,
                    decay: v[hats::DECAY],
                    bright: v[hats::BRIGHT],
                };
                an.spread = v[hats::A_SPREAD];
                an.tune = v[common::TUNE] + kt;
                an.bright = v[hats::A_BRIGHT];
                an.reso = v[hats::A_RESO];
                an.closed = v[hats::A_CLOSED];
                an.open = v[hats::A_OPEN];
                let hit = match art {
                    Art::Open => Hit::Open,
                    Art::Pedal => Hit::Pedal,
                    _ => Hit::Closed,
                };
                // A closed or pedal hit closes the plates of either model.
                if m == ANALOG || hit != Hit::Open {
                    an.strike(hit, if m == ANALOG { f } else { 0.0 });
                }
                let fa = if m == ACOUSTIC { f } else { 0.0 };
                match hit {
                    Hit::Open => {
                        if m == ACOUSTIC {
                            ac.hat_open(fa, v[hats::OPENING], 1.0, c);
                        }
                    }
                    Hit::Pedal => ac.hat_pedal(fa, undb((v[hats::PEDAL] - 0.6) * 20.0), c),
                    _ => ac.hat_closed(fa, v[hats::PRESSURE], v[hats::TIP], 1.0, c),
                }
            }
            Art::Bow | Art::Bell => {
                let m = self.model(Obj::Ride);
                let v = self.vals[Obj::Ride as usize].v;
                let (sw, ac, an, _) = &mut self.ride;
                sw.latch(m);
                if m == ACOUSTIC {
                    let c = Controls {
                        tune: v[common::TUNE] + kt,
                        decay: v[ride::DECAY],
                        bright: v[ride::BRIGHT],
                    };
                    if art == Art::Bell {
                        ac.play(Set::Bell, f, undb((v[ride::BELL] - 0.5) * 12.0), c);
                    } else {
                        ac.play(Set::Bow, f, 1.0, c);
                    }
                    self.rivets.amount = 2.5 * v[ride::RIVETS];
                }
                an.spread = v[ride::A_SPREAD];
                an.tune = v[common::TUNE] + kt;
                an.bright = v[ride::A_BRIGHT];
                an.bell = v[ride::A_BELL];
                an.open = v[ride::A_DECAY];
                if m == ANALOG {
                    an.strike(
                        if art == Art::Bell {
                            Hit::Bell
                        } else {
                            Hit::Bow
                        },
                        f,
                    );
                }
            }
            Art::Crash => {
                let m = self.model(Obj::Crash);
                let v = self.vals[Obj::Crash as usize].v;
                let (sw, ac, an, _) = &mut self.crash;
                sw.latch(m);
                if let Some(ac) = ac.as_mut().filter(|_| m == ACOUSTIC) {
                    let c = resynth::Controls {
                        tune: v[common::TUNE] + kt,
                        decay: v[crash::DECAY],
                        bright: CRASH_TILT * v[crash::BRIGHT],
                        attack: undb((v[crash::ATTACK] - 0.5) * 12.0),
                        glide: 0.0,
                    };
                    ac.strike(f, 1.0, c);
                }
                an.spread = v[crash::A_SPREAD];
                an.tune = v[common::TUNE] + kt;
                an.bright = v[crash::A_BRIGHT];
                an.noise = v[crash::A_NOISE];
                an.open = v[crash::A_DECAY];
                if m == ANALOG {
                    an.strike(Hit::Hit, f);
                }
            }
        }
    }

    /// Applies the snare's changed parameters to both its models (allocation-free): at a strike,
    /// and before the sympathetic resonance excites its head, so that resonates with the snare's
    /// own configuration before its first hit and after a parameter or preset change.
    fn configure_snare(&mut self) {
        let kt = self.v(Obj::Kit)[kit::TUNE];
        let vals = &mut self.vals[Obj::Snare as usize];
        if !std::mem::take(&mut vals.dirty) {
            return;
        }
        let v = vals.v;
        let tune = v[common::TUNE] + kt;
        let (_, ac, an, _) = &mut self.snare;
        ac.configure(snare_spec(&v, tune));
        an.f1 = 185.0 * semis(tune);
        an.interval = v[snare::A_INTERVAL];
        an.decay = v[snare::A_DECAY];
        an.noise = 1.6 * v[snare::A_NOISE];
        an.noise_decay = v[snare::A_NOISE_DECAY];
        an.bright = v[snare::A_BRIGHT];
    }

    /// The hand on the crash's edge.
    pub fn choke_crash(&mut self) {
        self.crash.2.choke();
        if let Some(c) = self.crash.1.as_mut() {
            c.choke(CRASH_CHOKE_T60);
        }
    }

    /// Clears every tail.
    pub fn reset(&mut self) {
        self.kick.1.reset();
        self.kick.2.reset();
        self.snare.1.reset();
        self.snare.2.reset();
        self.clap.1.acoustic.reset();
        self.clap.1.analog.reset();
        for t in &mut self.toms {
            t.1.reset();
            t.2.reset();
        }
        for c in [&mut self.hats, &mut self.ride] {
            c.1.reset();
            c.2.reset();
        }
        if let Some(c) = self.crash.1.as_mut() {
            c.reset();
        }
        self.crash.2.reset();
        self.rivets.reset();
        self.rivet_env = 0.0;
        self.bus.reset();
        for sw in [
            &mut self.kick.0,
            &mut self.snare.0,
            &mut self.clap.0,
            &mut self.hats.0,
            &mut self.ride.0,
            &mut self.crash.0,
        ] {
            sw.left = 0;
        }
        for t in &mut self.toms {
            t.0.left = 0;
        }
    }

    /// Whether every object and the room are silent.
    pub fn idle(&self) -> bool {
        self.kick.1.idle()
            && self.kick.2.idle()
            && self.snare.1.idle()
            && self.snare.2.idle()
            && self.clap.1.acoustic.idle()
            && self.clap.1.analog.idle()
            && self.toms.iter().all(|t| t.1.idle() && t.2.idle())
            && [&self.hats, &self.ride]
                .iter()
                .all(|c| c.1.idle() && c.2.idle())
            && self.crash.1.as_ref().is_none_or(|c| c.idle())
            && self.crash.2.idle()
            && !self.rivets.busy()
    }

    /// Renders `out[0].len()` frames (stereo, overwriting).
    pub fn process(&mut self, out: [&mut [f32]; 2]) {
        let [l, r] = out;
        let frames = l.len().min(r.len());
        let mut at = 0;
        while at < frames {
            let n = (frames - at).min(MAX_BLOCK);
            self.block(&mut l[at..at + n], &mut r[at..at + n]);
            at += n;
        }
    }

    fn block(&mut self, l: &mut [f32], r: &mut [f32]) {
        let n = l.len();
        l.fill(0.0);
        r.fill(0.0);
        let kitv = *self.v(Obj::Kit);
        self.bus.set_size(kitv[kit::ROOM_SIZE]);
        let res = kitv[kit::RESONANCE];
        let oh = level_gain(kitv[kit::OVERHEADS]) * 0.5;
        let room = kitv[kit::ROOM];

        // Kick.
        {
            let (sw, ac, an, out) = &mut self.kick;
            out.buf[0][..n].fill(0.0);
            out.buf[1][..n].fill(0.0);
            ac.render(&[], &mut out.buf[0][..n]);
            an.render(&mut out.buf[1][..n]);
            if let Some(old) = sw.fade(&mut out.buf, n) {
                if old == ACOUSTIC {
                    ac.reset()
                } else {
                    an.reset()
                }
            }
            scale(&mut out.buf, n, trim::KICK);
        }
        // Sympathetic: kick → toms.
        for i in 0..n {
            self.sym[i] = self.kick.3.buf[0][i] * res * SYM_TOMS;
            self.sym2[i] = self.kick.3.buf[0][i];
        }
        let sym_on = res > 0.0 && self.sym[..n].iter().any(|x| x.abs() > 1e-7);
        // Only an acoustic receiver takes new excitation: its latched model and its parameter
        // are acoustic. An acoustic tail that fades after a switch rings out without input.
        let toms_take = self.model(Obj::Tom1) == ACOUSTIC;
        for t in &mut self.toms {
            let (sw, ac, an, out) = t;
            out.buf[0][..n].fill(0.0);
            out.buf[1][..n].fill(0.0);
            let takes = sym_on && toms_take && sw.model == ACOUSTIC;
            ac.render(
                if takes { &self.sym[..n] } else { &[] },
                &mut out.buf[0][..n],
            );
            an.render(&mut out.buf[1][..n]);
            if let Some(old) = sw.fade(&mut out.buf, n) {
                if old == ACOUSTIC {
                    ac.reset()
                } else {
                    an.reset()
                }
            }
            scale(&mut out.buf, n, trim::TOM);
            for i in 0..n {
                self.sym2[i] += out.buf[0][i];
            }
        }
        // Sympathetic: kick and toms → snare head and wires.
        for i in 0..n {
            self.sym[i] = self.sym2[i] * res * SYM_SNARE;
        }
        let sym_on = res > 0.0 && self.sym[..n].iter().any(|x| x.abs() > 1e-7);
        let takes = sym_on && self.model(Obj::Snare) == ACOUSTIC && self.snare.0.model == ACOUSTIC;
        if takes {
            self.configure_snare();
        }
        {
            let (sw, ac, an, out) = &mut self.snare;
            out.buf[0][..n].fill(0.0);
            out.buf[1][..n].fill(0.0);
            ac.render(
                if takes { &self.sym[..n] } else { &[] },
                &mut out.buf[0][..n],
            );
            an.render(&mut out.buf[1][..n]);
            if let Some(old) = sw.fade(&mut out.buf, n) {
                if old == ACOUSTIC {
                    ac.reset()
                } else {
                    an.reset()
                }
            }
            scale(&mut out.buf, n, trim::SNARE);
        }
        {
            let (sw, c, out) = &mut self.clap;
            out.buf[0][..n].fill(0.0);
            out.buf[1][..n].fill(0.0);
            c.acoustic.render(&mut out.buf[0][..n]);
            c.analog.render(&mut out.buf[1][..n]);
            if let Some(old) = sw.fade(&mut out.buf, n) {
                if old == ACOUSTIC {
                    c.acoustic.reset()
                } else {
                    c.analog.reset()
                }
            }
            scale(&mut out.buf, n, trim::CLAP);
        }
        {
            let (sw, ac, an, out) = &mut self.crash;
            out.buf[0][..n].fill(0.0);
            out.buf[1][..n].fill(0.0);
            if let Some(ac) = ac.as_mut() {
                ac.render(&mut out.buf[0][..n]);
            }
            an.render(&mut out.buf[1][..n]);
            if let Some(old) = sw.fade(&mut out.buf, n) {
                if old == ACOUSTIC {
                    if let Some(ac) = ac.as_mut() {
                        ac.reset();
                    }
                } else {
                    an.reset();
                }
            }
            scale(&mut out.buf, n, trim::CRASH);
        }
        for (k, (obj, t)) in [(&mut self.hats, trim::HATS), (&mut self.ride, trim::RIDE)]
            .into_iter()
            .enumerate()
        {
            let (sw, ac, an, out) = obj;
            out.buf[0][..n].fill(0.0);
            out.buf[1][..n].fill(0.0);
            ac.render(&mut out.buf[0][..n]);
            if k == 1 && (self.rivets.amount > 0.0 || self.rivets.busy()) {
                // The rivets ride on the plate's motion: its smoothed level, about 1 after a
                // full-force strike (spike: driven by the low modes' energy).
                let g = trim::RIDE[0] / RIVET_REF;
                for v in &mut out.buf[0][..n] {
                    self.rivet_env += (v.abs() * g - self.rivet_env) * self.rivet_c;
                    *v += self.rivets.run(self.rivet_env) / trim::RIDE[0];
                }
            }
            an.render(&mut out.buf[1][..n]);
            if let Some(old) = sw.fade(&mut out.buf, n) {
                if old == ACOUSTIC {
                    ac.reset();
                } else {
                    an.reset();
                }
            }
            scale(&mut out.buf, n, t);
        }

        // Mix: close signals, overheads (acoustic only), room (both).
        let c = (-1.0 / (0.005 * self.fs)).exp();
        let positions = [
            POS_KICK,
            POS_SNARE,
            POS_CLAP,
            POS_TOMS[0],
            POS_TOMS[1],
            POS_TOMS[2],
            POS_HATS,
            POS_RIDE,
            POS_CRASH,
        ];
        let heard: [f32; 9] = positions.map(|p| self.heard(p));
        let outs: [&mut Out; 9] = {
            let [t0, t1, t2] = &mut self.toms;
            [
                &mut self.kick.3,
                &mut self.snare.3,
                &mut self.clap.2,
                &mut t0.3,
                &mut t1.3,
                &mut t2.3,
                &mut self.hats.3,
                &mut self.ride.3,
                &mut self.crash.3,
            ]
        };
        for (k, out) in outs.into_iter().enumerate() {
            let (g0, g1) = out.gain.block(c, n);
            let (p0, p1) = out.pan.block(c, n);
            let silent = out.buf[0][..n]
                .iter()
                .chain(&out.buf[1][..n])
                .all(|v| *v == 0.0);
            if silent {
                continue;
            }
            let [a0, b0] = pan_gains(p0);
            let [a1, b1] = pan_gains(p1);
            let step = 1.0 / n as f32;
            for i in 0..n {
                let t = i as f32 * step;
                let g = g0 + (g1 - g0) * t;
                let x = (out.buf[0][i] + out.buf[1][i]) * g;
                l[i] += x * (a0 + (a1 - a0) * t);
                r[i] += x * (b0 + (b1 - b0) * t);
                self.bus.room_in[i] += x;
                out.buf[0][i] *= g;
            }
            self.bus.overheads(&out.buf[0][..n], heard[k], oh);
        }
        self.bus.finish([l, r], n, room);
        let (v0, v1) = self.volume.block(c, n);
        let step = 1.0 / n as f32;
        for i in 0..n {
            let g = v0 + (v1 - v0) * i as f32 * step;
            l[i] = flush(l[i] * g);
            r[i] = flush(r[i] * g);
        }
    }
}

#[inline]
fn flush(x: f32) -> f32 {
    if x.is_finite() && x.abs() > 1e-25 {
        x
    } else {
        0.0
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

#[cfg(test)]
#[path = "engine_tests.rs"]
mod tests;
