//! The engine: note map, the objects and their models, the sympathetic send and the kit bus.
//!
//! - **Note map** (General MIDI, concept §3): kick 36; snare 38, rimshot 40, cross-stick 37,
//!   clap 39; toms 48, 45, 43; hi-hat closed 42, open 46, pedal 44; ride bow 51, bell 53;
//!   crash 49. Other notes are ignored. Note-offs are ignored too (drums ring out).
//! - **Stops:** a choke of key 49 is the hand on the crash's edge; a choke of another key stops
//!   the part that key plays ([`Engine::stop`]); a global choke, all notes off and MIDI CC 120
//!   and 123 stop every part and the kit bus's overheads and room ([`Engine::stop_all`]). A stop
//!   fades the tails out over 10 ms and clears them; a strike during the fade clears its part's
//!   tail (and the bus's) at once, and the parts still fading feed the fresh bus no more.
//! - **Objects** ([`crate::params::Obj`]): one per component, strikes add energy to the running
//!   state. The recorded hi-hat and ride have a bounded playback pool and fade displaced tails.
//!   The models are allocated at activation. A model change is latched at the object's next strike (or at a reset); the
//!   other model's tail fades out over 10 ms, and a switch back during the fade continues from
//!   the faded level ([`part::ModelTransition`]).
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
//!   rings out without new input. A part that stops (a choke or a panic) sends nothing, so no
//!   receiver outlives the stop.

//!
//! Each part's configuration, articulations and models live in its own module (`kick`, `snare`
//! with the clap, `toms`, `cymbals`); `part` holds what they share. This module routes notes and
//! parameters to them, renders them in order and mixes them.

mod cymbals;
mod kick;
mod part;
mod parts;
mod snare;
mod toms;

use crate::grid::{GRID, Span};
use crate::kit::{Bus, Smooth, pan_gains, ramp_at};
use crate::modal::MAX_BLOCK;
use crate::params::{self, BLOCK, Effect, ModelKind, Obj, ParameterBinding, common, kit};
use part::PartParameters;
use parts::{PartId, Parts};

#[cfg(test)]
pub(crate) use kick::kick_spec;
use part::MODEL_FADE;
#[cfg(test)]
use part::ModelTransition;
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

/// Output trims per object and model, so a reference strike (velocity 0.8, with its overheads)
/// meets the spike's loudness targets before the output gain (kick −14, snare −15, toms −16,
/// closed hat −23, ride −18, crash −18, clap −17 LUFS-like over the strike; `tests/acoustics.rs` checks
/// them).
mod trim {
    use super::ModelKind;

    pub const KICK: [f32; ModelKind::COUNT] = [2.134, 0.834, 2.532];
    pub const SNARE: [f32; ModelKind::COUNT] = [1.494, 1.082, 2.985];
    pub const TOM: [f32; ModelKind::COUNT] = [2.841, 0.436, 1.737];
    pub const HATS: [f32; ModelKind::COUNT] = [1.321, 2.602, 1.331];
    pub const RIDE: [f32; ModelKind::COUNT] = [18.288, 1.351, 1.101];
    pub const CRASH: [f32; ModelKind::COUNT] = [9.827, 0.915, 1.280];
    pub const CLAP: [f32; ModelKind::COUNT] = [7.708, 2.944, 1.0];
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

/// Maps MIDI velocities 1 … 127 to strike force. At zero dynamics every hit has full force.
/// Raising dynamics widens the range by softening lower velocities while velocity 127 stays at 1.
pub fn force(velocity: u8, dynamics: f32) -> f32 {
    let x = f32::from(velocity.clamp(1, 127)) / 127.0;
    let dynamics = dynamics.clamp(0.0, 1.0);
    // Fade in the existing exponent offset over the first quarter of the control so that
    // dynamics grow continuously from zero and all factory kits retain their response.
    let offset = 0.15 * (dynamics / 0.25).min(1.0);
    x.powf(offset + 2.0 * dynamics)
}

/// Kessel's engine.
pub struct Engine {
    fs: f32,
    /// Shared routing and invalidation data, by core index.
    bindings: &'static [ParameterBinding],
    /// The parameters of every block, by [`Obj`].
    parameters: [PartParameters; Obj::ALL.len()],
    parts: Parts,
    bus: Bus,
    volume: Smooth,
    /// The room's and the overheads' levels: they follow a change over 5 ms, like the volume.
    room: Smooth,
    overheads: Smooth,
    /// The sympathetic force into the receiver that renders next (toms, then snare).
    resonance_input: [f32; MAX_BLOCK],
    /// The kick's and the toms' acoustic close signals, which excite the snare.
    snare_excitation: [f32; MAX_BLOCK],
    /// Frames rendered since the start of the current cell of the control grid.
    phase: usize,
    activity: crate::activity::Activity,
}

impl Default for Engine {
    fn default() -> Self {
        Self::new(48_000.0)
    }
}

impl Engine {
    /// An engine at rate `fs` with every parameter at its default (non-RT).
    pub fn new(fs: f32) -> Self {
        Self::with_store(fs, crate::sampler::store().ok())
    }

