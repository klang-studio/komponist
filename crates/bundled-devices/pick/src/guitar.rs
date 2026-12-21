use crate::{
    body::Body,
    builds,
    device::{Params, Wire},
    excite::Strike,
    fretboard::{Articulation, Attack, Event, Neck, Timed},
    motion::Motion,
    noises::Noises,
    string::StringVoice,
    sympathetic::Bridge,
};
pub struct Guitar {
    pub strings: Vec<StringVoice>,
    pub motion: Motion,
    body: Option<Body>,
    chain: Option<crate::electric::Chain>,
    count: usize,
    bridge: Bridge,
    noises: Noises,
    pub gain: f32,
    open: [u8; 6],
    capo: u8,
}
impl Guitar {
    pub fn new(build: usize) -> Self {
        let defs = if build == 3 {
            builds::ELECTRIC
        } else if build == 0 {
            builds::CLASSICAL
        } else {
            builds::STEEL
        };
        let strings = defs
            .into_iter()
            .chain(
                builds::PARTNERS
                    .into_iter()
                    .take(if build == 2 { 6 } else { 0 }),
            )
            .map(|d| StringVoice::new(d, build == 0))
            .collect();
        Self {
            strings,
            motion: Motion::default(),
            body: (build < 3).then(|| Body::new(build)),
            chain: None,
            count: 6,
            bridge: Bridge::default(),
            noises: Noises::default(),
            gain: 0.,
            open: [0; 6],
            capo: 0,
        }
    }
    pub fn reset(&mut self) {
        if let Some(b) = &mut self.body {
            b.reset();
        }
        self.chain = None;
        self.bridge = Bridge::default();
        self.noises = Noises::default();
        self.motion = Motion::default();
        for s in &mut self.strings {
            s.reset();
        }
    }
    pub fn configure(&mut self, p: &Params, w: Wire) {
        if let Some(chain) = &mut self.chain {
            chain.configure(p, w);
        }
    }
    pub fn tune(&mut self, neck: Neck, p: &Params) {
        self.open = neck.open;
        self.count = neck.courses();
        let bass = p.slot() == 4;
        if self.body.is_none() {
            self.chain = Some(crate::electric::Chain::new(p, bass));
        }
        if bass {
            self.noises.bass();
            let defs = if p[Wire::Winding] > 0. {
                builds::BASS_FLAT
            } else {
                builds::BASS_ROUND
            };
            for (s, d) in self.strings.iter_mut().zip(&defs[5 - self.count..]) {
                s.set_def(*d);
            }
        }
        self.capo = neck.capo;
        for (i, s) in self.strings.iter_mut().enumerate() {
            let c = i % 6;
            if c >= self.count {
                break;
            }
            let key = neck.open[c]
                + neck.capo
                + if i >= 6 {
                    s.standard_key() - builds::CLASSICAL[c].key
                } else {
                    0
                };
            s.tune_open(key, neck.capo, p);
        }
    }
    pub fn event(&mut self, t: Timed, p: &Params) {
        let c = t.course;
        match t.event {
            Event::Start {
                note,
                fret,
                partner,
                attack,
                point_offset_mm,
            } => {
                self.motion.frets[c] = fret as f32;
                if matches!(attack, Attack::Pluck(_)) {
                    self.motion.stroke = Some((c, t.at_us));
                    if p[Wire::Pluck] == 2. {
                        self.noises.pick(note.velocity);
                    }
                }
                for (i, key) in [Some(note.key), partner].into_iter().enumerate() {
                    if let Some(key) = key {
                        self.strings[c + i * 6].start(
                            Strike {
                                key,
                                fret,
                                velocity: note.velocity,
                                offset: point_offset_mm,
                                attack,
                                second: i != 0,
                            },
                            p,
                        );
                    }
                }
            }
            Event::Muted { velocity } => {
                self.motion.stroke = Some((c, t.at_us));
                for (i, s) in self.strings[c..].iter_mut().step_by(6).enumerate() {
                    let key = self.open[c] + self.capo + if i > 0 && c < 4 { 12 } else { 0 };
                    s.start(
                        Strike {
                            key,
                            fret: self.capo,
                            velocity,
                            offset: 0.,
                            attack: Attack::Pluck(Articulation::Dead),
                            second: i > 0,
                        },
                        p,
                    );
                    // A muted strum has no note ID and never receives Damp.
                    s.release_after_tail();
                }
            }
            Event::Lift { fret, .. } => {
                self.motion.frets[c] = -1.;
                if fret != self.capo {
                    self.noises.lift();
                }
            }
            Event::Damp { .. } => {
                for s in self.strings[c..].iter_mut().step_by(6) {
                    s.damp();
                }
            }
            Event::Shift {
                distance_mm,
                speed_mm_s,
                ..
            } => {
                if self.strings[c].wound() {
                    self.noises.shift(distance_mm, speed_mm_s);
                }
            }
            // The new attack applies a short contact to both polarizations.
            Event::Cut { .. } => {}
        }
    }
    pub fn tick(&mut self, p: &Params, pitch: f32, frame: u64) -> [f32; 2] {
        if let Some(chain) = &mut self.chain {
            let strings = &mut self.strings[..self.count];
            for s in &mut *strings {
                if !s.sleeping() {
                    s.tick(0., pitch, p[Wire::Buzz], frame);
                }
            }
            let x = chain.tick(strings, p) + self.noises.tick() * p[Wire::Noises];
            return [x; 2];
        }
        let mut played = 0.;
        let mut passive = 0.;
        for s in &mut self.strings {
            if s.played {
                played += s.tick(0., pitch, p[Wire::Buzz], frame);
                if s.release_finished() {
                    s.make_passive(p);
                }
            } else {
                passive += s.tick(self.bridge.drive, 1., 0., frame);
            }
        }
        self.bridge.update(played, p[Wire::Resonance]);
        let x = played + passive;
        let noise = self.noises.tick() * p[Wire::Noises];
        self.body
            .as_mut()
            .expect("acoustic body")
            .tick(x, p)
            .map(|y| y + noise)
    }
}
