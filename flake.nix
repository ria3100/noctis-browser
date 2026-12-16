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
      # rust-toolchain.toml を唯一のバージョン指定元にする
      rustToolchain = pkgs.rust-bin.fromRustupToolchainFile ./rust-toolchain.toml;
    in
    {
      devShells.${system}.default = pkgs.mkShell {
        packages = [ rustToolchain ];

        # SDK と最低対応バージョンは buildInputs に置く（packages だと stdenv 既定の SDK と衝突する）
        buildInputs = [
          pkgs.apple-sdk_26
          # macOS 26 以降だけを対象にする（Liquid Glass などの新しい API をそのまま使うため）
          (pkgs.darwinMinVersionHook "26.0")
        ];

        shellHook = ''
          # rustup（~/.cargo/bin）よりこのプロジェクトの toolchain を優先する
          export PATH="${rustToolchain}/bin:$PATH"
        '';
      };

      formatter.${system} = pkgs.nixfmt-rfc-style;
    };
}
