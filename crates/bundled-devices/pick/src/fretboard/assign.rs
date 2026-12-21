use super::{Attack, Board, Note};
#[derive(Clone, Copy, Default)]
struct Candidate {
    course: usize,
    fret: u8,
    cost: u32,
}
#[derive(Clone, Copy, Default)]
struct Row {
    choices: [Candidate; 4],
    len: usize,
}
#[derive(Default)]
pub(super) struct Plan {
    pub notes: [Option<Note>; 6],
    pub mask: u8,
    pub leaves: usize,
}
#[derive(Clone, Copy, Default)]
struct Span {
    lo: u8,
    hi: u8,
}
impl Span {
    fn add(self, f: u8, capo: u8) -> Self {
        if f == capo {
            return self;
        }
        Self {
            lo: if self.hi == 0 { f } else { self.lo.min(f) },
            hi: self.hi.max(f),
        }
    }
    fn penalty(self) -> u32 {
        u32::from((self.hi - self.lo).saturating_sub(4)) * 24
    }
}
struct Search {
    rows: [Row; 6],
    notes: [Note; 6],
    len: usize,
    capo: u8,
    best: u32,
    plan: Plan,
}
impl Search {
    // At most four choices per level, six levels. No separate skip branch.
    fn visit(
        &mut self,
        depth: usize,
        cost: u32,
        span: Span,
        mask: u8,
        chosen: &mut [Option<Note>; 6],
    ) {
        if depth == self.len {
            self.plan.leaves += 1;
            if cost < self.best {
                self.best = cost;
                self.plan.notes = *chosen;
                self.plan.mask = mask;
            }
            return;
        }
        let row = self.rows[depth];
        for c in &row.choices[..row.len] {
            let bit = 1 << c.course;
            if mask & bit != 0 {
                continue;
            }
            let next = span.add(c.fret, self.capo);
            let total = cost + c.cost + next.penalty() - span.penalty();
            if total >= self.best {
                continue;
            }
            chosen[c.course] = Some(self.notes[depth]);
            self.visit(depth + 1, total, next, mask | bit, chosen);
            chosen[c.course] = None;
        }
    }
}
impl Board {
    // Both endpoints of the playable pitch range increase with the course.
    // Taking the lowest free course for each ascending pitch therefore leaves
    // a matching for the remaining notes whenever one exists.
    fn first_free(&self, key: u8, used: u8) -> Option<usize> {
        (0..self.neck.count).find(|&c| used & (1 << c) == 0 && self.neck.fret(c, key).is_some())
    }

    pub(super) fn fits(&self, sorted: &[Note], mut used: u8) -> bool {
        sorted.iter().all(|note| {
            let Some(c) = self.first_free(note.key, used) else {
                return false;
            };
            used |= 1 << c;
            true
        })
    }

    pub(super) fn plan(&self, sorted: &[Note], reserved: u8) -> Plan {
        let mut search = Search {
            rows: [Row::default(); 6],
            notes: [Note::default(); 6],
            len: 0,
            capo: self.neck.capo,
            best: u32::MAX,
            plan: Plan::default(),
        };
        let hand = self
            .settings
            .position
            .map_or(self.hand, |p| p.min(12))
            .max(self.neck.capo);
        let mut greedy = reserved;
        for &note in sorted {
            let mut choices = [Candidate::default(); 6];
            let mut count = 0;
            let Some(fallback) = self.first_free(note.key, greedy) else {
                continue;
            };
            greedy |= 1 << fallback;
            for c in 0..self.neck.count {
                let Some(f) = self.neck.fret(c, note.key) else {
                    continue;
                };
                if reserved & (1 << c) != 0 {
                    continue;
                }
                let held = self.held(c);
                let linked = sorted.len() == 1 && !matches!(self.attack(c, f), Attack::Pluck(_));
                // Scores are in eighths of a fret. Open strings get a
                // three-quarter fret advantage. Replacing a held note is
                // expensive unless it is the target of an intentional link.
                let mut cost = u32::from(f.abs_diff(hand)) * 8 + 6;
                if self.settings.open_strings && f == self.neck.capo {
                    cost -= 6;
                }
                if held.is_some() && !linked {
                    cost += 160;
                }
                if !linked && sorted.len() == 1 {
                    cost += 256;
                }
                let mut spread = Span::default().add(f, self.neck.capo);
                for other in 0..self.neck.count {
                    if other != c
                        && let Some(h) = self.held(other)
                    {
                        spread = spread.add(h, self.neck.capo);
                    }
                }
                choices[count] = Candidate {
                    course: c,
                    fret: f,
                    cost: cost + spread.penalty(),
                };
                count += 1;
            }
            choices[..count].sort_unstable_by_key(|x| (x.cost, x.course));
            let row = &mut search.rows[search.len];
            row.len = count.min(4);
            row.choices[..row.len].copy_from_slice(&choices[..row.len]);
            if sorted.len() > 1 && !row.choices[..row.len].iter().any(|a| a.course == fallback) {
                row.choices[3] = *choices[..count]
                    .iter()
                    .find(|a| a.course == fallback)
                    .unwrap();
            }
            search.notes[search.len] = note;
            search.len += 1;
        }
        search.visit(0, 0, Span::default(), 0, &mut [None; 6]);
        search.plan
    }
}
