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
    organ.configure(settings);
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
fn fixed_footages_keep_their_pitch_up_to_the_waveguide_limit() {
    let tuning = tuning();
    let mut organ = Organ::new(RATE);
    let mut settings = Settings::default();
    let tierce = 7;
    settings.stops[tierce] = true;
    organ.configure(settings);
    for note in [89, 90] {
        organ.gate(Key::Manual(note), Some(0.5), &tuning);
    }
    let [lower, higher]: [usize; 2] = organ.active[..].try_into().unwrap();
    let frequency = |index: usize| organ.slots[index].voice.as_ref().unwrap().request.frequency;
    assert!(frequency(lower) < 7000.0 && frequency(higher) > 7000.0);
    let semitone = (1.0_f32 / 12.0).exp2();
    assert!((frequency(higher) / frequency(lower) - semitone).abs() < 1e-6);

    let mut low_rate = Organ::new(8_000.0);
    settings.stops[tierce] = false;
    settings.stops[0] = true;
    low_rate.configure(settings);
    for note in [88, 89] {
        low_rate.gate(Key::Manual(note), Some(0.5), &tuning);
    }
    let [index]: [usize; 1] = low_rate.active[..].try_into().unwrap();
    let request = low_rate.slots[index].voice.as_ref().unwrap().request;
    assert!(matches!(request.key, Key::Manual(88)));
    assert!(request.frequency > 1300.0 && request.frequency < 8_000.0 / 6.0);
}

