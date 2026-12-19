//! Forte Upright: modal piano strings calibrated against recordings of a
//! Yamaha upright (VCSL, CC0-1.0; Forte Upright engine notes, internal).
//!
//! Every partial is two decaying phasors: the fast stage (strings moving in
//! phase, coupled strongly to the bridge) and the slow stage (out of phase,
//! slightly detuned, which also gives the unison beating). Levels, shares and
//! decay times come from `upright_table.rs`; frequencies follow the stiff
//! string, f_n = n F sqrt(1 + B n^2). A short knock and a compact body
//! resonator sit on top. All storage is allocated in [`Upright::new`].

mod board;
mod options;
mod room;
mod strings;
mod tuning;
mod voice;

use crate::upright_table::PARTIALS;
use board::Board;
pub use options::UprightOptions;
use room::Room;
use strings::{FIRST_STRING, STRINGS, Strings};
use voice::Voice;

const LANES: usize = 8;
const GROUPS: usize = PARTIALS.div_ceil(LANES);
/// Voices that may sound at once; a few more slots let stolen voices fade.
pub const UPRIGHT_POLYPHONY: usize = 64;
const SLOTS: usize = UPRIGHT_POLYPHONY + 8;
/// The upright's dampers end below F6.
const FIRST_UNDAMPED: u8 = 89;
const CULL_INTERVAL: u32 = 128;
/// −140 dB in amplitude squared.
const CULL_FLOOR: f32 = 1e-14;
const OUTPUT_GAIN: f32 = 0.5;

/// What the action drawing shows after a block.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct UprightState {
    /// A key is held down.
    pub held: bool,
    /// A string sounds with its damper lifted (held key or pedal).
    pub open: bool,
    /// The sustain pedal is down on any channel.
    pub pedal: bool,
    /// The last struck key.
    pub key: u8,
}

type Lane = [f32; LANES];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Gate {
    Free,
    Held,
    Pedal,
    Damped,
    Fading,
}

/// A deterministic hash in 0 … 1 for detuning and noise seeds.
fn hash(a: u32, b: u32) -> f32 {
    let mut x = a.wrapping_mul(0x9e37_79b9) ^ b.wrapping_mul(0x85eb_ca6b);
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    (x >> 8) as f32 / (1u32 << 24) as f32
}

fn lerp(a: f32, b: f32, w: f32) -> f32 {
    a + (b - a) * w
}

/// Sentinel for a note without an ID.
pub const NO_ID: u32 = u32::MAX;

/// A strike: where it comes from and how hard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Note {
    pub channel: u8,
    pub key: u8,
    pub id: u32,
    pub velocity: u8,
}

/// The upright engine: sixteen channels with their own sustain pedals,
/// addressed releases, bounded polyphony. Construct off the audio thread;
/// everything else reuses its storage.
pub struct Upright {
    rate: f32,
    options: UprightOptions,
    voices: Box<[Voice]>,
    board: Board,
    room: Room,
    strings: Strings,
    send: Box<[f32]>,
    resonance: Box<[f32]>,
    out: [Box<[f32]>; 2],
    /// Stereo body response before folding it into the centred source.
    body: [Box<[f32]>; 2],
    pedals: [bool; 16],
    order: u64,
    last_key: u8,
    /// Frames left in a global choke. End the chunk at the fade boundary
    /// so all shared tails clear on the same sample at any block size.
    body_fade: u32,
    /// Chunks rendered, so tests can see a silent engine skip its work.
    #[cfg(test)]
    rendered_chunks: usize,
    // Smoothed body send and stereo width.
    board_gain: f32,
    width: f32,
    smooth: f32,
}

/// Frames rendered per inner pass; longer blocks are split.
const CHUNK: usize = 256;

fn matches(v: &Voice, key: Option<u8>, id: Option<u32>, channel: Option<u8>) -> bool {
    key.is_none_or(|k| k == v.key)
        && id.is_none_or(|i| i == v.id)
        && channel.is_none_or(|c| c == v.channel)
}

