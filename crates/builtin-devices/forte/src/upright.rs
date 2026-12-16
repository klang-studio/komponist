//! Forte Upright: modal piano strings calibrated against recordings of a
//! Yamaha upright (VCSL, CC0-1.0; Forte Upright engine notes, internal).
//!
//! Every partial is two decaying phasors: the fast stage (strings moving in
//! phase, coupled strongly to the bridge) and the slow stage (out of phase,
//! slightly detuned, which also gives the unison beating). Levels, shares and
//! decay times come from `upright_table.rs`; frequencies follow the stiff
//! string, f_n = n F sqrt(1 + B n^2). A short knock and a compact body
//! resonator sit on top. All storage is allocated in [`Upright::new`].
use crate::upright_table::{
    ABSENT, FAST_T60, INHARMONICITY, KEYS, Layer, PARTIALS, SLOW_T60, STRETCH_CENTS, TABLE,
};

const LANES: usize = 8;
const GROUPS: usize = PARTIALS.div_ceil(LANES);
/// Voices that may sound at once; a few more slots let stolen voices fade.
pub const UPRIGHT_POLYPHONY: usize = 64;
const SLOTS: usize = UPRIGHT_POLYPHONY + 8;
/// The upright's dampers end below F6.
const FIRST_UNDAMPED: u8 = 89;
/// Velocities that the three recorded layers stand for.
const LAYER_VELOCITY: [f32; 3] = [40., 80., 120.];
const CULL_INTERVAL: u32 = 128;
/// −140 dB in amplitude squared.
const CULL_FLOOR: f32 = 1e-14;
/// Strike boost above STRIKE_HZ at full velocity (linear, on top of 1), and
/// its time constant.
const STRIKE: f32 = 5.0;
const STRIKE_TAU: f32 = 0.025;
const STRIKE_HZ: f32 = 3000.;
/// Onset build-up time at C4 (seconds); it halves every 30 semitones up.
const RISE: f32 = 0.01;
/// Spread of the partials' start phases, 0 (all in phase) … 1 (any phase).
const PHASE_SPREAD: f32 = 1.;
const OUTPUT_GAIN: f32 = 0.5;
/// Partials 1 … 16 drive the phantom partials.
const PHANTOM_GROUPS: usize = 2;
/// Phantom strength at `phantom` = 1 over the keys, in dB of the table's
/// absolute units: matched to the phantom band of the reference at partials
/// 12 … 24 (engine notes, phantom_cmp.py). Faded out from C4 to E5.
const PHANTOM_DB: [(f32, f32); 5] = [(24., -9.), (36., 0.), (48., 2.), (60., -7.), (76., -7.)];

/// Engine settings. The defaults are the calibrated piano. Voicing, string
/// and damper settings are latched at each strike; the body settings apply
/// at once.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UprightOptions {
    /// Level of the hammer and key knock, 0 … 1.5.
    pub knock: f32,
    /// Send into the body resonator, 0 … 1.
    pub board: f32,
    /// Detuning of the slow stage against the fast stage, in cents.
    pub unison_cents: f32,
    /// Phantom partials from tension modulation, 0 … 1.
    pub phantom: f32,
    /// Coupling of the undamped strings to the bridge with the pedal down, 0 … 1.
    pub pedal_resonance: f32,
    /// Velocity response: exponent of the velocity curve (1 is linear) and the
    /// spread around a mid strike (1 is the recorded range, 0 a fixed strike).
    pub velocity_exponent: f32,
    pub velocity_range: f32,
    /// Hammer voicing: dB per octave of partial number at full velocity,
    /// positive is brighter.
    pub hardness_db: f32,
    /// Practice felt between hammer and strings: 0 … 1.
    pub felt: f32,
    /// Register voicing: dB per octave of partial number at C8, mirrored at A0.
    pub character_db: f32,
    /// Factor on the strings' decay times.
    pub decay: f32,
    /// Factor on the strings' stiffness.
    pub stiffness: f32,
    /// Shift of the slow (late) stage against the fast one, in dB.
    pub coupling_db: f32,
    /// Factor on the damper's decay time after release.
    pub damper_time: f32,
    /// Extra damping per partial number (0.04 is the calibrated felt).
    pub damper_slope: f32,
    /// Fixed per-key irregularities (tuning, unison and decay), 0 … 1.
    pub age: f32,
    /// Corner of the body's loss filter, Hz.
    pub warmth_hz: f32,
    /// Low-frequency decay time of the body, seconds.
    pub tail: f32,
    /// Factor on the side signal (1 keeps the recorded width).
    pub width: f32,
    /// Output gain on top of the calibrated level.
    pub gain: f32,
}

