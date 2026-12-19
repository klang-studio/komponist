//! Causal fingering and bow control at one step per 16 audio frames.
use crate::dsp::*;
use crate::instruments::*;
use crate::string::StringCtl;
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Art {
    Arco,
    Spiccato,
    Tremolo,
    Pizz,
    ColLegno,
    Harmonics,
    Endless,
}

impl Art {
    pub fn bowed(self) -> bool {
        !matches!(self, Self::Pizz | Self::ColLegno)
    }
    pub(crate) fn uses_arco_bass(self) -> bool {
        matches!(self, Self::Arco | Self::Endless)
    }
    pub const SWITCH_KEYS: std::ops::Range<u8> = 12..12 + Self::SWITCHES.len() as u8;
    pub const SWITCHES: [Self; 7] = [
        Self::Arco,
        Self::Spiccato,
        Self::Tremolo,
        Self::Pizz,
        Self::ColLegno,
        Self::Harmonics,
        Self::Endless,
    ];
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Release {
    Short,
    Natural,
    Long,
}

#[derive(Clone, Debug)]
pub struct Params {
    pub art: Art,
    pub auto_dyn: bool,
    /// Static dynamics when there is no controller and auto dynamics is off.
    pub dynamics: f32,
    pub pressure: f32,
    pub contact: f32,
    pub vibrato: f32,
    pub vib_rate: f32,
    pub vib_onset: f32,
    pub port_thresh: u8,
    pub port_time: f32,
    pub open_strings: bool,
    pub release: Release,
    pub trem_rate: f32,
    pub forced: Option<usize>,
    pub spiccato: f32,
    pub attack: f32,
    pub pluck_position: f32,
    pub snap: f32,
    /// Ensemble: intonation offset in cents (fixed per player) and its slow drift amount.
    pub tune_cents: f32,
    pub a4: f32,
    pub seed: u32,
}

impl Default for Params {
    fn default() -> Self {
        Params {
            art: Art::Arco,
            auto_dyn: true,
            dynamics: 0.5,
            pressure: 0.0,
            contact: 0.0,
            vibrato: 0.6,
            vib_rate: 5.8,
            vib_onset: 0.25,
            port_thresh: 40,
            port_time: 0.12,
            open_strings: false,
            release: Release::Natural,
            trem_rate: 7.0,
            forced: None,
            spiccato: 0.09,
            attack: 1.,
            pluck_position: 0.2,
            snap: 0.,
            tune_cents: 0.0,
            a4: 440.0,
            seed: 1,
        }
    }
}

#[derive(Clone, Copy, Default)]
struct Glide {
    from: f32,
    to: f32,
    t0: f64,
    dur: f32,
}

#[derive(Clone, Copy, Default)]
struct Sx {
    /// Sounding note (fractional MIDI, without vibrato).
    note: f32,
    fingered: bool,
    harmonic: bool,
    key: Option<u8>,
    glide: Option<Glide>,
    /// Bow share on this string: current and target, and when the target applies.
    w: f32,
    w_t: f32,
    on_at: f64,
    off_at: f64,
    damp: f32,
    pluck: Option<(f32, f32)>,
    vib_t0: f64,
}

pub struct Player {
    last_velocity: u8,
    pub m: Model,
    pub p: Params,
    pub ctl: [StringCtl; 4],
    sx: [Sx; 4],
    held: [(u8, usize); 4],
    nheld: usize,
    hand: i32,
    cur: usize,
    // bow
    dir: f32,
    pos: f32,
    on_string: bool,
    stroke_t0: f64,
    accent: f32,
    acc_time: f32,
    lifting: Option<f64>,
    resting: Option<f64>,
    change: Option<f64>,
    change_flipped: bool,
    // dynamics
    d_vel: f32,
    d_s: f32,
    note_t0: f64,
    pub cc: Option<f32>,
    cc_s: f32,
    // vibrato
    vib_ph: f32,
    vib_rate_dev: f32,
    vib_depth_dev: f32,
    rng: Rng,
    pedal: bool,
    released: [bool; 128],
    pressure: f32,
    bend: f32,
    /// Bow distribution factor (smoothed) and the start of the current bow direction.
    slow_s: f32,
    dir_t0: f64,
    /// A note-off whose ending (rest or lift) waits briefly: a new note within the window is a détaché bow change.
    end_pending: Option<(f64, bool)>,
    bite_t0: f64,
    /// Half duration of the current bow change (s).
    change_half: f32,
}

const DT: f64 = 16.0 / 48000.0;

pub(crate) mod ensemble;

impl Player {
    pub fn new(m: Model, p: Params) -> Self {
        let mut ctl = [StringCtl::default(); 4];
        for s in 0..4 {
            ctl[s].f0 = midi_hz(m.open[s] as f32, p.a4);
            ctl[s].beta = 0.12;
        }
        let mut sx = [Sx::default(); 4];
        for s in 0..4 {
            sx[s].note = m.open[s] as f32;
        }
        let seed = p.seed;
        Player {
            last_velocity: 0,
            m,
            p,
            ctl,
            sx,
            held: [(0, 0); 4],
            nheld: 0,
            hand: 1,
            cur: 2,
            dir: -1.0,
            pos: 0.3,
            on_string: false,
            stroke_t0: -10.0,
            accent: 0.0,
            acc_time: 0.05,
            lifting: None,
            resting: None,
            change: None,
            change_flipped: false,
            d_vel: 0.4,
            d_s: 0.0,
            note_t0: -10.0,
            cc: None,
            cc_s: 0.5,
            vib_ph: 0.0,
            vib_rate_dev: 0.0,
            vib_depth_dev: 0.0,
            rng: Rng::new(seed ^ 0xabc),
            pedal: false,
            released: [false; 128],
            pressure: 0.,
            bend: 0.,
            slow_s: 1.0,
            dir_t0: -10.0,
            end_pending: None,
            bite_t0: -10.0,
            change_half: 0.02,
        }
    }

