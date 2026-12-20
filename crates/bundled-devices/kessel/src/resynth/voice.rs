//! A voice that plays a [`Model`] (RT after [`Voice::new`]).

use super::model::{Model, lerp_log};
use super::noise::NoiseBank;
use super::{BANDS, BP_MS, CONTACT, EVENTS, NB, NBP, NOISE_FLOOR};
use crate::exciter::PulseBuf;
use crate::filter::{semis, undb};
use crate::grid::Span;
use crate::modal::{MAX_BLOCK, ModalBank};

/// The settings a strike latches.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Controls {
    /// Semitones (frequencies only; decay times stay).
    pub tune: f32,
    /// Decay time factor (partials and residual envelope).
    pub decay: f32,
    /// Spectral tilt in dB per octave around 1 kHz (partials and noise bands).
    pub bright: f32,
    /// Gain of the recorded transient.
    pub attack: f32,
    /// Factor on the measured pitch glide.
    pub glide: f32,
}

impl Default for Controls {
    fn default() -> Self {
        Controls {
            tune: 0.0,
            decay: 1.0,
            bright: 0.0,
            attack: 1.0,
            glide: 1.0,
        }
    }
}

/// The residual envelope of one strike.
#[derive(Clone, Copy)]
struct Event {
    on: bool,
    t: u64,
    g: f32,
    env: [[f32; NBP]; NB],
    /// Breakpoint time (ms, before the decay control) after which every band stays below the
    /// noise floor: the strike's residual ends there.
    end: f32,
    /// The strike's decay factor.
    dec: f32,
    fade: Fade,
}

/// A recorded transient playing: layers `i` and `j` mixed by `w`, scaled by `s`.
#[derive(Clone, Copy)]
struct Trans {
    on: bool,
    t: u64,
    i: usize,
    j: usize,
    w: f32,
    s: f32,
    pos: f32,
    /// Source frames per output frame, latched at the strike.
    rate: f32,
    fade: Fade,
}

/// Plays a [`Model`]: modal bank, noise bands, transients. Allocates only in [`Voice::new`].
pub struct Voice {
    model: &'static Model,
    fs: f32,
    bank: ModalBank,
    /// Bank mode → (partial, fast component).
    map: Box<[(usize, bool)]>,
    freq: Box<[f32]>,
    sign: Box<[f32]>,
    /// T60 of each mode after the last strike (s).
    open: Box<[f32]>,
    pulses: PulseBuf,
    noise: NoiseBank,
    events: [Event; EVENTS],
    trans: [Trans; EVENTS],
    now: u64,
    choke_at: Option<(u64, f32)>,
    c: Controls,
    tilt: [f32; NB],
    /// Pitch glide of the last strike: (strike time, g, tau).
    glide: (u64, f32, f32),
    /// Crossfade of the shared partial bank, latched with the last strike.
    partial_fade: Fade,
    input: [f32; MAX_BLOCK],
    tmp: [f32; MAX_BLOCK],
    /// The noise bands' gains for the rest of the current cell ([`crate::grid`]).
    gains: Option<[f32; NB]>,
    /// A strike or a choke changed the noise since the gains were computed.
    stale: bool,
    /// Silent since the end of a cell: a render without input skips it.
    asleep: bool,
}

