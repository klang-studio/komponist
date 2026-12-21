//! Parameters, wire ids, texts, layout, catalog and the factory presets' contract and features.

use komponist_device_core::InternalProcessor;
use komponist_device_core::testing::{Effect, assert_wire_ids, features};
use komponist_i18n::Lang;
use komponist_model::params::ParamContext;
use komponist_model::params::layout::{CellParam, validate};
use komponist_processor::Processor;

use super::*;
use crate::params::{COUNT, KEYS, id, lane, lane_base, lane_key, params};
use crate::presets::{CATEGORIES, LIST, preset_data};
use crate::{NAME, SEQ_VIEW};

#[test]
fn the_parameter_table_follows_the_wire_ids_and_the_proposal() {
    let list = params(Lang::De);
    assert_eq!(list.len(), COUNT);
    for (i, info) in list.iter().enumerate() {
        assert_eq!(info.id.as_str(), KEYS[i], "wire id {i}");
    }
    // 17 sound settings, six lanes of eight, three amounts and three modes, 22 play settings.
    assert_eq!(COUNT, 17 + 6 * 8 + 6 + 22);
    let get = |k: &str| list.iter().find(|p| p.id.as_str() == k).unwrap();
    assert_eq!(get("shape").default, 0.0);
    assert_eq!(get("pulse_width").default, 2.0, "50 %");
    assert_eq!(get("smooth").default, 1.0, "Smooth on (Q7)");
    assert_eq!(get("voice_mode").default, 0.0, "Poly (Q5)");
    assert_eq!(get("voices").default, 8.0);
    assert_eq!(get("vol_on").default, 1.0);
    assert_eq!(get("arp_on").default, 0.0);
    assert_eq!(get("vol_len").default, 1.0, "Init's single 15");
    assert_eq!(get("pitch_len").default, 16.0);
    assert_eq!(get("pitch_rate").default, 60.0);
    assert_eq!(get("pitch_rate").range(), (1.0, 240.0));
    assert_eq!(get("vol_loop_start").range(), (0.0, 64.0));
    assert_eq!(get("pitch_amount").range(), (0.0, 2.0));
    assert_eq!(get("vol_amount").range(), (0.0, 1.0));
    assert_eq!(get("attack").default, crate::params::OFF_S);
    assert_eq!(get("release").default, 0.005);
    assert_eq!(get("volume").default, -14.0);
    assert_eq!(get("bits").range(), (2.0, 16.0));
    assert_eq!(get("duo").range(), (0.0, 50.0));
}

#[test]
fn the_wire_ids_and_the_lane_offsets_match_the_parameter_table() {
    let wires: Vec<(&str, usize)> = KEYS.iter().copied().zip(0..).collect();
    assert_wire_ids(&SPEC, &wires);
    let named = [
        ("shape", id::SHAPE),
        ("volume", id::VOLUME),
        ("vol_on", id::VOL_ON),
        ("arp_rate", id::ARP_RATE),
        ("pw_div", id::PW_DIV),
        ("vol_amount", id::VOL_AMOUNT),
        ("fine_mode", id::FINE_MODE),
        ("voice_mode", id::VOICE_MODE),
        ("chip_arp_rate", id::CHIP_ARP_RATE),
        ("vib_fade", id::VIB_FADE),
    ];
    assert_wire_ids(&SPEC, &named);
    let offsets: Vec<(String, usize)> = Lane::ALL
        .into_iter()
        .flat_map(|l| (0..lane::COUNT).map(move |o| (lane_key(l, o), lane_base(l.index()) + o)))
        .collect();
    let offsets: Vec<(&str, usize)> = offsets.iter().map(|(k, w)| (k.as_str(), *w)).collect();
    assert_wire_ids(&SPEC, &offsets);
}

#[test]
fn texts_read_like_the_mockups() {
    let text = |lang: Lang, k: &str, v: f64| {
        SPEC.params_in(lang)
            .iter()
            .find(|p| p.id.as_str() == k)
            .unwrap()
            .format(v)
    };
    assert_eq!(text(Lang::De, "vol_loop_start", 0.0), "keine");
    assert_eq!(text(Lang::En, "vol_loop_start", 0.0), "none");
    assert_eq!(text(Lang::De, "vol_release", 5.0), "5");
    assert_eq!(text(Lang::De, "pitch_rate", 60.0), "60 Hz");
    assert_eq!(text(Lang::De, "pulse_width", 0.0), "12.5 %");
    assert_eq!(text(Lang::En, "pulse_width", 0.0), "12.5%");
    assert_eq!(text(Lang::De, "octave", -1.0), "\u{2212}1 Okt.");
    assert_eq!(text(Lang::De, "semitone", 7.0), "7 st");
    assert_eq!(text(Lang::De, "fine", -12.0), "\u{2212}12 ct");
    assert_eq!(text(Lang::De, "glide", crate::params::OFF_S), "aus");
    assert_eq!(text(Lang::De, "attack", crate::params::OFF_S), "0 ms");
    assert_eq!(text(Lang::De, "release", 0.005), "5.0 ms");
    assert_eq!(text(Lang::De, "chip_arp_rate", 30.0), "30 Hz");
    assert_eq!(text(Lang::De, "vib_rate", 6.0), "6.0 Hz");
    assert_eq!(text(Lang::De, "shape", 3.0), "Rauschen");
    assert_eq!(text(Lang::En, "chip", 3.0), "Home Computer");
    assert_eq!(text(Lang::De, "pitch_mode", 1.0), "Summiert");
    assert_eq!(text(Lang::En, "voice_mode", 2.0), "Chip Arp");
    assert_eq!(text(Lang::De, "vol_div", 4.0), "1/16");
}

