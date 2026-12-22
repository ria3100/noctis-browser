// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Links the static libghostty built by scripts/build-libghostty.sh.

use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-env-changed=NOCTIS_LIBGHOSTTY_DIR");
    let dir = match std::env::var_os("NOCTIS_LIBGHOSTTY_DIR") {
        Some(dir) => PathBuf::from(dir),
        None => PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/libghostty"),
    };
    let lib = dir.join("lib");
    let archive = lib.join("libghostty.a");
    println!("cargo:rerun-if-changed={}", archive.display());
    assert!(
        archive.exists(),
        "libghostty not found ({}); run scripts/build-libghostty.sh",
        archive.display()
    );
    let dir = dir.canonicalize().expect("libghostty directory");

    println!(
        "cargo:rustc-link-search=native={}",
        dir.join("lib").display()
    );
    println!("cargo:rustc-link-lib=static=ghostty");
    println!("cargo:rustc-link-lib=c++");
    for framework in [
        "AppKit",
        "Carbon",
        "CoreFoundation",
        "CoreGraphics",
        "CoreText",
        "CoreVideo",
        "Foundation",
        "IOSurface",
        "Metal",
        "QuartzCore",
        "UniformTypeIdentifiers",
    ] {
        println!("cargo:rustc-link-lib=framework={framework}");
    }
    // Shell integration and terminfo; passed at runtime as GHOSTTY_RESOURCES_DIR. Only debug builds
    // point at the build directory, so release executables carry no path of the build machine.
    if std::env::var("PROFILE").as_deref() == Ok("debug") {
        println!(
            "cargo:rustc-env=NOCTIS_GHOSTTY_RESOURCES_DIR={}",
            dir.join("share/ghostty").display()
        );
    }
}
