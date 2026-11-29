//! The voices: chip arpeggio order and legato, Duo, mono legato, poly stealing, the hand-over of
//! new data while voices sound, playheads and block-size independence.

use komponist_device_core::InternalProcessor;
use komponist_device_core::testing::render_processor;
use komponist_processor::{EventKind, NOTE_ID_NONE, Processor};

use super::*;
use crate::params::{order, voice_mode};
use crate::presets::{LIST, preset_data};

fn on(key: u8) -> EventKind {
    EventKind::NoteOn {
        key,
        velocity: 100,
        channel: 0,
        note_id: NOTE_ID_NONE,
    }
}

fn off(key: u8) -> EventKind {
    EventKind::NoteOff {
        key,
        channel: 0,
        note_id: NOTE_ID_NONE,
    }
}

/// The notes a chip arpeggio of `order` plays over four 2400-sample steps (20 Hz) when the keys
/// 64, 60 and 67 go down in that order at the same time.
fn arpeggio(order: usize) -> Vec<f64> {
    let (mut p, _) = pixel(&[
        ("voice_mode", voice_mode::CHIP_ARP as f64),
        ("chip_arp_order", order as f64),
        ("chip_arp_rate", 20.0),
        ("pulse_width", 2.0),
        ("smooth", 0.0),
    ]);
    for key in [64, 60, 67] {
        p.note_on(key, 127);
    }
    let out = run(&mut p, 2400 * 4, 600);
    (0..4)
        .map(|n| {
            let f = frequency(&out[0][2400 * n + 300..2400 * (n + 1)]);
            (60.0 + semitones(f, hz(60.0))).round()
        })
        .collect()
}

#[test]
fn the_chip_arpeggio_cycles_through_the_held_keys_in_its_order() {
    assert_eq!(arpeggio(order::UP), [60.0, 64.0, 67.0, 60.0]);
    assert_eq!(arpeggio(order::DOWN), [67.0, 64.0, 60.0, 67.0]);
    assert_eq!(arpeggio(order::PLAYED), [64.0, 60.0, 67.0, 64.0]);
}

#[test]
fn the_chip_arpeggio_is_legato_and_one_channel() {
    let values: Vec<i8> = (0..16).map(|i| 15 - i / 2).collect();
    let (mut p, handle) = pixel_with(
        data_with(Lane::Vol, &values),
        &[
            ("voice_mode", voice_mode::CHIP_ARP as f64),
            ("chip_arp_rate", 30.0),
            ("vol_len", 16.0),
        ],
    );
    p.note_on(60, 127);
    run(&mut p, 2000, 500);
    assert_eq!(handle.step(0, Lane::Vol), Some(2));
    // A key that joins later neither restarts the sequences nor takes another voice.
    p.note_on(67, 127);
    run(&mut p, 1000, 500);
    assert_eq!(handle.step(0, Lane::Vol), Some(3));
    assert_eq!(handle.step(1, Lane::Vol), None);
    // Releasing one key keeps the voice; releasing the last starts the release.
    p.note_off(60);
    run(&mut p, 800, 400);
    assert_eq!(handle.step(0, Lane::Vol), Some(4));
    p.note_off(67);
    run(&mut p, 4800, 480);
    assert_eq!(handle.step(0, Lane::Vol), None, "released (5 ms)");
}

#[test]
fn duo_detunes_a_second_channel_and_spreads_it() {
    // Without Duo both sides are the same.
    let (mut p, _) = pixel(&[("smooth", 0.0)]);
    p.note_on(69, 127);
    let out = run(&mut p, 4800, 480);
    assert_eq!(out[0], out[1]);
    // Duo 20 ct at full width: one channel 10 ct low on the left, one 10 ct high on the right.
    let (mut p, _) = pixel(&[
        ("duo", 20.0),
        ("duo_width", 1.0),
        ("smooth", 0.0),
        ("pulse_width", 2.0),
    ]);
    p.note_on(69, 127);
    let out = run(&mut p, 48_000, 512);
    let left = semitones(frequency(&out[0][4800..]), 440.0) * 100.0;
    let right = semitones(frequency(&out[1][4800..]), 440.0) * 100.0;
    assert!((left + 10.0).abs() < 1.0, "left {left} ct");
    assert!((right - 10.0).abs() < 1.0, "right {right} ct");
    // At width 0 both channels sound on both sides: the sides are equal and beat.
    let (mut p, _) = pixel(&[("duo", 20.0), ("duo_width", 0.0)]);
    p.note_on(69, 127);
    let out = run(&mut p, 9600, 512);
    assert_eq!(out[0], out[1]);
}

