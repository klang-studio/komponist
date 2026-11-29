//! The chip channel: exact tables, the noise register, the volume table, smooth against raw steps
//! and the wave graph's display values.

use super::*;
use crate::chip::{
    GAIN, Lfsr, NOISE_PERIODS, Osc, PULSES, Source, TRIANGLE, noise_index, noise_rate, sample,
};
use crate::engine::NOISE_RUN_IN;
use crate::params::shape;

#[test]
fn the_pulse_and_triangle_tables_are_exact() {
    let high = |table: &[u8; 32]| table.iter().take_while(|v| **v == 15).count();
    assert_eq!(PULSES.map(|t| high(&t)), [4, 8, 16, 24]);
    for table in PULSES {
        let h = high(&table);
        assert!(table[h..].iter().all(|v| *v == 0));
    }
    assert_eq!(
        TRIANGLE,
        [
            0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 15, 14, 13, 12, 11, 10, 9, 8, 7,
            6, 5, 4, 3, 2, 1, 0
        ]
    );
    // Raw, the oscillator plays the tables step by step from step 1: a quarter step per sample
    // gives every value four times.
    for table in PULSES.iter().chain([&TRIANGLE]) {
        let mut osc = Osc::default();
        let played: Vec<f32> = (0..256)
            .map(|_| osc.next(Source::Table(table, 0.25), false))
            .collect();
        let expected: Vec<f32> = (0..256).map(|n| sample(table[(n / 4) % 32])).collect();
        assert_eq!(played, expected);
    }
}

#[test]
fn the_volume_table_is_linear_in_sixteen_steps() {
    assert_eq!(GAIN[0], 0.0);
    assert_eq!(GAIN[15], 1.0);
    for (i, gain) in GAIN.iter().enumerate() {
        assert!((gain - i as f32 / 15.0).abs() < 1e-7);
    }
    // In the engine: volume steps 15 and 5 differ by a third in amplitude (smooth off, pulse).
    let level = |value: i8| {
        let data = data_with(Lane::Vol, &[value]);
        let (mut p, _) = pixel_with(data, &[("smooth", 0.0)]);
        p.note_on(57, 127);
        peak(&run(&mut p, 4800, 256)[0][2400..])
    };
    let ratio = level(5) / level(15);
    assert!((ratio - 1.0 / 3.0).abs() < 0.02, "{ratio}");
}

#[test]
fn the_noise_register_has_its_periods() {
    let period = |short: bool| {
        let mut lfsr = Lfsr::default();
        let start = lfsr.state();
        (1..=40_000)
            .find(|_| {
                lfsr.clock(short);
                lfsr.state() == start
            })
            .unwrap()
    };
    assert_eq!(period(false), 32_767);
    assert_eq!(period(true), 93);
}

#[test]
fn the_noise_period_table_gives_sixteen_coarse_pitches() {
    assert!(NOISE_PERIODS.windows(2).all(|w| w[0] < w[1]));
    assert_eq!(NOISE_PERIODS[0], 4);
    assert_eq!(NOISE_PERIODS[15], 4068);
    assert!((noise_rate(0) - 447_443.25).abs() < 0.01);
    // Higher notes clock faster; the 16 pitches lie between C1 and C6.
    assert_eq!(noise_index(24.0), 15);
    assert_eq!(noise_index(84.0), 0);
    assert_eq!(noise_index(10.0), 15);
    assert_eq!(noise_index(120.0), 0);
    let indices: Vec<usize> = (24..=84).map(|n| noise_index(n as f32)).collect();
    assert!(indices.windows(2).all(|w| w[0] >= w[1]));
    // Short noise repeats after 93 clocks: its output is periodic, long noise is not.
    let render = |short: bool| {
        let mut osc = Osc::default();
        (0..93 * 8)
            .map(|_| osc.next(Source::Noise(1.0, short), false))
            .collect::<Vec<f32>>()
    };
    let short = render(true);
    assert_eq!(short[1..94], short[94..187]);
    let long = render(false);
    assert_ne!(long[1..94], long[94..187]);
}

