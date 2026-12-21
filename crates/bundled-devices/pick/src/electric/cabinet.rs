use super::filter::{Biquad, Kind};
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum CabKind {
    OneTwelve,
    TwoTwelve,
    FourTwelve,
    BassFourTen,
}

pub struct Cabinet {
    f: [Biquad; 7],
    count: usize,
}
impl Cabinet {
    /// `off_axis` 0 (on axis) … 1 (edge of the cone).
    pub fn new(kind: CabKind, off_axis: f32) -> Self {
        let top = |f: f32| f * (1.0 - 0.45 * off_axis);
        let filters: &[Biquad] = match kind {
            CabKind::OneTwelve => &[
                Biquad::new(Kind::Hp, 85.0, 1.1),
                Biquad::new(Kind::Peak(2.5), 120.0, 1.2),
                Biquad::new(Kind::Peak(-3.0), 700.0, 1.0),
                Biquad::new(Kind::Peak(4.0), 2600.0, 1.6),
                Biquad::new(Kind::Lp, top(5800.0), 0.9),
                Biquad::new(Kind::Lp, top(6500.0), 0.6),
            ],
            CabKind::TwoTwelve => &[
                Biquad::new(Kind::Hp, 80.0, 1.1),
                Biquad::new(Kind::Peak(3.0), 115.0, 1.2),
                Biquad::new(Kind::Peak(-3.5), 650.0, 1.0),
                Biquad::new(Kind::Peak(3.5), 2400.0, 1.4),
                Biquad::new(Kind::Peak(-6.0), 3900.0, 4.0),
                Biquad::new(Kind::Lp, top(5300.0), 0.9),
                Biquad::new(Kind::Lp, top(6000.0), 0.6),
            ],
            CabKind::FourTwelve => &[
                Biquad::new(Kind::Hp, 75.0, 1.2),
                Biquad::new(Kind::Peak(4.5), 105.0, 1.3),
                Biquad::new(Kind::Peak(-4.0), 600.0, 0.9),
                Biquad::new(Kind::Peak(3.5), 2200.0, 1.4),
                Biquad::new(Kind::Peak(-5.0), 3500.0, 3.5),
                Biquad::new(Kind::Lp, top(4700.0), 0.9),
                Biquad::new(Kind::Lp, top(5400.0), 0.6),
            ],
            CabKind::BassFourTen => &[
                Biquad::new(Kind::Hp, 42.0, 1.0),
                Biquad::new(Kind::Peak(2.0), 90.0, 1.0),
                Biquad::new(Kind::Peak(2.5), 1800.0, 1.2),
                Biquad::new(Kind::Lp, top(4200.0), 0.8),
                Biquad::new(Kind::Lp, top(5500.0), 0.6),
            ],
        };
        let mut f = std::array::from_fn(|_| Biquad::default());
        let count = filters.len();
        f[..count].clone_from_slice(filters);
        Cabinet { f, count }
    }
    #[inline]
    pub fn tick(&mut self, x: f32) -> f32 {
        let mut y = x;
        for b in &mut self.f[..self.count] {
            y = b.tick(y);
        }
        y
    }
}
impl Cabinet {
    pub fn update(&mut self, next: Self) {
        self.count = next.count;
        for (f, n) in self.f.iter_mut().zip(next.f) {
            f.update(n);
        }
    }
}
