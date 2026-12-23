use proptest::prelude::*;

use super::*;

fn chunk(id: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let mut out = id.to_vec();
    out.extend((body.len() as u32).to_be_bytes());
    out.extend(body);
    out
}

/// A file from raw track bodies (without their end-of-track event).
fn file(format: u16, division: u16, tracks: &[&[u8]]) -> Vec<u8> {
    let mut header = Vec::new();
    for word in [format, tracks.len() as u16, division] {
        header.extend(word.to_be_bytes());
    }
    let mut out = chunk(b"MThd", &header);
    for track in tracks {
        out.extend(chunk(b"MTrk", &[track, &[0, 0xff, 0x2f, 0][..]].concat()));
    }
    out
}

fn note(start: i64, length: i64, pitch: u8, velocity: u8) -> NewNote {
    NewNote {
        start: Tick(start),
        length: Tick(length),
        pitch,
        velocity,
    }
}

#[test]
fn type_0_splits_into_one_part_per_channel() {
    // 96 PPQ, running status, a note-on with velocity 0 as note-off, drums on channel 10.
    let body = [
        &[0, 0xff, 0x03, 4][..],
        b"Song",
        &[0, 0xff, 0x51, 3, 0x07, 0xa1, 0x20],
        &[0, 0xff, 0x58, 4, 3, 2, 24, 8],
        &[0, 0x90, 60, 100, 48, 64, 90, 48, 60, 0, 0, 64, 0],
        &[0, 0x99, 36, 127, 96, 0x89, 36, 0],
    ]
    .concat();
    let midi = MidiFile::parse(&file(0, 96, &[&body])).unwrap();
    assert_eq!(midi.tempo, Some(Tempo::new(120.0)));
    assert_eq!(midi.meter, Some(Meter { num: 3, den: 4 }));
    assert!(!midi.changes);
    let [keys, drums] = midi.parts.as_slice() else {
        panic!("two channels, got {:?}", midi.parts);
    };
    assert_eq!(
        (keys.name.as_deref(), keys.channel),
        (Some("Song"), Some(0))
    );
    assert_eq!(keys.notes, [note(0, 960, 60, 100), note(480, 480, 64, 90)]);
    assert_eq!(drums.channel, Some(9));
    assert_eq!(drums.notes, [note(960, 960, 36, 127)]);
    assert_eq!((keys.end, drums.end), (Tick(1920), Tick(1920)));
}

#[test]
fn type_1_keeps_tracks_and_skips_the_empty_tempo_track() {
    let tempo = [
        0, 0xff, 0x51, 3, 0x09, 0x27, 0xc0, // 100 bpm
        96, 0xff, 0x51, 3, 0x07, 0xa1, 0x20, // then 120
    ];
    let bass = [
        &[0, 0xff, 0x03, 4][..],
        b"Bass",
        &[0, 0x91, 40, 80, 96, 0x81, 40, 0],
    ]
    .concat();
    let lead = [0, 0x92, 70, 80, 96, 0x82, 70, 0];
    let midi = MidiFile::parse(&file(1, 96, &[&tempo, &bass, &lead])).unwrap();
    assert_eq!(midi.tempo, Some(Tempo::new(100.0)));
    assert!(midi.changes);
    let names: Vec<_> = midi
        .parts
        .iter()
        .map(|p| (p.name.as_deref(), p.channel))
        .collect();
    assert_eq!(names, [(Some("Bass"), None), (None, None)]);
}

