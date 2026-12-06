#!/usr/bin/env bash
# TEMPORARY (#474): for each dependency opt-level in $LEVELS, build the workspace tests, run komponist-app's `it`
# binary with per-test times (libtest's --report-time, unlocked with RUSTC_BOOTSTRAP at run time only, so nothing is
# rebuilt) and, for levels above 0, the whole workspace test run for per-binary times.
set -o pipefail
out="$RUNNER_TEMP/exp"
mkdir -p "$out"
root=$PWD
TIMEFORMAT='wall %R s, user %U s, sys %S s'

for level in $LEVELS; do
    cfg=()
    if [ "$level" != 0 ]; then
        cfg=(--config "profile.dev.package.\"*\".opt-level=$level")
    fi
    echo "::group::build, deps at opt-level $level"
    { time cargo test --locked --workspace --no-run "${cfg[@]}" > "$out/build-$level.log" 2>&1; } 2> "$out/build-$level.time"
    cat "$out/build-$level.time"
    echo "::endgroup::"
    bin=$(cargo test --locked -p komponist-app --test it --no-run --message-format=json "${cfg[@]}" 2> /dev/null |
        jq -r 'select(.reason == "compiler-artifact" and .target.name == "it" and .executable != null) | .executable')
    if command -v cygpath > /dev/null; then bin=$(cygpath -u "$bin"); fi
    echo "it binary: $bin"
    runs="default"
    if [ "$RUNNER_OS" = Linux ] && [ "$level" = "${LEVELS##* }" ]; then runs="default 8"; fi
    for threads in $runs; do
        args=(-Z unstable-options --report-time)
        if [ "$threads" != default ]; then args+=(--test-threads "$threads"); fi
        echo "::group::app it, deps at opt-level $level, threads $threads"
        (
            cd "$root/crates/komponist-app" &&
                { time CARGO_MANIFEST_DIR=$PWD RUSTC_BOOTSTRAP=1 "$bin" "${args[@]}" > "$out/it-$level-$threads.txt" 2>&1; } 2> "$out/it-$level-$threads.time"
        )
        tail -n 3 "$out/it-$level-$threads.txt"
        cat "$out/it-$level-$threads.time"
        echo "::endgroup::"
    done
    if [ "$level" != 0 ]; then
        echo "::group::workspace tests, deps at opt-level $level"
        { time cargo test --locked --workspace --no-fail-fast "${cfg[@]}" > "$out/all-$level.log" 2>&1; } 2> "$out/all-$level.time"
        cat "$out/all-$level.time"
        echo "::endgroup::"
    fi
done
# The slowest tests of each run.
for f in "$out"/it-*.txt; do
    echo "== $f"
    sed -n 's/^test \(.*\) \.\.\. ok <\([0-9.]*\)s>$/\2 \1/p' "$f" | sort -rn | head -40
done
