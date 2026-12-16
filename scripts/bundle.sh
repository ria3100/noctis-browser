#!/usr/bin/env bash
# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.
#
# noctis をビルドし、target/<profile>/noctis.app にまとめる。
# macOS の通知などは .app から起動しないと使えない。
#
# 使い方: scripts/bundle.sh [--release]
# 起動: open target/debug/noctis.app
#       （ログを見るなら target/debug/noctis.app/Contents/MacOS/noctis を直接実行する）
set -euo pipefail

# バンドル ID（仮。公開前に決め直す。変えると通知・カメラなどの許可はやり直しになる）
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

app="$root/target/$profile/noctis.app"
contents="$app/Contents"
mkdir -p "$contents/MacOS"
# 上書きせずに消してから置く（署名済みのファイルを同じ場所で書き換えると、起動したときに OS に止められる）
rm -f "$contents/MacOS/noctis" "$contents/MacOS/noctis-agent"
cp "$root/target/$profile/noctis" "$contents/MacOS/noctis"
# エージェント（Claude Code・agy）が起動する MCP の中継
cp "$root/target/$profile/noctis-agent" "$contents/MacOS/noctis-agent"

# 実行ファイルに埋め込んでいる Info.plist に、.app に必要な項目を足す
plist="$contents/Info.plist"
cp "$root/crates/shell-macos/Info.plist" "$plist"
set_key() { plutil -replace "$1" -string "$2" "$plist"; }
set_key CFBundleIdentifier "$BUNDLE_ID"
set_key CFBundleExecutable noctis
set_key CFBundleDisplayName noctis
set_key CFBundlePackageType APPL
set_key CFBundleShortVersionString "$version"
set_key CFBundleVersion "$version"
set_key CFBundleDevelopmentRegion ja
set_key LSMinimumSystemVersion 26.0
set_key NSPrincipalClass NSApplication
plutil -replace NSHighResolutionCapable -bool true "$plist"
plutil -lint -s "$plist"

# アドホック署名（ビルドのたびに署名が変わるため、カメラなどの許可は尋ね直されることがある）
codesign --force --sign - --identifier "$BUNDLE_ID" "$app"
echo "$app"
