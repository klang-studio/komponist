//! Fixed-size playing state. Pass simultaneous notes together and advance the
//! monotonic microsecond clock before rendering through the next deadline.
mod assign;
mod keyswitch;
mod legato;
mod strum;
mod tunings;
pub use keyswitch::Articulation;
pub use legato::{Attack, Legato, bend_cents};
use strum::Stroke;
pub use strum::{Direction, Grid, Strum};
pub use tunings::{Build, Neck, Tuning};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Note {
    /// Unique while the note is live, including repeated pitches.
    pub id: u32,
    pub key: u8,
    pub velocity: u8,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    Start {
        note: Note,
        fret: u8,
        partner: Option<u8>,
        attack: Attack,
        point_offset_mm: f32,
    },
    /// An unused string brushed during a chord.
    Muted {
        velocity: u8,
    },
    /// Replaced by a new pluck on the same course.
    Cut {
        id: u32,
    },
    /// Physical finger lift, even when the pedal defers damping.
    Lift {
        id: u32,
        fret: u8,
    },
    Damp {
        id: u32,
    },
    Shift {
        from: u8,
        to: u8,
        elapsed_us: u64,
        distance_mm: f32,
        speed_mm_s: f32,
    },
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Timed {
    pub at_us: u64,
    pub course: usize,
    pub event: Event,
}
#[derive(Clone, Copy, Debug)]
pub struct Settings {
    pub position: Option<u8>,
    pub open_strings: bool,
    pub strum: Option<Strum>,
    pub legato: Legato,
    pub slide_us: u32,
    pub articulation: Articulation,
    /// 0..=127. Changes timing, strike strength and pluck point.
    pub variation: u8,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            position: None,
            open_strings: true,
            strum: Some(Strum::default()),
            legato: Legato::Off,
            slide_us: 220_000,
            articulation: Articulation::Normal,
            variation: 0,
        }
    }
}
#[derive(Clone, Copy)]
struct Voice {
    note: Note,
    fret: u8,
    down: bool,
}

/// One playing state per instrument. Pending starts and active notes occupy
/// separate slots so a release can cancel a delayed attack by its note ID.
pub struct Board {
    neck: Neck,
    pub settings: Settings,
    voices: [Option<Voice>; 6],
    pending: [Option<Timed>; 6],
    stroke: Option<Stroke>,
    hand: u8,
    moved_in_grip: bool,
    last_move: Option<(u8, u64)>,
    seed: u32,
    pedal: bool,
    ring: bool,
    vibrato: u8,
}
impl Board {
    pub(crate) fn build(&self) -> Build {
        self.neck.build
    }
    pub(crate) fn contains(&self, id: u32) -> bool {
        self.voices.iter().flatten().any(|v| v.note.id == id)
            || self
                .pending
                .iter()
                .flatten()
                .any(|t| matches!(t.event,Event::Start{note,..} if note.id==id))
    }
    pub(crate) fn choke(&mut self, id: u32) -> Option<usize> {
        for pending in &mut self.pending {
            if matches!(pending,Some(Timed{event:Event::Start{note,..},..}) if note.id==id) {
                *pending = None;
            }
        }
        let c = self
            .voices
            .iter()
            .position(|v| v.is_some_and(|v| v.note.id == id))?;
        self.voices[c] = None;
        Some(c)
    }

