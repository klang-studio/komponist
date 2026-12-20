//! Resynthesis of recorded drums and cymbals (concept §4.3, §4.5, §4.11; spike round 4, approach
//! B, and round 5, variant b, internal notes): sinusoids plus noise, SMS style, the sinusoids
//! played by a modal bank. The crash, the toms and the solo clap play this way.
//!
//! Analysis of one recording (one velocity layer, non-RT, at the store's first load):
//! - partial frequencies from a long STFT (16384-sample Hann, zero-padded to 32768) averaged over
//!   the first seconds, peaks at least 3 dB above their third-octave median;
//! - each partial's power traced on a tracking STFT and fitted with one or two exponential slopes
//!   (a fast early decay and a long tail: a hinge fit in dB);
//! - the residual: third-octave band power of the recording minus the modelled power of the kept
//!   partials, minus the recording's noise floor, at 32 time breakpoints;
//! - the first milliseconds of the recording as the attack transient, and for drums the pitch
//!   glide of the strongest low partial.
//!
//! A [`Model`] of one articulation merges the layers (partials matched by frequency), keeps the
//! strongest N partials and interpolates amplitudes (dB) and decay times (log) between layers by
//! velocity. A [`Voice`] plays it: one bank mode per slope (strikes add, as on the instrument),
//! excited by a short contact pulse with its spectrum divided out, 23 band-pass noise bands driven
//! by the residual envelopes, and the recorded transient crossfaded into the synthesis. A voice
//! never allocates after [`Voice::new`].
//!
//! `analysis` turns a recording into a layer, `model` merges the layers, `voice` plays a model and
//! `noise` holds its noise bands.

mod analysis;
mod model;
mod noise;
mod voice;

pub use analysis::{ANALYSIS_RATE, analyse, to_48k, trim_onset};
pub use model::Model;
pub use voice::{Controls, Voice};

use crate::exciter::Contact;

/// Third-octave centres of the residual noise bands (Hz).
pub const BANDS: [f32; NB] = [
    125.0, 160.0, 200.0, 250.0, 315.0, 400.0, 500.0, 630.0, 800.0, 1000.0, 1250.0, 1600.0, 2000.0,
    2500.0, 3150.0, 4000.0, 5000.0, 6300.0, 8000.0, 10000.0, 12500.0, 16000.0, 20000.0,
];
pub const NB: usize = 23;
/// Residual envelope breakpoints (ms).
pub const BP_MS: [f32; NBP] = [
    0.0, 5.0, 10.0, 15.0, 20.0, 30.0, 40.0, 60.0, 80.0, 100.0, 130.0, 160.0, 200.0, 250.0, 320.0,
    400.0, 500.0, 650.0, 800.0, 1000.0, 1300.0, 1600.0, 2000.0, 2500.0, 3200.0, 4000.0, 5000.0,
    6500.0, 8000.0, 10000.0, 13000.0, 16000.0,
];
pub const NBP: usize = 32;
/// Band power below which the residual is silent (−140 dB).
const NOISE_FLOOR: f32 = 1e-14;
/// From this time (s) on the residual comes from the high-resolution tracking STFT.
const LONG_T: f32 = 0.2;
/// The energy that sets a strike's level is measured over this time (s).
const ENERGY_T: f32 = 2.0;
/// The contact pulse at full velocity (stick on metal or head, spike: 0.12 ms).
const CONTACT: Contact = Contact::new(1.5, 0.000_12);
/// Strikes whose noise and transient sound at once; a further one replaces the oldest.
const EVENTS: usize = 4;

/// Analysis settings: cymbals (round 4), drums and claps (round 5).
#[derive(Clone, Copy, Debug)]
pub struct Cfg {
    /// Lowest partial frequency (Hz).
    pub f_lo: f32,
    /// Tracking STFT length (samples).
    pub nt: usize,
    /// Seconds averaged for the partial frequencies.
    pub freq_secs: f32,
    /// Recorded transient length and its crossfade into the synthesis (s).
    pub trans: f32,
    pub fade: (f32, f32),
    /// Measure and play a pitch glide (drum heads: tension rises with amplitude).
    pub glide: bool,
    /// The frequency window starts here (s): after a drum's pitch glide, so a gliding partial
    /// gives one sharp peak instead of a smear.
    pub freq_start: f32,
    /// Relative tolerance for matching partials across layers (a glide moves them by a few %).
    pub merge_tol: f32,
    /// Fit the partial traces with the noise floor subtracted (short drum decays reach the floor
    /// within the file; a floor left in flattens the late slope).
    pub sub_floor: bool,
    /// Partials fade in with the residual behind the recorded transient instead of sounding from
    /// the strike on (claps: a transient that holds the whole burst).
    pub ramp_partials: bool,
}

/// Crash (round 4 B): partials from 110 Hz, 16384 tracking window, frequencies over 2 s.
pub const CYMBAL: Cfg = Cfg {
    f_lo: 110.0,
    nt: 16384,
    freq_secs: 2.0,
    trans: 0.02,
    fade: (0.005, 0.02),
    glide: false,
    freq_start: 0.0,
    merge_tol: 0.001,
    sub_floor: false,
    ramp_partials: false,
};

/// Toms (round 5 b): partials down to 35 Hz, an 8192 tracking window (the 22″ fundamental and its
/// (1,1) mode 22 Hz apart stay separate), frequencies over the first 0.6 s after the glide.
pub const DRUM: Cfg = Cfg {
    f_lo: 35.0,
    nt: 8192,
    freq_secs: 0.6,
    trans: 0.02,
    fade: (0.005, 0.02),
    glide: true,
    freq_start: 0.08,
    merge_tol: 0.04,
    sub_floor: true,
    ramp_partials: false,
};

/// Solo clap (round 5 b): a 40 ms recorded burst, crossing into partials and noise from
/// 20 to 40 ms on the recording's clock.
pub const CLAP: Cfg = Cfg {
    f_lo: 300.0,
    nt: 2048,
    freq_secs: 0.2,
    trans: 0.04,
    fade: (0.02, 0.04),
    glide: false,
    freq_start: 0.0,
    merge_tol: 0.01,
    sub_floor: true,
    ramp_partials: true,
};

/// One partial: frequency and two decaying components (amplitude, T60). `a_fast == 0` for a
/// single slope.
#[derive(Clone, Copy, Debug, Default)]
pub struct Fit {
    pub f: f32,
    pub a_fast: f32,
    pub t60_fast: f32,
    pub a_slow: f32,
    pub t60_slow: f32,
}

impl Fit {
    /// Integral of the power.
    pub(super) fn energy(&self) -> f32 {
        (self.a_fast * self.a_fast * self.t60_fast + self.a_slow * self.a_slow * self.t60_slow)
            / (4.0 * 6.9078)
    }

    /// Power at time `t` (components summed incoherently).
    pub(super) fn power(&self, t: f32) -> f32 {
        let c = |a: f32, t60: f32| {
            if a > 0.0 {
                0.5 * a * a * (-2.0 * 6.9078 * t / t60).exp()
            } else {
                0.0
            }
        };
        c(self.a_fast, self.t60_fast) + c(self.a_slow, self.t60_slow)
    }
}

/// The median of `v` (0 when empty).
fn median(mut v: Vec<f32>) -> f32 {
    if v.is_empty() {
        return 0.0;
    }
    v.sort_by(f32::total_cmp);
    v[v.len() / 2]
}
