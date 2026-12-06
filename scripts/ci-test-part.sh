#!/usr/bin/env bash
# Runs one part of `cargo test --locked --workspace --no-fail-fast` for the CI test shards (#474): the required CI
# jobs split the workspace tests across parallel runners. Together the parts run every test that
# `cargo test --workspace` runs, each test once:
#
#   it-1  the tests of the `it` suites (komponist-app's and the other crates') whose names contain one of the
#         module paths in IT_1 below (libtest's filters match substrings)
#   it-2  every other test of the `it` suites (`--skip` the same paths: exactly the complement of it-1)
#   rest  libraries, binaries, examples, doc tests and every test target not named `it`
#
# A new module of an `it` suite lands in it-2 without any change here; move modules between the two halves when one
# part's job runs much longer than the other. Every part selects the whole workspace, so features and binaries are
# those of `cargo test --workspace` (`-p komponist-app` would build komponist-engine and getrandom with other
# features). Arguments after the part go to the test binaries of the `rest` part's library, binary and test targets
# (the Windows job skips its timing tests there).
#
# Locally, `scripts/check.sh` runs the whole workspace in one go; this script is for CI (bash 3.2 compatible).
set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")/.."

# Modules of the `it` suites that run in it-1: a bit more than half of komponist-app's `it` time, as it-2 also holds
# the other crates' `it` suites (and the Linux GUI tests run in the it-2 job). Filters match substrings, so
# `devices::` also selects `internal_devices::`; that is fine, it-2 skips with the same list.
IT_1="hexa_device:: device_integration:: sidechain:: devices:: export:: shell:: general_sampler_ui:: param_undo::
    arrangement:: internal_presets::"

part=${1:?usage: ci-test-part.sh it-1|it-2|rest [test binary arguments]}
shift

status=0
case $part in
it-1)
    # shellcheck disable=SC2086 # one filter per module
    cargo test --locked --workspace --no-fail-fast --test it -- $IT_1 || status=$?
    ;;
it-2)
    skips=""
    for module in $IT_1; do
        skips="$skips --skip $module"
    done
    # shellcheck disable=SC2086 # one option per word
    cargo test --locked --workspace --no-fail-fast --test it -- $skips || status=$?
    ;;
rest)
    others=$(cargo metadata --locked --no-deps --format-version 1 | jq -r '[.packages[].targets[]
        | select(.kind == ["test"] and .test and .name != "it") | "--test=\(.name)"] | unique | join(" ")')
    # shellcheck disable=SC2086 # one option per test target
    cargo test --locked --workspace --no-fail-fast --lib --bins --examples $others -- ${1+"$@"} || status=$?
    cargo test --locked --workspace --no-fail-fast --doc || status=$?
    ;;
*)
    echo "error: unknown part $part (it-1, it-2 or rest)" >&2
    exit 2
    ;;
esac
exit "$status"
