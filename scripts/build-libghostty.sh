#!/usr/bin/env bash
# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.
#
# 下部ターミナルに組み込む libghostty（Ghostty の埋め込み用ライブラリ）をソースからビルドし、
# target/libghostty に置く。crates/ghostty-sys がここにリンクする。
#
# 必要なもの:
# - Xcode と Metal Toolchain（未導入なら `xcodebuild -downloadComponent MetalToolchain`）
# - Nix（Zig は flake.lock の nixpkgs から取る）
#
# 使い方: scripts/build-libghostty.sh
set -euo pipefail

# Ghostty のバージョン。上げるときは crates/ghostty-sys/src/bindings.rs も作り直す
GHOSTTY_VERSION="v1.4.0"

root="$(cd "$(dirname "$0")/.." && pwd)"
src="$root/target/ghostty-src/$GHOSTTY_VERSION"
out="$root/target/libghostty"

if [ ! -d "$src" ]; then
  mkdir -p "$(dirname "$src")"
  git clone --depth 1 --branch "$GHOSTTY_VERSION" https://github.com/ghostty-org/ghostty "$src"
fi

# Zig は flake.lock の nixpkgs のものを使う
zig="$(nix build --no-link --print-out-paths --inputs-from "$root" nixpkgs#zig)/bin/zig"

# Nix の開発シェル（apple-sdk）の環境変数や xcrun が残っていると Xcode の SDK を見つけられないため、
# システム標準の PATH だけの環境で Zig を動かす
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
# シェル統合・terminfo・テーマ（GHOSTTY_RESOURCES_DIR で参照する）
cp -R "$src/zig-out/share/ghostty" "$src/zig-out/share/terminfo" "$out/share/"
echo "libghostty $GHOSTTY_VERSION -> $out"
