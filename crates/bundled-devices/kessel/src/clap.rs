//! The hand clap (concept §4.11): its own object behind the snare's fourth articulation; it never
//! excites the snare head or its wires.
//!
//! **Acoustic:** an ensemble of up to eight clappers. Each clapper plays the resynthesis of the
//! VCSL solo claps (CC0; partials, noise bands and the recorded attack, [`crate::resynth`]) with
//! its own habitual cavity (a retuning of ±0.3 octave around the ensemble's) and a little
//! variation per hit; onsets spread over the ensemble window; a short room (four early
//! reflections and a diffuse tail that follows the dry energy). One clapper matches the solo
//! recordings; the default ensemble the VCSL group claps (6–9 bursts within 50–80 ms, −40 dB
//! after about 0.2 s).
//!
//! **Analog:** the classic circuit ([`AnalogClap`]).

use crate::circuit::AnalogClap;
use crate::filter::{Biquad, Rng, t60_coef};
use crate::grid::Span;
use crate::modal::MAX_BLOCK;
use crate::resynth::{Controls, Model, Voice};

/// The most clappers.
pub const MAX_HANDS: usize = 8;

#[derive(Clone, Copy, Default)]
struct Hand {
    /// Habitual cavity of this clapper (semitones from the ensemble's).
    base: f32,
    /// Frames until this clapper's clap; negative when it has clapped.
    delay: i64,
    vel: f32,
    gain: f32,
    tune: f32,
}

/// Early reflections and a stochastic diffuse tail.
struct ClapRoom {
    buf: Vec<f32>,
    pos: usize,
    taps: [(usize, f32); 4],
    e: f32,
    a: f32,
    gain: f32,
    tone: Biquad,
    tone2: Biquad,
}

impl ClapRoom {
    fn new(fs: f32) -> Self {
        let k = fs / 48_000.0;
        let taps = [(197, 0.10), (350, 0.08), (571, 0.06), (830, 0.045)]
            .map(|(d, g)| (((d as f32) * k) as usize, g));
        ClapRoom {
            buf: vec![0.0; (900.0 * k) as usize + 2],
            pos: 0,
            taps,
            e: 0.0,
            a: 0.0,
            gain: 0.0,
            tone: Biquad::bandpass(1500.0, 0.5, fs),
            tone2: Biquad::lowpass(3500.0, 0.7, fs),
        }
    }

    fn set(&mut self, t60: f32, gain: f32, fs: f32) {
        self.a = t60_coef(t60, fs).powi(2);
        self.gain = gain;
    }

    #[inline]
    fn run(&mut self, x: f32, rng: &mut Rng) -> f32 {
        let n = self.buf.len();
        self.buf[self.pos] = x;
        let mut y = 0.0;
        for &(d, g) in &self.taps {
            y += self.buf[(self.pos + n - d) % n] * g;
        }
        self.pos = (self.pos + 1) % n;
        self.e = self.e * self.a + x * x * (1.0 - self.a);
        if self.e < 1e-14 {
            self.e = 0.0;
            return y;
        }
        y + self.tone2.run(self.tone.run(rng.bi())) * (self.e * self.gain).sqrt()
    }

    fn reset(&mut self) {
        self.buf.fill(0.0);
        self.pos = 0;
        self.e = 0.0;
        self.tone.reset();
        self.tone2.reset();
    }
}

/// The acoustic clap ensemble.
pub struct ClapEnsemble {
    fs: f32,
    /// Clappers, 1 … 8.
    pub hands: usize,
    /// Onset window (s).
    pub spread: f32,
    /// Cavity 0 … 1, darker to brighter.
    pub cavity: f32,
    active: usize,
    hs: [Hand; MAX_HANDS],
    /// One solo-clap voice per clapper (none if the recordings are missing).
    voices: Vec<Box<Voice>>,
    rng: Rng,
    /// The generator's state at construction: a reset restarts it there.
    rng_start: Rng,
    room: ClapRoom,
    /// The brightness tilt of the last strike (dB per octave).
    bright: f32,
    /// The palms' low thud a group adds (a low-passed copy of the dry claps) and its gain.
    thud: Biquad,
    low: f32,
    /// The ensemble's colour ([`GROUP`]; the tests vary it).
    pub(crate) group: Group,
    dry: [f32; MAX_BLOCK],
    /// Frames of whole cells ([`crate::grid`]) since the output was last above −120 dB.
    quiet: usize,
    /// Whether the current cell's output was above −120 dB so far.
    cell_loud: bool,
    /// Onset of every clapper of the last strike (s), for the tests.
    pub onsets: [f32; MAX_HANDS],
}

