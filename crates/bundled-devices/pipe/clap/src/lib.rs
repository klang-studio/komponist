//! Pipe bundled CLAP instrument.

use komponist_device_adapter::{AudioDefinition, Binding, DeviceDefinition, Instrument, panel_for};
use komponist_device_core::Spec;
use komponist_device_sdk::{GroupPreset, Labels, Panel, ParamGroup};
use komponist_i18n::Lang;
use komponist_model::params::{ParamId, ParamInfo};
use nice_plug::prelude::*;

mod view;

struct Pipe;

type Text = fn(Lang) -> &'static str;

fn labels(text: impl Fn(Lang) -> &'static str) -> Labels {
    Lang::ALL
        .into_iter()
        .map(|lang| (lang.code().into(), text(lang).into()))
        .collect()
}

#[derive(Clone, Copy, Enum, PartialEq)]
enum Model {
    #[id = "tonewheel"]
    #[name = "Tonewheel"]
    Tonewheel,
    #[id = "transistor"]
    #[name = "Transistor"]
    Transistor,
    #[id = "pipes"]
    #[name = "Pipes"]
    Pipes,
    #[id = "accordion"]
    #[name = "Accordion"]
    Accordion,
}

#[derive(Clone, Copy, Enum, PartialEq)]
enum Harmonic {
    #[id = "second"]
    #[name = "Second"]
    Second,
    #[id = "third"]
    #[name = "Third"]
    Third,
}

#[derive(Clone, Copy, Enum, PartialEq)]
enum Scanner {
    #[id = "off"]
    #[name = "Off"]
    Off,
    #[id = "v1"]
    #[name = "V1"]
    V1,
    #[id = "v2"]
    #[name = "V2"]
    V2,
    #[id = "v3"]
    #[name = "V3"]
    V3,
    #[id = "c1"]
    #[name = "C1"]
    C1,
    #[id = "c2"]
    #[name = "C2"]
    C2,
    #[id = "c3"]
    #[name = "C3"]
    C3,
}

#[derive(Clone, Copy, Enum, PartialEq)]
enum Speed {
    #[id = "stop"]
    #[name = "Stop"]
    Stop,
    #[id = "slow"]
    #[name = "Slow"]
    Slow,
    #[id = "fast"]
    #[name = "Fast"]
    Fast,
}

#[derive(Clone, Copy, Enum, PartialEq)]
enum Temperament {
    #[id = "equal"]
    #[name = "Equal"]
    Equal,
    #[id = "werckmeister_iii"]
    #[name = "Werckmeister III"]
    Werckmeister,
    #[id = "meantone"]
    #[name = "Meantone"]
    Meantone,
    #[id = "kirnberger_iii"]
    #[name = "Kirnberger III"]
    Kirnberger,
    #[id = "vallotti"]
    #[name = "Vallotti"]
    Vallotti,
}

#[derive(Clone, Copy, Enum, PartialEq)]
enum Distance {
    #[id = "case"]
    #[name = "Case"]
    Case,
    #[id = "choir"]
    #[name = "Choir"]
    Choir,
    #[id = "nave"]
    #[name = "Nave"]
    Nave,
}

#[derive(Clone, Copy, Enum, PartialEq)]
enum AccRegister {
    #[id = "bassoon"]
    #[name = "Bassoon"]
    Bassoon,
    #[id = "clarinet"]
    #[name = "Clarinet"]
    Clarinet,
    #[id = "piccolo"]
    #[name = "Piccolo"]
    Piccolo,
    #[id = "oboe"]
    #[name = "Oboe"]
    Oboe,
    #[id = "bandoneon"]
    #[name = "Bandoneon"]
    Bandoneon,
    #[id = "violin"]
    #[name = "Violin"]
    Violin,
    #[id = "musette"]
    #[name = "Musette"]
    Musette,
    #[id = "organ"]
    #[name = "Organ"]
    Organ,
    #[id = "master"]
    #[name = "Master"]
    Master,
}

#[derive(Clone, Copy, Enum, PartialEq)]
enum AccBass {
    #[id = "bass"]
    #[name = "Bass"]
    Bass,
    #[id = "contrabass"]
    #[name = "Contrabass"]
    Contrabass,
    #[id = "bright"]
    #[name = "Bright"]
    Bright,
}

#[derive(Clone, Copy, Enum, PartialEq)]
enum AccReversal {
    #[id = "off"]
    #[name = "Off"]
    Off,
    #[id = "automatic"]
    #[name = "Automatic"]
    Automatic,
}

#[derive(Clone, Copy, Enum, PartialEq)]
enum AccBuild {
    #[id = "accordion"]
    #[name = "Accordion"]
    Accordion,
    #[id = "harmonium"]
    #[name = "Harmonium"]
    Harmonium,
}

