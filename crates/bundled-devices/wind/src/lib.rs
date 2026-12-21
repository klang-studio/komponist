//! Wind. Continuous woodwind and brass geometry with directly tuned additive voices.
#![forbid(unsafe_code)]
mod bore;
mod breath;
mod device;
pub mod motion;
mod phase;
mod register;
mod room;
mod spectrum;
mod tuning;
mod voice;
mod exciter {
    pub mod jet;
    pub mod lip;
    pub mod reed;
    pub mod tongue;
}
pub use device::{NAME, SPEC, group_params};
use device::{Wire, Wire::*};
use komponist_device_core::Dsp;
use register::{Fingering, Range};
use voice::Voice;

struct Controls([f32; 141]);
impl std::ops::Index<Wire> for Controls {
    type Output = f32;
    fn index(&self, w: Wire) -> &f32 {
        &self.0[w as usize]
    }
}
#[derive(Default, Clone, Copy, PartialEq)]
struct Address {
    id: Option<u32>,
    channel: Option<u8>,
}
impl Address {
    fn matches(self, id: Option<u32>, channel: Option<u8>) -> bool {
        (id.is_none() || self.id == id) && (channel.is_none() || self.channel == channel)
    }
}
pub struct Wind {
    monitor: motion::Monitor,
    p: Controls,
    bank: spectrum::Bank,
    input: breath::Input,
    slots: Box<[Option<Voice>]>,
    keys: [(u8, u8); 128],
    addresses: [Address; 128],
    held: usize,
    serial: u64,
    sr: f32,
    room: room::Reflections,
    previous: Option<f32>,
    volume: f32,
    level: f32,
    smoothing: f32,
    residual: f32,
    map: [Fingering; 128],
}
pub fn dsp() -> Box<dyn Dsp> {
    Box::new(Wind::default())
}
fn output_smoothing(sr: f32) -> f32 {
    1. - komponist_device_core::dsp::smooth_coeff(0.005, 1, sr)
}

