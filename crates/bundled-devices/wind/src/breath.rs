use crate::{Controls, device::Wire::*};

pub struct Input {
    pub cc: [f32; 3],
    pub pressure: f32,
    pub coarse: [u8; 2],
    pub keys: [Option<f32>; 128],
    pub timeout: usize,
    pub bend: f32,
}
impl Default for Input {
    fn default() -> Self {
        Self {
            cc: [0.; 3],
            pressure: 0.,
            coarse: [0; 2],
            keys: [None; 128],
            timeout: 0,
            bend: 0.,
        }
    }
}
impl Input {
    pub fn read(&self, p: &Controls, key: u8, auto: impl FnOnce() -> f32) -> f32 {
        let air = match p[Source] as usize {
            0 if p[Controller] == 4. => self.keys[key as usize].unwrap_or_else(auto),
            0 if self.timeout == 0 => auto(),
            0 | 1 => match p[Controller] as usize {
                3 => self.pressure,
                4 => self.keys[key as usize].unwrap_or(0.),
                i => self.cc[i],
            },
            _ => p[Breath],
        };
        let air = air.clamp(0., 1.);
        if p[Curve] == 0.5 {
            air
        } else {
            air.powf(2_f32.powf(2. * p[Curve] - 1.))
        }
    }
    /// The automatic breath plays when no breath source is connected.
    pub fn automatic(&self, p: &Controls, key: u8) -> bool {
        p[Source] == 0.
            && if p[Controller] == 4. {
                self.keys[key as usize].is_none()
            } else {
                self.timeout == 0
            }
    }
}

/// Breath and breath-noise character of one measured instrument (#737). Rise
/// times, dynamics and noise come from the CC0 recordings in `profiles/`
/// (proposal "wind-breath", internal notes); the slur dips are calibrated
/// against the hybrid of spike #736.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Character {
    /// Breath at velocity 40 (p) and 110 (f).
    pub air: [f32; 2],
    /// Rise constant at p and f, in seconds: 1.2 time constants of the
    /// onset's exponential, its −30 to −3 dB span.
    pub rise: [f32; 2],
    /// Level trend of a held note, dB per second.
    pub trend: f32,
    /// Standard deviation of the slow level fluctuation at the default
    /// Breathing, in dB.
    pub drift: f32,
    /// Breath at the middle of a slur and the dip's length in seconds.
    pub dip: [f32; 2],
    /// Breath noise relative to the partial gain at Noise = 1, in dB.
    pub noise: f32,
    /// Corner (Hz) and Q of the noise's second-order low-pass.
    pub corner: f32,
    pub q: f32,
    /// Flat noise floor added to the low-pass, in dB.
    pub floor: f32,
}
const fn family(
    air: [f32; 2],
    rise_ms: [f32; 2],
    trend: f32,
    drift: f32,
    brass: bool,
    noise: [f32; 4],
) -> Character {
    Character {
        air,
        rise: [rise_ms[0] * 0.001, rise_ms[1] * 0.001],
        trend,
        drift,
        dip: if brass { [0.3, 0.045] } else { [0.85, 0.025] },
        noise: noise[0],
        corner: noise[1],
        q: noise[2],
        floor: noise[3],
    }
}
const REED: [f32; 2] = [0.25, 0.95];
const BRASS: [f32; 2] = [0.3, 0.94];
/// In the source order of `bore::sources`: clarinet, tenor sax, bassoon, oboe,
/// trumpet, trombone, horn, tuba, flute. The rise constants are calibrated so
/// the rendered note passes from −30 to −3 dB in the times measured on the
/// recordings (the proposal's for clarinet, sax, flute and trumpet, the same
/// measurement for the others; listed in the tests): the tongue's attack and
/// the reed's threshold shorten the measured span. The fluctuation is set so
/// a held f note varies like its recording, 0.4–0.75 dB after detrending.
/// Noise: level, corner, Q and floor, fitted to the recordings' inter-harmonic
/// band levels at 0.7, 3.2, 7 and 14 kHz.
const FAMILIES: [Character; 9] = [
    family(
        REED,
        [145., 70.],
        -0.5,
        0.33,
        false,
        [-23.2, 4679., 0.5, -16.],
    ),
    family(
        REED,
        [67., 27.],
        -0.5,
        0.19,
        false,
        [-25.2, 3945., 0.3, -24.],
    ),
    family(
        REED,
        [112., 50.],
        -0.3,
        0.29,
        false,
        [-34., 3418., 0.7, -32.],
    ),
    family(
        REED,
        [64., 74.],
        -0.4,
        0.39,
        false,
        [-38.6, 4326., 0.9, -14.],
    ),
    family(
        BRASS,
        [41., 50.],
        -0.35,
        0.55,
        true,
        [-14.9, 2309., 1.3, -32.],
    ),
    family(
        BRASS,
        [99., 103.],
        -0.35,
        0.56,
        true,
        [-15.6, 1442., 0.7, -36.],
    ),
    family(
        BRASS,
        [103., 94.],
        -0.5,
        0.64,
        true,
        [-29., 1139., 2.5, -42.],
    ),
    family(
        BRASS,
        [85., 199.],
        -0.5,
        0.4,
        true,
        [-17.1, 1687., 2.5, -44.],
    ),
    family(
        REED,
        [184., 79.],
        -0.3,
        0.62,
        false,
        [-28.8, 5474., 0.5, -14.],
    ),
];
impl Character {
    /// Blend the two measured instruments the geometry sits between.
    pub fn of(p: &Controls) -> Self {
        let (a, b, u) = crate::bore::sources(p);
        let (a, b) = (FAMILIES[a], FAMILIES[b]);
        let mix = |x: f32, y: f32| x + u * (y - x);
        let pair = |x: [f32; 2], y: [f32; 2]| [mix(x[0], y[0]), mix(x[1], y[1])];
        Self {
            air: pair(a.air, b.air),
            rise: pair(a.rise, b.rise),
            trend: mix(a.trend, b.trend),
            drift: mix(a.drift, b.drift),
            dip: pair(a.dip, b.dip),
            noise: mix(a.noise, b.noise),
            corner: a.corner * (b.corner / a.corner).powf(u),
            q: mix(a.q, b.q),
            floor: mix(a.floor, b.floor),
        }
    }
}

