# Device display

A plugin may put a `canvas` cell in its [device layout](layout.md) and draw into it. A canvas
occupies full grid cells. It has a unique key, a localized accessible name and a localized
description. The plugin supplies a display list of shapes; the host draws them with its theme,
clips them to the canvas, animates them from live values, shows them by the panel's state and
lets the user click, drag and step the targets in them. The device keeps everything that belongs
to it, its drawing included, in its own code: the host knows no device.

## Polling

Return the callback table in [the public header](clap-device-display.h) for
`org.klang-studio.komponist.device-display`. The host calls it on the CLAP main thread. It asks
`revision` on every frame in which it repaints a visible canvas, at least every 80 ms, and calls
`draw` only when the revision differs from the one it drew last. A revision must therefore be
cheap and must change whenever the list would: a hash of the parameter values a drawing follows
is enough. A plugin may read a snapshot of live audio data in `draw`; publishing it from the
audio thread must use the plugin's existing nonblocking data transfer. The host supplies a buffer
of at most 262,144 bytes. Return zero when no list is available. Motion that follows the audio
(a hammer that swings on every note) belongs in live values, not in new lists.

## Display list

The payload is a UTF-8 JSON object with a `frames` array. Each frame has a distinct `key` from
the layout and a `shapes` array in painter order. The host discards frames for keys outside the
visible layout and rejects invalid payloads before drawing, also on the receiving end of the
bridge. Use a host and plugin built against the same display contract. A nonempty rejected list
is reported in the host diagnostic log, and that revision is not drawn or retried. Return zero
when the list is temporarily unavailable. A payload has at most 16 frames and 4,096 shapes, every shape inside a group counting, and
at most 1,024 points in a path. Groups and conditions nest at most 8 deep.

Coordinates are `[x, y]` in the canvas's units with the origin at the top left. With a
`view_box` of `[width, height]` on the layout's `canvas` object, the host fits that box into the
cell at one scale for both axes and centres it. Without one, 0–1 spans the cell on each axis.
Coordinates must be finite and at most 100,000 in magnitude.

| `kind` | Fields |
| --- | --- |
| `path` | `points` (at least two, three when `closed`), `closed`, style |
| `rectangle` | `min`, `max`, `radius` (corner radius in canvas units), style |
| `ellipse` | `center`, `radius` (`[x, y]`), style |
| `text` | `at`, `text`, `alignment` (`left`, `center`, `right`), `style`, `paint` |
| `group` | `transform`, `opacity`, `when`, `children` |
| `target` | `id`, `points` (a closed polygon), `label`, `action` |

A style has a `fill`, a `stroke` and a stroke `width` in points (0 for one physical pixel, at most
16); a shape needs at least one paint, and only a closed path may be filled. `dash`, `[on, off]` in
canvas units, dashes the stroke along the outline. A closed path may be
concave; it must not cross itself. A paint names a colour `role`: a host colour token without
`color.` (`surface.3`, `text.2`, `canvas.white-key`) or `ink`, the device's track colour. `mix`
(0–1) moves the colour towards the track colour, or towards the role `toward` names (wood: a
surface towards `meter.loud`), and `opacity` (0–1) fades it.

A text shows either `{"label": key}`, a key of the canvas's `labels` in the panel's language, or
`{"value": text}`, a number with its unit as the device formats it (at most 32 characters and
three letters, so words stay in the translated labels). Its `style` is one of the host's type
styles: `label`, `ui`, `small`, `value_xs`, `value_xxs` and `graph_title`. Texts and stroke widths
keep their size in points when the canvas scales, and a rotated group moves a text's anchor
without turning the text.

### Live values