#[test]
fn high_flues_at_the_minimum_sample_rate_speak_and_release_finitely() {
    let tuning = tuning();
    for frames in [1, CONTROL_FRAMES] {
        let mut organ = Organ::new(8_000.0);
        let mut settings = Settings::default();
        settings.stops[0] = true;
        let (voices, peak, tail, finite) = assert_no_alloc(|| {
            organ.configure(settings);
            for note in 80..88 {
                organ.gate(Key::Manual(note), Some(0.5), &tuning);
            }
            let voices = organ.active.len();
            let mut finite = true;
            let mut render = |organ: &mut Organ, samples| {
                let mut peak = 0.0_f32;
                let expressions = [1.0; CONTROL_FRAMES];
                let mut output = [[0.0; 2]; CONTROL_FRAMES];
                for _ in 0..samples / frames {
                    organ.render(&expressions[..frames], &mut output[..frames]);
                    for sample in output[..frames].iter().flatten().copied() {
                        finite &= sample.is_finite();
                        peak = peak.max(sample.abs());
                    }
                }
                peak
            };
            let peak = render(&mut organ, 2_048);
            for note in 80..88 {
                organ.gate(Key::Manual(note), None, &tuning);
            }
            render(&mut organ, 8_192);
            let tail = render(&mut organ, 2_048);
            (voices, peak, tail, finite)
        });
        assert_eq!(voices, 8);
        assert!(
            peak > 0.01 && peak < 1.0 && finite,
            "{frames} frames: peak {peak}"
        );
        assert!(
            tail < peak,
            "{frames} frames: peak {peak}, release tail {tail}"
        );
    }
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
            organ.configure(settings);
            let started = organ.active.len();
            let peak = (0..rate as usize / 5)
                .map(|_| organ.tick(1.0)[0].abs())
                .fold(0.0, f32::max);
            settings.stops[0] = false;
            settings.stops[11] = false;
            organ.configure(settings);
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
    organ.configure(Settings {
        stops: [true; STOP_COUNT],
        ..Settings::default()
    });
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
fn same_rate_activation_reuses_the_waveguide_pool() {
    let tuning = tuning();
    let mut organ = Organ::new(RATE);
    let pool = organ.slots.as_ptr();
    let mut settings = Settings::default();
    settings.stops[0] = true;
    organ.configure(settings);
    organ.gate(Key::Manual(60), Some(0.5), &tuning);
    organ.tick(1.0);

    assert_no_alloc(|| organ.prepare(RATE));

    assert_eq!(organ.slots.as_ptr(), pool);
    assert!(organ.held.iter().all(Option::is_none));
    assert!(organ.active.is_empty());
    assert_eq!(organ.seed, 1);
    organ.prepare(96_000.0);
    assert_eq!(organ.rate, 96_000.0);
    assert_eq!(organ.slots.len(), POLYPHONY);
}

#[test]
fn changing_registration_reuses_retiring_voices_in_a_full_pool() {
    let tuning = tuning();
    let mut organ = Organ::new(RATE);
    let mut settings = Settings {
        stops: [true; STOP_COUNT],
        ..Settings::default()
    };
    let principal = 0;
    let mixture = 3;
    settings.stops[principal] = false;
    let (active, unchanged, pending, reused, after_fade) = assert_no_alloc(|| {
        organ.configure(settings);
        for note in 24..27 {
            organ.gate(Key::Lower(note), Some(0.5), &tuning);
        }
        for note in 48..67 {
            organ.gate(Key::Manual(note), Some(0.5), &tuning);
        }
        let active = organ.active.len();
        let held: [_; POLYPHONY] = std::array::from_fn(|index| {
            organ.slots[index]
                .voice
                .as_ref()
                .filter(|voice| voice.request.stop != mixture)
                .map(|voice| voice.request.seed)
        });
        let unchanged = |organ: &Organ| {
            held.into_iter().enumerate().all(|(index, seed)| {
                seed.is_none_or(|seed| {
                    let slot = &organ.slots[index];
                    slot.pending.is_none()
                        && slot.fade == 0
                        && slot
                            .voice
                            .as_ref()
                            .is_some_and(|voice| voice.open && voice.request.seed == seed)
                })
            })
        };
        settings.stops[principal] = true;
        settings.stops[mixture] = false;
        organ.configure(settings);
        let mut pending = 0;
        let mut reused = true;
        for slot in &organ.slots {
            if let Some(next) = slot.pending {
                pending += 1;
                reused &= next.stop == principal
                    && slot
                        .voice
                        .as_ref()
                        .is_some_and(|voice| !voice.open && voice.request.stop == mixture);
            }
        }
        let held_at_switch = unchanged(&organ);
        for _ in 0..organ.fade_length.div_ceil(CONTROL_FRAMES as u32) {
            organ.render(&[1.0; CONTROL_FRAMES], &mut [[0.0; 2]; CONTROL_FRAMES]);
        }
        let principal_count = organ
            .slots
            .iter()
            .filter(|slot| {
                slot.voice
                    .as_ref()
                    .is_some_and(|voice| voice.open && voice.request.stop == principal)
            })
            .count();
        (
            active,
            held_at_switch && unchanged(&organ),
            pending,
            reused,
            principal_count,
        )
    });
    assert_eq!(active, POLYPHONY);
    assert!(unchanged, "an unchanged held voice was retired or replaced");
    assert_eq!(pending, 19);
    assert!(reused);
    assert_eq!(after_fade, 19);
}

#[test]
fn canceling_a_pending_steal_recovers_only_a_still_held_pipe() {
    let tuning = tuning();
    for close_victim in [false, true] {
        let mut organ = Organ::new(RATE);
        let mut settings = Settings {
            stops: [true; STOP_COUNT],
            ..Settings::default()
        };
        settings.stops[0] = false;
        let (unchanged, at_cancel, after_sample, survived) = assert_no_alloc(|| {
            organ.configure(settings);
            for note in 24..27 {
                organ.gate(Key::Lower(note), Some(0.5), &tuning);
            }
            for note in 48..67 {
                organ.gate(Key::Manual(note), Some(0.5), &tuning);
            }
            let overflow = Key::Manual(67);
            organ.gate(overflow, Some(0.5), &tuning);
            let slot = organ
                .slots
                .iter()
                .position(|slot| slot.pending.is_some())
                .unwrap();
            let wanted = organ.slots[slot].voice.as_ref().unwrap().request;
            for _ in 0..80 {
                organ.tick(1.0);
            }
            if close_victim {
                organ.gate(wanted.key, None, &tuning);
            }
            let before_cancel = organ.slots[slot].fade;
            organ.gate(overflow, None, &tuning);
            let at_cancel = organ.slots[slot].fade;
            let unchanged = before_cancel == at_cancel
                && organ.slots[slot].pending.is_none()
                && organ.slots[slot].voice.as_ref().is_some_and(|voice| {
                    voice.open != close_victim && voice.request.seed == wanted.seed
                });
            organ.tick(1.0);
            let after_sample = organ.slots[slot].fade;
            for _ in 0..organ.fade_length {
                organ.tick(1.0);
            }
            let survived = organ.slots[slot]
                .voice
                .as_ref()
                .is_some_and(|voice| voice.open && voice.request.seed == wanted.seed);
            (unchanged, at_cancel, after_sample, survived)
        });
        assert!(unchanged);
        assert_eq!(at_cancel, 160);
        assert_eq!(after_sample, if close_victim { 159 } else { 161 });
        assert_eq!(survived, !close_victim);
    }
}

#[test]
fn held_ranks_share_latched_temperament_and_follow_reference_a() {
    let mut device = crate::Pipe::new();
    let key = Key::Manual(60);
    let pitch = |device: &crate::Pipe, stop| {
        device
            .pipes
            .slots
            .iter()
            .find_map(|slot| {
                let voice = slot.voice.as_ref()?;
                (voice.open && voice.request.key == key && voice.request.stop == stop)
                    .then_some((voice.request.seed, voice.request.frequency))
            })
            .unwrap()
    };
    let (before, held, octave, after, after_octave, new_key, crossfade) = assert_no_alloc(|| {
        device.patch.model = crate::Model::Pipes;
        device.patch.pipes.stops[0] = true;
        device.dirty = true;
        device.apply();
        device.gate(Some(key), Some(0.5));
        let before = pitch(&device, 0);
        device.patch.temperament = Temperament::Meantone;
        device.patch.pipes.stops[1] = true;
        device.dirty = true;
        device.apply();
        let held = pitch(&device, 0);
        let octave = pitch(&device, 1).1;
        device.fade.clear();
        device.patch.a4 = 466.0;
        device.dirty = true;
        device.apply();
        let crossfade = device.fade.remaining == device.fade.length;
        let after = pitch(&device, 0).1;
        let after_octave = pitch(&device, 1).1;
        device.gate(Some(key), None);
        device.gate(Some(key), Some(0.5));
        (
            before,
            held,
            octave,
            after,
            after_octave,
            pitch(&device, 0).1,
            crossfade,
        )
    });
    assert_eq!(before, held);
    assert_eq!(octave, 2.0 * held.1);
    assert!((after / held.1 - 466.0 / 440.0).abs() < 1e-6);
    assert_eq!(after_octave, 2.0 * after);
    assert!((new_key - after).abs() > 0.05);
    assert!(crossfade);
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
    let (difference, peak, finite, meter_delta) = assert_no_alloc(|| {
        for organ in [&mut packed, &mut scalar] {
            organ.configure(settings);
            for note in 54..64 {
                organ.gate(Key::Manual(note), Some(0.5), &tuning);
            }
        }
        let mut max_difference = 0.0_f32;
        let mut peak = 0.0_f32;
        let mut finite = true;
        let mut meter_delta = 0.0_f32;
        for window in 0..192 {
            if window == 64 {
                settings.stops[3] = true;
            } else if window == 128 {
                settings.stops[0] = false;
            }
            packed.configure(settings);
            scalar.configure(settings);
            let mut output = [[0.0; 2]; CONTROL_FRAMES];
            packed.render(&expressions, &mut output);
            for pair in output {
                let reference = scalar.tick(1.0);
                for (value, wanted) in pair.into_iter().zip(reference) {
                    finite &= value.is_finite() && wanted.is_finite();
                    max_difference = max_difference.max((value - wanted).abs());
                    peak = peak.max(wanted.abs());
                }
            }
            for (packed, scalar) in packed.slots.iter().zip(&scalar.slots) {
                if let (Some(packed), Some(scalar)) = (&packed.voice, &scalar.voice) {
                    meter_delta = meter_delta.max((packed.meter - scalar.meter).abs());
                }
            }
        }
        (max_difference, peak, finite, meter_delta)
    });
    assert!(finite && peak > 0.1);
    assert!(meter_delta < 2e-6, "max meter delta {meter_delta}");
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
        organ.configure(settings);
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
