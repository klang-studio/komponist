//! The kit bus (concept §4.6, §4.7): placement, close signals, overheads and the room.
//!
//! - **Placement:** each object has a fixed position in the kit (−1 left … +1 right from the
//!   drummer's seat; the audience perspective mirrors it), scaled by the width and offset by its
//!   pan. The close signal is the object's mono output, panned (equal power).
//! - **Overheads:** a spaced pair, two delays and gains per object from its position (up to
//!   0.5 ms between the channels) and a gentle high shelf. Only acoustic objects feed them.
//! - **Room:** a feedback delay network of eight lines (lengths 887 … 2251 frames at 48 kHz,
//!   scaled by the room size), Hadamard feedback with damping, stereo taps. Acoustic and analog
//!   objects feed it.
//!
//! The sympathetic send (kick → toms → snare) lives in the engine, which renders the objects in
//! that order.

use crate::filter::{Biquad, t60_coef};
use crate::grid::{GRID, Span};
use crate::modal::MAX_BLOCK;

/// The FDN's line lengths at 48 kHz (mutually prime).
const LINES: [f32; 8] = [
    887.0, 1093.0, 1291.0, 1447.0, 1663.0, 1871.0, 2063.0, 2251.0,
];
/// The largest room-size factor.
const MAX_SIZE: f32 = 1.4;
/// The crossfade of the room from its old lines to new ones after a size change (s).
const SIZE_FADE: f32 = 0.010;
/// Overhead delay between the channels for an object at the far side (s).
const OH_SPREAD: f32 = 0.000_25;

/// Equal-power gains for `p` in −1 … 1.
pub fn pan_gains(p: f32) -> [f32; 2] {
    let a = (p.clamp(-1.0, 1.0) + 1.0) * std::f32::consts::FRAC_PI_4;
    [a.cos(), a.sin()]
}

/// A one-pole smoother towards a target, on the control grid ([`crate::grid`]): at a cell's start
/// it advances a whole cell and ramps linearly across it.
#[derive(Clone, Copy, Debug)]
pub struct Smooth {
    pub value: f32,
    pub target: f32,
    /// The current cell's ramp: start and end value.
    ramp: (f32, f32),
}

impl Smooth {
    pub fn new(v: f32) -> Self {
        Smooth {
            value: v,
            target: v,
            ramp: (v, v),
        }
    }

    /// Jumps to the target (for the rest of the cell too).
    pub fn jump(&mut self) {
        self.value = self.target;
        self.ramp = (self.target, self.target);
    }

    /// The ramp of the cell `span` lies in, with coefficient `c` per frame: at the cell's start
    /// it advances [`GRID`] frames.
    #[inline]
    pub fn cell(&mut self, c: f32, span: Span) -> (f32, f32) {
        if span.first() {
            let start = self.value;
            let k = c.powi(GRID as i32);
            self.value = self.target + (self.value - self.target) * k;
            if (self.value - self.target).abs() < 1e-6 {
                self.value = self.target;
            }
            self.ramp = (start, self.value);
        }
        self.ramp
    }
}

/// The weight of frame `i` of `span` on its cell's linear ramp (0 at the cell's start).
#[inline]
pub fn ramp_at(span: Span, i: usize) -> f32 {
    (span.phase + i) as f32 * (1.0 / GRID as f32)
}

/// A linear fade-out over a fixed number of frames: the falling ramp of the engine's
/// `fade_out`.
#[derive(Clone, Copy, Debug)]
struct Fade {
    /// Frames left (0: none runs).
    remaining_frames: usize,
    /// Frames of the whole fade (at least 1).
    total_frames: usize,
}

impl Fade {
    fn new(total_frames: usize) -> Self {
        Fade {
            remaining_frames: 0,
            total_frames: total_frames.max(1),
        }
    }

    fn running(&self) -> bool {
        self.remaining_frames > 0
    }

    /// Starts the whole fade.
    fn start(&mut self) {
        self.remaining_frames = self.total_frames;
    }

    /// The fading side's gain at frame `i` of the current block (0 when none runs).
    fn weight(&self, i: usize) -> f32 {
        self.remaining_frames.saturating_sub(i) as f32 / self.total_frames as f32
    }

    /// Advances `n` frames; true when the fade ended in them.
    fn advance(&mut self, n: usize) -> bool {
        let running = self.running();
        self.remaining_frames = self.remaining_frames.saturating_sub(n);
        running && !self.running()
    }

    fn end(&mut self) {
        self.remaining_frames = 0;
    }
}

/// Where an overhead source is heard (−1 … 1), and the place it crossfades from after a move
/// (a change of the kit's width or perspective).
#[derive(Clone, Copy, Debug)]
struct Place {
    pos: Option<f32>,
    from: f32,
    fade: Fade,
}

