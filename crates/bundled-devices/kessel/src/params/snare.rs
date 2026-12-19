//! The snare and the clap (whose parameters live in the snare's block): slots and declarations.

use super::{
    Obj, Table, choice, common, fm_index, fm_ratio, hertz, id, inches, millis, model, pct, seconds,
    signed,
};
use komponist_model::params::{ParamInfo, ParamKind, Unit};

pub const SIZE: usize = 4;
pub const DEPTH: usize = 5;
pub const HEAD: usize = 6;
pub const OVERTONES: usize = 7;
pub const DAMPING: usize = 8;
pub const SHELL: usize = 9;
pub const WIRE_TENSION: usize = 10;
pub const WIRES: usize = 11;
pub const RIM: usize = 12;
pub const STICK: usize = 13;
pub const STRIKE: usize = 14;
pub const CLAP_HANDS: usize = 15;
pub const CLAP_SPREAD: usize = 16;
pub const CLAP_CAVITY: usize = 17;
pub const A_INTERVAL: usize = 20;
pub const A_DECAY: usize = 21;
pub const A_NOISE: usize = 22;
pub const A_NOISE_DECAY: usize = 23;
pub const A_BRIGHT: usize = 24;
pub const A_CLAP_SPREAD: usize = 25;
pub const A_CLAP_BRIGHT: usize = 26;
pub const A_CLAP_DECAY: usize = 27;

pub const F_RATIO: usize = 34;
pub const F_INDEX: usize = 35;
pub const F_DECAY: usize = 36;
pub const F_NOISE: usize = 37;
pub const F_NOISE_DECAY: usize = 38;

impl Table {
    /// Declares the snare and the clap (whose parameters live in the snare's block), in table order.
    pub(super) fn snare(&mut self) {
        let t = self.t;
        let o = Obj::Snare;
        self.push(o, common::MODEL, model(t, id(o, "model")));
        self.shared(o);
        self.push(
            o,
            SIZE,
            inches(id(o, "size"), t.param_kessel_size(), 12.0, 14.0, 14.0),
        );
        self.push(
            o,
            DEPTH,
            inches(id(o, "depth"), t.param_kessel_depth(), 4.0, 8.0, 5.5),
        );
        self.push(o, HEAD, pct(id(o, "head"), t.param_kessel_head(), 0.4));
        self.push(
            o,
            OVERTONES,
            pct(id(o, "overtones"), t.param_kessel_overtones(), 0.5),
        );
        self.push(
            o,
            DAMPING,
            pct(id(o, "damping"), t.param_kessel_damping(), 0.3),
        );
        self.push(
            o,
            SHELL,
            choice(
                id(o, "shell"),
                t.param_kessel_shell(),
                vec![
                    t.choice_kessel_shell_wood(),
                    t.choice_kessel_shell_brass(),
                    t.choice_kessel_shell_steel(),
                ],
                0.0,
            ),
        );
        self.push(
            o,
            WIRE_TENSION,
            pct(id(o, "wire_tension"), t.param_kessel_wire_tension(), 0.55),
        );
        self.push(o, WIRES, pct(id(o, "wires"), t.param_kessel_wires(), 0.5));
        self.push(
            o,
            RIM,
            pct(id(o, "rim_tone"), t.param_kessel_rim_tone(), 0.5),
        );
        self.push(o, STICK, pct(id(o, "stick"), t.param_kessel_stick(), 0.5));
        self.push(
            o,
            STRIKE,
            pct(id(o, "strike"), t.param_kessel_strike(), 0.35),
        );
        self.push(
            o,
            CLAP_HANDS,
            ParamInfo::new(
                "clap_hands",
                t.param_kessel_hands(),
                ParamKind::Int { min: 1, max: 8 },
                8.0,
            ),
        );
        self.push(
            o,
            CLAP_SPREAD,
            ParamInfo::new(
                "clap_spread",
                t.param_kessel_spread(),
                ParamKind::lin(0.0, 120.0),
                65.0,
            )
            .unit(Unit::Ms),
        );
        self.push(
            o,
            CLAP_CAVITY,
            pct("clap_cavity".into(), t.param_kessel_cavity(), 0.5),
        );
        self.push(
            o,
            A_INTERVAL,
            ParamInfo::new(
                id(o, "analog_interval"),
                t.param_kessel_interval(),
                ParamKind::lin(1.2, 2.2),
                1.62,
            )
            .unit(Unit::Ratio),
        );
        self.push(
            o,
            A_DECAY,
            seconds(
                id(o, "analog_decay"),
                t.param_kessel_decay(),
                0.03,
                1.0,
                0.14,
            ),
        );
        self.push(
            o,
            A_NOISE,
            pct(id(o, "analog_noise"), t.param_kessel_noise(), 0.5),
        );
        self.push(
            o,
            A_NOISE_DECAY,
            seconds(
                id(o, "analog_noise_decay"),
                t.param_kessel_noise_decay(),
                0.03,
                1.0,
                0.17,
            ),
        );
        self.push(
            o,
            A_BRIGHT,
            signed(id(o, "analog_bright"), t.param_kessel_brightness(), 0.0),
        );
        self.push(
            o,
            A_CLAP_SPREAD,
            millis(
                "clap_analog_spread".into(),
                t.param_kessel_spread(),
                4.0,
                25.0,
                10.0,
            ),
        );
        self.push(
            o,
            A_CLAP_BRIGHT,
            hertz(
                "clap_analog_bright".into(),
                t.param_kessel_brightness(),
                500.0,
                4000.0,
                1150.0,
            ),
        );
        self.push(
            o,
            A_CLAP_DECAY,
            seconds(
                "clap_analog_decay".into(),
                t.param_kessel_decay(),
                0.05,
                1.0,
                0.18,
            ),
        );
        self.push(o, F_RATIO, fm_ratio(t, o, true, 1.5));
        self.push(o, F_INDEX, fm_index(t, o, 3.0));
        self.push(
            o,
            F_DECAY,
            seconds(id(o, "fm_decay"), t.param_kessel_decay(), 0.03, 1.5, 0.16),
        );
        self.push(
            o,
            F_NOISE,
            pct(id(o, "fm_noise"), t.param_kessel_noise(), 0.55),
        );
        self.push(
            o,
            F_NOISE_DECAY,
            seconds(
                id(o, "fm_noise_decay"),
                t.param_kessel_noise_decay(),
                0.02,
                1.5,
                0.17,
            ),
        );
    }
}
