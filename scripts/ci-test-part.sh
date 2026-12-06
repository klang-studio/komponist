#!/usr/bin/env bash
# Runs one part of `cargo test --locked --workspace --no-fail-fast` for the CI test shards (#474): the required CI
# jobs split the workspace tests across parallel runners. The parts of one split together run every test that
# `cargo test --workspace` runs, each test once:
#
#   rest            libraries, binaries, examples, doc tests and every test target not named `it`
#   it-1of2 it-2of2 the tests of the `it` suites (komponist-app's and the other crates'), in two halves
#   it-1of3 …       the same in three thirds (the Windows job, whose runner renders slowest)
#
# Part k of a split takes the `it` tests whose names contain one of the module paths of its list below and none of
# an earlier part's list; the last part takes every test that matches no list. libtest's filters and `--skip`
# match substrings, so the parts stay disjoint and complete whatever the lists hold: a new module lands in the last
# part without a change here. Move modules between lists when one part's job runs much longer than the others.
# Every part selects the whole workspace, so features and binaries are those of `cargo test --workspace`
# (`-p komponist-app` would build komponist-engine and getrandom with other features).
#
# usage: ci-test-part.sh [--no-run] <part> [test binary arguments]
#   --no-run  only builds the part's tests (CI builds them while the test plugins build)
#   arguments after the part go to the `rest` part's library, binary and test targets (the Windows job skips its
#   timing tests there)
#
# Locally, `scripts/check.sh` runs the whole workspace in one go; this script is for CI (bash 3.2 compatible).
set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")/.."

# The first half: a bit more than half of komponist-app's `it` time on Linux, a bit less on macOS (measured on CI,
# #474). `devices::` also selects `internal_devices::` (substring), which is fine.
IT_1OF2="hexa_device:: device_integration:: sidechain:: devices:: export:: shell:: general_sampler_ui::
    param_undo:: arrangement:: internal_presets::"
# Thirds, from the per-test times of the Windows runner (#474: 306, 395 and 220 s with routing, audio_editor and
# browser in the second list); the third part also holds the other crates' `it` suites.
IT_1OF3="hexa_device:: piano_roll:: sidechain:: mixer:: audio_warp:: internal_presets:: inspector::
    internal_devices:: recovery:: record::"
IT_2OF3="device_integration:: shell:: arrangement:: export:: step_seq:: general_sampler_ui:: device_frame::"

no_run=""
if [ "${1:-}" = --no-run ]; then
    no_run=--no-run
    shift
fi
part=${1:?usage: ci-test-part.sh [--no-run] rest|it-1of2|it-2of2|it-1of3|it-2of3|it-3of3 [test binary arguments]}
shift

# `cargo test --workspace --test it` with these libtest arguments (none with --no-run).
it_suites() {
    if [ -n "$no_run" ]; then
        cargo test --locked --workspace --no-fail-fast --test it --no-run
    else
        cargo test --locked --workspace --no-fail-fast --test it -- "$@"
    fi
}

# `--skip <path>` for every module path of the lists given.
skips() {
    local out="" module
    # shellcheck disable=SC2048 # the lists split into one word per module path
    for module in $*; do
        out="$out --skip $module"
    done
    echo "$out"
}

status=0
# shellcheck disable=SC2046,SC2086 # module lists and option lists split into one word each
case $part in
it-1of2) it_suites $IT_1OF2 || status=$? ;;
it-2of2) it_suites $(skips "$IT_1OF2") || status=$? ;;
it-1of3) it_suites $IT_1OF3 || status=$? ;;
it-2of3) it_suites $IT_2OF3 $(skips "$IT_1OF3") || status=$? ;;
it-3of3) it_suites $(skips "$IT_1OF3 $IT_2OF3") || status=$? ;;
rest)
    # komponist-engine's `engine` suite runs next to the other targets: on the Windows runner it mostly waits
    # (3.5 min there, 40 s on Linux) and would otherwise hold up the rest part alone.
    others=$(cargo metadata --locked --no-deps --format-version 1 | jq -r '[.packages[].targets[]
        | select(.kind == ["test"] and .test and .name != "it" and .name != "engine") | "--test=\(.name)"]
        | unique | join(" ")')
    if [ -n "$no_run" ]; then
        cargo test --locked --workspace --no-fail-fast --no-run --lib --bins --examples --test engine $others ||
            status=$?
    else
        (cargo test --locked --workspace --no-fail-fast --test engine -- ${1+"$@"} 2>&1 |
            awk '{ print "[engine] " $0; fflush() }') &
        engine=$!
        cargo test --locked --workspace --no-fail-fast --lib --bins --examples $others -- ${1+"$@"} || status=$?
        cargo test --locked --workspace --no-fail-fast --doc || status=$?
        wait "$engine" || status=$?
    fi
    ;;
*)
    echo "error: unknown part $part" >&2
    exit 2
    ;;
esac
exit "$status"
