# CLAP device data

A device can show small arrays of its own state in the host's layout widgets, such as step
sequences of up to 256 values or a drawn wave, and take edits back. The
[layout reference](layout.md#device-data-and-action-menus) declares the arrays, the graphs that
show them and the action menus. The optional `org.klang-studio.komponist.device-data` extension
in the [C header](clap-device-data.h) carries the values and the edits. A layout that declares
`device_data` or an `action_menu` lists `device-data` in `required_capabilities`.

Use it for small arrays only. Every edit saves the whole device state twice, so a state of a few
kilobytes keeps strokes fast, and a sampler-sized state would not.

## Snapshot

`snapshot` writes a postcard-encoded `Snapshot` (see `komponist_plugin_api::device_data`): a
`u64` revision and one entry per declared array, in declaration order. Each entry holds an
`editable` flag and exactly the declared number of 16-bit values, each inside the declared range.
The device keeps every value, also those past a length parameter that currently shortens a
sequence. Change the revision with every value change: an edit, a state load, a preset, the
device's own editor. Return 0 when no snapshot is available or it does not fit `capacity`.

The host reads the snapshot only while a view shows the data and something may have changed it
since: after loading, a state restore, a preset load, an edit, a change of a parameter and the
plugin's CLAP `state.mark_dirty`. There is no polling, so call `mark_dirty` after every change you
make on your own. The host treats a snapshot whose shape or values do not match the declarations
as missing.

`editable` makes one array read-only for a while. A wave the device derives from a shape
parameter, for example, is drawable only while the shape is a custom one. The device supplies the
values it plays for every shape.

## Edits

`edit` receives a postcard-encoded `Request`: the revision the user saw and one `Edit`.

- `Write { array, offset, values }` replaces one contiguous range of one array. A drawn stroke,
  a command such as Reverse or Paste and an arrow key on a step are one write each. The host sends
  a stroke once, when it is released.
- `Action { id }` runs an action of one of the layout's action menus. The ID is the one the layout
  declares; the host never interprets it. An action may also set the device's own parameters,
  for example a template that sets a sequence's length. Have the host see the new values before
  the edit returns: report them as CLAP parameter output events, as an editor does, or apply them
  as a state load and ask the host to rescan the parameter values.

Answer `STALE` when the revision is not the current one, `INVALID` for a request outside the
declarations, `UNAVAILABLE` when the array is not editable now, `UNCHANGED` when nothing
changed, and `APPLIED` after a change.

## Undo and threading

The host runs each edit between two captures of the device state and records them as one undo
step, named after the stroke, the command or the action. A loaded preset counts as changed in
the same step. Undo and redo hand the device its whole state, as for every plugin edit. When the
second capture fails or equals the first, the host restores the first and reports an error.

Both callbacks run on the CLAP main thread and may run while audio is processing; the host
promises no pause. Validate the request, change your copy and hand the new values to your
processor through your own lock-free path. The host runs one edit per device at a time and
checks that the persistent parameter values it stores are the ones the processor uses.

## Live step positions

A `steps` graph can bind the `playheads` role of its `signal_taps` to a
[step-positions stream](signal-taps.md) to draw the step each sounding voice plays.

## Rust

Devices written with the [plugin SDK](../../crates/plugin-sdk/README.md) implement
`komponist_native_clap_sdk::device_data::DataSource` and register
`device_data::extension::<Plugin, Data>`. An action that sets the device's own parameters changes
them in the state object of the `OwnState` the edit receives and hands it back: the wrapper
applies it as a state load and the host rescans the values. Pixel (`builtin-devices/pixel`) is an
example; the test instrument `test-plugins/kp-test-data` is one in plain `clap-sys`.