impl Default for UprightOptions {
    fn default() -> Self {
        Self {
            knock: 0.5,
            board: 0.25,
            unison_cents: 0.9,
            phantom: 0.5,
            pedal_resonance: 0.5,
            velocity_exponent: 1.,
            velocity_range: 1.,
            hardness_db: 0.,
            felt: 0.,
            character_db: 0.,
            decay: 1.,
            stiffness: 1.,
            coupling_db: 0.,
            damper_time: 1.,
            damper_slope: 0.04,
            age: 0.,
            warmth_hz: 7000.,
            tail: 0.45,
            width: 1.,
            gain: 1.,
        }
    }
}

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

/// Where a key sits in the table, and its string's tuning.
struct Tuning {
    i: usize,
    j: usize,
    wk: f32,
    f0: f32,
    base: f32,
    inharmonicity: f32,
}

impl Tuning {
    fn new(key: u8) -> Self {
        let k = f32::from(key);
        let i = KEYS.iter().rposition(|&t| f32::from(t) <= k).unwrap_or(0);
        let j = (i + 1).min(KEYS.len() - 1);
        let wk = if i == j {
            0.
        } else {
            ((k - f32::from(KEYS[i])) / f32::from(KEYS[j] - KEYS[i])).clamp(0., 1.)
        };
        let inharmonicity = lerp(INHARMONICITY[i].ln(), INHARMONICITY[j].ln(), wk).exp();
        let stretch = lerp(STRETCH_CENTS[i], STRETCH_CENTS[j], wk);
        let f0 = 440. * 2f32.powf((k - 69. + stretch / 100.) / 12.);
        Self {
            i,
            j,
            wk,
            f0,
            base: f0 / (1. + inharmonicity).sqrt(),
            inharmonicity,
        }
    }

    /// Frequency of partial `n` (0 is the fundamental) of the stiff string.
    fn partial(&self, n: usize) -> f32 {
        let m = (n + 1) as f32;
        m * self.base * (1. + self.inharmonicity * m * m).sqrt()
    }

    fn t60(&self, table: &[[f32; PARTIALS]], n: usize) -> f32 {
        lerp(table[self.i][n].ln(), table[self.j][n].ln(), self.wk).exp()
    }
}

/// Two-pole resonator for the knock, excited by a noise burst.
#[derive(Clone, Copy, Default)]
struct Resonator {
    a: f32,
    b: f32,
    gain: f32,
    y: f32,
    z: f32,
}

impl Resonator {
    fn new(rate: f32, freq: f32, seconds: f32, gain: f32) -> Self {
        let r = (-6.91 / (rate * seconds)).exp();
        let w = std::f32::consts::TAU * freq / rate;
        Self {
            a: 2. * r * w.cos(),
            b: -r * r,
            gain: gain * (1. - r),
            y: 0.,
            z: 0.,
        }
    }

    fn tick(&mut self, x: f32) -> f32 {
        let next = self.a * self.y + self.b * self.z + self.gain * x;
        self.z = self.y;
        self.y = next;
        next
    }
}

struct Voice {
    gate: Gate,
    channel: u8,
    key: u8,
    id: u32,
    order: u64,
    // Phasors: fast stage in groups 0 .. half, slow stage in half .. 2 half.
    re: [Lane; 2 * GROUPS],
    im: [Lane; 2 * GROUPS],
    cr: [Lane; 2 * GROUPS],
    ci: [Lane; 2 * GROUPS],
    damp: [Lane; 2 * GROUPS],
    live: [u8; 2 * GROUPS],
    phantom: f32,
    phantom_weight: [Lane; PHANTOM_GROUPS],
    live_len: usize,
    damped: bool,
    attack: u32,
    attack_len: u32,
    fade: u32,
    fade_len: u32,
    // Strike: the high partials start brighter than the table's 50 ms levels
    // and lose that within tens of milliseconds. A decaying boost of the
    // voice above STRIKE_HZ (two one-pole highpasses) adds it back.
    strike: f32,
    strike_decay: f32,
    strike_frames: u32,
    strike_pole: f32,
    strike_lp: [f32; 2],
    pan: [f32; 2],
    // Knock: lowpassed noise burst plus two body resonances.
    noise: u32,
    burst: f32,
    burst_decay: f32,
    burst_lp: f32,
    burst_pole: f32,
    knock: [Resonator; 2],
    knock_frames: u32,
    knock_gain: f32,
    since_cull: u32,
}

