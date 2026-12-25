#!/usr/bin/env bash
# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.
#
# Builds Noctis into target/<profile>/Noctis.app.
# Some macOS features, such as notifications, only work when launched from the .app.
#
# Usage: scripts/bundle.sh [--release] [--test]
#   --test: a test build. Bundle ID <ID>.test (in the .app and embedded in the executable), no URL
#           schemes or document types (never a candidate to open links or files), and it always runs
#           with a temporary profile, so it keeps apart from the installed app's settings and data.
#           Required outside the main checkout (in a git worktree); scripts/release.sh is exempt.
# Run: open target/debug/Noctis.app
#      (run target/debug/Noctis.app/Contents/MacOS/noctis directly to see logs)
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
# The bundle ID is defined once, in noctis-agent (which launches Noctis by it). macOS keys data and
# permissions (notifications, camera and so on) to it, so it must not change after release.
BUNDLE_ID="$(sed -n 's/^const BUNDLE_ID: &str = "\(.*\)";$/\1/p' "$root/crates/agent-bridge/src/main.rs")"
if [[ -z "$BUNDLE_ID" ]]; then
    echo "error: BUNDLE_ID not found in crates/agent-bridge/src/main.rs" >&2
    exit 1
fi

profile="debug"
cargo_args=()
unset NOCTIS_BUNDLE_ID
test_build=false
for arg in "$@"; do
    case "$arg" in
    --release)
        profile="release"
        cargo_args+=(--release)
        ;;
    --test)
        test_build=true
        BUNDLE_ID="$BUNDLE_ID.test"
        export NOCTIS_BUNDLE_ID="$BUNDLE_ID"
        ;;
    *)
        echo "error: unknown option $arg" >&2
        exit 1
        ;;
    esac
done

# An app with the real bundle ID built in a worktree can become the default browser and use the
# installed app's data.
if ! $test_build && [[ -z "${NOCTIS_RELEASE_BUILD:-}" ]] &&
    [[ "$(git -C "$root" rev-parse --git-dir)" != "$(git -C "$root" rev-parse --git-common-dir)" ]]; then
    echo "error: this is a git worktree; build with scripts/bundle.sh --test" >&2
    exit 1
fi

cd "$root"
scripts/licenses.sh --check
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

# The Nix toolchain links its own copy of Apple's libiconv (same exports and compatibility version as the
# OS's); point the executables at the OS's. Stop if anything else outside the OS is loaded or searched.
for binary in "$contents/MacOS/noctis" "$contents/MacOS/noctis-agent"; do
    while read -r dylib; do
        if [[ "$dylib" == /nix/store/*-libiconv-*/lib/libiconv.2.dylib ]]; then
            install_name_tool -change "$dylib" /usr/lib/libiconv.2.dylib "$binary" 2>&1 |
                { grep -v 'invalidate the code signature' >&2 || true; }
        fi
    done < <(otool -L "$binary" | tail -n +2 | awk '{print $1}')
    outside="$(
        otool -L "$binary" | tail -n +2 | awk '{print $1}'
        otool -l "$binary" | awk '$1 == "cmd" { rpath = ($2 == "LC_RPATH") } rpath && $1 == "path" { print $2 }'
    )"
    outside="$(grep -v -E '^(/usr/lib/|/System/)' <<<"$outside" || true)"
    if [[ -n "$outside" ]]; then
        echo "error: $(basename "$binary") loads or searches outside /usr/lib and /System:" >&2
        echo "$outside" >&2
        exit 1
    fi
done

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
set_key CFBundleIconFile AppIcon
set_key CFBundleIconName AppIcon
plutil -replace NSHighResolutionCapable -bool true "$plist"
if $test_build; then
    plutil -remove CFBundleURLTypes "$plist"
    plutil -remove CFBundleDocumentTypes "$plist"
fi
plutil -lint -s "$plist"

# Compile the Icon Composer icon with Xcode's actool, skipped while the icon is unchanged.
# The Nix devShell points DEVELOPER_DIR, SDKROOT and xcrun at its SDK, which has no actool, so use Xcode's.
icon="$root/crates/shell-macos/AppIcon.icon"
icon_out="$root/target/app-icon"
actool_args=(--platform macosx --minimum-deployment-target 26.0 --app-icon AppIcon
    --output-format human-readable-text --errors --warnings)
