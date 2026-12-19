//! The kit bus: slots and declarations.

use super::{Obj, Table, choice, id, level, pct, semitones};

pub const TUNE: usize = 0;
pub const DYNAMICS: usize = 1;
pub const PERSPECTIVE: usize = 2;
pub const OVERHEADS: usize = 3;
pub const WIDTH: usize = 4;
pub const ROOM: usize = 5;
pub const ROOM_SIZE: usize = 6;
pub const RESONANCE: usize = 7;
pub const VOLUME: usize = 8;

impl Table {
    /// Declares the kit bus, in table order.
    pub(super) fn kit(&mut self) {
        let t = self.t;
        let o = Obj::Kit;
        self.push(
            o,
            TUNE,
            semitones(id(o, "tune"), t.param_kessel_kit_tuning(), 12.0, 0.0),
        );
        self.push(
            o,
            DYNAMICS,
            pct(id(o, "dynamics"), t.param_kessel_dynamics(), 0.5),
        );
        self.push(
            o,
            PERSPECTIVE,
            choice(
                id(o, "perspective"),
                t.param_kessel_perspective(),
                vec![
                    t.choice_kessel_perspective_drummer(),
                    t.choice_kessel_perspective_audience(),
                ],
                0.0,
            ),
        );
        self.push(
            o,
            OVERHEADS,
            level(id(o, "overheads"), t.param_kessel_overheads()),
        );
        self.push(o, WIDTH, pct(id(o, "width"), t.param_width(), 0.7));
        self.push(o, ROOM, pct(id(o, "room"), t.param_kessel_room(), 0.3));
        self.push(
            o,
            ROOM_SIZE,
            pct(id(o, "room_size"), t.param_kessel_room_size(), 0.5),
        );
        self.push(
            o,
            RESONANCE,
            pct(id(o, "resonance"), t.param_resonance(), 0.3),
        );
        self.push(o, VOLUME, level(id(o, "volume"), t.param_volume()));
    }
}
