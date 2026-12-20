//! Quartett bundled CLAP instrument.

use komponist_device_adapter::{AudioDefinition, Binding, DeviceDefinition, Instrument, panel_for};
use komponist_device_core::Spec;
use komponist_device_sdk::{GroupPreset, Labels, NamedNote, NoteKind, Panel, ParamGroup};
use komponist_i18n::Lang;
use komponist_model::params::{ParamId, ParamInfo};
use nice_plug::prelude::*;

mod view;
struct Quartett;

type Text = fn(Lang) -> &'static str;

const ART: [Text; komponist_quartett::Articulation::SWITCHES.len()] = [
    Lang::quartett_articulation_choice_0,
    Lang::quartett_articulation_choice_1,
    Lang::quartett_articulation_choice_2,
    Lang::quartett_articulation_choice_3,
    Lang::quartett_articulation_choice_4,
    Lang::quartett_articulation_choice_5,
    Lang::quartett_articulation_choice_6,
];

fn labels(text: impl Fn(Lang) -> &'static str) -> Labels {
    Lang::ALL
        .into_iter()
        .map(|lang| (lang.code().into(), text(lang).into()))
        .collect()
}

#[derive(Clone, Copy, Enum, PartialEq)]
enum Model {
    #[id = "violin"]
    #[name = "Violin"]
    Violin,
    #[id = "viola"]
    #[name = "Viola"]
    Viola,
    #[id = "cello"]
    #[name = "Cello"]
    Cello,
    #[id = "bass"]
    #[name = "Double bass"]
    Bass,
}

#[derive(Clone, Copy, Enum, PartialEq)]
enum Players {
    #[id = "solo"]
    #[name = "Solo"]
    Solo,
    #[id = "duo"]
    #[name = "Duo"]
    Duo,
}

#[derive(Clone, Copy, Enum, PartialEq)]
enum Articulation {
    #[id = "arco"]
    #[name = "Arco"]
    Arco,
    #[id = "spiccato"]
    #[name = "Spiccato"]
    Spiccato,
    #[id = "tremolo"]
    #[name = "Tremolo"]
    Tremolo,
    #[id = "pizzicato"]
    #[name = "Pizzicato"]
    Pizzicato,
    #[id = "collegno"]
    #[name = "Col legno"]
    ColLegno,
    #[id = "harmonics"]
    #[name = "Harmonics"]
    Harmonics,
    #[id = "endless"]
    #[name = "Endless"]
    Endless,
}

#[derive(Clone, Copy, Enum, PartialEq)]
enum StringAuto {
    #[id = "auto"]
    #[name = "Auto"]
    Auto,
    #[id = "fourth"]
    #[name = "IV"]
    Fourth,
    #[id = "third"]
    #[name = "III"]
    Third,
    #[id = "second"]
    #[name = "II"]
    Second,
    #[id = "first"]
    #[name = "I"]
    First,
}

#[derive(Clone, Copy, Enum, PartialEq)]
enum OpenStrings {
    #[id = "avoid"]
    #[name = "Avoid"]
    Avoid,
    #[id = "allow"]
    #[name = "Allow"]
    Allow,
}

#[derive(Clone, Copy, Enum, PartialEq)]
enum TremoloSync {
    #[id = "free"]
    #[name = "Free"]
    Free,
    #[id = "sixteenth"]
    #[name = "1/16"]
    Sixteenth,
    #[id = "thirtysecond"]
    #[name = "1/32"]
    ThirtySecond,
}

#[derive(Clone, Copy, Enum, PartialEq)]
enum Release {
    #[id = "short"]
    #[name = "Short"]
    Short,
    #[id = "natural"]
    #[name = "Natural"]
    Natural,
    #[id = "long"]
    #[name = "Long"]
    Long,
}

#[derive(Clone, Copy, Enum, PartialEq)]
enum Strings {
    #[id = "gut"]
    #[name = "Gut"]
    Gut,
    #[id = "synthetic"]
    #[name = "Synthetic"]
    Synthetic,
    #[id = "steel"]
    #[name = "Steel"]
    Steel,
}

