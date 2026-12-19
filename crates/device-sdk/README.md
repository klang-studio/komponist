# Device SDK

This workspace contains a source-pinned [Rust SDK](device-sdk/) and a [stereo gain example](example/).
The example is an ordinary CLAP audio effect. It reports Gain and Mix through the standard CLAP
parameter extension and supplies a localized native panel through the [device-layout
extension](../../docs/device-extensions/README.md). A CLAP host can load the bundle as usual.
Komponist runs DSP in its plugin bridge and draws the validated panel in the app.

The internal [`device-adapter`](device-adapter/) package connects Komponist's own device
processors to the SDK. The sources for each shipped bundle are in its
[device directory](../bundled-devices/).

## Build and verify the example

Run these commands from the repository root, on the operating system and architecture where you
will use the bundle. Use the repository's Rust toolchain and the platform linker (GCC or Clang
on Linux, Xcode Command Line Tools on macOS, MSVC Build Tools on Windows). The standalone SDK
workspace builds the CLAP example independently of the app. It uses its own lockfile.

```sh
cd crates/device-sdk
cargo test --locked --workspace
cargo run --locked -p device-sdk-xtask -- bundle --release
cargo run --locked -p device-sdk-xtask -- validate target/bundled/device_sdk_example.clap
```

With the default Cargo target directory, the bundle is at
`crates/device-sdk/target/bundled/device_sdk_example.clap`. The app and the bundle must target
the same architecture. The bundle command accepts `--target TRIPLE` and `--out-dir DIRECTORY`
when you need to specify the build target or stage the output elsewhere.

| Build on | Target used by release checks | Bundle |
| --- | --- | --- |
| Linux | `x86_64-unknown-linux-gnu` | A `.clap` shared library |
| macOS with Apple Silicon | `aarch64-apple-darwin` | A `.clap` directory containing `Contents/MacOS/` and `Contents/Info.plist` |
| Windows | `x86_64-pc-windows-msvc` | A `.clap` DLL |

`validate` loads the generated bundle through a standalone CLAP host. Use it to check discovery,
the defaults and IDs reported by `clap.params`, their match to the layout, and English and German
labels. Build the plain CLAP variant
into a separate directory to exercise the standard parameter view:

```sh
cargo run --locked -p device-sdk-xtask -- bundle --release --no-default-features --out-dir target/bundled/plain
cargo run --locked -p device-sdk-xtask -- validate target/bundled/plain/device_sdk_example.clap --plain
```

### Install and rescan

Copy `device_sdk_example.clap` into a per-user CLAP folder. Copy the entire bundle directory on
macOS. The following destinations are scanned by komponist:

| Platform | Default per-user folder |
| --- | --- |
| Linux | `~/.clap/` |
| macOS | `~/Library/Audio/Plug-Ins/CLAP/` |
| Windows | `%LOCALAPPDATA%\Programs\Common\CLAP` |

You can choose a separate developer directory using **Settings → Plugins → + Folder**. Select
**Rescan** in the same tab and add **Native Gain Example** from the browser to a track.
Change Gain or Mix, save the project and reopen it to check that the value is restored. With the
native build, change the language between English and German in **Settings → Appearance → Language**
to see the localized panel.
Both builds have the CLAP ID `org.klang-studio.komponist.device-sdk-example`. Install one build
at a time when testing manually. Quit komponist, replace the installed bundle, then relaunch and
rescan. Reopen the project or insert a fresh instance to see the plain build's generic controls.
[App and plugin installation](../../docs/INSTALL.md).

The automated app check scans each bundle's parent directory recursively. Stage the two
variants in fresh sibling directories, each containing only its own bundle. Run these commands
from the repository root in Bash on Linux or macOS:

