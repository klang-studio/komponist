//! The player of the acoustic hi-hat and ride (RT, never allocating).

use super::store::{Store, store};
use super::{PHASES, SOURCE_RATE, Set, TABLES, TAPS};
use crate::filter::undb;

/// At most this many recordings sound at once per cymbal; a further one replaces the quietest.
const PLAYS: usize = 12;
/// Velocity layers a set records at most ([`Set::files`]: four each).
const LAYERS: usize = 4;
/// The extra decay fade starts after this time (s).
const FADE_START: f32 = 0.05;
/// T60 of the closing hi-hat (s): 40 dB within 50 ms.
pub const HAT_CHOKE_T60: f32 = 0.075;

#[derive(Clone, Copy)]
struct Play {
    on: bool,
    set: Set,
    layer: u8,
    take: u8,
    table: u8,
    pos: f64,
    step: f64,
    gain: f32,
    fade: f32,
    fade_mul: f32,
    choke_mul: f32,
    age: u32,
    lp: f32,
    bright: f32,
}

impl Play {
    const OFF: Play = Play {
        on: false,
        set: Set::Bow,
        layer: 0,
        take: 0,
        table: 0,
        pos: 0.0,
        step: 1.0,
        gain: 0.0,
        fade: 0.0,
        fade_mul: 1.0,
        choke_mul: 1.0,
        age: 0,
        lp: 0.0,
        bright: 0.0,
    };
}

/// The settings a strike latches.
#[derive(Clone, Copy, Debug)]
pub struct Controls {
    /// Semitones.
    pub tune: f32,
    /// Decay factor (≤ 1 shortens).
    pub decay: f32,
    /// Shelf amount −1 … 1.
    pub bright: f32,
}

impl Default for Controls {
    fn default() -> Self {
        Controls {
            tune: 0.0,
            decay: 1.0,
            bright: 0.0,
        }
    }
}

/// One recorded cymbal: plays the store's recordings, never allocating.
pub struct Cymbal {
    store: Option<&'static Store>,
    fs: f32,
    plays: [Play; PLAYS],
    /// The next round robin of every set's velocity layers.
    turn: [[u8; LAYERS]; 10],
    lp_a: f32,
}

impl Cymbal {
    /// A cymbal at rate `fs`; loads the store on first use (non-RT). Silent if it is missing.
    pub fn new(fs: f32) -> Self {
        Cymbal {
            store: store().ok(),
            fs,
            plays: [Play::OFF; PLAYS],
            turn: [[0; LAYERS]; 10],
            lp_a: (-2.0 * std::f32::consts::PI * 2000.0 / fs).exp(),
        }
    }

    /// Starts recording `set` at velocity `v` (0 … 1) with an extra `gain`.
    pub fn play(&mut self, set: Set, v: f32, gain: f32, c: Controls) {
        let Some(store) = self.store else {
            return;
        };
        if v <= 0.0 || gain <= 0.0 {
            return;
        }
        let s = store.set(set);
        let (layer, g) = s.pick(v);
        let takes = s.layers[layer].takes.len() as u8;
        debug_assert!(layer < LAYERS, "{set:?} has more than {LAYERS} layers");
        let turn = &mut self.turn[set as usize][layer.min(LAYERS - 1)];
        let take = *turn % takes;
        *turn = turn.wrapping_add(1);
        let step = SOURCE_RATE / self.fs * 2f32.powf(c.tune / 12.0);
        let table = ((step.max(1.0).log2() * 4.0).ceil() as usize).min(TABLES - 1) as u8;
        let rate = s.layers[layer].rate;
        let extra = if c.decay < 1.0 {
            rate * (1.0 / c.decay.max(0.05) - 1.0)
        } else {
            0.0
        };
        let slot = match self.plays.iter().position(|p| !p.on) {
            Some(i) => i,
            None => {
                let mut q = 0;
                for i in 1..PLAYS {
                    let (a, b) = (&self.plays[i], &self.plays[q]);
                    if a.gain * a.fade < b.gain * b.fade {
                        q = i;
                    }
                }
                q
            }
        };
        self.plays[slot] = Play {
            on: true,
            set,
            layer: layer as u8,
            take,
            table,
            pos: 0.0,
            step: f64::from(step),
            gain: g * gain,
            fade: 1.0,
            fade_mul: undb(-extra / self.fs),
            choke_mul: 1.0,
            age: 0,
            lp: 0.0,
            bright: c.bright,
        };
    }

