//! Kessel as a bundled CLAP instrument: the device spec's parameters and pages, a tab pad bank
//! with the kit page as its overview (#577), one parameter group per part with the factory kits'
//! parts as group presets (#579), and the articulations that become step rows (#578).

use std::collections::BTreeMap;

use komponist_device_adapter::{Binding, DeviceDefinition, Instrument, panel_from_parts};
use komponist_device_core::Spec;
use komponist_device_sdk::{
    GroupPreset, Labels, Pad, PadBank, PadNote, PadPresentation, Panel, ParamGroup,
};
use komponist_i18n::Lang;
use komponist_model::params::layout::CellParam;
use komponist_model::params::{ParamId, ParamInfo};
use nice_plug::prelude::*;

struct Kessel;

macro_rules! stable_choice {
    ($name:ident { $($variant:ident => $id:literal, $text:literal);+ $(;)? }) => {
        #[derive(Clone, Copy, Enum, PartialEq)]
        enum $name {
            $(#[id = $id] #[name = $text] $variant),+
        }
    };
}

stable_choice!(Model {
    Acoustic => "acoustic", "Acoustic";
    Analog => "analog", "Analog";
});
stable_choice!(ResoHead {
    Closed => "closed", "Closed";
    Ported => "ported", "Ported";
    Off => "none", "None";
});
stable_choice!(Beater {
    Felt => "felt", "Felt";
    Wood => "wood", "Wood";
    Plastic => "plastic", "Plastic";
});
stable_choice!(Shell {
    Wood => "wood", "Wood";
    Brass => "brass", "Brass";
    Steel => "steel", "Steel";
});
stable_choice!(Perspective {
    Drummer => "drummer", "Drummer";
    Audience => "audience", "Audience";
});

impl DeviceDefinition for Kessel {
    const PUBLISH_FACTORY_PRESETS: bool = true;
    const SPEC: &'static Spec = &komponist_kessel::SPEC;
    const NAME: &'static str = komponist_kessel::NAME;
    const ID: &'static str = "org.klang-studio.komponist.kessel";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");
    const FEATURES: &'static [ClapFeature] = &[
        ClapFeature::Instrument,
        ClapFeature::Drum,
        ClapFeature::Stereo,
    ];

    fn choice(info: &'static ParamInfo) -> Option<Binding> {
        let id = info.id.as_str();
        Some(match id {
            _ if id.ends_with("_model") => Binding::choice::<Model>(info),
            "kick_reso_head" => Binding::choice::<ResoHead>(info),
            "kick_beater" => Binding::choice::<Beater>(info),
            "snare_shell" => Binding::choice::<Shell>(info),
            "kit_perspective" => Binding::choice::<Perspective>(info),
            _ => return None,
        })
    }
}

type KesselPlugin = Instrument<Kessel>;

fn labels(text: impl Fn(Lang) -> String) -> Labels {
    [Lang::En, Lang::De]
        .into_iter()
        .map(|lang| (lang.code().to_owned(), text(lang)))
        .collect()
}

/// The parts: group key, page, the id prefixes of its parameters.
const PARTS: &[(&str, usize, &[&str])] = &[
    ("kick", 1, &["kick_"]),
    ("snare", 2, &["snare_", "clap_"]),
    ("hats", 3, &["hats_"]),
    ("toms", 4, &["toms_", "tom1_", "tom2_", "tom3_"]),
    ("ride", 5, &["ride_"]),
    ("crash", 6, &["crash_"]),
    ("kit", 0, &["kit_"]),
];