```sh
scratch="$(mktemp -d)"
sdk=crates/device-sdk/Cargo.toml
cargo run --locked --manifest-path "$sdk" -p device-sdk-xtask -- bundle --release --out-dir "$scratch/native"
cargo run --locked --manifest-path "$sdk" -p device-sdk-xtask -- bundle --release --no-default-features --out-dir "$scratch/plain"
KOMPONIST_SDK_EXAMPLE="$scratch/native/device_sdk_example.clap" \
  KOMPONIST_SDK_EXAMPLE_PLAIN="$scratch/plain/device_sdk_example.clap" \
  cargo test --locked -p komponist-app --test it sdk_example_uses_native_layout_and_falls_back
```

On Windows, run this in PowerShell from the repository root:

```powershell
$scratch = Join-Path ([IO.Path]::GetTempPath()) ([Guid]::NewGuid().ToString())
$native = Join-Path $scratch 'native'
$plain = Join-Path $scratch 'plain'
$sdk = 'crates/device-sdk/Cargo.toml'
cargo run --locked --manifest-path $sdk -p device-sdk-xtask -- bundle --release --out-dir $native
cargo run --locked --manifest-path $sdk -p device-sdk-xtask -- bundle --release --no-default-features --out-dir $plain
$env:KOMPONIST_SDK_EXAMPLE = Join-Path $native 'device_sdk_example.clap'
$env:KOMPONIST_SDK_EXAMPLE_PLAIN = Join-Path $plain 'device_sdk_example.clap'
cargo test --locked -p komponist-app --test it sdk_example_uses_native_layout_and_falls_back
```

## Add a panel to your device

Use the example as a starting point. The SDK's Rust API follows the komponist device core.
The published CLAP layout extensions are the compatibility contract for the compiled bundle.
Keep the device's `Cargo.lock` and pin the komponist source revision that supplies its SDK and
device core. For example, with a pinned checkout in a sibling directory named
`komponist-source`, the device can use these dependencies:

```toml
[dependencies]
komponist-device-core = { path = "../komponist-source/crates/bundled-devices/core" }
komponist-device-sdk = { path = "../komponist-source/crates/device-sdk/device-sdk" }
nice-plug = { git = "https://github.com/klang-studio/nice-plug", rev = "00823b4584ebeafbe5d5bd8106dce9158290349d", default-features = false }
```

Sampler instruments can advertise the optional [sampler UI extension](../../docs/device-extensions/sampler-ui.md) for host-side waveform, pad and slice preview workflows.

