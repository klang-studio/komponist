//! Forte bundled CLAP instrument.
use komponist_device_adapter::{Binding, DeviceDefinition, Instrument, panel_for};
use komponist_device_core::Spec;
use komponist_device_sdk::Panel;
use komponist_device_sdk::display::Display;
use komponist_device_sdk::signal_taps;
use komponist_model::params::ParamInfo;
use nice_plug::prelude::*;
struct Forte;
#[derive(Clone, Copy, Enum, PartialEq)]
enum Model {
    #[id = "tine"]
    #[name = "Tine"]
    Tine,
    #[id = "reed"]
    #[name = "Reed"]
    Reed,
    #[id = "upright"]
    #[name = "Upright"]
    Upright,
}
impl DeviceDefinition for Forte {
    const PUBLISH_FACTORY_PRESETS: bool = true;
    const SPEC: &'static Spec = &komponist_forte::SPEC;
    const NAME: &'static str = komponist_forte::NAME;
    const ID: &'static str = "org.klang-studio.komponist.forte";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");
    const FEATURES: &'static [ClapFeature] = &[
        ClapFeature::Instrument,
        ClapFeature::Synthesizer,
        ClapFeature::Stereo,
    ];
    fn choice(info: &'static ParamInfo) -> Option<Binding> {
        (info.id.as_str() == "model").then(|| Binding::choice::<Model>(info))
    }
}
type FortePlugin = Instrument<Forte>;
impl komponist_device_adapter::AudioDefinition for Forte {
    const ADDRESSED_NOTES: bool = true;
    // The pose of the action and the speakers, which the canvases follow (#585).
    const SIGNAL_TAPS: &'static [signal_taps::Descriptor] = &[signal_taps::Descriptor::new(
        view::TAP,
        signal_taps::LIVE_VALUES,
        1,
        64,
    )];
    const DISPLAY: Option<fn(&komponist_device_adapter::Parameters, &mut Display)> =
        Some(view::paint);
    fn dsp() -> Box<dyn komponist_device_core::Dsp> {
        komponist_forte::dsp()
    }
    fn authored_panel() -> Option<Panel> {
        let mut panel = panel_for::<Self>();
        panel.canvases = view::canvases();
        panel.slider_lists = view::slider_lists();
        panel.option_variants = view::option_variants();
        Some(panel)
    }
}
komponist_device_adapter::export_spec_with_presets!(Forte, FortePlugin);
#[cfg(test)]
#[allow(dead_code)]
#[path = "../../../layout_contract.rs"]
mod layout_contract;
#[cfg(test)]
mod tests;
mod view;
