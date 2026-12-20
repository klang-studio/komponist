//! Double-precision phase rotations shared by the carrier and growl oscillators.

#[derive(Clone, Copy)]
pub(super) struct Phase {
    pub sine: f64,
    pub cosine: f64,
}

impl Phase {
    pub const ZERO: Self = Self {
        sine: 0.,
        cosine: 1.,
    };

    pub fn from_angle(angle: f64) -> Self {
        let (sine, cosine) = angle.sin_cos();
        Self { sine, cosine }
    }

    pub fn advance(&mut self, step: Self) {
        *self = Self {
            sine: self.sine * step.cosine + self.cosine * step.sine,
            cosine: self.cosine * step.cosine - self.sine * step.sine,
        };
    }

    pub fn normalize(&mut self) {
        let length = (self.sine * self.sine + self.cosine * self.cosine).sqrt();
        self.sine /= length;
        self.cosine /= length;
    }

    /// Apply a small phase modulation (at most ±0.24 radians). On this interval
    /// the first omitted terms of the sine and cosine series are below 1e-8.
    pub fn modulated(mut self, angle: f64) -> Self {
        let squared = angle * angle;
        self.advance(Self {
            sine: angle * (1. + squared * (-1. / 6. + squared / 120.)),
            cosine: 1. + squared * (-0.5 + squared * (1. / 24. - squared / 720.)),
        });
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;

    #[test]
    fn small_modulation_matches_direct_phase() {
        for i in 0..128 {
            let angle = f64::from(i) * TAU / 128.;
            for offset in [-0.24, -0.12, 0., 0.12, 0.24] {
                let rotated = Phase::from_angle(angle).modulated(offset);
                let direct = Phase::from_angle(angle + offset);
                assert!((rotated.sine - direct.sine).abs() < 1e-8);
                assert!((rotated.cosine - direct.cosine).abs() < 1e-8);
            }
        }
    }
}