Keep the device's nice-plug dependency at the same Git revision as the SDK. The SDK lockfile
records that revision for the wrapper, core, derive macros, and logging crate. The wrapper
changes are maintained in the [nice-plug fork](https://github.com/klang-studio/nice-plug/tree/00823b4584ebeafbe5d5bd8106dce9158290349d).

Effects can additionally publish gain reduction and bounded detector data through the optional
[CLAP audio-meter extension](../../docs/device-extensions/audio-meter.md).

Define your device's audio processing, parameter declarations and defaults in nice-plug.
Implement `NativeClapLayout::panel()` to return a `Panel` with the same contents each time.
The `grid` uses the device core's `DeviceLayout` with fixed parameter bindings. Supply one
`PageLabels` entry per grid page in page order and use stable page keys. Declare `en` and `de`
for the English and German labels, and set the fallback in `default_locale`. Bind each cell
to its nice-plug author ID, such as `layout::knob(0, 0, "gain")`. `Panel::parameter_labels`
names a parameter in every view of the host; put a shorter text for the card alone into
`Panel::card_labels`. Where the parameters of a cell with variants have different card
labels, each binding carries its own.

In `ClapPlugin::clap_custom_extension`, return `extension::<Self>(id)` and export the CLAP
entry with `nice_export_clap!`. The SDK resolves the author strings through the live
wrapper's parameter mapping and validates the resulting metadata against the standard
CLAP parameter inventory.
[Example plugin](example/src/lib.rs), [bilingual panel](example/src/native.rs).

Keep the CLAP plugin ID and every shipped parameter's author ID stable. This includes nested
ID prefixes. Reordering declarations or translating labels keeps the IDs when the author
strings stay the same. Renaming an ID or changing the wrapper's ID mapping can break saved
automation. Keep page keys stable for layout compatibility. When you update the nice-plug pin,
compare the CLAP IDs reported by an independent host to those from your previous release. The
workspace's `validate` command is specific to Native Gain Example. Its scan code shows how to
check a bundle against your own expected plugin descriptor, parameter IDs and layout. Resolve ID
collisions before a first release.

When one parameter changes others, for example a slot that swaps two effects, tell the host about
every value your device changed. Call `ProcessContext::set_parameter` in `process` for each of
them. The wrapper sends the values to the host flagged so that it does not record them as
automation. komponist takes them as the device's new state, so the undo step of the edit restores
all of them.

Add [graphs and canvases](../../docs/device-extensions/layout.md) to the panel grid and supply
their localized names and descriptions in `Panel::graph_labels` and `Panel::canvases`.
For a canvas, implement `display::DisplaySource` on the instance data and register
`display::extension`. The example draws the current gain response. Run the example's bundle
scanner to verify the layout and display callback.

A `steps` or `sample_grid` graph shows a [device-data array](../../docs/device-extensions/layout.md#device-data-and-action-menus)
instead of parameters. Declare the arrays in `Panel::device_data.arrays` and bind a graph's
`values` role with `GraphBinding::data`. A key template such as `seq.{lane}` gives each option of
the selector `lane` its own array. A `CellParam::Actions` cell in a `WidgetKind::ActionMenu` half
cell lists device actions. Translate its entries in `Panel::device_data.action_labels` and its
name in `Panel::parameter_labels` under the menu key. The SDK declares `device-data` for you. Supply the
values and apply the edits by implementing `device_data::DataSource` on the instance data and
registering `device_data::extension` ([device data](../../docs/device-extensions/device-data.md)).

### Optional sidechain fallback

A device with a separate auxiliary audio port can call the SDK's
`sidechain_fallback_to_main::<AUX_CONFIG_ID>(id)` from `ClapPlugin::clap_custom_extension`.
The ID must match the standard CLAP audio ports configuration that exposes the auxiliary
input. The host can then feed the main signal to the auxiliary input whenever the sidechain
has no connected source. [Sidechain fallback](../../docs/device-extensions/sidechain-fallback.md)

### Choice controls

CLAP supplies values, ranges, defaults, steps and automation. The layout supplies placement
and labels. For a segment or dropdown, declare a nice-plug `EnumParam`. The patched wrapper
reports `CLAP_PARAM_IS_ENUM` and `CLAP_PARAM_IS_STEPPED` for typed enums with nonblank
standard CLAP value text for every choice. A plain stepped integer reports only the stepped
flag, so use a numeric control for it.

Bind the cell to the enum's author ID and add a matching entry in `Panel::choice_labels`.
A choice control supports 2–16 choices. Supply one label map per advertised integer value, in ascending
order from the CLAP minimum to its maximum. Each choice needs a label for `default_locale`. For example, for a `mode`
enum with CLAP values 0 and 1 and English and German labels:

```rust
use komponist_device_sdk::{Cell, Half, ParamId, WidgetKind, layout};

let mode_cell = Cell::half(0, 1, 2, Half::Top, WidgetKind::Dropdown, layout::param("mode"));
panel.grid.pages[0].cells.push(mode_cell);
panel.choice_labels.insert(
    ParamId::new("mode"),
    vec![
        [("en".into(), "Clean".into()), ("de".into(), "Klar".into())].into(),
        [("en".into(), "Warm".into()), ("de".into(), "Warm".into())].into(),
    ],
);
```

The SDK checks the full choice sequence against the live CLAP flags and range. Keep the
meaning of each released enum value stable for existing automation and state.

### Optional editor

Your plugin may also define a normal nice-plug editor. Enable nice-plug's `editor` feature and
implement the editor as usual. Its `clap.gui` extension remains independent of the layout.
Komponist uses the native panel for its device controls and can open your editor via the plugin
frame when the editor supports the platform's embedded API (X11, Cocoa or Win32). If opening
the editor fails, the app can show its parameter view. That view uses a valid layout when available
and standard CLAP parameters for the generic fallback. The example is headless, so it is useful for checking
the generated and generic views without an embedded editor.

## Presets

Presets use standard CLAP only: publish them with the preset-discovery factory and load them in
`clap.preset-load`. komponist labels a device with the preset it last loaded through that
extension. When your device loads a preset on its own (its editor, a program change), report it on
the main thread through the host side, `clap_host_preset_load.loaded`, with the location and load
key your provider declares, and mark the state dirty; report failures with `on_error`. If your
device starts in a factory preset, report it with `loaded` while the host activates it: komponist
shows it for a device that records no preset, without an undo step. Do not put
the preset name into your state for the host: komponist does not read it. See
[CLAP preset interoperability](../../docs/device-extensions/presets.md).

## Prepare release metadata

Use a clean Git checkout of the reviewed revision. Run the same release script as CI from
`crates/device-sdk` on the native build host. It uses Bash (Git Bash on Windows) and Python.
For example, on Linux x86-64:

```sh
xtask/check-bundle.sh x86_64-unknown-linux-gnu "$(git rev-parse HEAD)"
```

The script checks the revision and worktree before the build and again before generating
metadata. It builds and validates both variants, packages the native bundle with the license
files, and scans the extracted bundle. With the default Cargo target directory, the archive
and JSON metadata are in `target/device-sdk-dist/`.

The JSON records the discovered CLAP plugin ID and version, the platform target, the layout
extension ID, the source revision and license, and the archive name, size
in bytes and SHA-256. Keep the JSON beside the archive it describes.

[#59](https://github.com/klang-studio/komponist/issues/59) owns the community repository and
distribution. Its platform CI will build from reviewed source, publish artifact URLs and
digests in the signed index, and supply the metadata used by the app to verify the index with a
pinned key and check the downloaded archive hash before a managed install.
[#60](https://github.com/klang-studio/komponist/issues/60) owns the community workspace and
its `devices/<name>/` layout, SDK/core pin, maintainers, review and required platform checks.
Its contribution guide covers licensing, DE/EN, tests, demo presets, descriptions and screenshots. The SDK example can be
built and installed manually with the workflow above.

## Project file slots

Implement `assets::AssetProvider` and publish `assets::extension` from the plugin's
CLAP extension entry point. The provider can advertise file slots, offline preparation,
or both. The host resolves and persists the paths, and the plugin manages the runtime
files. The [asset contract](../../docs/device-extensions/device-assets.md) describes
the request lifecycle and payload limits.

## Named MIDI keys

Implement `AudioDefinition::note_names()` with a static slice of
`komponist_device_sdk::NamedNote` for the first input port, all channels.
Set `key` to a MIDI key (0–127), `name` to its standard CLAP label, and
`german` to an optional translation. Names are UTF-8, NUL-free, at most
255 bytes. Set `kind` to `NoteKind::Note` for a sounding key or
`NoteKind::KeySwitch` for a silent selector. This describes the mapping.
The instrument still receives the MIDI events and implements the switch.

The adapter publishes `clap.note-name` and the optional companion
`org.klang-studio.komponist.note-metadata`. Plain CLAP names are notes.
For each valid CLAP index, the host calls the companion table's only member
`uint32_t (*get)(const clap_plugin_t *, uint32_t index, uint8_t german[256])`
on the main thread. The zeroed output accepts a NUL-terminated translation.
Return 1 for a key switch, 0 for a note. Other values mean a note.
The index refers to the same snapshot as the standard name, including its
channel and port. Notify the host through CLAP note-name changed when either
part changes. MIDI clips use channel zero and prefer its specific name over
an all-channel name. Both are shown in the current UI language when available.