    pub(crate) fn with_store(fs: f32, store: Option<&'static crate::sampler::Store>) -> Self {
        let metadata = params::engine_parameters();
        let mut e = Engine {
            fs,
            bindings: &metadata.bindings,
            parameters: metadata.defaults.map(PartParameters::new),
            parts: Parts {
                kick: kick::new(fs),
                snare: snare::new(fs),
                clap: snare::new_clap(fs, store.and_then(|s| s.clap.as_ref())),
                toms: std::array::from_fn(|i| toms::new(i, fs, store)),
                hats: cymbals::new_hats(fs, store),
                ride: cymbals::new_ride(fs, store),
                crash: cymbals::new_crash(fs, store),
            },
            bus: Bus::new(fs, PartId::ALL.len()),
            volume: Smooth::new(1.0),
            room: Smooth::new(0.0),
            overheads: Smooth::new(0.0),
            resonance_input: [0.0; MAX_BLOCK],
            snare_excitation: [0.0; MAX_BLOCK],
            phase: 0,
            activity: crate::activity::Activity::default(),
        };
        e.follow_outputs(true);
        e
    }

    /// Takes the parameters of another engine (after a rate change).
    pub fn take_values(&mut self, other: &Engine) {
        for (a, b) in self.parameters.iter_mut().zip(&other.parameters) {
            a.values = b.values;
            a.invalidate();
        }
        self.set_models();
        self.follow_outputs(true);
    }

    pub fn sample_rate(&self) -> f32 {
        self.fs
    }

