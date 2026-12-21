use crate::dsp::{FS, TAU};
/// RBJ biquad, transposed direct form II.
#[derive(Clone, Default)]
pub struct Biquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1: f32,
    z2: f32,
}
pub enum Kind {
    Lp,
    Hp,

    Peak(f32),
    LowShelf(f32),
    HighShelf(f32),
}
impl Biquad {
    pub fn new(kind: Kind, f: f32, q: f32) -> Self {
        let mut b = Biquad::default();
        b.set(kind, f, q);
        b
    }
    pub fn set(&mut self, kind: Kind, f: f32, q: f32) {
        self.set_fs(kind, f, q, FS);
    }
    pub fn new_fs(kind: Kind, f: f32, q: f32, fs: f32) -> Self {
        let mut b = Biquad::default();
        b.set_fs(kind, f, q, fs);
        b
    }
    pub fn set_fs(&mut self, kind: Kind, f: f32, q: f32, fs: f32) {
        let w = TAU * f.clamp(5.0, 0.49 * fs) / fs;
        let (s, c) = w.sin_cos();
        let al = s / (2.0 * q);
        let (b0, b1, b2, a0, a1, a2) = match kind {
            Kind::Lp => (
                (1.0 - c) / 2.0,
                1.0 - c,
                (1.0 - c) / 2.0,
                1.0 + al,
                -2.0 * c,
                1.0 - al,
            ),
            Kind::Hp => (
                (1.0 + c) / 2.0,
                -(1.0 + c),
                (1.0 + c) / 2.0,
                1.0 + al,
                -2.0 * c,
                1.0 - al,
            ),

            Kind::Peak(g) => {
                let a = 10f32.powf(g / 40.0);
                (
                    1.0 + al * a,
                    -2.0 * c,
                    1.0 - al * a,
                    1.0 + al / a,
                    -2.0 * c,
                    1.0 - al / a,
                )
            }
            Kind::LowShelf(g) | Kind::HighShelf(g) => {
                let a = 10f32.powf(g / 40.0);
                let sq = 2.0 * a.sqrt() * al;
                if matches!(kind, Kind::LowShelf(_)) {
                    (
                        a * ((a + 1.0) - (a - 1.0) * c + sq),
                        2.0 * a * ((a - 1.0) - (a + 1.0) * c),
                        a * ((a + 1.0) - (a - 1.0) * c - sq),
                        (a + 1.0) + (a - 1.0) * c + sq,
                        -2.0 * ((a - 1.0) + (a + 1.0) * c),
                        (a + 1.0) + (a - 1.0) * c - sq,
                    )
                } else {
                    (
                        a * ((a + 1.0) + (a - 1.0) * c + sq),
                        -2.0 * a * ((a - 1.0) + (a + 1.0) * c),
                        a * ((a + 1.0) + (a - 1.0) * c - sq),
                        (a + 1.0) - (a - 1.0) * c + sq,
                        2.0 * ((a - 1.0) - (a + 1.0) * c),
                        (a + 1.0) - (a - 1.0) * c - sq,
                    )
                }
            }
        };
        self.b0 = b0 / a0;
        self.b1 = b1 / a0;
        self.b2 = b2 / a0;
        self.a1 = a1 / a0;
        self.a2 = a2 / a0;
    }
    #[inline]
    pub fn tick(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.z1;
        self.z1 = self.b1 * x - self.a1 * y + self.z2;
        self.z2 = self.b2 * x - self.a2 * y;
        y
    }
}
impl Biquad {
    pub fn update(&mut self, next: Self) {
        *self = Self {
            z1: self.z1,
            z2: self.z2,
            ..next
        };
    }
}
