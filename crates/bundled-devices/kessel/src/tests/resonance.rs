//! The sympathetic resonance: kick into toms and snare.

use super::*;

/// Only tom 1 can be heard, resonating with the kick: every other part's level at −24 dB (muted;
/// the kick still excites the toms before its level), no room or overheads, full resonance, all
/// models acoustic.
fn tom1_resonating(tune: f64) -> Engine {
    let mut set = every_model(0.0);
    set.extend([
        ("kit_room", 0.0),
        ("kit_overheads", -24.0),
        ("kit_resonance", 1.0),
        ("kick_level", -24.0),
        ("snare_level", -24.0),
        ("tom2_level", -24.0),
        ("tom3_level", -24.0),
        ("tom1_tune", tune),
    ]);
    engine_with(RATE, &set)
}

/// A kick-only phrase: four hits, 250 ms apart (mono).
fn kick_phrase(e: &mut Engine) -> Vec<f32> {
    let mut out = Vec::new();
    for vel in [120, 90, 127, 70] {
        out.extend(strike(e, Art::Kick, vel, 12_000));
    }
    out
}

/// A tom that was never struck resonates at its current tuning (F13): tom 1 at 0 and at +12
/// semitones, excited only by the kick, rings an octave apart (its fundamental, 95.5 Hz at 0,
/// within 50 cents).
#[test]
fn tom_resonance_uses_current_tuning_before_first_hit() {
    let f0 = crate::toms::NOMINAL[0];
    let low = kick_phrase(&mut tom1_resonating(0.0));
    let high = kick_phrase(&mut tom1_resonating(12.0));
    assert!(rms(&low) > 1e-6, "tom 1 does not resonate");
    let fl = peak_freq(&low[..24_000], 0.8 * f0, 2.5 * f0);
    let fh = peak_freq(&high[..24_000], 0.8 * f0, 2.5 * f0);
    let up = cents(fh, fl);
    assert!(
        (up - 1200.0).abs() < 50.0,
        "tom 1 at 0 and +12 resonates at {fl} and {fh} Hz ({up} cents)"
    );
}

/// A reset leaves no tom configuration of earlier strikes behind (F13): tom 1 struck hard at its
/// tuning, or struck at +7 and then set back, then reset, resonates with a kick-only phrase like
/// a tom that was never struck.
#[test]
fn reset_discards_previous_tom_configuration() {
    let tune = SPEC.wire(&ParamId::new("tom1_tune")).unwrap() as usize;
    let mut fresh = tom1_resonating(0.0);
    render(&mut fresh, 9600);
    fresh.reset();
    let want = kick_phrase(&mut fresh);
    for first in [0.0, 7.0] {
        let mut used = tom1_resonating(first);
        strike(&mut used, Art::Tom(0), 127, 9600);
        used.set_param(tune, 0.0);
        used.reset();
        let got = kick_phrase(&mut used);
        let diff = got
            .iter()
            .zip(&want)
            .map(|(a, b)| (a - b).abs())
            .fold(0.0, f32::max);
        assert_eq!(
            diff, 0.0,
            "struck at {first:+}: the reset kept its configuration"
        );
    }
}
