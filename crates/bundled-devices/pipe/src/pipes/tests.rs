use assert_no_alloc::assert_no_alloc;

use super::CONTROL_FRAMES;
use super::{MANUAL_COUNT, Organ, POLYPHONY, STOP_COUNT, STOPS, Settings};
use crate::{
    keys::Key,
    temperament::{Temperament, Tuning},
};

const RATE: f32 = 48_000.0;

fn tuning() -> Tuning {
    Tuning::new(440.0, Temperament::Equal, 0)
}

fn held_stop(key: Key, stop: usize) -> Vec<f32> {
    let mut organ = Organ::new(RATE);
    let mut settings = Settings::default();
    settings.stops[stop] = true;
    let tuning = tuning();
    organ.configure(settings, &tuning);
    organ.gate(key, Some(0.5), &tuning);
    for _ in 0..24_000 {
        organ.tick(1.0);
    }
    (0..32_768).map(|_| organ.tick(1.0)[0]).collect()
}

/// A narrow-band Fourier measurement around the expected partial. Windowing
/// limits leakage from the other partials and the jet's broadband noise.
fn energy(samples: &[f32], frequency: f64) -> f64 {
    let rotation = std::f64::consts::TAU * frequency / f64::from(RATE);
    let (sin, cos) = rotation.sin_cos();
    let mut phase = (0.0, 1.0);
    let mut projection = (0.0, 0.0);
    for (index, &sample) in samples.iter().enumerate() {
        let w = 0.5 - 0.5 * (std::f64::consts::TAU * index as f64 / samples.len() as f64).cos();
        projection.0 += w * f64::from(sample) * phase.0;
        projection.1 += w * f64::from(sample) * phase.1;
        phase = (phase.0 * cos + phase.1 * sin, phase.1 * cos - phase.0 * sin);
    }
    projection.0 * projection.0 + projection.1 * projection.1
}

fn assert_tuned(samples: &[f32], expected: f64, tolerance: f64) {
    let cents = (-24..=24)
        .map(|step| {
            let cents = f64::from(step) / 4.0;
            (cents, energy(samples, expected * (cents / 1200.0).exp2()))
        })
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .unwrap()
        .0;
    assert!(
        energy(samples, expected) > 0.01,
        "no partial near {expected} Hz"
    );
    assert!(
        cents.abs() <= tolerance,
        "{expected} Hz is {cents} cents off"
    );
}

#[test]
fn calibrated_footages_hold_the_reference_pitch() {
    assert_tuned(&held_stop(Key::Manual(69), 0), 440.0, 2.0);
    assert_tuned(&held_stop(Key::Manual(69), 1), 880.0, 2.0);
    assert_tuned(&held_stop(Key::Lower(45), 11), 55.0, 2.0);
    assert_tuned(&held_stop(Key::Lower(45), 12), 110.0, 2.0);
    assert_tuned(&held_stop(Key::Manual(60), 10), 261.625_565, 3.0);
}

#[test]
fn stopped_pipes_have_a_weaker_second_harmonic() {
    let fundamental = 261.625_565;
    let h2_ratio =
        |samples: &[f32]| energy(samples, 2.0 * fundamental) / energy(samples, fundamental);
    let open = held_stop(Key::Manual(60), 0);
    let stopped = held_stop(Key::Manual(60), 4);
    assert!(h2_ratio(&stopped) < 0.2 * h2_ratio(&open));
}

#[test]
fn mixture_breaks_preserve_the_fixed_manual_and_pedal_registers() {
    assert_eq!(STOPS.len(), 14);
    assert_eq!(MANUAL_COUNT, 11);
    assert_eq!(
        STOPS[..MANUAL_COUNT]
            .iter()
            .map(|stop| stop.ranks())
            .sum::<usize>(),
        14
    );
    for (rank, key) in [73, 68, 61, 56].into_iter().enumerate() {
        let mixture = &STOPS[3];
        assert_eq!(mixture.ratio(rank, key), 0.5 * mixture.ratio(rank, key - 1));
    }
}

#[test]
fn activating_or_releasing_stops_on_held_notes_is_realtime_safe() {
    for rate in [8_000.0, RATE, 96_000.0, 384_000.0] {
        let mut organ = Organ::new(rate);
        let tuning = tuning();
        let mut settings = Settings::default();
        let (silent, started, peak, released, final_count) = assert_no_alloc(|| {
            organ.gate(Key::Manual(60), Some(0.8), &tuning);
            organ.gate(Key::Lower(0), Some(0.5), &tuning);
            let silent = organ.active.is_empty();
            settings.stops[0] = true;
            settings.stops[11] = true;
            organ.configure(settings, &tuning);
            let started = organ.active.len();
            let peak = (0..rate as usize / 5)
                .map(|_| organ.tick(1.0)[0].abs())
                .fold(0.0, f32::max);
            settings.stops[0] = false;
            settings.stops[11] = false;
            organ.configure(settings, &tuning);
            let released = organ
                .active
                .iter()
                .all(|&i| !organ.slots[i].voice.as_ref().unwrap().open);
            for _ in 0..rate as usize {
                organ.tick(1.0);
            }
            (silent, started, peak, released, organ.active.len())
        });
        assert!(silent && released);
        assert_eq!(started, 2);
        assert!(peak > 0.01 && peak.is_finite(), "{rate} Hz: {peak}");
        assert_eq!(final_count, 0, "{rate} Hz: {final_count} voices");
    }
}

