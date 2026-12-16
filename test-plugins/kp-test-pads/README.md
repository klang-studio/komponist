# kp-test-pads

A test instrument for komponist's sample-less pad banks (#577), written against plain `clap-sys` like
`kp-test-data`. It declares a native layout whose `pad_bank` has `presentation: "tabs"` and an
`overview` page: the card header shows „Kit“, „Bassdrum“ and „Snare“ („Kit“, „Kick“, „Snare“ in
English) as tabs with activity lamps. The pads have names and no asset slots. The snare has two
articulations, Rimshot (40, a default step row) and Rimclick / Cross-stick (37).

Notes: 36 strikes the kick, 38, 40 and 37 the snare; other notes are ignored. A strike rings for
0.4 s: the `pads` pad-activity tap reports its position from 0 to 1 over that time, counts the
hit and names the pad as the last one hit. It outputs silence.

Parameters: `Volume` 1 (Kit page), `Kick Level` 2, `Snare Level` 3 (continuous, 0–1), `Follow` 4
(a toggle on every page, default on: incoming notes select their pad's tab). The state holds the
four parameters.

`scripts/build-test-plugins.sh` copies the bundle to `target/test-plugins/<os>/pads-clap/`, a
folder of its own, so the fixture scans of `clap/` keep their catalogs.