impl Upright {
    pub fn new(rate: f32, options: UprightOptions) -> Self {
        let mut upright = Self {
            rate,
            options,
            voices: (0..SLOTS).map(|_| Voice::new()).collect(),
            board: Board::new(rate),
            room: Room::new(rate),
            strings: Strings::new(rate, options.pedal_resonance),
            send: vec![0.; CHUNK].into_boxed_slice(),
            resonance: vec![0.; CHUNK].into_boxed_slice(),
            out: [(); 2].map(|_| vec![0.; CHUNK].into_boxed_slice()),
            body: [(); 2].map(|_| vec![0.; CHUNK].into_boxed_slice()),
            pedals: [false; 16],
            order: 0,
            last_key: 60,
            body_fade: 0,
            #[cfg(test)]
            rendered_chunks: 0,
            board_gain: options.board,
            width: options.width,
            smooth: 1. - (-1. / (0.01 * rate)).exp(),
        };
        upright.strings.set_pedal(false);
        upright.set_options(options);
        upright
    }

    /// New strikes use `options`; the body follows within about 10 ms.
    pub fn set_options(&mut self, options: UprightOptions) {
        self.options = options;
        self.strings.coupling = options.pedal_resonance;
        self.board.tune(options.tail, options.warmth_hz);
    }

    pub fn options(&self) -> UprightOptions {
        self.options
    }

    fn clear_tails(&mut self) {
        self.body_fade = 0;
        self.room.reset();
        self.board.reset();
        self.strings.reset();
    }

    pub fn reset(&mut self) {
        for v in self.voices.iter_mut() {
            v.gate = Gate::Free;
        }
        self.clear_tails();
        self.strings.set_pedal(false);
        self.pedals = [false; 16];
        // The strike count seeds each voice's noise: a reset plays the same notes the same way.
        self.order = 0;
        self.board_gain = self.options.board;
        self.width = self.options.width;
    }

    pub fn active_voices(&self) -> usize {
        self.voices
            .iter()
            .filter(|v| v.gate != Gate::Free && v.gate != Gate::Fading)
            .count()
    }

    /// True once all voices and shared resonances have died away.
    pub fn is_silent(&self) -> bool {
        self.voices.iter().all(|v| v.gate == Gate::Free)
            && !self.strings.active.contains(&true)
            && self.board.is_silent()
            && self.room.is_silent()
    }

    pub fn state(&self) -> UprightState {
        UprightState {
            held: self.voices.iter().any(|v| v.gate == Gate::Held),
            open: self
                .voices
                .iter()
                .any(|v| matches!(v.gate, Gate::Held | Gate::Pedal)),
            pedal: self.pedals.contains(&true),
            key: self.last_key,
        }
    }

    /// The slot for a new strike: a free one, else the fading voice closest to silence, then
    /// the oldest damped one, and only then the oldest held note. The spare slots beyond the
    /// polyphony leave room for every fading voice, so a held note is not cut while another
    /// fades.
    fn allocate_voice(&self) -> usize {
        if let Some(free) = self.voices.iter().position(|v| v.gate == Gate::Free) {
            return free;
        }
        let rank = |v: &Voice| match v.gate {
            Gate::Fading => (0, u64::from(v.fade)),
            Gate::Damped => (1, v.order),
            _ => (2, v.order),
        };
        self.voices
            .iter()
            .enumerate()
            .min_by_key(|(_, v)| rank(v))
            .map_or(0, |(slot, _)| slot)
    }

    /// A velocity of 0 releases the key.
    pub fn note_on(&mut self, note: Note) {
        if note.velocity == 0 {
            self.release(Some(note.key), None, Some(note.channel));
            return;
        }
        let fade = (0.004 * self.rate) as u32;
        // A new blow on a ringing string interrupts most of its motion.
        let rate = self.rate;
        for v in self.voices.iter_mut() {
            if v.key == note.key
                && v.channel == note.channel
                && matches!(v.gate, Gate::Held | Gate::Pedal | Gate::Damped)
            {
                v.fade_out((0.03 * rate) as u32);
            }
        }
        if self.active_voices() >= UPRIGHT_POLYPHONY {
            // Steal a damped note first, then the oldest.
            if let Some(victim) = self
                .voices
                .iter_mut()
                .filter(|v| matches!(v.gate, Gate::Held | Gate::Pedal | Gate::Damped))
                .min_by_key(|v| (v.gate != Gate::Damped, v.order))
            {
                victim.fade_out(fade);
            }
        }
        let slot = self.allocate_voice();
        let order = self.order;
        self.order += 1;
        let note = Note {
            channel: note.channel & 15,
            key: note.key.min(127),
            velocity: note.velocity.min(127),
            ..note
        };
        self.last_key = note.key;
        self.voices[slot].start(self.rate, note, order, &self.options);
    }