/// Velocities that reach the recorded p and f breath.
const SOFT: f32 = 40. / 127.;
const LOUD: f32 = 110. / 127.;
/// The trend stops after this many dB so long pads keep their level.
const TREND_LIMIT: f32 = -3.;
/// Knots per second of the slow fluctuation: its power lies below 4 Hz.
const KNOTS: f32 = 8.;
/// Catmull-Rom interpolation of uniform knots in [−1, 1) has a mean variance
/// of 0.814 / 3; this scales it to a unit standard deviation.
const UNIT: f32 = 1.919;
/// Standard deviation of each note's level offset, in dB.
const SCATTER: f32 = 0.4;
/// The previous note's level offset fades out over this time at a slur.
const HANDOVER: f32 = 0.04;
/// Length of the breath's fade after the note-off.
pub const RELEASE: f32 = 0.07;

/// Uniform in [−1, 1) for (seed, index): a counter-based hash, so the breath
/// depends only on the voice's seed and its time, never on how often the
/// control clock asked for it.
fn uniform(seed: u32, index: u32) -> f32 {
    let mut h = seed ^ index.wrapping_mul(0x9e37_79b9);
    h ^= h >> 16;
    h = h.wrapping_mul(0x85eb_ca6b);
    h ^= h >> 13;
    h = h.wrapping_mul(0xc2b2_ae35);
    h ^= h >> 16;
    h as i32 as f32 / 2_147_483_648.
}
/// Band-limited random fluctuation with unit standard deviation.
pub fn wander(seed: u32, t: f32) -> f32 {
    let x = t.max(0.) * KNOTS;
    let k = x as u32;
    let f = x - k as f32;
    let [a, b, c, d] = std::array::from_fn(|i| uniform(seed, k + i as u32));
    let spline =
        b + 0.5 * f * (c - a + f * (2. * a - 5. * b + 4. * c - d + f * (3. * (b - c) + d - a)));
    UNIT * spline
}
/// A note's level offset in dB: the sum of three uniforms has the scatter as
/// its standard deviation and stays within three times it.
fn scatter(seed: u32, note: u32) -> f32 {
    let index = note.wrapping_mul(3).wrapping_add(0x8000_0000);
    SCATTER * (0..3).map(|i| uniform(seed, index + i)).sum::<f32>()
}
fn db(x: f32) -> f32 {
    10_f32.powf(x * 0.05)
}

