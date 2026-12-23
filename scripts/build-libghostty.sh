#!/usr/bin/env bash
# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.
#
# Builds libghostty (Ghostty's embedding library) from source into target/libghostty,
# which crates/ghostty-sys links against.
#
# Requires Xcode with the Metal Toolchain (`xcodebuild -downloadComponent MetalToolchain`)
# and Nix (Zig comes from the nixpkgs in flake.lock).
set -euo pipefail

# When bumping, regenerate crates/ghostty-sys/src/bindings.rs.
GHOSTTY_VERSION="v1.4.0"

root="$(cd "$(dirname "$0")/.." && pwd)"
src="$root/target/ghostty-src/$GHOSTTY_VERSION"
out="$root/target/libghostty"

if [ ! -d "$src" ]; then
  mkdir -p "$(dirname "$src")"
  git clone --depth 1 --branch "$GHOSTTY_VERSION" https://github.com/ghostty-org/ghostty "$src"
fi

zig="$(nix build --no-link --print-out-paths --inputs-from "$root" nixpkgs#zig)/bin/zig"

# Leftover Nix dev-shell variables (apple-sdk, xcrun) hide Xcode's SDK, so run Zig with a bare system PATH.
(
  cd "$src"
  env -i HOME="$HOME" PATH="/usr/bin:/bin:/usr/sbin:/sbin" \
    "$zig" build \
      -Demit-xcframework=true \
      -Demit-macos-app=false \
      -Dxcframework-target=native \
      -Doptimize=ReleaseFast \
      -Di18n=false
)

rm -rf "$out"
mkdir -p "$out/lib" "$out/include" "$out/share"
cp "$src/macos/GhosttyKit.xcframework/macos-arm64/libghostty-internal.a" "$out/lib/libghostty.a"
cp "$src/include/ghostty.h" "$out/include/"
# Shell integration, terminfo and themes (referenced via GHOSTTY_RESOURCES_DIR by debug builds run outside
# the app; scripts/bundle.sh copies all but the themes into the app).
cp -R "$src/zig-out/share/ghostty" "$src/zig-out/share/terminfo" "$out/share/"
echo "libghostty $GHOSTTY_VERSION -> $out"
