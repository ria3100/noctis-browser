# Releasing

How to publish a release of Noctis: a notarized disk image on GitHub and a Homebrew cask in a tap.

## One-time setup

1. Join the Apple Developer Program and create a **Developer ID Application** certificate
   (Xcode > Settings > Accounts > Manage Certificates, or developer.apple.com). Check that it is in the keychain:
   `security find-identity -v -p codesigning`.
2. Store notarization credentials in the keychain under a profile name, with an app-specific password
   from account.apple.com and your team ID:
   `xcrun notarytool store-credentials <profile>`.
3. Create the tap repository `ria3100/homebrew-tap` with an empty `Casks/` folder.

The identity and the profile name stay outside the repository. Pass them as environment variables
(`NOCTIS_SIGN_IDENTITY`, `NOCTIS_NOTARY_PROFILE`) or as `--identity` / `--notary-profile`.

## Each release

1. Set the version in `[workspace.package]` of `Cargo.toml`, update `packaging/homebrew/noctis.rb`'s
   `version`, commit, and make sure the work tree is clean.
2. If dependencies changed (including `GHOSTTY_VERSION`), run `nix develop -c scripts/licenses.sh` and commit the result
   (`scripts/bundle.sh` stops while it is out of date).
3. Build, sign, notarize and check the disk image:

   ```sh
   NOCTIS_SIGN_IDENTITY="Developer ID Application: <name> (<team ID>)" \
   NOCTIS_NOTARY_PROFILE=<profile> \
   nix develop -c scripts/release.sh
   ```

   This writes `target/release/Noctis-<version>.dmg`, prints its SHA-256 and writes the cask with it to
   `target/release/noctis.rb`. `scripts/release.sh --unsigned` stops after making the image (named
   `…-UNSIGNED-NOT-FOR-DISTRIBUTION.dmg`) and needs no certificate; that image is not for distribution.
4. Tag the commit `v<version>` and push the tag.
5. Create a GitHub release for the tag and attach `Noctis-<version>.dmg`
   (the cask downloads it from `releases/download/v<version>/Noctis-<version>.dmg`).
6. Copy `target/release/noctis.rb` to `Casks/noctis.rb` in the tap, check it with `brew style` and
   `brew audit --cask noctis`, and push. Users then install with `brew install --cask ria3100/tap/noctis`.

## Notes

- Changing the bundle ID (`BUNDLE_ID` in `crates/agent-bridge/src/main.rs`) after a release separates
  users' settings, site data and permissions from the earlier builds.
- `scripts/bundle.sh` copies Ghostty's shell integration and terminfo from the libghostty build into
  `Contents/Resources/ghostty` and `Contents/Resources/terminfo`, and Noctis's terminal colors
  (`crates/shell-macos/terminal-themes`) into `Contents/Resources/terminal-themes`. It stops if a file is
  missing or Ghostty's themes end up in the app; Ghostty's themes are not distributed because many have
  unknown or non-free licenses. The bash and zsh shell integration is GPL-3.0-or-later.
- `licenses/texts` holds license texts that the Ghostty source tree lacks (GPL-3.0, bash-preexec, simdutf,
  Dear Bindings), downloaded from each project at the version Ghostty uses. When updating Ghostty, check
  those versions and replace the texts if they changed.
- The entitlements are in `crates/shell-macos/Noctis.entitlements`; `scripts/bundle.sh` already signs every
  build with them and the Hardened Runtime, ad hoc.