/// The automatic breath of one voice. Its random parts come from the voice's
/// seed, so a render is reproducible and independent of the host block size.
#[derive(Clone, Copy)]
pub struct Automatic {
    seed: u32,
    note: u32,
    /// Seconds into the voice when the current note started.
    onset: f32,
    slurred: bool,
    /// Level offsets (dB) of the current and the previous note.
    offset: f32,
    previous: f32,
}
impl Automatic {
    pub fn new(seed: u32) -> Self {
        Self {
            seed,
            note: 0,
            onset: 0.,
            slurred: false,
            offset: scatter(seed, 0),
            previous: 0.,
        }
    }
    fn offset(&self, t: f32) -> f32 {
        let fade = (-(t - self.onset).max(0.) / HANDOVER).exp();
        self.offset + (self.previous - self.offset) * fade
    }
    /// A slur keeps the breath and gives the new note its own level.
    pub fn slur(&mut self, t: f32) {
        self.previous = self.offset(t);
        self.note = self.note.wrapping_add(1);
        self.offset = scatter(self.seed, self.note);
        self.onset = t;
        self.slurred = true;
    }
    /// Breath for velocity `v` (0–1) at `t` seconds into the voice.
    pub fn level(&self, p: &Controls, c: &Character, v: f32, t: f32) -> f32 {
        let u = ((v - SOFT) / (LOUD - SOFT)).clamp(0., 1.);
        let middle = 0.5 * (c.air[0] + c.air[1]);
        let base = middle + p[Dynamics] * (u - 0.5) * (c.air[1] - c.air[0]);
        let rise = c.rise[0] + u * (c.rise[1] - c.rise[0]);
        // 1 − e^(−t/τ) passes −30 dB at 0.03 τ and −3 dB at 1.23 τ.
        let onset = 1. - (-1.2 * t / rise).exp();
        let accent = (v - 0.6).max(0.) * 0.3 * (-t / 0.09).exp();
        let s = ((t - 0.6) / 1.8).clamp(0., 1.);
        let swell = 0.48 * p[Swell] * s * s * (3. - 2. * s);
        let drift = 2. * p[Breathing] * c.drift * wander(self.seed, t);
        let trend = (c.trend * t).max(TREND_LIMIT);
        let since = t - self.onset;
        let dip = if self.slurred && since < c.dip[1] {
            let w = (std::f32::consts::PI * since / c.dip[1]).sin();
            1. - (1. - c.dip[0]) * w * w
        } else {
            1.
        };
        base * onset * (1. + accent + swell) * dip * db(drift + trend + self.offset(t))
    }
}

/// Coefficients `[b0, b1, b2, a1, a2]` of the breath-noise filter: a low-pass
/// plus a flat floor at the measured level, for uniform white noise in
/// [−1, 1). The spectral density stays the same at every sample rate.
pub fn noise_filter(c: &Character, sr: f32) -> [f32; 5] {
    let w = std::f32::consts::TAU * c.corner.min(0.45 * sr) / sr;
    let (sin, cos) = w.sin_cos();
    let alpha = sin / (2. * c.q);
    let a1 = -2. * cos / (1. + alpha);
    let a2 = (1. - alpha) / (1. + alpha);
    let low = 0.5 * (1. - cos) / (1. + alpha);
    let floor = db(c.floor);
    let level = db(c.noise) * (sr / 48000.).sqrt();
    [
        level * (low + floor),
        level * (2. * low + floor * a1),
        level * (low + floor * a2),
        a1,
        a2,
    ]
}
