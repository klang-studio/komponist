//! The sequences: timing in Hz and synced (sample-accurate across blocks, on the transport's
//! grid), loop, release step and note off, attack/release with the release part, cumulative pitch
//! and fine, the fixed arpeggio and the voice end on a final 0.

use super::*;
use crate::data::{STEPS, templates};

/// A volume sequence of 16 audible steps and its settings at `rate` Hz.
fn counting(extra: &[(&'static str, f64)]) -> (Pixel, DataHandle) {
    let values: Vec<i8> = (0..16).map(|i| 15 - (i % 8)).collect();
    let mut changes = vec![("vol_len", 16.0)];
    changes.extend_from_slice(extra);
    pixel_with(data_with(Lane::Vol, &values), &changes)
}

/// The playhead of voice 0's volume lane after `frames` samples, played in calls of `chunk`.
fn playheads(
    pixel: &mut Pixel,
    handle: &DataHandle,
    frames: usize,
    chunk: usize,
) -> Vec<(usize, u8)> {
    let mut seen = Vec::new();
    let mut done = 0;
    while done < frames {
        let n = chunk.min(frames - done);
        run(pixel, n, n);
        done += n;
        seen.push((done, handle.step(0, Lane::Vol).unwrap()));
    }
    seen
}

#[test]
fn steps_last_as_many_samples_as_their_rate_says_whatever_the_blocks() {
    // 60 Hz at 48 kHz: 800 samples a step.
    let (mut p, handle) = counting(&[]);
    p.note_on(60, 127);
    let seen = trace(&mut p, &handle, Lane::Vol, 3200);
    assert_eq!(seen[0], Some(0));
    assert_eq!(
        changes(&seen),
        [
            (800, Some(1)),
            (1600, Some(2)),
            (2400, Some(3)),
            (3200, Some(4))
        ]
    );
    let mut reference = None;
    for chunk in [1usize, 7, 64, 333, 4096] {
        let (mut p, handle) = counting(&[]);
        p.note_on(60, 127);
        for (done, step) in playheads(&mut p, &handle, 5000, chunk) {
            assert_eq!(
                usize::from(step),
                done / 800,
                "chunk {chunk}, {done} samples"
            );
        }
        let (mut p, _) = counting(&[]);
        p.note_on(60, 127);
        let audio = run(&mut p, 5000, chunk);
        match &reference {
            None => reference = Some(audio),
            Some(first) => assert_eq!(&audio, first, "chunk {chunk}"),
        }
    }
    // 240 Hz: 200 samples.
    let (mut p, handle) = counting(&[("vol_rate", 240.0)]);
    p.note_on(60, 127);
    let seen = trace(&mut p, &handle, Lane::Vol, 450);
    assert_eq!(changes(&seen), [(200, Some(1)), (400, Some(2))]);
}

#[test]
fn synced_steps_follow_the_tempo_and_the_grid() {
    // 1/16 at 120 BPM: 6000 samples; at 150 BPM: 4800.
    for (bpm, samples) in [(120.0, 6000usize), (150.0, 4800)] {
        let (mut p, handle) = counting(&[("vol_sync", 1.0), ("vol_div", 4.0)]);
        p.set_tempo(bpm);
        p.note_on(60, 127);
        for chunk in [1usize, 100, 777] {
            let (mut q, handle) = counting(&[("vol_sync", 1.0), ("vol_div", 4.0)]);
            q.set_tempo(bpm);
            q.note_on(60, 127);
            for (done, step) in playheads(&mut q, &handle, 3 * samples + 10, chunk) {
                assert_eq!(
                    usize::from(step),
                    done / samples,
                    "{bpm} BPM, chunk {chunk}"
                );
            }
        }
        let seen = trace(&mut p, &handle, Lane::Vol, 2 * samples + 1);
        assert_eq!(changes(&seen), [(samples, Some(1)), (2 * samples, Some(2))]);
    }
    // While the transport plays, a note a quarter step after a grid line gets a shorter first
    // step, so the next one starts on the grid (1/16 at 120 BPM = 6000 samples).
    let (mut p, handle) = counting(&[("vol_sync", 1.0), ("vol_div", 4.0)]);
    p.set_tempo(120.0);
    p.set_transport(Some(4.0 + 0.25 * 0.25));
    p.note_on(60, 127);
    let seen = trace(&mut p, &handle, Lane::Vol, 11_000);
    assert_eq!(changes(&seen), [(4500, Some(1)), (10_500, Some(2))]);
    // Just before a grid line, the first step is longer instead of a sliver.
    let (mut p, handle) = counting(&[("vol_sync", 1.0), ("vol_div", 4.0)]);
    p.set_tempo(120.0);
    p.set_transport(Some(4.0 - 0.25 * 0.25));
    p.note_on(60, 127);
    let seen = trace(&mut p, &handle, Lane::Vol, 8000);
    assert_eq!(changes(&seen), [(7500, Some(1))]);
}

#[test]
fn a_loop_repeats_while_held_and_note_off_plays_on_to_the_end() {
    let values: Vec<i8> = (1..=8).collect();
    let (mut p, handle) = pixel_with(
        data_with(Lane::Vol, &values),
        &[
            ("vol_len", 8.0),
            ("vol_loop_start", 3.0),
            ("vol_loop_end", 5.0),
            ("vol_rate", 240.0),
            ("release", 2.0),
        ],
    );
    p.note_on(60, 127);
    let held = trace(&mut p, &handle, Lane::Vol, 2000);
    let steps: Vec<u8> = changes(&held).iter().map(|(_, s)| s.unwrap()).collect();
    assert_eq!(steps, [1, 2, 3, 4, 2, 3, 4, 2, 3, 4]);
    // Note off at the loop end: it goes on past it and holds the last step.
    p.note_off(60);
    let released = trace(&mut p, &handle, Lane::Vol, 1200);
    let steps: Vec<u8> = changes(&released).iter().map(|(_, s)| s.unwrap()).collect();
    assert_eq!(steps, [5, 6, 7]);
    assert_eq!(released.last(), Some(&Some(7)));
}

#[test]
fn note_off_jumps_to_the_release_step() {
    let values: Vec<i8> = (1..=10).collect();
    let (mut p, handle) = pixel_with(
        data_with(Lane::Vol, &values),
        &[
            ("vol_len", 10.0),
            ("vol_release", 6.0),
            ("vol_rate", 240.0),
            ("release", 2.0),
        ],
    );
    p.note_on(60, 127);
    // Held, it stops in front of the release step.
    let held = trace(&mut p, &handle, Lane::Vol, 2000);
    assert_eq!(held.last(), Some(&Some(4)));
    p.note_off(60);
    let released = trace(&mut p, &handle, Lane::Vol, 1000);
    assert_eq!(released[0], Some(5), "note off jumps to step 6 at once");
    let steps: Vec<u8> = changes(&released).iter().map(|(_, s)| s.unwrap()).collect();
    assert_eq!(steps, [6, 7, 8, 9]);
}

#[test]
fn attack_and_release_run_with_the_sequences_release_part() {
    // The echo template at 240 Hz: held part, then echoes after note off, ending on 0.
    let echo = templates::ECHO;
    let setup = |release: f64| {
        pixel_with(
            data_with(Lane::Vol, echo.values),
            &[
                ("vol_len", echo.len() as f64),
                ("vol_release", f64::from(echo.release.unwrap())),
                ("vol_rate", 240.0),
                ("release", release),
                ("smooth", 0.0),
            ],
        )
    };
    // A long release ramp lets the echoes through; the voice ends with the sequence's final 0.
    let (mut p, handle) = setup(2.0);
    p.note_on(57, 127);
    run(&mut p, 4800, 480);
    p.note_off(57);
    let out = run(&mut p, 200 * 22, 200);
    let step = |n: usize| activity(&out[0][200 * n + 2..200 * (n + 1)]);
    // After note off: steps 5, 6, 7 are 0, step 8 is the first echo (8), step 12 the next (5).
    assert!(step(0) < 1e-4 && step(1) < 1e-4 && step(2) < 1e-4);
    assert!(step(3) > 0.3, "first echo: {}", step(3));
    assert!(step(7) > 0.1 && step(7) < step(3), "second echo is quieter");
    assert_eq!(
        handle.step(0, Lane::Vol),
        None,
        "the final 0 ends the voice"
    );
    // The default release (5 ms) runs in parallel and ends the voice long before the echoes.
    let (mut p, handle) = setup(0.005);
    p.note_on(57, 127);
    run(&mut p, 4800, 480);
    p.note_off(57);
    let out = run(&mut p, 4800, 480);
    assert!(activity(&out[0][480..]) < 1e-4, "silent after the ramp");
    assert_eq!(handle.step(0, Lane::Vol), None);
    // Attack: a 100 ms ramp from −60 dB (linear in dB) after the 4-bit stage.
    let (mut p, _) = pixel(&[("attack", 0.1), ("smooth", 0.0)]);
    p.note_on(57, 127);
    let out = run(&mut p, 9600, 480);
    let early = rms(&out[0][..480]);
    let late = rms(&out[0][7200..]);
    assert!(early < late * 0.1, "{early} vs {late}");
    let middle = rms(&out[0][2400..2880]);
    assert!(middle > early && middle < late);
}

/// The pitch of each 2400-sample step window after its first 300 samples, in semitones above
/// key 57.
fn pitches(changes: &[(&'static str, f64)], data: Data, steps: usize) -> Vec<f64> {
    let mut all = vec![("pulse_width", 2.0), ("smooth", 0.0)];
    all.extend_from_slice(changes);
    let (mut p, _) = pixel_with(data, &all);
    p.note_on(57, 127);
    let out = run(&mut p, 2400 * steps, 512);
    (0..steps)
        .map(|n| semitones(frequency(&out[0][2400 * n + 300..2400 * (n + 1)]), hz(57.0)))
        .collect()
}

fn assert_pitches(actual: &[f64], expected: &[f64]) {
    for (a, e) in actual.iter().zip(expected) {
        assert!((a - e).abs() < 0.05, "{actual:?} vs {expected:?}");
    }
}

#[test]
fn pitch_and_fine_steps_add_up_when_cumulative() {
    let lane = |key: &'static str| {
        [
            (key, 1.0),
            (
                if key == "pitch_on" {
                    "pitch_len"
                } else {
                    "fine_len"
                },
                4.0,
            ),
            (
                if key == "pitch_on" {
                    "pitch_rate"
                } else {
                    "fine_rate"
                },
                20.0,
            ),
        ]
    };
    let mut cumulative = lane("pitch_on").to_vec();
    cumulative.push(("pitch_mode", 1.0));
    let data = data_with(Lane::Pitch, &[0, 2, 2, -5]);
    // Whole semitones per step (owner, 2026-11-29).
    assert_pitches(&pitches(&lane("pitch_on"), data, 4), &[0.0, 2.0, 2.0, -5.0]);
    assert_pitches(&pitches(&cumulative, data, 4), &[0.0, 2.0, 4.0, -1.0]);
    let mut doubled = cumulative.clone();
    doubled.push(("pitch_amount", 2.0));
    assert_pitches(&pitches(&doubled, data, 4), &[0.0, 4.0, 8.0, -2.0]);
    // Fine: cents.
    let mut fine = lane("fine_on").to_vec();
    let data = data_with(Lane::Fine, &[0, 50, 50, -25]);
    assert_pitches(&pitches(&fine, data, 4), &[0.0, 0.5, 0.5, -0.25]);
    fine.push(("fine_mode", 1.0));
    assert_pitches(&pitches(&fine, data, 4), &[0.0, 0.5, 1.0, 0.75]);
    // Octave jumps.
    let data = data_with(Lane::Pitch, &[-12, 12]);
    let two = [("pitch_on", 1.0), ("pitch_len", 2.0), ("pitch_rate", 20.0)];
    assert_pitches(&pitches(&two, data, 2), &[-12.0, 12.0]);
}

#[test]
fn a_fixed_arpeggio_plays_its_note_whatever_the_key() {
    let fixed = [
        ("arp_on", 1.0),
        ("arp_len", 1.0),
        ("arp_mode", 1.0),
        ("pulse_width", 2.0),
        ("smooth", 0.0),
    ];
    let measure = |key: u8, changes: &[(&str, f64)], values: &[i8]| {
        let (mut p, _) = pixel_with(data_with(Lane::Arp, values), changes);
        p.note_on(key, 127);
        frequency(&run(&mut p, 9600, 512)[0][1200..])
    };
    for key in [30, 60, 90] {
        let f = measure(key, &fixed, &[60]);
        assert!(semitones(f, hz(60.0)).abs() < 0.05, "key {key}: {f}");
    }
    // Offset: the played key plus the steps (an octave from step 2 on, without a loop).
    let offset = [
        ("arp_on", 1.0),
        ("arp_len", 2.0),
        ("pulse_width", 2.0),
        ("smooth", 0.0),
    ];
    let f = measure(48, &offset, &[0, 12]);
    assert!(semitones(f, hz(60.0)).abs() < 0.05, "{f}");
}

#[test]
fn a_volume_sequence_ending_on_zero_ends_the_voice() {
    let pluck = templates::PLUCK;
    let (mut p, handle) = pixel_with(
        data_with(Lane::Vol, pluck.values),
        &[("vol_len", pluck.len() as f64), ("release", 2.0)],
    );
    p.note_on(60, 127);
    run(&mut p, 800 * 5, 256);
    assert_eq!(handle.step(0, Lane::Vol), Some(5));
    // The key stays down, but the final 0 ends the voice: silence and no playhead.
    let out = run(&mut p, 800 * 8, 256);
    assert_eq!(handle.step(0, Lane::Vol), None);
    assert!(activity(&out[0][800 * 7..]) < 1e-4);
    // A sequence that ends on a value holds it while the key is down.
    let hold = templates::HOLD;
    let (mut p, handle) = pixel_with(
        data_with(Lane::Vol, hold.values),
        &[("vol_len", hold.len() as f64)],
    );
    p.note_on(60, 127);
    let out = run(&mut p, 48_000, 512);
    assert_eq!(handle.step(0, Lane::Vol), Some(4));
    assert!(peak(&out[0][40_000..]) > 0.1);
    // Values past the length are not played.
    let mut data = data_with(Lane::Vol, &[15, 15]);
    data.seq[Lane::Vol.index()][STEPS - 1] = 0;
    let (mut p, handle) = pixel_with(data, &[("vol_len", 2.0)]);
    p.note_on(60, 127);
    run(&mut p, 9600, 512);
    assert_eq!(handle.step(0, Lane::Vol), Some(1));
}
