//! Four-phase Kaiser-windowed sinc from #611, beta 7.5, 20 kHz at 192 kHz.
//! Store one half of the symmetric 64-tap filter. Both passes together
//! delay the signal by (63 - 3) / 4 = 15 input frames.
pub const DELAY: usize = 15;
const H: [f32; 32] = [
    3.696168e-05,
    7.301_345e-5,
    6.472_491e-5,
    -4.648651e-05,
    -0.00027359347,
    -0.000_529_627_7,
    -0.000_621_439_7,
    -0.000_328_933_9,
    0.0004400724,
    0.0014935913,
    0.002_313_017,
    0.0022166331,
    0.00072243118,
    -0.0020345593,
    -0.005_075_799,
    -0.006_771_719,
    -0.005_513_593,
    -0.00065833921,
    0.0066980182,
    0.01362157,
    0.016_212_34,
    0.01130988,
    -0.0015844178,
    -0.01906729,
    -0.034065468,
    -0.037_801_87,
    -0.022997864,
    0.012847729,
    0.065_489_97,
    0.12429454,
    0.17506552,
    0.20447099,
];
pub struct Oversampler {
    up: [f32; 16],
    down: [f32; 64],
}
impl Default for Oversampler {
    fn default() -> Self {
        Self {
            up: [0.; 16],
            down: [0.; 64],
        }
    }
}
impl Oversampler {
    #[inline]
    pub fn up(&mut self, x: f32) -> [f32; 4] {
        self.up.copy_within(0..15, 1);
        self.up[0] = x;
        let mut out = [0.; 4];
        for (i, c) in H.as_chunks::<4>().0.iter().enumerate() {
            for k in 0..4 {
                out[k] += c[k] * self.up[i] + c[3 - k] * self.up[15 - i];
            }
        }
        out.map(|v| v * 4.)
    }
    #[inline]
    pub fn down(&mut self, x: [f32; 4]) -> f32 {
        self.down.copy_within(4..64, 0);
        self.down[60..].copy_from_slice(&x);
        let mut acc = [0.; 4];
        let phases = self.down.as_chunks::<4>().0;
        for (i, h) in H.as_chunks::<4>().0.iter().enumerate() {
            for k in 0..4 {
                acc[k] += h[k] * (phases[i][k] + phases[15 - i][3 - k]);
            }
        }
        acc.iter().sum()
    }
}
