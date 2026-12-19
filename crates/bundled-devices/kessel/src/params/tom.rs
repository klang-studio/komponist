//! The toms: one shared model switch (slot 0 of tom 1's block), every other parameter per tom: slots and declarations.

use super::{Obj, Table, common, fm_index, fm_ratio, id, millis, model, pct, seconds};
use komponist_model::params::{ParamInfo, ParamKind, Unit};

pub const DROP: usize = 4;
pub const DAMPING: usize = 5;
pub const DECAY: usize = 6;
pub const STRIKE: usize = 7;
pub const ATTACK: usize = 8;
pub const A_DECAY: usize = 20;
pub const A_DEPTH: usize = 21;
pub const A_TIME: usize = 22;
pub const A_NOISE: usize = 23;

pub const F_RATIO: usize = 34;
pub const F_INDEX: usize = 35;
pub const F_DECAY: usize = 36;
pub const F_DEPTH: usize = 37;
pub const F_TIME: usize = 38;

impl Table {
    /// Declares the toms: one shared model switch (slot 0 of tom 1's block), every other parameter per tom, in table order.
    pub(super) fn toms(&mut self) {
        let t = self.t;
        self.push(Obj::Tom1, common::MODEL, model(t, "toms_model".into()));
        for (i, o) in [Obj::Tom1, Obj::Tom2, Obj::Tom3].into_iter().enumerate() {
            self.shared(o);
            self.push(
                o,
                DROP,
                pct(id(o, "pitch_drop"), t.param_kessel_pitch_drop(), 0.4),
            );
            self.push(
                o,
                DAMPING,
                pct(id(o, "damping"), t.param_kessel_damping(), 0.3),
            );
            self.push(
                o,
                DECAY,
                ParamInfo::new(
                    id(o, "decay"),
                    t.param_kessel_decay(),
                    ParamKind::lin(0.25, 2.0),
                    1.0,
                )
                .unit(Unit::Percent),
            );
            self.push(
                o,
                STRIKE,
                pct(id(o, "strike"), t.param_kessel_strike(), 0.35),
            );
            self.push(o, ATTACK, pct(id(o, "attack"), t.param_attack(), 0.5));
            self.push(
                o,
                A_DECAY,
                seconds(
                    id(o, "analog_decay"),
                    t.param_kessel_decay(),
                    0.05,
                    3.0,
                    [0.45, 0.55, 0.75][i],
                ),
            );
            self.push(
                o,
                A_DEPTH,
                ParamInfo::new(
                    id(o, "analog_depth"),
                    t.param_kessel_depth(),
                    ParamKind::lin(0.0, 24.0),
                    6.4,
                )
                .unit(Unit::Semitones),
            );
            self.push(
                o,
                A_TIME,
                millis(id(o, "analog_time"), t.param_time(), 2.0, 300.0, 40.0),
            );
            self.push(
                o,
                A_NOISE,
                pct(id(o, "analog_noise"), t.param_kessel_noise(), 0.25),
            );
            self.push(o, F_RATIO, fm_ratio(t, o, true, 1.0));
            self.push(o, F_INDEX, fm_index(t, o, 1.3));
            self.push(
                o,
                F_DECAY,
                seconds(
                    id(o, "fm_decay"),
                    t.param_kessel_decay(),
                    0.05,
                    3.0,
                    [0.45, 0.55, 0.75][i],
                ),
            );
            self.push(
                o,
                F_DEPTH,
                ParamInfo::new(
                    id(o, "fm_depth"),
                    t.param_kessel_depth(),
                    ParamKind::lin(0.0, 24.0),
                    7.0,
                )
                .unit(Unit::Semitones),
            );
            self.push(
                o,
                F_TIME,
                millis(id(o, "fm_time"), t.param_time(), 2.0, 300.0, 50.0),
            );
        }
    }
}