/// Cavity 0 … 1 spans ±`CAVITY_ST` semitones around the recorded palm resonance.
const CAVITY_ST: f32 = 6.0;
/// The clappers' habitual cavities spread ±`HAND_ST` semitones (±0.3 octave).
const HAND_ST: f32 = 2.4;
/// How a full ensemble differs from one clapper (scaled by the hands beyond the first): the group
/// claps' centroid lies 0.5–1 kHz above the solo claps' and they hold 10–18 % below 1 kHz
/// against 3–8 % (spike round 5), from flatter, more open hands, the palms' thud and the room.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Group {
    /// Cavity shift (semitones) and brightness tilt (dB per octave).
    pub st: f32,
    pub tilt: f32,
    /// Gain of the thud (the dry claps low-passed at `thud_f`).
    pub low: f32,
    pub thud_f: f32,
    /// The room's diffuse gain for one clapper and what a full ensemble adds.
    pub room_solo: f32,
    pub room_group: f32,
}

pub(crate) const GROUP: Group = Group {
    // Keeps the ensemble's burst count in range with the tuned crossfade.
    st: 7.25,
    tilt: 2.0,
    low: 6.0,
    thud_f: 500.0,
    room_solo: 1.6,
    room_group: 4.0,
};

impl ClapEnsemble {
    #[cfg(test)]
    pub fn new(fs: f32, seed: u32) -> Self {
        Self::with_model(
            fs,
            seed,
            crate::sampler::store().ok().and_then(|s| s.clap.as_ref()),
        )
    }

    fn with_model(fs: f32, seed: u32, model: Option<&'static Model>) -> Self {
        let mut rng = Rng::new(seed);
        let mut hs = [Hand::default(); MAX_HANDS];
        // The first clapper is the solo one; the others' cavities spread evenly around the
        // ensemble's, in a random order.
        let mut order = [0usize; MAX_HANDS - 1];
        for (k, o) in order.iter_mut().enumerate() {
            *o = k;
        }
        for k in (1..order.len()).rev() {
            order.swap(k, (rng.uni() * (k + 1) as f32) as usize % (k + 1));
        }
        for (h, &o) in hs.iter_mut().skip(1).zip(&order) {
            h.base = HAND_ST * (2.0 * o as f32 / (MAX_HANDS - 2) as f32 - 1.0);
        }
        for h in &mut hs {
            h.delay = -1;
        }
        let voices = model
            .map(|m| (0..MAX_HANDS).map(|_| Voice::new(m, fs)).collect())
            .unwrap_or_default();
        ClapEnsemble {
            fs,
            hands: 8,
            spread: 0.065,
            cavity: 0.5,
            active: 0,
            hs,
            voices,
            rng_start: rng,
            rng,
            room: ClapRoom::new(fs),
            bright: 0.0,
            thud: Biquad::lowpass(GROUP.thud_f, 0.7, fs),
            group: GROUP,
            low: 0.0,
            dry: [0.0; MAX_BLOCK],
            quiet: 0,
            cell_loud: false,
            onsets: [0.0; MAX_HANDS],
        }
    }

    /// An ensemble whose recordings did not load (the store failed).
    #[cfg(test)]
    pub fn without_recordings(fs: f32, seed: u32) -> Self {
        let mut c = Self::new(fs, seed);
        c.voices.clear();
        c
    }