#[test]
fn controllers_become_lanes_with_paired_cc_bend_and_pressure() {
    let body = [
        0, 0xb0, 1, 64, // coarse
        0, 0xb0, 33, 5, // fine at the same tick: one point
        96, 0xb0, 1, 65, // a new coarse value resets the fine one
        0, 0xb0, 64, 127, 0, 0xb0, 123, 0, // sustain; All Notes Off is left out
        0, 0xe0, 0, 64, 0, 0xd0, 100, 0, 0xc0, 5, 0, 0xa0, 60, 9,
    ];
    let midi = MidiFile::parse(&file(0, 96, &[&body])).unwrap();
    let lanes: Vec<_> = midi.parts[0]
        .controllers
        .iter()
        .map(|lane| (lane.kind, lane.high_resolution, lane.points.clone()))
        .collect();
    assert_eq!(
        lanes,
        [
            (
                ControllerKind::Cc(1),
                true,
                vec![(Tick(0), 64 << 7 | 5), (Tick(960), 65 << 7)]
            ),
            (ControllerKind::Cc(64), false, vec![(Tick(960), 127 << 7)]),
            (ControllerKind::PitchBend, false, vec![(Tick(960), 8192)]),
            (
                ControllerKind::ChannelPressure,
                false,
                vec![(Tick(960), 100 << 7)]
            ),
        ]
    );
}

#[test]
fn a_controller_track_joins_the_notes_of_its_channel() {
    let notes = [0, 0x93, 60, 80, 96, 0x83, 60, 0];
    let same = [0, 0xb3, 7, 90];
    let other = [0, 0xb5, 7, 90];
    let midi = MidiFile::parse(&file(1, 96, &[&same, &notes, &other])).unwrap();
    assert_eq!(midi.parts.len(), 2);
    assert_eq!(midi.parts[0].notes.len(), 1);
    assert_eq!(midi.parts[0].controllers.len(), 1);
    assert!(midi.parts[1].notes.is_empty(), "no notes on this channel");
}

#[test]
fn a_controller_track_reaches_every_note_track_of_its_channel() {
    let first = [0, 0x90, 60, 80, 0, 0xb0, 1, 9, 96, 0x80, 60, 0];
    let second = [0, 0x90, 64, 80, 96, 0x80, 64, 0];
    let bend = [0, 0xe0, 0, 96];
    let midi = MidiFile::parse(&file(1, 96, &[&first, &second, &bend])).unwrap();
    let kinds = |part: usize| -> Vec<_> {
        let lanes = midi.parts[part].controllers.iter();
        lanes.map(|lane| lane.kind).collect()
    };
    assert_eq!(kinds(0), [ControllerKind::Cc(1), ControllerKind::PitchBend]);
    // Not the mod wheel: programs write independent tracks on one channel.
    assert_eq!(kinds(1), [ControllerKind::PitchBend]);
}

#[test]
fn a_joined_controller_at_the_last_tick_keeps_the_end_in_range() {
    let notes = [0, 0x90, 60, 80, 96, 0x80, 60, 0];
    let late = [0xa0, 0x80, 0x80, 0, 0xb0, 1, 64];
    let bytes = file(1, 960, &[&notes, &late]);
    assert_eq!(MidiFile::parse(&bytes).unwrap().parts[0].end, MAX_DOC_TICK);
    check_bytes(&bytes);
}

#[test]
fn copied_controllers_count_for_every_part() {
    let notes: &[u8] = &[0, 0x90, 60, 80, 96, 0x80, 60, 0];
    // Running status: three bytes a change, 100,000 of them for 100 note tracks.
    let mut controllers = vec![0, 0xb0, 1, 64];
    controllers.extend([0, 1, 64].repeat(100_000));
    let mut tracks = vec![notes; 100];
    tracks.push(&controllers);
    assert_eq!(
        MidiFile::parse(&file(1, 96, &tracks)),
        Err(MidiFileError::TooLarge)
    );
}

#[test]
fn more_than_fifteen_performances_stay_apart() {
    let note = NewNote {
        start: Tick(0),
        length: Tick(960),
        pitch: 60,
        velocity: 90,
    };
    let mut performances = vec![
        Performance {
            notes: vec![note],
            ..Default::default()
        };
        15
    ];
    performances.push(Performance {
        controllers: vec![(Tick(0), ControllerKind::Cc(1), false, 64 << 7)],
        ..Default::default()
    });
    let bytes = write("Song", Tempo::new(120.0), Meter::FOUR_FOUR, &performances).unwrap();
    let midi = MidiFile::parse(&bytes).unwrap();
    assert_eq!(midi.parts.len(), 16);
    assert!(midi.parts[0].controllers.is_empty());
}