    /// The parameter at core index `index` (its position in [`params::table`]) is now `value`
    /// (plain); its concept slot routes it. A write invalidates only what the parameter affects
    /// ([`Effect`]); a write of the current value changes nothing.
    pub fn set_param(&mut self, index: usize, value: f64) {
        let Some(&ParameterBinding {
            object,
            slot,
            effect,
        }) = self.bindings.get(index)
        else {
            return;
        };
        let parameters = &mut self.parameters[object as usize];
        let value = value as f32;
        if parameters.values[slot] == value {
            return;
        }
        parameters.values[slot] = value;
        match effect {
            Effect::Mix => self.follow_outputs(false),
            Effect::Model | Effect::Live => {}
            Effect::Tune => parameters.invalidate(),
            Effect::Acoustic => parameters.acoustic_dirty = true,
            Effect::Analog => parameters.analog_dirty = true,
            Effect::KitTune => {
                // The parts that cache a tuned configuration until their next strike follow the
                // kit's tuning as if their own tuning had changed.
                for part in [Obj::Kick, Obj::Snare, Obj::Tom1, Obj::Tom2, Obj::Tom3] {
                    self.parameters[part as usize].invalidate();
                }
            }
        }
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
    fn model(&self, obj: Obj) -> ModelKind {
        self.parameters[obj as usize].model()
    }

    /// Level and pan targets of every object (snap: jump there).
    fn follow_outputs(&mut self, snap: bool) {
        let k = *self.v(Obj::Kit);
        let width = k[kit::WIDTH];
        let mirror = if k[kit::PERSPECTIVE].round() as i32 == 1 {
            -1.0
        } else {
            1.0
        };
        let vol = level_gain(k[kit::VOLUME]) * OUTPUT;
        for id in PartId::ALL {
            let v = &self.parameters[id.mix_block() as usize].values;
            let out = self.parts.get(id).output();
            out.gain.target = level_gain(v[common::LEVEL]);
            out.pan.target = (id.position() * mirror * width + v[common::PAN]).clamp(-1.0, 1.0);
            if snap {
                out.gain.jump();
                out.pan.jump();
            }
        }
        let room = k[kit::ROOM];
        let overheads = level_gain(k[kit::OVERHEADS]) * 0.5;
        for (smooth, target) in [
            (&mut self.volume, vol),
            (&mut self.room, room),
            (&mut self.overheads, overheads),
        ] {
            smooth.target = target;
            if snap {
                smooth.jump();
            }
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

    pub fn record_strike(&mut self, art: Art, key: u8, velocity: u8) {
        self.activity
            .strike(PartId::of(art) as usize, key, velocity);
    }

    pub fn prepare_activity(&mut self, frames: usize, observed: bool) {
        self.activity.advance(frames as f32 / self.fs, observed);
    }

    pub fn activity_frame(&self) -> [f32; 16] {
        self.activity
            .frame(self.v(Obj::Hats)[params::hats::OPENING])
    }

    /// A strike of `art` with MIDI velocity `velocity`.
    pub fn strike(&mut self, art: Art, velocity: u8) {
        let kit_values = *self.v(Obj::Kit);
        let hit = force(velocity, kit_values[kit::DYNAMICS]);
        let kit_tuning = kit_values[kit::TUNE];
        self.parts.get(PartId::of(art)).end_stop();
        if self.bus.end_stop() {
            // The bus starts afresh for this strike: the parts that still fade out of the stop
            // feed it no more, so none of their sound returns in its room or overheads.
            for id in PartId::ALL {
                self.parts.get(id).release_sends();
            }
        }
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
        self.parts.get(PartId::of(art)).stop();
    }

    /// Stops every part and the kit bus's overheads and room: they fade out over 10 ms.
    pub fn stop_all(&mut self) {
        for id in PartId::ALL {
            self.parts.get(id).stop();
        }
        self.bus.stop(((MODEL_FADE * self.fs) as usize).max(1));
    }

    /// Clears every tail; levels and pans jump to their targets (an activation or a host reset
    /// starts from the current mix, not from a ramp).
    pub fn reset(&mut self) {
        self.activity = crate::activity::Activity::default();
        for id in PartId::ALL {
            self.parts.get(id).reset();
        }
        self.bus.reset();
        // The toms' strikes configured them for their velocity: they configure again for the
        // sympathetic resonance, at once (a strike right after the reset excites them before
        // the next cell), and so does the snare with a pending change.
        let kit_tuning = self.v(Obj::Kit)[kit::TUNE];
        for (i, tom) in self.parts.toms.iter_mut().enumerate() {
            let params = &mut self.parameters[Obj::Tom1 as usize + i];
            params.acoustic_dirty = true;
            toms::configure(tom, params, kit_tuning);
        }
        snare::configure_acoustic(
            &mut self.parts.snare,
            &mut self.parameters[Obj::Snare as usize],
            kit_tuning,
        );
        self.set_models();
        self.follow_outputs(true);
    }

    /// Latches the model every part's parameters select (the clap's are the snare's, all toms'
    /// are tom 1's), as if each had just been struck: after a reset nothing rings, so the next
    /// strike and the sympathetic resonance follow the current selection.
    fn set_models(&mut self) {
        for id in PartId::ALL {
            let mut model = self.model(id.model_block());
            if id == PartId::Clap {
                model = snare::clap_model(model);
            }
            self.parts.get(id).switch().set(model);
        }
    }

    /// The room size the kit bus plays.
    #[cfg(test)]
    pub fn room_size(&self) -> f32 {
        self.bus.size()
    }

    /// Whether every part that no stop fades out feeds the kit bus.
    #[cfg(test)]
    pub fn sends_on(&mut self) -> bool {
        PartId::ALL
            .iter()
            .all(|id| self.parts.get(*id).sends_or_stops())
    }

    /// Whether every object is silent.
    #[cfg(test)]
    pub fn idle(&mut self) -> bool {
        PartId::ALL.iter().all(|id| self.parts.get(*id).idle())
    }

    /// Renders `out[0].len()` frames (stereo, overwriting), cut at the cells of the control
    /// grid ([`crate::grid`]).
    pub fn process(&mut self, out: [&mut [f32]; 2]) {
        let [l, r] = out;
        let frames = l.len().min(r.len());
        let mut at = 0;
        while at < frames {
            let n = (frames - at).min(GRID - self.phase);
            let span = Span::within(self.phase, n);
            self.block(&mut l[at..at + n], &mut r[at..at + n], span);
            self.phase = (self.phase + n) % GRID;
            at += n;
        }
    }

    fn block(&mut self, l: &mut [f32], r: &mut [f32], span: Span) {
        l.fill(0.0);
        r.fill(0.0);
        let kit_values = *self.v(Obj::Kit);
        if span.first() {
            self.bus.set_size(kit_values[kit::ROOM_SIZE]);
        }
        self.render_parts(span, kit_values[kit::RESONANCE]);
        self.mix(l, r, span);
    }

    /// Whether the sympathetic input of the next receiver is worth rendering.
    fn resonates(&self, n: usize, resonance: f32) -> bool {
        resonance > 0.0 && self.resonance_input[..n].iter().any(|x| x.abs() > 1e-7)
    }

    /// Renders every part's models for the frames of `span` into its output, in the order the
    /// sympathetic resonance needs: the kick, then the toms (excited by the kick), then the snare
    /// (excited by both), then the parts that neither send nor receive. While the resonance is
    /// on, an acoustic tom or snare takes its changed parameters for it at a cell's start.
    fn render_parts(&mut self, span: Span, resonance: f32) {
        let n = span.len;
        let kit_tuning = self.v(Obj::Kit)[kit::TUNE];
        // A part that stops sends no sympathetic excitation: what it would excite outlived it.
        let kick_sends = !self.parts.kick.stopping();
        self.parts.kick.render_with_fm(
            span,
            trim::KICK,
            |ac, out| ac.render(&[], out, span),
            |an, out| an.render(out, span),
            |fm, out| fm.render(out, span),
        );

        // Kick → toms. Only an acoustic receiver takes new excitation: its latched model and its
        // parameter are acoustic. An acoustic tail that fades after a switch rings out without
        // input.
        let kick = &self.parts.kick.output.buffers[ModelKind::Acoustic.index()];
        if kick_sends {
            for i in 0..n {
                self.resonance_input[i] = kick[i] * resonance * SYM_TOMS;
                self.snare_excitation[i] = kick[i];
            }
        } else {
            self.resonance_input[..n].fill(0.0);
            self.snare_excitation[..n].fill(0.0);
        }
        let toms_acoustic = self.model(Obj::Tom1) == ModelKind::Acoustic;
        let toms_take = self.resonates(n, resonance) && toms_acoustic;
        if span.first() && resonance > 0.0 && toms_acoustic {
            for (i, tom) in self.parts.toms.iter_mut().enumerate() {
                let params = &mut self.parameters[Obj::Tom1 as usize + i];
                toms::configure(tom, params, kit_tuning);
            }
        }
        for tom in &mut self.parts.toms {
            let input: &[f32] = if toms_take && tom.switch.model == ModelKind::Acoustic {
                &self.resonance_input[..n]
            } else {
                &[]
            };
            let sends = !tom.stopping();
            tom.render_with_fm(
                span,
                trim::TOM,
                |ac, out| ac.render(input, out, span),
                |an, out| an.render(out, span),
                |fm, out| fm.render(out, span),
            );
            if sends {
                for i in 0..n {
                    self.snare_excitation[i] += tom.output.buffers[ModelKind::Acoustic.index()][i];
                }
            }
        }

        // Kick and toms → snare head and wires.
        for i in 0..n {
            self.resonance_input[i] = self.snare_excitation[i] * resonance * SYM_SNARE;
        }
        let snare_acoustic = self.model(Obj::Snare) == ModelKind::Acoustic
            && self.parts.snare.switch.model == ModelKind::Acoustic;
        let snare_takes = self.resonates(n, resonance) && snare_acoustic;
        if span.first() && resonance > 0.0 && snare_acoustic {
            snare::configure_acoustic(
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
        self.parts.snare.render_with_fm(
            span,
            trim::SNARE,
            |ac, out| ac.render(input, out, span),
            |an, out| an.render(out, span),
            |fm, out| fm.render(out, span),
        );

        self.parts.clap.render(
            span,
            trim::CLAP,
            |ac, out| ac.render(out, span),
            |an, out| an.render(out, span),
        );
        self.parts.crash.render_with_fm(
            span,
            trim::CRASH,
            |ac, out| {
                if let Some(ac) = ac.as_mut() {
                    ac.render(out, span);
                }
            },
            |an, out| an.render(out, span),
            |fm, out| fm.render(out, span),
        );
        self.parts.hats.render_with_fm(
            span,
            trim::HATS,
            |ac, out| ac.render(out),
            |an, out| an.render(out, span),
            |fm, out| fm.render(out, span),
        );
        self.parts.ride.render_with_fm(
            span,
            trim::RIDE,
            |ac, out| ac.render(out),
            |an, out| an.render(out, span),
            |fm, out| fm.render(out, span),
        );
    }

    /// Mixes the parts' outputs: close signals, overheads (acoustic only), room (all models), then the
    /// kit's volume.
    fn mix(&mut self, l: &mut [f32], r: &mut [f32], span: Span) {
        let n = span.len;
        let c = (-1.0 / (0.005 * self.fs)).exp();
        let overheads = self.overheads.cell(c, span);
        let room = self.room.cell(c, span);
        let heard: [f32; 9] = PartId::ALL.map(|id| self.heard(id.position()));
        for (k, id) in PartId::ALL.into_iter().enumerate() {
            let part = self.parts.get(id);
            let sends = part.sends();
            let out = part.output();
            let (g0, g1) = out.gain.cell(c, span);
            let (p0, p1) = out.pan.cell(c, span);
            self.bus.place(k, heard[k], span);
            let silent = out
                .buffers
                .iter()
                .flat_map(|buffer| &buffer[..n])
                .all(|v| *v == 0.0);
            if silent {
                continue;
            }
            let [a0, b0] = pan_gains(p0);
            let [a1, b1] = pan_gains(p1);
            let mut peak = 0.0_f32;
            for i in 0..n {
                let t = ramp_at(span, i);
                let g = g0 + (g1 - g0) * t;
                let x = out.buffers.iter().map(|buffer| buffer[i]).sum::<f32>() * g;
                if self.activity.observed {
                    peak = peak.max(x.abs());
                }
                l[i] += x * (a0 + (a1 - a0) * t);
                r[i] += x * (b0 + (b1 - b0) * t);
                if sends {
                    self.bus.room_in[i] += x;
                }
                out.buffers[ModelKind::Acoustic.index()][i] *= g;
            }
            if self.activity.observed {
                self.activity.peak(k, peak);
            }
            if sends {
                self.bus.overheads(
                    k,
                    &out.buffers[ModelKind::Acoustic.index()][..n],
                    overheads,
                    span,
                );
            }
        }
        self.bus.finish([l, r], span, room);
        let (v0, v1) = self.volume.cell(c, span);
        let step = 1.0 / GRID as f32;
        for i in 0..n {
            let g = v0 + (v1 - v0) * (span.phase + i) as f32 * step;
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

#[cfg(test)]
mod tests;
