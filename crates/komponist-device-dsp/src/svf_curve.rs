//! The magnitude response of a state-variable filter as plain `f64` math (#472), for the generic
//! filter graph (`graph::filter`).
//!
//! It models the SVF of `klang_dsp::svf` (Hexa's voice filter): one 2-pole stage for 12 dB/oct,
//! and for 24 dB/oct a Butterworth stage (Q 0.707) before the resonant one. The response is the
//! analog prototype's. The digital SVF (a bilinear transform with the cutoff prewarped) follows it
//! within a fraction of a dB up to about a tenth of its sample rate and falls faster towards
//! Nyquist; Hexa runs its filter at twice the device's rate, so the graph's 20 kHz edge is the
//! only place where the two part visibly.

use core::f64::consts::FRAC_1_SQRT_2;

/// Filter type: off, a flat line (the slot `type` of `graph::filter`).
pub const OFF: u32 = 0;
/// Filter type: low-pass.
pub const LOW_PASS: u32 = 1;
/// Filter type: band-pass, unity gain at the centre frequency.
pub const BAND_PASS: u32 = 2;
/// Filter type: high-pass.
pub const HIGH_PASS: u32 = 3;
/// Filter type: notch.
pub const NOTCH: u32 = 4;

/// Slope: one 2-pole stage, 12 dB/oct (the slot `slope`).
pub const SLOPE_12: u32 = 0;
/// Slope: two stages, 24 dB/oct.
pub const SLOPE_24: u32 = 1;

/// The Q of resonance 0 (no peak) and of resonance 1 (the edge of self-oscillation), as Hexa's
/// voice filter maps them.
pub const MIN_Q: f64 = FRAC_1_SQRT_2;
/// See [`MIN_Q`].
pub const MAX_Q: f64 = 25.0;

/// Lowest cutoff the SVF accepts, in Hz (`klang_dsp::svf::MIN_WARP_HZ`).
const MIN_CUTOFF: f64 = 10.0;
/// The smallest magnitude reported (−180 dB): the notch's centre is exactly zero.
const FLOOR: f64 = 1e-9;

/// The Q for a resonance of 0–1: exponential from [`MIN_Q`] to [`MAX_Q`].
pub fn q_of(resonance: f64) -> f64 {
    MIN_Q * (MAX_Q / MIN_Q).powf(resonance.clamp(0.0, 1.0))
}

/// The magnitude of one 2-pole stage of `kind` at the frequency ratio `r` (frequency over cutoff)
/// with quality `q`.
fn stage(r: f64, q: f64, kind: u32) -> f64 {
    let den = ((1.0 - r * r).powi(2) + (r / q).powi(2)).sqrt();
    match kind {
        LOW_PASS => 1.0 / den,
        BAND_PASS => (r / q) / den,
        HIGH_PASS => r * r / den,
        NOTCH => (1.0 - r * r).abs() / den,
        _ => 1.0,
    }
}

/// The gain in dB at `hz` of the filter `kind` ([`OFF`] … [`NOTCH`]) with `slope` ([`SLOPE_12`] or
/// [`SLOPE_24`]), `cutoff` in Hz and `resonance` 0–1. Values between the constants round to the
/// nearest; unknown types are off.
pub fn response_db(hz: f64, cutoff: f64, resonance: f64, kind: f64, slope: f64) -> f64 {
    let kind = kind.round().max(0.0) as u32;
    if !(LOW_PASS..=NOTCH).contains(&kind) {
        return 0.0;
    }
    let r = hz.max(0.0) / cutoff.max(MIN_CUTOFF);
    let q = q_of(resonance);
    let mut mag = stage(r, q, kind);
    if slope.round() as u32 == SLOPE_24 {
        mag *= stage(r, MIN_Q, kind);
    }
    20.0 * mag.max(FLOOR).log10()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(hz: f64, kind: u32, slope: u32, resonance: f64) -> f64 {
        response_db(hz, 1000.0, resonance, f64::from(kind), f64::from(slope))
    }

    #[test]
    fn off_is_flat() {
        for hz in [20.0, 1000.0, 20_000.0] {
            assert_eq!(at(hz, OFF, SLOPE_24, 1.0), 0.0);
        }
    }

    #[test]
    fn low_pass_falls_twice_as_steep_at_24_db() {
        assert!(at(50.0, LOW_PASS, SLOPE_12, 0.0).abs() < 0.1);
        assert!((at(1000.0, LOW_PASS, SLOPE_12, 0.0) + 3.01).abs() < 0.05);
        let (a, b) = (
            at(4000.0, LOW_PASS, SLOPE_12, 0.0),
            at(8000.0, LOW_PASS, SLOPE_12, 0.0),
        );
        assert!((a - b - 12.0).abs() < 1.5, "{a} {b}");
        let (a, b) = (
            at(4000.0, LOW_PASS, SLOPE_24, 0.0),
            at(8000.0, LOW_PASS, SLOPE_24, 0.0),
        );
        assert!((a - b - 24.0).abs() < 3.0, "{a} {b}");
    }

    #[test]
    fn band_pass_peaks_at_unity_and_the_notch_removes_the_centre() {
        assert!(at(1000.0, BAND_PASS, SLOPE_12, 0.5).abs() < 1e-9);
        assert!(at(1000.0, BAND_PASS, SLOPE_24, 0.5).abs() < 1e-9);
        assert!(at(100.0, BAND_PASS, SLOPE_24, 0.5) < at(100.0, BAND_PASS, SLOPE_12, 0.5));
        assert!(at(1000.0, NOTCH, SLOPE_12, 0.0) < -100.0);
        assert!(at(50.0, NOTCH, SLOPE_12, 0.0).abs() < 0.1);
        assert!(at(16_000.0, NOTCH, SLOPE_24, 0.0).abs() < 0.5);
    }

    #[test]
    fn high_pass_mirrors_the_low_pass() {
        assert!(at(16_000.0, HIGH_PASS, SLOPE_12, 0.0).abs() < 0.2);
        assert!(at(125.0, HIGH_PASS, SLOPE_12, 0.0) < -35.0);
        assert!(at(125.0, HIGH_PASS, SLOPE_24, 0.0) < -70.0);
    }

    #[test]
    fn resonance_raises_a_peak_of_about_q() {
        let peak = at(1000.0, LOW_PASS, SLOPE_12, 1.0);
        assert!((peak - 20.0 * MAX_Q.log10()).abs() < 0.1, "{peak}");
        // At 24 dB the Butterworth stage takes its 3 dB off the peak.
        let peak = at(1000.0, LOW_PASS, SLOPE_24, 1.0);
        assert!((peak - 20.0 * MAX_Q.log10() + 3.01).abs() < 0.1, "{peak}");
    }
}
