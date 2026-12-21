use super::{Articulation, Build};
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Legato {
    #[default]
    Off,
    Hammer,
    Slide,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Attack {
    Pluck(Articulation),
    Hammer,
    PullOff,
    Slide { duration_us: u32 },
}
impl Legato {
    pub(super) fn attack(
        self,
        art: Articulation,
        from: Option<u8>,
        to: u8,
        slide_us: u32,
    ) -> Attack {
        let mode = match art {
            Articulation::Slide => Self::Slide,
            Articulation::Normal => self,
            _ => Self::Off,
        };
        if let Some(f) = from
            && (1..=5).contains(&f.abs_diff(to))
        {
            match mode {
                Self::Hammer => {
                    return if to > f {
                        Attack::Hammer
                    } else {
                        Attack::PullOff
                    };
                }
                Self::Slide => {
                    return Attack::Slide {
                        duration_us: slide_us,
                    };
                }
                Self::Off => {}
            }
        }
        Attack::Pluck(if art == Articulation::Slide {
            Articulation::Normal
        } else {
            art
        })
    }
}
/// Negative guitar wheel values start a pre-bend. Move to centre to release it.
pub fn bend_cents(build: Build, wheel: f32, semitones: u8) -> f32 {
    let x = wheel.clamp(-1., 1.);
    (if matches!(build, Build::Bass { .. }) {
        x
    } else {
        x.abs()
    }) * 100.
        * f32::from(semitones)
}
