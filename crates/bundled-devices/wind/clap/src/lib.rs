//! Wind bundled CLAP instrument.

use komponist_device_adapter::{AudioDefinition, Binding, DeviceDefinition, Instrument, panel_for};
use komponist_device_core::Spec;
use komponist_device_sdk::{GroupPreset, Labels, Panel, ParamGroup};
use komponist_i18n::Lang;
use komponist_model::params::{ParamId, ParamInfo};
use nice_plug::prelude::*;

#[derive(Clone, Copy, Enum, PartialEq)]
enum Model {
    #[id = "woodwinds"]
    #[name = "Wood"]
    Option0,
    #[id = "brass"]
    #[name = "Brass"]
    Option1,
}
#[derive(Clone, Copy, Enum, PartialEq)]
enum Valves {
    #[id = "3-valves"]
    #[name = "3 valves"]
    Option0,
    #[id = "4-valves"]
    #[name = "4 valves"]
    Option1,
    #[id = "slide"]
    #[name = "Slide"]
    Option2,
}
#[derive(Clone, Copy, Enum, PartialEq)]
enum Mute {
    #[id = "off"]
    #[name = "Off"]
    Option0,
    #[id = "straight"]
    #[name = "Straight"]
    Option1,
    #[id = "cup"]
    #[name = "Cup"]
    Option2,
    #[id = "harmon"]
    #[name = "Harmon"]
    Option3,
    #[id = "plunger"]
    #[name = "Plunger"]
    Option4,
}
#[derive(Clone, Copy, Enum, PartialEq)]
enum SlideMode {
    #[id = "glide"]
    #[name = "Glide"]
    Option0,
    #[id = "tongue"]
    #[name = "Tongue"]
    Option1,
}
mod view;
struct Wind;

type Text = fn(Lang) -> &'static str;

fn labels(text: impl Fn(Lang) -> &'static str) -> Labels {
    Lang::ALL
        .into_iter()
        .map(|lang| (lang.code().into(), text(lang).into()))
        .collect()
}

#[derive(Clone, Copy, Enum, PartialEq)]
enum Voices {
    #[id = "mono"]
    #[name = "Mono"]
    Mono,
    #[id = "poly"]
    #[name = "Poly"]
    Poly,
}
#[derive(Clone, Copy, Enum, PartialEq)]
enum Source {
    #[id = "automatic"]
    #[name = "Auto"]
    Automatic,
    #[id = "controller"]
    #[name = "MIDI"]
    Controller,
    #[id = "parameter"]
    #[name = "Knob"]
    Parameter,
}
#[derive(Clone, Copy, Enum, PartialEq)]
enum Controller {
    #[id = "cc_2"]
    #[name = "CC 2"]
    Cc2,
    #[id = "cc_11"]
    #[name = "CC 11"]
    Cc11,
    #[id = "cc_1"]
    #[name = "CC 1"]
    Cc1,
    #[id = "channel_pressure"]
    #[name = "Channel"]
    ChannelPressure,
    #[id = "key_pressure"]
    #[name = "Key"]
    KeyPressure,
}
#[derive(Clone, Copy, Enum, PartialEq)]
enum Legato {
    #[id = "overlap"]
    #[name = "Overlap"]
    Overlap,
    #[id = "always"]
    #[name = "Always"]
    Always,
    #[id = "off"]
    #[name = "Off"]
    Off,
}
#[derive(Clone, Copy, Enum, PartialEq)]
enum GlideMode {
    #[id = "off"]
    #[name = "Off"]
    Off,
    #[id = "legato"]
    #[name = "Legato"]
    Legato,
    #[id = "always"]
    #[name = "Always"]
    Always,
}
#[derive(Clone, Copy, Enum, PartialEq)]
enum Priority {
    #[id = "last"]
    #[name = "Last"]
    Last,
    #[id = "highest"]
    #[name = "Highest"]
    Highest,
    #[id = "lowest"]
    #[name = "Lowest"]
    Lowest,
}
#[derive(Clone, Copy, Enum, PartialEq)]
enum VibType {
    #[id = "breath"]
    #[name = "Breath"]
    Breath,
    #[id = "jaw"]
    #[name = "Jaw"]
    Jaw,
    #[id = "lips"]
    #[name = "Lips"]
    Lips,
}
#[derive(Clone, Copy, Enum, PartialEq)]
enum Wheel {
    #[id = "automatic"]
    #[name = "Auto"]
    Automatic,
    #[id = "mod_wheel"]
    #[name = "Wheel"]
    ModWheel,
}
#[derive(Clone, Copy, Enum, PartialEq)]
enum WwExciter {
    #[id = "single_reed"]
    #[name = "Single"]
    SingleReed,
    #[id = "double_reed"]
    #[name = "Double"]
    DoubleReed,
    #[id = "air_jet"]
    #[name = "Air jet"]
    AirJet,
}
impl DeviceDefinition for Wind {
    const PUBLISH_FACTORY_PRESETS: bool = true;
    const SPEC: &'static Spec = &komponist_wind::SPEC;
    const NAME: &'static str = komponist_wind::NAME;
    const ID: &'static str = "org.klang-studio.komponist.wind";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");
    const FEATURES: &'static [ClapFeature] = &[ClapFeature::Instrument, ClapFeature::Stereo];

