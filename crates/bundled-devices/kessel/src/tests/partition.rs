//! Independence of the block partition (F30, F31): the host's block sizes and the extra splits
//! an ignored MIDI event or a parameter write causes do not change the sound. Every control
//! value (smoothers, glides, noise envelopes, sleep checks) moves on a fixed grid of the
//! engine's running frame count, so any partition of the same events renders bit-identically.

use super::*;

/// Strikes of every articulation (off the grid, at rising velocities) and dense automation of
/// the mix, the room size, the kit tuning and a sound parameter, all at fixed frames.
fn events() -> Vec<(usize, Option<Art>, &'static str, f64)> {
    let mut events = Vec::new();
    for (i, key) in EVERY_KEY.iter().enumerate() {
        let art = crate::engine::art_of(*key).unwrap();
        let at = i * 1500 + (i * 37) % 64;
        events.push((at, Some(art), "", 40.0 + 6.0 * i as f64));
        // A second, soft strike into the tail.
        events.push((at + 700 + i, Some(art), "", 30.0));
    }
    let writes: [(&str, [f64; 2]); 7] = [
        ("kit_room_size", [0.2, 0.9]),
        ("kit_room", [0.2, 0.6]),
        ("kit_overheads", [-12.0, -3.0]),
        ("kit_width", [0.3, 1.0]),
        ("kick_level", [-9.0, 0.0]),
        ("snare_pan", [-0.6, 0.4]),
        ("kit_tune", [-2.0, 3.0]),
    ];
    for k in 0..60 {
        let (id, values) = writes[k % writes.len()];
        events.push((k * 397 + 5, None, id, values[k / writes.len() % 2]));
    }
    events.sort_by_key(|e| e.0);
    events
}

const TOTAL: usize = 14 * 1500 + 9600;

/// The events rendered in blocks whose sizes `next` gives (each cut at the next event).
fn play(model: f64, next: &mut dyn FnMut() -> usize) -> [Vec<f32>; 2] {
    let mut set = every_model(model.min(1.0));
    set.push(("kick_model", model));
    set.extend([("kit_resonance", 0.8), ("kit_room", 0.5)]);
    let mut e = engine_with(RATE, &set);
    let mut out = [vec![0.0; TOTAL], vec![0.0; TOTAL]];
    let mut events = events();
    if model == 2.0 {
        // With an FM kick ringing, switch to analog and back before the FM fade finishes.
        events.extend([
            (311, None, "kick_model", 1.0),
            (313, Some(Art::Kick), "", 96.0),
            (439, None, "kick_model", 2.0),
            (441, Some(Art::Kick), "", 101.0),
        ]);
        events.sort_by_key(|event| event.0);
    }
    let mut at = 0;
    let mut i = 0;
    while at < TOTAL {
        while i < events.len() && events[i].0 == at {
            let (_, art, id, value) = events[i];
            match art {
                Some(art) => assert_no_alloc::assert_no_alloc(|| e.strike(art, value as u8)),
                None => {
                    let index = SPEC.wire(&ParamId::new(id)).unwrap() as usize;
                    e.set_param(index, SPEC.params()[index].snap(value));
                }
            }
            i += 1;
        }
        let end = events.get(i).map_or(TOTAL, |e| e.0).min(TOTAL);
        let n = next().max(1).min(end - at);
        let [l, r] = &mut out;
        assert_no_alloc::assert_no_alloc(|| e.process([&mut l[at..at + n], &mut r[at..at + n]]));
        at += n;
    }
    out
}

/// The first frame where `b` differs from `a`, with both values.
fn first_difference(a: &[Vec<f32>; 2], b: &[Vec<f32>; 2]) -> Option<(usize, f32, f32)> {
    a.iter()
        .zip(b)
        .filter_map(|(a, b)| {
            (0..a.len())
                .find(|f| a[*f] != b[*f])
                .map(|f| (f, a[f], b[f]))
        })
        .min_by_key(|d| d.0)
}

#[test]
fn the_block_partition_does_not_change_the_sound() {
    for model in [0.0, 1.0, 2.0] {
        let reference = play(model, &mut || 64);
        let mut k = 0usize;
        let mut varying = move || {
            k += 1;
            [17, 100, 5, 64, 230, 1, 63, 128][k % 8]
        };
        // An extra split 10 frames into every grid cell (an ignored note in every block).
        let mut split = 0usize;
        let mut extra = move || {
            split += 1;
            if split % 2 == 1 { 10 } else { 54 }
        };
        let partitions: [(&str, &mut dyn FnMut() -> usize); 6] = [
            ("256", &mut || 256),
            ("1", &mut || 1),
            ("3", &mut || 3),
            ("96", &mut || 96),
            ("varying", &mut varying),
            ("extra splits", &mut extra),
        ];
        let mut failures = Vec::new();
        for (name, next) in partitions {
            let out = play(model, next);
            if let Some((f, a, b)) = first_difference(&reference, &out) {
                let peak = reference[0]
                    .iter()
                    .zip(&out[0])
                    .map(|(a, b)| (a - b).abs())
                    .fold(0.0f32, f32::max);
                failures.push(format!(
                    "model {model}, blocks {name}: first difference at {f} ({a} vs {b}), largest {peak}"
                ));
            }
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }
}