impl Voice {
    fn new() -> Self {
        Self {
            gate: Gate::Free,
            channel: 0,
            key: 0,
            id: NO_ID,
            order: 0,
            re: [[0.; LANES]; 2 * GROUPS],
            im: [[0.; LANES]; 2 * GROUPS],
            cr: [[0.; LANES]; 2 * GROUPS],
            ci: [[0.; LANES]; 2 * GROUPS],
            damp: [[1.; LANES]; 2 * GROUPS],
            live: [0; 2 * GROUPS],
            phantom: 0.,
            phantom_weight: [[0.; LANES]; PHANTOM_GROUPS],
            live_len: 0,
            damped: false,
            attack: 0,
            attack_len: 1,
            fade: 0,
            fade_len: 1,
            strike: 0.,
            strike_decay: 0.,
            strike_frames: 0,
            strike_pole: 0.,
            strike_lp: [0.; 2],
            pan: [0.7; 2],
            noise: 1,
            burst: 0.,
            burst_decay: 0.,
            burst_lp: 0.,
            burst_pole: 0.,
            knock: [Resonator::default(); 2],
            knock_frames: 0,
            knock_gain: 0.,
            since_cull: 0,
        }
    }

    fn start(&mut self, rate: f32, note: Note, order: u64, options: &UprightOptions) {
        let key = note.key;
        let k = f32::from(key);
        let mut tuning = Tuning::new(key);
        // Age: each key keeps its own small faults of tuning, unison and decay.
        let worn = |salt: u32| 2. * hash(u32::from(key) + salt, 7) - 1.;
        let offset = 2f32.powf(options.age * 6. * worn(2000) / 1200.);
        tuning.inharmonicity *= options.stiffness;
        tuning.base = tuning.f0 * offset / (1. + tuning.inharmonicity).sqrt();
        let unison_cents = options.unison_cents * (1. + 2.5 * options.age * worn(3000).abs());
        let decay = options.decay * (1. - 0.3 * options.age * worn(4000).abs());
        let (i, j, wk) = (tuning.i, tuning.j, tuning.wk);
        // Velocity response, then the position between the dynamic layers and
        // extra level below the softest.
        let shaped = (f32::from(note.velocity.max(1)) / 127.).powf(options.velocity_exponent);
        let shaped = (0.65 + (shaped - 0.65) * options.velocity_range).clamp(0.01, 1.);
        let vel = shaped * 127.;
        let u = if vel <= LAYER_VELOCITY[1] {
            (vel - LAYER_VELOCITY[0]) / (LAYER_VELOCITY[1] - LAYER_VELOCITY[0])
        } else {
            1. + (vel - LAYER_VELOCITY[1]) / (LAYER_VELOCITY[2] - LAYER_VELOCITY[1])
        };
        let below = if vel < LAYER_VELOCITY[0] {
            24. * (vel / LAYER_VELOCITY[0]).log10()
        } else {
            0.
        };
        let u = u.clamp(0., 2.);
        let l = (u as usize).min(1);
        let wl = u - l as f32;
        let corner = |key: usize, layer: usize| -> &Layer { &TABLE[key][layer] };
        let (a, b, c, d) = (
            corner(i, l),
            corner(i, l + 1),
            corner(j, l),
            corner(j, l + 1),
        );
        let mix = |pick: fn(&Layer, usize) -> f32, n: usize| {
            lerp(
                lerp(pick(a, n), pick(b, n), wl),
                lerp(pick(c, n), pick(d, n), wl),
                wk,
            )
        };
        let f0 = tuning.f0;
        let ceiling = (0.45 * rate).min(18_000.);
        let damper_t60 = lerp(0.45, 0.12, ((k - 21.) / 63.).clamp(0., 1.)) * options.damper_time;
        let v = vel / 127.;
        // Voicing in dB per octave of partial number: the hammer's hardness
        // (more at loud strikes), the register character and the practice felt.
        let register = ((k - 64.5) / 43.5).clamp(-1., 1.);
        let tilt = options.hardness_db * (0.4 + 0.6 * v) + options.character_db * register
            - 9. * options.felt;
        let muffle = -6. * options.felt;

        self.re = [[0.; LANES]; 2 * GROUPS];
        self.im = [[0.; LANES]; 2 * GROUPS];
        self.cr = [[0.; LANES]; 2 * GROUPS];
        self.ci = [[0.; LANES]; 2 * GROUPS];
        self.damp = [[1.; LANES]; 2 * GROUPS];
        self.phantom_weight = [[0.; LANES]; PHANTOM_GROUPS];
        // Tension modulation mixes the lowest partials into sum frequencies.
        // It matters in the bass and fades out above C5.
        let phantom_db = PHANTOM_DB.windows(2).fold(PHANTOM_DB[0].1, |db, w| {
            if k > w[0].0 {
                lerp(w[0].1, w[1].1, ((k - w[0].0) / (w[1].0 - w[0].0)).min(1.))
            } else {
                db
            }
        });
        self.phantom =
            options.phantom * 2. * 10f32.powf(phantom_db / 20.) * ((76. - k) / 16.).clamp(0., 1.);
        let phantom_ceiling = (0.2 * rate).min(5000.);
        let mut strongest = 0f32;
        for n in 0..PARTIALS {
            let m = (n + 1) as f32;
            let freq = tuning.partial(n);
            let level = mix(|t, n| t.level[n], n) + below + tilt * m.log2() + muffle;
            if freq >= ceiling || level <= ABSENT + 1. {
                continue;
            }
            let amp = 10f32.powf(level / 20.);
            strongest = strongest.max(amp);
            let slow_share = 10f32
                .powf((mix(|t, n| t.slow[n], n) + options.coupling_db) / 10.)
                .min(0.98);
            let sigma_fast = 6.91 / (decay * tuning.t60(&FAST_T60, n));
            let sigma_slow = 6.91 / (decay * tuning.t60(&SLOW_T60, n));
            if n < PHANTOM_GROUPS * LANES && freq < phantom_ceiling {
                self.phantom_weight[n / LANES][n % LANES] = 1.;
            }
            // The table holds levels 50 ms after the strike; start earlier.
            let fast_amp = amp * (1. - slow_share).sqrt() * (sigma_fast * 0.05).exp();
            let slow_amp = amp * slow_share.sqrt() * (sigma_slow * 0.05).exp();
            let detune = unison_cents * (0.4 + 1.2 * hash(u32::from(key), n as u32));
            // Partials that all start in phase add up to a narrow pulse in the
            // first periods (and the phantoms square it): spread their phases.
            let phase =
                PHASE_SPREAD * std::f32::consts::TAU * hash(u32::from(key) + 1000, n as u32);
            let damp_sigma = 6.91 / damper_t60 * (1. + options.damper_slope * m);
            let damp = (-damp_sigma / rate).exp();
            for (stage, amp, sigma, freq) in [
                (0, fast_amp, sigma_fast, freq),
                (
                    GROUPS,
                    slow_amp,
                    sigma_slow,
                    freq * 2f32.powf(detune / 1200.),
                ),
            ] {
                let (g, lane) = (stage + n / LANES, n % LANES);
                let r = (-sigma / rate).exp();
                let w = std::f32::consts::TAU * freq / rate;
                self.re[g][lane] = amp * phase.cos();
                self.im[g][lane] = amp * phase.sin();
                self.cr[g][lane] = r * w.cos();
                self.ci[g][lane] = r * w.sin();
                self.damp[g][lane] = damp;
            }
        }
        self.live_len = 0;
        for g in 0..2 * GROUPS {
            if (0..LANES).any(|lane| self.re[g][lane] != 0. || self.im[g][lane] != 0.) {
                self.live[self.live_len] = g as u8;
                self.live_len += 1;
            }
        }
        // Felt contact: longer in the bass and for soft blows. The sound also
        // builds up over the first periods (the recordings take about 15 ms
        // on C1, 8 ms on C4 and 3 ms on C7 to reach their level); starting at
        // full level gave the bass a hard peak.
        let contact =
            0.0025 * 2f32.powf(-(k - 60.) / 36.) * (1.3 - 0.6 * v) * (1. + 2. * options.felt);
        let rise = RISE * 2f32.powf(-(k - 60.) / 30.);
        self.attack = 0;
        self.attack_len = (contact.max(rise) * rate).max(2.) as u32;
        self.strike = STRIKE * v * v * (1. - 0.8 * options.felt) * 10f32.powf(tilt / 20.);
        self.strike_decay = (-1. / (STRIKE_TAU * rate)).exp();
        self.strike_frames = (6. * STRIKE_TAU * rate) as u32;
        self.strike_pole = 1. - (-std::f32::consts::TAU * STRIKE_HZ / rate).exp();
        self.strike_lp = [0.; 2];
        let p = ((k - 64.) / 44.).clamp(-1., 1.) * 0.5;
        let angle = (p + 1.) * std::f32::consts::FRAC_PI_4;
        // Table levels are the mean power of both channels: keep l² + r² = 2.
        self.pan = [angle.cos(), angle.sin()].map(|g| g * std::f32::consts::SQRT_2);
        self.noise = hash(u32::from(key), order as u32).to_bits() | 1;
        self.burst = 1.;
        self.burst_decay = (-1. / (0.003 * rate)).exp();
        self.burst_pole = 1. - (-std::f32::consts::TAU * 2500. / rate).exp();
        self.burst_lp = 0.;
        let thump = 95. + 0.6 * (f0 - 95.).clamp(0., 120.);
        self.knock = [
            Resonator::new(rate, thump, 0.07, 1.),
            Resonator::new(rate, 410., 0.035, 0.6),
        ];
        self.knock_frames = (0.25 * rate) as u32;
        // The key and action thump does not shrink with the strings' level.
        self.knock_gain = options.knock * strongest * 0.35 * v * 2f32.powf((k - 60.) / 24.).max(1.);
        self.gate = Gate::Held;
        self.channel = note.channel;
        self.key = key;
        self.id = note.id;
        self.order = order;
        self.damped = false;
        self.fade = 0;
        self.since_cull = 0;
    }

