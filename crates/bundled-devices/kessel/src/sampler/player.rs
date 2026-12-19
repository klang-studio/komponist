//! The player of the acoustic hi-hat and ride (RT, never allocating).

use super::store::{Store, Take, store};
use super::{PHASES, SOURCE_RATE, Set, TABLES, TAPS};
use crate::filter::undb;

/// Playback slots per cymbal, excluding tails already fading out.
const PLAYS: usize = 12;
/// Enough extra tails to move all three recordings in one closed hi-hat strike.
const RELEASES: usize = 3;
/// Fade time of a displaced recording (s).
const RELEASE_TIME: f32 = 0.005;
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
    release_left: u32,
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
        release_left: 0,
    };

    fn recording<'a>(&self, store: &'a Store) -> &'a Take {
        &store.set(self.set).layers[self.layer as usize].takes[self.take as usize]
    }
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
    releases: [Play; RELEASES],
    release_frames: u32,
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
            releases: [Play::OFF; RELEASES],
            release_frames: (RELEASE_TIME * fs).round().max(2.0) as u32,
            turn: [[0; LAYERS]; 10],
            lp_a: (-2.0 * std::f32::consts::PI * 2000.0 / fs).exp(),
        }
    }

    /// Starts recording `set` at velocity `v` (0 … 1) with an extra `gain`.
    pub fn play(&mut self, set: Set, v: f32, gain: f32, c: Controls) {
        self.play_layers(&[(set, gain)], v, c);
    }

    fn play_layers(&mut self, layers: &[(Set, f32)], v: f32, c: Controls) {
        let Some(store) = self.store else {
            return;
        };
        if v <= 0.0 {
            return;
        }
        let mut started = [false; PLAYS];
        for &(set, gain) in layers {
            if gain > 0.0 {
                let Some(slot) = self.next_slot(store, &started) else {
                    break;
                };
                self.start(slot, store, set, v, gain, c);
                started[slot] = true;
            }
        }
    }

    fn start(&mut self, slot: usize, store: &Store, set: Set, v: f32, gain: f32, c: Controls) {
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
            release_left: 0,
        };
    }

    fn next_slot(&mut self, store: &Store, started: &[bool; PLAYS]) -> Option<usize> {
        if let Some(slot) = self.plays.iter().position(|p| !p.on) {
            return Some(slot);
        }
        // Keep all ringing tails intact when the fade reserve is itself full.
        let release = self.releases.iter_mut().find(|p| !p.on)?;
        let level = |p: &Play| p.recording(store).level_at(p.pos as usize) * p.gain * p.fade;
        let (slot, _) = self
            .plays
            .iter()
            .enumerate()
            // The component recordings of one strike must not displace one another.
            .filter(|(i, _)| !started[*i])
            .map(|(i, p)| (i, level(p)))
            .min_by(|(_, a), (_, b)| a.total_cmp(b))?;
        *release = self.plays[slot];
        release.release_left = self.release_frames;
        Some(slot)
    }

    /// Chokes the sounding recordings that `which` selects with a ramp of `t60` seconds.
    pub fn choke(&mut self, which: fn(Set) -> bool, t60: f32) {
        let mul = undb(-60.0 / (t60 * self.fs));
        for p in self
            .plays
            .iter_mut()
            .chain(&mut self.releases)
            .filter(|p| p.on && which(p.set))
        {
            p.choke_mul = p.choke_mul.min(mul);
        }
    }

    /// Adds the cymbal to `out`.
    pub fn render(&mut self, out: &mut [f32]) {
        let Some(store) = self.store else {
            return;
        };
        let fade_start = (FADE_START * self.fs) as u32;
        let lp_a = self.lp_a;
        let release_steps = (self.release_frames - 1) as f32;
        Self::render_plays::<false>(&mut self.plays, out, store, fade_start, lp_a, release_steps);
        Self::render_plays::<true>(
            &mut self.releases,
            out,
            store,
            fade_start,
            lp_a,
            release_steps,
        );
    }

    fn render_plays<const RELEASING: bool>(
        plays: &mut [Play],
        out: &mut [f32],
        store: &Store,
        fade_start: u32,
        lp_a: f32,
        release_steps: f32,
    ) {
        let half = TAPS / 2 - 1;
        for p in plays.iter_mut().filter(|p| p.on) {
            let x = &p.recording(store).samples;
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
                let sample = y * p.gain * p.fade;
                if RELEASING {
                    p.release_left -= 1;
                    *o += sample * (p.release_left as f32 / release_steps);
                    if p.release_left == 0 {
                        p.on = false;
                        break;
                    }
                } else {
                    *o += sample;
                }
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
        self.play_layers(
            &[
                (Set::ClosedTip, gain * closed * (1.0 - s).sqrt()),
                (Set::ClosedShank, gain * closed * s.sqrt()),
                (other, gain * w.sqrt()),
            ],
            v,
            c,
        );
    }

    /// An open hi-hat: `opening` 0 loose … 1 fully open, an equal-power crossfade between the
    /// two nearest recorded openings.
    pub fn hat_open(&mut self, v: f32, opening: f32, gain: f32, c: Controls) {
        const STEPS: [Set; 4] = [Set::Loose, Set::Quarter, Set::Half, Set::Open];
        let x = opening.clamp(0.0, 1.0) * 3.0;
        let i = (x as usize).min(2);
        let w = x - i as f32;
        self.play_layers(
            &[
                (STEPS[i], gain * (1.0 - w).sqrt()),
                (STEPS[i + 1], gain * w.sqrt()),
            ],
            v,
            c,
        );
    }

    /// The pedal's chick. Chokes the open recordings.
    pub fn hat_pedal(&mut self, v: f32, gain: f32, c: Controls) {
        self.choke(Set::opened, HAT_CHOKE_T60);
        self.play(Set::Pedal, v, gain, c);
    }

    pub fn idle(&self) -> bool {
        self.plays.iter().chain(&self.releases).all(|p| !p.on)
    }

    pub fn reset(&mut self) {
        self.plays = [Play::OFF; PLAYS];
        self.releases = [Play::OFF; RELEASES];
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

#[cfg(test)]
mod tests {
    use super::*;
    use assert_no_alloc::assert_no_alloc;
    use komponist_device_core::testing::RATE;

    #[test]
    fn full_ride_fades_the_quiet_recording_while_the_new_attack_plays() {
        let controls = Controls {
            bright: 0.6,
            ..Controls::default()
        };
        let mut full = Cymbal::new(RATE);
        let mut tail = Cymbal::new(RATE);
        let mut attack = Cymbal::new(RATE);
        assert!(full.loaded());
        let mut lead_in = vec![0.0; (RATE * 0.5) as usize];
        for cymbal in [&mut full, &mut tail] {
            cymbal.play(Set::Bow, 1.0, 1.0, controls);
            cymbal.render(&mut lead_in);
        }
        for _ in 1..PLAYS {
            full.play(Set::Bow, 1.0, 1.0, controls);
        }
        // Put the naturally quiet tail after a fresh hit with the same gain and fade.
        full.plays.swap(0, 1);
        assert!(full.plays.iter().all(|p| p.on));
        assert_eq!(full.plays[0].gain, full.plays[1].gain);
        assert_eq!(full.plays[0].fade, full.plays[1].fade);
        let mut baseline = Cymbal::new(RATE);
        baseline.plays = full.plays;
        let release_frames = full.release_frames as usize;
        let frames = release_frames + 32;
        let mut actual = vec![0.0; frames];
        let mut unchanged = vec![0.0; frames];
        let mut old_tail = vec![0.0; frames];
        let mut new_hit = vec![0.0; frames];

        assert_no_alloc(|| {
            full.play(Set::Bell, 1.0, 1.0, controls);
            full.render(&mut actual);
            baseline.render(&mut unchanged);
            tail.render(&mut old_tail);
            attack.play(Set::Bell, 1.0, 1.0, controls);
            attack.render(&mut new_hit);
        });

        assert_eq!(full.plays[1].set, Set::Bell);
        assert!(full.releases.iter().all(|p| !p.on));
        assert!(new_hit.iter().any(|sample| sample.abs() > 0.01));
        assert!(old_tail.iter().any(|sample| sample.abs() > 0.001));
        for i in 0..frames {
            let removed = i.min(release_frames - 1) as f32 / (release_frames - 1) as f32;
            let expected = unchanged[i] + new_hit[i] - old_tail[i] * removed;
            assert!(
                (actual[i] - expected).abs() < 5e-6,
                "frame {i}: expected {expected}, got {}",
                actual[i]
            );
        }
    }

    #[test]
    fn full_hat_can_fade_three_tails_and_reuses_the_reserve() {
        let mut hat = Cymbal::new(RATE);
        let controls = Controls::default();
        for _ in 0..PLAYS {
            hat.play(Set::Open, 1.0, 1.0, controls);
        }
        assert!(hat.plays.iter().all(|p| p.on));
        assert_no_alloc(|| hat.hat_closed(1.0, 0.25, 0.5, 1.0, controls));
        for set in [Set::ClosedTip, Set::ClosedShank, Set::Loose] {
            assert!(hat.plays.iter().any(|p| p.on && p.set == set));
        }
        assert!(hat.releases.iter().all(|p| p.on && p.set == Set::Open));
        let remaining = hat.release_frames;
        assert_no_alloc(|| hat.hat_pedal(1.0, 1.0, controls));
        assert!(hat.plays.iter().all(|p| p.set != Set::Pedal));
        assert!(
            hat.releases
                .iter()
                .all(|p| p.on && p.release_left == remaining)
        );

        let mut out = vec![0.0; remaining as usize];
        assert_no_alloc(|| {
            hat.render(&mut out);
            hat.hat_pedal(1.0, 1.0, controls);
        });
        assert!(hat.plays.iter().any(|p| p.on && p.set == Set::Pedal));
        assert_eq!(hat.releases.iter().filter(|p| p.on).count(), 1);
        hat.plays.fill(Play::OFF);
        assert!(!hat.idle(), "the fading tail keeps the sampler awake");
        hat.reset();
        assert!(hat.idle());
    }
}
