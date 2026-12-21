pub const FS: f32 = 48_000.0;
pub const PI: f32 = std::f32::consts::PI;
pub const TAU: f32 = std::f32::consts::TAU;

#[derive(Clone)]
pub struct Rng(pub u32);
impl Rng {
    pub fn new(seed: u32) -> Self {
        Rng(seed.wrapping_mul(2_654_435_761).max(1))
    }
    #[inline]
    pub fn next_u32(&mut self) -> u32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        x
    }
    /// Uniform in [-1, 1).
    #[inline]
    pub fn bi(&mut self) -> f32 {
        (self.next_u32() as f32 / 2_147_483_648.0) - 1.0
    }
    /// Uniform in [0, 1).
    #[inline]
    pub fn uni(&mut self) -> f32 {
        self.next_u32() as f32 / 4_294_967_296.0
    }
}
pub fn undb(d: f32) -> f32 {
    10f32.powf(d / 20.0)
}
pub struct DcBlock {
    r: f32,
    x1: f32,
    y1: f32,
}
impl DcBlock {
    pub fn new(fc: f32) -> Self {
        DcBlock {
            r: 1.0 - TAU * fc / FS,
            x1: 0.0,
            y1: 0.0,
        }
    }
    #[inline]
    pub fn tick(&mut self, x: f32) -> f32 {
        let y = x - self.x1 + self.r * self.y1;
        self.x1 = x;
        self.y1 = y;
        y
    }
}

#[derive(Clone, Copy, Default)]
pub struct Filter {
    a: f32,
    b: f32,
    c: f32,
    d: f32,
    e: f32,
    x: f32,
    y: f32,
}
#[derive(Clone, Copy)]
pub enum Kind {
    High,
    Band,
    Low,
}
impl Filter {
    pub fn new(mode: Kind, f: f32, q: f32) -> Self {
        let (s, c) = (TAU * f / FS).sin_cos();
        let h = s / (2. * q);
        let k = 1. / (1. + h);
        let (a, b, z) = match mode {
            Kind::High => ((1. + c) * 0.5, -1. - c, (1. + c) * 0.5),
            Kind::Low => ((1. - c) * 0.5, 1. - c, (1. - c) * 0.5),
            Kind::Band => (h, 0., -h),
        };
        Self {
            a: a * k,
            b: b * k,
            c: z * k,
            d: 2. * c * k,
            e: (h - 1.) * k,
            x: 0.,
            y: 0.,
        }
    }
    pub fn tick(&mut self, v: f32) -> f32 {
        let out = self.a * v + self.x;
        self.x = self.b * v + self.d * out + self.y;
        self.y = self.c * v + self.e * out;
        out
    }
    pub fn reset(&mut self) {
        self.x = 0.;
        self.y = 0.;
    }
}