    fn set_damped(&mut self, damped: bool) {
        if self.damped == damped || self.key >= FIRST_UNDAMPED {
            return;
        }
        self.damped = damped;
        for g in 0..2 * GROUPS {
            for lane in 0..LANES {
                let k = self.damp[g][lane];
                let k = if damped { k } else { 1. / k };
                self.cr[g][lane] *= k;
                self.ci[g][lane] *= k;
            }
        }
    }

    fn fade_out(&mut self, frames: u32) {
        self.gate = Gate::Fading;
        self.fade = frames.max(1);
        self.fade_len = self.fade;
    }

    fn finished(&self) -> bool {
        self.live_len == 0 && self.knock_frames == 0
    }

    /// Adds this voice to the mono body send and the stereo dry mix.
    fn render(&mut self, send: &mut [f32], left: &mut [f32], right: &mut [f32]) {
        for ((s, l), r) in send.iter_mut().zip(left.iter_mut()).zip(right.iter_mut()) {
            let mut acc = [0f32; LANES];
            for &g in &self.live[..self.live_len] {
                let g = g as usize;
                let (re, im) = (&mut self.re[g], &mut self.im[g]);
                let (cr, ci) = (&self.cr[g], &self.ci[g]);
                for lane in 0..LANES {
                    let x = re[lane] * cr[lane] - im[lane] * ci[lane];
                    im[lane] = re[lane] * ci[lane] + im[lane] * cr[lane];
                    re[lane] = x;
                    acc[lane] += im[lane];
                }
            }
            let mut y: f32 = acc.iter().sum();
            if self.phantom > 0. {
                // Sum frequencies f_j + f_k of all pairs: Im(S²) = 2 Re S Im S,
                // with S the analytic signal of the lowest partials.
                let (mut sr, mut si) = ([0f32; LANES], [0f32; LANES]);
                for g in 0..PHANTOM_GROUPS {
                    let w = &self.phantom_weight[g];
                    for lane in 0..LANES {
                        sr[lane] += w[lane] * (self.re[g][lane] + self.re[GROUPS + g][lane]);
                        si[lane] += w[lane] * (self.im[g][lane] + self.im[GROUPS + g][lane]);
                    }
                }
                let (sr, si): (f32, f32) = (sr.iter().sum(), si.iter().sum());
                y += self.phantom * 2. * sr * si;
            }
            if self.attack < self.attack_len {
                let phase = self.attack as f32 / self.attack_len as f32;
                y *= 0.5 - 0.5 * (std::f32::consts::PI * phase).cos();
                self.attack += 1;
            }
            if self.strike_frames > 0 {
                let [a, b] = &mut self.strike_lp;
                *a += self.strike_pole * (y - *a);
                let h = y - *a;
                *b += self.strike_pole * (h - *b);
                y += self.strike * (h - *b);
                self.strike *= self.strike_decay;
                self.strike_frames -= 1;
            }
            if self.knock_frames > 0 {
                self.noise ^= self.noise << 13;
                self.noise ^= self.noise >> 17;
                self.noise ^= self.noise << 5;
                let white = (self.noise as f32 / u32::MAX as f32) * 2. - 1.;
                let x = white * self.burst;
                self.burst *= self.burst_decay;
                self.burst_lp += self.burst_pole * (x - self.burst_lp);
                let body = self.knock[0].tick(x) + self.knock[1].tick(x);
                y += self.knock_gain * (0.25 * self.burst_lp + body);
                self.knock_frames -= 1;
            }
            if self.gate == Gate::Fading {
                y *= self.fade as f32 / self.fade_len as f32;
                self.fade = self.fade.saturating_sub(1);
                if self.fade == 0 {
                    self.live_len = 0;
                    self.knock_frames = 0;
                }
            }
            *s += y;
            *l += y * self.pan[0];
            *r += y * self.pan[1];
        }
        self.since_cull += send.len() as u32;
        if self.since_cull >= CULL_INTERVAL {
            self.since_cull = 0;
            let mut kept = 0;
            for index in 0..self.live_len {
                let g = self.live[index] as usize;
                let energy = (0..LANES)
                    .map(|lane| self.re[g][lane].powi(2) + self.im[g][lane].powi(2))
                    .fold(0f32, f32::max);
                if energy > CULL_FLOOR {
                    self.live[kept] = g as u8;
                    kept += 1;
                }
            }
            self.live_len = kept;
        }
    }
}