    pub fn new(neck: Neck, seed: u32) -> Self {
        let mut settings = Settings::default();
        if matches!(neck.build, Build::Electric | Build::Bass { .. }) {
            settings.strum = None;
        }
        Self {
            neck,
            settings,
            voices: [None; 6],
            pending: [None; 6],
            stroke: None,
            hand: neck.capo,
            moved_in_grip: false,
            last_move: None,
            seed,
            pedal: false,
            ring: false,
            vibrato: 0,
        }
    }
    fn held(&self, c: usize) -> Option<u8> {
        self.voices[c].filter(|v| v.down).map(|v| v.fret)
    }
    fn attack(&self, c: usize, f: u8) -> Attack {
        self.settings.legato.attack(
            self.settings.articulation,
            self.held(c),
            f,
            self.settings.slide_us,
        )
    }
    fn jitter(&mut self) -> f32 {
        self.seed = self.seed.wrapping_mul(1664525).wrapping_add(1013904223);
        ((self.seed >> 8) as f32 / 8388608. - 1.) * f32::from(self.settings.variation.min(127))
            / 127.
    }
    /// Earliest pending attack, for splitting the next audio block.
    pub fn deadline(&self) -> Option<u64> {
        self.pending.iter().flatten().map(|t| t.at_us).min()
    }
    pub fn advance(&mut self, now: u64, mut emit: impl FnMut(Timed)) {
        while let Some(t) = self
            .pending
            .iter()
            .flatten()
            .min_by_key(|t| t.at_us)
            .copied()
        {
            if t.at_us > now {
                break;
            }
            let c = t.course;
            self.pending[c] = None;
            let mut event = t.event;
            if let Event::Start {
                note,
                fret,
                partner,
                mut attack,
                point_offset_mm,
            } = event
            {
                if self.held(c).is_none() && !matches!(attack, Attack::Pluck(_)) {
                    attack = Attack::Pluck(Articulation::Normal);
                }
                if let Some(old) = self.voices[c]
                    && matches!(attack, Attack::Pluck(_))
                {
                    emit(Timed {
                        event: Event::Cut { id: old.note.id },
                        ..t
                    });
                }
                // A sweep is a single grip. Its scheduled attacks are not
                // individual hand shifts just a few milliseconds apart.
                if fret != self.neck.capo && !self.moved_in_grip {
                    self.moved_in_grip = true;
                    if let Some((from, at)) = self.last_move
                        && at < t.at_us
                        && from.abs_diff(fret) > 2
                    {
                        let elapsed_us = t.at_us - at;
                        let distance = self.neck.distance_mm(from, fret);
                        emit(Timed {
                            event: Event::Shift {
                                from,
                                to: fret,
                                elapsed_us,
                                distance_mm: distance,
                                speed_mm_s: distance * 1_000_000.0 / elapsed_us as f32,
                            },
                            ..t
                        });
                    }
                    self.last_move = Some((fret, t.at_us));
                    self.hand = ((u16::from(self.hand) * 2 + u16::from(fret) + 1) / 3) as u8;
                }
                self.voices[c] = Some(Voice {
                    note,
                    fret,
                    down: true,
                });
                event = Event::Start {
                    note,
                    fret,
                    partner,
                    attack,
                    point_offset_mm,
                };
            }
            emit(Timed { event, ..t });
        }
    }
    /// Absolute time in microseconds. Beats are quarter notes, None means stopped.
    /// Submit note-offs separately. At most six playable notes can sound at once.
    /// Key switches in a batch apply to the entire batch. Excess notes past
    /// six playable inputs are ignored. Invalid pitches never start a sweep.
    pub fn play(
        &mut self,
        now: u64,
        beats: Option<f64>,
        input: &[Note],
        mut emit: impl FnMut(Timed),
    ) {
        self.advance(now, &mut emit);
        let mut notes = [Note::default(); 6];
        let mut len = 0;
        for &n in input {
            if n.velocity == 0 {
                continue;
            }
            if let Some(art) = Articulation::from_key(n.key) {
                self.settings.articulation = art;
            } else if len < 6 && self.neck.range().contains(&n.key) {
                notes[len] = n;
                len += 1;
            }
        }
        if len == 0 {
            return;
        }
        let cfg = self.settings.strum;
        let mut joining = self.stroke.filter(|s| {
            cfg.is_some_and(|p| now.saturating_sub(s.start) <= u64::from(p.window_ms) * 1000)
        });
        let notes = &mut notes[..len];
        notes.sort_unstable_by_key(|n| (n.key, n.id));
        // Check the whole batch before committing to the running stroke.
        // This does not require a second scored chord search.
        if joining.is_some_and(|stroke| !self.fits(notes, stroke.used)) {
            joining = None;
        }
        let plan = self.plan(notes, joining.map_or(0, |s| s.used));
        if plan.mask == 0 {
            return;
        }
        if joining.is_none() {
            self.moved_in_grip = false;
            // Keep real notes already queued, discard leftover brushes of the old sweep.
            for p in &mut self.pending {
                if matches!(
                    p,
                    Some(Timed {
                        event: Event::Muted { .. },
                        ..
                    })
                ) {
                    *p = None;
                }
            }
        }
        let velocity = notes.iter().map(|n| n.velocity).max().unwrap();
        let mut stroke = joining.unwrap_or_else(|| {
            Stroke::new(
                cfg.unwrap_or_default(),
                now,
                beats,
                self.stroke,
                velocity,
                plan.mask,
            )
        });
        stroke.used |= plan.mask;
        let count = self.neck.count;
        for (c, note) in plan.notes[..count].iter().enumerate() {
            let mut at = if cfg.is_some() {
                stroke.time(c, count, now)
            } else {
                now
            };
            let event = if let Some(mut n) = *note {
                let fret = self.neck.fret(c, n.key).unwrap();
                let attack = if len == 1 && joining.is_none() {
                    self.attack(c, fret)
                } else {
                    self.settings.legato.attack(
                        self.settings.articulation,
                        None,
                        fret,
                        self.settings.slide_us,
                    )
                };
                let point_offset_mm = self.jitter() * 5.;
                n.velocity = (f32::from(n.velocity) * (1. + self.jitter() * 0.06))
                    .round()
                    .clamp(1., 127.) as u8;
                if cfg.is_some() && stroke.up && c < count / 2 {
                    n.velocity -= n.velocity / 4;
                }
                if at > now {
                    let limit = (stroke.span / (count as u64 * 4)).min(2000);
                    at = at
                        .saturating_add_signed((self.jitter() * limit as f32) as i64)
                        .clamp(now, stroke.start.saturating_add(stroke.span));
                }
                Event::Start {
                    note: n,
                    fret,
                    partner: self.neck.partner(c, n.key),
                    attack,
                    point_offset_mm,
                }
            } else if let Some(p) = cfg
                && p.muted > 0
                && joining.is_none()
                && self.voices[c].is_none()
                && self.pending[c].is_none()
            {
                Event::Muted {
                    velocity: p.muted.min(127),
                }
            } else {
                continue;
            };
            self.pending[c] = Some(Timed {
                at_us: at,
                course: c,
                event,
            });
        }
        self.stroke = cfg.map(|_| stroke);
        self.advance(now, emit);
    }
    /// Cancels a pending note or lifts a sounding one. A stale release after
    /// a same-course replacement cannot damp the new note.
    pub fn release(&mut self, now: u64, id: u32, mut emit: impl FnMut(Timed)) {
        self.advance(now, &mut emit);
        for c in 0..self.neck.count {
            if matches!(self.pending[c], Some(Timed { event: Event::Start { note, .. }, .. }) if note.id == id)
            {
                self.pending[c] = None;
            }
            if let Some(v) = &mut self.voices[c]
                && v.note.id == id
                && v.down
            {
                v.down = false;
                emit(Timed {
                    at_us: now,
                    course: c,
                    event: Event::Lift { id, fret: v.fret },
                });
            }
        }
        self.damp(now, emit);
    }
    fn damp(&mut self, now: u64, mut emit: impl FnMut(Timed)) {
        if self.pedal || self.ring {
            return;
        }
        for (course, voice) in self.voices.iter_mut().enumerate() {
            if let Some(v) = *voice
                && !v.down
            {
                *voice = None;
                emit(Timed {
                    at_us: now,
                    course,
                    event: Event::Damp { id: v.note.id },
                });
            }
        }
    }
    pub fn let_ring(&mut self, now: u64, enabled: bool, mut emit: impl FnMut(Timed)) {
        self.advance(now, &mut emit);
        self.ring = enabled;
        self.damp(now, emit);
    }
    pub fn controller(&mut self, now: u64, cc: u8, value: u8, mut emit: impl FnMut(Timed)) {
        self.advance(now, &mut emit);
        match cc {
            1 => self.vibrato = value.min(127),
            64 => {
                self.pedal = value >= 64;
                self.damp(now, emit)
            }
            _ => {}
        }
    }
    pub fn vibrato(&self) -> f32 {
        f32::from(self.vibrato) / 127.
    }
}
#[cfg(test)]
mod tests;