impl Voice {
    /// A silent voice of `model` at rate `fs` (non-RT).
    pub fn new(model: &'static Model, fs: f32) -> Box<Voice> {
        // One mode per component, sorted by decay so whole lane groups fall asleep together.
        let mut map: Vec<(usize, bool, f32)> = Vec::new();
        for (i, v) in model.p.iter().enumerate() {
            let t_s = v.iter().map(|x| x.t60_slow).fold(0.0, f32::max);
            map.push((i, false, t_s));
            if v.iter().any(|x| x.a_fast > 0.0) {
                let t_f = v.iter().map(|x| x.t60_fast).fold(0.0, f32::max);
                map.push((i, true, t_f));
            }
        }
        map.sort_by(|a, b| a.2.total_cmp(&b.2));
        let mut rng = crate::filter::Rng::new(4711);
        let sign: Box<[f32]> = map
            .iter()
            .map(|_| if rng.uni() < 0.5 { 1.0 } else { -1.0 })
            .collect();
        // Fast and slow components of a partial a fraction of a hertz apart, so they beat slowly
        // while both ring (a doublet), as the recordings do.
        let freq: Box<[f32]> = map
            .iter()
            .map(|&(i, fast, _)| {
                let df = if fast {
                    0.15 + 0.3 * ((i * 7919) % 100) as f32 / 100.0
                } else {
                    0.0
                };
                model.f[i] + df
            })
            .collect();
        let open: Box<[f32]> = map.iter().map(|m| m.2.max(1e-3)).collect();
        let mut bank = ModalBank::new(map.len().max(1), fs);
        for (k, (&f, &t)) in freq.iter().zip(open.iter()).enumerate() {
            bank.set_mode(k, f, t, 0.0, sign[k]);
        }
        bank.commit();
        let fade = Fade::new(model, fs, 1.0);
        let mut v = Box::new(Voice {
            model,
            fs,
            bank,
            map: map.iter().map(|&(i, f, _)| (i, f)).collect(),
            freq,
            sign,
            open,
            pulses: PulseBuf::new(fs),
            noise: NoiseBank::new(fs),
            events: [Event {
                on: false,
                t: 0,
                g: 0.0,
                env: [[0.0; NBP]; NB],
                end: 0.0,
                dec: 1.0,
                fade,
            }; EVENTS],
            trans: [Trans {
                on: false,
                t: 0,
                i: 0,
                j: 0,
                w: 0.0,
                s: 0.0,
                pos: 0.0,
                rate: 0.0,
                fade,
            }; EVENTS],
            now: 0,
            choke_at: None,
            c: Controls::default(),
            tilt: [1.0; NB],
            glide: (0, 0.0, 0.1),
            partial_fade: fade,
            input: [0.0; MAX_BLOCK],
            tmp: [0.0; MAX_BLOCK],
            gains: None,
            stale: false,
            asleep: true,
        });
        // An input reaches the modes before the first strike (the sympathetic resonance of the
        // toms).
        v.prepare(1.0, Controls::default());
        v
    }

    /// Sets the modes for a sympathetic excitation without a strike (allocation-free): the
    /// middle layer's weights at `gain`, tuned and shaped by `c`, without a pitch glide.
    pub fn prepare(&mut self, gain: f32, c: Controls) {
        let mid = self.model.vels[self.model.vels.len() / 2];
        self.configure(mid, gain, c);
        self.glide.1 = 0.0;
        self.bank.commit_scaled(semis(c.tune));
    }

    /// A strike at velocity `vel` (0 … 1) with gain `gain`, latching `c`.
    pub fn strike(&mut self, vel: f32, gain: f32, c: Controls) {
        if vel <= 0.0 || gain <= 0.0 {
            return;
        }
        let (i, j, w, g) = self.configure(vel, gain, c);
        self.stale = true;
        self.asleep = false;
        // The hand leaves the cymbal: what the choke left of the earlier hits rings on from
        // there instead of coming back.
        if self.choke_at.is_some() {
            let cg = choke_gain(self.choke_at, self.fs, self.now);
            for e in self.events.iter_mut().filter(|e| e.on) {
                e.g *= cg * cg;
            }
            for t in self.trans.iter_mut().filter(|t| t.on) {
                t.s *= cg;
            }
        }
        self.choke_at = None;
        self.pulses.strike(CONTACT, vel, 1.0 / vel, self.fs, 0);
        // The clap's partials and residual fade in as the tuned recording fades out.
        let speed = if self.model.ramp_partials {
            semis(c.tune)
        } else {
            1.0
        };
        let fade = Fade::new(self.model, self.fs, speed);
        self.partial_fade = fade;
        self.start_residual(i, j, w, g, fade);
        if c.attack > 0.0 {
            self.start_transient(i, j, w, g, c.attack, fade);
        }
    }