/// Frames of an overhead ring: two blocks and the longest delay.
const OH_RING: usize = 2 * MAX_BLOCK + 64;

/// Overheads and room, with the stereo mix.
pub struct Bus {
    fs: f32,
    /// Overheads: future-add rings, one per source and channel, summed in the sources' order,
    /// so a frame's sum does not depend on the block partition.
    oh: Vec<[[f32; OH_RING]; 2]>,
    /// Frames until each source's ring holds nothing more.
    oh_left: Vec<usize>,
    /// Every source's place.
    oh_place: Vec<Place>,
    oh_pos: usize,
    oh_max: usize,
    shelf: [Biquad; 2],
    lines: Vec<Vec<f32>>,
    /// Delay of each line (frames, at most its capacity − 1).
    len: [usize; 8],
    /// Write position of each line in its whole capacity.
    pos: [usize; 8],
    damp: [f32; 8],
    /// The delays and gains the room crossfades from after a size change.
    from_len: [usize; 8],
    from_damp: [f32; 8],
    /// The size change's crossfade from the old lines.
    size_fade: Fade,
    lp: [f32; 8],
    fb: f32,
    size: f32,
    /// Room input of the current block (mono).
    pub room_in: [f32; MAX_BLOCK],
    awake: usize,
    /// A stop's fade of overheads and room.
    stop: Fade,
    /// The stop's fade ended in the current cell ([`crate::grid`]): silent, cleared at the
    /// cell's end.
    stop_ended: bool,
}

impl Bus {
    /// Non-RT: allocates the room's lines for rate `fs` and the overheads' rings for `sources`.
    pub fn new(fs: f32, sources: usize) -> Self {
        let k = fs / 48_000.0 * MAX_SIZE;
        let lines = LINES
            .iter()
            .map(|l| vec![0.0; (l * k) as usize + 2])
            .collect();
        let oh_max = ((2.0 * OH_SPREAD * fs).ceil() as usize).min(63);
        let mut b = Bus {
            fs,
            oh: vec![[[0.0; OH_RING]; 2]; sources],
            oh_left: vec![0; sources],
            oh_place: vec![
                Place {
                    pos: None,
                    from: 0.0,
                    fade: Fade::new((SIZE_FADE * fs) as usize),
                };
                sources
            ],
            oh_pos: 0,
            oh_max,
            shelf: [Biquad::high_shelf(6000.0, 3.0, fs); 2],
            lines,
            len: [1; 8],
            pos: [0; 8],
            damp: [0.0; 8],
            from_len: [1; 8],
            from_damp: [0.0; 8],
            size_fade: Fade::new((SIZE_FADE * fs) as usize),
            lp: [0.0; 8],
            fb: 0.0,
            size: -1.0,
            room_in: [0.0; MAX_BLOCK],
            awake: 0,
            stop: Fade::new(1),
            stop_ended: false,
        };
        b.set_size(0.5);
        b
    }

    /// The room size it plays.
    #[cfg(test)]
    pub fn size(&self) -> f32 {
        self.size
    }

    /// Room size 0 … 1: line lengths and decay (RT60 0.25 … 1.0 s). While the room rings, it
    /// crossfades from its old lines to the new ones over 10 ms. A change during the crossfade
    /// waits for its end: the engine sets the size at the start of every cell of the control
    /// grid ([`crate::grid`]), so automation moves the room in steps of 10–11.3 ms (the crossfade
    /// and the rest of the cell it ends in) rather than continuously, whatever the block sizes;
    /// the last value is reached within one step of its write.
    pub fn set_size(&mut self, size: f32) {
        if (size - self.size).abs() < 1e-4 || self.size_fade.running() {
            return;
        }
        if self.awake > 0 {
            self.from_len = self.len;
            self.from_damp = self.damp;
            self.size_fade.start();
        }
        self.size = size;
        let k = self.fs / 48_000.0 * (0.4 + size);
        let rt60 = 0.25 + 0.75 * size;
        for i in 0..8 {
            let l = ((LINES[i] * k) as usize).clamp(1, self.lines[i].len() - 1);
            // The write position runs over the line's whole capacity and the read position
            // follows it at the delay, so a new length only moves the read position.
            self.len[i] = l;
            // Gain per pass so the line falls 60 dB in rt60.
            self.damp[i] = t60_coef(rt60, self.fs).powf(l as f32);
        }
        // High frequencies decay faster: a one-pole low-pass in every line.
        self.fb = (-2.0 * std::f32::consts::PI * (3500.0 + 4000.0 * (1.0 - size)) / self.fs).exp();
    }

