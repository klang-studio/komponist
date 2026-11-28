//! Rendered-audio regression of the factory presets: every preset plays the kit's standard phrase
//! and its levels stay within tolerance of the committed reference (`testdata/`, see
//! `komponist_device_core::testing::features`).

use komponist_device_core::testing::features;
use komponist_hexa::{HexaProcessor, preset_patch, presets};
use komponist_processor::Processor;

use crate::common::RATE;

#[test]
fn preset_features_match_the_reference() {
    let actual = presets()
        .map(|info| {
            let mut p = HexaProcessor::new(preset_patch(info.index).unwrap());
            p.activate(RATE, 512).unwrap();
            (
                format!("{}/{}", info.category, info.name),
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