    /// Sets the modes for a strike at `vel` with `gain` and `c`: (layer pair, weight, gain).
    fn configure(&mut self, vel: f32, gain: f32, c: Controls) -> (usize, usize, f32, f32) {
        let m = self.model;
        let (i, w, g) = m.interp(vel);
        let j = (i + 1).min(m.vels.len() - 1);
        // The level follows the recordings' energy (interpolated in dB), not the partials'
        // amplitudes: interpolating those leaves the middle 4–8 dB too quiet (spike round 4).
        let target = (m.energy[i].ln() * (1.0 - w) + m.energy[j].ln() * w).exp();
        let g = g * gain * (target / m.energy_at(i, j, w)).sqrt();
        let ft = semis(c.tune);
        if c.tune != self.c.tune || c.bright != self.c.bright {
            self.noise.retune(ft);
            for (t, &fc) in self.tilt.iter_mut().zip(&BANDS) {
                *t = undb(c.bright * (fc / 1000.0).log2());
            }
        }
        self.c = c;
        // Contact pulse of unit area; its spectrum (a half sine of length `len`) is divided out
        // per partial, so the analysed amplitudes are reproduced.
        let len = (CONTACT.time(vel) * self.fs).round().max(1.0) / self.fs;
        for (k, &(pi, fast)) in self.map.iter().enumerate() {
            let (a, b) = (m.p[pi][i], m.p[pi][j]);
            let lerp = |x: f32, y: f32| lerp_log(x, y, w);
            let (amp, t60) = if fast {
                (lerp(a.a_fast, b.a_fast), lerp(a.t60_fast, b.t60_fast))
            } else {
                (lerp(a.a_slow, b.a_slow), lerp(a.t60_slow, b.t60_slow))
            };
            let f = m.f[pi] * ft;
            let x = 2.0 * f * len;
            let pm = if (x - 1.0).abs() < 1e-3 {
                std::f32::consts::FRAC_PI_4
            } else {
                ((std::f32::consts::FRAC_PI_2 * x).cos() / (1.0 - x * x)).abs()
            }
            .max(0.25);
            let tilt = undb(c.bright * (m.f[pi] / 1000.0).log2());
            let t60 = (t60 * c.decay).max(1e-3);
            self.open[k] = t60;
            self.bank
                .set_mode(k, self.freq[k], t60, amp * g * tilt / pm, self.sign[k]);
        }
        let (ga, gb) = (m.glide[i], m.glide[j]);
        self.glide = (
            self.now,
            (ga.0 * (1.0 - w) + gb.0 * w) * c.glide,
            ga.1 * (1.0 - w) + gb.1 * w,
        );
        self.bank.commit_scaled(ft * (1.0 + self.glide.1));
        (i, j, w, g)
    }

    /// Starts the residual envelope of a strike: layers `i` and `j` mixed by `w` (in dB), gain `g`.
    fn start_residual(&mut self, i: usize, j: usize, w: f32, g: f32, fade: Fade) {
        let m = self.model;
        let k = slot(self.events.iter().map(|e| (e.on, e.t)));
        let e = &mut self.events[k];
        e.on = true;
        e.t = self.now;
        e.g = g * g;
        e.dec = self.c.decay;
        e.fade = fade;
        for (b, env) in e.env.iter_mut().enumerate() {
            for (k, v) in env.iter_mut().enumerate() {
                let (x, y) = (m.noise[i][b][k].max(1e-20), m.noise[j][b][k].max(1e-20));
                *v = (x.ln() * (1.0 - w) + y.ln() * w).exp();
            }
        }
        let quiet = |k: usize| e.env.iter().all(|env| e.g * env[k] < NOISE_FLOOR);
        let last = (0..NBP)
            .rev()
            .find(|&k| !quiet(k))
            .map_or(0, |k| (k + 1).min(NBP - 1));
        e.end = BP_MS[last];
    }

