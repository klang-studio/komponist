//! The crash: slots and declarations.

use super::{Obj, Table, common, fm_index, fm_ratio, id, model, pct, seconds, signed};
use komponist_model::params::{ParamInfo, ParamKind, Unit};

pub const DECAY: usize = 4;
pub const BRIGHT: usize = 5;
pub const ATTACK: usize = 6;
pub const A_SPREAD: usize = 20;
pub const A_NOISE: usize = 21;
pub const A_BRIGHT: usize = 22;
pub const A_DECAY: usize = 23;

pub const F_RATIO: usize = 34;
pub const F_INDEX: usize = 35;
pub const F_FEEDBACK: usize = 36;
pub const F_NOISE: usize = 37;
pub const F_DECAY: usize = 38;

impl Table {
    /// Declares the crash, in table order.
    pub(super) fn crash(&mut self) {
        let t = self.t;
        let o = Obj::Crash;
        self.push(o, common::MODEL, model(t, id(o, "model")));
        self.shared(o);
        self.push(
            o,
            DECAY,
            ParamInfo::new(
                id(o, "decay"),
                t.param_kessel_decay(),
                ParamKind::lin(0.25, 1.5),
                1.0,
            )
            .unit(Unit::Percent),
        );
        self.push(
            o,
            BRIGHT,
            signed(id(o, "bright"), t.param_kessel_brightness(), 0.0),
        );
        self.push(o, ATTACK, pct(id(o, "attack"), t.param_attack(), 0.5));
        self.push(
            o,
            A_SPREAD,
            ParamInfo::new(
                id(o, "analog_spread"),
                t.param_kessel_spread(),
                ParamKind::lin(0.5, 1.5),
                1.0,
            )
            .unit(Unit::Percent),
        );
        self.push(
            o,
            A_NOISE,
            pct(id(o, "analog_noise"), t.param_kessel_noise(), 0.5),
        );
        self.push(
            o,
            A_BRIGHT,
            signed(id(o, "analog_bright"), t.param_kessel_brightness(), 0.0),
        );
        self.push(
            o,
            A_DECAY,
            seconds(id(o, "analog_decay"), t.param_kessel_decay(), 0.3, 6.0, 2.4),
        );
        self.push(o, F_RATIO, fm_ratio(t, o, false, 3.17));
        self.push(o, F_INDEX, fm_index(t, o, 5.5));
        self.push(
            o,
            F_FEEDBACK,
            pct(id(o, "fm_feedback"), t.label_kessel_fm_feedback(), 0.9),
        );
        self.push(
            o,
            F_NOISE,
            pct(id(o, "fm_noise"), t.param_kessel_noise(), 0.45),
        );
        self.push(
            o,
            F_DECAY,
            seconds(id(o, "fm_decay"), t.param_kessel_decay(), 0.3, 6.0, 1.9),
        );
    }
}