    /// Places overhead source `source` at `pos` (−1 … 1), asked for every source in every
    /// render call: at a cell's start a new place crossfades in over 10 ms (a move during the
    /// crossfade waits for its end); the first place is taken at once.
    pub fn place(&mut self, source: usize, pos: f32, span: Span) {
        let place = &mut self.oh_place[source];
        match place.pos {
            None => place.pos = Some(pos),
            Some(at) if span.first() && at != pos && !place.fade.running() => {
                place.from = at;
                place.pos = Some(pos);
                place.fade.start();
            }
            Some(_) => {}
        }
    }

    /// The overheads' delays (frames) and gains, by channel, at position `pos`.
    fn geometry(&self, pos: f32) -> ([usize; 2], [f32; 2]) {
        let half = self.oh_max as f32 / 2.0;
        let d = [
            ((1.0 + pos) * half).round() as usize,
            ((1.0 - pos) * half).round() as usize,
        ];
        (d, [1.0 - 0.3 * pos, 1.0 + 0.3 * pos])
    }

    /// Adds the signal of acoustic object `source` for the frames of `span` to the overheads, at
    /// its place ([`Bus::place`]), with a gain that runs linearly from `gain.0` to `gain.1` across
    /// the cell.
    pub fn overheads(&mut self, source: usize, x: &[f32], gain: (f32, f32), span: Span) {
        let (g0, g1) = gain;
        if g0 <= 0.0 && g1 <= 0.0 {
            return;
        }
        let ring = OH_RING;
        let place = self.oh_place[source];
        let (d, side) = self.geometry(place.pos.unwrap_or(0.0));
        let (d_from, side_from) = self.geometry(place.from);
        let step = 1.0 / GRID as f32;
        let oh_pos = self.oh_pos;
        let oh = &mut self.oh[source];
        let mut reach = d[0].max(d[1]);
        if place.fade.running() {
            // The new place rises as the old one falls.
            for ch in 0..2 {
                for (i, &v) in x.iter().enumerate() {
                    let g = g0 + (g1 - g0) * (span.phase + i) as f32 * step;
                    let w = place.fade.weight(i);
                    oh[ch][(oh_pos + i + d[ch]) % ring] += v * (g * side[ch]) * (1.0 - w);
                    oh[ch][(oh_pos + i + d_from[ch]) % ring] += v * (g * side_from[ch]) * w;
                }
            }
            reach = reach.max(d_from[0].max(d_from[1]));
        } else {
            for ch in 0..2 {
                for (i, &v) in x.iter().enumerate() {
                    let j = (oh_pos + i + d[ch]) % ring;
                    let g = g0 + (g1 - g0) * (span.phase + i) as f32 * step;
                    oh[ch][j] += v * (g * side[ch]);
                }
            }
        }
        let left = &mut self.oh_left[source];
        *left = (*left).max(x.len() + reach);
    }

    /// Stops the overheads' and the room's tails: they fade out over `frames` and are cleared at
    /// the fade's end.
    pub fn stop(&mut self, frames: usize) {
        if !self.stop.running() && !self.stop_ended {
            self.stop = Fade::new(frames);
            self.stop.start();
        }
    }

    /// Before a strike: a stop that still fades ends now (the tails are cleared), so the new
    /// strike's overheads and room are not faded out with them; true when one did.
    pub fn end_stop(&mut self) -> bool {
        let stopping = self.stop.running() || self.stop_ended;
        if stopping {
            self.reset();
        }
        stopping
    }

