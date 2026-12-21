use super::*;
use assert_no_alloc::assert_no_alloc;
#[cfg(debug_assertions)]
#[global_allocator]
static ALLOCATOR: assert_no_alloc::AllocDisabler = assert_no_alloc::AllocDisabler;

fn note(key: u8) -> Note {
    Note {
        id: key.into(),
        key,
        velocity: 80,
    }
}
fn guitar() -> Board {
    Board::new(Neck::new(Build::Steel, Tuning::Standard, 0), 17)
}
fn immediate() -> Board {
    let mut b = guitar();
    b.settings.strum = None;
    b
}
fn hits(b: &mut Board, t: u64, beats: Option<f64>, keys: &[u8]) -> Vec<Timed> {
    let n: Vec<_> = keys.iter().copied().map(note).collect();
    let mut v = Vec::new();
    b.play(t, beats, &n, |e| v.push(e));
    b.advance(t + 81000, |e| v.push(e));
    v.retain(|e| matches!(e.event, Event::Start { .. }));
    v
}
fn grip(b: &mut Board, keys: &[u8]) -> Vec<(usize, u8)> {
    hits(b, 0, None, keys)
        .into_iter()
        .map(|e| match e.event {
            Event::Start { fret, .. } => (e.course, fret),
            _ => unreachable!(),
        })
        .collect()
}
#[test]
fn e_major_and_position() {
    assert_eq!(
        grip(&mut guitar(), &[64, 59, 56, 52, 47, 40]),
        [(0, 0), (1, 2), (2, 2), (3, 1), (4, 0), (5, 0)]
    );
    let triad = [56, 59, 64];
    let open = grip(&mut guitar(), &triad);
    let mut high = guitar();
    high.settings.position = Some(7);
    let upper = grip(&mut high, &triad);
    assert!(upper.iter().map(|p| p.1).sum::<u8>() > open.iter().map(|p| p.1).sum::<u8>());
    assert!(upper.iter().all(|p| p.1 >= 4));
}
#[test]
fn range_and_tunings() {
    for (build, end) in [
        (Build::Classical, 83),
        (Build::Steel, 84),
        (Build::Twelve, 84),
        (Build::Electric, 88),
    ] {
        let n = Neck::new(build, Tuning::Standard, 2);
        assert_eq!(n.range(), 42..=end);
        for c in 0..6 {
            let k = n.open[c];
            assert_eq!(n.fret(c, k), None);
            assert_eq!(n.fret(c, k + 1), None);
            assert_eq!(n.fret(c, k + 2), Some(2));
        }
    }
    for (t, pitches) in [
        (Tuning::DropD, [38, 45, 50, 55, 59, 64]),
        (Tuning::Dadgad, [38, 45, 50, 55, 57, 62]),
        (Tuning::OpenG, [38, 43, 50, 55, 59, 62]),
        (Tuning::OpenD, [38, 45, 50, 54, 57, 62]),
        (Tuning::HalfDown, [39, 44, 49, 54, 58, 63]),
    ] {
        let n = Neck::new(Build::Steel, t, 0);
        assert_eq!(n.open, pitches);
    }
    for (five, drop_d, low) in [
        (false, false, 28),
        (false, true, 26),
        (true, false, 23),
        (true, true, 23),
    ] {
        let n = Neck::new(
            Build::Bass { five },
            if drop_d {
                Tuning::DropD
            } else {
                Tuning::Standard
            },
            12,
        );
        assert_eq!(n.range(), low..=63);
        assert_eq!(n.courses(), 4 + usize::from(five));
        assert_eq!(
            n.fret(usize::from(five), if drop_d { 26 } else { 28 }),
            Some(0)
        );
    }
}
#[test]
fn courses_keep_their_partners() {
    let mut b = Board::new(Neck::new(Build::Twelve, Tuning::Standard, 0), 1);
    let events = hits(&mut b, 0, None, &[40, 45, 50, 55, 59, 64]);
    assert_eq!(events.len(), 6);
    for (e, p) in events.iter().zip([52, 57, 62, 67, 59, 64]) {
        assert!(matches!(e.event,Event::Start{partner:Some(k),..} if k==p));
    }
}
#[test]
fn bounded_search_keeps_feasible_chords() {
    let mut seed = 123u32;
    for size in 1..=6 {
        for position in [0, 7, 12] {
            let mut b = guitar();
            b.settings.position = Some(position);
            for _ in 0..500 {
                let mut notes = [Note::default(); 6];
                for (c, n) in notes.iter_mut().take(size).enumerate() {
                    seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                    *n = note(b.neck.open[c] + ((seed >> 16) % 21) as u8);
                    n.id = c as u32;
                }
                notes[..size].sort_unstable_by_key(|n| (n.key, n.id));
                let plan = b.plan(&notes[..size], 0);
                assert_eq!(plan.mask.count_ones() as usize, size);
                assert!((1..=4usize.pow(size as u32)).contains(&plan.leaves));
            }
        }
    }
}
#[test]
fn cut_and_ignore_late_note_off() {
    let mut b = immediate();
    b.play(0, None, &[note(40)], |_| {});
    let mut v = vec![];
    b.play(200, None, &[note(41)], |e| v.push(e.event));
    assert_eq!(v[0], Event::Cut { id: 40 });
    b.release(300, 40, |_| panic!());
    b.release(400, 41, |e| v.push(e.event));
    assert_eq!(v.last(), Some(&Event::Damp { id: 41 }));
}
#[test]
fn legato_and_switches() {
    let mut b = immediate();
    b.settings.legato = Legato::Hammer;
    for (i, (key, expected)) in [
        (55, Attack::Pluck(Articulation::Normal)),
        (57, Attack::Hammer),
        (55, Attack::PullOff),
    ]
    .into_iter()
    .enumerate()
    {
        let v = hits(&mut b, i as u64 * 100000, None, &[key]);
        assert!(matches!(v[0].event,Event::Start{attack,..} if attack==expected));
    }
    for (k, a) in [
        (14, Articulation::PalmMute),
        (16, Articulation::Harmonic),
        (17, Articulation::Dead),
        (19, Articulation::Slide),
    ] {
        b.play(310000, None, &[note(k)], |_| panic!());
        assert_eq!(b.settings.articulation, a);
    }
    let v = hits(&mut b, 400000, None, &[57]);
    assert!(matches!(
        v[0].event,
        Event::Start {
            attack: Attack::Slide {
                duration_us: 220000
            },
            ..
        }
    ));
    b.play(
        500000,
        None,
        &[note(12), note(21), note(23), note(39), note(85)],
        |_| panic!(),
    );
    assert_eq!(b.settings.articulation, Articulation::Normal);
    assert!(matches!(
        Legato::Hammer.attack(Articulation::Normal, Some(3), 9, 0),
        Attack::Pluck(_)
    ));
}
#[test]
fn sweep_direction_window_and_transport() {
    let keys = [40, 45, 50, 55, 59, 64];
    let mut b = guitar();
    for (i, beats, up) in [
        (0, Some(0.), false),
        (1, Some(0.5), true),
        (2, None, false),
        (3, None, true),
        (6, None, false),
    ] {
        let start = i * 100000;
        let h = hits(&mut b, start, beats, &keys);
        assert_eq!(h.len(), 6);
        assert_eq!(h[0].at_us, start);
        assert!(h[5].at_us <= start + 30000);
        assert!(
            h.windows(2)
                .all(|p| p[0].at_us < p[1].at_us && (p[0].course > p[1].course) == up)
        );
        if up {
            assert!(matches!(h[5].event,Event::Start{note,..} if note.velocity<80));
        }
    }
    let mut b = guitar();
    let mut v = vec![];
    b.play(0, None, &[note(40)], |e| v.push(e));
    b.play(2000, None, &[note(64)], |e| v.push(e));
    assert_eq!(v.len(), 1);
    assert!(b.deadline().unwrap() > 2000);
    b.play(20000, None, &[note(45)], |e| v.push(e));
    assert_eq!(v.len(), 2);
    assert_eq!(v[1].at_us, 20000);
    b.advance(30000, |e| v.push(e));
    assert_eq!(v[2].course, 5);
}
#[test]
fn cancel_pending_and_defer_damping() {
    let mut b = guitar();
    b.play(0, None, &[note(40), note(64)], |_| {});
    b.release(1, 64, |_| panic!());
    b.advance(30000, |_| panic!());
    b.controller(31000, 64, 127, |_| panic!());
    b.let_ring(32000, true, |_| panic!());
    b.release(33000, 40, |e| {
        assert!(matches!(e.event, Event::Lift { .. }))
    });
    b.controller(34000, 64, 0, |_| panic!());
    let mut damped = false;
    b.let_ring(35000, false, |e| damped = e.event == Event::Damp { id: 40 });
    assert!(damped);
}
#[test]
fn variation_is_repeatable_and_changes_the_performance() {
    let run = |seed| {
        let mut b = Board::new(guitar().neck, seed);
        b.settings.variation = 127;
        hits(&mut b, 0, None, &[40, 47, 52, 56, 59, 64])
    };
    assert_eq!(run(77), run(77));
    assert_ne!(run(77), run(78));
}
#[test]
fn realtime_surface_does_not_allocate() {
    assert_no_alloc(|| {
        let mut b = guitar();
        b.settings.strum.as_mut().unwrap().muted = 48;
        let mut muted = 0;
        b.play(0, None, &[note(40), note(64)], |_| {});
        b.advance(80000, |e| {
            if matches!(e.event, Event::Muted { .. }) {
                muted += 1
            }
        });
        assert_eq!(muted, 4);
        assert_eq!(b.deadline(), None);
        b.controller(90000, 1, 127, |_| {});
        assert_eq!(b.vibrato(), 1.);
        b.let_ring(90001, true, |_| {});
        b.release(90002, 40, |_| {});
        b.play(
            110000,
            Some(0.),
            &[
                note(14),
                note(40),
                note(45),
                note(50),
                note(55),
                note(59),
                note(64),
            ],
            |_| {},
        );
        b.advance(200000, |_| {});
        assert_eq!(bend_cents(Build::Electric, -1., 2), 200.);
        assert_eq!(bend_cents(Build::Bass { five: true }, -1., 1), -100.);
    });
}

