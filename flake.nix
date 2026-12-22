{
  description = "Noctis - a WebKit-based web browser for macOS";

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
      # rust-toolchain.toml is the single source of the toolchain version.
      rustToolchain = pkgs.rust-bin.fromRustupToolchainFile ./rust-toolchain.toml;
    in
    {
      devShells.${system}.default = pkgs.mkShell {
        packages = [
          rustToolchain
          # TypeScript tooling for the embedded scripts (crates/shell-macos/js); packages come from pnpm.
          pkgs.nodejs_24
          pkgs.pnpm
          # Generates the Rust part of the third-party licenses (scripts/licenses.sh).
          pkgs.cargo-about
        ];

        # The SDK and minimum version go in buildInputs; in packages they clash with the stdenv default SDK.
        buildInputs = [
          pkgs.apple-sdk_26
          (pkgs.darwinMinVersionHook "26.0")
        ];

        shellHook = ''
          # Prefer this project's toolchain over rustup's (~/.cargo/bin).
          export PATH="${rustToolchain}/bin:$PATH"
        '';
      };

      formatter.${system} = pkgs.nixfmt-rfc-style;
    };
}
