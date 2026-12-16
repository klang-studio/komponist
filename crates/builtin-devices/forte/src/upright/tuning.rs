//! Where a key sits in the calibration table, and its string's stiff-string tuning.

use super::lerp;
use crate::upright_table::{INHARMONICITY, KEYS, PARTIALS, STRETCH_CENTS};

/// Where a key sits in the table, and its string's tuning.
pub(super) struct Tuning {
    pub(super) i: usize,
    pub(super) j: usize,
    pub(super) wk: f32,
    pub(super) f0: f32,
    pub(super) base: f32,
    pub(super) inharmonicity: f32,
}

impl Tuning {
    pub(super) fn new(key: u8) -> Self {
        let k = f32::from(key);
        let i = KEYS.iter().rposition(|&t| f32::from(t) <= k).unwrap_or(0);
        let j = (i + 1).min(KEYS.len() - 1);
        let wk = if i == j {
            0.
        } else {
            ((k - f32::from(KEYS[i])) / f32::from(KEYS[j] - KEYS[i])).clamp(0., 1.)
        };
        let inharmonicity = lerp(INHARMONICITY[i].ln(), INHARMONICITY[j].ln(), wk).exp();
        let stretch = lerp(STRETCH_CENTS[i], STRETCH_CENTS[j], wk);
        let f0 = 440. * 2f32.powf((k - 69. + stretch / 100.) / 12.);
        Self {
            i,
            j,
            wk,
            f0,
            base: f0 / (1. + inharmonicity).sqrt(),
            inharmonicity,
        }
    }

    /// Frequency of partial `n` (0 is the fundamental) of the stiff string.
    pub(super) fn partial(&self, n: usize) -> f32 {
        let m = (n + 1) as f32;
        m * self.base * (1. + self.inharmonicity * m * m).sqrt()
    }

    pub(super) fn t60(&self, table: &[[f32; PARTIALS]], n: usize) -> f32 {
        lerp(table[self.i][n].ln(), table[self.j][n].ln(), self.wk).exp()
    }
}
