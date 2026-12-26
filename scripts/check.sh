#!/usr/bin/env bash
# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.
#
# Runs every check, then builds the .app: a test build in a git worktree, the real one in the main
# checkout. Enters the nix devShell by itself. Failed checks and their output are listed at the end.
#
# Usage: scripts/check.sh [--fix] [--no-bundle]
#   --fix: format the Rust and TypeScript code instead of only checking it.
#   --no-bundle: only check; do not build the .app.
set -uo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
fix=false
bundle=true
for arg in "$@"; do
    case "$arg" in
    --fix) fix=true ;;
    --no-bundle) bundle=false ;;
    *)
        echo "error: unknown option $arg" >&2
        exit 2
        ;;
    esac
done

if [[ -z "${IN_NIX_SHELL:-}" ]]; then
    exec nix develop "$root" -c "$root/scripts/check.sh" "$@"
fi
cd "$root" || exit 2

common_dir="$(git rev-parse --path-format=absolute --git-common-dir)" || exit 2
bundle_args=()
if [[ "$(git rev-parse --path-format=absolute --git-dir)" != "$common_dir" ]]; then
    bundle_args+=(--test)
    if [[ -z "${NOCTIS_LIBGHOSTTY_DIR:-}" && ! -d target/libghostty ]]; then
        export NOCTIS_LIBGHOSTTY_DIR="${common_dir%/.git}/target/libghostty"
    fi
fi

logs="$(mktemp -d)"
trap 'rm -rf "$logs"' EXIT
names=()
failed=()

# run <name> <command...>: runs one check, keeping its output and result.
run() {
    local name="$1"
    shift
    "$@" >"$logs/$name.log" 2>&1
    echo $? >"$logs/$name.status"
}

# finish <name...>: waits for the checks that are running and notes their results.
finish() {
    wait
    local name
    for name in "$@"; do
        names+=("$name")
        [[ "$(cat "$logs/$name.status" 2>/dev/null)" == 0 ]] || failed+=("$name")
    done
}

js() { pnpm -C crates/shell-macos/js --silent "$@"; }

if $fix; then
    rust_format=(cargo fmt --all)
else
    rust_format=(cargo fmt --all --check)
fi

# The tests write the types the TypeScript check reads, and the scripts' output is embedded by the
# Rust builds after it, so only what needs neither runs alongside another check.
run rust-format "${rust_format[@]}" &
run licenses scripts/licenses.sh --check &
run js-install js install --frozen-lockfile --prefer-offline &
finish rust-format licenses js-install
run rust-tests cargo test -q --workspace
finish rust-tests
if $fix; then
    run js-format js fmt
    finish js-format
fi
run js-check js check
run js-build js build
finish js-check js-build
run clippy cargo clippy -q --workspace --all-targets --message-format=short -- -D warnings
finish clippy

if $bundle; then
    if ((${#failed[@]} == 0)); then
        run bundle scripts/bundle.sh "${bundle_args[@]}"
        finish bundle
    else
        echo "bundle: skipped, because a check failed"
    fi
fi

for name in "${failed[@]}"; do
    printf '\n==> %s failed\n' "$name"
    cat "$logs/$name.log"
done
if ((${#failed[@]} > 0)); then
    printf '\nFAILED: %s\n' "${failed[*]}"
    exit 1
fi
echo "OK: ${names[*]}"
if $bundle; then
    tail -n 1 "$logs/bundle.log"
fi