    fn bowed(&self) -> bool {
        self.p.art.bowed()
    }

    // A touch at 1/n of the open length selects the nth partial. The
    // surviving modes are those of a string of length L/n, without finger loss.
    fn partial(&self, s: usize, key: u8) -> Option<f32> {
        if self.p.art != Art::Harmonics {
            return None;
        }
        let offset = key.checked_sub(self.m.open[s])?;
        [12, 19, 24, 28, 31, 34, 36]
            .iter()
            .position(|&n| n == offset)
            .map(|i| (i + 2) as f32)
    }
    /// String choice (concept §3.1, the mockup's cost rule): stay where the hand is, else the smallest shift.
    fn choose_string(&self, n: u8) -> Option<usize> {
        let mut best = None;
        let mut bc = 1e9f32;
        for s in 0..4 {
            if self.p.forced.is_some_and(|forced| forced != s) {
                continue;
            }
            if self.partial(s, n).is_some() {
                return Some(s);
            }
            let f = n as i32 - self.m.open[s] as i32;
            if f < 0 || f > self.m.max_pos[s] + if s == 3 { 0 } else { 2 } {
                continue;
            }
            let mut c = if f == 0 {
                if self.p.open_strings || self.p.vibrato < 0.05 {
                    0.0
                } else {
                    5.0
                }
            } else {
                let reach = f >= self.hand - 1 && f <= self.hand + 5;
                if reach {
                    if s == self.cur { -0.3 } else { 0.0 }
                } else {
                    ((f - self.hand).abs().min((f - self.hand - 4).abs())) as f32 + 0.5
                }
            };
            c += f as f32 * 0.01;
            if c < bc {
                bc = c;
                best = Some(s);
            }
        }
        best
    }

    fn set_finger(&mut self, s: usize, n: u8, t: f64, glide: Option<Glide>) {
        let f = n as i32 - self.m.open[s] as i32;
        self.sx[s].key = Some(n);
        self.sx[s].harmonic = false;
        if let Some(partial) = self.partial(s, n) {
            self.sx[s].note = f32::from(self.m.open[s]) + 12. * partial.log2();
            self.sx[s].fingered = false;
            self.sx[s].harmonic = true;
            self.sx[s].glide = None;
            self.sx[s].damp = 0.;
            return;
        }
        self.sx[s].fingered = f > 0;
        if f > 0 && !(f >= self.hand - 1 && f <= self.hand + 5) {
            self.hand = (f - 2).max(1);
        }
        match glide {
            Some(g) => self.sx[s].glide = Some(g),
            None => {
                self.sx[s].glide = None;
                self.sx[s].note = n as f32;
            }
        }
        self.sx[s].damp = 0.0;
        let _ = t;
    }

