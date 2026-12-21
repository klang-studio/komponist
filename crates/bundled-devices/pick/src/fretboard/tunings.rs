#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tuning {
    #[default]
    Standard,
    DropD,
    Dadgad,
    OpenG,
    OpenD,
    HalfDown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Build {
    Classical,
    Steel,
    Twelve,
    Electric,
    Bass { five: bool },
}

/// Absolute fret numbers. The capo changes the first playable fret, never the last.
#[derive(Clone, Copy, Debug)]
pub struct Neck {
    pub(super) build: Build,
    pub(crate) open: [u8; 6],
    pub(super) count: usize,
    pub(crate) capo: u8,
    last: u8,
}

impl Neck {
    /// Bass accepts Standard and Drop D. Guitar-only tunings and the capo
    /// have no effect when switching to bass. A fifth low B stays at B0.
    pub fn new(build: Build, tuning: Tuning, capo: u8) -> Self {
        use Build::*;
        let open = match tuning {
            Tuning::Standard => [40, 45, 50, 55, 59, 64],
            Tuning::DropD => [38, 45, 50, 55, 59, 64],
            Tuning::Dadgad => [38, 45, 50, 55, 57, 62],
            Tuning::OpenG => [38, 43, 50, 55, 59, 62],
            Tuning::OpenD => [38, 45, 50, 54, 57, 62],
            Tuning::HalfDown => [39, 44, 49, 54, 58, 63],
        };
        if let Bass { five } = build {
            let e = if tuning == Tuning::DropD { 26 } else { 28 };
            return Self {
                build,
                open: if five {
                    [23, e, 33, 38, 43, 0]
                } else {
                    [e, 33, 38, 43, 0, 0]
                },
                count: if five { 5 } else { 4 },
                capo: 0,
                last: 20,
            };
        }
        Self {
            build,
            open,
            count: 6,
            capo: capo.min(12),
            last: match build {
                Classical => 19,
                Electric => 24,
                _ => 20,
            },
        }
    }
    /// Nominal scale lengths shared with the Pick spike.
    pub fn scale_mm(self) -> f32 {
        match self.build {
            Build::Classical => 650.0,
            Build::Bass { .. } => 864.0,
            Build::Steel | Build::Twelve => 645.0,
            Build::Electric => 648.0,
        }
    }

    pub(super) fn distance_mm(self, from: u8, to: u8) -> f32 {
        let remaining = |f: u8| (-f32::from(f) / 12.0).exp2();
        self.scale_mm() * (remaining(from) - remaining(to)).abs()
    }

    /// Open pitches, low to high, before applying the capo.
    pub fn open_keys(&self) -> &[u8] {
        &self.open[..self.count]
    }

    pub fn courses(&self) -> usize {
        self.count
    }
    pub fn range(&self) -> std::ops::RangeInclusive<u8> {
        self.open[0] + self.capo..=self.open[self.count - 1] + self.last
    }
    pub fn fret(&self, course: usize, key: u8) -> Option<u8> {
        if course >= self.count {
            return None;
        }
        key.checked_sub(self.open[course])
            .filter(|f| (self.capo..=self.last).contains(f))
    }
    pub(super) fn partner(&self, course: usize, key: u8) -> Option<u8> {
        (self.build == Build::Twelve).then(|| if course < 4 { key + 12 } else { key })
    }
}