/// Strings of MIDI 21 … 108, with their eight lowest partials.
const FIRST_STRING: u8 = 21;
const STRINGS: usize = 88;
/// Input gain of a free string at `pedal_resonance` = 1. A partial that
/// matches a sounding one exactly grows by about this factor times 3.5 per
/// second; a detuned one stays near this factor times 0.55 / Δf (Hz).
const PEDAL: f32 = 0.03;
/// Sympathetic strings stop above this frequency.
const STRING_CEILING: f32 = 6000.;

/// The strings whose dampers are lifted: every key with the pedal down and
/// the undamped treble always. Each is a bank of decaying phasors that the
/// bridge (the sum of the sounding voices) drives; a struck key's own string
/// is its voice and does not resonate here.
struct Strings {
    re: Box<[Lane; STRINGS]>,
    im: Box<[Lane; STRINGS]>,
    cr: Box<[Lane; STRINGS]>,
    ci: Box<[Lane; STRINGS]>,
    damp: Box<[Lane; STRINGS]>,
    input: Box<[Lane; STRINGS]>,
    pan: Box<[[f32; 2]; STRINGS]>,
    open: [bool; STRINGS],
    damped: [bool; STRINGS],
    active: [bool; STRINGS],
    voiced: [bool; STRINGS],
    coupling: f32,
    since_cull: u32,
}