    /// A frame of the gesture already computed for the strings. Harmonics
    /// use negative intervals so the drawing can place the touch at 1/n.
    pub(crate) fn pose(&self, t: f64, frame: &mut [f32; 16]) {
        for (i, s) in self.sx.iter().enumerate() {
            let interval =
                12. * (self.ctl[i].f0 / midi_hz(self.m.open[i] as f32, self.p.a4)).log2();
            frame[i] = if s.harmonic {
                -interval
            } else if s.fingered {
                interval.max(0.01)
            } else {
                0.
            };
            let held = self.held[..self.nheld]
                .iter()
                .any(|&(_, string)| string == i);
            let breaking = self.bowed() && s.w_t > 0. && s.off_at.is_finite() && t < s.off_at;
            if t >= s.on_at && (held || breaking) {
                frame[4 + i] = 1.;
            }
        }
        let c = &self.ctl[self.cur];
        frame[8] = self.hand as f32;
        frame[9] = match self.p.art {
            // An unbounded stroke has no frog or tip to approach.
            Art::Endless => 0.5,
            Art::Tremolo => 0.5 - 0.045 * (TAU * t as f32 * self.p.trem_rate).cos(),
            Art::Spiccato => {
                0.45 + self.dir
                    * 0.1
                    * ((t - self.stroke_t0) as f32 / self.p.spiccato).clamp(0., 1.)
            }
            _ => self.pos / self.m.hair_m,
        };
        frame[10] = c.beta;
        frame[11] = c.b;
        frame[12] = if self.on_string && self.p.art.bowed() {
            c.v
        } else {
            0.
        };
        frame[13] = self.p.art as u8 as f32 + 1.;
        frame[14] = (t as f32 * TAU * 7.).sin();
        frame[15] = if c.v < 0. { -1. } else { 1. };
    }

    fn bow_point(&self, d: f32) -> (f32, f32, f32) {
        let kind_v = match self.m.kind {
            Inst::Violin | Inst::Viola => 1.0,
            Inst::Cello => 0.9,
            Inst::Bass => 0.75,
        };
        let v = (0.08 + 0.4 * d) * kind_v;
        let beta = ((0.16 - 0.105 * d) * 2f32.powf(-1.4 * self.p.contact)).clamp(0.02, 0.3);
        let dmu = 0.5;
        let bmax = v / (beta * dmu);
        // Measured in the spike (Schelleng sweeps, attacks with constant acceleration): attacks between about
        // 0.2 and 0.9 B_max reach Helmholtz motion on every model; the steady lower bound lies at 0.05–0.35 B_max.
        // The path sits in the middle and rises a little with the dynamics; `Druck` moves it ±1 octave.
        let b = bmax * (0.55 + 0.2 * d) * 2f32.powf(0.9 * self.p.pressure);
        (v, beta, b)
    }

    fn dyn_level(&mut self, t: f64) -> f32 {
        let tau = (t - self.note_t0) as f32;
        let target = if let Some(c) = self.cc {
            self.cc_s += 0.06 * (c - self.cc_s);
            let acc = 0.12 * self.accent * (-tau / 0.15).exp();
            0.04 + 0.92 * self.cc_s + acc
        } else if self.p.auto_dyn {
            // Keep the initial swell but omit the long-note diminuendo.
            let tau = if self.p.art == Art::Endless {
                tau.min(1.2)
            } else {
                tau
            };
            let shape = 0.88 + 0.22 * (1.0 - (-tau / 0.5).exp()) - 0.06 * (tau - 1.2).max(0.0);
            (self.d_vel * shape.max(0.5)).clamp(0.02, 1.0)
        } else {
            self.p.dynamics
        };
        // smooth level changes between legato notes (80 ms)
        self.d_s += (1.0 - (-(DT as f32) / 0.08).exp()) * (target - self.d_s);
        self.d_s.clamp(0.0, 1.0)
    }

    fn start_stroke(&mut self, t: f64, vel: u8) {
        self.dir = -self.dir;
        self.on_string = true;
        self.stroke_t0 = t;
        self.lifting = None;
        self.resting = None;
        self.change = None;
        self.accent = (vel as f32 / 127.0).powi(2);
        self.slow_s = 1.0;
        self.dir_t0 = t;
        self.bite_t0 = t;
        self.end_pending = None;
        self.acc_time = (0.07 - 0.055 * self.accent) * (2. - self.p.attack);
    }