Wherever a number may move (a group's rotation and translation, an opacity), it may be a live
value instead: `{"live": channel, "since": [[ms, value], …], "map": [from, to]}`. The channel is
one of the canvas's `live` channels, read from the [signal tap](signal-taps.md) the layout names
(kind 7). The canvas's context menu lets the user switch the animation off; every channel then
reads 0, so a device publishes a channel's resting state as 0. Without `since` the value is the channel's; with it, the channel counts events and the
value is the envelope over the milliseconds since the count last changed, linear between
breakpoints with rising times and held after the last one (at most 16 breakpoints). Before the
first change the last breakpoint holds. `map` scales the result from 0–1 onto a range. The host
evaluates live values on every frame and repaints while an envelope runs, without calling the
device.

Use a curve for nonlinear movement. For example, `{"channel":"position","points":[[0,0],[1,30],[2,50]]}`
maps 1.5 to 40. Supply 2–64 pairs with strictly increasing inputs. Values outside the input
range use the nearest endpoint. Optional `relative_to` subtracts another channel before mapping.
Optional `history` selects the current sample (0) or one of the last three UI frames (1–3).
Motion disabled clears the trail.

### Groups and conditions

A group moves, fades and shows its children together. Its `transform` first stretches them by
the factors `x` and `y` around the `scale` pivot (a pin that grows from a fixed end; strokes keep
their width), then rotates them clockwise by `degrees` around the `rotate` pivot, then
translates them, all in the parent's coordinates. `clip`, `[min, max]` in the parent's
coordinates, cuts the children off outside that rectangle (a wave that scrolls through a window).
A clip inside a group that rotates is invalid: the host clips to axis-aligned rectangles (a
group's own rotation is fine, its clip is in the parent's coordinates).
A group with `when` shows only while its condition holds:

| Condition | Holds while |
| --- | --- |
| `{"selected": {"selector": key, "option": n}}` | a selector of the page has option `n` (zero-based) |
| `{"hovered": {"target": id}}` | the pointer is over the target, or it has the keyboard focus |
| `{"dragged": {"target": id}}` | the target is being dragged |
| `{"editing": {"param_id": id}}` | a control or target of the card edits the parameter |
| `{"range":{"value":number,"min":low,"max":high}}` | the fixed or animated number is at least low and below high |
| `{"not": condition}`, `{"all": […]}`, `{"any": […]}` | the combination holds (`all` and `any` take 1–8) |

### Targets

A target is an invisible area the user points at; groups with `hovered` and `dragged` draw its
feedback. Its `id` is unique in the frame and its `label` is a key of the canvas's `labels`, its
accessible name. Its `action` is one of:

- `{"describe":{"reading":number}}` exposes a non-interactive AccessKit label. The optional
  fixed or animated reading replaces `{0}` with the rounded value.
- `{"select": {"selector": key, "option": n}}`: a click picks the option; the target reads as a
  radio button;
- `{"select_pad": {"pad": n}}`: opens the zero-based pad's page in the declared tab bank. The
  target reads as a button and uses the same local selection as the tab. An optional
  `"selection": {"selector": key, "option": n}` picks a zero-based option of a selector on the
  destination page when it exists.
- `"part_menu"`: a top-level target positions the native part-preset menu for the page's parameter
  group. Its bounds anchor the menu in the canvas. The same menu stays in the card header on
  pages where the canvas has no usable anchor.
- `{"set": {"param_id": id, "value": v}}`: a click sets the parameter to the CLAP plain value, one
  undo step. The target reads as a radio button, selected while the parameter has the value.
  A writable listed parameter can use these targets as its only control on the card.
- `{"toggle": {"param_id": id}}`: a click or Space while focused flips a writable stepped
  parameter with CLAP plain range 0–1, one undo step. The target reads as a checkbox whose
  checked state follows the current value. The host rejects a display list whose toggle names
  an unknown parameter, a read-only parameter or a parameter outside this Boolean domain;
- `{"audition": {"key": k}}`: a click plays MIDI key `k` on the device; the target reads as a
  button;
- `{"drag": {"x": axis, "y": axis}}` with one or two axes; two axes edit different
  parameters.

For a drag, an axis names a `param_id` and the change of the parameter's normalized value per
canvas unit the pointer moves right or down (`per_unit`, negative to invert). A drag is one
gesture and one undo step; the arrow keys step the parameters while the target has the focus. A
drag target reads as a slider.

## FM diagrams

The optional `fm_topologies` array carries the current routing for host-rendered FM diagrams.
These entries share the frame limit and key namespace with `frames`. Each entry includes `key`
and one to eight `modulates` masks, one per operator. Bit `n` in a mask describes an edge to
operator index `n`. `outputs` is a mask of operators that contribute audio, including operators
that also modulate. A self-edge uses the optional zero-based `feedback` index. `algorithm` is a
number from 1 to 255 for a fixed algorithm and can be absent for free routing. The host rejects
bits and indices outside the operator inventory. Declare `fm-topology` in the layout's
`required_capabilities` and set `fm_topology.selector` on the corresponding canvas. The selector
must be on the same page with one option per operator, in diagram order. A diagram node changes
that selection. Optional `fm_topology.carriers` entries map the grid `col` and `row` of a mini
fader to a zero-based `operator`. They derive their fill color from the same routing as the
diagram. The canvas `name` labels free routing. Fixed algorithms use the host's localized
algorithm number. The canvas `description` also describes the interactive diagram.

## Layout

`view_box`, `labels` and `live` on a layout's `canvas` object need `device-canvas` in
`required_capabilities` (see [the layout](layout.md) and the
[example](canvas-example.json)). Set `horizontal_viewport` on a canvas without a view box to opt
in to host horizontal zoom and pan. Double click fits the display. These gestures change only the
view.

Rust authors use `komponist_device_sdk::display`: a `DisplaySource` gives the revision and
paints with the recording `Painter` (`path`, `polygon`, `rectangle`, `ellipse`, `label`,
`value`, `group`, `target`) and `PathBuilder` for Bézier curves and arcs.
