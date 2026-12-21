#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Direction {
    #[default]
    Auto,
    Down,
    Up,
}
#[derive(Clone, Copy, Debug, Default)]
pub enum Grid {
    #[default]
    Eighth,
    Sixteenth,
}

#[derive(Clone, Copy, Debug)]
pub struct Strum {
    pub window_ms: u8,
    pub duration_ms: u8,
    pub direction: Direction,
    pub grid: Grid,
    /// MIDI velocity for unused strings. Zero omits them.
    pub muted: u8,
}
impl Default for Strum {
    fn default() -> Self {
        Self {
            window_ms: 25,
            duration_ms: 30,
            direction: Direction::Auto,
            grid: Grid::Eighth,
            muted: 0,
        }
    }
}
#[derive(Clone, Copy, Debug)]
pub(super) struct Stroke {
    pub start: u64,
    pub up: bool,
    pub first: usize,
    pub span: u64,
    pub used: u8,
}
impl Stroke {
    pub fn new(
        cfg: Strum,
        now: u64,
        beats: Option<f64>,
        previous: Option<Self>,
        velocity: u8,
        mask: u8,
    ) -> Self {
        let up = match cfg.direction {
            Direction::Up => true,
            Direction::Down => false,
            Direction::Auto => match beats {
                Some(b) => {
                    let strokes = match cfg.grid {
                        Grid::Eighth => 2.,
                        Grid::Sixteenth => 4.,
                    };
                    (b * strokes).round() as i64 & 1 != 0
                }
                None => previous.is_some_and(|s| now.saturating_sub(s.start) < 250_000 && !s.up),
            },
        };
        let first = if up {
            7 - mask.leading_zeros() as usize
        } else {
            mask.trailing_zeros() as usize
        };
        let span =
            u64::from(cfg.duration_ms.min(80)) * 1000 * (254 - u64::from(velocity.min(127))) / 254;
        Self {
            start: now,
            up,
            first,
            span,
            used: 0,
        }
    }
    pub fn time(self, course: usize, count: usize, now: u64) -> u64 {
        let dist = if self.up {
            self.first.saturating_sub(course)
        } else {
            course.saturating_sub(self.first)
        };
        now.max(
            self.start
                .saturating_add(self.span * dist as u64 / (count - 1) as u64),
        )
    }
}
