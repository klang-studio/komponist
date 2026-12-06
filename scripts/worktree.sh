#!/usr/bin/env bash
# Creates or removes an agent worktree. Worktrees live in klang-studio/.claude/worktrees/ (owner,
# 2026-11-14), and their build folders live on the NVMe so build I/O stays off the system disk.
#
#   scripts/worktree.sh add kp-wt-WP-82 wp/WP-82      # branch from main
#   scripts/worktree.sh remove kp-wt-WP-82            # worktree, its build folders and nothing else
#   scripts/worktree.sh link                          # the same build-folder symlinks in this checkout (main)
#   scripts/worktree.sh link kp-wt-WP-82              # … or in a worktree created before a build folder was added
#
# KOMPONIST_TARGET_ROOT puts the build folders under that root (e.g. a fast local disk); set it in the
# environment or in the untracked scripts/local.env of the main checkout. Unset or missing: the checkout keeps normal target/ folders.
# Each cargo target folder of a checkout (BUILD_DIRS) becomes a symlink into $KOMPONIST_TARGET_ROOT/<name>/, <name>
# being the worktree's name (`link` without a name: the folder name of this checkout, e.g. `komponist`).
# `link` is idempotent and never moves or deletes build output: a real, non-empty target folder stays where it is,
# with a note on how to move it.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
# The main checkout, also when this script runs in a worktree: it holds the untracked local.env.
main="$(cd "$(git rev-parse --git-common-dir)/.." && pwd)"
if [ -f "$main/scripts/local.env" ]; then
    # shellcheck source=/dev/null # untracked, machine-specific
    source "$main/scripts/local.env"
fi

# <folder in the checkout>:<folder under $KOMPONIST_TARGET_ROOT/<name>/>, one per cargo target folder: the root
# workspace and the workspaces of their own, which scripts/check.sh (plugin SDK, test plugins),
# scripts/build-test-plugins.sh (test-plugins/target/<os>) and the nightly fuzz job build.
BUILD_DIRS="target:target test-plugins/target:test-plugins-target crates/plugin-sdk/target:plugin-sdk-target
    fuzz/target:fuzz-target"

# Git Bash on Windows copies the target on `ln -s` unless told to make a native symlink, which needs Developer
# Mode or admin rights; nativestrict makes `ln -s` fail instead of copying, and the folder stays a normal one.
case "$(uname -s)" in
MINGW* | MSYS*) export MSYS=winsymlinks:nativestrict ;;
CYGWIN*) export CYGWIN=winsymlinks:nativestrict ;;
esac

trees="$(dirname "$main")/.claude/worktrees"
root="${KOMPONIST_TARGET_ROOT:-}"
cmd="${1:?add|remove|link}"

usage() {
    echo "usage: $0 add <name> <branch> | remove <name> | link [<name>]" >&2
    exit 2
}

check_name() {
    case "$1" in
    "" | . | .. | */*)
        echo "error: invalid worktree name '$1'" >&2
        exit 2
        ;;
    esac
}

# link_build_dirs <checkout> <name> [<link argument>]: makes every BUILD_DIRS folder of <checkout> a symlink into
# $root/<name>/. Returns 1 when a real build folder is left in place.
link_build_dirs() {
    local checkout="$1" name="$2" entry rel path dest current status=0
    if [ -z "$root" ]; then
        echo "note: KOMPONIST_TARGET_ROOT is not set: $checkout keeps normal target folders" >&2
        return 0
    fi
    if [ ! -d "$root" ]; then
        echo "note: KOMPONIST_TARGET_ROOT ($root) does not exist: $checkout keeps normal target folders" >&2
        return 0
    fi
    for entry in $BUILD_DIRS; do
        rel="${entry%%:*}"
        path="$checkout/$rel"
        dest="$root/$name/${entry#*:}"
        if [ -L "$path" ]; then
            current="$(readlink "$path")"
            if [ "$current" = "$dest" ]; then
                mkdir -p "$dest" # the build folder may have been deleted on the NVMe
            else
                echo "note: $rel links to $current, not to $dest: left as it is" >&2
            fi
            continue
        fi
        if [ -d "$path" ] && ! rmdir "$path" 2>/dev/null; then
            echo "note: $rel is a real folder with build output on this disk: left as it is. To move it, stop" >&2
            echo "      every build in $checkout, then:" >&2
            if [ ! -e "$dest" ] && [ ! -L "$dest" ]; then
                echo "      mkdir -p '$root/$name' && mv '$path' '$dest' && $0 link${3:+ $3}" >&2
            elif rmdir "$dest" 2>/dev/null; then # an empty one from an earlier link: no build output lost
                echo "      mv '$path' '$dest' && $0 link${3:+ $3}" >&2
            else
                echo "      $dest exists already: delete one of the two folders, then run $0 link${3:+ $3}" >&2
            fi
            status=1
            continue
        fi
        if [ -e "$path" ]; then
            echo "note: $rel is not a folder: left as it is" >&2
            continue
        fi
        if [ ! -d "$(dirname "$path")" ]; then
            continue # not part of this checkout
        fi
        mkdir -p "$dest"
        if ! ln -s "$dest" "$path" 2>/dev/null; then
            echo "note: cannot create the symlink $rel (Windows: needs Developer Mode): it stays a normal folder" >&2
            rmdir "$dest" 2>/dev/null || true
        fi
    done
    return "$status"
}

case "$cmd" in
add)
    name="${2:?worktree name, e.g. kp-wt-WP-82}"
    check_name "$name"
    branch="${3:?branch, e.g. wp/WP-82}"
    dir="$trees/$name"
    git worktree add "$dir" -b "$branch" main
    link_build_dirs "$dir" "$name"
    echo "$dir"
    ;;
remove)
    name="${2:?worktree name, e.g. kp-wt-WP-82}"
    check_name "$name"
    dir="$trees/$name"
    # Stop a rust-analyzer or cargo check still running in that worktree, then remove it.
    pids=$(pgrep -f "[m]anifest-path $dir/" || true)
    if [ -n "$pids" ]; then
        # shellcheck disable=SC2086 # one word per PID
        kill -TERM $pids || true
    fi
    git worktree remove --force "$dir" 2>/dev/null || {
        rm -rf "$dir"
        git worktree prune
    }
    if [ -n "$root" ]; then
        rm -rf "${root:?}/$name"
    fi
    ;;
link)
    if [ -n "${2:-}" ]; then
        check_name "$2"
        dir="$trees/$2"
        if [ ! -d "$dir" ]; then
            echo "error: no worktree $dir" >&2
            exit 1
        fi
        link_build_dirs "$dir" "$2" "$2"
    else
        link_build_dirs "$PWD" "$(basename "$PWD")"
    fi
    ;;
*)
    usage
    ;;
esac
