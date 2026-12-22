//! Pick. A course owns one or two physical strings. Notes at the same
//! sample are collected before the fretboard assigns a chord.
#![forbid(unsafe_code)]
mod body;
mod builds;
mod device;
mod dsp;
mod electric;
mod excite;
pub mod fretboard;
mod guitar;
mod motion;
mod noises;
mod rate;
mod string;
mod sympathetic;
#[cfg(test)]
mod tests;

pub use device::{NAME, SPEC, group_params};
use device::{Params, Wire as W};
use dsp::{FS, TAU, undb};
use fretboard::*;
use guitar::Guitar;
use komponist_device_core::Dsp;
use komponist_device_core::dsp::instrument_output;
use komponist_processor::SampleTap;
use std::sync::Arc;

impl Params {
    fn defaults() -> Self {
        let mut p = Self([0.; 256]);
        for (i, param) in SPEC.params().iter().enumerate() {
            p.0[device::wire(i).unwrap() as usize] = param.default as f32;
        }
        p
    }
    fn slot(&self) -> usize {
        match self[W::Model] as usize {
            1 => 3,
            2 => 4,
            _ => self[W::Build] as usize,
        }
    }
    fn scale(&self) -> f32 {
        self.neck().scale_mm()
    }
    fn neck(&self) -> Neck {
        use Tuning::*;
        Neck::new(
            [
                Build::Classical,
                Build::Steel,
                Build::Twelve,
                Build::Electric,
                Build::Bass {
                    five: self[W::BassBuild] > 0.,
                },
            ][self.slot()],
            [Standard, DropD, Dadgad, OpenG, OpenD, HalfDown][self[W::StringTuning] as usize],
            if self[W::CapoOn] > 0. {
                self[W::Capo] as u8
            } else {
                0
            },
        )
    }
    fn articulation(&self) -> Articulation {
        use Articulation::*;
        [Normal, PalmMute, Harmonic, Dead, Slide][self[W::Articulation] as usize]
    }
    fn configure(&self, b: &mut Board) {
        let s = &mut b.settings;
        s.open_strings = self[W::OpenStrings] > 0.;
        s.position = (self[W::Position] > 0.).then_some(self[W::Position] as u8);
        s.variation = (127. * self[W::Variation]) as u8;
        s.legato = [Legato::Off, Legato::Hammer, Legato::Slide][self[W::Legato] as usize];
        s.slide_us = (1000. * self[W::SlideTime]) as u32;
        s.strum = (self[W::Strum] > 0.).then(|| Strum {
            window_ms: self[W::Window] as u8,
            duration_ms: self[W::StrumTime] as u8,
            muted: (self[W::Muted] * 127.) as u8,
            grid: if self[W::Grid] == 0. {
                Grid::Eighth
            } else {
                Grid::Sixteenth
            },
            direction: [Direction::Auto, Direction::Down, Direction::Up]
                [self[W::Direction] as usize],
        });
    }
}
#[derive(Clone, Copy)]
struct Address {
    key: u8,
    id: Option<u32>,
    channel: Option<u8>,
}
struct Engine {
    p: Params,
    board: Board,
    guitars: [Guitar; 5],
    active: usize,
    fade: u32,
    frame: u64,
    wheel: f32,
    bend: f32,
    phase: f32,
    level: f32,
    target: f32,
}
impl Engine {
    fn now(&self) -> u64 {
        self.frame * 1000 / 48
    }
    // Keep the outgoing bodies alive during the 20 ms fade. A second
    // change starts at the instantaneous gains, even inside another fade.
    fn select(&mut self, reset: bool) {
        let p = &self.p;
        let neck = p.neck();
        let next = p.slot();
        if reset {
            self.frame = 0;
            self.fade = 0;
            self.wheel = 0.;
            self.bend = 0.;
            self.phase = 0.;
            for (i, g) in self.guitars.iter_mut().enumerate() {
                g.reset();
                g.gain = if i == next { 1. } else { 0. };
            }
            self.level = self.target;
        } else if next != self.active && self.frame != 0 {
            self.fade = 960;
        } else {
            self.guitars[next].reset();
            if self.frame == 0 {
                self.guitars[self.active].gain = 0.;
                self.guitars[next].gain = 1.;
            }
        }
        self.active = next;
        self.guitars[next].tune(neck, p);
        self.board = Board::new(neck, 614);
        p.configure(&mut self.board);
        self.board.settings.articulation = p.articulation();
        self.board.let_ring(self.now(), p[W::LetRing] > 0., |_| {});
    }
    fn tick(&mut self, deadline: &mut Option<u64>) -> [f32; 2] {
        let now = self.now();
        let p = &self.p;
        if deadline.is_some_and(|t| t <= now) {
            let guitar = &mut self.guitars[self.active];
            self.board.advance(now, |t| guitar.event(t, p));
            *deadline = self.board.deadline();
        }
        self.phase = (self.phase + p[W::VibratoRate] / FS).fract();
        let vib = if self.board.vibrato() == 0. {
            0.
        } else {
            (TAU * self.phase).sin()
        };
        let vibrato = 18.
            * self.board.vibrato()
            * if self.active == 0 {
                vib
            } else {
                0.5 + 0.5 * vib
            };
        let target = bend_cents(self.board.build(), self.wheel, p[W::BendRange] as u8);
        self.bend += (target - self.bend) / 144.;
        let pitch = if self.bend == 0. && vibrato == 0. {
            1.
        } else {
            (-(self.bend + vibrato) / 1200.).exp2()
        };
        let out = if self.fade == 0 {
            self.guitars[self.active].tick(p, pitch, self.frame)
        } else {
            let mut out = [0.; 2];
            for (i, g) in self.guitars.iter_mut().enumerate() {
                let target = if i == self.active { 1. } else { 0. };
                g.gain += (target - g.gain) / self.fade as f32;
                if self.fade == 1 && i != self.active {
                    g.reset();
                }
                if g.gain > 0. {
                    let [l, r] = g.tick(p, pitch, self.frame);
                    out[0] += l * g.gain;
                    out[1] += r * g.gain;
                }
            }
            self.fade -= 1;
            out
        };
        self.frame += 1;
        self.level += 0.004 * (self.target - self.level);
        if out[0] == out[1] {
            [(out[0] * 28. * self.level).tanh(); 2]
        } else {
            out.map(|x| (x * 28. * self.level).tanh())
        }
    }
}
struct Pick {
    engine: Engine,
    rate: rate::Rate,
    sr: f32,
    tempo: f64,
    beats: Option<f64>,
    tap: Arc<SampleTap>,
    // Six sounding, six scheduled, six incoming. Slot indices are note IDs.
    addresses: [Option<Address>; 18],
    notes: [Note; 6],
    len: usize,
}
pub fn dsp() -> Box<dyn Dsp> {
    Box::new(Pick::new())
}
impl Pick {
    fn new() -> Self {
        let p = Params::defaults();
        let mut s = Self {
            engine: Engine {
                board: Board::new(p.neck(), 614),
                guitars: std::array::from_fn(Guitar::new),
                active: 0,
                fade: 0,
                frame: 0,
                wheel: 0.,
                bend: 0.,
                phase: 0.,
                level: 0.,
                target: undb(p[W::Volume]),
                p,
            },
            rate: rate::Rate::default(),
            sr: FS,
            tempo: 120.,
            beats: None,
            tap: Arc::new(SampleTap::new(32)),
            addresses: [None; 18],
            notes: [Note::default(); 6],
            len: 0,
        };
        s.reset();
        s
    }
    fn flush(&mut self) {
        if self.len == 0 {
            return;
        }
        let e = &mut self.engine;
        let g = &mut e.guitars[e.active];
        e.board.play(
            e.frame * 1000 / 48,
            self.beats,
            &self.notes[..self.len],
            |t| g.event(t, &e.p),
        );
        self.len = 0;
    }
    fn end(&mut self, key: Option<u8>, id: Option<u32>, channel: Option<u8>, kill: bool) {
        self.flush();
        let e = &mut self.engine;
        let now = e.now();
        let g = &mut e.guitars[e.active];
        for (i, slot) in self.addresses.iter_mut().enumerate() {
            let Some(a) = *slot else { continue };
            if key.is_some_and(|k| k != a.key)
                || id.is_some() && id != a.id
                || channel.is_some() && channel != a.channel
            {
                continue;
            }
            if kill {
                if let Some(c) = e.board.choke(i as u32) {
                    g.motion.frets[c] = -1.;
                    for s in g.strings[c..].iter_mut().step_by(6) {
                        s.make_passive(&e.p);
                    }
                }
                *slot = None;
            } else {
                e.board.release(now, i as u32, |t| g.event(t, &e.p));
            }
        }
    }
}
impl Dsp for Pick {
    fn tap(&self) -> Option<Arc<SampleTap>> {
        Some(self.tap.clone())
    }
    fn activate(&mut self, sr: f32) {
        self.sr = sr;
        self.rate.configure(sr);
        self.beats = None;
        self.reset();
    }
    fn latency(&self) -> u32 {
        self.rate.latency()
    }
    fn reset(&mut self) {
        self.engine.select(true);
        self.addresses.fill(None);
        self.len = 0;
        self.rate.reset();
    }
    fn is_instrument(&self) -> bool {
        true
    }
    fn set_tempo(&mut self, bpm: f64) {
        self.tempo = bpm;
    }
    fn set_transport(&mut self, beats: Option<f64>) {
        self.beats = beats;
    }
    fn set_param(&mut self, index: usize, value: f64) {
        let Some(w) = device::wire(index) else { return };
        if !value.is_finite() {
            return;
        }
        let (lo, hi) = SPEC.params()[index].range();
        let v = value.clamp(lo, hi) as f32;
        let e = &mut self.engine;
        let previous = e.p[w];
        if previous == v {
            return;
        }
        e.p.0[w as usize] = v;
        match w {
            W::Tuning => {
                for guitar in &mut e.guitars {
                    for string in &mut guitar.strings {
                        string.retune(previous / v);
                    }
                }
            }
            W::Volume => e.target = undb(v),
            W::Build if e.active >= 3 => (),
            W::BassBuild | W::Winding if e.active != 4 => (),
            W::Capo | W::CapoOn if e.active == 4 => (),
            W::Capo if e.p[W::CapoOn] == 0. => (),
            W::Model
            | W::BassBuild
            | W::Winding
            | W::Build
            | W::StringTuning
            | W::Capo
            | W::CapoOn => {
                self.len = 0;
                self.addresses.fill(None);
                e.select(false);
            }
            W::Articulation => e.board.settings.articulation = e.p.articulation(),
            W::LetRing => {
                let now = e.now();
                let g = &mut e.guitars[e.active];
                e.board.let_ring(now, v > 0., |t| g.event(t, &e.p));
            }
            _ if w as usize >= 192 => e.guitars[e.active].configure(&e.p, w),
            _ => e.p.configure(&mut e.board),
        }
    }
    fn note_on(&mut self, key: u8, v: u8) {
        self.note_on_with_id(key, v, None, None);
    }
    fn note_on_with_id(&mut self, key: u8, v: u8, id: Option<u32>, channel: Option<u8>) {
        if v == 0 {
            return self.note_off_with_id(key, id, channel);
        }
        if let Some(art) = Articulation::from_key(key) {
            self.engine.board.settings.articulation = art;
            return;
        }
        if self.len == 6 || !self.engine.p.neck().range().contains(&key) {
            return;
        }
        let Some(i) = (0..self.addresses.len()).find(|&i| {
            !self.engine.board.contains(i as u32)
                && !self.notes[..self.len].iter().any(|n| n.id == i as u32)
        }) else {
            return;
        };
        self.addresses[i] = Some(Address { key, id, channel });
        self.notes[self.len] = Note {
            id: i as u32,
            key,
            velocity: v.min(127),
        };
        self.len += 1;
    }
    fn note_off(&mut self, key: u8) {
        self.end(Some(key), None, None, false);
    }
    fn note_off_with_id(&mut self, key: u8, id: Option<u32>, channel: Option<u8>) {
        self.end(Some(key), id, channel, false);
    }
    fn release_note_gates(&mut self, key: Option<u8>, id: Option<u32>, channel: Option<u8>) {
        self.end(key, id, channel, false);
    }
    fn choke_note(&mut self, key: Option<u8>, id: Option<u32>, channel: Option<u8>) {
        if key.is_none() && id.is_none() && channel.is_none() {
            self.reset();
        } else {
            self.end(key, id, channel, true);
        }
    }
    fn all_notes_off(&mut self) {
        self.reset();
    }
    fn pitch_bend(&mut self, v: f32) {
        if v.is_finite() {
            self.engine.wheel = v.clamp(-1., 1.);
            if v < 0. {
                self.engine.bend = bend_cents(
                    self.engine.board.build(),
                    v,
                    self.engine.p[W::BendRange] as u8,
                );
            }
        }
    }
    fn mod_wheel(&mut self, v: f32) {
        self.controller(0, 1, (v * 127.).round() as u8);
    }
    fn controller(&mut self, _channel: u8, cc: u8, value: u8) {
        if matches!(cc, 120 | 123) {
            self.reset();
            return;
        }
        let e = &mut self.engine;
        let now = e.now();
        let g = &mut e.guitars[e.active];
        e.board.controller(now, cc, value, |t| g.event(t, &e.p));
    }
    fn process(&mut self, _: [&[f32]; 2], output: [&mut [f32]; 2]) {
        self.flush();
        let [l, r] = output;
        if let Some(b) = &mut self.beats {
            *b += l.len() as f64 * self.tempo / (60. * self.sr as f64);
        }
        let e = &mut self.engine;
        // Only advance can change the pending strum within this block.
        let mut deadline = e.board.deadline();
        for (left, right) in l.iter_mut().zip(r) {
            [*left, *right] = self
                .rate
                .next(|| e.tick(&mut deadline))
                .map(|x| instrument_output(x, 2.0));
        }
        let g = &e.guitars[e.active];
        self.tap.push(&g.motion.frame(&g.strings, e.now()));
    }
}
