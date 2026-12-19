//! One struck string: its partials as decaying phasors, the strike's brightness and the knock.

use super::options::UprightOptions;
use super::tuning::Tuning;
use super::{
    CULL_FLOOR, CULL_INTERVAL, FIRST_UNDAMPED, GROUPS, Gate, LANES, Lane, NO_ID, Note, hash, lerp,
};
use crate::upright_table::{ABSENT, FAST_T60, Layer, PARTIALS, SLOW_T60, TABLE};

/// Velocities that the three recorded layers stand for.
const LAYER_VELOCITY: [f32; 3] = [40., 80., 120.];
/// Strike boost above STRIKE_HZ at full velocity (linear, on top of 1), and
/// its time constant.
const STRIKE: f32 = 5.0;
const STRIKE_TAU: f32 = 0.025;
const STRIKE_HZ: f32 = 3000.;
/// Onset build-up time at C4 (seconds); it halves every 30 semitones up.
const RISE: f32 = 0.01;
/// Spread of the partials' start phases, 0 (all in phase) … 1 (any phase).
const PHASE_SPREAD: f32 = 1.;
/// Partials 1 … 16 drive the phantom partials.
const PHANTOM_GROUPS: usize = 2;
/// Phantom strength at `phantom` = 1 over the keys, in dB of the table's
/// absolute units: matched to the phantom band of the reference at partials
/// 12 … 24 (engine notes, phantom_cmp.py). Faded out from C4 to E5.
const PHANTOM_DB: [(f32, f32); 5] = [(24., -9.), (36., 0.), (48., 2.), (60., -7.), (76., -7.)];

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

