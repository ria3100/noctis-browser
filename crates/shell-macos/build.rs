// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! - Embeds Info.plist in the `__TEXT,__info_plist` section so macOS can read it even when the binary runs outside a `.app`.
//! - Builds and links the Swift bridge (`swift/*.swift`), which exposes Swift-only APIs as C functions.
//! - Builds and links the Swift UI: the `DesignSystem` module (`swift/DesignSystem`) and the
//!   screens (`swift/UI`, module `NoctisUI`), with `L10n` keys generated from the English catalog
//!   so a missing string fails the Swift build. A module is rebuilt only when its inputs change.
//! - Lists the UI string catalogs (`locales/<language>/*.ftl`) for `i18n` to embed.

use std::fmt::Write as _;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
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
    build_swift_ui(manifest);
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

/// Flags for the Swift UI modules: Swift 6 with main-actor isolation by default, as SwiftUI code.
fn swift_ui_flags() -> Vec<String> {
    let optimization = if std::env::var("PROFILE").as_deref() == Ok("release") {
        "-O"
    } else {
        "-Onone"
    };
    [
        "-parse-as-library",
        "-emit-library",
        "-static",
        optimization,
        "-swift-version",
        "6",
        "-default-isolation",
        "MainActor",
        "-target",
        SWIFT_TARGET,
    ]
    .map(str::to_owned)
    .to_vec()
}

fn swift_files(dir: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let mut pending = vec![dir.to_path_buf()];
    while let Some(dir) = pending.pop() {
        for entry in std::fs::read_dir(&dir)
            .expect("readable Swift directory")
            .filter_map(Result::ok)
        {
            let path = entry.path();
            if path.is_dir() {
                pending.push(path);
            } else if path.extension().is_some_and(|e| e == "swift") {
                files.push(path);
            }
        }
    }
    files.sort();
    files
}

/// Builds `module` unless the stamp next to `library` says these inputs already built it.
fn swift_module(module: &str, library: &Path, args: &[String], inputs: &[PathBuf]) -> u64 {
    let mut hasher = DefaultHasher::new();
    args.hash(&mut hasher);
    for input in inputs {
        input.hash(&mut hasher);
        std::fs::read(input)
            .expect("readable Swift input")
            .hash(&mut hasher);
    }
    let hash = hasher.finish();
    let stamp = library.with_extension("stamp");
    if library.exists() && std::fs::read_to_string(&stamp).ok() == Some(hash.to_string()) {
        return hash;
    }
    let status = xcrun()
        .arg("swiftc")
        .args(args)
        .args(["-module-name", module, "-o"])
        .arg(library)
        .args(
            inputs
                .iter()
                .filter(|p| p.extension().is_some_and(|e| e == "swift")),
        )
        .status()
        .expect("cannot run swiftc (Xcode is required)");
    assert!(
        status.success(),
        "building the Swift module {module} failed"
    );
    std::fs::write(&stamp, hash.to_string()).expect("writable OUT_DIR");
    hash
}

fn build_swift_ui(manifest: &Path) {
    let out = PathBuf::from(std::env::var("OUT_DIR").expect("cargo sets OUT_DIR"));
    let modules = out.join("swift-modules");
    std::fs::create_dir_all(&modules).expect("writable OUT_DIR");
    let design = manifest.join("swift/DesignSystem/Sources");
    let ui = manifest.join("swift/UI");
    println!("cargo:rerun-if-changed={}", design.display());
    println!("cargo:rerun-if-changed={}", ui.display());

    let mut args = swift_ui_flags();
    args.extend(["-emit-module".to_owned(), "-emit-module-path".to_owned()]);
    args.push(
        modules
            .join("DesignSystem.swiftmodule")
            .display()
            .to_string(),
    );
    let design_hash = swift_module(
        "DesignSystem",
        &out.join("libnoctis_design.a"),
        &args,
        &swift_files(&design),
    );

    let strings = out.join("L10n.swift");
    let source = l10n_source(&manifest.join("locales/en"));
    if std::fs::read_to_string(&strings).ok().as_deref() != Some(source.as_str()) {
        std::fs::write(&strings, source).expect("writable OUT_DIR");
    }
    let mut args = swift_ui_flags();
    args.extend([
        "-I".to_owned(),
        modules.display().to_string(),
        "-I".to_owned(),
        ui.join("Bridge").display().to_string(),
        // Rebuild when DesignSystem changes.
        format!("-DDESIGN_SYSTEM_{design_hash}"),
    ]);
    let mut inputs = swift_files(&ui);
    inputs.push(strings);
    inputs.push(ui.join("Bridge/noctis_ui.h"));
    swift_module("NoctisUI", &out.join("libnoctis_ui.a"), &args, &inputs);

    println!("cargo:rustc-link-lib=static=noctis_ui");
    println!("cargo:rustc-link-lib=static=noctis_design");
}

/// `L10n`: one Swift property or function per message of the English catalog, with a parameter
/// per Fluent variable.
fn l10n_source(english: &Path) -> String {
    let mut files: Vec<_> = std::fs::read_dir(english)
        .expect("locales/en exists")
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|e| e == "ftl"))
        .collect();
    files.sort();
    let mut messages: Vec<(String, Vec<String>)> = Vec::new();
    for file in files {
        let text = std::fs::read_to_string(&file).expect("readable catalog");
        for line in text.lines() {
            let starts_message = line.chars().next().is_some_and(|c| c.is_ascii_lowercase());
            if starts_message && let Some((key, value)) = line.split_once('=') {
                messages.push((key.trim().to_owned(), Vec::new()));
                collect_variables(value, &mut messages.last_mut().expect("just pushed").1);
            } else if line.starts_with([' ', '\t'])
                && let Some((_, variables)) = messages.last_mut()
            {
                collect_variables(line, variables);
            }
        }
    }
    let mut code = String::from(
        "// Generated by build.rs from locales/en; do not edit.\n\npublic enum L10n {\n",
    );
    for (key, variables) in &messages {
        let name = swift_camel(key);
        if variables.is_empty() {
            let _ = writeln!(
                code,
                "    public static var `{name}`: String {{ localized({key:?}) }}"
            );
        } else {
            let parameters: Vec<String> = variables
                .iter()
                .map(|v| format!("`{}`: any L10nArgument", swift_camel(v)))
                .collect();
            let arguments: Vec<String> = variables
                .iter()
                .map(|v| format!("{v:?}: `{}`", swift_camel(v)))
                .collect();
            let _ = writeln!(
                code,
                "    public static func `{name}`({}) -> String {{ localized({key:?}, [{}]) }}",
                parameters.join(", "),
                arguments.join(", ")
            );
        }
    }
    code.push_str("}\n");
    code
}

/// Adds the names of the `{ $variable }` placeables in `text`.
fn collect_variables(text: &str, variables: &mut Vec<String>) {
    for placeable in text.split('{').skip(1) {
        let Some(rest) = placeable.trim_start().strip_prefix('$') else {
            continue;
        };
        let name: String = rest
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
            .collect();
        if !name.is_empty() && !variables.contains(&name) {
            variables.push(name);
        }
    }
}

fn swift_camel(key: &str) -> String {
    let mut out = String::new();
    let mut upper = false;
    for c in key.chars() {
        if c == '-' || c == '_' {
            upper = true;
        } else if upper {
            out.extend(c.to_uppercase());
            upper = false;
        } else {
            out.push(c);
        }
    }
    out
}