#[test]
fn shift_uses_scale_and_elapsed_time_once_per_grip() {
    let mut b = immediate();
    let mut moves = vec![];
    b.play(0, None, &[note(41)], |_| {});
    b.release(50_000, 41, |_| {});
    b.settings.position = Some(8);
    b.play(200_000, None, &[note(48), note(54), note(62)], |e| {
        if let Event::Shift {
            from,
            to,
            elapsed_us,
            distance_mm,
            speed_mm_s,
        } = e.event
        {
            moves.push((from, to));
            assert_eq!(elapsed_us, 200_000);
            assert!((distance_mm * 5. - speed_mm_s).abs() < 0.01);
            assert!(distance_mm > 180.);
        }
    });
    assert_eq!(moves, [(1, 8)]);
}

#[test]
fn live_brush_is_not_replayed_when_a_late_note_arrives() {
    let mut b = guitar();
    b.settings.strum.as_mut().unwrap().muted = 48;
    let mut events = vec![];
    b.play(0, None, &[note(50)], |e| events.push(e));
    b.play(1_000, None, &[note(64)], |e| events.push(e));
    b.advance(100_000, |e| events.push(e));
    for course in 0..6 {
        assert_eq!(events.iter().filter(|e| e.course == course).count(), 1);
    }
    assert!(matches!(events.last().unwrap().event,Event::Start{note,..} if note.key==64));
}

