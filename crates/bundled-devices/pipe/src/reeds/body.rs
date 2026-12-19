//! The treble fit was derived by measurement from Levieuxtoby’s accordion
//! register recordings (Wikimedia Commons, CC BY-SA 4.0), e.g.
//! <https://commons.wikimedia.org/wiki/File:Voix_basson.ogg>. The DSP ships
//! filter coefficients and no recording.

use klang_dsp::biquad::{Biquad, BiquadCoefs};
use komponist_device_core::dsp::{OnePole, pole};

// L, M−/M/M+, and H use three body fits. Push and pull share the same fit.
const RADIATION_HZ: [f32; 3] = [200.0, 2_200.0, 1_050.0];
const BODY_CUTOFF_HZ: [f32; 3] = [16_100.0, 4_810.0, 5_030.0];
const BODY_PEAKS: [[(f32, f32, f32); 3]; 3] = [
    [
        (611.0, -1.4, 0.9),
        (1_887.0, 1.4, 1.54),
        (3_230.0, 0.7, 0.52),
    ],
    [
        (440.0, -0.8, 1.02),
        (1_443.0, 1.7, 1.77),
        (4_500.0, 0.1, 1.0),
    ],
    [
        (600.0, 0.0, 1.0),
        (1_747.0, 1.4, 2.98),
        (5_862.0, 0.7, 1.69),
    ],
];

struct BodyFilter {
    radiation: OnePole,
    radiation_pole: f32,
    peaks: [Biquad; 3],
    peak_coefs: [BiquadCoefs; 3],
    low_pass: [OnePole; 2],
    low_pass_pole: f32,
}

impl BodyFilter {
    fn new(index: usize, rate: f32) -> Self {
        Self {
            radiation: OnePole::default(),
            radiation_pole: pole(RADIATION_HZ[index], rate),
            peaks: [Biquad::default(); 3],
            peak_coefs: BODY_PEAKS[index]
                .map(|(hz, db, q)| BiquadCoefs::peaking(hz.min(0.45 * rate), q, db, rate)),
            low_pass: [OnePole::default(); 2],
            low_pass_pole: pole(BODY_CUTOFF_HZ[index], rate),
        }
    }

    fn tick(&mut self, input: f32) -> f32 {
        let mut output = self.radiation.hp(input, self.radiation_pole);
        for (peak, coefs) in self.peaks.iter_mut().zip(&self.peak_coefs) {
            output = peak.tick(output, coefs);
        }
        for low_pass in &mut self.low_pass {
            output = low_pass.lp(output, self.low_pass_pole);
        }
        output
    }
}

/// Fitted body for the treble side. Feed the sum of keys for each bank once per sample.
pub(super) struct TrebleBody([BodyFilter; 3]);

impl TrebleBody {
    pub(super) fn new(rate: f32) -> Self {
        Self(std::array::from_fn(|index| BodyFilter::new(index, rate)))
    }

    pub(super) fn tick(&mut self, banks: [f32; 3]) -> f32 {
        self.0
            .iter_mut()
            .zip(banks)
            .map(|(filter, sample)| filter.tick(sample))
            .sum()
    }
}

impl TrebleBody {
    pub(super) fn reset(&mut self) {
        for filter in &mut self.0 {
            filter.radiation.reset();
            filter.peaks.iter_mut().for_each(Biquad::reset);
            filter.low_pass.iter_mut().for_each(OnePole::reset);
        }
    }
}

/// The unfitted bass and harmonium cabinets use short reflections of their
/// own. Neither side shares the reference treble equaliser.
pub(super) struct Cabinet {
    filters: [Biquad; 6],
    coefs: [BiquadCoefs; 6],
    reflections: crate::dsp::Delay,
    taps: [(f32, f32); 3],
}

impl Cabinet {
    pub(super) fn new(rate: f32, bass: bool) -> Self {
        let (peaks, cut, high_pass, taps) = if bass {
            (
                [(300.0, 4.0, 1.2), (900.0, 4.0, 1.4), (2_000.0, 3.0, 1.8)],
                5_000.0,
                60.0,
                [(1.3, 0.4), (2.4, -0.3), (3.8, 0.2)],
            )
        } else {
            // A larger harmonium cabinet, using the spike's darker chambers.
            (
                [(420.0, 3.0, 1.2), (1_250.0, 3.0, 1.5), (2_600.0, 2.0, 1.8)],
                5_800.0,
                90.0,
                [(1.9, 0.36), (3.1, -0.25), (4.4, 0.16)],
            )
        };
        let limit = |hz: f32| hz.min(rate * 0.45);
        let [a, b, c] = peaks.map(|(hz, db, q)| BiquadCoefs::peaking(limit(hz), q, db, rate));
        let taps = taps.map(|(ms, gain)| (ms * 0.001 * rate, gain));
        Self {
            filters: [Biquad::default(); 6],
            coefs: [
                a,
                b,
                c,
                BiquadCoefs::low_pass(limit(cut), 0.6, rate),
                BiquadCoefs::low_pass(limit(cut * 1.4), 0.6, rate),
                BiquadCoefs::high_pass(limit(high_pass), 0.7, rate),
            ],
            reflections: crate::dsp::Delay::new(taps[2].0),
            taps,
        }
    }

    pub(super) fn reset(&mut self) {
        self.filters.iter_mut().for_each(Biquad::reset);
        self.reflections.reset();
    }

    pub(super) fn tick(&mut self, mut signal: f32) -> f32 {
        for (filter, coefs) in self.filters[..3].iter_mut().zip(&self.coefs) {
            signal = filter.tick(signal, coefs);
        }
        self.reflections.push(signal);
        for (delay, level) in self.taps {
            signal += level * self.reflections.read(delay);
        }
        for (filter, coefs) in self.filters[3..].iter_mut().zip(&self.coefs[3..]) {
            signal = filter.tick(signal, coefs);
        }
        signal
    }
}

#[cfg(test)]
mod tests {
    use super::TrebleBody;

    #[test]
    fn a_shared_body_matches_filtering_each_key_separately() {
        let (mut combined, mut first, mut second) = (
            TrebleBody::new(48_000.0),
            TrebleBody::new(48_000.0),
            TrebleBody::new(48_000.0),
        );
        let mut peak = 0.0_f32;
        for i in 0..4_800 {
            let t = i as f32;
            let a = [(0.017 * t).sin(), (0.042 * t).sin(), (0.121 * t).sin()];
            let b = [(0.025 * t).cos(), (0.063 * t).cos(), (0.182 * t).cos()];
            let shared = combined.tick(std::array::from_fn(|index| a[index] + b[index]));
            let individual = first.tick(a) + second.tick(b);
            assert!((shared - individual).abs() < 2e-5);
            peak = peak.max(shared.abs());
        }
        assert!(peak > 0.1);
    }
}