#[test]
fn mono_legato_runs_on_and_retrigger_restarts() {
    let values: Vec<i8> = vec![15; 16];
    let setup = |legato: f64, retrigger: f64| {
        pixel_with(
            data_with(Lane::Vol, &values),
            &[
                ("voice_mode", voice_mode::MONO as f64),
                ("legato", legato),
                ("retrigger", retrigger),
                ("vol_len", 16.0),
            ],
        )
    };
    for (legato, retrigger, expected) in [
        (1.0, 1.0, Some(3)),
        (0.0, 1.0, Some(1)),
        (0.0, 0.0, Some(3)),
    ] {
        let (mut p, handle) = setup(legato, retrigger);
        p.note_on(60, 127);
        run(&mut p, 1700, 100);
        p.note_on(64, 127);
        run(&mut p, 800, 100);
        assert_eq!(
            handle.step(0, Lane::Vol),
            expected,
            "legato {legato}, retrigger {retrigger}"
        );
        assert_eq!(handle.step(1, Lane::Vol), None, "one channel");
    }
    // Releasing the newer key returns to the older one without a release.
    let (mut p, handle) = setup(1.0, 1.0);
    p.note_on(60, 127);
    p.note_on(64, 127);
    p.note_off(64);
    let out = run(&mut p, 9600, 512);
    assert!(handle.step(0, Lane::Vol).is_some());
    assert!(semitones(frequency(&out[0][2400..]), hz(60.0)).abs() < 0.05);
}

#[test]
fn poly_takes_free_voices_and_steals_the_oldest() {
    let (mut p, handle) = pixel(&[("voices", 2.0), ("vol_len", 16.0)]);
    p.note_on(60, 127);
    run(&mut p, 1000, 100);
    p.note_on(64, 127);
    run(&mut p, 1000, 100);
    assert_eq!(handle.step(0, Lane::Vol), Some(2));
    assert_eq!(handle.step(1, Lane::Vol), Some(1));
    // The third note takes the oldest voice (0) and restarts its sequences.
    p.note_on(67, 127);
    run(&mut p, 100, 100);
    assert_eq!(handle.step(0, Lane::Vol), Some(0));
    assert_eq!(handle.step(1, Lane::Vol), Some(1));
    assert_eq!(handle.step(2, Lane::Vol), None);
    // Note off releases only that key's voice.
    p.note_off(64);
    run(&mut p, 4800, 480);
    assert_eq!(handle.step(1, Lane::Vol), None);
    assert!(handle.step(0, Lane::Vol).is_some());
}

#[test]
fn new_data_reaches_sounding_voices_without_cutting_them() {
    let (mut p, handle) = pixel_with(
        data_with(Lane::Vol, &[15; 16]),
        &[
            ("vol_len", 16.0),
            ("vol_loop_start", 1.0),
            ("vol_loop_end", 16.0),
            ("smooth", 0.0),
        ],
    );
    p.note_on(57, 127);
    let before = run(&mut p, 4000, 400);
    let step = handle.step(0, Lane::Vol);
    assert_eq!(step, Some(5));
    // An undo restores a whole state: new values for every step, applied at the next block.
    let mut data = Data::default();
    data.set_sequence(Lane::Vol, &[5; 16]);
    data.set_wave(&[0; 32]);
    handle.set_data(data);
    assert_eq!(handle.data(), data);
    let after = run(&mut p, 2400, 400);
    assert_eq!(*p.data(), data, "taken at the start of the block");
    assert_eq!(handle.step(0, Lane::Vol), Some(8), "the voice played on");
    let ratio = peak(&after[0][400..]) / peak(&before[0][2000..]);
    assert!((ratio - 1.0 / 3.0).abs() < 0.02, "{ratio}");
    // Edits of single steps and lanes are handed over the same way.
    handle.set_step(Lane::Vol, 9, 15);
    handle.set_sequence(Lane::Arp, &[0, 12]);
    run(&mut p, 1, 1);
    assert_eq!(p.data().seq[Lane::Vol.index()][9], 15);
    assert_eq!(p.data().seq[Lane::Arp.index()][..3], [0, 12, 0]);
    // A newer edit replaces one the processor has not taken yet.
    handle.set_step(Lane::Vol, 0, 1);
    handle.set_step(Lane::Vol, 0, 2);
    run(&mut p, 1, 1);
    assert_eq!(p.data().seq[Lane::Vol.index()][0], 2);
}