impl DeviceDefinition for Pipe {
    const PUBLISH_FACTORY_PRESETS: bool = true;
    const SPEC: &'static Spec = &komponist_pipe::SPEC;
    const NAME: &'static str = komponist_pipe::NAME;
    const ID: &'static str = "org.klang-studio.komponist.pipe";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");
    const FEATURES: &'static [ClapFeature] = &[
        ClapFeature::Instrument,
        ClapFeature::Custom("klang-studio:organ"),
        ClapFeature::Stereo,
    ];

    fn choice(info: &'static ParamInfo) -> Option<Binding> {
        let binding = match info.id.as_str() {
            "model" => Binding::choice::<Model>(info),
            "perc_harmonic" => Binding::choice::<Harmonic>(info),
            "scanner" => Binding::choice::<Scanner>(info),
            "rotor_speed" => Binding::choice::<Speed>(info),
            "temperament" => Binding::choice::<Temperament>(info),
            "distance" => Binding::choice::<Distance>(info),
            "acc_register" => Binding::choice::<AccRegister>(info),
            "acc_bass_register" => Binding::choice::<AccBass>(info),
            "acc_reversal" => Binding::choice::<AccReversal>(info),
            "acc_build" => Binding::choice::<AccBuild>(info),
            _ => return None,
        };
        Some(binding)
    }
}

impl AudioDefinition for Pipe {
    const SIGNAL_TAPS: &'static [komponist_device_sdk::signal_taps::Descriptor] =
        &[komponist_device_sdk::signal_taps::Descriptor::new(
            komponist_pipe::activity::TAP,
            komponist_device_sdk::signal_taps::LIVE_VALUES,
            1,
            64,
        )];
    const DISPLAY: Option<
        fn(&komponist_device_adapter::Parameters, &mut komponist_device_sdk::display::Display),
    > = Some(view::paint);

    fn dsp() -> Box<dyn komponist_device_core::Dsp> {
        komponist_pipe::dsp()
    }

    fn authored_panel() -> Option<Panel> {
        let mut panel = panel_for::<Self>();
        // Keep full parameter names for automation and short captions on the card.
        let card_labels: [(&str, Text); 18] = [
            ("volume", Lang::pipe_card_volume),
            ("expression", Lang::pipe_card_expression),
            ("leakage", Lang::pipe_card_leakage),
            ("brightness", Lang::pipe_card_brightness),
            ("vibrato_depth", Lang::pipe_card_vibrato_depth),
            ("vibrato_rate", Lang::pipe_card_vibrato_rate),
            ("bass_level", Lang::pipe_card_bass_level),
            ("acc_bass_level", Lang::pipe_card_bass_level),
            ("acc_key_noise", Lang::pipe_acc_card_key_noise),
            ("acc_response", Lang::pipe_acc_card_response),
            ("rotor_acceleration", Lang::pipe_card_rotor_acceleration),
            ("rotor_balance", Lang::pipe_card_rotor_balance),
            ("wind_pressure", Lang::pipe_card_wind_pressure),
            ("pipe_chiff", Lang::pipe_card_pipe_chiff),
            ("wind_stability", Lang::pipe_card_wind_stability),
            ("tremulant_depth", Lang::pipe_card_tremulant_depth),
            ("tremulant_rate", Lang::pipe_card_tremulant_rate),
            ("pipe_noise", Lang::pipe_card_pipe_noise),
        ];
        for (id, name) in card_labels {
            panel.card_labels.insert(ParamId::new(id), labels(name));
        }
        let register = komponist_pipe::register_params()
            .map(ParamId::new)
            .collect::<Vec<_>>();
        let rotor = komponist_pipe::rotor_params()
            .map(ParamId::new)
            .collect::<Vec<_>>();
        let acc_register = komponist_pipe::accordion_register_params()
            .map(ParamId::new)
            .collect();
        let acc_wind = komponist_pipe::accordion_wind_params()
            .map(ParamId::new)
            .collect();
        let groups = [
            ("register", Lang::pipe_register as Text, register, Some(0)),
            ("rotor", Lang::pipe_rotor_speed as Text, rotor, Some(1)),
            (
                "pipe_register",
                Lang::pipe_register as Text,
                komponist_pipe::pipe_register_params()
                    .map(ParamId::new)
                    .collect(),
                None,
            ),
            (
                "wind",
                Lang::pipe_wind as Text,
                komponist_pipe::wind_params().map(ParamId::new).collect(),
                None,
            ),
            (
                "intonation",
                Lang::pipe_voicing as Text,
                komponist_pipe::intonation_params()
                    .map(ParamId::new)
                    .collect(),
                None,
            ),
            (
                "accordion_register",
                Lang::pipe_acc_register as Text,
                acc_register,
                None,
            ),
            (
                "accordion_wind",
                Lang::pipe_acc_bellows as Text,
                acc_wind,
                None,
            ),
        ];
        for (key, label, params, page) in groups {
            for preset in Self::SPEC.presets() {
                let values = preset
                    .changes
                    .iter()
                    .filter(|(id, _)| params.iter().any(|param| param.as_str() == *id))
                    .map(|(id, value)| (ParamId::new(*id), *value))
                    .collect::<Vec<_>>();
                if !values.is_empty() {
                    panel.group_presets.push(GroupPreset {
                        group: key.into(),
                        name: labels(|_| preset.name),
                        values,
                    });
                }
            }
            panel.param_groups.push(ParamGroup {
                key: key.into(),
                name: labels(label),
                params,
                page,
            });
        }
        view::install(&mut panel);
        Some(panel)
    }
}

type PipePlugin = Instrument<Pipe>;
komponist_device_adapter::export_spec_with_presets!(Pipe, PipePlugin);

#[cfg(test)]
#[allow(dead_code)]
#[path = "../../../layout_contract.rs"]
mod layout_contract;

#[cfg(test)]
mod tests;