/// The pad bank in tab order: kick; snare with rimshot, cross-stick and clap; hi-hat closed with
/// open and pedal; the toms (tom 1 the pad's note, toms 2 and 3 its articulations); ride with
/// its bell; crash. The default step rows: kick, snare, rimshot, closed, open, toms 1–3, ride,
/// crash.
fn pad_bank() -> PadBank {
    let page = |lang: Lang, page: usize| -> String {
        komponist_kessel::SPEC.layout_in(lang).pages[page]
            .name
            .clone()
    };
    let art = |note: u8, name: Labels, default_row: bool| PadNote {
        note,
        name,
        default_row,
    };
    let pad = |note: u8, page_index: usize, articulations: Vec<PadNote>| Pad {
        note,
        asset_slot: None,
        name: Some(labels(|l| page(l, page_index))),
        articulations,
    };
    let tom = |n: u8| labels(move |_| format!("Tom {n}"));
    PadBank {
        pads: vec![
            pad(36, 1, Vec::new()),
            pad(
                38,
                2,
                vec![
                    art(40, labels(|l| l.label_kessel_rimshot().into()), true),
                    art(37, labels(|l| l.label_kessel_cross_stick().into()), false),
                    art(39, labels(|l| l.label_kessel_clap().into()), false),
                ],
            ),
            Pad {
                note: 42,
                asset_slot: None,
                name: Some(labels(|l| page(l, 3))),
                articulations: vec![
                    art(46, labels(|l| l.default_name_hat_open().into()), true),
                    art(44, labels(|l| l.label_kessel_pedal().into()), false),
                ],
            },
            pad(48, 4, vec![art(45, tom(2), true), art(43, tom(3), true)]),
            pad(
                51,
                5,
                vec![art(53, labels(|l| l.label_kessel_bell().into()), false)],
            ),
            pad(49, 6, Vec::new()),
        ],
        presentation: PadPresentation::Tabs,
        overview: true,
        activity_tap: None,
        follow_param: None,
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

fn param_groups() -> (Vec<ParamGroup>, Vec<GroupPreset>) {
    let params = Kessel::SPEC.params();
    let in_part = |prefixes: &[&str], id: &str| prefixes.iter().any(|p| id.starts_with(p));
    let groups: Vec<ParamGroup> = PARTS
        .iter()
        .map(|(key, page, prefixes)| ParamGroup {
            key: (*key).to_owned(),
            name: labels(|l| Kessel::SPEC.layout_in(l).pages[*page].name.clone()),
            params: params
                .iter()
                .filter(|p| in_part(prefixes, p.id.as_str()))
                .map(|p| p.id.clone())
                .collect(),
            page: Some(*page),
        })
        .collect();
    // Factory parts: each factory kit's values of the group (concept §5.4).
    let mut presets = Vec::new();
    for group in &groups {
        for (index, kit) in Kessel::SPEC.presets().iter().enumerate() {
            let values = Kessel::SPEC.preset_values(index).expect("a kit");
            presets.push(GroupPreset {
                group: group.key.clone(),
                name: [("en".to_owned(), kit.name.to_owned())].into(),
                values: group
                    .params
                    .iter()
                    .map(|id| {
                        let wire = Kessel::SPEC.wire(id).expect("a parameter") as usize;
                        (id.clone(), clap_plain(&params[wire], values[wire]))
                    })
                    .collect(),
            });
        }
    }
    (groups, presets)
}

impl komponist_device_adapter::AudioDefinition for Kessel {
    fn authored_panel() -> Option<Panel> {
        let english = Self::SPEC.layout_in(Lang::En);
        let german = Self::SPEC.layout_in(Lang::De);
        let mut panel = panel_from_parts(
            |lang| Self::SPEC.layout_in(lang).clone(),
            Self::SPEC.params_in(Lang::En),
            Self::SPEC.params_in(Lang::De),
        );
        // The tom switch: its label and the toms' names.
        for (en, de) in english.pages.iter().zip(&german.pages) {
            for (en, de) in en.cells.iter().zip(&de.cells) {
                if let (
                    CellParam::Choice {
                        key,
                        label: en,
                        options: en_options,
                        ..
                    },
                    CellParam::Choice {
                        label: de,
                        options: de_options,
                        ..
                    },
                ) = (&en.param, &de.param)
                {
                    let pair = |en: &str, de: &str| -> Labels {
                        [("en".into(), en.into()), ("de".into(), de.into())].into()
                    };
                    let key = ParamId::new(*key);
                    panel.parameter_labels.insert(key.clone(), pair(en, de));
                    panel.choice_labels.insert(
                        key,
                        en_options
                            .iter()
                            .zip(de_options)
                            .map(|((_, en), (_, de))| pair(en, de))
                            .collect(),
                    );
                }
            }
        }
        // The full names (part and parameter) serve automation and the parameter list; the card
        // shows the short ones under the part's tab. A cell that follows the model switch binds
        // two parameters, which the SDK lets share one card label only, so those cells show the
        // full names (contract change request in the #580 report).
        let fixed: std::collections::BTreeSet<String> = english
            .pages
            .iter()
            .flat_map(|page| &page.cells)
            .filter_map(|cell| match &cell.param {
                CellParam::Id(id) => Some(vec![id.as_str().to_owned()]),
                CellParam::Template(t) => Some(
                    (1..=3)
                        .map(|n| {
                            t.replace(
                                &format!("{{{}}}", komponist_kessel::layout::TOM_VIEW),
                                &n.to_string(),
                            )
                        })
                        .collect(),
                ),
                _ => None,
            })
            .flatten()
            .collect();
        let mut card_labels = BTreeMap::new();
        for (en, de) in komponist_kessel::params::short_names(Lang::En)
            .into_iter()
            .zip(komponist_kessel::params::short_names(Lang::De))
            .filter(|(en, _)| fixed.contains(&en.0))
        {
            card_labels.insert(
                ParamId::new(en.0),
                [("en".to_owned(), en.1), ("de".to_owned(), de.1)].into(),
            );
        }
        let (param_groups, group_presets) = param_groups();
        Some(Panel {
            card_labels,
            pad_bank: Some(pad_bank()),
            param_groups,
            group_presets,
            ..panel
        })
    }

    fn dsp() -> Box<dyn komponist_device_core::Dsp> {
        komponist_kessel::dsp()
    }
}

komponist_device_adapter::export_spec_with_presets!(Kessel, KesselPlugin);

#[cfg(test)]
mod tests;

/// The shared CLAP test host of the bundled devices (#231).
#[cfg(test)]
#[allow(dead_code)]
#[path = "../../../layout_contract.rs"]
mod layout_contract;

#[cfg(test)]
#[allow(dead_code)]
#[path = "../../../midi_contract.rs"]
mod midi_contract;
