//! The sympathetic resonance: kick into toms and snare.

use super::*;

/// Only tom 1 can be heard, resonating with the kick: every other part's level at −24 dB (muted;
/// the kick still excites the toms before its level), no room or overheads, full resonance, all
/// models acoustic. 100 ms of silence let the mix levels settle at these values (they follow a
/// write with a time constant of 5 ms).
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
    let mut e = engine_with(RATE, &set);
    render(&mut e, 4800);
    e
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
/// semitones, excited only by the kick, rings at its fundamental (95.5 Hz at 0) and an octave
/// above, within 50 cents. Each is looked for between its neighbouring modes: at 0 the tom's
/// strongest partial is its 1.84 · f0 mode.
#[test]
fn tom_resonance_uses_current_tuning_before_first_hit() {
    let f0 = crate::toms::NOMINAL[0];
    let low = kick_phrase(&mut tom1_resonating(0.0));
    let high = kick_phrase(&mut tom1_resonating(12.0));
    assert!(rms(&low) > 1e-6, "tom 1 does not resonate");
    let fl = peak_freq(&low[..24_000], 0.8 * f0, 1.25 * f0);
    let fh = peak_freq(&high[..24_000], 1.6 * f0, 2.5 * f0);
    assert!(
        cents(fl, f0).abs() < 50.0 && cents(fh, 2.0 * f0).abs() < 50.0,
        "tom 1 at 0 and +12 resonates at {fl} and {fh} Hz (f0 {f0} Hz)"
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

/// Sets parameter `key` to its default.
fn set_default(e: &mut Engine, key: &str) {
    let index = SPEC.wire(&ParamId::new(key)).unwrap() as usize;
    e.set_param(index, SPEC.params()[index].default);
}

/// Sets parameter `key` to `value` (snapped).
fn set(e: &mut Engine, key: &str, value: f64) {
    let index = SPEC.wire(&ParamId::new(key)).unwrap() as usize;
    e.set_param(index, SPEC.params()[index].snap(value));
}

/// Writes that change no sound parameter of a ringing part leave its sound unchanged (F22): a
/// part struck hard, 1200 frames, then a write of the same value, of a parameter of the model
/// it does not play, or of a mixer parameter there and back, then a kick that excites the toms
/// and the snare. The render equals the twin engine's without the writes.
#[test]
fn mixer_and_inactive_model_writes_leave_the_sound_unchanged() {
    // Parameter and value, `None` for back to its default.
    type Writes = &'static [(&'static str, Option<f64>)];
    // The part struck and the writes.
    let cases: [(Art, Writes); 10] = [
        (Art::Tom(0), &[("tom1_pan", Some(0.0))]),
        (Art::Tom(0), &[("tom1_level", Some(0.0))]),
        (Art::Tom(0), &[("tom1_analog_noise", Some(0.0))]),
        (
            Art::Tom(0),
            &[("tom1_level", Some(-6.0)), ("tom1_level", None)],
        ),
        (Art::Tom(0), &[("tom1_pan", Some(0.5)), ("tom1_pan", None)]),
        (
            Art::Tom(0),
            &[("kit_width", Some(0.1)), ("kit_width", None)],
        ),
        (
            Art::Tom(0),
            &[("kit_volume", Some(-6.0)), ("kit_volume", None)],
        ),
        (
            Art::Tom(0),
            &[("kit_perspective", Some(1.0)), ("kit_perspective", None)],
        ),
        (
            Art::Snare,
            &[("snare_level", Some(-6.0)), ("snare_level", None)],
        ),
        (Art::Kick, &[("kick_pan", Some(0.5)), ("kick_pan", None)]),
    ];
    let mut base = every_model(0.0);
    base.extend([("kit_room", 0.0), ("kit_resonance", 1.0)]);
    for (art, writes) in cases {
        let mut written = engine_with(RATE, &base);
        let mut twin = engine_with(RATE, &base);
        for e in [&mut written, &mut twin] {
            strike(e, art, 127, 1200);
        }
        for (key, value) in writes {
            match value {
                Some(v) => set(&mut written, key, *v),
                None => set_default(&mut written, key),
            }
        }
        let a = strike(&mut written, Art::Kick, 115, 9600);
        let b = strike(&mut twin, Art::Kick, 115, 9600);
        let diff = a
            .iter()
            .zip(&b)
            .map(|(x, y)| (x - y).abs())
            .fold(0.0, f32::max);
        assert_eq!(diff, 0.0, "{art:?} after {writes:?}: the sound changed");
    }
}

/// A real change of a ringing tom's acoustic sound parameter still takes effect (F22): tom 1
/// struck hard, then its tuning +12 moves its fundamental to the octave (within 50 cents), and
/// its damping at the maximum shortens its ring.
#[test]
fn sound_parameter_changes_still_reconfigure_a_ringing_tom() {
    let f0 = crate::toms::NOMINAL[0];
    let after = |write: Option<(&str, f64)>| {
        let mut e = tom1_resonating(0.0);
        strike(&mut e, Art::Tom(0), 127, 1200);
        if let Some((key, value)) = write {
            set(&mut e, key, value);
        }
        kick_phrase(&mut e)
    };
    let plain = after(None);
    let tuned = after(Some(("tom1_tune", 12.0)));
    let damped = after(Some(("tom1_damping", 1.0)));
    // The struck tom's strongest partial near its octave is not the octave (205 Hz); retuned,
    // its fundamental lands there.
    let octave = peak_freq(&tuned[..24_000], 1.7 * f0, 2.36 * f0);
    let off = cents(octave, 2.0 * f0);
    assert!(off.abs() < 50.0, "tom 1 at +12 rings at {octave} Hz");
    let unchanged = peak_freq(&plain[..24_000], 1.7 * f0, 2.36 * f0);
    assert!(
        cents(unchanged, 2.0 * f0).abs() > 50.0,
        "no test: {unchanged} Hz"
    );
    assert!(
        rms(&damped[24_000..]) < 0.7 * rms(&plain[24_000..]),
        "the damping did not shorten the ring"
    );
}

/// An acoustic closed or pedal hi-hat closes the analog model's open tail with force 0, which
/// struck the analog cluster at 1 % instead: the analog parameters changed the acoustic hat (F27,
/// found by the random sequences).
#[test]
fn an_acoustic_hat_does_not_play_the_analog_cluster() {
    let analog = [
        ("hats_analog_spread", 1.5),
        ("hats_analog_bright", 1.0),
        ("hats_analog_reso", 1.0),
        ("hats_analog_closed", 0.2),
    ];
    for art in [Art::Closed, Art::Pedal, Art::Open] {
        let mut plain = engine_with(RATE, &[("hats_model", 0.0)]);
        let mut set = engine_with(RATE, &[("hats_model", 0.0)]);
        for (id, v) in analog {
            let index = SPEC.wire(&ParamId::new(id)).unwrap() as usize;
            set.set_param(index, SPEC.params()[index].snap(v));
        }
        let a = strike(&mut plain, art, 100, 4800);
        let b = strike(&mut set, art, 100, 4800);
        assert_eq!(a, b, "{art:?}");
    }
}