    /// Chokes the sounding recordings that `which` selects with a ramp of `t60` seconds.
    pub fn choke(&mut self, which: fn(Set) -> bool, t60: f32) {
        let mul = undb(-60.0 / (t60 * self.fs));
        for p in self.plays.iter_mut().filter(|p| p.on && which(p.set)) {
            p.choke_mul = p.choke_mul.min(mul);
        }
    }

    /// Adds the cymbal to `out`.
    pub fn render(&mut self, out: &mut [f32]) {
        let Some(store) = self.store else {
            return;
        };
        let half = TAPS / 2 - 1;
        let fade_start = (FADE_START * self.fs) as u32;
        let lp_a = self.lp_a;
        for p in self.plays.iter_mut().filter(|p| p.on) {
            let x = &store.set(p.set).layers[p.layer as usize].takes[p.take as usize];
            let table = &store.tables[p.table as usize];
            for o in out.iter_mut() {
                let i = p.pos as usize;
                if i >= x.len() + half || p.fade < 1e-5 {
                    p.on = false;
                    break;
                }
                let ph = ((p.pos - i as f64) * PHASES as f64) as usize;
                let tb = &table[ph * TAPS..ph * TAPS + TAPS];
                let mut s = 0.0f32;
                if i >= half && i + TAPS - half <= x.len() {
                    let w = &x[i - half..i - half + TAPS];
                    for (a, b) in w.iter().zip(tb) {
                        s += f32::from(*a) * b;
                    }
                } else {
                    for (k, b) in tb.iter().enumerate() {
                        let j = (i + k).wrapping_sub(half);
                        if let Some(a) = x.get(j) {
                            s += f32::from(*a) * b;
                        }
                    }
                }
                s *= 1.0 / 32768.0;
                p.lp = s + lp_a * (p.lp - s);
                let y = s + p.bright * (s - p.lp);
                *o += y * p.gain * p.fade;
                if p.age > fade_start {
                    p.fade *= p.fade_mul;
                }
                p.fade *= p.choke_mul;
                p.age = p.age.saturating_add(1);
                p.pos += p.step;
            }
        }
    }

    /// A closed hi-hat: `pressure` 0 loose … 0.5 closed … 1 tight, `shoulder` 0 tip … 1
    /// shoulder (of the closed part). Chokes the open recordings.
    pub fn hat_closed(&mut self, v: f32, pressure: f32, shoulder: f32, gain: f32, c: Controls) {
        self.choke(Set::opened, HAT_CHOKE_T60);
        let p = pressure.clamp(0.0, 1.0);
        let (other, w) = if p < 0.5 {
            (Set::Loose, 1.0 - 2.0 * p)
        } else {
            (Set::Tight, 2.0 * p - 1.0)
        };
        let closed = (1.0 - w).sqrt();
        let s = shoulder.clamp(0.0, 1.0);
        self.play(Set::ClosedTip, v, gain * closed * (1.0 - s).sqrt(), c);
        self.play(Set::ClosedShank, v, gain * closed * s.sqrt(), c);
        self.play(other, v, gain * w.sqrt(), c);
    }

    /// An open hi-hat: `opening` 0 loose … 1 fully open, an equal-power crossfade between the
    /// two nearest recorded openings.
    pub fn hat_open(&mut self, v: f32, opening: f32, gain: f32, c: Controls) {
        const STEPS: [Set; 4] = [Set::Loose, Set::Quarter, Set::Half, Set::Open];
        let x = opening.clamp(0.0, 1.0) * 3.0;
        let i = (x as usize).min(2);
        let w = x - i as f32;
        self.play(STEPS[i], v, gain * (1.0 - w).sqrt(), c);
        self.play(STEPS[i + 1], v, gain * w.sqrt(), c);
    }

    /// The pedal's chick. Chokes the open recordings.
    pub fn hat_pedal(&mut self, v: f32, gain: f32, c: Controls) {
        self.choke(Set::opened, HAT_CHOKE_T60);
        self.play(Set::Pedal, v, gain, c);
    }

    pub fn idle(&self) -> bool {
        self.plays.iter().all(|p| !p.on)
    }

    pub fn reset(&mut self) {
        self.plays = [Play::OFF; PLAYS];
        self.turn = [[0; LAYERS]; 10];
    }

    /// The (layer, take) of the plays started since the last render.
    #[cfg(test)]
    pub fn started(&self) -> Vec<(u8, u8)> {
        self.plays
            .iter()
            .filter(|p| p.on && p.age == 0)
            .map(|p| (p.layer, p.take))
            .collect()
    }

    /// Whether the recordings are there.
    #[cfg(test)]
    pub fn loaded(&self) -> bool {
        self.store.is_some()
    }
}
