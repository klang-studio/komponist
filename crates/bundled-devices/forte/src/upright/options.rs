//! The upright's settings.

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
