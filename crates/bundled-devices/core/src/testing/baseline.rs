//! Same-machine render and timing comparisons for DSP refactors.
//!
//! Run the ignored `dsp_baseline` tests in release with `--nocapture --test-threads=1`
//! on both revisions with the same toolchain. Diff the lines starting with `audio `
//! separately from `timing `. Hashes include signed zeroes and are local diagnostics,
//! not cross-platform fixtures. Keep the preset feature checks for those.

use std::{
    hash::{DefaultHasher, Hasher},
    time::{Duration, Instant},
};

use super::{Effect, Stereo, assert_same, frames, peak, rms, silence};
use assert_no_alloc::assert_no_alloc;

/// A chord followed by an overlapping note and a release, timed in host frames.
/// The same events fall on the same samples under any partition.
fn render(
    instrument: Effect,
    preset: usize,
    keys: &[u8],
    rate: f32,
    blocks: &[usize],
) -> (Stereo, u32, Duration) {
    let (&last, chord) = keys.split_last().expect("notes for the phrase");
    let mut dsp = instrument.preset(rate, preset);
    let mut audio = silence(frames(0.5, rate));
    let [left, right] = &mut audio;
    let mut sizes = blocks.iter().copied().cycle();
    let mut cursor = 0;
    let start = Instant::now();
    assert_no_alloc(|| {
        for (stage, end) in [0.125, 0.3, 0.5]
            .map(|s| frames(s, rate))
            .into_iter()
            .enumerate()
        {
            match stage {
                0 => chord.iter().for_each(|&key| dsp.note_on(key, 94)),
                1 => dsp.note_on(last, 78),
                _ => keys.iter().for_each(|&key| dsp.note_off(key)),
            }
            while cursor < end {
                let next = (cursor + sizes.next().unwrap()).min(end);
                dsp.process(
                    [&[]; 2],
                    [&mut left[cursor..next], &mut right[cursor..next]],
                );
                cursor = next;
            }
        }
    });
    let elapsed = start.elapsed();
    assert!(audio.iter().flatten().all(|v| v.is_finite()));
    assert!(audio.iter().any(|channel| peak(channel) > 1e-6));
    (audio, dsp.latency(), elapsed)
}

fn preset_index(instrument: Effect, name: &str) -> usize {
    instrument
        .spec
        .presets()
        .iter()
        .position(|p| p.name == name)
        .unwrap_or_else(|| panic!("missing preset {name}"))
}

/// Require deterministic playback at a fixed block size before comparing
/// against an irregular partition with the device's rounding tolerance.
pub fn assert_partition(instrument: Effect, name: &str, keys: &[u8], rate: f32, tolerance: f32) {
    let preset = preset_index(instrument, name);
    let (a, latency, _) = render(instrument, preset, keys, rate, &[128]);
    let (repeat, repeat_latency, _) = render(instrument, preset, keys, rate, &[128]);
    assert_eq!(latency, repeat_latency);
    assert_same(&a, &repeat, name);
    let (b, other, _) = render(instrument, preset, keys, rate, &[1, 32, 73, 64, 256, 512]);
    assert_eq!(latency, other);
    if tolerance == 0. {
        assert_same(&a, &b, name);
    } else {
        let max_error = a
            .iter()
            .flatten()
            .zip(b.iter().flatten())
            .map(|(x, y)| (x - y).abs())
            .fold(0.0_f32, f32::max);
        assert!(
            max_error <= tolerance,
            "{name}: maximum sample error {max_error}"
        );
    }
}

/// Warm up, then time five independent renders. The timed interval excludes
/// activation, output allocation, and all measurements of the rendered audio.
pub fn report(instrument: Effect, name: &str, keys: &[u8]) {
    let preset = preset_index(instrument, name);
    for rate in [44_100., 48_000., 88_200., 96_000., 192_000.] {
        let label = format!("{} {name} {rate}", instrument.spec.catalog.id);
        let (reference, latency, _) = render(instrument, preset, keys, rate, &[128]);
        let mut times = [Duration::ZERO; 5];
        for time in &mut times {
            let (audio, delay, elapsed) = render(instrument, preset, keys, rate, &[128]);
            *time = elapsed;
            assert_eq!(delay, latency, "{label}");
            assert_same(&reference, &audio, &label);
        }
        times.sort_unstable();
        fingerprint(&label, &reference, latency);
        let ns = times[2].as_secs_f64() * 1e9 / reference[0].len() as f64;
        println!("timing {label} median_ns_per_frame={ns:.2}");
    }
}

fn fingerprint(label: &str, reference: &Stereo, latency: u32) {
    for (i, samples) in reference.iter().enumerate() {
        let mut digest = DefaultHasher::new();
        for sample in samples {
            digest.write_u32(sample.to_bits());
        }
        println!(
            "audio {label} ch={i} latency={latency} peak={} rms={} bits={:016x}",
            peak(samples),
            rms(samples),
            digest.finish()
        );
    }
}

/// Check the full stereo response, including the wet tail after the direct impulse.
pub fn report_impulse(effect: Effect, name: &str) {
    let preset = preset_index(effect, name);
    for rate in [44_100., 48_000., 88_200., 96_000., 192_000.] {
        let label = format!("{} {name} {rate}", effect.spec.catalog.id);
        let input = super::impulse(frames(1., rate));
        let mut dsp = effect.preset(rate, preset);
        let reference = super::play(&mut *dsp, &input, 128, &[]);
        let mut other = effect.preset(rate, preset);
        let replay = super::play(&mut *other, &input, 73, &[]);
        assert_eq!(dsp.latency(), other.latency());
        assert_same(&reference, &replay, &label);
        for channel in &reference {
            assert!(channel.iter().all(|v| v.is_finite()));
            assert!(peak(&channel[frames(0.1, rate)..]) > 1e-6);
        }
        fingerprint(&label, &reference, dsp.latency());
    }
}
