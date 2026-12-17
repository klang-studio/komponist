//! Analog models (concept §4.9): behavioural models of the classic drum-machine circuit blocks,
//! not component-level simulations (spike `circuit.rs`).
//!
//! - **Kick and toms** ([`BridgedT`]): a trigger pulse into a resonator whose pitch the trigger
//!   pushes up briefly (the bridged-T glide), soft clipping, a tone low-pass. Resonator and clipping
//!   run at 2× oversampling.
//! - **Snare** ([`AnalogSnare`]): two tuned resonators plus band-passed noise with its own
//!   envelope; rimshot and cross-stick play the circuit's rim and click variants.
//! - **Cymbals** ([`Metal`]): six detuned square oscillators (the metallic cluster) into band-pass
//!   and high-pass, a closed and an open envelope (hats), bell partials (ride) or noise (crash).
//!   The squares read band-limited single-cycle tables with every odd harmonic below
//!   min(19.5 kHz, 0.45 fs), one table per harmonic count, built once per process; polyBLEP
//!   left aliasing above −90 dB in the spike.
//!
//! Velocity scales the trigger; hard hits sit slightly higher and brighter. Parameters are
//! latched at the next strike.

mod bridged_t;
mod clap;
mod metal;
mod snare;

pub use bridged_t::BridgedT;
pub use clap::AnalogClap;
pub use metal::{Metal, MetalKind};
pub use snare::AnalogSnare;

/// Strike articulations the circuits know.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    /// A plain hit on the head (snare) or the cymbal (crash).
    Plain,
    Rimshot,
    CrossStick,
    Closed,
    Open,
    Pedal,
    Bow,
    Bell,
}
