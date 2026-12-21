#!/usr/bin/env bash
# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.
#
# Builds Noctis into target/<profile>/Noctis.app.
# Some macOS features, such as notifications, only work when launched from the .app.
#
# Usage: scripts/bundle.sh [--release]
# Run: open target/debug/Noctis.app
#      (run target/debug/Noctis.app/Contents/MacOS/noctis directly to see logs)
set -euo pipefail

# Provisional bundle ID. Changing it resets notification, camera and other permissions.
BUNDLE_ID="dev.noctis.browser"

root="$(cd "$(dirname "$0")/.." && pwd)"
profile="debug"
cargo_args=()
if [[ "${1:-}" == "--release" ]]; then
    profile="release"
    cargo_args+=(--release)
fi

cd "$root"
cargo build -q -p noctis-shell-macos -p noctis-agent-bridge "${cargo_args[@]}"

version="$(cargo metadata --format-version 1 --no-deps |
    python3 -c 'import json, sys; print(next(p["version"] for p in json.load(sys.stdin)["packages"] if p["name"] == "noctis-shell-macos"))')"

app="$root/target/$profile/Noctis.app"
# The file system ignores case, so a bundle left with another spelling keeps its name; rename it.
old="$(find "$root/target/$profile" -maxdepth 1 -iname Noctis.app ! -name Noctis.app)"
if [[ -n "$old" ]]; then
    mv "$old" "$app.renaming"
    mv "$app.renaming" "$app"
fi
contents="$app/Contents"
mkdir -p "$contents/MacOS"
# Delete before copying: rewriting a signed file in place gets the app killed at launch.
rm -f "$contents/MacOS/noctis" "$contents/MacOS/noctis-agent"
cp "$root/target/$profile/noctis" "$contents/MacOS/noctis"
# MCP bridge launched by agents.
cp "$root/target/$profile/noctis-agent" "$contents/MacOS/noctis-agent"

# Add the keys an .app needs to the Info.plist that is also embedded in the executable.
plist="$contents/Info.plist"
cp "$root/crates/shell-macos/Info.plist" "$plist"
set_key() { plutil -replace "$1" -string "$2" "$plist"; }
set_key CFBundleIdentifier "$BUNDLE_ID"
set_key CFBundleExecutable noctis
set_key CFBundleDisplayName Noctis
set_key CFBundlePackageType APPL
set_key CFBundleShortVersionString "$version"
set_key CFBundleVersion "$version"
set_key CFBundleDevelopmentRegion en
set_key LSMinimumSystemVersion 26.0
set_key NSPrincipalClass NSApplication
plutil -replace NSHighResolutionCapable -bool true "$plist"
plutil -lint -s "$plist"

# One .lproj per UI language so macOS knows the app's localizations (the UI language follows them);
# each holds the translated permission descriptions.
rm -rf "$contents/Resources"/*.lproj
for dir in "$root"/crates/shell-macos/locales/*/; do
    language="$(basename "$dir")"
    mkdir -p "$contents/Resources/$language.lproj"
    cp "$dir/InfoPlist.strings" "$contents/Resources/$language.lproj/"
done

# Ad hoc signature; it changes every build, so camera and other permissions may be asked again.
codesign --force --sign - --identifier "$BUNDLE_ID" "$app"
echo "$app"