impl Strings {
    fn new(rate: f32, coupling: f32) -> Self {
        let mut strings = Self {
            re: Box::new([[0.; LANES]; STRINGS]),
            im: Box::new([[0.; LANES]; STRINGS]),
            cr: Box::new([[0.; LANES]; STRINGS]),
            ci: Box::new([[0.; LANES]; STRINGS]),
            damp: Box::new([[1.; LANES]; STRINGS]),
            input: Box::new([[0.; LANES]; STRINGS]),
            pan: Box::new([[1.; 2]; STRINGS]),
            open: [false; STRINGS],
            damped: [true; STRINGS],
            active: [false; STRINGS],
            voiced: [false; STRINGS],
            coupling,
            since_cull: 0,
        };
        for s in 0..STRINGS {
            let key = FIRST_STRING + s as u8;
            let k = f32::from(key);
            let tuning = Tuning::new(key);
            let damper_t60 = lerp(0.45, 0.12, ((k - 21.) / 63.).clamp(0., 1.));
            for n in 0..LANES {
                let freq = tuning.partial(n);
                if freq >= (0.45 * rate).min(STRING_CEILING) {
                    continue;
                }
                let r = (-6.91 / (tuning.t60(&SLOW_T60, n) * rate)).exp();
                let w = std::f32::consts::TAU * freq / rate;
                strings.cr[s][n] = r * w.cos();
                strings.ci[s][n] = r * w.sin();
                strings.input[s][n] = PEDAL * 6.91 / rate;
                let damp_sigma = 6.91 / damper_t60 * (1. + 0.04 * (n + 1) as f32);
                strings.damp[s][n] = (-damp_sigma / rate).exp();
            }
            let p = ((k - 64.) / 44.).clamp(-1., 1.) * 0.5;
            let angle = (p + 1.) * std::f32::consts::FRAC_PI_4;
            strings.pan[s] = [angle.cos(), angle.sin()].map(|g| g * std::f32::consts::SQRT_2);
            // Start damped: apply the damper to the coefficients.
            for n in 0..LANES {
                strings.cr[s][n] *= strings.damp[s][n];
                strings.ci[s][n] *= strings.damp[s][n];
            }
        }
        strings
    }

    fn reset(&mut self) {
        for s in 0..STRINGS {
            self.re[s] = [0.; LANES];
            self.im[s] = [0.; LANES];
            self.active[s] = false;
        }
    }

    /// Lifts or drops the dampers; `pedal` lifts all, the treble has none.
    fn set_pedal(&mut self, pedal: bool) {
        for s in 0..STRINGS {
            let open = pedal || FIRST_STRING + s as u8 >= FIRST_UNDAMPED;
            self.open[s] = open;
            if open == !self.damped[s] {
                continue;
            }
            self.damped[s] = !open;
            for n in 0..LANES {
                let k = if open {
                    1. / self.damp[s][n]
                } else {
                    self.damp[s][n]
                };
                self.cr[s][n] *= k;
                self.ci[s][n] *= k;
            }
        }
    }