    /// Starts the recorded transient of a strike at the layers' interpolated level, times
    /// `attack`.
    fn start_transient(&mut self, i: usize, j: usize, w: f32, g: f32, attack: f32, fade: Fade) {
        let m = self.model;
        let (ta, tb) = (&m.trans[i], &m.trans[j]);
        let n = ta.len().min(tb.len());
        let mix = (ta[..n]
            .iter()
            .zip(&tb[..n])
            .map(|(a, b)| (a * (1.0 - w) + b * w).powi(2))
            .sum::<f32>()
            / n.max(1) as f32)
            .sqrt()
            .max(1e-9);
        let target = (m.trans_rms[i].ln() * (1.0 - w) + m.trans_rms[j].ln() * w).exp() * g;
        let k = slot(self.trans.iter().map(|t| (t.on, t.t)));
        self.trans[k] = Trans {
            on: true,
            t: self.now,
            i,
            j,
            w,
            s: target / mix * attack,
            pos: 0.0,
            rate: m.src_fs / self.fs * semis(self.c.tune),
            fade,
        };
    }

    /// Damps the voice: partials towards `t60` (s), residual and transient by the same rate.
    pub fn choke(&mut self, t60: f32) {
        if self.idle() {
            return;
        }
        for (k, &t) in self.open.iter().enumerate() {
            self.bank.set_t60(k, t.min(t60));
        }
        let s = self.bank.fscale();
        self.bank.commit_scaled(s);
        self.choke_at = Some((self.now, t60));
        self.stale = true;
    }

    /// The noise bands' gains for the rest of the current cell.
    #[cfg(test)]
    pub fn noise_gains_now(&self) -> Option<[f32; NB]> {
        self.gains
    }

    /// The read positions (source frames) of the transients playing, oldest first.
    #[cfg(test)]
    pub fn transient_positions(&self) -> Vec<f32> {
        let mut t: Vec<_> = self.trans.iter().filter(|t| t.on).collect();
        t.sort_by_key(|t| t.t);
        t.iter().map(|t| t.pos).collect()
    }

    pub fn idle(&self) -> bool {
        self.bank.idle()
            && !self.pulses.busy()
            && !self.events.iter().any(|e| e.on)
            && !self.trans.iter().any(|t| t.on)
    }

    pub fn reset(&mut self) {
        self.bank.reset();
        self.pulses.reset();
        self.noise.reset();
        for e in &mut self.events {
            e.on = false;
        }
        for t in &mut self.trans {
            t.on = false;
        }
        self.choke_at = None;
        self.now = 0;
        // The glide ends with the strike it belonged to: back to the tuned base pitch.
        if self.glide.1 != 0.0 {
            self.bank.set_fscale(semis(self.c.tune));
        }
        self.glide = (0, 0.0, 0.1);
        self.partial_fade = Fade::new(self.model, self.fs, 1.0);
        self.gains = None;
        self.stale = false;
        self.asleep = true;
    }

    /// Adds `out.len() ≤ MAX_BLOCK` frames to `out`.
    pub fn render(&mut self, out: &mut [f32], span: Span) {
        self.render_with(&[], out, span);
    }

    /// [`Voice::render`] with `input` (as many frames, or none) added to the strike force: a
    /// sympathetic excitation through the weights of the last strike. Input up to 1e-7 does not
    /// reach the modes.
    pub fn render_with(&mut self, input: &[f32], out: &mut [f32], span: Span) {
        let n = out.len().min(MAX_BLOCK);
        if (span.first() && !self.asleep) || self.stale {
            self.follow_controls(span);
        }
        let sym = input[..input.len().min(n)].iter().any(|x| x.abs() > 1e-7);
        if self.asleep && !sym {
            self.now += n as u64;
            return;
        }
        self.asleep = false;
        self.render_partials(input, n, span);
        if let Some(gains) = self.gains {
            self.noise.process(&gains, &mut self.tmp[..n], span.last);
        }
        self.render_transients(n);
        for (o, v) in out[..n].iter_mut().zip(&self.tmp[..n]) {
            *o += v;
        }
        self.now += n as u64;
        if span.last && self.idle() {
            self.asleep = true;
            self.gains = None;
        }
    }