#[test]
fn playheads_show_each_voice_and_lane_that_plays() {
    let (mut p, handle) = pixel(&[("vol_len", 16.0), ("arp_on", 1.0), ("arp_rate", 120.0)]);
    assert_eq!(handle.step(0, Lane::Vol), None);
    p.note_on(60, 127);
    run(&mut p, 1600, 64);
    assert_eq!(handle.step(0, Lane::Vol), Some(2));
    assert_eq!(handle.step(0, Lane::Arp), Some(4));
    assert_eq!(handle.step(0, Lane::Pitch), None, "a lane that is off");
    assert_eq!(handle.step(8, Lane::Vol), None, "beyond the voices");
    p.reset();
    assert_eq!(handle.step(0, Lane::Vol), None);
}

#[test]
fn the_output_does_not_depend_on_the_block_size() {
    let events = [
        (0, on(48)),
        (0, on(55)),
        (3001, on(60)),
        (7777, on(64)),
        (12_000, off(48)),
        (14_000, off(55)),
        (16_001, off(60)),
        (17_000, off(64)),
    ];
    for name in ["Kick", "Chip Chord", "Duo Pad", "Minor Arp", "Pulse Bass"] {
        let index = LIST.iter().position(|p| p.name == name).unwrap();
        let render = |block: usize| {
            let values = SPEC.preset_values(index).unwrap();
            let data = preset_data(index).unwrap();
            let mut p =
                InternalProcessor::from_dsp(&SPEC, &values, Box::new(Pixel::with_data(data)));
            p.activate(RATE, 4096).unwrap();
            render_processor(&mut p, RATE, 24_000, block, &events)
        };
        let reference = render(4096);
        assert!(peak(&reference[0]) > 0.01, "{name} plays");
        for block in [1, 31, 256, 1000] {
            komponist_device_core::testing::assert_same(
                &render(block),
                &reference,
                &format!("{name}, block {block}"),
            );
        }
    }
}

#[test]
fn every_parameter_at_its_extremes_stays_finite_and_bounded() {
    for pick in [0usize, 1] {
        let (mut p, _) = pixel(&[]);
        for (wire, info) in SPEC.params().iter().enumerate() {
            let (lo, hi) = info.range();
            p.set_param(wire, info.snap(if pick == 0 { lo } else { hi }));
        }
        for key in [0, 36, 60, 96, 127] {
            p.note_on(key, 127);
        }
        let out = run(&mut p, 48_000, 256);
        assert!(out[0].iter().chain(&out[1]).all(|s| s.is_finite()));
        assert!(peak(&out[0]).max(peak(&out[1])) < 4.0, "pick {pick}");
    }
}

#[test]
fn a_note_on_a_releasing_voice_starts_its_sequences_again_without_retrigger() {
    // Volume 15 in a sustain loop over steps 1–4; after note off it plays on to a final 0.
    let mut values = vec![15i8; 15];
    values.push(0);
    for mode in [voice_mode::MONO, voice_mode::POLY, voice_mode::CHIP_ARP] {
        let (mut p, handle) = pixel_with(
            data_with(Lane::Vol, &values),
            &[
                ("voice_mode", mode as f64),
                ("voices", 1.0),
                ("retrigger", 0.0),
                ("vol_len", 16.0),
                ("vol_loop_start", 1.0),
                ("vol_loop_end", 4.0),
                ("release", 2.0),
            ],
        );
        p.note_on(60, 127);
        run(&mut p, 1700, 100);
        p.note_off(60);
        run(&mut p, 2400, 100);
        assert_eq!(handle.step(0, Lane::Vol), Some(5), "mode {mode}: released");
        // The next note takes the voice in its release: it sustains in the loop …
        p.note_on(64, 127);
        run(&mut p, 800 * 16, 400);
        let step = handle.step(0, Lane::Vol);
        assert!(
            matches!(step, Some(0..=3)),
            "mode {mode}: held in the loop, {step:?}"
        );
        // … and its own note off plays the rest of the sequence.
        p.note_off(64);
        run(&mut p, 800 * 16, 400);
        assert_eq!(handle.step(0, Lane::Vol), None, "mode {mode}: ended");
    }
}

