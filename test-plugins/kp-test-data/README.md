# kp-test-data

A test instrument for komponist's device-data path (#424), written against plain `clap-sys` because
the crates.io nice-plug of this workspace cannot add custom CLAP extensions. It declares a native
layout with a two-option selector `lane`, a `steps` graph following it over two arrays (`lane.a`,
16 × 0…15 `stack`; `lane.b`, 16 × −8…7 `bipolar`), a `sample_grid` over `grid` (8 × 0…7, editable
only while the „Zeichnen“ toggle is on) and an action menu with one list per lane. Action 2
(„Kurz“) also sets lane A's length to 4 (owner decision Q-B). A `STEP_POSITIONS` tap moves one
step per process block while a note is held. The state holds the parameters and the arrays; the
plugin calls `mark_dirty` after its own changes. It outputs silence.

Parameters: lane A `on` 1, `len` 2 (1–16), `loop_start` 3, `loop_end` 4, `release` 5; lane B the
same at 11–15; `grid_edit` 20. Actions: 1 „Rampe“, 2 „Kurz“ (lane A), 10 „Null“ (lane B).