impl Default for Wind {
    fn default() -> Self {
        let mut p = Controls([0.; 141]);
        for (i, v) in SPEC.defaults().into_iter().enumerate() {
            p.0[device::wire(i).unwrap() as usize] = v as f32;
        }
        let map = Self::table(&p);
        let level = 10_f32.powf(p[Volume] / 20.);
        Self {
            monitor: motion::Monitor::default(),
            map,
            volume: level,
            level,
            smoothing: output_smoothing(48000.),
            p,
            bank: spectrum::Bank::load(),
            input: breath::Input::default(),
            slots: std::iter::repeat_with(|| None).take(12).collect(),
            keys: [(0, 0); 128],
            addresses: [Address::default(); 128],
            held: 0,
            serial: 0,
            sr: 48000.,
            room: room::Reflections::new(48000.),
            previous: None,
            residual: 0.,
        }
    }
}
impl Wind {
    fn received(&mut self, controller: usize) {
        if self.p[Controller] as usize == controller {
            self.input.timeout = (self.sr * 2.) as usize;
        }
    }
    fn table(p: &Controls) -> [Fingering; 128] {
        let range = Range::from(p);
        std::array::from_fn(|k| range.position(k as u8, p))
    }
    pub fn motion(&self) -> motion::Motion {
        let mut m = motion::Motion::default();
        let mut latest = 0;
        for v in self.slots.iter().flatten().filter(|v| v.release.is_none()) {
            m.voices += 1;
            if v.serial >= latest {
                latest = v.serial;
                m.serial = v.serial;
                m.key = v.key;
                m.note = v.finger.note;
                m.register = v.finger.register;
                m.breath = v.air;
                m.valves = v.valves();
                m.slide = v.slide();
            }
        }
        m
    }
    fn top(&self) -> Option<(u8, u8)> {
        let held = &self.keys[..self.held];
        match self.p[Priority] as usize {
            1 => held.iter().max_by_key(|x| x.0),
            2 => held.iter().min_by_key(|x| x.0),
            _ => held.last(),
        }
        .copied()
    }
    fn remove(&mut self, key: u8) {
        if let Some(i) = self.keys[..self.held].iter().position(|x| x.0 == key) {
            self.keys.copy_within(i + 1..self.held, i);
            self.held -= 1;
        }
    }
    fn release(&mut self, key: Option<u8>, steal: bool) {
        for v in self.slots.iter_mut().flatten() {
            if key.is_none_or(|k| k == v.key) {
                v.off(&self.p, self.sr, steal);
            }
        }
    }
    fn key_held(&self, key: u8) -> bool {
        self.keys[..self.held].iter().any(|k| k.0 == key)
            || self
                .slots
                .iter()
                .flatten()
                .any(|v| v.key == key && v.release.is_none())
    }
    fn end_notes(&mut self, key: Option<u8>, id: Option<u32>, channel: Option<u8>, choke: bool) {
        let matches =
            |k: u8, a: Address| key.is_none_or(|target| target == k) && a.matches(id, channel);
        // Remove all matching mono keys before selecting a single fallback.
        let old = self.top();
        let mut kept = 0;
        for i in 0..self.held {
            let k = self.keys[i].0;
            if matches(k, self.addresses[k as usize]) {
                self.input.keys[k as usize] = None;
            } else {
                self.keys[kept] = self.keys[i];
                kept += 1;
            }
        }
        self.held = kept;
        let fallback = self.top();
        let mut ended = [false; 128];
        for slot in self.slots.iter_mut() {
            if let Some(v) = slot
                && matches(v.key, v.address)
            {
                ended[v.key as usize] = true;
                if choke {
                    *slot = None;
                } else if fallback.is_none() {
                    v.off(&self.p, self.sr, false);
                }
            }
        }
        // Pressure belongs to the key, shared across its remaining gates.
        for (k, ended) in ended.into_iter().enumerate() {
            if ended && !self.key_held(k as u8) {
                self.input.keys[k] = None;
            }
        }
        if old != fallback
            && let Some((k, v)) = fallback
        {
            self.start(k, v, !choke);
        }
    }
    fn start(&mut self, key: u8, v: u8, overlap: bool) {
        let mono = self.p[Voices] == 0.;
        let finger = self.map[key as usize];
        if mono {
            let legato = self.p[Legato];
            if let Some(old) = self.slots.iter_mut().flatten().max_by_key(|x| x.serial)
                && !(self.p[Model] > 0.
                    && self.p[Valves] == 2.
                    && self.p[SlideMode] > 0.
                    && (old.finger.slide - finger.slide).abs() > 0.05)
                && ((overlap && legato == 0.) || (legato == 1. && old.air > 0.04))
            {
                self.previous = Some(finger.note as f32);
                old.address = self.addresses[key as usize];
                old.slur(&self.bank, &self.p, key, v, finger, self.sr);
                return;
            }
            self.release(None, false);
        } else {
            for voice in self.slots.iter_mut().flatten() {
                if voice.key == key && voice.address == self.addresses[key as usize] {
                    voice.off(&self.p, self.sr, false);
                }
            }
            self.limit(self.p[Polyphony] as usize - 1);
        }
        let preceding = self.serial;
        self.serial += 1;
        let mut next = Voice::start(&self.p, &self.bank, key, v, finger, self.serial, self.sr);
        next.address = self.addresses[key as usize];
        if (self.p[GlideMode] == 2. || self.p[GlideMode] == 1. && overlap)
            && let Some(n) = self
                .slots
                .iter()
                .flatten()
                .find(|v| v.serial == preceding)
                .map(Voice::current_pitch)
                .or(self.previous)
        {
            next.pitch
                .start(n, finger.note as f32, self.p[Glide], self.sr);
        }
        self.previous = Some(finger.note as f32);
        let i = self
            .slots
            .iter()
            .position(Option::is_none)
            .unwrap_or_else(|| {
                self.slots
                    .iter()
                    .enumerate()
                    .min_by_key(|(_, slot)| {
                        slot.as_ref().and_then(|v| v.release).unwrap_or(usize::MAX)
                    })
                    .unwrap()
                    .0
            });
        if let Some(old) = self.slots[i].take() {
            self.residual += old.last();
        }
        self.slots[i] = Some(next);
    }
    fn limit(&mut self, max: usize) {
        while self
            .slots
            .iter()
            .flatten()
            .filter(|v| v.release.is_none())
            .count()
            > max
        {
            let voice = self
                .slots
                .iter_mut()
                .flatten()
                .filter(|v| v.release.is_none())
                .min_by(|a, b| a.air.total_cmp(&b.air).then(a.serial.cmp(&b.serial)))
                .unwrap();
            voice.off(&self.p, self.sr, true);
        }
    }
}
impl Dsp for Wind {
    fn tap(&self) -> Option<std::sync::Arc<komponist_processor::SampleTap>> {
        Some(self.monitor.tap.clone())
    }
    fn activate(&mut self, sr: f32) {
        self.sr = sr;
        self.smoothing = output_smoothing(sr);
        self.room = room::Reflections::new(sr);
        self.reset();
    }
    fn reset(&mut self) {
        self.slots.fill_with(|| None);
        self.held = 0;
        self.serial = 0;
        self.room.reset();
        self.monitor.reset();
        self.input = breath::Input::default();
        self.previous = None;
        self.residual = 0.;
        self.volume = self.level;
    }
    fn is_instrument(&self) -> bool {
        true
    }
    fn set_param(&mut self, index: usize, value: f64) {
        let Some(w) = device::wire(index) else {
            return;
        };
        if !value.is_finite() {
            return;
        }
        let (lo, hi) = SPEC.params()[index].range();
        let value = value.clamp(lo, hi) as f32;
        if value == self.p[w] {
            return;
        }
        self.p.0[w as usize] = value;
        match w {
            Volume => self.level = 10_f32.powf(value / 20.),
            Controller => self.input.timeout = 0,
            Voices => {
                self.release(None, true);
                self.held = 0;
                self.input.keys.fill(None);
                self.previous = None;
            }
            Polyphony => self.limit(value as usize),
            Priority if self.held > 0 => {
                if let Some((key, v)) = self.top()
                    && key != self.motion().key
                {
                    self.start(key, v, true);
                }
            }
            _ if w == Model || w as usize >= 64 => {
                if matches!(
                    w,
                    Model
                        | BrSize
                        | Profile
                        | Cup
                        | Valves
                        | WwSize
                        | WwTaper
                        | WwExciter
                        | JetLength
                        | Coverage
                ) {
                    self.map = Self::table(&self.p);
                }
                for voice in self.slots.iter_mut().flatten() {
                    let f = self.map[voice.key as usize];
                    if voice.serial == self.serial && f.note != voice.finger.note {
                        self.previous = Some(f.note as f32);
                    }
                    voice.retune(f, self.sr);
                    let duration = if w == WwExciter || w == Model {
                        0.020
                    } else {
                        0.030
                    };
                    voice.reshape(&self.bank, &self.p, (duration * self.sr) as usize, self.sr);
                }
            }
            _ => {}
        }
    }
    fn note_on(&mut self, key: u8, v: u8) {
        self.note_on_with_id(key, v, None, None);
    }
    fn note_on_with_id(&mut self, key: u8, v: u8, id: Option<u32>, channel: Option<u8>) {
        if key > 127 {
            return;
        }
        if v == 0 {
            return self.note_off_with_id(key, id, channel);
        }
        if !self.key_held(key) {
            self.input.keys[key as usize] = None;
        }
        self.addresses[key as usize] = Address { id, channel };
        if self.p[Voices] > 0. {
            self.start(key, v, self.motion().voices > 0);
            return;
        }
        let old = self.top();
        self.remove(key);
        // Each key occurs at most once, so removing it above guarantees space.
        self.keys[self.held] = (key, v);
        self.held += 1;
        if self.top().is_some_and(|x| x.0 == key) {
            self.start(key, v, old.is_some_and(|x| x.0 != key));
        }
    }
    fn note_off(&mut self, key: u8) {
        self.release_note_gates(Some(key), None, None);
    }
    fn note_off_with_id(&mut self, key: u8, id: Option<u32>, channel: Option<u8>) {
        self.release_note_gates(Some(key), id, channel);
    }
    fn release_note_gates(&mut self, key: Option<u8>, id: Option<u32>, channel: Option<u8>) {
        self.end_notes(key, id, channel, false);
    }
    fn choke_note(&mut self, key: Option<u8>, id: Option<u32>, channel: Option<u8>) {
        if key.is_none() && id.is_none() && channel.is_none() {
            self.reset();
        } else {
            self.end_notes(key, id, channel, true);
        }
    }
    fn all_notes_off(&mut self) {
        self.reset();
    }
    fn pitch_bend(&mut self, value: f32) {
        self.input.bend = value.clamp(-1., 1.);
    }
    fn pressure(&mut self, value: f32) {
        self.input.pressure = value.clamp(0., 1.);
        self.received(3);
    }
    fn key_pressure(&mut self, key: u8, value: f32) {
        if self.key_held(key) {
            self.input.keys[key as usize] = Some(value.clamp(0., 1.));
        }
    }
    fn mod_wheel(&mut self, value: f32) {
        self.input.cc[2] = value.clamp(0., 1.);
        self.received(2);
    }
    fn controller(&mut self, _channel: u8, cc: u8, value: u8) {
        match cc {
            120 | 123 => self.all_notes_off(),
            1 => self.mod_wheel(value as f32 / 127.),
            2 | 11 | 34 | 43 => {
                let i = usize::from(cc == 11 || cc == 43);
                if cc < 32 {
                    self.input.coarse[i] = value & 127;
                    self.input.cc[i] = (value & 127) as f32 / 127.;
                } else {
                    self.input.cc[i] =
                        (self.input.coarse[i] as f32 * 128. + (value & 127) as f32) / 16383.;
                }
                self.received(i);
            }
            _ => {}
        }
    }
    fn process(&mut self, _: [&[f32]; 2], output: [&mut [f32]; 2]) {
        let [left, right] = output;
        let smoothing = self.smoothing;
        let mut active = false;
        left.fill(0.);
        for slot in self.slots.iter_mut() {
            if let Some(v) = slot {
                active |= v.release.is_none();
                v.add(&self.bank, &self.p, &self.input, self.sr, left);
                if v.done() {
                    *slot = None;
                }
            }
        }
        if self.input.timeout > 0 {
            self.input.timeout = self
                .input
                .timeout
                .saturating_sub(left.len())
                .max(usize::from(active));
        }
        for (l, r) in left.iter_mut().zip(right) {
            let sum = *l + self.residual;
            self.residual *= 1. - smoothing;
            if self.residual.abs() < 1e-12 {
                self.residual = 0.;
            }
            self.volume += smoothing * (self.level - self.volume);
            let [a, b] = self.room.tick(&self.p, sum);
            // Keep the normal range linear and bound extreme coincident stacks.
            let output = |x: f32| {
                let x = x * self.volume;
                if x.abs() < 0.8 {
                    x
                } else {
                    x.signum() * (0.8 + 0.2 * ((x.abs() - 0.8) * 5.).tanh())
                }
            };
            *l = output(a);
            *r = output(b);
        }
        if self.monitor.tap.begin(left.len()) {
            self.monitor
                .publish(self.motion(), &self.p, left.len() as f32 / self.sr);
        } else {
            self.monitor.reset();
        }
    }
}
#[cfg(test)]
mod tests;