#[test]
fn an_edit_sent_just_before_a_note_reaches_that_note() {
    // A cumulative pitch lane adds a step's value when the voice enters it: at note on (step 1)
    // and at note off (the release step). An edit queued in front of either, as for a note at
    // the first sample of the next block, must count already.
    let (mut p, handle) = pixel_with(
        data_with(Lane::Pitch, &[0, 0]),
        &[
            ("pitch_on", 1.0),
            ("pitch_len", 2.0),
            ("pitch_release", 2.0),
            ("pitch_mode", 1.0),
            ("release", 2.0),
            ("pulse_width", 2.0),
            ("smooth", 0.0),
        ],
    );
    handle.set_step(Lane::Pitch, 0, 12);
    p.note_on(57, 127);
    let out = run(&mut p, 9600, 512);
    let held = semitones(frequency(&out[0][2400..]), hz(69.0));
    assert!(held.abs() < 0.05, "note on: {held} semitones off");
    handle.set_step(Lane::Pitch, 1, -12);
    p.note_off(57);
    let out = run(&mut p, 9600, 512);
    let released = semitones(frequency(&out[0][2400..]), hz(57.0));
    assert!(released.abs() < 0.05, "note off: {released} semitones off");
}

#[test]
fn the_playhead_stays_inside_a_shortened_lane() {
    let (mut p, handle) = pixel_with(data_with(Lane::Vol, &[15; 16]), &[("vol_len", 16.0)]);
    p.note_on(60, 127);
    run(&mut p, 800 * 10 + 400, 400);
    assert_eq!(handle.step(0, Lane::Vol), Some(10));
    // The lane now ends at step 4: the voice plays its last step, and the playhead shows it.
    p.set_param(wire("vol_len"), 4.0);
    run(&mut p, 1, 1);
    assert_eq!(handle.step(0, Lane::Vol), Some(3));
}

#[test]
fn changing_the_voice_mode_releases_the_notes_of_the_old_one() {
    // Init's volume sequence holds its 15: a voice sounds until it is released.
    for to in [voice_mode::MONO, voice_mode::CHIP_ARP] {
        let (mut p, handle) = pixel(&[("voice_mode", voice_mode::POLY as f64)]);
        p.note_on(60, 127);
        p.note_on(64, 127);
        run(&mut p, 480, 480);
        // The same mode again, or another parameter, changes nothing.
        p.set_param(wire("voice_mode"), voice_mode::POLY as f64);
        p.set_param(wire("duo"), 0.0);
        run(&mut p, 480, 480);
        assert!(handle.step(0, Lane::Vol).is_some() && handle.step(1, Lane::Vol).is_some());
        p.set_param(wire("voice_mode"), to as f64);
        p.note_off(60);
        p.note_off(64);
        let out = run(&mut p, 4800, 480);
        assert_eq!(handle.step(0, Lane::Vol), None, "mode {to}: voice 0 ended");
        assert_eq!(handle.step(1, Lane::Vol), None, "mode {to}: voice 1 ended");
        assert!(activity(&out[0][2400..]) < 1e-3, "mode {to}: silent");
        // The new mode starts from no held keys: one note plays and its note off ends it.
        p.note_on(67, 127);
        run(&mut p, 480, 480);
        assert!(handle.step(0, Lane::Vol).is_some(), "mode {to}: plays");
        p.note_off(67);
        run(&mut p, 4800, 480);
        assert_eq!(handle.step(0, Lane::Vol), None, "mode {to}: released");
    }
}

