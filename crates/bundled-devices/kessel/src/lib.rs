//! **Kessel**: a drum kit with acoustic, analog and FM models (concept and spike in the internal notes, `proposals/devices/kessel`, `spikes/kessel`).
//!
//! Seven components (kick, snare with its clap, three toms, hi-hat, ride, crash) are objects
//! that keep ringing as strikes add energy. Recorded hi-hat and ride tails are faded out when
//! their playback slots are full (see the sampler). Every component plays its acoustic, analog
//! or FM model ([`params::common::MODEL`]).
//!
//! - Acoustic kick and snare: modal membranes with two heads, pitch drop, shell, wires and rim
//!   (`membrane`, `wires`, `modal`, `exciter`).
//! - The clap: an ensemble of clappers, each playing a resynthesized CC0 solo clap, with a short
//!   room (`clap`).
//! - Acoustic toms and crash: resynthesized from CC0 recordings (14″, 18″ and 22″ toms, a crash),
//!   partials with two-slope decays, noise bands and the recorded attack (`resynth`,
//!   `toms`); acoustic hi-hat and ride play CC0 recordings. Recordings and models live in a
//!   store shared by every instance (`sampler`).
//! - Analog models: bridged-T resonators, the snare circuit, the six-square metallic cluster and
//!   the clap circuit (`circuit`).
//! - FM models: oversampled phase modulation with noise, feedback and a ride bell (`fm`).
//!   The FM clap uses the analog noise circuit.
//! - The kit bus: placement, overheads, room (`kit`), the note map and the objects
//!   (`engine`).
//! - The control grid (`grid`): control values (smoothers, glides, noise envelopes, sleep
//!   checks) move on a grid of 64 frames of the running frame count, so block sizes and the
//!   splits that events cause do not change the sound. A parameter write reaches a sounding
//!   model at the next cell (within 1.3 ms at 48 kHz); the room size and the overheads'
//!   placement crossfade over 10 ms, and a change during a crossfade waits for its end, so their
//!   automation moves in steps of 10–11.3 ms.
//!
//! Parameters are numbered three ways ([`params`]): by core index (dense, the table's order), by
//! concept slot (object and slot, which the DSP routes by) and by CLAP ID (a hash of the string
//! id). Unlike #580, which asked for the concept numbers as parameter numbers, the core index is
//! dense: the device core numbers parameters by their position.
//!
//! The name is [`NAME`], the only place it is written.
//!
//! The public interface is what the bundle needs: [`SPEC`], [`NAME`], [`ID`], [`dsp`] and
//! [`params`]. The engine and the DSP type stay internal:
//!
//! ```
//! use komponist_device_core::Dsp;
//! let dsp = komponist_kessel::dsp();
//! assert!(dsp.is_instrument());
//! ```
//!
//! ```compile_fail
//! let engine = komponist_kessel::Engine::new(48_000.0);
//! ```
//!
//! ```compile_fail
//! let kessel = komponist_kessel::Kessel::new();
//! ```

use std::sync::Arc;

use komponist_i18n::Lang;
use komponist_model::params::ParamInfo;
use komponist_model::params::layout::DeviceLayout;
use komponist_processor::SampleTap;

use komponist_device_core::{CatalogSpec, Dsp, Spec, SpecCache};

use engine::Engine;

pub mod activity;
mod circuit;
mod clap;
mod engine;
mod exciter;
mod filter;
mod fm;
mod grid;
mod kit;
mod layout;
mod membrane;
mod modal;
pub mod params;
mod presets;
mod resynth;
mod sampler;
mod toms;
mod wires;

#[cfg(test)]
mod golden_tests;
#[cfg(test)]
mod recordings;
#[cfg(test)]
mod recordings_tests;
#[cfg(test)]
mod resynth_tests;
#[cfg(test)]
mod tests;

/// The device's name in the browser and on the card.
pub const NAME: &str = "Kessel";

/// The stored id of the device in project files.
pub const ID: &str = "kessel";