    fn choice(info: &'static ParamInfo) -> Option<Binding> {
        let binding = match info.id.as_str() {
            "model" => Binding::choice::<Model>(info),
            "valves" => Binding::choice::<Valves>(info),
            "mute" => Binding::choice::<Mute>(info),
            "slide_mode" => Binding::choice::<SlideMode>(info),

            "voices" => Binding::choice::<Voices>(info),
            "source" => Binding::choice::<Source>(info),
            "controller" => Binding::choice::<Controller>(info),
            "legato" => Binding::choice::<Legato>(info),
            "glide_mode" => Binding::choice::<GlideMode>(info),
            "priority" => Binding::choice::<Priority>(info),
            "vib_type" => Binding::choice::<VibType>(info),
            "wheel" => Binding::choice::<Wheel>(info),
            "ww_exciter" => Binding::choice::<WwExciter>(info),
            _ => return None,
        };
        Some(binding)
    }
}

/// The CLAP plain value of a model plain value, as the adapter binds the parameter: normalized
/// for a continuous float, the step from the minimum for a stepped float or an integer, the index of
/// a choice.
fn clap_plain(info: &ParamInfo, plain: f64) -> f64 {
    use komponist_model::params::ParamKind;
    match info.kind {
        ParamKind::Float { steps: 0, .. } => info.to_normalized(plain),
        ParamKind::Float {
            min, max, steps, ..
        } => ((plain - min) / ((max - min) / f64::from(steps))).round(),
        // nice-plug publishes stepped parameters as steps from their minimum.
        ParamKind::Int { min, .. } => plain - f64::from(min),
        ParamKind::Enum(_) | ParamKind::Bool => plain,
    }
}
impl AudioDefinition for Wind {
    const SIGNAL_TAPS: &'static [komponist_device_sdk::signal_taps::Descriptor] =
        &[komponist_device_sdk::signal_taps::Descriptor::new(
            "performance",
            komponist_device_sdk::signal_taps::LIVE_VALUES,
            1,
            64,
        )];
    const DISPLAY: Option<
        fn(&komponist_device_adapter::Parameters, &mut komponist_device_sdk::display::Display),
    > = Some(view::paint);
    // Wind matches individual gates and release tails, including same-key notes.
    const ADDRESSED_NOTES: bool = true;

    fn dsp() -> Box<dyn komponist_device_core::Dsp> {
        komponist_wind::dsp()
    }