    fn note_on_group(&mut self, t: f64, notes: &[(u8, u8)]) {
        let vel = notes.iter().map(|n| n.1).max().unwrap_or(64);
        self.last_velocity = vel;
        let mut ns: [u8; 4] = [0; 4];
        let k = notes.len().min(4);
        for i in 0..k {
            ns[i] = notes[i].0;
        }
        ns[..k].sort_unstable();
        if k == 1 || self.p.forced.is_some() {
            self.note_on(t, ns[k - 1], vel);
            return;
        }
        // A four-bit mask enumerates each ascending fingering exactly once.
        let mut best = [9; 4];
        let mut cheapest = i32::MAX;
        for mask in 1_u8..16 {
            if mask.count_ones() as usize != k || (k == 2 && mask >> mask.trailing_zeros() != 3) {
                continue;
            }
            let mut candidate = [9; 4];
            let mut cost = 0;
            let (mut low, mut high) = (i32::MAX, 0);
            for (i, string) in (0..4).filter(|s| mask & (1 << s) != 0).enumerate() {
                let fret = i32::from(ns[i]) - i32::from(self.m.open[string]);
                if !(0..=14).contains(&fret) {
                    cost = i32::MAX;
                    break;
                }
                candidate[i] = string;
                cost += fret;
                if fret > 0 {
                    low = low.min(fret);
                    high = high.max(fret);
                }
            }
            cost = cost.saturating_add(((high - low).max(0) - 5).max(0) * 4);
            if cost < cheapest {
                cheapest = cost;
                best = candidate;
            }
        }
        if best[0] == 9 {
            self.note_on(t, ns[k - 1], vel);
            return;
        }
        self.nheld = 0;
        for string in &mut self.sx {
            string.w_t = 0.0;
            string.pluck = None;
        }
        for i in 0..k {
            self.set_finger(best[i], ns[i], t, None);
            self.sx[best[i]].vib_t0 = t;
        }
        self.note_t0 = t;
        self.d_vel = 0.08 + 0.85 * (vel as f32 / 127.0).powf(1.2);
        if !self.p.art.bowed() {
            for i in 0..k {
                let s = best[i];
                self.sx[s].on_at = t + i as f64 * 0.03;
                self.sx[s].pluck = Some((
                    0.3 + 1.7 * (vel as f32 / 127.0).powf(1.5),
                    self.pluck_width(),
                ));
                self.held[self.nheld] = (ns[i], s);
                self.nheld += 1;
            }
            return;
        }
        self.start_stroke(t, vel);
        if k == 2 {
            for i in 0..2 {
                let s = best[i];
                self.sx[s].w_t = 1.0;
                self.sx[s].on_at = t;
                self.sx[s].off_at = f64::INFINITY;
                self.held[self.nheld] = (ns[i], s);
                self.nheld += 1;
            }
            self.cur = best[1];
        } else {
            let step = 0.045 * (1.25 - 0.5 * vel as f32 / 127.0) as f64;
            for i in 0..k {
                let s = best[i];
                self.sx[s].w_t = 1.0;
                self.sx[s].on_at = t + i as f64 * step;
                self.sx[s].off_at = if i + 2 >= k {
                    f64::INFINITY
                } else {
                    t + (i as f64 + 1.0) * step + 0.06
                };
                if i + 2 >= k {
                    self.held[self.nheld] = (ns[i], s);
                    self.nheld += 1;
                }
            }
            self.cur = best[k - 1];
        }
    }

    fn pluck_width(&self) -> f32 {
        if self.p.art == Art::ColLegno {
            return 0.00035;
        }
        match self.m.kind {
            Inst::Violin => 0.0015,
            Inst::Viola => 0.0018,
            Inst::Cello => 0.0028,
            Inst::Bass => 0.0045,
        }
    }

