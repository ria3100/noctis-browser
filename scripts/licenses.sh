#!/usr/bin/env bash
# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.
#
# Regenerates the third-party licenses bundled into the app (licenses/ThirdPartyLicenses.html and
# licenses/RustStandardLibrary.html) from the license files of what the executables include:
# Rust crates (cargo-about), the Rust standard library, and libghostty's parts and the terminal files
# bundled into the app (licenses/libghostty.json).
# Run in the Nix devShell after scripts/build-libghostty.sh.
#
# Usage: scripts/licenses.sh           regenerate
#        scripts/licenses.sh --check   fail if the inputs changed since the files were generated
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
out="$root/licenses"
cd "$root"

# npm packages imported by the injected scripts would be bundled into js/dist.
npm_imports() {
    grep -rhoE "from ['\"][^./'\"][^'\"]*['\"]" crates/shell-macos/js/src | sort -u || true
}

inputs_hash() {
    {
        cat Cargo.lock Cargo.toml crates/*/Cargo.toml rust-toolchain.toml flake.lock \
            licenses/about.toml licenses/libghostty.json licenses/texts/* scripts/licenses.sh scripts/licenses.py
        grep '^GHOSTTY_VERSION=' scripts/build-libghostty.sh
        npm_imports
    } | shasum -a 256 | cut -d' ' -f1
}

hash="$(inputs_hash)"
if [[ "${1:-}" == "--check" ]]; then
    if ! grep -q "inputs: $hash" "$out/ThirdPartyLicenses.html" 2>/dev/null; then
        echo "error: licenses/ThirdPartyLicenses.html is out of date; run scripts/licenses.sh in the Nix devShell" >&2
        exit 1
    fi
    exit 0
fi

if [[ -n "$(npm_imports)" ]]; then
    echo "error: the injected scripts import npm packages; add their licenses to scripts/licenses.sh:" >&2
    npm_imports >&2
    exit 1
fi

ghostty_version="$(sed -n 's/^GHOSTTY_VERSION="\(.*\)"$/\1/p' scripts/build-libghostty.sh)"
ghostty="$root/target/ghostty-src/$ghostty_version"
if [[ ! -d "$ghostty/zig-pkg" ]]; then
    echo "error: $ghostty has no Zig packages; run scripts/build-libghostty.sh first" >&2
    exit 1
fi
zig_src="$(nix build --no-link --print-out-paths --inputs-from "$root" nixpkgs#zig.src)"

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
cargo about generate --frozen -c licenses/about.toml --format json -o "$tmp/about.json" 2>/dev/null
cargo tree -q --frozen -e normal,no-proc-macro --target aarch64-apple-darwin \
    -p noctis-shell-macos -p noctis-agent-bridge --prefix none -f '{p}' | sort -u >"$tmp/runtime"

install -m 644 "$(rustc --print sysroot)/share/doc/rust/COPYRIGHT-library.html" "$out/RustStandardLibrary.html"
python3 scripts/licenses.py "$tmp/about.json" "$tmp/runtime" licenses/libghostty.json "$ghostty" "$zig_src" \
    "$out/RustStandardLibrary.html" "$hash" "$out/ThirdPartyLicenses.html"