    /// At a cell's start, and after a strike or a choke for the rest of the cell: the pitch
    /// glide and the noise bands' gains (at the middle of the frames to the cell's end).
    fn follow_controls(&mut self, span: Span) {
        self.stale = false;
        self.follow_glide(semis(self.c.tune));
        let t_mid = self.now + span.rest() as u64 / 2;
        let choke_mid = choke_gain(self.choke_at, self.fs, t_mid);
        self.gains = self.noise_gains(t_mid, choke_mid);
    }

    /// Moves the bank's frequencies along the pitch glide of the last strike (tuned by `ft`).
    fn follow_glide(&mut self, ft: f32) {
        if self.glide.1 != 0.0 {
            let age = (self.now - self.glide.0) as f32 / self.fs;
            let g = self.glide.1 * (-age / self.glide.2).exp();
            if g.abs() > 1e-5 {
                self.bank.set_fscale(ft * (1.0 + g));
            } else {
                self.bank.set_fscale(ft);
                self.glide.1 = 0.0;
            }
        }
    }

    /// The partials of `n` frames into `tmp`: the contact pulses plus `input` through the bank,
    /// faded in behind the transient where the model asks for it.
    fn render_partials(&mut self, input: &[f32], n: usize, span: Span) {
        self.pulses.read(&mut self.input[..n]);
        for (a, b) in self.input[..n].iter_mut().zip(input) {
            if b.abs() > 1e-7 {
                *a += b;
            }
        }
        self.tmp[..n].fill(0.0);
        self.bank
            .process(&self.input[..n], &mut self.tmp[..n], span);
        if self.model.ramp_partials {
            for (k, v) in self.tmp[..n].iter_mut().enumerate() {
                *v *= self
                    .partial_fade
                    .ramp((self.now + k as u64).saturating_sub(self.glide.0));
            }
        }
    }

    /// The noise bands' gains at frame `t_mid`: the band power summed over the sounding strikes,
    /// under the choke's gain `choke`; `None` when every band is below the noise floor. Ends the
    /// strikes whose residual is over.
    fn noise_gains(&mut self, t_mid: u64, choke: f32) -> Option<[f32; NB]> {
        let fs = self.fs;
        let mut pows = [0.0f32; NB];
        for e in self.events.iter_mut().filter(|e| e.on) {
            let dec = e.dec;
            let last = BP_MS[NBP - 1] / 1000.0 * dec;
            let age = t_mid.saturating_sub(e.t);
            if age as f32 / fs >= last.min(e.end / 1000.0 * dec) || choke < 1e-4 {
                e.on = false;
                continue;
            }
            let ts = age as f32 / fs * 1000.0 / dec;
            let k = BP_MS.iter().position(|&b| b > ts).unwrap_or(NBP - 1).max(1);
            let u = ((ts - BP_MS[k - 1]) / (BP_MS[k] - BP_MS[k - 1])).clamp(0.0, 1.0);
            let r = e.fade.ramp(age);
            for (p, env) in pows.iter_mut().zip(&e.env) {
                let (x, y) = (env[k - 1].max(1e-20), env[k].max(1e-20));
                *p += e.g * (x.ln() * (1.0 - u) + y.ln() * u).exp() * r;
            }
        }
        let mut gains = [0.0f32; NB];
        let mut any = false;
        for b in 0..NB {
            let p = pows[b] * choke * choke;
            if p >= NOISE_FLOOR {
                any = true;
                gains[b] = (p / self.noise.var[b]).sqrt() * self.tilt[b] * 1.732_050_8;
            }
        }
        any.then_some(gains)
    }

