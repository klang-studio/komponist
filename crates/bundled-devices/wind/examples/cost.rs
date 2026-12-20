//! Offline timing probe for the reed DSP. Run with --release.
use komponist_device_core::Dsp;
use komponist_model::params::ParamId;
use komponist_wind::{SPEC, Wind};
use std::{hint::black_box, time::Instant};

fn main() {
    for (count, tails) in [(1, false), (8, false), (8, true)] {
        let mut w = Wind::default();
        for (id, value) in [
            ("voices", if count == 1 { 0. } else { 1. }),
            ("growl", 0.15),
            ("ww_size", 34.),
            ("ww_exciter", 1.),
        ] {
            w.set_param(SPEC.wire(&ParamId::new(id)).unwrap() as usize, value);
        }
        for k in 0..count {
            w.note_on(36 + k * 3, 87);
        }
        let mut times = [0.; 5];
        let mut left = [0.; 256];
        let mut right = [0.; 256];
        for time in &mut times {
            let start = Instant::now();
            for block in 0..750 {
                if tails && block % 30 == 0 {
                    for k in 0..4 {
                        let key = 36 + k * 3;
                        w.note_off(key);
                        w.note_on(key, 87);
                    }
                }
                w.process([&[]; 2], [&mut left, &mut right]);
                black_box((&left, &right));
            }
            *time = start.elapsed().as_secs_f64() * 100. / 4.;
        }
        times.sort_by(f64::total_cmp);
        println!(
            "{count} active, extra releases={tails}, 48 kHz, median elapsed time {:.3}% of real time",
            times[2]
        );
    }
}
