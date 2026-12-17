//! The engine: note map, the objects with their two models, the sympathetic send and the kit bus.
//!
//! - **Note map** (General MIDI, concept §3): kick 36; snare 38, rimshot 40, cross-stick 37,
//!   clap 39; toms 48, 45, 43; hi-hat closed 42, open 46, pedal 44; ride bow 51, bell 53;
//!   crash 49. Other notes are ignored. Note-offs are ignored too (drums ring out).
//! - **Stops:** a choke of key 49 is the hand on the crash's edge; a choke of another key stops
//!   the part that key plays ([`Engine::stop`]); a global choke, all notes off and MIDI CC 120
//!   and 123 stop every part and the kit bus's overheads and room ([`Engine::stop_all`]). A stop
//!   fades the tails out over 10 ms and clears them; a strike during the fade clears its part's
//!   tail (and the bus's) at once.
//! - **Objects** ([`crate::params::Obj`]): one per component, strikes add energy to the running
//!   state, there is no voice stealing. Each holds its acoustic and its analog model, allocated at
//!   activation. A model change is latched at the object's next strike (or at a reset); the
//!   other model's tail fades out over 10 ms.
//! - **Parameters** of an object are latched at its next strike as well, except level and pan,
//!   which follow at once (smoothed).
//! - **Routing:** acoustic outputs feed the close signal, the overheads, the room and the
//!   sympathetic send; analog outputs feed the close signal and the room only (concept §4.9).
//! - **Sympathetic resonance** (concept §4.7): the kick's acoustic output excites the toms'
//!   partials (through the weights of their last strike, or of their current parameters before
//!   their first strike and after a change or a reset), kick and toms together the snare head
//!   and its wires, scaled by the kit's resonance; feed-forward only (the parts render in that
//!   order, [`Engine::render_parts`]), so nothing can build up. At 0 the objects
//!   are independent. Only receivers that play their acoustic model take it (latched and
//!   selected); an analog snare or toms stay dry, an acoustic tail that fades after a switch
//!   rings out without new input.

//!
//! Each part's configuration, articulations and models live in its own module (`kick`, `snare`
//! with the clap, `toms`, `cymbals`); `part` holds what they share. This module routes notes and
//! parameters to them, renders them in order and mixes them.

mod cymbals;
mod kick;
mod part;
mod snare;
mod toms;

use crate::kit::{Bus, Smooth, pan_gains};
use crate::modal::MAX_BLOCK;
use crate::params::{self, ACOUSTIC, BLOCK, Obj, common, kit};
use part::{PartOutput, PartParameters, Stop};

#[cfg(test)]
use crate::params::ANALOG;
#[cfg(test)]
pub(crate) use kick::kick_spec;
use part::MODEL_FADE;
#[cfg(test)]
use part::ModelSwitch;
#[cfg(test)]
pub(crate) use snare::snare_spec;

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

/// Position in the kit from the drummer's seat (−1 left … +1 right).
const POS_KICK: f32 = 0.0;
const POS_SNARE: f32 = -0.25;
const POS_TOMS: [f32; 3] = [-0.15, 0.2, 0.55];
const POS_HATS: f32 = -0.6;
const POS_RIDE: f32 = 0.6;
const POS_CRASH: f32 = -0.45;
const POS_CLAP: f32 = 0.0;

/// The parts' outputs in mixing order ([`Engine::outputs`]): the parameter block that sets each
/// one's level and pan, and its position.
const MIX: [(Obj, f32); 9] = [
    (Obj::Kick, POS_KICK),
    (Obj::Snare, POS_SNARE),
    (Obj::Snare, POS_CLAP),
    (Obj::Tom1, POS_TOMS[0]),
    (Obj::Tom2, POS_TOMS[1]),
    (Obj::Tom3, POS_TOMS[2]),
    (Obj::Hats, POS_HATS),
    (Obj::Ride, POS_RIDE),
    (Obj::Crash, POS_CRASH),
];