    fn authored_panel() -> Option<Panel> {
        let mut panel = panel_for::<Self>();
        use komponist_device_sdk::ControllerLabel;
        use komponist_model::ControllerKind;

        panel.controllers = [
            (ControllerKind::Cc(2), Lang::wind_breath as Text),
            (ControllerKind::Cc(11), Lang::wind_midi_expression as Text),
            (ControllerKind::Cc(1), Lang::wind_midi_modulation as Text),
            (
                ControllerKind::PitchBend,
                Lang::piano_roll_pitch_bend as Text,
            ),
            (
                ControllerKind::ChannelPressure,
                Lang::piano_roll_channel_pressure as Text,
            ),
        ]
        .map(|(kind, name)| ControllerLabel {
            kind,
            labels: labels(name),
        })
        .into();
        let captions: [(&str, Text); 20] = [
            ("jet_length", Lang::wind_card_jet_length),
            ("jet_offset", Lang::wind_card_jet_offset),
            ("vibrato", Lang::wind_card_vibrato),
            ("rate", Lang::wind_card_rate),
            ("ww_lip", Lang::wind_card_ww_lip),
            ("priority", Lang::wind_card_priority),
            ("ww_exciter", Lang::wind_card_ww_exciter),
            ("polyphony", Lang::wind_card_polyphony),
            ("curve", Lang::wind_card_curve),
            ("bend", Lang::wind_card_bend),
            ("delay", Lang::wind_card_delay),
            ("noise", Lang::wind_card_noise),
            ("flutter", Lang::wind_card_flutter),
            ("intonation", Lang::wind_card_intonation),
            ("glide_mode", Lang::wind_card_glide_mode),
            ("glide", Lang::wind_card_glide),
            ("controller", Lang::wind_card_controller),
            ("vib_type", Lang::wind_card_vib_type),
            ("wheel", Lang::wind_card_wheel),
            ("ww_damping", Lang::wind_card_ww_damping),
        ];
        for (id, caption) in captions {
            panel.card_labels.insert(ParamId::new(id), labels(caption));
        }
        // Knobs and slider rows have no dropdown binding. Give their stepped
        // CLAP values the same localized names as the instrument's choices.
        use komponist_device_sdk::{DisplayScale, DisplayUnit, ParameterDisplay};
        for param in Self::SPEC.params() {
            if !matches!(param.kind, komponist_model::params::ParamKind::Enum(_)) {
                continue;
            }
            let choices = &panel.choice_labels[&param.id];
            let steps = (choices.len() - 1) as u32;
            let mut display = ParameterDisplay::new(
                0.,
                f64::from(steps),
                param.default,
                DisplayScale::Linear,
                DisplayUnit::None,
            )
            .and_then(|d| d.stepped(steps, true))
            .expect("enum with consecutive step indices");
            display.step_labels = (0..).zip(choices.iter().cloned()).collect();
            panel.parameter_display.insert(param.id.clone(), display);
        }
        for (page, (key, label)) in [
            ("player", Lang::wind_player as Text),
            ("instrument", Lang::wind_instrument),
            ("room", Lang::wind_space),
        ]
        .into_iter()
        .enumerate()
        {
            let params = komponist_wind::group_params(key)
                .map(ParamId::new)
                .collect::<Vec<_>>();
            let mut add = |name: Labels, full: &[f64]| {
                let values = params
                    .iter()
                    .map(|id| {
                        let i = Self::SPEC.wire(id).expect("group member") as usize;
                        (id.clone(), clap_plain(&Self::SPEC.params()[i], full[i]))
                    })
                    .collect();
                panel.group_presets.push(GroupPreset {
                    group: key.into(),
                    name,
                    values,
                });
            };
            if key == "instrument" {
                for (index, name) in view::ANCHORS {
                    add(labels(name), &Self::SPEC.preset_values(index).unwrap());
                }
            } else {
                let mut patch = |name: Text, values: &[(&str, f64)]| {
                    let mut full = Self::SPEC.defaults();
                    for &(id, value) in values {
                        full[Self::SPEC.wire(&ParamId::new(id)).unwrap() as usize] = value;
                    }
                    add(labels(name), &full);
                };
                if key == "player" {
                    patch(
                        Lang::wind_jazz,
                        &[
                            ("vibrato", 28.),
                            ("delay", 450.),
                            ("tongue", 0.3),
                            ("growl", 0.12),
                        ],
                    );
                } else {
                    patch(Lang::wind_close, &[("distance", 0.05), ("room", 0.06)]);
                    patch(Lang::wind_hall, &[("distance", 0.6), ("room", 0.7)]);
                }
            }
            panel.param_groups.push(ParamGroup {
                key: key.into(),
                name: labels(label),
                params,
                page: (page < 2).then_some(page),
            });
        }
        view::configure(&mut panel);
        Some(panel)
    }
}

type WindPlugin = Instrument<Wind>;
komponist_device_adapter::export_spec_with_presets!(Wind, WindPlugin);

#[cfg(test)]
#[allow(dead_code)]
#[path = "../../../layout_contract.rs"]
mod layout_contract;

#[cfg(test)]
mod tests;
