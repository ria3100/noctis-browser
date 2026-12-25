#!/usr/bin/env bash
# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.
#
# Builds the release disk image target/release/Noctis-<version>.dmg from a clean work tree:
# release build, Developer ID signature (inside out), disk image, its signature, notarization,
# stapling and a Gatekeeper check, then prints its SHA-256 and writes the cask with it to
# target/release/noctis.rb. Publishing and tagging are done by hand
# (docs/RELEASING.md). Run in the Nix devShell: nix develop -c scripts/release.sh
#
# Usage: scripts/release.sh [--identity <name>] [--notary-profile <name>]
#        scripts/release.sh --unsigned
#   --identity        Developer ID Application identity (or NOCTIS_SIGN_IDENTITY)
#   --notary-profile  notarytool keychain profile, made with `xcrun notarytool store-credentials`
#                     (or NOCTIS_NOTARY_PROFILE)
#   --unsigned        stop after making the disk image, keeping the ad hoc signature; the image is
#                     named ...-UNSIGNED-NOT-FOR-DISTRIBUTION.dmg and cannot be distributed
set -euo pipefail

identity="${NOCTIS_SIGN_IDENTITY:-}"
notary_profile="${NOCTIS_NOTARY_PROFILE:-}"
unsigned=false
while [[ $# -gt 0 ]]; do
    case "$1" in
        --identity) identity="$2"; shift 2 ;;
        --notary-profile) notary_profile="$2"; shift 2 ;;
        --unsigned) unsigned=true; shift ;;
        *) echo "error: unknown argument $1" >&2; exit 1 ;;
    esac
done

root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"

if [[ -n "$(git status --porcelain)" ]]; then
    echo "error: the work tree has changes; release from a clean checkout" >&2
    exit 1
fi
if ! $unsigned; then
    if [[ -z "$identity" || -z "$notary_profile" ]]; then
        echo "error: set the signing identity and notarytool profile (or pass --unsigned)" >&2
        exit 1
    fi
    if ! security find-identity -v -p codesigning | grep -qF "\"$identity\""; then
        echo "error: the signing identity is not in the keychain" >&2
        exit 1
    fi
fi

# Keep the build machine's paths out of the executables (panic locations and the like).
sysroot="$(rustc --print sysroot)"
rust_version="$(rustc --version | cut -d' ' -f2)"
RUSTFLAGS="${RUSTFLAGS:-} --remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}/registry/src=/cargo/registry/src"
RUSTFLAGS+=" --remap-path-prefix=$sysroot=/rustc/$rust_version --remap-path-prefix=$root=/noctis"
export RUSTFLAGS
app="$(NOCTIS_RELEASE_BUILD=1 scripts/bundle.sh --release | tail -n 1)"
macos="$app/Contents/MacOS"
for binary in "$macos/noctis" "$macos/noctis-agent"; do
    leaked="$(strings -a "$binary" | grep -E '/Users/|/nix/store/' || true)"
    if [[ -n "$leaked" ]]; then
        echo "error: $(basename "$binary") contains paths of the build machine:" >&2
        echo "$leaked" | head -n 20 >&2
        exit 1
    fi
done

entitlements="$root/crates/shell-macos/Noctis.entitlements"
bundle_id="$(plutil -extract CFBundleIdentifier raw "$app/Contents/Info.plist")"
if ! $unsigned; then
    codesign --force --timestamp --options runtime --sign "$identity" "$macos/noctis-agent"
    codesign --force --timestamp --options runtime --sign "$identity" --entitlements "$entitlements" \
        --identifier "$bundle_id" "$app"
fi
codesign --verify --deep --strict "$app"

version="$(plutil -extract CFBundleShortVersionString raw "$app/Contents/Info.plist")"
name="Noctis-$version"
$unsigned && name+="-UNSIGNED-NOT-FOR-DISTRIBUTION"
dmg="$root/target/release/$name.dmg"
staging="$(mktemp -d)"
trap 'rm -rf "$staging"' EXIT
ditto "$app" "$staging/Noctis.app"
ln -s /Applications "$staging/Applications"
rm -f "$dmg"
hdiutil create -quiet -volname "Noctis $version" -srcfolder "$staging" -format UDZO -ov "$dmg"

if $unsigned; then
    echo "warning: $dmg is ad hoc signed and not notarized; do not distribute it" >&2
else
    codesign --force --timestamp --sign "$identity" "$dmg"
    result="$(xcrun notarytool submit "$dmg" --keychain-profile "$notary_profile" --wait --output-format json)"
    status="$(python3 -c 'import json, sys; print(json.load(sys.stdin).get("status", ""))' <<<"$result")"
    if [[ "$status" != "Accepted" ]]; then
        echo "error: notarization ended as '$status'; see xcrun notarytool log <id> --keychain-profile <profile>:" >&2
        echo "$result" >&2
        exit 1
    fi
    xcrun stapler staple "$dmg"
    spctl --assess --type open --context context:primary-signature --verbose "$dmg"
fi
sha256="$(shasum -a 256 "$dmg" | cut -d' ' -f1)"
echo "$sha256  $dmg"
if ! $unsigned; then
    # The cask for the tap, with this release's version and checksum.
    sed -e "s/^  version \".*\"$/  version \"$version\"/" -e "s/^  sha256 \".*\"$/  sha256 \"$sha256\"/" \
        packaging/homebrew/noctis.rb >target/release/noctis.rb
    echo "target/release/noctis.rb"
fi