    fn note_on(&mut self, t: f64, n: u8, vel: u8) {
        if n < self.m.lo || n > self.m.hi {
            return;
        }
        let legato = self.nheld > 0
            && self.bowed()
            && self.p.art != Art::Spiccato
            && self.held[self.nheld - 1].0 != n;
        let prev = if self.nheld > 0 {
            Some(self.held[self.nheld - 1])
        } else {
            None
        };
        let mut s = match self.choose_string(n) {
            Some(s) => s,
            None => return,
        };
        let mut glide = None;
        if legato
            && let Some((pn, ps)) = prev
            && vel < self.p.port_thresh
            && self.p.port_time > 0.
            && self.p.forced.is_none_or(|forced| forced == ps)
            && self.p.art != Art::Harmonics
        {
            let f2 = n as i32 - self.m.open[ps] as i32;
            if f2 > 0 && f2 <= self.m.max_pos[ps] + 2 {
                s = ps;
                let from = self.sx[ps].note;
                let iv = (n as f32 - pn as f32).abs();
                glide = Some(Glide {
                    from,
                    to: n as f32,
                    t0: t,
                    dur: self.p.port_time * (1.0 + iv / 12.0),
                });
            }
        }
        let old = self.cur;
        self.set_finger(s, n, t, glide);
        self.cur = s;
        self.held[0] = (n, s);
        self.nheld = 1;
        self.d_vel = 0.08 + 0.85 * (vel as f32 / 127.0).powf(1.2);
        match self.p.art {
            Art::Pizz | Art::ColLegno => {
                self.note_t0 = t;
                self.sx[s].on_at = t;
                let ccf = self.cc.map(|c| 0.25 + 1.0 * c).unwrap_or(1.0);
                self.sx[s].pluck = Some((
                    (0.3 + 1.7 * (vel as f32 / 127.0).powf(1.5)) * ccf,
                    self.pluck_width(),
                ));
            }
            Art::Arco | Art::Endless | Art::Harmonics | Art::Spiccato | Art::Tremolo => {
                if legato {
                    // vibrato continues at about half its onset
                    self.sx[s].vib_t0 = if s == old {
                        t - self.p.vib_onset as f64 * 0.6
                    } else {
                        t - self.p.vib_onset as f64 * 0.3
                    };
                    if s != old {
                        // the bow angle moves across in about 20 ms; both strings sound briefly
                        self.sx[old].off_at = t + 0.02;
                    }
                    for (k, string) in self.sx.iter_mut().enumerate() {
                        if k != s && k != old {
                            string.w_t = 0.0;
                        }
                    }
                    self.sx[s].w_t = 1.0;
                    self.sx[s].on_at = t;
                    self.sx[s].off_at = f64::INFINITY;
                    // a short finger noise on the same string (hammer-on or lift-off)
                    if s == old && glide.is_none() {
                        self.sx[s].pluck = Some((0.02, 0.0008));
                    }
                    // a bow change at the note boundary if the bow is nearly used up
                    let remaining = if self.dir > 0.0 {
                        self.m.hair_m - self.pos
                    } else {
                        self.pos
                    };
                    if self.p.art != Art::Endless
                        && remaining < 0.4 * self.m.hair_m
                        && self.change.is_none()
                    {
                        self.change = Some(t);
                        self.change_flipped = false;
                        self.change_half = self.change_half_for_cur();
                    }
                    // the level of the new note blends in; keep note_t0 of the phrase for the auto shape
                    if self.cc.is_none() && self.p.auto_dyn {
                        self.note_t0 = t - 0.3;
                    } else {
                        self.note_t0 = t;
                    }
                } else {
                    self.note_t0 = t;
                    self.sx[s].vib_t0 = t;
                    for (k, string) in self.sx.iter_mut().enumerate() {
                        string.w_t = if k == s { 1.0 } else { 0.0 };
                        string.w = if k == s { string.w } else { 0.0 };
                    }
                    self.sx[s].on_at = t;
                    self.sx[s].off_at = f64::INFINITY;
                    let detache = self.end_pending.take().is_some()
                        && self.on_string
                        && self.p.art == Art::Arco;
                    if detache {
                        // détaché: the bow does not stop between separate notes, it changes direction on the string
                        // (a quick bow change of 1.6 periods each way)
                        let per = 1.0 / midi_hz(n as f32, self.p.a4);
                        self.change = Some(t);
                        self.change_flipped = false;
                        self.change_half = (1.6 * per).clamp(0.003, 0.025);
                        self.accent = (vel as f32 / 127.0).powi(2);
                        self.bite_t0 = t;
                        self.resting = None;
                        self.lifting = None;
                    } else {
                        self.start_stroke(t, vel);
                    }
                }
            }
        }
    }

    fn note_off(&mut self, t: f64, n: u8) {
        // The lower notes of a broken chord expire automatically and are
        // absent from held. An early release still cancels their scheduled bow.
        for string in &mut self.sx {
            if string.key == Some(n) && string.off_at.is_finite() {
                string.off_at = string.off_at.min(t);
            }
        }
        let before = self.nheld;
        let mut j = 0;
        for i in 0..self.nheld {
            if self.held[i].0 != n {
                self.held[j] = self.held[i];
                j += 1;
            } else if !self.p.art.bowed() {
                // the finger releases the string gradually; an open string rings on unless the release is short
                let s = self.held[i].1;
                self.sx[s].pluck = None;
                self.sx[s].damp = match (self.p.release, self.sx[s].fingered) {
                    (Release::Short, _) => 1.0,
                    (_, false) => 0.0,
                    (Release::Natural, true) => 0.97,
                    (Release::Long, true) => 0.3,
                };
            } else if before > 1 || self.sx[self.held[i].1].on_at > t {
                self.sx[self.held[i].1].off_at = t;
            }
        }
        self.nheld = j;
        if j != 0 && j < before {
            self.cur = self.held[j - 1].1;
        }
        if before > 0 && self.nheld == 0 && self.bowed() {
            let dur = t - self.note_t0;
            let short = dur < 0.35 || self.p.release == Release::Short;
            self.end_pending = Some((t, short && self.p.release != Release::Long));
        }
    }