/// Catalog, parameters, layout, presets and DSP for Kessel.
pub static SPEC: Spec = Spec {
    catalog: CatalogSpec {
        id: ID,
        name: NAME,
        name_in: Lang::device_name_kessel,
        description_in: Some(Lang::device_description_kessel),
        role: komponist_model::DeviceRole::Instrument,
        features: &["instrument", "drums", "stereo"],
        vendor: "komponist",
        sidechain: false,
    },
    params: spec_params,
    layout: spec_layout,
    presets: presets::presets,
    cache: SpecCache::new(),
};

fn spec_params(t: Lang) -> Vec<ParamInfo> {
    params::params(t)
}

fn spec_layout(t: Lang) -> DeviceLayout {
    layout::layout(t)
}

/// A fresh DSP (not activated).
pub fn dsp() -> Box<dyn Dsp> {
    Box::new(Kessel::new())
}

/// Technical recording diagnostics for the host after activation (non-RT).
pub fn recording_warnings() -> Vec<String> {
    match sampler::store() {
        Ok(store) => store.warnings.clone(),
        Err(error) => vec![format!(
            "Acoustic recordings could not be loaded ({error})."
        )],
    }
}

/// Kessel as a device-core [`Dsp`].
struct Kessel {
    engine: Engine,
    tap: Arc<SampleTap>,
}

impl Kessel {
    fn new() -> Self {
        Kessel {
            engine: Engine::new(komponist_device_core::INITIAL_RATE),
            tap: Arc::new(SampleTap::new(32)),
        }
    }
}

impl Dsp for Kessel {
    fn tap(&self) -> Option<Arc<SampleTap>> {
        Some(self.tap.clone())
    }

    fn activate(&mut self, sample_rate: f32) {
        if (sample_rate - self.engine.sample_rate()).abs() > 0.5 {
            let mut fresh = Engine::new(sample_rate);
            fresh.take_values(&self.engine);
            self.engine = fresh;
        } else {
            self.engine.reset();
        }
    }

    fn set_param(&mut self, index: usize, value: f64) {
        self.engine.set_param(index, value);
    }

    fn process(&mut self, _input: [&[f32]; 2], output: [&mut [f32]; 2]) {
        let frames = output[0].len().min(output[1].len());
        let observed = self.tap.begin(frames);
        self.engine.prepare_activity(frames, observed);
        self.engine.process(output);
        if observed {
            self.tap.push(&self.engine.activity_frame());
        }
    }

    fn reset(&mut self) {
        self.engine.reset();
    }

    fn is_instrument(&self) -> bool {
        true
    }

    fn note_on(&mut self, key: u8, velocity: u8) {
        if let Some(art) = engine::art_of(key) {
            self.engine.record_strike(art, key, velocity);
            self.engine.strike(art, velocity);
        }
    }

    fn note_off(&mut self, _key: u8) {}

    fn note_off_with_id(&mut self, _key: u8, _note_id: Option<u32>, _channel: Option<u8>) {}

    fn release_note_gates(
        &mut self,
        _key: Option<u8>,
        _note_id: Option<u32>,
        _channel: Option<u8>,
    ) {
    }

    /// A choke of the crash's key is the hand on its edge, a choke of another key stops the part
    /// it plays, a global one stops everything. Kessel keeps no note ids or channels: a choke
    /// addressed only by them is ignored.
    fn choke_note(&mut self, key: Option<u8>, note_id: Option<u32>, channel: Option<u8>) {
        match key {
            Some(engine::CRASH_KEY) => self.engine.choke_crash(),
            Some(key) => {
                if let Some(art) = engine::art_of(key) {
                    self.engine.stop(art);
                }
            }
            None if note_id.is_none() && channel.is_none() => self.engine.stop_all(),
            None => {}
        }
    }

    /// All notes off and MIDI CC 120 and 123 (the default [`Dsp::controller`]) stop every part
    /// and the kit bus's tails.
    fn all_notes_off(&mut self) {
        self.engine.stop_all();
    }
}
