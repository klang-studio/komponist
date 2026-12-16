# kp-test-parts

A test instrument for komponist's parameter groups and part presets (#579), written against plain
`clap-sys` like `kp-test-pads`. Its native layout lists `param-groups` and has three pages: „Kit“
(`Volume` 1), „Bassdrum“ / “Kick” (`Kick Tune` 2, `Kick Decay` 3) and „Snare“ (`Snare Tune` 4,
`Snare Snappy` 5). The groups `kick` (2, 3) and `snare` (4, 5) offer their part menu on the kick
and snare pages. All parameters are continuous, 0–1.

Factory parts: „Studio“ for both groups (every parameter at its default) and „Funk“ (kick: tune
0.25, decay 0.4; snare: tune 0.75, snappy 1.0). Defaults: volume 0.8, tunes 0.5, kick decay 0.5,
snare snappy 0.6.

It ignores notes and outputs silence. The state holds the five parameters.

`scripts/build-test-plugins.sh` copies the bundle to `target/test-plugins/<os>/parts-clap/`, a
folder of its own, so the fixture scans of `clap/` keep their catalogs.
