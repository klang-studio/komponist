//! The factory kits (concept §5.3). A kit is the parameters that differ from the defaults, by
//! model id; every kit sets every object's model. Names are English in every language.

use komponist_device_core::Preset;

/// The kits, in menu order.
pub fn presets() -> &'static [Preset] {
    static LIST: [Preset; 1] = [Preset::new(
        "Studio",
        &[
            ("kick_model", 0.0),
            ("snare_model", 0.0),
            ("toms_model", 0.0),
            ("hats_model", 0.0),
            ("ride_model", 0.0),
            ("crash_model", 0.0),
        ],
    )];
    &LIST
}
