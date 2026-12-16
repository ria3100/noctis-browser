// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! - Info.plist（カメラ・マイク・位置情報を使う理由の説明など）を実行ファイルに埋め込む。
//!   .app にまとめずに実行しても macOS が読めるように、__TEXT,__info_plist セクションに置く。
//! - Swift の橋渡し（swift/*.swift。Swift 専用の API を C の関数として出す）をビルドしてリンクする。

use std::path::Path;
use std::process::Command;

/// Swift の橋渡しのソース
const SWIFT_SOURCES: &[&str] = &["swift/Translate.swift", "swift/Assistant.swift"];

/// 対応する macOS の最低バージョン（flake.nix の darwinMinVersionHook と同じ）
const SWIFT_TARGET: &str = "arm64-apple-macos26.0";

fn main() {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let plist = manifest.join("Info.plist");
    println!("cargo:rerun-if-changed={}", plist.display());
    println!(
        "cargo:rustc-link-arg-bins=-Wl,-sectcreate,__TEXT,__info_plist,{}",
        plist.display()
    );
    build_swift(manifest);
}

/// Swift の橋渡しを静的ライブラリにしてリンクする
fn build_swift(manifest: &Path) {
    let out = std::env::var("OUT_DIR").expect("cargo sets OUT_DIR");
    let library = Path::new(&out).join("libnoctis_swift.a");
    let sources: Vec<_> = SWIFT_SOURCES.iter().map(|s| manifest.join(s)).collect();
    for source in &sources {
        println!("cargo:rerun-if-changed={}", source.display());
    }
    let status = xcrun()
        .args([
            "swiftc",
            "-parse-as-library",
            "-emit-library",
            "-static",
            "-O",
            "-target",
            SWIFT_TARGET,
            "-module-name",
            "NoctisSwift",
            "-o",
        ])
        .arg(&library)
        .args(&sources)
        .status()
        .expect("swiftc を実行できない（Xcode か Command Line Tools が必要）");
    assert!(status.success(), "Swift の橋渡しのビルドに失敗した");

    println!("cargo:rustc-link-search=native={out}");
    println!("cargo:rustc-link-lib=static=noctis_swift");
    // Swift の標準ライブラリは OS に入っている（/usr/lib/swift）。リンクには Xcode の SDK の .tbd を使う
    // （nix の SDK には libswiftCore などの .tbd が入っていない）
    let sdk = xcrun()
        .arg("--show-sdk-path")
        .output()
        .expect("xcrun を実行できない");
    let sdk = String::from_utf8(sdk.stdout).expect("SDK のパスは UTF-8");
    println!(
        "cargo:rustc-link-search=native={}/usr/lib/swift",
        sdk.trim()
    );
    println!("cargo:rustc-link-arg-bins=-Wl,-rpath,/usr/lib/swift");
    for framework in ["Translation", "NaturalLanguage"] {
        println!("cargo:rustc-link-lib=framework={framework}");
    }
}

/// Xcode（または Command Line Tools）の xcrun。
/// nix の開発環境は SDKROOT と DEVELOPER_DIR を nix の SDK に向けるので、それを外して呼ぶ
fn xcrun() -> Command {
    let mut command = Command::new("/usr/bin/xcrun");
    command.env_remove("SDKROOT").env_remove("DEVELOPER_DIR");
    command
}
