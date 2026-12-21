//! Pick bundled CLAP instrument.

use komponist_device_adapter::{AudioDefinition, Binding, DeviceDefinition, Instrument, panel_for};
use komponist_device_core::Spec;
use komponist_device_sdk::{GroupPreset, Labels, Panel, ParamGroup};
use komponist_i18n::Lang;
use komponist_model::params::{ParamId, ParamInfo};
use nice_plug::prelude::*;

type Text = fn(Lang) -> &'static str;

fn labels(text: impl Fn(Lang) -> &'static str) -> Labels {
    Lang::ALL
        .into_iter()
        .map(|lang| (lang.code().into(), text(lang).into()))
        .collect()
}
#[derive(Clone, Copy, Enum, PartialEq)]
enum Articulation {
    #[id = "normal"]
    #[name = "Normal"]
    Option0,
    #[id = "palm_mute"]
    #[name = "Palm Mute"]
    Option1,
    #[id = "harmonic"]
    #[name = "Harmonic"]
    Option2,
    #[id = "dead_note"]
    #[name = "Dead Note"]
    Option3,
    #[id = "slide"]
    #[name = "Slide"]
    Option4,
}
#[derive(Clone, Copy, Enum, PartialEq)]
enum Pluck {
    #[id = "finger"]
    #[name = "Finger"]
    Option0,
    #[id = "nail"]
    #[name = "Nail"]
    Option1,
    #[id = "pick"]
    #[name = "Pick"]
    Option2,
}
#[derive(Clone, Copy, Enum, PartialEq)]
enum StringTuning {
    #[id = "standard"]
    #[name = "Standard"]
    Option0,
    #[id = "drop_d"]
    #[name = "Drop D"]
    Option1,
    #[id = "dadgad"]
    #[name = "DADGAD"]
    Option2,
    #[id = "open_g"]
    #[name = "Open G"]
    Option3,
    #[id = "open_d"]
    #[name = "Open D"]
    Option4,
    #[id = "half_down"]
    #[name = "Half Down"]
    Option5,
}
#[derive(Clone, Copy, Enum, PartialEq)]
enum Direction {
    #[id = "auto"]
    #[name = "Auto"]
    Option0,
    #[id = "down"]
    #[name = "Down"]
    Option1,
    #[id = "up"]
    #[name = "Up"]
    Option2,
}
#[derive(Clone, Copy, Enum, PartialEq)]
enum Grid {
    #[id = "eighth"]
    #[name = "Eighth"]
    Option0,
    #[id = "sixteenth"]
    #[name = "Sixteenth"]
    Option1,
}
#[derive(Clone, Copy, Enum, PartialEq)]
enum Legato {
    #[id = "off"]
    #[name = "Off"]
    Option0,
    #[id = "hammer-on"]
    #[name = "Hammer-On"]
    Option1,
    #[id = "slide"]
    #[name = "Slide"]
    Option2,
}
#[derive(Clone, Copy, Enum, PartialEq)]
enum Build {
    #[id = "classical"]
    #[name = "Classical"]
    Option0,
    #[id = "steel"]
    #[name = "Steel"]
    Option1,
    #[id = "twelve-string"]
    #[name = "Twelve-String"]
    Option2,
}
#[derive(Clone, Copy, Enum, PartialEq)]
enum Mic {
    #[id = "soundhole"]
    #[name = "Soundhole"]
    Option0,
    #[id = "fretboard"]
    #[name = "Fretboard"]
    Option1,
    #[id = "bridge_piezo"]
    #[name = "Bridge Piezo"]
    Option2,
}
mod view;
#[derive(Clone, Copy, Enum, PartialEq)]
enum Model {
    #[id = "option_0"]
    #[name = "Acoustic"]
    Option0,
    #[id = "option_1"]
    #[name = "Electric"]
    Option1,
    #[id = "option_2"]
    #[name = "Bass"]
    Option2,
}
#[derive(Clone, Copy, Enum, PartialEq)]
enum PickupSelect {
    #[id = "option_0"]
    #[name = "Neck"]
    Option0,
    #[id = "option_1"]
    #[name = "Neck + mid"]
    Option1,
    #[id = "option_2"]
    #[name = "Middle"]
    Option2,
    #[id = "option_3"]
    #[name = "Mid + bridge"]
    Option3,
    #[id = "option_4"]
    #[name = "Bridge"]
    Option4,
}
#[derive(Clone, Copy, Enum, PartialEq)]
enum PickupType {
    #[id = "option_0"]
    #[name = "Single Coil"]
    Option0,
    #[id = "option_1"]
    #[name = "Humbucker"]
    Option1,
}
#[derive(Clone, Copy, Enum, PartialEq)]
enum BassPickup {
    #[id = "option_0"]
    #[name = "Neck"]
    Option0,
    #[id = "option_1"]
    #[name = "Both"]
    Option1,
    #[id = "option_2"]
    #[name = "Bridge"]
    Option2,
}
#[derive(Clone, Copy, Enum, PartialEq)]
enum Winding {
    #[id = "option_0"]
    #[name = "Roundwound"]
    Option0,
    #[id = "option_1"]
    #[name = "Flatwound"]
    Option1,
}
#[derive(Clone, Copy, Enum, PartialEq)]
enum BassBuild {
    #[id = "option_0"]
    #[name = "Four strings"]
    Option0,
    #[id = "option_1"]
    #[name = "Five strings"]
    Option1,
}
#[derive(Clone, Copy, Enum, PartialEq)]
enum Amp {
    #[id = "option_0"]
    #[name = "Clean"]
    Option0,
    #[id = "option_1"]
    #[name = "Crunch"]
    Option1,
    #[id = "option_2"]
    #[name = "Lead"]
    Option2,
}
#[derive(Clone, Copy, Enum, PartialEq)]
enum Cabinet {
    #[id = "option_0"]
    #[name = "1 × 12"]
    Option0,
    #[id = "option_1"]
    #[name = "2 × 12"]
    Option1,
    #[id = "option_2"]
    #[name = "4 × 12"]
    Option2,
}
#[derive(Clone, Copy, Enum, PartialEq)]
enum Output {
    #[id = "option_0"]
    #[name = "DI"]
    Option0,
    #[id = "option_1"]
    #[name = "Amp"]
    Option1,
    #[id = "option_2"]
    #[name = "Mix"]
    Option2,
}
#[derive(Clone, Copy, Enum, PartialEq)]
enum Profile {
    #[id = "option_0"]
    #[name = "Base"]
    Option0,
    #[id = "option_1"]
    #[name = "Mild"]
    Option1,
    #[id = "option_2"]
    #[name = "Deep"]
    Option2,
}
struct Pick;
impl DeviceDefinition for Pick {
    const PUBLISH_FACTORY_PRESETS: bool = true;
    const SPEC: &'static Spec = &komponist_pick::SPEC;
    const NAME: &'static str = komponist_pick::NAME;
    const ID: &'static str = "org.klang-studio.komponist.pick";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");
    const FEATURES: &'static [ClapFeature] = &[
        ClapFeature::Instrument,
        ClapFeature::Stereo,
        ClapFeature::Custom("komponist:guitar"),
    ];

    fn choice(info: &'static ParamInfo) -> Option<Binding> {
        let binding = match info.id.as_str() {
            "model" => Binding::choice::<Model>(info),
            "pickup_select" => Binding::choice::<PickupSelect>(info),
            "pickup_type" => Binding::choice::<PickupType>(info),
            "bass_pickup" => Binding::choice::<BassPickup>(info),
            "winding" => Binding::choice::<Winding>(info),
            "bass_build" => Binding::choice::<BassBuild>(info),
            "amp" => Binding::choice::<Amp>(info),
            "cabinet" => Binding::choice::<Cabinet>(info),
            "output" => Binding::choice::<Output>(info),
            "profile" => Binding::choice::<Profile>(info),
            "articulation" => Binding::choice::<Articulation>(info),
            "pluck" => Binding::choice::<Pluck>(info),
            "string_tuning" => Binding::choice::<StringTuning>(info),
            "direction" => Binding::choice::<Direction>(info),
            "grid" => Binding::choice::<Grid>(info),
            "legato" => Binding::choice::<Legato>(info),
            "build" => Binding::choice::<Build>(info),
            "mic" => Binding::choice::<Mic>(info),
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
impl AudioDefinition for Pick {
    const DISPLAY: Option<
        fn(&komponist_device_adapter::Parameters, &mut komponist_device_sdk::display::Display),
    > = Some(view::paint);
    const SIGNAL_TAPS: &'static [komponist_device_sdk::signal_taps::Descriptor] =
        &[komponist_device_sdk::signal_taps::Descriptor::new(
            "performance",
            komponist_device_sdk::signal_taps::LIVE_VALUES,
            1,
            64,
        )];
    const ADDRESSED_NOTES: bool = true;

    fn note_names() -> &'static [komponist_device_sdk::NamedNote] {
        use komponist_device_sdk::{NamedNote, NoteKind};
        static NAMES: std::sync::OnceLock<[NamedNote; 5]> = std::sync::OnceLock::new();
        NAMES.get_or_init(|| {
            let names: [Text; 5] = [
                Lang::pick_articulation_choice_0,
                Lang::pick_articulation_choice_1,
                Lang::pick_articulation_choice_2,
                Lang::pick_articulation_choice_3,
                Lang::pick_articulation_choice_4,
            ];
            std::array::from_fn(|i| NamedNote {
                key: [12, 14, 16, 17, 19][i],
                kind: NoteKind::KeySwitch,
                name: names[i](Lang::En),
                german: Some(names[i](Lang::De)),
            })
        })
    }

    fn dsp() -> Box<dyn komponist_device_core::Dsp> {
        komponist_pick::dsp()
    }

    fn authored_panel() -> Option<Panel> {
        let mut panel = panel_for::<Self>();

        for (id, caption) in [
            ("point", Lang::pick_card_point as Text),
            ("articulation", Lang::pick_view_style),
            ("volume", Lang::pick_volume),
            ("capo", Lang::pick_card_capo),
            ("age", Lang::pick_card_age),
        ] {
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
        view::configure(&mut panel);
        for (page, (key, label)) in [
            ("playing", Lang::pick_playing as Text),
            ("strings", Lang::pick_strings),
            ("amp", Lang::pick_amp),
            ("body", Lang::pick_body),
        ]
        .into_iter()
        .enumerate()
        {
            let params = komponist_pick::group_params(key)
                .map(ParamId::new)
                .collect::<Vec<_>>();
            for (i, preset) in Self::SPEC.presets().iter().enumerate() {
                let full = Self::SPEC.preset_values(i).unwrap();
                let values = params
                    .iter()
                    .map(|id| {
                        let i = Self::SPEC.wire(id).unwrap() as usize;
                        (id.clone(), clap_plain(&Self::SPEC.params()[i], full[i]))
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
                page: (page == 0).then_some(0),
            });
        }
        Some(panel)
    }
}
type PickPlugin = Instrument<Pick>;
komponist_device_adapter::export_spec_with_presets!(Pick, PickPlugin);

#[cfg(test)]
#[allow(dead_code)]
#[path = "../../../layout_contract.rs"]
mod layout_contract;

#[test]
fn localized_panel() {
    use komponist_device_sdk::{NativeClapLayout, compile};
    let check = layout_contract::Instance::new::<PickPlugin>();
    let panel = PickPlugin::panel();
    for group in &panel.param_groups {
        assert!(!group.params.is_empty(), "empty Pick group {}", group.key);
    }
    // SAFETY: this live instance owns the panel being compiled.
    unsafe { compile::<PickPlugin>(check.0, &panel) }.unwrap();
    layout_contract::assert_localized_bindings::<PickPlugin>(49);
    komponist_device_adapter::assert_choice_bindings::<Pick>();
}
#[test]
fn the_live_neck_fits_the_canvas_contract() {
    use komponist_device_sdk::display::{Display, DisplayList};
    let params = komponist_device_adapter::Parameters::new(Pick::SPEC, Pick::choice);
    let mut display = Display::default();
    view::paint(&params, &mut display);
    let list = display.finish();
    let bytes = list.encode().unwrap();
    assert_eq!(DisplayList::decode(&bytes).unwrap(), list);
}
