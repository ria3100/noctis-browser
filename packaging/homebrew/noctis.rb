# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.

# Template of the Homebrew cask. scripts/release.sh writes a copy with the version and the disk
# image's SHA-256 filled in to target/release/noctis.rb, which goes into the tap (docs/RELEASING.md).
cask "noctis" do
  version "0.1.0"
  sha256 "0000000000000000000000000000000000000000000000000000000000000000"

  url "https://github.com/ria3100/noctis-browser/releases/download/v#{version}/Noctis-#{version}.dmg"
  name "Noctis"
  desc "Web browser with vertical tabs, spaces, a terminal and local AI agents"
  homepage "https://github.com/ria3100/noctis-browser"

  depends_on arch: :arm64
  depends_on macos: :tahoe

  app "Noctis.app"

  # ~/.noctis holds the spaces' work folders, the user's own files, so it is kept.
  zap trash: [
    "~/Library/Application Support/noctis",
    "~/Library/Caches/io.github.ria3100.noctis",
    "~/Library/HTTPStorages/io.github.ria3100.noctis",
    "~/Library/HTTPStorages/io.github.ria3100.noctis.binarycookies",
    "~/Library/Preferences/io.github.ria3100.noctis.plist",
    "~/Library/WebKit/io.github.ria3100.noctis",
  ]
end
