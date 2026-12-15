//! Forte bundled CLAP instrument.
use komponist_bundled_clap_adapter::{Binding, DeviceDefinition, Instrument, panel_for};
use komponist_device_core::Spec;
use komponist_i18n::Lang;
use komponist_model::params::{ParamInfo, layout::CellParam};
use komponist_native_clap_sdk::signal_taps;
use komponist_native_clap_sdk::{GraphLabels, Labels, Panel};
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
impl komponist_bundled_clap_adapter::AudioDefinition for Forte {
    const ADDRESSED_NOTES: bool = true;
    const SIGNAL_TAPS: &'static [signal_taps::Descriptor] = &[signal_taps::Descriptor::new(
        "action",
        signal_taps::PIANO_ACTIVITY,
        1,
        64,
    )];
    fn dsp() -> Box<dyn komponist_device_core::Dsp> {
        komponist_forte::dsp()
    }
    fn authored_panel() -> Option<Panel> {
        let mut panel = panel_for::<Self>();
        let en = Self::SPEC.layout_in(Lang::En);
        let de = Self::SPEC.layout_in(Lang::De);
        for (i, page) in en.pages.iter().enumerate() {
            for (j, cell) in page.cells.iter().enumerate() {
                if let (CellParam::Graph(a), CellParam::Graph(b)) =
                    (&cell.param, &de.pages[i].cells[j].param)
                {
                    let name: Labels = [
                        ("en".into(), a.title.clone()),
                        ("de".into(), b.title.clone()),
                    ]
                    .into();
                    panel.graph_labels.insert(
                        (i, j),
                        GraphLabels {
                            name: name.clone(),
                            description: name,
                            hide_title: true,
                            signal_taps: if matches!(
                                a.config,
                                komponist_model::params::layout::GraphConfig::PianoMechanism
                                    | komponist_model::params::layout::GraphConfig::Tremolo
                            ) {
                                [("activity".into(), "action".into())].into()
                            } else {
                                Default::default()
                            },
                            asset_slot: None,
                            waveform_markers: false,
                            waveform_toolbar: false,
                            waveform_slice_controls: None,
                            audition_note: None,
                            trim_unit: None,
                            title_params: Vec::new(),
                        },
                    );
                }
            }
        }
        Some(panel)
    }
}
komponist_bundled_clap_adapter::export_spec_with_presets!(Forte, FortePlugin);
#[cfg(test)]
#[allow(dead_code)]
#[path = "../../../layout_contract.rs"]
mod layout_contract;
#[cfg(test)]
mod tests;
