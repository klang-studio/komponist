# Device layout reference

The [device layout extension](README.md) supports up to fourteen columns. Number
cells may occupy one or two columns. Set a page's optional `dividers` to the
zero-based indices of the columns followed by a visual separator. A page may also
declare localized `headings` with a zero-based `col` and `row` and a span in
`cols`. Each heading occupies an empty top half of its row and is exposed as a
read-only accessibility label. A graph occupies
whole cells, spans up to three rows, and cannot overlap another cell. Its
localized `name` is its title and accessible name. Its localized `description`
is announced through accessibility APIs. Both include the default locale.
Set `hide_title` to `true` to omit the painted title while retaining the accessible name.
A graph can list up to two CLAP parameter IDs in `title_params`; the host appends the
current value text of each to the painted title, separated by ` · ` („Welle · Puls“).
A `mini_fader` is a parameter control one column wide that spans one to three
full rows.

The layout also supports [canvas cells](device-display.md) for imperative drawing. Each
canvas declares `key`, `name`, and `description` in its `canvas` object. Set
`show_title` to draw the localized `name` inside the canvas. With `device-canvas` in
`required_capabilities` a canvas can also declare a `view_box` (`[width, height]`, the units its
display list draws in), `labels` (an object of up to 64 keys, each with localized labels, for the
texts and target names of its display list) and `live` (a `tap` of kind 7 and the names of its
one to sixteen `channels`, in frame order). A canvas with an FM diagram or a horizontal viewport
has none of these. [canvas-example.json](canvas-example.json) shows a full instrument page.

Graph slots bind directly to numeric CLAP parameter IDs. Omit a slot to draw it
with the host configuration's default value and without editing. The host
checks each bound ID against the live parameter inventory, applying the same
availability and range rules as for controls.