#[test]
fn the_pool_steals_with_a_five_millisecond_fade() {
    let mut organ = Organ::new(RATE);
    let tuning = tuning();
    organ.configure(
        Settings {
            stops: [true; STOP_COUNT],
            ..Settings::default()
        },
        &tuning,
    );
    let (ten_notes, full, before_fade, previous, after_fade, next, finite) =
        assert_no_alloc(|| {
            for note in 48..58 {
                organ.gate(Key::Manual(note), Some(0.5), &tuning);
            }
            let ten_notes = organ.active.len();
            for _ in 0..4096 {
                organ.tick(1.0);
            }
            for note in 58..67 {
                organ.gate(Key::Manual(note), Some(0.5), &tuning);
            }
            let full = organ.active.len();
            let slot = organ
                .slots
                .iter()
                .position(|slot| slot.pending.is_some())
                .unwrap();
            let previous = organ.slots[slot].voice.as_ref().unwrap().request.seed;
            let next = organ.slots[slot].pending.unwrap().seed;
            let mut finite = true;
            for _ in 1..240 {
                let output = organ.tick(1.0);
                finite &= output.into_iter().all(f32::is_finite);
            }
            let before_fade = organ.slots[slot].voice.as_ref().unwrap().request.seed;
            organ.tick(1.0);
            let after_fade = organ.slots[slot].voice.as_ref().unwrap().request.seed;
            (
                ten_notes,
                full,
                before_fade,
                previous,
                after_fade,
                next,
                finite,
            )
        });
    assert!(finite);
    assert_eq!(ten_notes, 140);
    assert_eq!(full, POLYPHONY);
    assert_eq!(before_fade, previous);
    assert_eq!(after_fade, next);
    assert_eq!(organ.active.len(), POLYPHONY);
}

#[test]
fn the_packed_path_preserves_the_scalar_voice_sound_and_realtime_contract() {
    let tuning = tuning();
    let mut packed = Organ::new(RATE);
    let mut scalar = Organ::new(RATE);
    let mut settings = Settings::default();
    for stop in [0, 1, 4, 9] {
        settings.stops[stop] = true;
    }
    let expressions = [1.0; CONTROL_FRAMES];
    let (difference, peak) = assert_no_alloc(|| {
        for organ in [&mut packed, &mut scalar] {
            organ.configure(settings, &tuning);
            for note in 54..64 {
                organ.gate(Key::Manual(note), Some(0.5), &tuning);
            }
        }
        let mut max_difference = 0.0_f32;
        let mut peak = 0.0_f32;
        for window in 0..192 {
            if window == 64 {
                settings.stops[3] = true;
            } else if window == 128 {
                settings.stops[0] = false;
            }
            packed.configure(settings, &tuning);
            scalar.configure(settings, &tuning);
            let mut output = [[0.0; 2]; CONTROL_FRAMES];
            packed.render(&expressions, &mut output);
            for pair in output {
                let reference = scalar.tick(1.0);
                for (value, wanted) in pair.into_iter().zip(reference) {
                    max_difference = max_difference.max((value - wanted).abs());
                    peak = peak.max(wanted.abs());
                }
            }
        }
        (max_difference, peak)
    });
    assert!(peak > 0.1);
    // Packing changes the order in which the contributing pipes are added.
    assert!(difference < 2e-6, "max sample delta {difference}");
}

#[test]
#[ignore = "timing: run this single release test for the §4.7 organ workload"]
fn full_organ_cpu_budget() {
    use std::{hint::black_box, time::Instant};

    let chords = [
        [48, 52, 55, 60, 64, 67, 72, 76, 79, 84],
        [48, 53, 57, 60, 65, 69, 72, 77, 81, 84],
        [47, 50, 55, 59, 62, 67, 71, 74, 79, 83],
        [48, 52, 55, 60, 64, 67, 72, 76, 79, 84],
    ];
    let tuning = tuning();
    let render = |organ: &mut Organ, frames: usize| {
        let expression = [1.0; CONTROL_FRAMES];
        let mut output = [[0.0; 2]; CONTROL_FRAMES];
        for _ in 0..frames / CONTROL_FRAMES {
            organ.render(&expression, &mut output);
            black_box(output);
        }
    };
    let mut times = [0.0; 5];
    for time in &mut times {
        let mut organ = Organ::new(RATE);
        let mut settings = Settings {
            wind_stability: 0.0,
            ..Settings::default()
        };
        for index in [0, 1, 2, 3, 4, 9] {
            settings.stops[index] = true;
        }
        organ.configure(settings, &tuning);
        let start = Instant::now();
        for chord in chords {
            for note in chord {
                organ.gate(Key::Manual(note), Some(0.5), &tuning);
            }
            render(&mut organ, 93_600);
            for note in chord {
                organ.gate(Key::Manual(note), None, &tuning);
            }
            render(&mut organ, 2400);
        }
        render(&mut organ, 19_200);
        *time = 100.0 * start.elapsed().as_secs_f64() / 8.4;
    }
    times.sort_by(f64::total_cmp);
    eprintln!(
        "Pipe organ, 48 kHz, six stops with Mixture IV. Best {:.2}%, median {:.2}%, worst {:.2}% of one core. Target <8%.",
        times[0], times[2], times[4],
    );
}