    pub fn articulation(&mut self, art: Art) {
        if art != self.p.art {
            self.p.art = art;
            self.nheld = 0;
            self.end_pending = None;
            self.on_string = false;
            for string in &mut self.sx {
                string.pluck = None;
                string.w_t = 0.;
            }
        }
    }
    pub fn chord(&mut self, t: f64, notes: &[(u8, u8)]) {
        for &(key, _) in notes {
            self.released[key as usize] = false;
        }
        self.note_on_group(t, notes);
    }
    pub fn release(&mut self, t: f64, key: u8) {
        if self.pedal && self.bowed() {
            self.released[key as usize] = true;
        } else {
            self.note_off(t, key);
        }
    }
    pub fn controller(&mut self, t: f64, number: u8, value: u8) {
        match number {
            1 | 11 => self.cc = Some(value as f32 / 127.),
            64 => {
                if self.pedal == (value >= 64) {
                    return;
                }
                self.pedal = value >= 64;
                if !self.pedal {
                    for key in 0..128 {
                        if std::mem::take(&mut self.released[key]) {
                            self.note_off(t, key as u8);
                        }
                    }
                }
            }
            121 => {
                self.cc = None;
                self.pressure = 0.;
                self.bend = 0.;
                self.controller(t, 64, 0);
            }
            123 => {
                for string in &mut self.sx {
                    string.pluck = None;
                    if string.on_at > t {
                        string.off_at = t;
                    }
                }
                self.controller(t, 64, 0);
                while self.nheld > 0 {
                    self.note_off(t, self.held[0].0);
                }
            }
            _ => {}
        }
    }
    pub fn expression(&mut self, pressure: u8, bend: f32) {
        self.pressure = pressure.min(127) as f32 / 127.;
        self.bend = if bend.is_finite() {
            bend.clamp(-12., 12.)
        } else {
            0.
        };
    }
    pub fn step(&mut self, t: f64) {
        let d = self.dyn_level(t);

        let dt = DT as f32;
        // vibrato oscillator with a slow random drift of rate and depth
        self.vib_rate_dev += 0.02 * (0.25 * self.rng.gauss() - self.vib_rate_dev);
        self.vib_depth_dev += 0.01 * (0.15 * self.rng.gauss() - self.vib_depth_dev);
        self.vib_ph += TAU * (self.p.vib_rate + self.vib_rate_dev) * dt;
        if self.vib_ph > TAU {
            self.vib_ph -= TAU;
        }
        if let Some((te, short)) = self.end_pending
            && t - te >= 0.1
        {
            self.end_pending = None;
            if short {
                self.resting = Some(t);
            } else {
                self.lifting = Some(t);
            }
        }
        // bow speed and force envelope
        let tau = (t - self.stroke_t0) as f32;
        let mut speed = 0.0;
        let mut force = 0.0;
        let mut dir = self.dir;
        if self.bowed() && self.on_string {
            match self.p.art {
                Art::Spiccato => {
                    let duration = self.p.spiccato * (1.15 - 0.3 * self.accent);
                    let u = (tau / duration).clamp(0., 1.);
                    speed = (PI * u).sin().max(0.).sqrt();
                    force = speed * (1. + self.accent * (1. - u));
                    if u >= 1. {
                        self.on_string = false;
                    }
                }
                Art::Arco | Art::Endless | Art::Harmonics => {
                    // transients last at least a number of periods of the sounding note (long strings need longer)
                    let per = 1.0 / midi_hz(self.sx[self.cur].note, self.p.a4);
                    let acc = self.acc_time.max(3.0 * per);
                    speed = (tau / acc).min(1.0);
                    if self.p.art != Art::Endless {
                        // bow distribution: within one bow direction the bow slows down (to 60 % after about 2 s), so
                        // that it lasts. Counted from the start of the stroke or the last bow change, not from the note:
                        // legato notes continue the same bow (round 3: resetting it per note made the bow jump by 50 %
                        // at every finger change, a new attack under full force). Smoothed (150 ms), so it never jumps.
                        let tb = (t - self.stroke_t0.max(self.dir_t0)) as f32;
                        let slow_t = 1.0 - 0.4 * ((tb - 0.6) / 1.5).clamp(0.0, 1.0);
                        self.slow_s += (1.0 - (-dt / 0.15).exp()) * (slow_t - self.slow_s);
                        speed *= self.slow_s;
                        // a bow change in the middle of a note: decelerate, reverse, accelerate (CHG_T each way)
                        let half = self.change_half;
                        if let Some(c0) = self.change {
                            let tc = (t - c0) as f32;
                            if tc < 2.0 * half {
                                speed *= (1.0 - tc / half).abs();
                                if tc >= half && !self.change_flipped {
                                    self.dir = -self.dir;
                                    self.change_flipped = true;
                                    self.dir_t0 = t;
                                }
                                dir = self.dir;
                            } else {
                                self.change = None;
                            }
                        }
                    }
                    // The force follows the instantaneous bow speed in every transient (attack, bow change, slowing):
                    // B_max ∝ v, so B/B_max stays at the path value. With a fixed force the slow bow at the start of a
                    // stroke or at a bow change sat far above B_max, and the string restarted in multiple slip (round 3).
                    // An accent adds a short bite on top.
                    let bite =
                        1.0 + 1.0 * self.accent * (-((t - self.bite_t0) as f32) / 0.02).exp();
                    force = speed.max(0.12) * bite;
                }
                Art::Tremolo => {
                    // unmeasured tremolo: short alternating strokes
                    let ph = (t * self.p.trem_rate as f64 * 2.0).fract() as f32;
                    let s = (PI * ph).sin();
                    speed = s.powf(0.5);
                    force = 0.9 + 0.3 * self.accent * (-tau / 0.03).exp();
                    let k = (t * self.p.trem_rate as f64 * 2.0).floor() as i64;
                    dir = if k % 2 == 0 { 1.0 } else { -1.0 };
                }
                Art::Pizz | Art::ColLegno => {}
            }
            if let Some(r0) = self.resting {
                // bow stops on the string (damped end), lifts after 120 ms
                let tr = (t - r0) as f32;
                speed *= (1.0 - tr / 0.025).max(0.0);
                if tr > 0.12 {
                    self.on_string = false;
                }
            }
            if let Some(l0) = self.lifting {
                let tl = (t - l0) as f32;
                force *= (1.0 - tl / 0.04).max(0.0);
                if tl > 0.05 {
                    self.on_string = false;
                }
            }
        }
        // per string
        let mut nb = 0;
        for string in &self.sx {
            if t >= string.on_at && t < string.off_at && string.w_t > 0.0 {
                nb += 1;
            }
        }
        let share = if nb >= 2 { 0.75 } else { 1.0 };
        for sx in &mut self.sx {
            let tgt = if sx.w_t > 0.0 && t >= sx.on_at && t < sx.off_at && self.p.art.bowed() {
                1.0
            } else {
                0.0
            };
            sx.w += (1.0 - (-dt / 0.007).exp()) * (tgt - sx.w);
            if let Some(g) = sx.glide {
                let u = (((t - g.t0) as f32) / g.dur).clamp(0.0, 1.0);
                sx.note = g.from + (g.to - g.from) * u * u * (3.0 - 2.0 * u);
                if u >= 1.0 {
                    sx.glide = None;
                }
            }
        }
        let (v, beta, b) = self.bow_point(d);
        for s in 0..4 {
            let sx = self.sx[s];
            let mut cents = self.p.tune_cents + 100. * self.bend;
            if sx.fingered && self.p.art.bowed() {
                let tv = ((t - sx.vib_t0) as f32 - self.p.vib_onset).max(0.0);
                let fade = (tv / 0.3).min(1.0);
                let depth = self.m.vib_cents
                    * (self.p.vibrato + 0.4 * self.pressure).min(1.)
                    * (0.6 + 0.6 * d)
                    * (1.0 + self.vib_depth_dev)
                    * fade;
                cents += depth * (self.vib_ph + s as f32 * 0.3).sin();
            }
            let c = &mut self.ctl[s];
            c.f0 = midi_hz(sx.note + cents / 100.0, self.p.a4);
            c.fingered = sx.fingered;
            c.surface = ((-self.p.pressure - 0.75) * 4.).clamp(0., 1.);
            c.damp = if self.p.art == Art::ColLegno {
                sx.damp.max(0.9)
            } else {
                sx.damp
            };
            if !self.p.art.bowed() {
                c.v = 0.0;
                c.b = 0.0;
                // Calibrate the position control to the reference pluck at its default.
                c.beta = (0.28 + (self.p.pluck_position - 0.2)).clamp(0.02, 0.5);
            } else {
                c.beta = if sx.harmonic { beta * 0.7 } else { beta };
                c.v = dir * v * speed;
                c.b = b * force * sx.w * share;
                if !self.on_string {
                    c.b = 0.0;
                }
                if self.resting.is_some() && self.on_string && sx.w > 0.5 {
                    c.damp = 0.3;
                }
            }
        }
        // bow position along the hair
        if self.on_string && matches!(self.p.art, Art::Arco | Art::Harmonics) {
            let vabs = self.ctl[self.cur].v.abs();
            self.pos += self.dir * vabs * dt;
            let remaining = if self.dir > 0.0 {
                self.m.hair_m - self.pos
            } else {
                self.pos
            };
            if remaining < 0.03 && self.change.is_none() && self.nheld > 0 {
                self.change = Some(t);
                self.change_flipped = false;
                self.change_half = self.change_half_for_cur();
            }
            self.pos = self.pos.clamp(0.0, self.m.hair_m);
        }
    }