    /// Mixes overheads and room for the frames of `span` into `out` (adding), then advances;
    /// `room` is the room level's ramp across the cell.
    pub fn finish(&mut self, out: [&mut [f32]; 2], span: Span, room: (f32, f32)) {
        let n = span.len;
        let ring = OH_RING;
        let (room0, room1) = room;
        let room_step = (room1 - room0) / GRID as f32;
        let [ol, or] = out;
        // The gain of frame `i` while a stop fades, and after its end in the same cell.
        let (stop, ended) = (self.stop, self.stop_ended);
        let fade = |i: usize| {
            if stop.running() {
                stop.weight(i)
            } else if ended {
                0.0
            } else {
                1.0
            }
        };
        // Every frame sums the sources in their order.
        let mut sum = [[0.0f32; MAX_BLOCK]; 2];
        for (oh, &left) in self.oh.iter_mut().zip(&self.oh_left) {
            for (ring_ch, sum_ch) in oh.iter_mut().zip(&mut sum) {
                for (i, s) in sum_ch[..left.min(n)].iter_mut().enumerate() {
                    let j = (self.oh_pos + i) % ring;
                    *s += ring_ch[j];
                    ring_ch[j] = 0.0;
                }
            }
        }
        for i in 0..n {
            let (l, r) = (sum[0][i], sum[1][i]);
            let g = fade(i);
            ol[i] += self.shelf[0].run(l) * g;
            or[i] += self.shelf[1].run(r) * g;
        }
        self.oh_pos = (self.oh_pos + n) % ring;
        for left in &mut self.oh_left {
            *left = left.saturating_sub(n);
        }
        for place in &mut self.oh_place {
            place.fade.advance(n);
        }
        if span.last {
            for s in &mut self.shelf {
                s.flush();
            }
        }
        // Input above −180 dB keeps the room awake for its decay plus a margin, counted from the
        // cell's start, so it falls asleep at a cell's end; a sleeping room wakes at the first
        // such frame (its lines are clear, so the frames before it change nothing).
        let loud = |v: &f32| v.abs() > 1e-9;
        if self.awake == 0 {
            match self.room_in[..n].iter().position(loud) {
                Some(first) => self.room_in[..first].fill(0.0),
                None => {
                    self.room_in[..n].fill(0.0);
                    self.end_stop_fade(span);
                    return;
                }
            }
        }
        if self.room_in[..n].iter().any(loud) {
            let decay = (self.fs * 1.2 * (0.25 + 0.75 * self.size)) as usize + 4096;
            self.awake = decay.next_multiple_of(GRID) - span.phase;
        }
        self.awake = self.awake.saturating_sub(n);
        for i in 0..n {
            let x = self.room_in[i];
            let mut y = [0.0f32; 8];
            // The weight of the lines before a size change (the falling ramp of its crossfade).
            let from = self.size_fade.weight(i);
            for (k, v) in y.iter_mut().enumerate() {
                let line = &self.lines[k];
                let tap = |l: usize| line[(self.pos[k] + line.len() - l) % line.len()];
                let (raw, damp) = if from > 0.0 {
                    let (a, b) = (tap(self.len[k]), tap(self.from_len[k]));
                    let (da, db) = (self.damp[k], self.from_damp[k]);
                    (a + (b - a) * from, da + (db - da) * from)
                } else {
                    (tap(self.len[k]), self.damp[k])
                };
                self.lp[k] = raw + (self.lp[k] - raw) * self.fb;
                *v = self.lp[k] * damp;
            }
            // Hadamard 8 (unnormalized), scaled by 1/√8.
            let h = hadamard(y);
            let s = 0.353_553_4;
            for k in 0..8 {
                let len = self.lines[k].len();
                let w = self.pos[k];
                let sign = if k % 2 == 0 { 1.0 } else { -1.0 };
                self.lines[k][w] = h[k] * s + x * sign * 0.35;
                self.pos[k] = (w + 1) % len;
            }
            let l = y[0] + y[2] + y[4] + y[6];
            let r = y[1] + y[3] + y[5] + y[7];
            let g = fade(i);
            let room = room0 + room_step * (span.phase + i) as f32;
            ol[i] += l * room * 0.5 * g;
            or[i] += r * room * 0.5 * g;
        }
        self.room_in[..n].fill(0.0);
        self.size_fade.advance(n);
        if self.awake == 0 {
            self.clear_room();
        }
        self.end_stop_fade(span);
    }

    /// Advances a stop's fade over `span`; the tails are cleared at the end of the cell in which
    /// it ends.
    fn end_stop_fade(&mut self, span: Span) {
        if self.stop.advance(span.len) {
            self.stop_ended = true;
        }
        if span.last && self.stop_ended {
            self.reset();
        }
    }

    fn clear_room(&mut self) {
        for l in &mut self.lines {
            l.fill(0.0);
        }
        self.lp = [0.0; 8];
        self.size_fade.end();
    }

    pub fn reset(&mut self) {
        self.oh.fill([[0.0; OH_RING]; 2]);
        self.oh_left.fill(0);
        // The next render places every source at once, as on a fresh bus.
        for place in &mut self.oh_place {
            place.fade.end();
            place.pos = None;
        }
        for s in &mut self.shelf {
            s.reset();
        }
        self.clear_room();
        self.room_in = [0.0; MAX_BLOCK];
        self.awake = 0;
        self.stop.end();
        self.stop_ended = false;
    }
}

#[inline]
fn hadamard(x: [f32; 8]) -> [f32; 8] {
    let mut a = x;
    let mut h = 1;
    while h < 8 {
        let mut i = 0;
        while i < 8 {
            for j in i..i + h {
                let (u, v) = (a[j], a[j + h]);
                a[j] = u + v;
                a[j + h] = u - v;
            }
            i += 2 * h;
        }
        h *= 2;
    }
    a
}
