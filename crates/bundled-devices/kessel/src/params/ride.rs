//! The ride: slots and declarations.

use super::{Obj, Table, common, fm_index, fm_ratio, id, model, pct, seconds, signed};
use komponist_model::params::{ParamInfo, ParamKind, Unit};

pub const BELL: usize = 4;
pub const RIVETS: usize = 5;
pub const DECAY: usize = 6;
pub const BRIGHT: usize = 7;
pub const A_SPREAD: usize = 20;
pub const A_BELL: usize = 21;
pub const A_BRIGHT: usize = 22;
pub const A_DECAY: usize = 23;

pub const F_RATIO: usize = 34;
pub const F_INDEX: usize = 35;
pub const F_FEEDBACK: usize = 36;
pub const F_BELL: usize = 37;
pub const F_DECAY: usize = 38;

impl Table {
    /// Declares the ride, in table order.
    pub(super) fn ride(&mut self) {
        let t = self.t;
        let o = Obj::Ride;
        self.push(o, common::MODEL, model(t, id(o, "model")));
        self.shared(o);
        self.push(o, BELL, pct(id(o, "bell"), t.param_kessel_bell(), 0.5));
        self.push(
            o,
            RIVETS,
            pct(id(o, "rivets"), t.param_kessel_rivets(), 0.0),
        );
        self.push(
            o,
            DECAY,
            ParamInfo::new(
                id(o, "decay"),
                t.param_kessel_decay(),
                ParamKind::lin(0.25, 1.0),
                1.0,
            )
            .unit(Unit::Percent),
        );
        self.push(
            o,
            BRIGHT,
            signed(id(o, "bright"), t.param_kessel_brightness(), 0.0),
        );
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
            A_BELL,
            pct(id(o, "analog_bell"), t.param_kessel_bell(), 0.5),
        );
        self.push(
            o,
            A_BRIGHT,
            signed(id(o, "analog_bright"), t.param_kessel_brightness(), 0.0),
        );
        self.push(
            o,
            A_DECAY,
            seconds(id(o, "analog_decay"), t.param_kessel_decay(), 0.3, 6.0, 2.8),
        );
        self.push(o, F_RATIO, fm_ratio(t, o, false, 2.71));
        self.push(o, F_INDEX, fm_index(t, o, 4.0));
        self.push(
            o,
            F_FEEDBACK,
            pct(id(o, "fm_feedback"), t.label_kessel_fm_feedback(), 0.6),
        );
        self.push(o, F_BELL, pct(id(o, "fm_bell"), t.param_kessel_bell(), 0.5));
        self.push(
            o,
            F_DECAY,
            seconds(id(o, "fm_decay"), t.param_kessel_decay(), 0.3, 6.0, 2.6),
        );
    }
}