    /// Drives the free strings with `bridge`; adds them to `out` (mono, for the
    /// body) and to the stereo mix.
    fn render(&mut self, bridge: &[f32], out: &mut [f32], left: &mut [f32], right: &mut [f32]) {
        // A silent bridge wakes no string, so idle strings cost nothing.
        if bridge.iter().any(|x| x.abs() > 1e-7) {
            for s in 0..STRINGS {
                if self.open[s] && !self.voiced[s] {
                    self.active[s] = true;
                }
            }
        }
        for (frame, &x) in bridge.iter().enumerate() {
            let (mut l, mut r, mut m) = (0f32, 0f32, 0f32);
            for s in 0..STRINGS {
                if !self.active[s] {
                    continue;
                }
                let drive = if self.open[s] && !self.voiced[s] {
                    x * self.coupling
                } else {
                    0.
                };
                let (re, im) = (&mut self.re[s], &mut self.im[s]);
                let (cr, ci, g) = (&self.cr[s], &self.ci[s], &self.input[s]);
                let mut sum = 0f32;
                for lane in 0..LANES {
                    let next = re[lane] * cr[lane] - im[lane] * ci[lane] + g[lane] * drive;
                    im[lane] = re[lane] * ci[lane] + im[lane] * cr[lane];
                    re[lane] = next;
                    sum += im[lane];
                }
                m += sum;
                l += sum * self.pan[s][0];
                r += sum * self.pan[s][1];
            }
            out[frame] += m;
            left[frame] += l;
            right[frame] += r;
        }
        self.since_cull += bridge.len() as u32;
        if self.since_cull >= CULL_INTERVAL {
            self.since_cull = 0;
            for s in 0..STRINGS {
                if self.active[s] {
                    let energy = (0..LANES)
                        .map(|n| self.re[s][n].powi(2) + self.im[s][n].powi(2))
                        .fold(0f32, f32::max);
                    if energy < CULL_FLOOR {
                        self.active[s] = false;
                        self.re[s] = [0.; LANES];
                        self.im[s] = [0.; LANES];
                    }
                }
            }
        }
    }
}

const BOARD_LINES: usize = 8;
/// The board's level below which it counts as silent (−120 dBFS).
const BOARD_SILENCE: f32 = 1e-6;
/// Delay lengths at 48 kHz, 2.4 … 12 ms: dense, short and uncorrelated.
const BOARD_DELAYS: [f32; BOARD_LINES] = [113., 167., 229., 293., 359., 431., 503., 587.];

/// A small feedback delay network standing in for the soundboard and case.
struct Board {
    /// Each line holds the longest delay at the board's rate, sized in [`Board::new`].
    lines: [Box<[f32]>; BOARD_LINES],
    capacity: usize,
    lengths: [usize; BOARD_LINES],
    cursor: usize,
    /// The largest output sample of the last rendered block.
    peak: f32,
    gain: [f32; BOARD_LINES],
    lowpass: [f32; BOARD_LINES],
    pole: f32,
    input_hp: f32,
    hp_pole: f32,
    rate: f32,
    settings: (f32, f32),
}

impl Board {
    fn new(rate: f32) -> Self {
        let scale = rate / 48_000.;
        // Every rate keeps the network's ratios: the lines grow with it instead of being cut.
        let lengths = BOARD_DELAYS.map(|d| ((d * scale) as usize).max(1));
        let capacity = lengths.iter().max().copied().unwrap_or(1) + 1;
        let mut board = Self {
            lines: [(); BOARD_LINES].map(|_| vec![0.; capacity].into_boxed_slice()),
            capacity,
            lengths,
            cursor: 0,
            peak: 0.,
            gain: [0.; BOARD_LINES],
            lowpass: [0.; BOARD_LINES],
            pole: 0.,
            input_hp: 0.,
            hp_pole: 1. - (-std::f32::consts::TAU * 90. / rate).exp(),
            rate,
            settings: (0., 0.),
        };
        let defaults = UprightOptions::default();
        board.tune(defaults.tail, defaults.warmth_hz);
        board
    }

    /// Low-frequency decay time `tail` (the calibrated body has 0.45 s); the
    /// loop lowpass at `warmth_hz` shortens the top.
    fn tune(&mut self, tail: f32, warmth_hz: f32) {
        if self.settings == (tail, warmth_hz) {
            return;
        }
        self.settings = (tail, warmth_hz);
        let rate = self.rate;
        self.gain = self
            .lengths
            .map(|n| 10f32.powf(-3. * n as f32 / (tail.max(0.05) * rate)));
        let corner = warmth_hz.clamp(500., 0.45 * rate);
        self.pole = 1. - (-std::f32::consts::TAU * corner / rate).exp();
    }