#[test]
fn overlapping_hung_and_zero_length_notes_stay_valid() {
    let body = [
        0, 0x90, 60, 80, 48, 0x90, 60, 81, 48, 0x80, 60, 0, // the first one ends
        0, 0x90, 62, 80, 0, 0x80, 62, 0, // zero length
        96, 0x80, 99, 0, // nothing sounds: ignored
    ];
    let midi = MidiFile::parse(&file(0, 96, &[&body])).unwrap();
    assert_eq!(
        midi.parts[0].notes,
        [
            note(0, 960, 60, 80),
            note(480, 1440, 60, 81), // until the end of the track
            note(960, 1, 62, 80),
        ]
    );
}

#[test]
fn names_fall_back_to_latin_1_and_lose_control_characters() {
    assert_eq!(decode_name("Flöte".as_bytes()).as_deref(), Some("Flöte"));
    assert_eq!(decode_name(b"Fl\xf6te\0").as_deref(), Some("Flöte"));
    assert_eq!(decode_name(b" \0\n "), None);
    assert_eq!(decode_name(&[b'x'; 500]).unwrap().len(), MAX_NAME_CHARS);
}

#[test]
fn tempo_and_meter_stay_within_the_project_limits() {
    assert_eq!(tempo_of(60_000), Tempo::new(Tempo::MAX_BPM));
    assert_eq!(tempo_of(u32::MAX), Tempo::new(Tempo::MIN_BPM));
    for bpm in [40.0, 93.7, 123.45, 124.0, 239.99] {
        let us = (60_000_000.0f64 / bpm).round() as u32;
        assert_eq!(tempo_of(us), Tempo::new(bpm));
    }
    assert_eq!(meter_of((6, 3)), Some(Meter { num: 6, den: 8 }));
    for invalid in [(0, 2), (33, 2), (4, 5), (4, 8), (4, 255)] {
        assert_eq!(meter_of(invalid), None, "{invalid:?}");
    }
}

#[test]
fn unusable_files_say_why() {
    let notes: &[u8] = &[0, 0x90, 60, 80, 96, 0x80, 60, 0];
    let error = |bytes: &[u8]| MidiFile::parse(bytes).unwrap_err();
    assert_eq!(error(b""), MidiFileError::Invalid);
    assert_eq!(error(b"RIFF\x04\0\0\0WAVE"), MidiFileError::Invalid);
    assert_eq!(error(&file(2, 96, &[notes])), MidiFileError::Sequences);
    assert_eq!(error(&file(1, 0, &[notes])), MidiFileError::Invalid);
    assert_eq!(error(&file(1, 0xe728, &[notes])), MidiFileError::Timecode);
    assert_eq!(error(&file(1, 96, &[&[]])), MidiFileError::Empty);
    assert_eq!(error(&vec![0; MAX_FILE_BYTES + 1]), MidiFileError::TooLarge);
    assert_eq!(error(&file(0, 0x8000, &[])), MidiFileError::Timecode);
    // A second header does not count, whatever it says.
    let mut twice = file(1, 960, &[]);
    twice.extend(file(0, 0x80ff, &[notes]));
    assert!(MidiFile::parse(&twice).is_ok());
    let far: &[u8] = &[0xff, 0xff, 0xff, 0x7f, 0x90, 60, 80];
    assert_eq!(error(&file(1, 96, &[far])), MidiFileError::TooLong);
    let many = vec![notes; MAX_PARTS + 1];
    assert_eq!(error(&file(1, 96, &many)), MidiFileError::TooLarge);
}