    /// Releases the held keys that match; `None` matches anything.
    pub fn release(&mut self, key: Option<u8>, id: Option<u32>, channel: Option<u8>) {
        for v in self.voices.iter_mut() {
            if v.gate == Gate::Held && matches(v, key, id, channel) {
                if self.pedals[v.channel as usize] {
                    v.gate = Gate::Pedal;
                } else {
                    v.gate = Gate::Damped;
                    v.set_damped(true);
                }
            }
        }
    }

    /// How long a choke takes: 2 ms.
    fn choke_frames(&self) -> u32 {
        ((0.002 * self.rate) as u32).max(1)
    }

    /// Silences the matching voices within a few milliseconds, pedal or not.
    pub fn choke(&mut self, key: Option<u8>, id: Option<u32>, channel: Option<u8>) {
        let frames = self.choke_frames();
        // A voice already fading (a retrigger's 30 ms) ends within the choke's 2 ms too.
        for v in self.voices.iter_mut() {
            if v.gate != Gate::Free && matches(v, key, id, channel) {
                v.fade_within(frames);
            }
        }
        // A choke of everything fades the body and the sympathetic strings with the voices; one
        // of some keys lets them ring. A silent engine has nothing to fade, and a running fade
        // keeps its course.
        if key.is_none() && id.is_none() && channel.is_none() && self.body_fade == 0 {
            if self.is_silent() {
                self.clear_tails();
            } else {
                self.body_fade = frames;
            }
        }
    }

    /// Releases every key and lifts every pedal.
    pub fn all_notes_off(&mut self) {
        for channel in 0..16 {
            self.set_pedal(channel, false);
        }
        self.release(None, None, None);
    }

    pub fn set_pedal(&mut self, channel: u8, down: bool) {
        let channel = channel & 15;
        self.pedals[channel as usize] = down;
        self.strings.set_pedal(self.pedals.contains(&true));
        for v in self.voices.iter_mut() {
            if v.channel != channel {
                continue;
            }
            match (down, v.gate) {
                (false, Gate::Pedal) => {
                    v.gate = Gate::Damped;
                    v.set_damped(true);
                }
                (true, Gate::Damped) => {
                    v.gate = Gate::Pedal;
                    v.set_damped(false);
                }
                _ => {}
            }
        }
    }

    /// Adds the piano to both channels. A silent engine adds nothing and skips its work: its
    /// smoothed settings arrive at once, and a body fade that the tail outran is over.
    pub fn render(&mut self, left: &mut [f32], right: &mut [f32]) {
        if self.is_silent() {
            self.board_gain = self.options.board;
            self.width = self.options.width;
            if self.body_fade > 0 {
                self.clear_tails();
            }
            return;
        }
        let frames = left.len().min(right.len());
        let mut start = 0;
        while start < frames {
            let mut end = (start + CHUNK).min(frames);
            if self.body_fade > 0 {
                // The body's fade ends on a chunk boundary.
                end = end.min(start + self.body_fade as usize);
            }
            self.render_chunk(end - start);
            let [l, r] = &self.out;
            for (out, x) in left[start..end].iter_mut().zip(l.iter()) {
                *out += x;
            }
            for (out, x) in right[start..end].iter_mut().zip(r.iter()) {
                *out += x;
            }
            start = end;
        }
    }

