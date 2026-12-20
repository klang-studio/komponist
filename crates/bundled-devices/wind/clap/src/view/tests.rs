use super::*;
use komponist_device_adapter::DeviceDefinition;
use komponist_device_sdk::NativeClapLayout;
use komponist_model::params::layout::CellParam;
use komponist_wind::SPEC;
use std::collections::BTreeSet;

fn list(model: usize, alternate: bool) -> DisplayList {
    let params = Parameters::new(&SPEC, crate::Wind::choice);
    let mut display = Display::default();
    draw(
        &params,
        |id| match id {
            "model" => model as f32,
            "ww_exciter" if alternate => 2.,
            "mute" if alternate => 1.,
            "source" => 2.,
            _ => params.plain_value_by_id(id).unwrap() as f32,
        },
        &mut display,
    );
    display.finish()
}

#[test]
fn the_drawings_fit_for_all_factory_geometries() {
    let params = Parameters::new(&SPEC, crate::Wind::choice);
    for (index, preset) in SPEC.presets().iter().enumerate() {
        let values = SPEC.preset_values(index).unwrap();
        let mut display = Display::default();
        draw(
            &params,
            |id| {
                let i = SPEC
                    .wire(&komponist_model::params::ParamId::new(id))
                    .unwrap();
                values[i as usize] as f32
            },
            &mut display,
        );
        assert!(display.finish().encode().is_some(), "{}", preset.name);
    }
}
#[test]
fn the_two_drawings_fit_the_contract_and_use_declared_labels() {
    let panel = crate::WindPlugin::panel();
    for model in 0..2 {
        for alternate in [false, true] {
            let l = list(model, alternate);
            let bytes = l.encode().expect("within canvas limits");
            assert_eq!(DisplayList::decode(&bytes).unwrap(), l);
            for frame in &l.frames {
                let canvas = panel
                    .canvases
                    .values()
                    .find(|c| c.key == frame.key)
                    .unwrap();
                for shape in frame.walk() {
                    if let Shape::Text {
                        text: Text::Label(label),
                        ..
                    }
                    | Shape::Target { label, .. } = shape
                    {
                        assert!(canvas.labels.contains_key(label), "{label}");
                    }
                }
            }
        }
        assert_ne!(list(model, true), list(model, false));
    }
}
#[test]
fn every_parameter_has_a_control_including_the_model_segment_and_slider_rows() {
    let mut shown: BTreeSet<_> = SPEC
        .layout()
        .pages
        .iter()
        .flat_map(|p| &p.cells)
        .filter_map(|c| match &c.param {
            CellParam::Id(id) => Some(id.clone()),
            _ => None,
        })
        .collect();
    let panel = crate::WindPlugin::panel();
    for l in panel.slider_lists.values() {
        for section in l.sections.iter().flatten() {
            shown.extend(section.rows.iter().map(|r| r.param.clone()));
        }
    }
    let params = Parameters::new(&SPEC, crate::Wind::choice);
    for f in &list(0, false).frames {
        for s in f.walk() {
            if let Shape::Target { action, .. } = s {
                for id in action.parameter_ids() {
                    shown.insert(
                        SPEC.params()
                            .iter()
                            .find(|p| params.wire_id(p.id.as_str()) == Some(id))
                            .unwrap()
                            .id
                            .clone(),
                    );
                }
            }
        }
    }
    assert_eq!(shown.len(), SPEC.params().len());
}
