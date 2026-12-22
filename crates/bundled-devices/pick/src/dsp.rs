pub const FS: f32 = 48_000.0;
pub const PI: f32 = std::f32::consts::PI;
pub const TAU: f32 = std::f32::consts::TAU;

#[derive(Clone)]
pub struct Rng(klang_dsp::rng::Rng);

impl Rng {
    pub fn new(seed: u32) -> Self {
        Self(klang_dsp::rng::Rng::from_index(seed))
    }

    #[inline]
    pub fn bi(&mut self) -> f32 {
        self.0.rounded_bipolar()
    }

    #[inline]
    pub fn uni(&mut self) -> f32 {
        self.0.rounded_unipolar()
    }
}
pub use komponist_device_core::dsp::amplitude_from_db as undb;
pub struct DcBlock(klang_dsp::dc_block::DcBlock);

impl DcBlock {
    pub fn new(fc: f32) -> Self {
        Self(klang_dsp::dc_block::DcBlock::new(fc, FS))
    }
    #[inline]
    pub fn tick(&mut self, x: f32) -> f32 {
        self.0.process(x, 0.)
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
