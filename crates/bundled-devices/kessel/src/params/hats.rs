//! The hi-hat: slots and declarations.

use super::{Obj, Table, common, fm_index, fm_ratio, id, model, pct, seconds, signed};
use komponist_model::params::{ParamInfo, ParamKind, Unit};

pub const OPENING: usize = 4;
pub const PRESSURE: usize = 5;
pub const PEDAL: usize = 6;
pub const TIP: usize = 7;
pub const DECAY: usize = 8;
pub const BRIGHT: usize = 9;
pub const A_SPREAD: usize = 20;
pub const A_BRIGHT: usize = 21;
pub const A_RESO: usize = 22;
pub const A_CLOSED: usize = 23;
pub const A_OPEN: usize = 24;

pub const F_RATIO: usize = 34;
pub const F_INDEX: usize = 35;
pub const F_FEEDBACK: usize = 36;
pub const F_BRIGHT: usize = 37;
pub const F_CLOSED: usize = 38;
pub const F_OPEN: usize = 39;

impl Table {
    /// Declares the hi-hat, in table order.
    pub(super) fn hats(&mut self) {
        let t = self.t;
        let o = Obj::Hats;
        self.push(o, common::MODEL, model(t, id(o, "model")));
        self.shared(o);
        self.push(
            o,
            OPENING,
            pct(id(o, "opening"), t.param_kessel_opening(), 1.0),
        );
        self.push(
            o,
            PRESSURE,
            pct(id(o, "pressure"), t.param_kessel_pressure(), 0.5),
        );
        self.push(o, PEDAL, pct(id(o, "pedal"), t.param_kessel_pedal(), 0.6));
        self.push(o, TIP, pct(id(o, "tip"), t.param_kessel_tip(), 0.25));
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
            A_BRIGHT,
            signed(id(o, "analog_bright"), t.param_kessel_brightness(), 0.0),
        );
        self.push(
            o,
            A_RESO,
            pct(id(o, "analog_reso"), t.param_resonance(), 0.35),
        );
        self.push(
            o,
            A_CLOSED,
            seconds(
                id(o, "analog_closed"),
                t.param_kessel_closed(),
                0.02,
                0.4,
                0.11,
            ),
        );
        self.push(
            o,
            A_OPEN,
            seconds(id(o, "analog_open"), t.param_kessel_open(), 0.2, 3.0, 1.1),
        );
        self.push(o, F_RATIO, fm_ratio(t, o, false, 1.41));
        self.push(o, F_INDEX, fm_index(t, o, 5.0));
        self.push(
            o,
            F_FEEDBACK,
            pct(id(o, "fm_feedback"), t.label_kessel_fm_feedback(), 0.9),
        );
        self.push(
            o,
            F_BRIGHT,
            signed(id(o, "fm_bright"), t.param_kessel_brightness(), 0.0),
        );
        self.push(
            o,
            F_CLOSED,
            seconds(id(o, "fm_closed"), t.param_kessel_closed(), 0.02, 0.4, 0.09),
        );
        self.push(
            o,
            F_OPEN,
            seconds(id(o, "fm_open"), t.param_kessel_open(), 0.2, 3.0, 1.1),
        );
    }
}