/// Output trims per object and model, so a reference strike (velocity 0.8, with its overheads)
/// meets the spike's loudness targets before the output gain (kick −14, snare −15, toms −16,
/// closed hat −23, ride −18, crash −18, clap −17 LUFS-like over the strike; `tests/acoustics.rs` checks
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

/// The kit's output gain: the loudness targets are relative (the spike set them before a global
/// gain); this puts a full-force kick near −3 dBFS (`tests/acoustics.rs` checks the headroom).
pub(crate) const OUTPUT: f32 = 0.1;

/// Sympathetic sends at full resonance: the kick's close signal into the toms' heads, kick and
/// toms into the snare's head and wires (as force per sample; at the default resonance they add a
/// few tenths of a dB, `tests/acoustics.rs` checks it).
/// The kick drives the resynthesized toms through their strike weights (unit-area force), in the
/// polarity at which their low partials add to the kick's instead of thinning it.
const SYM_TOMS: f32 = -8.0e-4;
const SYM_SNARE: f32 = 1.8e-4;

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

/// Kessel's engine.
pub struct Engine {
    fs: f32,
    /// The concept slot of every parameter, by core index.
    routes: Vec<(Obj, usize)>,
    /// The parameters of every block, by [`Obj`].
    parameters: [PartParameters; 9],
    parts: Parts,
    bus: Bus,
    volume: Smooth,
    /// The sympathetic force into the receiver that renders next (toms, then snare).
    resonance_input: [f32; MAX_BLOCK],
    /// The kick's and the toms' acoustic close signals, which excite the snare.
    snare_excitation: [f32; MAX_BLOCK],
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
            parameters: std::array::from_fn(|_| PartParameters::new()),
            parts: Parts {
                kick: kick::new(fs),
                snare: snare::new(fs),
                clap: snare::new_clap(fs),
                toms: std::array::from_fn(|i| toms::new(i, fs)),
                hats: cymbals::new_hats(fs),
                ride: cymbals::new_ride(fs),
                crash: cymbals::new_crash(fs),
            },
            bus: Bus::new(fs),
            volume: Smooth::new(1.0),
            resonance_input: [0.0; MAX_BLOCK],
            snare_excitation: [0.0; MAX_BLOCK],
            routes: Vec::new(),
        };
        for (index, info) in params::params(komponist_i18n::Lang::De).iter().enumerate() {
            let (obj, slot) = routes[index];
            e.parameters[obj as usize].values[slot] = info.default as f32;
        }
        e.routes = routes;
        e.follow_outputs(true);
        e
    }

    /// Takes the parameters of another engine (after a rate change).
    pub fn take_values(&mut self, other: &Engine) {
        for (a, b) in self.parameters.iter_mut().zip(&other.parameters) {
            a.values = b.values;
            a.changed = true;
        }
        self.set_models();
        self.follow_outputs(true);
    }

    pub fn sample_rate(&self) -> f32 {
        self.fs
    }

    /// The parameter at core index `index` (its position in [`params::table`]) is now `value`
    /// (plain); its concept slot routes it.
    pub fn set_param(&mut self, index: usize, value: f64) {
        let Some(&(obj, slot)) = self.routes.get(index) else {
            return;
        };
        let parameters = &mut self.parameters[obj as usize];
        parameters.values[slot] = value as f32;
        parameters.changed = true;
        if obj == Obj::Kit && slot == kit::TUNE {
            // The parts that cache a tuned configuration until their next strike follow the
            // kit's tuning as if their own tuning had changed.
            for part in [Obj::Kick, Obj::Snare, Obj::Tom1, Obj::Tom2, Obj::Tom3] {
                self.parameters[part as usize].changed = true;
            }
        }
        self.follow_outputs(false);
    }

    /// The plain values of object `obj` (by index).
    #[cfg(test)]
    pub(crate) fn values(&self, obj: usize) -> [f32; BLOCK] {
        self.parameters[obj].values
    }

    fn v(&self, obj: Obj) -> &[f32; BLOCK] {
        &self.parameters[obj as usize].values
    }

    /// The model the parameters of `obj` select.
    fn model(&self, obj: Obj) -> usize {
        self.parameters[obj as usize].model()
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
        let values: [[f32; BLOCK]; 9] = std::array::from_fn(|i| self.parameters[i].values);
        for (out, (obj, pos)) in self.parts.outputs().into_iter().zip(MIX) {
            let v = &values[obj as usize];
            out.gain.target = level_gain(v[common::LEVEL]);
            out.pan.target = (pos * mirror * width + v[common::PAN]).clamp(-1.0, 1.0);
            if snap {
                out.gain.value = out.gain.target;
                out.pan.value = out.pan.target;
            }
        }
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

    /// A strike of `art` with MIDI velocity `velocity`.
    pub fn strike(&mut self, art: Art, velocity: u8) {
        let kit_values = *self.v(Obj::Kit);
        let hit = force(velocity, kit_values[kit::DYNAMICS]);
        let kit_tuning = kit_values[kit::TUNE];
        self.parts.part(art).end_stop();
        self.bus.end_stop();
        let p = &mut self.parameters;
        match art {
            Art::Kick => kick::strike(
                &mut self.parts.kick,
                &mut p[Obj::Kick as usize],
                kit_tuning,
                hit,
            ),
            Art::Snare | Art::Rimshot | Art::CrossStick => snare::strike(
                &mut self.parts.snare,
                &mut p[Obj::Snare as usize],
                kit_tuning,
                art,
                hit,
            ),
            Art::Clap => snare::clap(
                &mut self.parts.clap,
                &p[Obj::Snare as usize],
                kit_tuning,
                hit,
            ),
            Art::Tom(i) => {
                // Tom 1's block selects the model of all three.
                let model = p[Obj::Tom1 as usize].model();
                let obj = Obj::ALL[Obj::Tom1 as usize + i];
                toms::strike(
                    &mut self.parts.toms[i],
                    i,
                    &mut p[obj as usize],
                    model,
                    kit_tuning,
                    hit,
                );
            }
            Art::Closed | Art::Open | Art::Pedal => {
                cymbals::hats(
                    &mut self.parts.hats,
                    &p[Obj::Hats as usize],
                    kit_tuning,
                    art,
                    hit,
                );
            }
            Art::Bow | Art::Bell => cymbals::ride(
                &mut self.parts.ride,
                &p[Obj::Ride as usize],
                kit_tuning,
                art,
                hit,
            ),
            Art::Crash => cymbals::crash(
                &mut self.parts.crash,
                &p[Obj::Crash as usize],
                kit_tuning,
                hit,
            ),
        }
    }

    /// The hand on the crash's edge.
    pub fn choke_crash(&mut self) {
        cymbals::choke_crash(&mut self.parts.crash);
    }

    /// Stops the part that plays `art`: both its models fade out over 10 ms.
    pub fn stop(&mut self, art: Art) {
        self.parts.part(art).stop();
    }

    /// Stops every part and the kit bus's overheads and room: they fade out over 10 ms.
    pub fn stop_all(&mut self) {
        for art in [
            Art::Kick,
            Art::Snare,
            Art::Clap,
            Art::Tom(0),
            Art::Tom(1),
            Art::Tom(2),
            Art::Closed,
            Art::Bow,
            Art::Crash,
        ] {
            self.parts.part(art).stop();
        }
        self.bus.stop(((MODEL_FADE * self.fs) as usize).max(1));
    }

    /// Clears every tail; levels and pans jump to their targets (an activation or a host reset
    /// starts from the current mix, not from a ramp).
    pub fn reset(&mut self) {
        self.parts.kick.reset();
        self.parts.snare.reset();
        self.parts.clap.reset();
        for t in &mut self.parts.toms {
            t.reset();
        }
        self.parts.hats.reset();
        self.parts.ride.reset();
        self.parts.crash.reset();
        self.bus.reset();
        // The toms' strikes configured them for their velocity: they configure again for the
        // sympathetic resonance.
        for tom in [Obj::Tom1, Obj::Tom2, Obj::Tom3] {
            self.parameters[tom as usize].changed = true;
        }
        self.set_models();
        self.follow_outputs(true);
    }

    /// Latches the model every part's parameters select (the clap's are the snare's, all toms'
    /// are tom 1's), as if each had just been struck: after a reset nothing rings, so the next
    /// strike and the sympathetic resonance follow the current selection.
    fn set_models(&mut self) {
        let [kick, snare, toms, hats, ride, crash] = [
            Obj::Kick,
            Obj::Snare,
            Obj::Tom1,
            Obj::Hats,
            Obj::Ride,
            Obj::Crash,
        ]
        .map(|obj| self.model(obj));
        let parts = &mut self.parts;
        parts.kick.switch.set(kick);
        parts.snare.switch.set(snare);
        parts.clap.switch.set(snare);
        for tom in &mut parts.toms {
            tom.switch.set(toms);
        }
        parts.hats.switch.set(hats);
        parts.ride.switch.set(ride);
        parts.crash.switch.set(crash);
    }

    /// Whether every object is silent.
    #[cfg(test)]
    pub fn idle(&self) -> bool {
        self.parts.kick.idle()
            && self.parts.snare.idle()
            && self.parts.clap.idle()
            && self.parts.toms.iter().all(|t| t.idle())
            && self.parts.hats.idle()
            && self.parts.ride.idle()
            && self.parts.crash.idle()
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
        let kit_values = *self.v(Obj::Kit);
        self.bus.set_size(kit_values[kit::ROOM_SIZE]);
        self.render_parts(n, kit_values[kit::RESONANCE]);
        self.mix(l, r, n);
    }

    /// Whether the sympathetic input of the next receiver is worth rendering.
    fn resonates(&self, n: usize, resonance: f32) -> bool {
        resonance > 0.0 && self.resonance_input[..n].iter().any(|x| x.abs() > 1e-7)
    }

    /// Renders every part's models for `n` frames into its output, in the order the sympathetic
    /// resonance needs: the kick, then the toms (excited by the kick), then the snare (excited by
    /// both), then the parts that neither send nor receive.
    fn render_parts(&mut self, n: usize, resonance: f32) {
        let kit_tuning = self.v(Obj::Kit)[kit::TUNE];
        self.parts.kick.render(
            n,
            trim::KICK,
            |ac, out| ac.render(&[], out),
            |an, out| an.render(out),
        );

        // Kick → toms. Only an acoustic receiver takes new excitation: its latched model and its
        // parameter are acoustic. An acoustic tail that fades after a switch rings out without
        // input.
        let kick = &self.parts.kick.output.buffers[ACOUSTIC];
        for i in 0..n {
            self.resonance_input[i] = kick[i] * resonance * SYM_TOMS;
            self.snare_excitation[i] = kick[i];
        }
        let toms_take = self.resonates(n, resonance) && self.model(Obj::Tom1) == ACOUSTIC;
        if toms_take {
            for (i, tom) in self.parts.toms.iter_mut().enumerate() {
                let params = &mut self.parameters[Obj::Tom1 as usize + i];
                toms::configure(tom, params, kit_tuning);
            }
        }
        for tom in &mut self.parts.toms {
            let input: &[f32] = if toms_take && tom.switch.model == ACOUSTIC {
                &self.resonance_input[..n]
            } else {
                &[]
            };
            tom.render(
                n,
                trim::TOM,
                |ac, out| ac.render(input, out),
                |an, out| an.render(out),
            );
            for i in 0..n {
                self.snare_excitation[i] += tom.output.buffers[ACOUSTIC][i];
            }
        }

        // Kick and toms → snare head and wires.
        for i in 0..n {
            self.resonance_input[i] = self.snare_excitation[i] * resonance * SYM_SNARE;
        }
        let snare_takes = self.resonates(n, resonance)
            && self.model(Obj::Snare) == ACOUSTIC
            && self.parts.snare.switch.model == ACOUSTIC;
        if snare_takes {
            snare::configure(
                &mut self.parts.snare,
                &mut self.parameters[Obj::Snare as usize],
                kit_tuning,
            );
        }
        let input: &[f32] = if snare_takes {
            &self.resonance_input[..n]
        } else {
            &[]
        };
        self.parts.snare.render(
            n,
            trim::SNARE,
            |ac, out| ac.render(input, out),
            |an, out| an.render(out),
        );

        self.parts.clap.render(
            n,
            trim::CLAP,
            |ac, out| ac.render(out),
            |an, out| an.render(out),
        );
        self.parts.crash.render(
            n,
            trim::CRASH,
            |ac, out| {
                if let Some(ac) = ac.as_mut() {
                    ac.render(out);
                }
            },
            |an, out| an.render(out),
        );
        self.parts.hats.render(
            n,
            trim::HATS,
            |ac, out| ac.render(out),
            |an, out| an.render(out),
        );
        self.parts.ride.render(
            n,
            trim::RIDE,
            |ac, out| ac.render(out),
            |an, out| an.render(out),
        );
    }

    /// Mixes the parts' outputs: close signals, overheads (acoustic only), room (both), then the
    /// kit's volume.
    fn mix(&mut self, l: &mut [f32], r: &mut [f32], n: usize) {
        let kit_values = *self.v(Obj::Kit);
        let overheads = level_gain(kit_values[kit::OVERHEADS]) * 0.5;
        let room = kit_values[kit::ROOM];
        let c = (-1.0 / (0.005 * self.fs)).exp();
        let heard: [f32; 9] = MIX.map(|(_, pos)| self.heard(pos));
        for (k, out) in self.parts.outputs().into_iter().enumerate() {
            let (g0, g1) = out.gain.block(c, n);
            let (p0, p1) = out.pan.block(c, n);
            let silent = out.buffers[0][..n]
                .iter()
                .chain(&out.buffers[1][..n])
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
                let x = (out.buffers[0][i] + out.buffers[1][i]) * g;
                l[i] += x * (a0 + (a1 - a0) * t);
                r[i] += x * (b0 + (b1 - b0) * t);
                self.bus.room_in[i] += x;
                out.buffers[0][i] *= g;
            }
            self.bus
                .overheads(&out.buffers[0][..n], heard[k], overheads);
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

/// The parts of the kit.
struct Parts {
    kick: kick::Kick,
    snare: snare::Snare,
    clap: snare::ClapPart,
    toms: [toms::TomPart; 3],
    hats: cymbals::Hats,
    ride: cymbals::Ride,
    crash: cymbals::Crash,
}

impl Parts {
    /// The part that plays `art`.
    fn part(&mut self, art: Art) -> &mut dyn Stop {
        match art {
            Art::Kick => &mut self.kick,
            Art::Snare | Art::Rimshot | Art::CrossStick => &mut self.snare,
            Art::Clap => &mut self.clap,
            Art::Tom(i) => &mut self.toms[i],
            Art::Closed | Art::Open | Art::Pedal => &mut self.hats,
            Art::Bow | Art::Bell => &mut self.ride,
            Art::Crash => &mut self.crash,
        }
    }

    /// Every part's output, in the order of [`MIX`].
    fn outputs(&mut self) -> [&mut PartOutput; 9] {
        let [t0, t1, t2] = &mut self.toms;
        [
            &mut self.kick.output,
            &mut self.snare.output,
            &mut self.clap.output,
            &mut t0.output,
            &mut t1.output,
            &mut t2.output,
            &mut self.hats.output,
            &mut self.ride.output,
            &mut self.crash.output,
        ]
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

#[cfg(test)]
mod tests;
