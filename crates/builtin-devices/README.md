# Built-in devices

Each built-in instrument, audio effect and MIDI effect keeps its implementation, CLAP entry
and tests in one device directory. The `clap/` package produces the standalone bundle and
uses the shared adapter in the [Plugin SDK](../plugin-sdk/). See [Bundled devices](BUNDLED-DEVICES.md)
for the release inventory and tests.

The [device core](core/) defines the unstable Rust API for catalog metadata, parameters, layouts,
state, presets and processor adapters. [Hexa](hexa/) and the [shared sampler engine](sampler-shared/core/)
have separate DSP cores. [Surf](surf/) runs on [Volt](volt/)'s engine with its own oscillators.
The app reads the devices' CLAP descriptors and native layout metadata from the shipped bundles.

## Add a device

1. Add a crate here and declare its path in the root `Cargo.toml` under `[workspace.dependencies]`.
   Keep the DSP, parameter table, layout, state and factory presets with the device.
2. Define its `Spec` and `CatalogSpec`. Choose a stable CLAP ID for project files and stable
   parameter IDs for state and automation. Implement the processor; there are no state migrations
   below 1.0 (`AGENTS.md` rule 16).
3. Add the DE and EN catalog keys and wire the generated name accessor to `CatalogSpec::name_in`.
   Follow [I18N §8](../../docs/I18N.md#8-built-in-devices-and-default-names-4) for parameter and layout
   labels and preset names.
4. Add its CLAP package to the staged bundle inventory in `scripts/bundled-devices.py`. Check the
   order, role and category in the browser using a staged build.
5. Add a musically useful example to `showcase::bundled_demo()` and test it with `--demo`.
   Follow [AGENTS.md rule 15](../../AGENTS.md#rules-for-all-agents) for the mix and showcase tests.
6. Test the processor, parameter and layout contracts, preset/state round trips and realtime
   allocation behavior in the device crate (`src/tests.rs`). The dev-only test kit
   (`komponist_device_core::testing`, feature `testing`) has the signal helpers, the generic
   audio-effect contract, the wire-ID check (`assert_wire_ids`, one entry per hand-written wire-ID
   constant) and the preset regression: every factory preset renders a short phrase whose levels
   stay within tolerance of `testdata/preset-features.json`. After an intended sound change,
   regenerate that file with `KOMPONIST_UPDATE_PRESET_FEATURES=1 cargo test -p <crate>
   preset_features` and commit it. An effect's CLAP crate checks audio parity with the built-in DSP
   ([`effect_parity.rs`](effect_parity.rs)). Run the catalog and app tests as well as
   `scripts/check.sh`. Build the CLAP and VST3 test fixtures with `scripts/build-test-plugins.sh`
   before the workspace check.
