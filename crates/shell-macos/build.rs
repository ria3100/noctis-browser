// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! - Embeds Info.plist in the `__TEXT,__info_plist` section so macOS can read it even when the binary runs outside a `.app`.
//! - Builds and links the Swift bridge (`swift/*.swift`), which exposes Swift-only APIs as C functions.
//! - Lists the UI string catalogs (`locales/<language>/*.ftl`) for `i18n` to embed.

use std::fmt::Write as _;
use std::path::Path;
use std::process::Command;

const SWIFT_SOURCES: &[&str] = &["swift/Translate.swift", "swift/Assistant.swift"];

/// Must match `darwinMinVersionHook` in flake.nix.
const SWIFT_TARGET: &str = "arm64-apple-macos26.0";

fn main() {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let plist = embedded_info_plist(manifest);
    println!(
        "cargo:rustc-link-arg-bins=-Wl,-sectcreate,__TEXT,__info_plist,{}",
        plist.display()
    );
    build_swift(manifest);
    list_locales(manifest);
}

/// Info.plist; for a test build (`NOCTIS_BUNDLE_ID`, set by `scripts/bundle.sh --test`), a copy
/// with that bundle ID and without the URL schemes and document types, so macOS never picks it to
/// open links or files.
fn embedded_info_plist(manifest: &Path) -> std::path::PathBuf {
    let plist = manifest.join("Info.plist");
    println!("cargo:rerun-if-changed={}", plist.display());
    println!("cargo:rerun-if-env-changed=NOCTIS_BUNDLE_ID");
    let Ok(id) = std::env::var("NOCTIS_BUNDLE_ID") else {
        return plist;
    };
    let out = Path::new(&std::env::var("OUT_DIR").expect("cargo sets OUT_DIR")).join("Info.plist");
    std::fs::copy(&plist, &out).expect("OUT_DIR is writable");
    for args in [
        &["-insert", "CFBundleIdentifier", "-string", &id][..],
        &["-remove", "CFBundleURLTypes"],
        &["-remove", "CFBundleDocumentTypes"],
    ] {
        let status = Command::new("plutil")
            .args(args)
            .arg(&out)
            .status()
            .expect("plutil runs");
        assert!(status.success(), "plutil {args:?} failed");
    }
    out
}

/// Writes `$OUT_DIR/locales.rs`: for each language directory, its `.ftl` files as `include_str!`.
fn list_locales(manifest: &Path) {
    let root = manifest.join("locales");
    println!("cargo:rerun-if-changed={}", root.display());
    let mut languages: Vec<_> = std::fs::read_dir(&root)
        .expect("locales/ exists")
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .collect();
    languages.sort();
    let mut code = String::from("pub(crate) const CATALOGS: &[(&str, &[&str])] = &[\n");
    for language in &languages {
        println!("cargo:rerun-if-changed={}", language.display());
        let mut files: Vec<_> = std::fs::read_dir(language)
            .expect("readable language directory")
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| path.extension().is_some_and(|e| e == "ftl"))
            .collect();
        files.sort();
        let name = language
            .file_name()
            .and_then(|n| n.to_str())
            .expect("UTF-8 language directory name");
        let _ = writeln!(code, "    ({name:?}, &[");
        for file in &files {
            println!("cargo:rerun-if-changed={}", file.display());
            let _ = writeln!(
                code,
                "        include_str!({:?}),",
                file.display().to_string()
            );
        }
        code.push_str("    ]),\n");
    }
    code.push_str("];\n");
    let out = std::env::var("OUT_DIR").expect("cargo sets OUT_DIR");
    std::fs::write(Path::new(&out).join("locales.rs"), code).expect("writable OUT_DIR");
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
        .expect("cannot run swiftc (Xcode or the Command Line Tools are required)");
    assert!(status.success(), "building the Swift bridge failed");

    println!("cargo:rustc-link-search=native={out}");
    println!("cargo:rustc-link-lib=static=noctis_swift");
    // The Swift runtime ships with the OS (/usr/lib/swift); link against the Xcode SDK's .tbd files
    // because the nix SDK lacks them (e.g. libswiftCore).
    let sdk = xcrun()
        .arg("--show-sdk-path")
        .output()
        .expect("cannot run xcrun");
    let sdk = String::from_utf8(sdk.stdout).expect("the SDK path is UTF-8");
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
