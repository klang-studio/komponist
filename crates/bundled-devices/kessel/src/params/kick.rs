//! The kick: slots and declarations.

use super::{
    Obj, Table, choice, common, hertz, id, inches, millis, model_names, pct, seconds, semitones,
};
use komponist_model::params::{ParamInfo, ParamKind, Scale, Unit};

pub const SIZE: usize = 4;
pub const DROP: usize = 5;
pub const HEAD: usize = 6;
pub const RESO_HEAD: usize = 7;
pub const RESO_TUNE: usize = 8;
pub const DAMPING: usize = 9;
pub const SHELL: usize = 10;
pub const BEATER: usize = 11;
pub const STRIKE: usize = 12;
pub const MIC: usize = 13;
pub const A_CLICK: usize = 20;
pub const A_DECAY: usize = 21;
pub const A_DEPTH: usize = 22;
pub const A_TIME: usize = 23;
pub const A_DRIVE: usize = 24;
pub const A_TONE: usize = 25;
pub const F_RATIO: usize = 34;
pub const F_INDEX: usize = 35;
pub const F_MOD_DECAY: usize = 36;
pub const F_DECAY: usize = 37;
pub const F_DEPTH: usize = 38;
pub const F_TIME: usize = 39;

impl Table {
    /// Declares the kick, in table order.
    pub(super) fn kick(&mut self) {
        let t = self.t;
        let o = Obj::Kick;
        let mut models = model_names(t);
        models.push(t.choice_kessel_model_fm());
        self.push(
            o,
            common::MODEL,
            choice(id(o, "model"), t.param_kessel_model(), models, 0.0),
        );
        self.shared(o);
        self.push(
            o,
            SIZE,
            inches(id(o, "size"), t.param_kessel_size(), 16.0, 26.0, 22.0),
        );
        self.push(
            o,
            DROP,
            pct(id(o, "pitch_drop"), t.param_kessel_pitch_drop(), 0.4),
        );
        self.push(o, HEAD, pct(id(o, "head"), t.param_kessel_head(), 0.5));
        self.push(
            o,
            RESO_HEAD,
            choice(
                id(o, "reso_head"),
                t.param_kessel_reso_head(),
                vec![
                    t.choice_kessel_head_closed(),
                    t.choice_kessel_head_ported(),
                    t.choice_kessel_head_none(),
                ],
                1.0,
            ),
        );
        self.push(
            o,
            RESO_TUNE,
            semitones(id(o, "reso_tune"), t.param_kessel_reso_tuning(), 12.0, 0.0),
        );
        self.push(
            o,
            DAMPING,
            pct(id(o, "damping"), t.param_kessel_damping(), 0.5),
        );
        self.push(
            o,
            SHELL,
            pct(id(o, "shell"), t.param_kessel_shell_resonance(), 0.5),
        );
        self.push(
            o,
            BEATER,
            choice(
                id(o, "beater"),
                t.param_kessel_beater(),
                vec![
                    t.choice_kessel_beater_felt(),
                    t.choice_kessel_beater_wood(),
                    t.choice_kessel_beater_plastic(),
                ],
                0.0,
            ),
        );
        self.push(
            o,
            STRIKE,
            pct(id(o, "strike"), t.param_kessel_strike(), 0.15),
        );
        self.push(o, MIC, pct(id(o, "mic"), t.param_kessel_mic(), 0.3));
        self.push(
            o,
            A_CLICK,
            pct(id(o, "analog_click"), t.param_kessel_click(), 0.35),
        );
        self.push(
            o,
            A_DECAY,
            seconds(
                id(o, "analog_decay"),
                t.param_kessel_decay(),
                0.05,
                3.0,
                0.65,
            ),
        );
        self.push(
            o,
            A_DEPTH,
            ParamInfo::new(
                id(o, "analog_depth"),
                t.param_kessel_depth(),
                ParamKind::lin(0.0, 36.0),
                16.5,
            )
            .unit(Unit::Semitones),
        );
        self.push(
            o,
            A_TIME,
            millis(id(o, "analog_time"), t.param_time(), 2.0, 200.0, 12.0),
        );
        self.push(
            o,
            A_DRIVE,
            pct(id(o, "analog_drive"), t.param_kessel_drive(), 0.43),
        );
        self.push(
            o,
            A_TONE,
            hertz(
                id(o, "analog_tone"),
                t.param_kessel_tone(),
                500.0,
                16000.0,
                5500.0,
            ),
        );
        self.push(
            o,
            F_RATIO,
            ParamInfo::new(
                id(o, "fm_ratio"),
                t.label_kessel_fm_ratio(),
                ParamKind::Float {
                    min: 0.5,
                    max: 4.0,
                    scale: Scale::Lin,
                    steps: 7,
                },
                1.0,
            ),
        );
        self.push(
            o,
            F_INDEX,
            ParamInfo::new(
                id(o, "fm_index"),
                t.label_kessel_fm_modulation(),
                ParamKind::lin(0.0, 6.0),
                2.4,
            ),
        );
        self.push(
            o,
            F_MOD_DECAY,
            millis(
                id(o, "fm_mod_decay"),
                t.label_kessel_fm_mod_decay(),
                5.0,
                300.0,
                35.0,
            ),
        );
        self.push(
            o,
            F_DECAY,
            seconds(id(o, "fm_decay"), t.param_kessel_decay(), 0.05, 3.0, 0.55),
        );
        self.push(
            o,
            F_DEPTH,
            ParamInfo::new(
                id(o, "fm_depth"),
                t.param_kessel_depth(),
                ParamKind::lin(0.0, 36.0),
                24.0,
            )
            .unit(Unit::Semitones),
        );
        self.push(
            o,
            F_TIME,
            millis(id(o, "fm_time"), t.param_time(), 2.0, 200.0, 22.0),
        );
    }
}