    fn render_chunk(&mut self, frames: usize) {
        #[cfg(test)]
        {
            self.rendered_chunks += 1;
        }
        let fade_frames = self.choke_frames() as f32;
        let send = &mut self.send[..frames];
        send.fill(0.);
        let [l, r] = &mut self.out;
        let (l, r) = (&mut l[..frames], &mut r[..frames]);
        let [body_l, body_r] = &mut self.body;
        let (body_l, body_r) = (&mut body_l[..frames], &mut body_r[..frames]);
        body_l.fill(0.);
        body_r.fill(0.);
        for v in self.voices.iter_mut() {
            if v.gate == Gate::Free {
                continue;
            }
            v.render(send);
            if v.finished() {
                v.gate = Gate::Free;
            }
        }
        // Keep the dry sum before adding sympathetic strings to the body send.
        l.copy_from_slice(send);
        if self.options.pedal_resonance > 0. || self.strings.active.contains(&true) {
            self.strings.voiced = [false; STRINGS];
            for v in self.voices.iter() {
                if matches!(v.gate, Gate::Held | Gate::Pedal)
                    && v.key >= FIRST_STRING
                    && let Some(voiced) =
                        self.strings.voiced.get_mut((v.key - FIRST_STRING) as usize)
                {
                    *voiced = true;
                }
            }
            let resonance = &mut self.resonance[..frames];
            resonance.fill(0.);
            self.strings.render(send, resonance, body_l, body_r);
            for (s, x) in send.iter_mut().zip(resonance.iter()) {
                *s += x;
            }
        }
        // The body send moves smoothly; scale the input, not the network.
        let target = self.options.board;
        for x in send.iter_mut() {
            self.board_gain += self.smooth * (target - self.board_gain);
            *x *= self.board_gain;
        }
        self.board.render(send, 1., body_l, body_r);
        let fading = self.body_fade > 0;
        let target = self.options.width;
        for ((l, r), (bl, br)) in l.iter_mut().zip(r).zip(body_l.iter().zip(body_r.iter())) {
            let [left, right] = self.room.tick(*l + 0.5 * (bl + br));
            self.width += self.smooth * (target - self.width);
            let mid = 0.5 * (left + right);
            let side = 0.5 * (left - right) * self.width;
            let mut gain = OUTPUT_GAIN * self.options.gain;
            // Fade the complete output, including energy still in the room.
            if self.body_fade > 0 {
                gain *= self.body_fade as f32 / fade_frames;
                self.body_fade -= 1;
            }
            *l = ((mid + side) * gain).clamp(-1., 1.);
            *r = ((mid - side) * gain).clamp(-1., 1.);
        }
        if fading && self.body_fade == 0 {
            self.clear_tails();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::board::BOARD_LINES;
    use super::*;

    fn note(key: u8) -> Note {
        Note {
            channel: 0,
            key,
            id: NO_ID,
            velocity: 100,
        }
    }

    #[test]
    fn bass_and_treble_are_centred_but_spacious() {
        let mut piano = Upright::new(48_000., UprightOptions::default());
        let (mut l, mut r) = (vec![0.; 48_000], vec![0.; 48_000]);
        for key in [24, 36, 48, 60, 72, 84] {
            l.fill(0.);
            r.fill(0.);
            assert_no_alloc::assert_no_alloc(|| {
                piano.reset();
                piano.note_on(note(key));
                piano.render(&mut l, &mut r);
            });
            let power = |x: &[f32]| x.iter().map(|&v| v * v).sum::<f32>();
            let (left, right) = (power(&l), power(&r));
            let balance = 10. * (left / right).log10();
            assert!(balance.abs() < 0.3, "key {key}: {balance} dB");
            let side = l.iter().zip(&r).map(|(a, b)| (a - b).powi(2)).sum::<f32>();
            assert!(side > 0.01 * (left + right), "key {key} collapsed to mono");
        }
    }

    #[test]
    fn zero_width_folds_the_room_to_mono() {
        let mut piano = Upright::new(
            48_000.,
            UprightOptions {
                width: 0.,
                ..Default::default()
            },
        );
        let (mut l, mut r) = ([0.; 4096], [0.; 4096]);
        piano.note_on(note(36));
        piano.render(&mut l, &mut r);
        assert!(l.iter().any(|x| x.abs() > 0.001));
        assert_eq!(l, r);
    }

    /// How key `key` sounds: held if any of its voices is, else its first sounding voice.
    fn sounding(upright: &Upright, key: u8) -> Option<Gate> {
        let mut voices = upright
            .voices
            .iter()
            .filter(|v| v.key == key && v.gate != Gate::Free);
        let first = voices.clone().next().map(|v| v.gate);
        voices
            .find(|v| v.gate == Gate::Held)
            .map(|v| v.gate)
            .or(first)
    }

    #[test]
    fn a_full_engine_reuses_a_fading_voice_before_a_held_one() {
        let mut upright = Upright::new(48_000., UprightOptions::default());
        // 64 held notes on keys 0 … 63; key 5 is let go, so its voice is the damped victim.
        for key in 0..UPRIGHT_POLYPHONY as u8 {
            upright.note_on(note(key));
        }
        upright.release(Some(5), None, Some(0));
        // Eight retriggers of the newest key leave eight fading voices: every slot is taken.
        for _ in 0..SLOTS - UPRIGHT_POLYPHONY {
            upright.note_on(note(63));
        }
        assert!(upright.voices.iter().all(|v| v.gate != Gate::Free));
        let fading = |u: &Upright| u.voices.iter().filter(|v| v.gate == Gate::Fading).count();
        assert_eq!(fading(&upright), SLOTS - UPRIGHT_POLYPHONY);
        // A new key fades the damped note and takes a fading slot: no held note is cut.
        upright.note_on(note(100));
        for key in (0..UPRIGHT_POLYPHONY as u8).filter(|&key| key != 5) {
            assert_eq!(sounding(&upright, key), Some(Gate::Held), "key {key}");
        }
        assert_eq!(sounding(&upright, 100), Some(Gate::Held));
        assert_eq!(fading(&upright), SLOTS - UPRIGHT_POLYPHONY);
    }

    #[test]
    fn a_choke_right_after_a_retrigger_ends_the_fading_voice_too() {
        let mut upright = Upright::new(48_000., UprightOptions::default());
        upright.note_on(note(60));
        upright.note_on(note(60));
        let fading = |u: &Upright| {
            u.voices
                .iter()
                .find(|v| v.key == 60 && v.gate == Gate::Fading)
                .map(|v| (v.fade, v.fade_len))
        };
        let (fade, len) = fading(&upright).expect("the retrigger fades the first strike");
        let gain = fade as f32 / len as f32;
        upright.choke(Some(60), None, Some(0));
        let (fade, len) = fading(&upright).unwrap();
        assert!(fade <= 96, "within 2 ms: {fade}");
        assert!(
            fade as f32 / len as f32 <= gain + 1e-3,
            "the level does not jump up"
        );
        let (mut left, mut right) = ([0.; 128], [0.; 128]);
        upright.render(&mut left, &mut right);
        assert!(
            upright
                .voices
                .iter()
                .all(|v| v.key != 60 || v.gate == Gate::Free),
            "every voice of the key ended within the block"
        );
    }

    /// Renders `frames` in blocks of `block`; returns the left channel.
    fn render_in_blocks(upright: &mut Upright, frames: usize, block: usize) -> Vec<f32> {
        let (mut left, mut right) = (vec![0.; frames], vec![0.; frames]);
        for (l, r) in left.chunks_mut(block).zip(right.chunks_mut(block)) {
            upright.render(l, r);
        }
        left
    }

    /// Seventh review: the last chunk of a global choke was zeroed whole, so from 96-frame
    /// blocks on the 2 ms fade vanished into a hard cut.
    #[test]
    fn a_global_choke_fades_the_same_at_every_block_size() {
        let after_choke = |block: usize| {
            let mut upright = Upright::new(48_000., UprightOptions::default());
            upright.note_on(note(60));
            render_in_blocks(&mut upright, 4800, 256);
            upright.choke(None, None, None);
            let out = render_in_blocks(&mut upright, 2400, block);
            assert!(upright.is_silent(), "block {block}: the body is cleared");
            out
        };
        let reference = after_choke(16);
        let last = reference.iter().rposition(|x| x.abs() > 1e-6);
        assert!(
            last.is_some_and(|last| (80..96).contains(&last)),
            "the fade takes its 2 ms: {last:?}"
        );
        // The fade starts where the sound was: no step at the choke.
        assert!(reference[0].abs() > 1e-3);
        for block in [32, 64, 96, 128, 256, 1000] {
            let out = after_choke(block);
            let worst = out
                .iter()
                .zip(&reference)
                .map(|(a, b)| (a - b).abs())
                .fold(0f32, f32::max);
            assert!(worst < 1e-6, "block {block} differs by {worst}");
        }
    }

    /// Seventh review: a global choke of a silent engine stayed armed and cut the body of the
    /// next note when that one was choked on its own.
    #[test]
    fn a_choke_of_a_silent_engine_leaves_the_next_note_alone() {
        let body_after_key_choke = |choke_first: bool| {
            let mut upright = Upright::new(48_000., UprightOptions::default());
            if choke_first {
                upright.choke(None, None, None);
            }
            upright.note_on(note(60));
            render_in_blocks(&mut upright, 4800, 128);
            upright.choke(Some(60), None, Some(0));
            let out = render_in_blocks(&mut upright, 4800, 128);
            out[2400..].iter().fold(0f32, |peak, x| peak.max(x.abs()))
        };
        let ringing = body_after_key_choke(false);
        assert!(ringing > 1e-3, "the body rings on after a key's choke");
        assert_eq!(body_after_key_choke(true), ringing);
    }

    #[test]
    fn a_strike_during_a_global_choke_sounds() {
        let mut upright = Upright::new(48_000., UprightOptions::default());
        upright.note_on(note(60));
        render_in_blocks(&mut upright, 4800, 128);
        upright.choke(None, None, None);
        upright.note_on(note(64));
        let out = render_in_blocks(&mut upright, 4800, 128);
        assert_eq!(sounding(&upright, 64), Some(Gate::Held));
        assert_eq!(sounding(&upright, 60), None);
        assert!(out[2400..].iter().any(|x| x.abs() > 1e-3), "64 sounds on");
    }

    /// Sixth review: a silent engine still ran its body and its 88 sympathetic strings for
    /// every frame, whichever model played.
    #[test]
    fn a_silent_engine_adds_nothing_and_skips_its_work() {
        let mut upright = Upright::new(48_000., UprightOptions::default());
        let (mut left, mut right) = ([0.25; 256], [0.25; 256]);
        // A second of silence.
        for _ in 0..48_000 / 256 {
            upright.render(&mut left, &mut right);
        }
        assert!(
            left.iter().chain(&right).all(|&x| x == 0.25),
            "it adds nothing"
        );
        assert_eq!(upright.rendered_chunks, 0, "and computes nothing");
        // It still plays at once.
        upright.note_on(note(60));
        let out = render_in_blocks(&mut upright, 4800, 256);
        assert!(out.iter().any(|x| x.abs() > 1e-3));
    }

    #[test]
    fn the_board_keeps_its_delay_ratios_at_every_rate() {
        let at = |rate: f32| Board::new(rate).lengths;
        let base = at(48_000.);
        for rate in [96_000., 192_000., 384_000.] {
            let lengths = at(rate);
            let board = Board::new(rate);
            assert!(lengths.iter().all(|&n| n < board.capacity));
            for (scaled, original) in lengths.iter().zip(base) {
                let ratio = *scaled as f32 / original as f32;
                assert!((ratio - rate / 48_000.).abs() < 0.01, "{rate}: {lengths:?}");
            }
            // All eight lines stay distinct.
            let distinct: std::collections::BTreeSet<_> = lengths.iter().collect();
            assert_eq!(distinct.len(), BOARD_LINES);
        }
    }

    #[test]
    fn the_board_tail_keeps_the_engine_sounding() {
        let mut upright = Upright::new(48_000., UprightOptions::default());
        assert!(upright.is_silent());
        let mut impulse = vec![0.; 256];
        impulse[0] = 1.;
        let (mut left, mut right) = (vec![0.; 256], vec![0.; 256]);
        upright.board.render(&impulse, 1., &mut left, &mut right);
        // No voice sounds, yet the soundboard rings.
        assert!(upright.voices.iter().all(|v| v.gate == Gate::Free));
        assert!(!upright.is_silent());
        let silence = vec![0.; 256];
        for _ in 0..2000 {
            upright.board.render(&silence, 1., &mut left, &mut right);
        }
        assert!(upright.is_silent(), "the tail died away");
        upright.board.render(&impulse, 1., &mut left, &mut right);
        upright.reset();
        assert!(upright.is_silent());
    }

    #[test]
    fn small_blocks_and_empty_calls_do_not_hide_the_board_tail() {
        let mut upright = Upright::new(48_000., UprightOptions::default());
        let mut impulse = [0.; 16];
        impulse[0] = 1.;
        let (mut left, mut right) = ([0.; 16], [0.; 16]);
        upright.board.render(&impulse, 1., &mut left, &mut right);
        // The shortest line is 113 samples long: the first blocks hear nothing yet, but the
        // energy is in the network.
        let silence = [0.; 16];
        for _ in 0..4 {
            upright.board.render(&silence, 1., &mut left, &mut right);
            assert!(left.iter().chain(&right).all(|x| *x == 0.));
            assert!(!upright.is_silent());
        }
        upright.board.render(&[], 1., &mut [], &mut []);
        assert!(!upright.is_silent(), "an empty call changes nothing");
    }
}
