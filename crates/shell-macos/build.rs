// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! - Embeds Info.plist in the `__TEXT,__info_plist` section so macOS can read it even when the binary runs outside a `.app`.
//! - Builds and links the Swift bridge (`swift/*.swift`), which exposes Swift-only APIs as C functions.

use std::path::Path;
use std::process::Command;

const SWIFT_SOURCES: &[&str] = &["swift/Translate.swift", "swift/Assistant.swift"];

/// Must match `darwinMinVersionHook` in flake.nix.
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
    // The Swift runtime ships with the OS (/usr/lib/swift); link against the Xcode SDK's .tbd files
    // because the nix SDK lacks them (e.g. libswiftCore).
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

/// Runs Xcode's xcrun with SDKROOT and DEVELOPER_DIR removed, since the nix shell points them at the nix SDK.
fn xcrun() -> Command {
    let mut command = Command::new("/usr/bin/xcrun");
    command.env_remove("SDKROOT").env_remove("DEVELOPER_DIR");
    command
}
