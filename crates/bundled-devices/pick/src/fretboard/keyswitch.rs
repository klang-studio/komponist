#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Articulation {
    #[default]
    Normal,
    PalmMute,
    Harmonic,
    Dead,
    Slide,
}

impl Articulation {
    pub fn from_key(key: u8) -> Option<Self> {
        Some(match key {
            12 => Self::Normal,
            14 => Self::PalmMute,
            16 => Self::Harmonic,
            17 => Self::Dead,
            19 => Self::Slide,
            _ => return None,
        })
    }
}