#[test]
fn late_batch_with_a_forced_replacement_keeps_both_notes() {
    let mut b = guitar();
    b.play(0, None, &[note(40)], |_| {});
    let starts = hits(&mut b, 10_000, None, &[41, 64]);
    assert_eq!(starts.len(), 2);
    assert_eq!(starts[0].at_us, 10_000);
}
#[test]
fn explicit_directions_grid_and_velocity() {
    let run = |dir, grid, velocity| {
        let mut b = guitar();
        b.settings.strum = Some(Strum {
            grid,
            direction: dir,
            duration_ms: 100,
            ..Default::default()
        });
        let mut v = vec![];
        b.play(
            0,
            Some(0.25),
            &[
                Note {
                    velocity,
                    ..note(40)
                },
                Note {
                    velocity,
                    ..note(64)
                },
            ],
            |e| v.push(e),
        );
        b.advance(80_000, |e| v.push(e));
        assert_eq!(v.len(), 2);
        (v[0].course, v[1].at_us)
    };
    assert_eq!(run(Direction::Auto, Grid::Sixteenth, 90).0, 5);
    assert_eq!(run(Direction::Down, Grid::Sixteenth, 90).0, 0);
    assert_eq!(run(Direction::Up, Grid::Eighth, 90).0, 5);
    assert!(run(Direction::Down, Grid::Eighth, 127).1 < run(Direction::Down, Grid::Eighth, 1).1);
}