#[test]
fn written_files_read_back() {
    let bend = |at, value| (Tick(at), ControllerKind::PitchBend, false, value);
    let performance = |name: &str, notes: Vec<NewNote>| Performance {
        name: name.into(),
        notes,
        controllers: vec![
            (Tick(0), ControllerKind::Cc(1), true, 0x1234),
            (Tick(0), ControllerKind::Cc(64), false, 127 << 7),
            bend(5, 1),
            bend(9, 16383),
        ],
        end: Tick(3840),
    };
    // 17 tracks: channels repeat, but nothing mixes.
    let performances: Vec<_> = (0..17)
        .map(|i| performance(&format!("Spur {i} ä"), vec![note(i, 100, 60, 1 + i as u8)]))
        .collect();
    let meter = Meter { num: 7, den: 8 };
    let bytes = write("Lied", Tempo::new(124.0), meter, &performances).unwrap();
    let midi = MidiFile::parse(&bytes).unwrap();
    assert_eq!(midi.tempo, Some(Tempo::new(124.0)));
    assert_eq!(midi.meter, Some(meter));
    assert!(!midi.changes);
    assert_eq!(midi.parts.len(), 17);
    for (part, performance) in midi.parts.iter().zip(&performances) {
        assert_eq!(part.name.as_ref(), Some(&performance.name));
        assert_eq!(part.channel, None);
        assert_eq!(part.notes, performance.notes);
        assert_eq!(part.end, Tick(3840));
        let points: Vec<_> = part
            .controllers
            .iter()
            .flat_map(|l| {
                l.points
                    .iter()
                    .map(|&(at, v)| (at, l.kind, l.high_resolution, v))
            })
            .collect();
        assert_eq!(points, performance.controllers);
    }
    let drums = bytes.windows(2).any(|w| w[0] == 0x99);
    assert!(!drums, "the drum channel stays free");
}

#[test]
fn a_written_note_ends_where_the_next_one_on_its_pitch_starts() {
    let performance = Performance {
        notes: vec![
            note(0, 960, 60, 80),
            note(480, 960, 60, 90),
            note(480, 9, 61, 1),
        ],
        ..Performance::default()
    };
    let bytes = write("", Tempo::DEFAULT, Meter::FOUR_FOUR, &[performance]).unwrap();
    assert_eq!(
        MidiFile::parse(&bytes).unwrap().parts[0].notes,
        [
            note(0, 480, 60, 80),
            note(480, 960, 60, 90),
            note(480, 9, 61, 1)
        ]
    );
}

#[test]
fn a_note_may_end_at_the_last_tick_of_a_project() {
    let last = MAX_DOC_TICK.0;
    let performance = Performance {
        notes: vec![note(last - 1, 1, 60, 80)],
        ..Performance::default()
    };
    let bytes = write("", Tempo::DEFAULT, Meter::FOUR_FOUR, &[performance]).unwrap();
    let midi = MidiFile::parse(&bytes).unwrap();
    assert_eq!(midi.parts[0].notes, [note(last - 1, 1, 60, 80)]);
    assert_eq!(midi.parts[0].end, MAX_DOC_TICK);
}

/// A valid file with everything the reader handles, as the base of the mutations.
fn fixture() -> Vec<u8> {
    let body = [
        0, 0xff, 0x03, 1, b'A', 0, 0xff, 0x51, 3, 7, 0xa1, 0x20, 0, 0xff, 0x58, 4, 4, 2, 24, 8, 0,
        0x90, 60, 100, 48, 64, 90, 48, 60, 0, 0, 0xb0, 1, 64, 0, 33, 5, 0, 0xe0, 0, 64, 0, 0xd0, 9,
        0, 0xf0, 2, 1, 0xf7, 0x81, 0, 0x99, 36, 127,
    ];
    file(1, 96, &[&body, &body])
}

proptest! {

    #[test]
    fn arbitrary_track_bytes_never_break_an_invariant(
        body in proptest::collection::vec(any::<u8>(), 0..400),
        format in 0u16..4,
        division in any::<u16>(),
    ) {
        check_bytes(&body);
        check_bytes(&file(format, division, &[&body, &body]));
    }

    #[test]
    fn mutated_files_never_break_an_invariant(
        edits in proptest::collection::vec((any::<prop::sample::Index>(), any::<u8>()), 1..12),
        cut in any::<prop::sample::Index>(),
    ) {
        let mut bytes = fixture();
        for (at, value) in edits {
            let at = at.index(bytes.len());
            bytes[at] = value;
        }
        check_bytes(&bytes);
        check_bytes(&bytes[..cut.index(bytes.len())]);
    }
}