#[test]
fn the_layout_validates_for_every_sequence_and_shows_every_parameter() {
    let known = |p: &ParamId| SPEC.wire(p).is_some();
    let mut shown = std::collections::BTreeSet::new();
    for lang in Lang::ALL {
        for lane in Lane::ALL {
            let context = ParamContext::new().with(SEQ_VIEW, lane.key());
            let errors = validate(SPEC.layout_in(lang), &context, &known);
            assert!(errors.is_empty(), "{lane:?}: {errors:?}");
            for cell in SPEC.layout_in(lang).pages.iter().flat_map(|p| &p.cells) {
                if let Ok(Some(id)) = cell.resolved(&context) {
                    shown.insert(id.as_str().to_owned());
                }
                if let CellParam::Graph(binding) = &cell.param {
                    for (slot, _) in &binding.bind {
                        if let Ok(Some(id)) = binding.resolved(slot, &context) {
                            shown.insert(id.as_str().to_owned());
                        }
                    }
                }
            }
        }
    }
    // The note values show in place of their rates while synced (the CLAP panel's alternates).
    for info in SPEC.params() {
        assert!(
            shown.contains(info.id.as_str()) || info.id.as_str().ends_with("_div"),
            "{} is not on a page",
            info.id
        );
    }
    let pages: Vec<(&str, u8)> = SPEC
        .layout()
        .pages
        .iter()
        .map(|p| (p.name.as_str(), p.cols))
        .collect();
    assert_eq!(pages, [("Klang", 10), ("Sequenzen", 10), ("Spiel", 8)]);
    let english: Vec<&str> = SPEC
        .layout_in(Lang::En)
        .pages
        .iter()
        .map(|p| p.name.as_str())
        .collect();
    assert_eq!(english, ["Sound", "Sequences", "Play"]);
}

#[test]
fn pixel_is_an_instrument_in_the_catalog() {
    let catalog = &SPEC.catalog;
    assert_eq!(catalog.name, NAME);
    assert_eq!(catalog.name, "Pixel");
    assert_eq!(catalog.id, "pixel");
    assert_eq!(catalog.role, komponist_model::DeviceRole::Instrument);
    assert!(catalog.features.contains(&"instrument"));
    assert_eq!((catalog.name_in)(Lang::En), "Pixel");
    assert!(
        catalog
            .description_in
            .is_some_and(|d| !d(Lang::En).is_empty())
    );
}

#[test]
fn the_factory_presets_are_valid_and_init_is_the_default() {
    Effect::new(&SPEC, crate::dsp).assert_presets_valid_and_play();
    let presets = SPEC.presets();
    assert_eq!(presets.len(), LIST.len());
    assert!(presets.len() >= 25, "about 25 factory presets");
    assert_eq!(presets[0].name, "Init");
    assert_eq!(SPEC.preset_values(0).unwrap(), SPEC.defaults());
    assert_eq!(preset_data(0).unwrap(), Data::default());
    for (preset, pixel) in presets.iter().zip(&LIST) {
        assert_eq!(preset.name, pixel.name);
        assert_eq!(preset.category, Some(pixel.category));
        assert!(CATEGORIES.contains(&pixel.category), "{}", pixel.name);
        // Every category has a catalog text.
        for lang in Lang::ALL {
            assert_ne!(
                komponist_device_core::category_text(lang, pixel.category),
                "",
                "{}",
                pixel.category
            );
        }
        // Each lane's length covers the steps the preset gives it.
        let values = SPEC
            .preset_values(presets.iter().position(|p| p.name == preset.name).unwrap())
            .unwrap();
        for lane in Lane::ALL {
            let steps = pixel.seq[lane.index()].len();
            let len = values[lane_base(lane.index()) + lane::LEN];
            let on = values[lane_base(lane.index()) + lane::ON] >= 0.5;
            if on && steps > 0 {
                assert!(
                    len as usize >= steps,
                    "{}: {lane:?} plays {len} of {steps}",
                    pixel.name
                );
            }
        }
    }
    for category in CATEGORIES {
        assert!(
            LIST.iter().any(|p| p.category == category),
            "{category} is empty"
        );
    }
    assert_eq!(
        komponist_device_core::category_text(Lang::En, "Schlagzeug"),
        "Drums"
    );
}

#[test]
fn preset_features_match_the_reference() {
    let actual = LIST
        .iter()
        .enumerate()
        .map(|(i, preset)| {
            let values = SPEC.preset_values(i).unwrap();
            let dsp = Box::new(Pixel::with_data(preset_data(i).unwrap()));
            let mut p = InternalProcessor::from_dsp(&SPEC, &values, dsp);
            p.activate(RATE, 512).unwrap();
            (
                preset.name.to_owned(),
                features::instrument_features(&mut p, RATE),
            )
        })
        .collect();
    features::check(
        env!("CARGO_PKG_NAME"),
        &features::reference(env!("CARGO_MANIFEST_DIR")),
        actual,
    );
}