#[test]
fn octave_shift_covers_half_the_scale() {
    for (build, distance) in [
        (Build::Steel, 322.5),
        (Build::Twelve, 322.5),
        (Build::Classical, 325.),
        (Build::Electric, 324.),
        (Build::Bass { five: false }, 432.),
    ] {
        let neck = Neck::new(build, Tuning::Standard, 0);
        assert_eq!(neck.distance_mm(0, 12), distance);
        assert_eq!(neck.distance_mm(12, 0), distance);
    }
}

#[test]
fn open_string_bonus_breaks_an_equal_distance_tie() {
    let mut b = immediate();
    b.settings.position = Some(2);
    // B3 is either an open string or fret four on G3.
    assert_eq!(grip(&mut b, &[59]), [(4, 0)]);
    let mut b = immediate();
    b.settings.position = Some(2);
    b.settings.open_strings = false;
    assert_eq!(grip(&mut b, &[59]), [(3, 4)]);
}

#[test]
fn pedal_does_not_make_an_unheld_string_a_legato_source() {
    let mut b = immediate();
    b.settings.legato = Legato::Slide;
    b.controller(0, 64, 127, |_| {});
    b.play(1, None, &[note(40)], |_| {});
    b.release(20, 40, |_| {});
    let v = hits(&mut b, 30, None, &[42]);
    assert!(matches!(
        v[0].event,
        Event::Start {
            attack: Attack::Pluck(_),
            ..
        }
    ));
}

#[test]
fn keyswitch_latches_until_a_parameter_change() {
    let mut b = immediate();
    for (i, key) in [40, 42].into_iter().enumerate() {
        let keys: &[u8] = if i == 0 { &[key, 14] } else { &[key] };
        let v = hits(&mut b, i as u64 * 100_000, None, keys);
        assert_eq!(v.len(), 1);
        assert!(matches!(
            v[0].event,
            Event::Start {
                attack: Attack::Pluck(Articulation::PalmMute),
                ..
            }
        ));
    }
    b.settings.articulation = Articulation::Dead;
    let v = hits(&mut b, 200_000, None, &[43]);
    assert!(matches!(
        v[0].event,
        Event::Start {
            attack: Attack::Pluck(Articulation::Dead),
            ..
        }
    ));
}

#[test]
fn late_notes_competing_for_the_last_free_course_start_a_new_grip() {
    let mut b = guitar();
    b.play(0, None, &[note(40)], |_| {});
    // A2 and B-flat2 both fit only the low E and A courses. With low E
    // reserved they fit individually, but cannot share the A course.
    let starts = hits(&mut b, 10_000, None, &[46, 45]);
    assert_eq!(starts.len(), 2);
    assert_ne!(starts[0].course, starts[1].course);
}
