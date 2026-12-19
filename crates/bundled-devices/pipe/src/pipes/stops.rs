//! Fixed stop list and per-rank calibration from the physical-model spike.

use super::{flue::Body, flue::FlueSpec, reed::ReedSpec};

pub(super) const STOP_COUNT: usize = 14;
pub(super) const MANUAL_COUNT: usize = 11;
const MIXTURE_RANKS: [f32; 4] = [6.0, 8.0, 12.0, 16.0];
// Drop each rank an octave at the first key that would cross the spike's
// 3.2 kHz break in equal temperament at A4 = 440 Hz.
const MIXTURE_BREAKS: [[u8; 3]; 4] = [[73, 85, 97], [68, 80, 92], [61, 73, 85], [56, 68, 80]];

#[derive(Clone, Copy)]
pub(super) enum Family {
    Flue(FlueSpec),
    Reed(ReedSpec),
}

pub(super) struct Stop {
    pub(super) family: Family,
    pub(super) level: f32,
    pub(super) air: f32,
    pub(super) tuning_cents: f32,
    ratio: f32,
}

impl Stop {
    pub(super) fn ranks(&self) -> usize {
        if self.ratio == 0.0 { 4 } else { 1 }
    }

    pub(super) fn ratio(&self, rank: usize, note: u8) -> f32 {
        if self.ratio != 0.0 {
            self.ratio
        } else {
            let breaks = MIXTURE_BREAKS[rank];
            // The fourth rank begins above its first break at low keys only
            // when that pitch crosses the table, never because of wind.
            let octaves = breaks.iter().filter(|&&key| note >= key).count();
            let extra_break = usize::from(rank == 3 && note >= 92);
            MIXTURE_RANKS[rank] / (1 << (octaves + extra_break)) as f32
        }
    }
}

const PRINCIPAL: FlueSpec = FlueSpec::new(Body::Open, 0.50, 0.50, 0.40, 0.012, 0.00);
const STOPPED: FlueSpec = FlueSpec::new(Body::Stopped, 0.20, 0.60, 0.35, 0.010, 0.04);
const CHIMNEY: FlueSpec = FlueSpec::new(Body::Chimney, 0.30, 0.50, 0.35, 0.010, 0.04);
const NAZARD: FlueSpec = FlueSpec::new(Body::Open, 0.12, 0.35, 0.30, 0.012, 0.04);
const TIERCE: FlueSpec = FlueSpec::new(Body::Open, 0.15, 0.35, 0.30, 0.012, 0.04);
const GAMBA: FlueSpec = FlueSpec::new(Body::Open, 0.95, 0.60, 0.45, 0.025, 0.00);

const fn stop(family: Family, ratio: f32, level: f32, air: f32, tuning_cents: f32) -> Stop {
    Stop {
        family,
        level,
        air,
        tuning_cents,
        ratio,
    }
}

/// Levels combine the spike's measured calibration at C4 and the rank mixer.
pub(super) const STOPS: [Stop; STOP_COUNT] = [
    stop(Family::Flue(PRINCIPAL), 1.0, 0.171_531_7, 2.0, 2.220_11),
    stop(
        Family::Flue(PRINCIPAL),
        2.0,
        0.75 * 0.171_531_7,
        1.2,
        2.220_11,
    ),
    stop(
        Family::Flue(PRINCIPAL),
        4.0,
        0.6 * 0.171_531_7,
        0.8,
        2.220_11,
    ),
    stop(
        Family::Flue(PRINCIPAL),
        0.0,
        0.32 * 0.171_531_7,
        0.6,
        2.220_11,
    ),
    stop(
        Family::Flue(STOPPED),
        1.0,
        0.8 * 0.261_040_5,
        1.2,
        -49.749_76,
    ),
    stop(
        Family::Flue(CHIMNEY),
        2.0,
        0.65 * 0.654_396_1,
        0.9,
        -59.491_23,
    ),
    stop(
        Family::Flue(NAZARD),
        3.0,
        0.45 * 0.301_093_5,
        0.7,
        -27.679_04,
    ),
    stop(Family::Flue(TIERCE), 5.0, 0.4 * 0.287_15, 0.6, -27.484_85),
    stop(Family::Flue(GAMBA), 1.0, 0.55 * 0.068_457_0, 1.0, -6.183_60),
    stop(
        Family::Reed(ReedSpec::TRUMPET),
        1.0,
        0.9 * 0.330_439_9,
        1.6,
        27.410_09,
    ),
    stop(
        Family::Reed(ReedSpec::CROMORNE),
        1.0,
        0.7 * 0.523_266_9,
        1.0,
        28.844_6,
    ),
    stop(Family::Flue(STOPPED), 0.5, 0.261_040_5, 2.5, -49.749_76),
    stop(
        Family::Flue(PRINCIPAL),
        1.0,
        0.75 * 0.171_531_7,
        2.0,
        2.220_11,
    ),
    stop(
        Family::Reed(ReedSpec::TROMBONE),
        0.5,
        0.9 * 0.269_872_2,
        3.0,
        31.752_07,
    ),
];
