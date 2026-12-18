//! Bowed bass contact and radiation.
use crate::dsp::*;
pub struct Contact {
    history: WgDelay,
    fs: f32,
    speed_coeff: f32,
    drift_coeff: f32,
    colour_rate: f32,
    period: f32,
    tap: CubicTap,
    bottom: f32,
    rounded: f32,
    random: Rng,
    drift: f32,
    slow: f32,
    broad: f32,
    low: f32,
    edge: f32,
    speed: f32,
}
impl Contact {
    pub fn new(seed: u32, fs: f32) -> Self {
        // Include the lowest bass string bent down an octave.
        Self::with_history(seed, fs, WgDelay::new(8192))
    }
    pub fn reset(&mut self, seed: u32) {
        *self = Self::with_history(seed, self.fs, self.history.cleared());
    }
    fn with_history(seed: u32, fs: f32, history: WgDelay) -> Self {
        Self {
            fs,
            speed_coeff: 20. / fs,
            drift_coeff: 100. / fs,
            colour_rate: 96000. / fs,
            period: f32::NAN,
            tap: CubicTap::new(2.),
            history,
            bottom: 0.,
            rounded: 0.,
            random: Rng::new(seed),
            drift: 0.,
            slow: 0.,
            broad: 0.,
            low: 0.,
            edge: 0.,
            speed: 0.,
        }
    }
    // A finite contact area rounds the returning corner. Lock the lowest strings
    // more firmly and let the free wave dominate higher up the fingerboard.
    pub fn outgoing(&mut self, free: f32, corner: f32, f0: f32, v: f32, drive: f32) -> f32 {
        let fs = self.fs;
        // Keep the corner aligned while the stroke settles after a reversal.
        self.speed += (v - self.speed) * self.speed_coeff;
        let change = ((v - self.speed).abs() / (v.abs() + 0.015) * 1.8).min(1.);
        let smooth = 0.19;
        self.edge += smooth * self.colour_rate * (corner - self.edge);
        // Two time scales of bow motion, plus coloured contact noise. All
        // excitation follows contact and speed, including on the trailing string.
        let w = self.random.bi();
        let k = self.drift_coeff;
        self.drift += k * (w - self.drift);
        self.slow += k * (self.drift - self.slow);
        self.broad += 0.19 * self.colour_rate * (w - self.broad);
        self.low += 0.018 * self.colour_rate * (self.broad - self.low);
        let cutoff = (5.0 * f0 + 230.) * (1. + 1.4 * change);
        let k = (TAU * cutoff / fs).min(0.65);
        self.bottom += k * (self.edge - self.bottom);
        self.rounded += k * (self.bottom - self.rounded);
        // Without traction the history still advances with the free wave.
        // Keep the filters and RNG above running across re-entry.
        if drive == 0. && free != 0. {
            self.history.push(free);
            return free;
        }
        let target = self.rounded * (1. + 2.2 * self.slow);
        let history = &mut self.history;
        // Recover the measured waveform one local period back. Increase the
        // contribution of the reference during acceleration and reversals.
        let period = fs / f0;
        if self.period != period {
            self.period = period;
            self.tap = CubicTap::new(period);
        }
        let previous = history.sample(self.tap);
        let lock = 0.36 + 0.64 * change;
        let target = lock * target + (1. - lock) * previous;
        let strength = 0.38 + 0.27 * change;
        let wave =
            free + drive * (strength * (target - free) + 0.085 * v * (self.broad - self.low));
        history.push(wave);
        wave
    }
}

// Radiation only: preserve the existing string/bridge feedback and wolf coupling.
// The two recordings share low-mid support, a hollow region near 630 Hz and
// a more rapid fall above the bridge peak than the original model.
pub struct Radiation([[Biquad; 5]; 2]);
impl Radiation {
    pub fn reset(&mut self) {
        for filter in self.0.iter_mut().flatten() {
            filter.reset();
        }
    }
    pub fn new() -> Self {
        Self(std::array::from_fn(|_| {
            [
                Biquad::new(Kind::LowShelf(5.), 190., 0.78),
                Biquad::new(Kind::Peak(5.), 126., 2.2),
                Biquad::new(Kind::Peak(4.), 397., 3.),
                Biquad::new(Kind::Peak(-8.), 638., 2.8),
                Biquad::new(Kind::HighShelf(-4.), 2360., 0.82),
            ]
        }))
    }
    pub fn tick(&mut self, mut x: [f32; 2]) -> [f32; 2] {
        for (s, bank) in x.iter_mut().zip(&mut self.0) {
            for f in bank {
                *s = f.tick(*s);
            }
        }
        x
    }
}