pub(super) struct Voice {
    pub(super) gate: Gate,
    pub(super) channel: u8,
    pub(super) key: u8,
    pub(super) id: u32,
    pub(super) order: u64,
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
    pub(super) fade: u32,
    pub(super) fade_len: u32,
    // Strike: the high partials start brighter than the table's 50 ms levels
    // and lose that within tens of milliseconds. A decaying boost of the
    // voice above STRIKE_HZ (two one-pole highpasses) adds it back.
    strike: f32,
    strike_decay: f32,
    strike_frames: u32,
    strike_pole: f32,
    strike_lp: [f32; 2],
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
    pub(super) fn new() -> Self {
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

    /// Strikes `note`: tunes the voice to its key, voices its partials for the velocity and
    /// starts the attack and the knock. `order` counts the strikes and seeds the knock's noise.
    pub(super) fn start(&mut self, rate: f32, note: Note, order: u64, options: &UprightOptions) {
        let tuning = calculate_tuning(note.key, options);
        let velocity = calculate_velocity_response(note.velocity, options);
        let layers = interpolate_layers(&tuning.string, velocity.layer);
        let k = f32::from(note.key);
        // Voicing in dB per octave of partial number: the hammer's hardness
        // (more at loud strikes), the register character and the practice felt.
        let register = ((k - 64.5) / 43.5).clamp(-1., 1.);
        let blow = Blow {
            key: note.key,
            tilt: options.hardness_db * (0.4 + 0.6 * velocity.strength())
                + options.character_db * register
                - 9. * options.felt,
            muffle: -6. * options.felt,
            tuning,
            velocity,
        };
        let strongest = self.initialize_partials(rate, &blow, &layers, options);
        self.initialize_attack(rate, &blow, options);
        self.initialize_mechanical_noise(rate, &blow, order, strongest, options);
        self.gate = Gate::Held;
        self.channel = note.channel;
        self.key = note.key;
        self.id = note.id;
        self.order = order;
        self.damped = false;
        self.fade = 0;
        self.since_cull = 0;
    }

    /// Sets up the phasors of every partial below the ceiling and above the table's floor, and
    /// the phantom partials; returns the strongest partial's amplitude.
    fn initialize_partials(
        &mut self,
        rate: f32,
        blow: &Blow,
        layers: &Layers,
        options: &UprightOptions,
    ) -> f32 {
        let key = blow.key;
        let k = f32::from(key);
        let tuning = &blow.tuning.string;
        let ceiling = (0.45 * rate).min(18_000.);
        let damper_t60 = lerp(0.45, 0.12, ((k - 21.) / 63.).clamp(0., 1.)) * options.damper_time;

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
        // Give the bass more body and sustain through C3, tapering to the
        // recorded voicing at C4. Both decay stages slow by the same factor.
        let bass = ((60. - k) / 12.).clamp(0., 1.);
        let decay = (1. + 0.25 * bass) * blow.tuning.decay;
        let coupling_db = options.coupling_db + 2. * bass;
        let mut strongest = 0f32;
        for n in 0..PARTIALS {
            let m = (n + 1) as f32;
            let freq = tuning.partial(n);
            let level = layers.mix(|t, n| t.level[n], n)
                + blow.velocity.below
                + blow.tilt * m.log2()
                + blow.muffle;
            if freq >= ceiling || level <= ABSENT + 1. {
                continue;
            }
            // Keep the low fundamentals and upper attack below the extra
            // 2.5 dB presence boost on the middle partials.
            let presence =
                ((freq - 180.) / 550.).clamp(0., 1.) * ((4500. - freq) / 2000.).clamp(0., 1.);
            let boost = bass * (1.5 + 2.5 * presence);
            let amp = 10f32.powf((level + boost) / 20.);
            strongest = strongest.max(amp);
            let slow_share = 10f32
                .powf((layers.mix(|t, n| t.slow[n], n) + coupling_db) / 10.)
                .min(0.98);
            let sigma_fast = 6.91 / (decay * tuning.t60(&FAST_T60, n));
            let sigma_slow = 6.91 / (decay * tuning.t60(&SLOW_T60, n));
            if n < PHANTOM_GROUPS * LANES && freq < phantom_ceiling {
                self.phantom_weight[n / LANES][n % LANES] = 1.;
            }
            // The table holds levels 50 ms after the strike; start earlier.
            let fast_amp = amp * (1. - slow_share).sqrt() * (sigma_fast * 0.05).exp();
            let slow_amp = amp * slow_share.sqrt() * (sigma_slow * 0.05).exp();
            let detune = blow.tuning.unison_cents * (0.4 + 1.2 * hash(u32::from(key), n as u32));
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
        strongest
    }

    /// Felt contact: longer in the bass and for soft blows. The sound also
    /// builds up over the first periods (the recordings take about 15 ms
    /// on C1, 8 ms on C4 and 3 ms on C7 to reach their level); starting at
    /// full level gave the bass a hard peak. The strike's brightness decays on top.
    fn initialize_attack(&mut self, rate: f32, blow: &Blow, options: &UprightOptions) {
        let k = f32::from(blow.key);
        let v = blow.velocity.strength();
        let contact =
            0.0025 * 2f32.powf(-(k - 60.) / 36.) * (1.3 - 0.6 * v) * (1. + 2. * options.felt);
        let rise = RISE * 2f32.powf(-(k - 60.) / 30.);
        self.attack = 0;
        self.attack_len = (contact.max(rise) * rate).max(2.) as u32;
        self.strike = STRIKE * v * v * (1. - 0.8 * options.felt) * 10f32.powf(blow.tilt / 20.);
        self.strike_decay = (-1. / (STRIKE_TAU * rate)).exp();
        self.strike_frames = (6. * STRIKE_TAU * rate) as u32;
        self.strike_pole = 1. - (-std::f32::consts::TAU * STRIKE_HZ / rate).exp();
        self.strike_lp = [0.; 2];
    }

    /// The knock of hammer and key: a noise burst seeded by `order` and two body resonances,
    /// scaled by the strongest partial.
    fn initialize_mechanical_noise(
        &mut self,
        rate: f32,
        blow: &Blow,
        order: u64,
        strongest: f32,
        options: &UprightOptions,
    ) {
        let k = f32::from(blow.key);
        let v = blow.velocity.strength();
        self.noise = hash(u32::from(blow.key), order as u32).to_bits() | 1;
        self.burst = 1.;
        self.burst_decay = (-1. / (0.003 * rate)).exp();
        self.burst_pole = 1. - (-std::f32::consts::TAU * 2500. / rate).exp();
        self.burst_lp = 0.;
        let f0 = blow.tuning.string.f0;
        let thump = 95. + 0.6 * (f0 - 95.).clamp(0., 120.);
        self.knock = [
            Resonator::new(rate, thump, 0.07, 1.),
            Resonator::new(rate, 410., 0.035, 0.6),
        ];
        self.knock_frames = (0.25 * rate) as u32;
        // The key and action thump does not shrink with the strings' level.
        self.knock_gain = options.knock * strongest * 0.35 * v * 2f32.powf((k - 60.) / 24.).max(1.);
    }

    pub(super) fn set_damped(&mut self, damped: bool) {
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

    pub(super) fn fade_out(&mut self, frames: u32) {
        self.gate = Gate::Fading;
        self.fade = frames.max(1);
        self.fade_len = self.fade;
    }

    /// Ends the voice within `frames`: a fade starts, or a running longer one is shortened from
    /// the gain it has reached (its gain is `fade / fade_len`), so the level never jumps up.
    pub(super) fn fade_within(&mut self, frames: u32) {
        let frames = frames.max(1);
        if self.gate != Gate::Fading {
            self.fade_out(frames);
        } else if self.fade > frames {
            let len = u64::from(frames) * u64::from(self.fade_len) / u64::from(self.fade);
            self.fade_len = (len as u32).max(frames);
            self.fade = frames;
        }
    }

    pub(super) fn finished(&self) -> bool {
        self.live_len == 0 && self.knock_frames == 0
    }

    /// All strings radiate from the same centred source.
    pub(super) fn render(&mut self, send: &mut [f32]) {
        for s in send.iter_mut() {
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

/// A key's string with its own small faults, and the decay that goes with them.
struct KeyTuning {
    string: Tuning,
    /// Detuning of the slow stage against the fast stage, in cents.
    unison_cents: f32,
    /// Factor on the string's decay times.
    decay: f32,
}

/// The string of `key` as this piano has it: each key keeps its own small faults of tuning,
/// unison and decay (`age`), and `stiffness` scales its inharmonicity.
fn calculate_tuning(key: u8, options: &UprightOptions) -> KeyTuning {
    let mut tuning = Tuning::new(key);
    let worn = |salt: u32| 2. * hash(u32::from(key) + salt, 7) - 1.;
    let offset = 2f32.powf(options.age * 6. * worn(2000) / 1200.);
    tuning.inharmonicity *= options.stiffness;
    tuning.base = tuning.f0 * offset / (1. + tuning.inharmonicity).sqrt();
    KeyTuning {
        string: tuning,
        unison_cents: options.unison_cents * (1. + 2.5 * options.age * worn(3000).abs()),
        decay: options.decay * (1. - 0.3 * options.age * worn(4000).abs()),
    }
}

/// How hard a key is struck, after the velocity response.
struct Velocity {
    /// The shaped velocity, 0 … 127.
    velocity: f32,
    /// The position between the three recorded layers, 0 … 2.
    layer: f32,
    /// Extra level below the softest layer, in dB.
    below: f32,
}

impl Velocity {
    /// The shaped velocity, 0 … 1.
    fn strength(&self) -> f32 {
        self.velocity / 127.
    }
}

/// The velocity response, then the position between the dynamic layers and
/// extra level below the softest.
fn calculate_velocity_response(velocity: u8, options: &UprightOptions) -> Velocity {
    let shaped = (f32::from(velocity.max(1)) / 127.).powf(options.velocity_exponent);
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
    Velocity {
        velocity: vel,
        layer: u.clamp(0., 2.),
        below,
    }
}

/// The four table entries around a key and a velocity, and the weights between them.
struct Layers {
    /// Lower key at the lower and upper layer, then the upper key at both.
    corners: [&'static Layer; 4],
    /// Weight of the upper layer.
    wl: f32,
    /// Weight of the upper key.
    wk: f32,
}

impl Layers {
    /// The value `pick` reads for partial `n`, interpolated between layers, then keys.
    fn mix(&self, pick: fn(&Layer, usize) -> f32, n: usize) -> f32 {
        let [a, b, c, d] = self.corners;
        lerp(
            lerp(pick(a, n), pick(b, n), self.wl),
            lerp(pick(c, n), pick(d, n), self.wl),
            self.wk,
        )
    }
}

/// The table entries a key with `tuning` reads at the position `layer` between the layers.
fn interpolate_layers(tuning: &Tuning, layer: f32) -> Layers {
    let l = (layer as usize).min(1);
    let corner = |key: usize, layer: usize| -> &'static Layer { &TABLE[key][layer] };
    Layers {
        corners: [
            corner(tuning.lower_index, l),
            corner(tuning.lower_index, l + 1),
            corner(tuning.upper_index, l),
            corner(tuning.upper_index, l + 1),
        ],
        wl: layer - l as f32,
        wk: tuning.key_weight,
    }
}

/// What a strike starts from: the key, its tuning, the velocity and the voicing.
struct Blow {
    key: u8,
    tuning: KeyTuning,
    velocity: Velocity,
    /// Voicing in dB per octave of partial number.
    tilt: f32,
    /// The practice felt's level drop, in dB.
    muffle: f32,
}