    /// Adds the recorded transients of `n` frames to `tmp` (resampled and tuned by `ft`), faded
    /// out into the synthesis.
    fn render_transients(&mut self, n: usize) {
        let m = self.model;
        let (fs, now, choke_at) = (self.fs, self.now, self.choke_at);
        let (sa, sb) = (
            m.fade.0 * m.src_fs,
            (m.fade.1 * m.src_fs).max(m.fade.0 * m.src_fs + 1.0),
        );
        for t in self.trans.iter_mut().filter(|t| t.on) {
            let (ta, tb) = (&m.trans[t.i], &m.trans[t.j]);
            let len = ta.len().min(tb.len());
            for (k, o) in self.tmp[..n].iter_mut().enumerate() {
                let i = t.pos as usize;
                if i + 1 >= len {
                    t.on = false;
                    break;
                }
                let fr = t.pos - i as f32;
                let a = ta[i] + (ta[i + 1] - ta[i]) * fr;
                let b = tb[i] + (tb[i + 1] - tb[i]) * fr;
                let v = a + (b - a) * t.w;
                let progress = if m.ramp_partials {
                    t.fade.progress(now + k as u64 - t.t)
                } else {
                    ((t.pos - sa) / (sb - sa)).clamp(0.0, 1.0)
                };
                let x = 1.0 - progress;
                *o += v * t.s * x * x * choke_gain(choke_at, fs, now + k as u64);
                t.pos += t.rate;
            }
        }
    }
}

/// The model's crossfade from the recorded transient into the synthesis, in frames at the
/// voice's rate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Fade {
    from: u64,
    to: u64,
}

impl Fade {
    fn new(m: &Model, fs: f32, speed: f32) -> Self {
        let from = m.fade.0 * fs / speed;
        Fade {
            from: from as u64,
            to: (m.fade.1 * fs / speed).max(from + 1.0) as u64,
        }
    }

    fn progress(self, age: u64) -> f32 {
        (age.saturating_sub(self.from) as f32 / (self.to - self.from) as f32).min(1.0)
    }

    /// The synthesis' gain `age` frames after a strike (0 … 1, squared).
    fn ramp(self, age: u64) -> f32 {
        let r = self.progress(age);
        r * r
    }
}

/// The choke's gain on noise and transients at frame `t`.
fn choke_gain(choke_at: Option<(u64, f32)>, fs: f32, t: u64) -> f32 {
    match choke_at {
        Some((tc, t60)) if t > tc => undb(-60.0 * (t - tc) as f32 / (t60 * fs)),
        _ => 1.0,
    }
}

/// A free slot (`on` false), else the oldest one (smallest time).
fn slot(items: impl Iterator<Item = (bool, u64)>) -> usize {
    let mut best = (0, u64::MAX);
    for (i, (on, t)) in items.enumerate() {
        if !on {
            return i;
        }
        if t < best.1 {
            best = (i, t);
        }
    }
    best.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use assert_no_alloc::assert_no_alloc;

    #[test]
    fn the_clap_crossfade_shares_one_clock() {
        let fs = 48_000.0;
        let model = crate::sampler::store().unwrap().clap.as_ref().unwrap();
        let mut voice = Voice::new(model, fs);
        for (tune, from, to) in [(-12.0, 1920, 3840), (0.0, 960, 1920), (12.0, 480, 960)] {
            let previous = voice.events[0];
            assert_no_alloc(|| {
                voice.strike(
                    0.8,
                    1.0,
                    Controls {
                        tune,
                        ..Controls::default()
                    },
                )
            });
            let fade = Fade { from, to };
            let (event, transient) = voice
                .events
                .iter()
                .zip(&voice.trans)
                .find(|(event, _)| event.on && event.t == voice.now)
                .unwrap();
            assert_eq!(voice.partial_fade, fade);
            assert_eq!(event.fade, fade);
            assert_eq!(transient.fade, fade);
            assert_eq!(transient.rate * to as f32, model.fade.1 * model.src_fs);
            assert_eq!(fade.progress(from), 0.0);
            assert_eq!(fade.progress((from + to) / 2), 0.5);
            assert_eq!(fade.progress(to), 1.0);
            if previous.on {
                assert_eq!(voice.events[0].fade, previous.fade);
                assert_eq!(voice.trans[0].fade, previous.fade);
            }
            let mut out = [0.0; MAX_BLOCK];
            assert_no_alloc(|| voice.render(&mut out, Span::cell(MAX_BLOCK)));
        }
    }
}