icon_hash="$(cd "$icon" && { echo "${actool_args[*]}"; find . -type f ! -name .DS_Store -print0 | sort -z | xargs -0 shasum; } | shasum | cut -d' ' -f1)"
if [[ "$(cat "$icon_out/hash" 2>/dev/null)" != "$icon_hash" ]]; then
    xcode="$(env -u DEVELOPER_DIR /usr/bin/xcode-select -p)"
    if ! env -u SDKROOT DEVELOPER_DIR="$xcode" /usr/bin/xcrun --find actool >/dev/null 2>&1; then
        echo "error: actool not found in $xcode; install Xcode and select it with xcode-select" >&2
        exit 1
    fi
    rm -rf "$icon_out"
    mkdir -p "$icon_out"
    if ! env -u SDKROOT DEVELOPER_DIR="$xcode" /usr/bin/xcrun actool "$icon" --compile "$icon_out" \
        --output-partial-info-plist "$icon_out/partial.plist" "${actool_args[@]}" >"$icon_out/log" 2>&1 ||
        grep -q ': error:' "$icon_out/log" ||
        [[ ! -s "$icon_out/Assets.car" || ! -s "$icon_out/AppIcon.icns" ]]; then
        cat "$icon_out/log" >&2
        echo "error: actool did not produce Assets.car and AppIcon.icns from $icon" >&2
        rm -rf "$icon_out"
        exit 1
    fi
    grep ': warning:' "$icon_out/log" >&2 || true
    echo "$icon_hash" >"$icon_out/hash"
fi
mkdir -p "$contents/Resources"
cp "$icon_out/Assets.car" "$icon_out/AppIcon.icns" "$contents/Resources/"

# Noctis's license and the third-party licenses (Help > Third-Party Licenses opens them).
cp LICENSE licenses/ThirdPartyLicenses.html licenses/RustStandardLibrary.html "$contents/Resources/"

# The terminal's files: Ghostty's shell integration and terminfo from the libghostty build (libghostty
# finds terminfo at ghostty/../terminfo) and Noctis's own color themes. Ghostty's themes are not
# distributed (their licenses vary or are unknown).
ghostty_share="${NOCTIS_LIBGHOSTTY_DIR:-$root/target/libghostty}/share"
for required in ghostty/shell-integration/bash/ghostty.bash ghostty/shell-integration/zsh/.zshenv \
    ghostty/shell-integration/zsh/ghostty-integration terminfo/78/xterm-ghostty; do
    if [[ ! -f "$ghostty_share/$required" ]]; then
        echo "error: $ghostty_share/$required not found; run scripts/build-libghostty.sh" >&2
        exit 1
    fi
done
resources="$contents/Resources"
rm -rf "$resources/ghostty" "$resources/terminfo" "$resources/terminal-themes"
copy_tree() { ditto --norsrc --noextattr --noacl "$1" "$2"; }
copy_tree "$ghostty_share/ghostty/shell-integration" "$resources/ghostty/shell-integration"
copy_tree "$ghostty_share/terminfo" "$resources/terminfo"
copy_tree "$root/crates/shell-macos/terminal-themes" "$resources/terminal-themes"
if [[ -e "$resources/ghostty/themes" || ! -f "$resources/ghostty/shell-integration/zsh/.zshenv" ]]; then
    echo "error: unexpected terminal files in $resources/ghostty" >&2
    exit 1
fi
while IFS= read -r link; do
    if [[ "$(readlink "$link")" == /* ]]; then
        echo "error: $link points outside the app" >&2
        exit 1
    fi
done < <(find "$resources/ghostty" "$resources/terminfo" "$resources/terminal-themes" -type l)

# One .lproj per UI language so macOS knows the app's localizations (the UI language follows them);
# each holds the translated permission descriptions.
rm -rf "$contents/Resources"/*.lproj
for dir in "$root"/crates/shell-macos/locales/*/; do
    language="$(basename "$dir")"
    mkdir -p "$contents/Resources/$language.lproj"
    cp "$dir/InfoPlist.strings" "$contents/Resources/$language.lproj/"
done

# Ad hoc signature with the Hardened Runtime and entitlements of a notarized build (scripts/release.sh
# signs again with a Developer ID), inside out. The signature changes every build, so camera and other
# permissions may be asked again. Debug builds may also be attached to by a debugger.
entitlements="$root/target/$profile/Noctis.entitlements"
cp "$root/crates/shell-macos/Noctis.entitlements" "$entitlements"
if [[ "$profile" == "debug" ]]; then
    /usr/libexec/PlistBuddy -c "Add :com.apple.security.get-task-allow bool true" "$entitlements"
fi
quiet() { "$@" 2>&1 | { grep -v 'replacing existing signature' >&2 || true; }; }
quiet codesign --force --sign - --options runtime "$contents/MacOS/noctis-agent"
quiet codesign --force --sign - --options runtime --entitlements "$entitlements" --identifier "$BUNDLE_ID" "$app"
echo "$app"
