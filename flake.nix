{
  description = "noctis - a WebKit-based web browser for macOS";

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
        packages = [ rustToolchain ];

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