    /// A clap at velocity `v`, the cavity shifted by `tune` semitones.
    pub fn strike(&mut self, v: f32, tune: f32) {
        // Without recordings (the store failed) there is no clapper to schedule.
        if self.voices.is_empty() {
            return;
        }
        let v = v.clamp(0.01, 1.0);
        let fs = self.fs;
        let n = self.hands.clamp(1, MAX_HANDS);
        // A clapper still waiting for its onset claps now, so a fast roll keeps every clap.
        let bright = self.bright;
        for (h, voice) in self.hs.iter_mut().zip(&mut self.voices).take(self.active) {
            if h.delay >= 0 {
                voice.strike(h.vel, h.gain, controls(h.tune, bright));
                h.delay = -1;
            }
        }
        self.active = self.active.max(n);
        let group = (n - 1) as f32 / (MAX_HANDS - 1) as f32;
        let g = self.group;
        let centre = (self.cavity - 0.5) * 2.0 * CAVITY_ST + g.st * group + tune;
        self.bright = g.tilt * group;
        self.low = g.low * group;
        self.thud.retune(Biquad::lowpass(g.thud_f, 0.7, fs));
        self.room
            .set(0.2 + 0.12 * group, g.room_solo + g.room_group * group, fs);
        for i in 0..n {
            let r1 = self.rng.uni();
            let r2 = self.rng.gauss();
            let r3 = self.rng.uni();
            let h = &mut self.hs[i];
            // Each clap varies its cavity a little (±4 %, 0.7 semitones).
            h.tune = centre + h.base + 0.7 * r2;
            // The other hands follow over the window, one per slot of it, at random within it.
            let onset = if i == 0 {
                0.0
            } else {
                self.spread * ((i - 1) as f32 + r1) / (n - 1) as f32
            };
            self.onsets[i] = onset;
            h.delay = (onset * fs) as i64;
            h.vel = v * (0.75 + 0.25 * r3);
            h.gain = 1.0 / (n as f32).sqrt();
        }
        self.quiet = 0;
    }

    /// Adds the frames of `span` (`out.len()`, at most [`MAX_BLOCK`]) to `out`. It falls silent
    /// (and is cleared) only at a cell's end.
    pub fn render(&mut self, out: &mut [f32], span: Span) {
        if self.active == 0 {
            return;
        }
        let n = out.len().min(MAX_BLOCK);
        let out = &mut out[..n];
        self.dry[..n].fill(0.0);
        for k in 0..self.active.min(self.voices.len()) {
            let h = self.hs[k];
            let c = controls(h.tune, self.bright);
            let voice = &mut self.voices[k];
            if h.delay >= 0 && (h.delay as usize) < n {
                let d = h.delay as usize;
                let (head, tail) = span.split(d);
                voice.render(&mut self.dry[..d], head);
                voice.strike(h.vel, h.gain, c);
                voice.render(&mut self.dry[d..n], tail);
                self.hs[k].delay = -1;
            } else {
                if h.delay >= 0 {
                    self.hs[k].delay -= n as i64;
                }
                voice.render(&mut self.dry[..n], span);
            }
        }
        let mut loud = false;
        for (o, &d) in out.iter_mut().zip(&self.dry[..n]) {
            let s = d + self.thud.run(d) * self.low;
            let y = s + self.room.run(s, &mut self.rng);
            loud |= y.abs() > 1e-6;
            *o += y;
        }
        self.cell_loud |= loud;
        if span.last {
            self.quiet = if self.cell_loud {
                0
            } else {
                self.quiet + span.phase + span.len
            };
            self.cell_loud = false;
            if self.idle() {
                self.clear();
            }
        }
    }

    /// Back to silence: every clapper, voice, the thud and the room. The idle path and a reset
    /// share it, so neither keeps state the other clears.
    fn clear(&mut self) {
        self.active = 0;
        self.quiet = 0;
        self.cell_loud = false;
        self.room.reset();
        self.thud.reset();
        for h in &mut self.hs {
            h.delay = -1;
        }
        for v in &mut self.voices {
            v.reset();
        }
    }

    pub fn idle(&self) -> bool {
        self.active == 0
            || (self.hs.iter().take(self.active).all(|h| h.delay < 0)
                && self.voices.iter().all(|v| v.idle())
                && (self.room.e < 1e-12 || self.quiet as f32 > 0.1 * self.fs))
    }

    pub fn reset(&mut self) {
        self.clear();
        self.rng = self.rng_start;
    }
}

/// A clapper's voice controls.
fn controls(tune: f32, bright: f32) -> Controls {
    Controls {
        tune,
        bright,
        ..Controls::default()
    }
}

/// The clap object: both models.
pub struct Clap {
    pub acoustic: ClapEnsemble,
    pub analog: AnalogClap,
}

impl Clap {
    pub fn new(fs: f32, model: Option<&'static Model>) -> Self {
        Clap {
            acoustic: ClapEnsemble::with_model(fs, 577, model),
            analog: AnalogClap::new(fs, 71),
        }
    }
}