/// The share of the power outside the harmonics of a tone at `bin` (± 3 bins), in all of the
/// spectrum and above half the Nyquist frequency.
fn alias_shares(x: &[f32], bin: usize) -> (f64, f64) {
    let s = spectrum(x);
    let harmonic = |i: usize| {
        let k = ((i as f64) / bin as f64).round() as usize;
        k >= 1 && i.abs_diff(k * bin) <= 3
    };
    let total: f64 = s[8..].iter().sum();
    let alias = |from: usize| -> f64 {
        s.iter()
            .enumerate()
            .skip(from.max(8))
            .filter(|(i, _)| !harmonic(*i))
            .map(|(_, p)| p)
            .sum()
    };
    (alias(0) / total, alias(s.len() / 2) / total)
}

#[test]
fn smooth_steps_do_not_fold_back_above_half_nyquist() {
    const N: usize = 8192;
    const BIN: usize = 250;
    // 1464.84 Hz is bin 250 of an 8192-point transform at 48 kHz: key 90 minus 17.79 cents. 8192
    // is no multiple of 250, so the harmonics up to twice the sample rate fold back to bin
    // |8192 − 250 k| or |16384 − 250 k|, at least 58 bins away from every harmonic and its mask
    // (higher, much weaker ones can land closer). A tone at 48 kHz / 32 would fold every harmonic
    // onto another one, where the masks hide it.
    let render = |smooth: f64| {
        let (mut p, _) = pixel(&[("smooth", smooth), ("pulse_width", 1.0), ("fine", -17.79)]);
        p.note_on(90, 127);
        let out = run(&mut p, 4096 + N, 512);
        out[0][4096..].to_vec()
    };
    let (raw, smooth) = (render(0.0), render(1.0));
    let (raw_all, raw_high) = alias_shares(&raw, BIN);
    let (smooth_all, smooth_high) = alias_shares(&smooth, BIN);
    assert!(raw_all > 1e-3, "the raw steps alias: {raw_all}");
    assert!(
        smooth_all < raw_all / 10.0,
        "smooth {smooth_all} vs raw {raw_all}"
    );
    assert!(
        smooth_high < raw_high / 10.0,
        "above Nyquist/2: smooth {smooth_high} vs raw {raw_high}"
    );
    // The 17th harmonic (24.9 kHz) folds back to 23.1 kHz, bin 3942, on its own. Right below
    // Nyquist a two-sample polyBLEP damps least, but it still takes most of it away.
    let fold = |x: &[f32]| {
        let s = spectrum(x);
        let total: f64 = s[8..].iter().sum();
        let at = N - 17 * BIN;
        s[at - 2..=at + 2].iter().sum::<f64>() / total
    };
    let (raw_fold, smooth_fold) = (fold(&raw), fold(&smooth));
    assert!(raw_fold > 1e-3, "the fold is measured: {raw_fold}");
    assert!(
        smooth_fold < raw_fold / 4.0,
        "fold of harmonic 17: smooth {smooth_fold} vs raw {raw_fold}"
    );
}

#[test]
fn the_wave_graph_gets_the_values_of_every_shape() {
    let mut wave = crate::templates::SINE;
    wave[3] = 0;
    let (_, handle) = pixel(&[]);
    handle.set_wave(&wave);
    for (width, table) in PULSES.iter().enumerate() {
        assert_eq!(
            handle.display_wave(shape::PULSE as f64, width as f64, 0.0),
            *table
        );
    }
    assert_eq!(
        handle.display_wave(shape::TRIANGLE as f64, 2.0, 0.0),
        TRIANGLE
    );
    assert_eq!(handle.display_wave(shape::CUSTOM as f64, 2.0, 0.0), wave);
    // Noise: 32 clocks of the register after the run-in, the same every time.
    let snapshot = |short: bool| {
        let mut lfsr = Lfsr::default();
        for _ in 0..NOISE_RUN_IN {
            lfsr.clock(short);
        }
        std::array::from_fn::<u8, 32, _>(|_| {
            lfsr.clock(short);
            lfsr.level()
        })
    };
    let long = handle.display_wave(shape::NOISE as f64, 2.0, 0.0);
    let short = handle.display_wave(shape::NOISE as f64, 2.0, 1.0);
    assert_eq!(long, snapshot(false));
    assert_eq!(short, snapshot(true));
    assert_ne!(long, short);
    for values in [long, short] {
        assert!(values.iter().all(|v| *v == 0 || *v == 15));
        assert!(values.contains(&0) && values.contains(&15));
    }
}