    fn reset(&mut self) {
        for line in self.lines.iter_mut() {
            line.fill(0.);
        }
        self.lowpass = [0.; BOARD_LINES];
        self.input_hp = 0.;
        self.cursor = 0;
        self.peak = 0.;
    }

    /// Whether the board's tail has died away.
    fn is_silent(&self) -> bool {
        self.peak < BOARD_SILENCE
    }

    fn render(&mut self, send: &[f32], amount: f32, left: &mut [f32], right: &mut [f32]) {
        let capacity = self.capacity;
        self.peak = 0.;
        for ((&x, l), r) in send.iter().zip(left.iter_mut()).zip(right.iter_mut()) {
            self.input_hp += self.hp_pole * (x - self.input_hp);
            let x = (x - self.input_hp) * amount;
            let mut taps = [0f32; BOARD_LINES];
            for (i, tap) in taps.iter_mut().enumerate() {
                let read = (self.cursor + capacity - self.lengths[i]) % capacity;
                let y = self.lines[i][read] * self.gain[i];
                self.lowpass[i] += self.pole * (y - self.lowpass[i]);
                *tap = self.lowpass[i];
            }
            // Householder feedback: lossless and fully mixing.
            let sum: f32 = taps.iter().sum::<f32>() * (2. / BOARD_LINES as f32);
            for (i, &tap) in taps.iter().enumerate() {
                self.lines[i][self.cursor] = tap - sum + x;
            }
            self.cursor = (self.cursor + 1) % capacity;
            let out = [
                0.5 * (taps[0] - taps[2] + taps[4] - taps[6]),
                0.5 * (taps[1] - taps[3] + taps[5] - taps[7]),
            ];
            self.peak = self.peak.max(out[0].abs()).max(out[1].abs());
            *l += out[0];
            *r += out[1];
        }
    }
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
    strings: Strings,
    send: Box<[f32]>,
    resonance: Box<[f32]>,
    out: [Box<[f32]>; 2],
    pedals: [bool; 16],
    order: u64,
    last_key: u8,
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
            strings: Strings::new(rate, options.pedal_resonance),
            send: vec![0.; CHUNK].into_boxed_slice(),
            resonance: vec![0.; CHUNK].into_boxed_slice(),
            out: [(); 2].map(|_| vec![0.; CHUNK].into_boxed_slice()),
            pedals: [false; 16],
            order: 0,
            last_key: 60,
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

    pub fn reset(&mut self) {
        for v in self.voices.iter_mut() {
            v.gate = Gate::Free;
        }
        self.board.reset();
        self.strings.reset();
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

    /// Whether any voice, the sympathetic strings or the soundboard's tail still sounds.
    pub fn is_silent(&self) -> bool {
        self.voices.iter().all(|v| v.gate == Gate::Free)
            && !self.strings.active.contains(&true)
            && self.board.is_silent()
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

    /// Silences the matching voices within a few milliseconds, pedal or not.
    pub fn choke(&mut self, key: Option<u8>, id: Option<u32>, channel: Option<u8>) {
        let frames = (0.002 * self.rate) as u32;
        for v in self.voices.iter_mut() {
            if v.gate != Gate::Free && v.gate != Gate::Fading && matches(v, key, id, channel) {
                v.fade_out(frames);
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

    /// Adds the piano to both channels.
    pub fn render(&mut self, left: &mut [f32], right: &mut [f32]) {
        let frames = left.len().min(right.len());
        let mut start = 0;
        while start < frames {
            let end = (start + CHUNK).min(frames);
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
        let send = &mut self.send[..frames];
        send.fill(0.);
        let [l, r] = &mut self.out;
        let (l, r) = (&mut l[..frames], &mut r[..frames]);
        l.fill(0.);
        r.fill(0.);
        for v in self.voices.iter_mut() {
            if v.gate == Gate::Free {
                continue;
            }
            v.render(send, l, r);
            if v.finished() {
                v.gate = Gate::Free;
            }
        }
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
            self.strings.render(send, resonance, l, r);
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
        self.board.render(send, 1., l, r);
        let target = self.options.width;
        for (l, r) in l.iter_mut().zip(r.iter_mut()) {
            self.width += self.smooth * (target - self.width);
            let mid = 0.5 * (*l + *r);
            let side = 0.5 * (*l - *r) * self.width;
            let gain = OUTPUT_GAIN * self.options.gain;
            *l = ((mid + side) * gain).clamp(-1., 1.);
            *r = ((mid - side) * gain).clamp(-1., 1.);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(key: u8) -> Note {
        Note {
            channel: 0,
            key,
            id: NO_ID,
            velocity: 100,
        }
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
}