#[test]
fn releasing_the_key_the_chip_arpeggio_plays_keeps_the_order() {
    // Up: 60, 64, 67 at 20 Hz (2400 samples a step). 64 goes up while it plays.
    let (mut p, _) = pixel(&[
        ("voice_mode", voice_mode::CHIP_ARP as f64),
        ("chip_arp_order", order::UP as f64),
        ("chip_arp_rate", 20.0),
        ("pulse_width", 2.0),
        ("smooth", 0.0),
    ]);
    for key in [64, 60, 67] {
        p.note_on(key, 127);
    }
    run(&mut p, 2400 + 1200, 600);
    p.note_off(64);
    let out = run(&mut p, 1200 + 2400 * 2, 600);
    let note = |from: usize| {
        let f = frequency(&out[0][from + 300..from + 2400]);
        (60.0 + semitones(f, hz(60.0))).round()
    };
    assert_eq!([note(1200), note(3600)], [67.0, 60.0]);
}

#[test]
fn a_choke_by_note_id_stops_that_note() {
    let (mut p, handle) = pixel(&[]);
    p.note_on_with_id(60, 127, Some(7), Some(0));
    p.note_on_with_id(64, 127, Some(8), Some(0));
    run(&mut p, 480, 480);
    p.choke_note(None, Some(99), None);
    run(&mut p, 1, 1);
    assert!(
        handle.step(0, Lane::Vol).is_some(),
        "an unknown id stops nothing"
    );
    p.choke_note(None, Some(7), None);
    run(&mut p, 1, 1);
    assert_eq!(handle.step(0, Lane::Vol), None, "choked");
    assert!(
        handle.step(1, Lane::Vol).is_some(),
        "the other note plays on"
    );
    p.choke_note(None, Some(8), Some(0));
    run(&mut p, 1, 1);
    assert_eq!(handle.step(1, Lane::Vol), None, "with its channel");
}

#[test]
fn a_note_id_used_again_names_the_newer_note() {
    let (mut p, handle) = pixel(&[("voice_mode", voice_mode::MONO as f64)]);
    p.note_on_with_id(60, 127, Some(7), None);
    run(&mut p, 480, 480);
    p.choke_note(None, Some(7), None);
    p.note_on_with_id(64, 127, Some(7), None);
    run(&mut p, 480, 480);
    assert!(handle.step(0, Lane::Vol).is_some());
    p.choke_note(None, Some(7), None);
    run(&mut p, 1, 1);
    assert_eq!(handle.step(0, Lane::Vol), None, "the newer note is choked");
}

#[test]
fn a_choke_tells_overlapping_notes_on_one_key_apart() {
    let (mut p, handle) = pixel(&[]);
    p.note_on_with_id(60, 127, Some(7), None);
    p.note_on_with_id(60, 127, Some(8), None);
    run(&mut p, 480, 480);
    p.choke_note(None, Some(7), None);
    run(&mut p, 1, 1);
    assert_eq!(handle.step(0, Lane::Vol), None, "the note with id 7");
    assert!(
        handle.step(1, Lane::Vol).is_some(),
        "the note with id 8 plays on"
    );
    p.choke_note(None, Some(8), None);
    run(&mut p, 1, 1);
    assert_eq!(handle.step(1, Lane::Vol), None);
    // Key and id together name one note; an id whose note ended stops nothing.
    let (mut p, handle) = pixel(&[]);
    p.note_on_with_id(60, 127, Some(7), None);
    p.note_on_with_id(60, 127, Some(8), None);
    run(&mut p, 480, 480);
    p.choke_note(Some(60), Some(8), None);
    run(&mut p, 1, 1);
    assert!(handle.step(0, Lane::Vol).is_some(), "key 60 with id 7");
    assert_eq!(handle.step(1, Lane::Vol), None, "key 60 with id 8");
    p.choke_note(None, Some(8), None);
    run(&mut p, 1, 1);
    assert!(handle.step(0, Lane::Vol).is_some(), "id 8 again");
}

