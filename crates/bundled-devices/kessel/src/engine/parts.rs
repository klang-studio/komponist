//! The kit's parts by identity: which part plays an articulation, whose parameters set its
//! level, pan and model, where it stands, and the parts themselves.

use super::part::AnyPart;
use super::{Art, cymbals, kick, snare, toms};
use crate::params::Obj;

/// One part of the kit (an [`Art`] is what a note plays on it).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PartId {
    Kick,
    Snare,
    Clap,
    Tom1,
    Tom2,
    Tom3,
    Hats,
    Ride,
    Crash,
}

impl PartId {
    /// Every part, in mixing order (the sympathetic resonance renders in its own order,
    /// [`super::Engine::render_parts`]).
    pub(super) const ALL: [PartId; 9] = [
        PartId::Kick,
        PartId::Snare,
        PartId::Clap,
        PartId::Tom1,
        PartId::Tom2,
        PartId::Tom3,
        PartId::Hats,
        PartId::Ride,
        PartId::Crash,
    ];

    /// The part that plays `art`.
    pub(super) fn of(art: Art) -> PartId {
        match art {
            Art::Kick => PartId::Kick,
            Art::Snare | Art::Rimshot | Art::CrossStick => PartId::Snare,
            Art::Clap => PartId::Clap,
            Art::Tom(0) => PartId::Tom1,
            Art::Tom(1) => PartId::Tom2,
            Art::Tom(_) => PartId::Tom3,
            Art::Closed | Art::Open | Art::Pedal => PartId::Hats,
            Art::Bow | Art::Bell => PartId::Ride,
            Art::Crash => PartId::Crash,
        }
    }

    /// The parameter block that sets its level and pan (the clap's is the snare's).
    pub(super) fn mix_block(self) -> Obj {
        match self {
            PartId::Kick => Obj::Kick,
            PartId::Snare | PartId::Clap => Obj::Snare,
            PartId::Tom1 => Obj::Tom1,
            PartId::Tom2 => Obj::Tom2,
            PartId::Tom3 => Obj::Tom3,
            PartId::Hats => Obj::Hats,
            PartId::Ride => Obj::Ride,
            PartId::Crash => Obj::Crash,
        }
    }

    /// The parameter block that selects its model (the clap's is the snare's, every tom's is
    /// tom 1's).
    pub(super) fn model_block(self) -> Obj {
        match self {
            PartId::Tom2 | PartId::Tom3 => Obj::Tom1,
            id => id.mix_block(),
        }
    }

    /// Its position in the kit from the drummer's seat (−1 left … +1 right).
    pub(super) fn position(self) -> f32 {
        match self {
            PartId::Kick => 0.0,
            PartId::Snare => -0.25,
            PartId::Clap => 0.0,
            PartId::Tom1 => -0.15,
            PartId::Tom2 => 0.2,
            PartId::Tom3 => 0.55,
            PartId::Hats => -0.6,
            PartId::Ride => 0.6,
            PartId::Crash => -0.45,
        }
    }
}

/// The parts of the kit.
pub(super) struct Parts {
    pub(super) kick: kick::Kick,
    pub(super) snare: snare::Snare,
    pub(super) clap: snare::ClapPart,
    pub(super) toms: [toms::TomPart; 3],
    pub(super) hats: cymbals::Hats,
    pub(super) ride: cymbals::Ride,
    pub(super) crash: cymbals::Crash,
}

impl Parts {
    /// The part `id`.
    pub(super) fn get(&mut self, id: PartId) -> &mut dyn AnyPart {
        match id {
            PartId::Kick => &mut self.kick,
            PartId::Snare => &mut self.snare,
            PartId::Clap => &mut self.clap,
            PartId::Tom1 => &mut self.toms[0],
            PartId::Tom2 => &mut self.toms[1],
            PartId::Tom3 => &mut self.toms[2],
            PartId::Hats => &mut self.hats,
            PartId::Ride => &mut self.ride,
            PartId::Crash => &mut self.crash,
        }
    }
}