    /// Half duration of a slow bow change (legato boundary or mid-note): at least 1.5 periods of the sounding note,
    /// at least 20 ms, at most 120 ms (measured in the spike's bow-change test).
    fn change_half_for_cur(&self) -> f32 {
        let per = 1.0 / midi_hz(self.sx[self.cur].note, self.p.a4);
        (1.5_f32.max(1.0) * per).clamp(0.02, 0.12)
    }

    /// Take the pending pluck for string s if its start time has come.
    pub fn take_pluck(&mut self, s: usize, t: f64) -> Option<(f32, f32)> {
        if t >= self.sx[s].on_at {
            self.sx[s].pluck.take()
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn violin() -> Player {
        Player::new(model(Inst::Violin), Params::default())
    }

    #[test]
    fn endless_keeps_one_stroke_until_release_even_across_legato() {
        let mut p = violin();
        p.articulation(Art::Endless);
        p.chord(0., &[(71, 96)]);
        let direction = p.dir;
        let mut sustained = 0.;
        for i in 1..=90_000 {
            let t = i as f64 * DT;
            if i == 45_000 {
                p.chord(t, &[(72, 30)]);
                p.release(t, 71);
            }
            p.step(t);
            assert!(p.on_string && p.change.is_none());
            assert_eq!(p.dir, direction);
            let speed = p.ctl[p.cur].v.abs();
            if i == 9_000 {
                sustained = speed;
                assert!(sustained > 0.);
            }
            if i > 9_000 && i < 45_000 {
                assert!((speed - sustained).abs() < 1e-4);
            }
        }
        p.release(30., 72);
        for i in 1..=900 {
            p.step(30. + i as f64 * DT);
        }
        assert!(!p.on_string);
        assert!(p.ctl.iter().all(|s| s.b == 0.));
    }

    #[test]
    fn double_stop_releases_only_the_requested_string() {
        for (off, remaining) in [(55, 1), (62, 0)] {
            let mut p = violin();
            p.chord(0., &[(62, 90), (55, 100)]);
            assert_eq!(p.held[..2], [(55, 0), (62, 1)]);
            p.release(0.1, off);
            p.step(0.2);
            assert_eq!(p.cur, remaining);
            assert!(p.ctl[remaining].b > 0.);
            assert_eq!(p.ctl[1 - remaining].b, 0.);
            p.release(0.3, p.held[0].0);
            assert!(p.end_pending.is_some());
        }
    }

    #[test]
    fn broken_chord_starts_low_and_cancels_unplayed_notes() {
        for art in [Art::Arco, Art::Pizz] {
            let mut p = violin();
            p.p.art = art;
            p.chord(0., &[(76, 90), (62, 90), (55, 90), (69, 90)]);
            assert!(p.sx.windows(2).all(|pair| pair[0].on_at < pair[1].on_at));
            for key in [62, 69, 76] {
                p.release(0.001, key);
            }
            p.step(0.15);
            for s in 1..4 {
                assert_eq!(p.ctl[s].b, 0.);
                assert_eq!(p.take_pluck(s, 0.15), None);
            }
        }
    }

    #[test]
    fn pedal_reset_does_not_release_a_retriggered_key() {
        let mut p = violin();
        p.controller(0., 64, 127);
        p.chord(0., &[(60, 100)]);
        p.release(0.1, 60);
        p.chord(0.2, &[(60, 100)]);
        assert_eq!(p.stroke_t0, 0.2);
        p.controller(0.25, 121, 0);
        assert_eq!(p.nheld, 1);
        p.release(0.3, 60);
        assert_eq!(p.nheld, 0);
    }

    #[test]
    fn overlapping_notes_keep_the_stroke_and_only_soft_notes_glide() {
        for velocity in [39, 40] {
            let mut p = violin();
            p.chord(0., &[(59, 90)]);
            p.step(0.1);
            let dir = p.dir;
            p.chord(0.15, &[(61, velocity)]);
            p.step(0.16);
            assert_eq!(p.dir, dir);
            assert_eq!(p.stroke_t0, 0.);
            assert_eq!(p.sx[p.cur].glide.is_some(), velocity < 40);
            assert_eq!(p.sx[p.cur].note == 61., velocity == 40);
        }
    }

    #[test]
    fn forced_string_and_natural_partial_override_hand_position() {
        let mut p = violin();
        p.p.forced = Some(0);
        p.chord(0., &[(65, 90)]);
        assert_eq!(p.cur, 0);
        p.p.art = Art::Harmonics;
        p.chord(0.1, &[(74, 90)]);
        p.step(0.9);
        assert!(!p.ctl[0].fingered);
        assert!((p.ctl[0].f0 - 3. * midi_hz(55., 440.)).abs() < 0.001);
        p.chord(1., &[(61, 90)]);
        assert!(p.sx[0].fingered);
    }

    #[test]
    fn vibrato_waits_for_onset_and_a_long_stroke_reverses_once() {
        let mut p = violin();
        p.chord(0., &[(60, 100)]);
        let mut direction = p.dir;
        let mut changes = 0;
        let mut vibrato = false;
        for i in 0..6000 {
            let t = i as f64 * DT;
            p.step(t);
            if p.dir != direction {
                changes += 1;
                direction = p.dir;
            }
            let delta = (p.ctl[p.cur].f0 - midi_hz(60., 440.)).abs();
            if t < 0.25 {
                assert_eq!(delta, 0.);
            } else if delta > 0.5 {
                vibrato = true;
            }
        }
        assert!(vibrato);
        assert_eq!(changes, 1);
    }
}
