//! Where a key sits in the calibration table, and its string's stiff-string tuning.

use super::lerp;
use crate::upright_table::{INHARMONICITY, KEYS, PARTIALS, STRETCH_CENTS};

/// Where a key sits in the table, and its string's tuning.
pub(super) struct Tuning {
    /// The table rows of the calibrated keys at or below and above the key.
    pub(super) lower_index: usize,
    pub(super) upper_index: usize,
    /// How far the key sits from the lower towards the upper calibrated key, 0 … 1.
    pub(super) key_weight: f32,
    pub(super) f0: f32,
    pub(super) base: f32,
    pub(super) inharmonicity: f32,
}

impl Tuning {
    pub(super) fn new(key: u8) -> Self {
        let k = f32::from(key);
        let lower_index = KEYS.iter().rposition(|&t| f32::from(t) <= k).unwrap_or(0);
        let upper_index = (lower_index + 1).min(KEYS.len() - 1);
        let key_weight = if lower_index == upper_index {
            0.
        } else {
            ((k - f32::from(KEYS[lower_index])) / f32::from(KEYS[upper_index] - KEYS[lower_index]))
                .clamp(0., 1.)
        };
        let inharmonicity = lerp(
            INHARMONICITY[lower_index].ln(),
            INHARMONICITY[upper_index].ln(),
            key_weight,
        )
        .exp();
        let stretch = lerp(
            STRETCH_CENTS[lower_index],
            STRETCH_CENTS[upper_index],
            key_weight,
        );
        let f0 = 440. * 2f32.powf((k - 69. + stretch / 100.) / 12.);
        Self {
            lower_index,
            upper_index,
            key_weight,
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
        lerp(
            table[self.lower_index][n].ln(),
            table[self.upper_index][n].ln(),
            self.key_weight,
        )
        .exp()
    }
}