#[derive(Clone, Copy, Enum, PartialEq)]
enum Perspective {
    #[id = "close"]
    #[name = "Close"]
    Close,
    #[id = "room"]
    #[name = "Room"]
    Room,
    #[id = "hall"]
    #[name = "Hall"]
    Hall,
}
impl DeviceDefinition for Quartett {
    const PUBLISH_FACTORY_PRESETS: bool = true;
    const SPEC: &'static Spec = &komponist_quartett::SPEC;
    const NAME: &'static str = komponist_quartett::NAME;
    const ID: &'static str = "org.klang-studio.komponist.quartett";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");
    const FEATURES: &'static [ClapFeature] = &[
        ClapFeature::Instrument,
        ClapFeature::Custom("klang-studio:strings"),
        ClapFeature::Stereo,
    ];

    fn choice(info: &'static ParamInfo) -> Option<Binding> {
        let binding = match info.id.as_str() {
            "model" => Binding::choice::<Model>(info),
            "players" => Binding::choice::<Players>(info),
            "articulation" => Binding::choice::<Articulation>(info),
            "string_auto" => Binding::choice::<StringAuto>(info),
            "open_strings" => Binding::choice::<OpenStrings>(info),
            "tremolo_sync" => Binding::choice::<TremoloSync>(info),
            "release" => Binding::choice::<Release>(info),
            "strings" => Binding::choice::<Strings>(info),
            "perspective" => Binding::choice::<Perspective>(info),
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
impl AudioDefinition for Quartett {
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
    fn note_names() -> &'static [NamedNote] {
        static NAMES: std::sync::OnceLock<[NamedNote; ART.len()]> = std::sync::OnceLock::new();
        NAMES.get_or_init(|| {
            std::array::from_fn(|i| NamedNote {
                key: komponist_quartett::Articulation::SWITCH_KEYS.start + i as u8,
                kind: NoteKind::KeySwitch,
                name: ART[i](Lang::En),
                german: Some(ART[i](Lang::De)),
            })
        })
    }

    fn dsp() -> Box<dyn komponist_device_core::Dsp> {
        komponist_quartett::dsp()
    }

    fn authored_panel() -> Option<Panel> {
        let mut panel = panel_for::<Self>();
        // Preserve the full automation names in the catalog.
        let captions: [(&str, Text); 15] = [
            ("portamento_threshold", Lang::quartett_view_card_threshold),
            ("portamento_time", Lang::quartett_card_portamento_time),
            ("vibrato_rate", Lang::quartett_card_vibrato_rate),
            ("vibrato_onset", Lang::quartett_card_vibrato_onset),
            ("tremolo_rate", Lang::quartett_card_tremolo_rate),
            ("spiccato_length", Lang::quartett_card_spiccato_length),
            ("contact_point", Lang::quartett_card_contact_point),
            ("bow_noise", Lang::quartett_card_bow_noise),
            ("bend_range", Lang::quartett_card_bend_range),
            ("pluck_position", Lang::quartett_card_pluck_position),
            ("body", Lang::quartett_card_body),
            ("key_switches", Lang::quartett_card_key_switches),
            ("articulation", Lang::quartett_view_card_art),
            ("auto_dynamics", Lang::quartett_view_card_auto),
            ("perspective", Lang::quartett_view_card_perspective),
        ];
        for (id, caption) in captions {
            panel.card_labels.insert(ParamId::new(id), labels(caption));
        }
        // Knobs and slider rows have no dropdown binding. Give their stepped
        // CLAP values the same localized names as the instrument's choices.
        use komponist_device_sdk::{DisplayScale, DisplayUnit, ParameterDisplay};
        for param in Self::SPEC.params() {
            if !matches!(param.kind, komponist_model::params::ParamKind::Enum(_))
                || param.id.as_str() == "model"
            {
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
        let groups = [
            ("play", Lang::quartett_play as Text, 1, 0),
            ("bow", Lang::quartett_bow as Text, 2, 0),
            ("instrument", Lang::quartett_instrument as Text, 3, 1),
        ];
        for (key, label, block, page) in groups {
            let params = komponist_quartett::group_params(block)
                .map(ParamId::new)
                .collect::<Vec<_>>();
            for (index, preset) in Self::SPEC.presets().iter().enumerate() {
                let full = Self::SPEC.preset_values(index).expect("factory preset");
                let values = params
                    .iter()
                    .map(|id| {
                        let wire = Self::SPEC.wire(id).expect("group member") as usize;
                        (
                            id.clone(),
                            clap_plain(&Self::SPEC.params()[wire], full[wire]),
                        )
                    })
                    .collect();
                panel.group_presets.push(GroupPreset {
                    group: key.into(),
                    name: labels(|_| preset.name),
                    values,
                });
            }
            panel.param_groups.push(ParamGroup {
                key: key.into(),
                name: labels(label),
                params,
                page: (block != 2).then_some(page),
            });
        }
        view::configure(&mut panel);
        Some(panel)
    }
}

type QuartettPlugin = Instrument<Quartett>;
komponist_device_adapter::export_spec_with_presets!(Quartett, QuartettPlugin);

#[cfg(test)]
#[allow(dead_code)]
#[path = "../../../layout_contract.rs"]
mod layout_contract;

#[cfg(test)]
mod tests;