| Kind | Slot names |
| --- | --- |
| `envelope` | `attack`, `decay`, `sustain`, `release`, `curve` |
| `eq` | `b1_on`, `b1_freq`, `b1_gain`, `b1_q`, `b1_type`, and the same slots for every band. Set `bands` to 1–8. |
| `filter` | `cutoff`, `resonance`, `type`, `slope`, and optionally `spectrum_enabled` |
| `transfer` or `compressor` | `threshold`, `ratio`, `knee` |
| `waveform` | `start` and `end` in milliseconds |
| `xy` | `x` and `y`, both required |
| `lfo` | `x1`, `y1` and the same pair for every point. Set `points` to 2–16. |
| `gr_history` | No parameter slots |
| `lfo_shape` | `shape`, and optionally `delay` and `fade` |
| `steps` | `on`, `len`, `loop_start`, `loop_end`, `release`, `mode`. The values come from a [device-data array](#device-data-and-action-menus). |
| `sample_grid` | No parameter slots. The values come from a device-data array. |
| `quantize` | `bits`, `rate` |

A `filter` graph draws the response of a state-variable filter. Its `cutoff`
slot is in Hz. `resonance` runs from 0 to 1 and maps exponentially onto Q 0.707
to 25. `type` takes 0 for off, 1 low-pass, 2 band-pass, 3 high-pass and 4 notch.
Off draws a flat line with the curve and handle dimmed. `slope` takes 0 for
12 dB per octave and 1 for 24 dB per octave, which adds a Butterworth stage
before the resonant one. Bind parameters whose values follow these numbers.
An unbound `type` draws a low-pass, an unbound `slope` 12 dB.

The [schema](schema.json) describes the structure and the
[example](example.json) uses the layout from an independent C fixture.

## Parameter names and card labels

A control's `labels` are its parameter's localized name: on a cell with a
`param_id`, on each entry of its `variants`, `value_variants` or
`band_controls`, and on a parameter alternate. The host names the parameter
with them in every view, not only on the card: the inspector's parameter
section and the status line, automation lanes with their parameter chooser and
its search, track macro mappings and undo entries („Filter Resonanz ändern“).
Where no control binds the parameter with `labels`, a `param_grid` uses its
localized accessible cell name and a `param_list` joins its localized, numbered
row name and column title with ` · `. The host composes these names from existing
layout metadata. Where there is no layout name, these views use the CLAP
parameter name.

A control cell may add `card_labels`, a shorter localized text that only the
card shows instead of the name, where the card names the rest around the
control: „Resonanz“ under a filter curve for „Filter Resonanz“, „Attack“ under
an envelope dropdown that shows „Mod 3“ for „Attack Mod 3“. The text applies
under every option of the followed selection and every value of
`value_variants`. A binding in `variants` or `value_variants` may add its own
`card_labels`, which the card shows while that binding is in use, before the
cell's: „Größe“ for „Bassdrum Größe“ while the kick is acoustic, „Klick“ for
„Bassdrum Klick“ while it is analog. Band controls and parameter alternates
have no card labels of their own; an alternate that replaces the control shows
its own name. A cell without a parameter binding cannot have card labels.

The control's accessible name is the text the card shows, so speech output,
voice control and the visible label agree. When it differs from the parameter's
name, the host adds the name as the accessible description of the control and
of each option of a segment, which a screen reader announces after the
control: „Attack, Schieberegler, 5.0 ms, Attack Mod 3“. Choose card labels that are unique among the controls shown
together on a page, and name what they leave out on the same page, in a
selector, a graph title or a heading.

## Cell selections and synth graphs

A panel can list `cell-selections` in `required_capabilities` to add
page-local segmented selectors. A `selector` cell declares its selection
key, localized `labels` and two to four localized `options`. It occupies
a half cell and changes only the editor selection. The first option is
selected initially.

Another cell on the same page can set `follows` to the selector's key.
For a parameter control, `variants` replaces the fixed CLAP parameter
binding. List one object per option, each with `param_id` and any
localized `labels` or enum `choices`. An entry may be `null` where the
control has no parameter under that option; the host then shows the control
in place, dimmed and without a value. At least one entry is an object. An envelope, LFO shape, wavetable, steps or sample grid
graph instead declares `graph.variants`, which supplies the same slot
names with potentially different numeric IDs and an optional `name` per
option. The regular
`graph.slots` apply to every option and must be distinct from the variant
slots.

Add both `panel-selections` and `cell-selections` to use up to sixteen
options. Set `selector.shared` to `true` on each page that shares the
selection. Selectors with the same shared key must have the same number
and order of options. Each following cell still declares its selector on
its own page. Shared and page-local selections use independent state.

A `dropdown_selector` cell is a selector drawn as a dropdown, two or more
columns wide in a half cell. Its `selector.option_headings` can list
headings in the open list, each an object with `before`, the zero-based
option the heading stands above, and localized `labels`, in ascending
order. Only a dropdown selector has headings.

With `option-variants` in `required_capabilities`, `selector.option_variants` lets a selector's
option texts follow a stepped parameter, such as the parts of a model („Hammer, Stab“ for one,
„Hammer, Saiten“ for the other). It names the parameter's `param_id` and lists `variants`: one
list of option labels per CLAP plain value from the parameter's minimum, each as long as
`options`. Values past the list show `options`. The selection itself keeps its index.

A `slider_list` cell, with `slider-lists` in `required_capabilities`, shows labelled horizontal
sliders in sections, two or more columns wide and one to three full rows high. Its
`slider_list.sections` holds one list of one to four sections per option of the selector the cell
`follows` (the cell needs `cell-selections` for that), or exactly one list without `follows`.
Instead of following, the cell may carry its own `selector` (`key`, `labels`, `options` and
`option_variants`, no headings and no link); the host draws its options as tabs above
the sections, and canvas targets and conditions name it like any selector of the page.
Six options form two rows of three tabs. Other fixed sets use two columns.

With the additional `slider-tab-sets` capability a list with its own selector may declare
`slider_list.tab_sets`. Its `param_id` identifies a stepped parameter with unit increments.
Each entry of `variants` lists the visible zero-based option indices for one step, starting at
the minimum. Supply 2–16 lists in step order, each containing at least two strictly increasing
indices. Together they must cover every option. For example, `[[0,1,4],[2,3,4]]` keeps the
last tab available in both modes. Tab sets with three, five or six visible options use three
columns. The host checks the available height separately for each set. Keyboard navigation
skips hidden options. If the selection disappears, the first visible option becomes selected.
Canvas actions and conditions use the original indices throughout. Navigation is local UI state.


A section can specify a `part` key from `param_groups`. The first visible section with a key
sets the header menu for that page. Otherwise the page's ordinary part menu applies.
Each section has optional localized `labels` for its header and one to twelve `rows`. A row names
a continuous or stepped parameter by `param_id`, optional localized `labels` for its full name, optional
`card_labels` for the text shown on the card, and an optional
`shown_when` range of another parameter (`param_id`, `min`, `max` as CLAP plain values) outside
which the row hides and the rows below it move up. To make a section follow a stepped model
parameter as well as its part selector, put the model-specific rows in that section and set each
row's `shown_when.min` and `shown_when.max` to the corresponding model value. `min_rows` (1–12, default 1) divides a section
into at least that many rows, so a short section keeps the spacing of a long one. Every option
must fit the cell: the host divides the height left under the tabs (19-point tabs
with 2-point gutters) evenly among the option's sections, and each section needs its 24-point
header, if it has labels, and 20 points per row for the rows that can show at once (rows whose
`shown_when` ranges on one parameter do not overlap count once). The host rejects a layout whose
list does not fit. Each slider
edits its parameter like a knob: a drag or click is one undo step, the arrow keys step it.

With `panel-selections`, `selector.linked` can name the key of another
selector of the panel, on any page, with no more options than this one.
Its options are this selector's first options, in order: picking one of
them here picks it there, and picking an option there picks it here. An
envelope dropdown with six operator envelopes and eight modulation
envelopes links to the operator selector this way.

The same capabilities allow a `column_selector` overlay. Give it one option
per column, omit `half`, and list it first on the page. It can span one to
three rows behind the normal controls. Clicking a column, including the
area covered by one of its controls, selects that option. Each option is
also an accessible button.

A graph can set `half` to `top` to occupy only the top half of its last
row. Each preceding row in its span remains full. A `filter_va` graph
shows a synth's VA filter response, with `cutoff`, `resonance` and
`type` slots. An `lfo_shape` graph displays one period using `shape`.
A `wavetable` graph draws the table stack and edits its `position`
using `table` and `position` slots. Its two selection variants address
oscillators A and B in that order. The filter and wavetable can also bind
`mod1_src` through `mod4_amt`, `lfo1_uni` and `lfo2_uni` to show
their modulation range. A filter can also bind `at_cut` for aftertouch.

A `signal` graph displays the oscillator mix over two periods of oscillator A.
It uses `wave_a` and `wave_b` (sine, triangle, saw, square at indices 0–3),
`pw_a` and `pw_b` (pulse widths), `b_oct` and `b_fine` (oscillator B pitch
offsets in octaves and cents), and `mix` and `sub` (balance and sub level).
The graph is read-only.

## Device data and action menus

List `device-data` in `required_capabilities` to show small arrays of device
state in graphs and to run device actions from action menus. The capability is
required whenever the document declares `device_data` or an `action_menu` cell
and is rejected without either. The values and the edits travel through the
device-data extension; the layout only declares them. The
[device-data example](device-data-example.json) uses every field below.

The top-level `device_data` array declares one to sixteen arrays. Their order is
the order of the extension's snapshot. Each declaration contains:

- `key`, unique, matching `[a-z][a-z0-9._-]{0,31}`, such as `seq.vol`;
- `len`, the stored length from 1 to 256. All lengths together may not exceed
  1024. The device always reports `len` values, also past a shorter current length;
- `min`, `max` and `default`, 16-bit integers with `min < max` and the default
  inside the range;
- an optional `style` for a step graph: `stack` (blocks from the minimum up to
  the value), `bipolar` (blocks from zero), `value` (one block with its number)
  or `rows` (one row per value). A `rows` array lists one localized label per
  value from `min` to `max` in `rows`, at most sixteen;
- an optional `format`, `number` or `note` (a MIDI note name);
- optional `modes`, two to eight display ranges inside the array's range, each
  with `min`, `max` and an optional `format`. The graph's `mode` slot picks one
  by its plain value, so a bound `mode` parameter must be stepped from 0 with one
  step per mode.

A `steps` or `sample_grid` graph binds the array it shows through its `data`
object, which maps the role `values` to an array key. A graph that follows a
selector can instead give every variant its own `data`, next to its `slots`; a
variant then needs slots or data, and all variants use the same roles. A `steps`
graph can bind the `playheads` role of `signal_taps` to a stream of the current
step of each sounding voice.

An `action_menu` cell is a two-column half cell that runs a device action
instead of setting a parameter. It declares a `key` unique on its page,
localized `labels` for its name and `actions`, a list of lists of entries. Each
entry has a numeric `id` and localized `labels`. Without `follows` the menu has
exactly one list. With `follows` it has one list per option of that selector,
in option order, and shows the list of the selected option. Each list holds one
to 32 entries, and every `id` is unique in the document. The host never
interprets an ID. It sends it back to the device and records the change as one
undo step ([device data](device-data.md)). A `steps` or `sample_grid` graph can set `actions` to the key of
an action menu on the same page that follows the same selector. The graph then
offers the menu's current list in its context menu.

```json
{"widget": "action_menu", "col": 8, "row": 2, "cols": 2, "rows": 1, "half": "bottom",
 "key": "template", "follows": "lane", "labels": {"en": "Template", "de": "Vorlage"},
 "actions": [[{"id": 1, "labels": {"en": "Pluck", "de": "Zupfen"}}],
             [{"id": 20, "labels": {"en": "Major", "de": "Dur"}}]]}
```

## Parameter lists and value tables

List `param-lists` in `required_capabilities` to show rows of parameters, such
as the routes of a modulation matrix. A parameter list needs `value-tables` as
well. The [schema](schema.json) describes both objects.

`value-tables` adds two top-level objects. `value_tables` maps up to eight keys
(`[a-z][a-z0-9._-]{0,31}`) to shared lists of enum values.
`parameter_value_tables` maps decimal CLAP parameter IDs to one of these keys.
Declare a table once and use it for every parameter with these values. A matrix
with 32 target parameters then carries its 182 targets once. Every table must be
used by at least one parameter. Each parameter that uses a table must be an
`ENUM` and `STEPPED` CLAP parameter from 0 with one step per entry, without a
`parameter_display`, and a cell of the panel must bind it. The host names the parameter's values after the table's
full texts, for example in automation lanes and the parameter inspector.

A table contains:

- `entries`, two to 256, one for each CLAP plain value from 0. An entry has its
  full localized `labels` for a closed field and for screen readers
  („Op 2 · Level“), optional shorter `menu_labels` for its submenu („Level“), an
  optional `group` and an optional `unit` index;
- optional `groups`, up to 64 submenus. Each group has localized `labels`, an
  optional `parent` that is an earlier group, and an optional localized
  `prefix`. Groups nest at most three levels deep. A group holds at least one
  entry, and all of its entries, including those of its subgroups, follow each
  other. The group's row then appears in its parent's menu where its first entry
  is;
- optional `units`, up to sixteen, each with a positive `max` and a display
  `unit` (the units of [physical parameter display](#physical-parameter-display)).
  A depth towards an entry with a unit covers ± `max` in that unit.

An entry with `menu_labels` may leave out its `labels` if one of its groups has
a `prefix`. The host then builds the full text from the prefix of the innermost
such group followed by the menu text, in each language either one has („Op 2 · “
and „Level“). Leave out a text in a locale only when the host's lookup without
it finds the same text: the host falls back from a regional locale (`en-US`) to
its primary language (`en`) and then to the default locale.

A `param_list` cell spans three rows and four to fourteen columns and has no
`half`. Its `param_list` object contains:

- localized `labels`, the list title;
- localized `row_labels`, the name of a row, with `{n}` for its 1-based number
  („Route {n}“);
- an optional localized `row_text`, what a screen reader announces about a
  filled row after its name. `{0}` and the following placeholders stand for the
  columns' value texts. The host leaves out a `[…]` part while a `choice`
  column in it is at its lowest value: `{0}[ via {1}] → {2}, {3}` reads
  „Velocity → Op 2 · Level, +45 %“ without a via source. A part with only
  `bipolar` columns always shows. Each part holds a placeholder, and parts do not
  nest. Without `row_text` the host joins the value texts with ` · `;
- `visible_rows`, one to eight rows shown at a time. With more rows, the header
  has a switch between pages of rows (1–8, 9–16 …), at most four pages;
- `columns`, one to six, each with a `kind`, localized `labels` (the column
  title) and a `weight` of 1–32, its share of the row width. The first column is
  a `choice`;
- `rows`, one to 32 and at most four times `visible_rows`, each listing one
  CLAP parameter ID per column. An ID appears once in the list.

A `choice` column shows a dropdown over the parameter's value table, with its
groups as nested submenus. Its parameters must use value tables. A `bipolar`
column shows a bar from the center of a continuous parameter with a range
symmetric around zero, either its CLAP range or its parameter display. Its
optional `unit_from` names a choice column: the host shows the value in the
unit of that column's current entry („+2.00 st“ towards a pitch target). Without
`unit_from`, or when the entry has no unit, the host shows a percentage of the
largest value.

A row whose first parameter is at its lowest value is empty. It shows only a
dash. Choosing a value in its first column fills the row. Choosing the lowest
value again in the first column of a filled row empties it in one undo step:
the first parameter goes to its lowest value, every other parameter of the row
to its default.

```json
"value_tables": {
  "targets": {
    "entries": [
      {"labels": {"en": "—"}, "menu_labels": {"en": "— (none)"}},
      {"menu_labels": {"en": "Level"}, "group": 0},
      {"menu_labels": {"en": "Pitch"}, "group": 0, "unit": 0}
    ],
    "groups": [{"labels": {"en": "Op 1"}, "prefix": {"en": "Op 1 · "}}],
    "units": [{"max": 48, "unit": "semitones"}]
  }
},
"parameter_value_tables": {"11": "targets"}
```

## Parameter grids

List `param-grids` in `required_capabilities` to show parameters in named rows
and columns, such as the free FM routing of an operator synth: a row per
modulator, a column per target and one for the output. The [schema](schema.json)
describes the object.

A `param_grid` cell spans three rows and three to fourteen columns and has no
`half`, `disabled_by` or `enabled_when`. Its `param_grid` object contains:

- localized `labels`, the grid title. `{0}` in it stands for the current value
  text of the optional `title_param`, a CLAP parameter ID („FM routing ·
  Algorithm {0}“ reads „FM routing · Algorithm 5“). Without `title_param` the
  title has no placeholder;
- `row_labels`, one to eight localized row names („Op 2“);
- `columns`, one to eight, each with localized `labels`, the column title above
  the cells („→1“), and optional localized `names` that stand for the column in
  the cells' accessible names („Op 1“). Without `names` the title does;
- `kinds`, one to four kinds of cells. Each has localized `names`, the
  accessible name of its cells with `{row}` for the row name and an optional
  `{column}` for the column name („{row} → {column}“ reads „Op 2 → Op 1“),
  optional localized `marks`, a short text before the value („FB“), and an
  optional `tone`: `track` (the default) fills the cell in the track colour,
  `neutral` in grey;
- `cells`, one list per row with one entry per column: `[parameter ID, kind]`
  or `null` for an empty slot. A grid has at least one cell, and an ID appears
  once in it;
- an optional `selects`, the key of a shared selector (`panel-selections`) with
  one option per row.

Row names, column texts and marks hold no braces. A cell's parameter is either
continuous (not `STEPPED`, without a stepped parameter display) or a Boolean (0
to 1 in one step, `STEPPED`, not `ENUM`). A continuous cell is filled to its
value and shows its value text without the unit after the kind's mark („4“,
„FB 20“, only the mark at the lowest value). Dragging it up or down changes the
value, a click sets it to its lowest value and back to the last value above
that, and with the keyboard focus `+` and `−` change it by 1 %. A Boolean cell
shows „on“ while it is on. A click switches it, and with the keyboard focus
`+` switches it on and `−` off. An
Alt-click sets a cell to its default. The arrow keys move the keyboard focus
from cell to cell over empty slots. Screen readers get the kind's name with the
value text („Op 2 → Op 1, 40 %“), a Boolean cell as a check box („Op 1
audible“).

With `selects`, the row of the selector's selected option has an outline, and a
click on a row name or a cell taking the keyboard focus selects that row's
option on every page, as the selector itself does. Each row name is an
accessible radio button.

```json
{"widget": "param_grid", "col": 0, "row": 0, "cols": 5, "rows": 3,
 "param_grid": {
   "labels": {"en": "FM routing · Algorithm {0}", "de": "FM-Routing · Algorithmus {0}"},
   "title_param": 1,
   "row_labels": [{"en": "Op 1"}, {"en": "Op 2"}],
   "columns": [{"labels": {"en": "→1"}, "names": {"en": "Op 1"}},
               {"labels": {"en": "→2"}, "names": {"en": "Op 2"}},
               {"labels": {"en": "OUT"}}],
   "kinds": [{"names": {"en": "{row} → {column}"}},
             {"names": {"en": "Feedback {row}"}, "marks": {"en": "FB"}, "tone": "neutral"},
             {"names": {"en": "{row} audible", "de": "{row} hörbar"}}],
   "cells": [[[11, 1], [12, 0], [13, 2]],
             [[21, 0], [22, 1], [23, 2]]],
   "selects": "op"}}
```

## Sample waveforms

A waveform graph can declare an optional `asset_slot` with the numeric ID of an
`AudioSample` slot in the [device asset inventory](device-assets.md). The host
shows the waveform of the current project-linked file, using its source duration
for the horizontal axis. Use a zoom gesture over the waveform to zoom at the
pointer, scroll to pan, and double-click an empty part of the plot to fit the
source. These gestures change the view. Start and end keep their normal CLAP
parameter gestures. The optional `trim_unit` defaults to `milliseconds`. With
`source_fraction`, list `source-fraction-trim` in `required_capabilities`.
The asset slot is required and any start or end binding must be a continuous
parameter with plain values from 0 to 1. The host uses the file duration to show
those values on the time axis. The trim handles stay locked until the file
duration is available.
If the slot or link is unavailable or the host cannot read its audio, the graph
has an empty waveform. Select a file using the device menu or drop a single
file on the waveform to link it to that slot.
A waveform can bind the `playhead` role to a named stream of normalized playback
positions in the linked file. The playhead appears when the slot reports it is
ready.

Allow at least six columns and set `waveform_toolbar` to show the linked file's
name and status, a file picker, and buttons for zooming, panning and fitting the
source. For graphs that offer
audition, the toolbar also includes a click-preview toggle. The toolbar occupies
the top of the graph cell.

Set `waveform_slice_controls` to the three numeric IDs of the sample-wide
direction and fade controls to hide while editing slices. This uses a ten-column
waveform in the first two rows, with `start`, `end`, `audition_note`,
`waveform_toolbar` and `waveform_markers`. In the third row it reserves the
bottom half and the top half after the first two columns. Ordinary controls
listed in `waveform_slice_controls` may occupy those cells outside slice mode.
The host draws the slice's trigger, direction and fades, the transient and
marker tools, and a note assignment menu in the reserved cells.
Double-click an empty part of the plot in slice mode to add a marker. Use the
toolbar's Fit button to reset zoom while in that mode.

Set `waveform_markers` to `true` to display the [marker snapshot](waveform-markers.md)
from the graph's `asset_slot`. The host labels the visible marker positions in its
current language. When the device allows edits, drag a marker to move it, press
Delete on the focused marker to remove it, or Shift-double-click an empty part
of the waveform to add one. Double-click without Shift fits the waveform.

An audio asset waveform can bind `audition_note` to the numeric ID of a stepped
0–127 parameter. The host uses that value for a note held while the waveform is
pressed. When the marker snapshot is editable, the host instead calls the optional
[waveform preview extension](clap-waveform-preview.h) with the source position in
seconds and releases that preview on pointer-up or loss of focus. Preview is
ephemeral and does not enter project state or undo.

## Pad-selected pages

List `pad-bank` in `required_capabilities` and declare a top-level `pad_bank`
object to select pages from pads. A layout without a pad bank may have one to
five pages. A pad bank may have up to sixteen pages total, one per pad in
declaration order. With `"overview": true`, the leading overview counts as one
of the sixteen pages, leaving space for at most fifteen pads. An overview
requires `"presentation": "tabs"` so its tab can bring it back into view.
The host and SDK check that the page count equals the number of pads plus
the optional overview.

Each pad contains its MIDI `note` (0–127). A sample pad names its distinct
`asset_slot` (an audio sample slot ID); a synthesized pad omits it. The
localized `name` names the pad's page and, while no sample is linked, its pad
and accessible name. A pad without an `asset_slot` requires a `name`. The
optional localized `note_name` names the primary note in the step sequencer,
including its row menu. For example, a pad named “Toms” can name its primary
note “Tom 1”. The step sequencer uses `note_name`, the linked sample name or
the pad's `name`, in that order. A pad can list
up to eight `articulations`, further notes that play it, each with its `note`,
a localized `name` and an optional `default_row`. A new step clip gets one row
per pad in bank order: the pad's note, then its articulations with
`default_row: true` in declared order; as many rows as that gives. The other
articulations appear first in the step sequencer's row menu, which adds rows.
Every note, primary or articulation, is unique across the bank.
An articulation note selects its pad like the primary note, and the host names
the note after the articulation in the step sequencer.

```json
"pad_bank": {
  "presentation": "tabs", "overview": true, "activity_tap": "pads",
  "pads": [
    {"note": 36, "name": {"en": "Kick", "de": "Bassdrum"}},
    {"note": 38, "name": {"en": "Snare", "de": "Snare"},
     "articulations": [
       {"note": 40, "name": {"en": "Rimshot", "de": "Rimshot"}, "default_row": true}]}
  ]
}
```

`presentation` chooses how the pads appear. With `grid`, the default, place one
full-cell `pad_grid` at the same location and with the same span on each page.
It lays out the pads in row order, filling the
declared number of rows. Clicking a pad selects its page and auditions its
note. Users can drop a file on a sample pad or choose, locate or remove its
file from the pad's menu. A waveform that references a pad's slot shows the
pad label and asset name. With `tabs`, no page has a `pad_grid`: the card
header's page switch shows the overview page and the pads by name, each pad
tab with a small lamp that the activity tap lights while the pad sounds (the
overview tab with the brightest pad). Selecting a tab or a pad is local
navigation: it never changes a parameter or writes automation.

The bank can name an `activity_tap` of kind
[pad activity](signal-taps.md). This supplies the playing pads, their
waveform playheads and the tab lamps. An optional numeric `follow_param`
identifies a `toggle_button` present on each page. When that toggle is on, the
host uses the activity tap's most recent pad hit to follow incoming notes; a
hit leaves the overview page for its pad's page. Selecting a step row in the
step sequencer selects the pad that owns its note.

## Parameter groups and part presets

List `param-groups` in `required_capabilities` and declare `param_groups` to let users load and
save parts of the device on their own, such as the snare of a drum kit, independently of the
device preset. Declare one to sixteen groups. Each has a stable `key`
(`[a-z][a-z0-9_-]{0,31}`, unique), a localized `name` and the CLAP IDs of its `params`. Groups
are disjoint: a parameter belongs to at most one group. Every parameter must exist, be visible
and writable and have an increasing range. The optional zero-based `page` names the page that
offers the group's ordinary part menu. Two groups cannot claim the same page. A group without
a `page` can still supply a section menu through a slider section's `part` key.

`group_presets` lists up to 256 factory parts in menu order. Each names its `group`, a localized
`name` and the CLAP plain `values` of parameters of that group, each at most once and within the
parameter's range. A parameter the preset does not list takes its default, so a preset can list
only what differs. A device derives its factory parts from its factory presets; the host does
not ask for them through CLAP preset discovery.

```json
"param_groups": [
  {"key": "kick", "name": {"en": "Kick", "de": "Bassdrum"}, "params": [2, 3], "page": 1},
  {"key": "snare", "name": {"en": "Snare"}, "params": [4, 5], "page": 2}
],
"group_presets": [
  {"group": "kick", "name": {"en": "Studio"}},
  {"group": "snare", "name": {"en": "Funk"},
   "values": [{"param_id": 4, "value": 0.75}, {"param_id": 5, "value": 1.0}]}
]
```

A device canvas may place this same native menu in its display list with a top-level
`part_menu` target. The target's rectangle anchors the existing menu for the page's
parameter group. A canvas can also open a declared pad tab through `select_pad` with
its zero-based pad index. Both placements reuse the ordinary host controls and navigation.

The card header of a group's page shows the part menu next to the preset field: „aus Funk ▾“
(“from Funk ▾”) names the part the group's values match, the factory parts first, then the
user's own. A part changed since it matched is marked with ` *`. The menu lists the factory
parts, the user's saved parts of the group and „Teil sichern …“ (“Save Part…”).

Loading a part writes every parameter of its group as one parameter gesture and one undo step;
the other parameters stay as they are, and automation behaves as after any edit. The project
stores only the parameter values: the host finds a part's name by comparing values, so a
project never depends on a part file. Loading a device preset sets every group with it, and a
part loaded after a device preset marks the preset as modified like any other edit.

Saving writes a JSON file to the `parts` folder next to the user's settings, one per part:

```json
{"plugin_id": "org.example.kit", "group": "snare", "name": "Rehearsal Room",
 "values": {"snare_tune": 0.4, "snare_wires": 0.7}}
```

`values` maps each parameter of the group to its CLAP plain value, keyed by the parameter's
author ID from `author_ids`, or by its decimal CLAP ID without that map. The part appears in the
menu of every instance of the plug-in, in every project. Loading one ignores values whose
parameter is not in the group and sets the group's parameters the file does not list to their
defaults, as factory parts do.

## Live data layers

An optional per-graph `signal_taps` object binds named streams to host-rendered
layers. See the [signal tap extension](signal-taps.md) for the supported roles
and the visibility lease.

A `meter_gr` cell shows the host's vertical In, GR and Out meter. It occupies
one full column and all three rows. Set `reduction_tap` to the key of a signal
tap that reports gain reduction in positive dB. For example

```json
{"widget":"meter_gr","col":3,"row":0,"cols":1,"rows":3,"reduction_tap":"reduction"}
```

The host supplies the accessible name and reports the maximum reduction over
the last 1.5 seconds. Click the meter to reset the held value. The host leases
the tap while the meter is visible and active. In and Out use the host's effect
level readings where available. If the stream is absent or has a different
kind, the host uses its existing effect readings when available and otherwise
shows an empty meter. A meter has no parameter, label or choice bindings.

## EQ band controls

An EQ panel may list `eq-band-controls` in `required_capabilities`. Set
`select_band` to `true` on one EQ graph per page to make its selected band
available to controls on that page. A selectable EQ graph binds
`bN_on`, `bN_type`, `bN_freq`, `bN_gain` and `bN_q` for every band.
The selection starts at band 1 and follows the graph handles.

A band-dependent knob, toggle or segment declares `band_controls` in place of
`param_id`, `labels` and `choices`. Include one object per band in ascending
order. Each object supplies a numeric `param_id` and optional localized
`labels`. Each ID must match the same graph slot role for its band.
Knobs bind frequency, gain or Q. Toggles bind enabled state. Segments bind
filter type and supply the five type choices in CLAP order. A choice can
provide `full_labels` for longer text in the parameter inspector while the
segment uses `labels`.

An EQ graph may also bind a Boolean `spectrum_enabled` slot while declaring
this capability. The host leases the named `spectrum` stream only while the
graph is visible and active and this parameter is on. A `filter` graph binds
`spectrum_enabled` the same way without the capability.

## Physical parameter display

A panel can present parameters bound by its cells in physical units.
Add `parameter-display` to `required_capabilities` and place
the mappings in the top-level `parameter_display` object, keyed by decimal
CLAP parameter ID. Mapped IDs must be bound by a control or a graph in the
panel.

For example, parameter 42 can display delay time as 1–2000 ms with a
375 ms default.

```json
"parameter_display": {
  "42": {
    "min": 1, "max": 2000, "default": 375,
    "scale": "logarithmic", "unit": "milliseconds"
  }
}
```

For a continuous CLAP range of 0–1, the host maps position `n` to
`min + n × (max − min)` for `linear`, or `min × (max / min)^n` for
`logarithmic`. The `decibel_taper` scale uses the mixer taper for bounds
inside −70 to +6 dB and a linear scale over larger ranges. A `pan` scale
uses linear mapping and a centered display. The physical edit maps back
to the existing CLAP value. Automation and plugin state keep the CLAP
parameter inventory's wire values.

For stepped controls, add a positive integer `steps`, matching the last
CLAP step index in the wire range from 0 to `steps`. The physical values
are evenly spaced between the display bounds. The default must lie on
the step grid. The scale specifies the
control's visual taper. Add `integer: true` for whole numbers with
unit increments. `step_labels` maps individual CLAP indices to localized
labels. Segment and dropdown choices remain on their control bindings.
A segment choice can set `glyph` to `wave_sine`, `wave_triangle`,
`wave_saw` or `wave_square`. The localized label remains its accessible name. Bounds must
be finite, increasing, and have a finite span. A logarithmic range must start
above zero and have a finite ratio. The physical default must lie within the
range and map to the CLAP default, allowing for single-precision rounding.
Units are `none`, `hertz`, `milliseconds`, `seconds`, `percent`,
`decibels`, `decibel_width`, `ratio`, `semitones`, `cents`, `octaves`,
and `meters`. A percentage uses fractional values, so 0.42 displays
as 42%. Use `decibel_width` for whole dB widths and `ratio` for values
such as 4.0:1. A mapping with `unit: "none"` can supply `unit_labels`
for a localized suffix. The optional `minimum_label` and `maximum_label`
can name endpoint positions such as Off.

Set `plugin_text: true` for values with free-form text. The host uses
the latest text cached from the CLAP `value_to_text` callback for the
matching wire value. Controls can preview a pending edit with their
declarative format. A text entry is converted with CLAP's
`text_to_value` once when committed. The plugin can reject the text;
a recognized numeric display value can still be entered. Localized
step and endpoint labels take precedence over automatic text for those values.

## Conditional controls

A `knob` or `knob_large` can set `disabled_by` to the CLAP parameter ID of
a separate Boolean toggle on the same page. Declare `conditional-controls`
in `required_capabilities`. The knob remains visible and accessible, and
the host disables its edits while the toggle is on. The condition changes
the UI only. The plugin keeps both parameters and is responsible for how
their values affect processing.

With the same capability, any control (`knob`, `knob_large`, `number`,
`segment`, `toggle_button`, `dropdown`, `mini_fader` or `action_menu`) can set
`enabled_when` to an object with a separate parameter's `param_id` and an
inclusive range `min` … `max` of its CLAP plain values: an enum's index, a
Boolean's 0 or 1, an integer's steps from its minimum, a continuous
parameter's normalized value. Outside the range the host dims the control
and ignores its input (a pulse width while the shape is no pulse); it stays
visible and accessible.

A `dropdown` choice can list `settings`, up to eight objects with a
`param_id` and a CLAP plain `value`: picking the choice also sets them, in the
same undo step (a character preset of an output stage). While one of them
differs from its value, the closed dropdown marks the choice as changed.

With the same capability, a `knob`, `knob_large`, `number`, `segment`,
`toggle_button`, `dropdown` or `mini_fader` can declare `value_variants`
instead of `param_id`: the control edits a different parameter for each value
of a stepped CLAP parameter (an enum, a Boolean or an integer), such as one
pitch knob that edits a ratio, a semitone offset or a frequency by the pitch
mode. Each entry has the followed parameter's `param_id` and `variants`, one
control binding per CLAP plain value from the lowest (2 to 16 entries, as
many as the parameter has values). A binding is `null` where the control has
no parameter under that value; the host then shows the control in place,
dimmed and without a value. Without `follows` the cell has exactly one entry.
With `follows` it has one entry per option of that selector, so the followed
parameter may itself change with the selection (the pitch mode of the
selected operator). The cell declares no `labels`, `choices`, `variants` or
`disabled_by` of its own; the bindings carry them.

```json
{"widget": "knob", "col": 0, "row": 1, "cols": 1, "rows": 1,
 "value_variants": [{"param_id": 7, "variants": [
   {"param_id": 40, "labels": {"en": "Ratio"}},
   {"param_id": 41, "labels": {"en": "Semitones"}},
   null]}]}
```

With the same capability, `parameter_alternates` can give a knob or number a
second parameter when an independent Boolean CLAP parameter is on. The map uses
the knob's primary CLAP ID. Each entry declares the Boolean ID in `when`
and the replacement ID in `param_id`. It may include localized `labels`
and enum `choices` using the same format as control bindings, with choices
starting at zero. Both parameters use the same knob position in the layout,
including knobs that follow a page selector. Their underlying parameter IDs
and automation addresses stay independent.

## Device catalog labels

An optional root `metadata` object contains `names` and optional `descriptions`
maps, keyed by the document's locales. Each nonempty map includes the default
locale. The host obtains these labels at scan time. It falls back to the CLAP
descriptor name when the plugin supplies no valid localized names, and to
the descriptor description when the layout supplies no descriptions. Vendor,
plugin ID, role and features come from the descriptor. The browser groups
audio effects by their declared features.


### MIDI controller labels

An instrument can advertise controllers it accepts in optional top-level `controllers`.
Each entry has a distinct `kind` (`{"cc":2}`, `"pitch_bend"`, or `"channel_pressure"`)
and a `labels` map with a label in the default locale. The host offers these labels in the
piano roll. A missing declaration leaves the generic MIDI lane names available.