#[test]
fn choking_the_key_that_plays_hands_the_voice_to_the_held_ones() {
    let note = |out: &[f32]| (60.0 + semitones(frequency(out), hz(60.0))).round();
    // Chip arpeggio, Up at 20 Hz: 60 plays and is choked; 64 takes over at once, then 67.
    let (mut p, handle) = pixel(&[
        ("voice_mode", voice_mode::CHIP_ARP as f64),
        ("chip_arp_order", order::UP as f64),
        ("chip_arp_rate", 20.0),
        ("pulse_width", 2.0),
        ("smooth", 0.0),
    ]);
    for (key, id) in [(64, 2), (60, 1), (67, 3)] {
        p.note_on_with_id(key, 127, Some(id), None);
    }
    run(&mut p, 1200, 600);
    p.choke_note(None, Some(1), None);
    let out = run(&mut p, 3600, 600);
    assert!(handle.step(0, Lane::Vol).is_some(), "the arpeggio goes on");
    assert_eq!(
        [note(&out[0][200..1200]), note(&out[0][1500..3600])],
        [64.0, 67.0]
    );
    // Mono: 64 plays over 60 and is choked; 60 takes over.
    let (mut p, handle) = pixel(&[
        ("voice_mode", voice_mode::MONO as f64),
        ("pulse_width", 2.0),
        ("smooth", 0.0),
    ]);
    p.note_on(60, 127);
    p.note_on(64, 127);
    run(&mut p, 1200, 600);
    p.choke_note(Some(64), None, None);
    let out = run(&mut p, 4800, 600);
    assert!(handle.step(0, Lane::Vol).is_some(), "60 still sounds");
    assert_eq!(note(&out[0][2400..]), 60.0);
}

#[test]
fn choking_a_key_the_chip_arpeggio_does_not_play_keeps_the_order() {
    // Up: 60, 64, 67 at 20 Hz. While 64 plays, 60 is choked: 67 comes next.
    let (mut p, _) = pixel(&[
        ("voice_mode", voice_mode::CHIP_ARP as f64),
        ("chip_arp_order", order::UP as f64),
        ("chip_arp_rate", 20.0),
        ("pulse_width", 2.0),
        ("smooth", 0.0),
    ]);
    for key in [64, 60, 67] {
        p.note_on(key, 127);
    }
    run(&mut p, 2400 + 1200, 600);
    p.choke_note(Some(60), None, None);
    let out = run(&mut p, 1200 + 2400, 600);
    let f = frequency(&out[0][1200 + 300..]);
    assert_eq!((60.0 + semitones(f, hz(60.0))).round(), 67.0);
}

#[test]
fn the_chip_arpeggio_keeps_its_next_key_when_keys_go_up_one_after_the_other() {
    // Up: 60, 64, 67, 71 at 20 Hz. While 64 plays it goes up, then 71 is choked: 67 is next.
    let (mut p, _) = pixel(&[
        ("voice_mode", voice_mode::CHIP_ARP as f64),
        ("chip_arp_order", order::UP as f64),
        ("chip_arp_rate", 20.0),
        ("pulse_width", 2.0),
        ("smooth", 0.0),
    ]);
    for key in [64, 60, 67, 71] {
        p.note_on(key, 127);
    }
    run(&mut p, 2400 + 1200, 600);
    p.note_off(64);
    p.choke_note(Some(71), None, None);
    let out = run(&mut p, 1200 + 2400, 600);
    let f = frequency(&out[0][1200 + 300..]);
    assert_eq!((60.0 + semitones(f, hz(60.0))).round(), 67.0);
}

#[test]
fn a_key_choke_stops_a_release_tail_the_one_voice_does_not_play() {
    // Poly notes with a long release; the switch to Mono releases them. A choke of 64 stops
    // its tail, 60's tail rings on.
    let (mut p, handle) = pixel(&[("release", 2.0)]);
    p.note_on(60, 127);
    p.note_on(64, 127);
    run(&mut p, 480, 480);
    p.set_param(wire("voice_mode"), voice_mode::MONO as f64);
    run(&mut p, 480, 480);
    p.choke_note(Some(64), None, None);
    run(&mut p, 1, 1);
    assert_eq!(handle.step(1, Lane::Vol), None, "64 is choked");
    assert!(handle.step(0, Lane::Vol).is_some(), "60 rings on");
}
