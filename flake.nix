{
  description = "noctis - a Servo-based web browser";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixpkgs-unstable";
    rust-overlay = {
      url = "github:oxalica/rust-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  outputs =
    { nixpkgs, rust-overlay, ... }:
    let
      system = "aarch64-darwin";
      pkgs = import nixpkgs {
        inherit system;
        overlays = [ rust-overlay.overlays.default ];
      };
      # rust-toolchain.toml を唯一のバージョン指定元にする
      rustToolchain = pkgs.rust-bin.fromRustupToolchainFile ./rust-toolchain.toml;
      llvm = pkgs.llvmPackages_21; # Servo 0.6 LTS の要求は clang-19 以上。darwin stdenv の clang と揃える
    in
    {
      devShells.${system}.default = pkgs.mkShell.override { stdenv = llvm.stdenv; } {
        packages = [
          rustToolchain
          llvm.clang
          llvm.libclang
          llvm.lld
          pkgs.python3
          pkgs.cmake
          pkgs.pkg-config
          pkgs.gnumake
          pkgs.m4
          pkgs.apple-sdk_14
          (pkgs.darwinMinVersionHook "14.0")
        ];

        # bindgen（mozjs など）が参照する
        LIBCLANG_PATH = "${llvm.libclang.lib}/lib";

        shellHook = ''
          # rustup（~/.cargo/bin）より Nix の toolchain を優先する
          export PATH="${rustToolchain}/bin:$PATH"
        '';
      };

      formatter.${system} = pkgs.nixfmt-rfc-style;
    };
}
