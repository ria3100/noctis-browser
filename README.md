# Noctis

A web browser for macOS. It uses WebKit (WKWebView) as its engine and is built in Rust through objc2, with its screens in SwiftUI.

- Vertical tabs and spaces (tabs per space; site data and history per profile, which spaces can share)
- A horizontal two-finger swipe over the sidebar switches spaces
- Each space has a working folder, `~/.noctis/<profile key>/<space key>/`, where its terminals start and agents keep their files
- Rounded page view with translucent toolbar and sidebar
- A Ghostty terminal at the bottom of the window
- A right-hand column for chatting with local AI agents (Claude Code, Antigravity). Agents can read and operate pages

See [docs/FEATURES.md](docs/FEATURES.md) for the full list of features, [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) for how the Rust and Swift parts work together, and [DESIGN.md](crates/shell-macos/swift/DesignSystem/DESIGN.md) for the design system the UI follows.

## Requirements

- macOS 26 or later, Apple Silicon
- To use AI agents, install Claude Code (`claude`) or Antigravity (`agy`) separately and sign in

## Building

The development environment is provided by a Nix flake (Rust toolchain, macOS 26 SDK, Node.js and pnpm).

```sh
# 1. Build libghostty for the bottom terminal (only the first time, and after updating Ghostty)
#    Requires Xcode and the Metal Toolchain (xcodebuild -downloadComponent MetalToolchain)
scripts/build-libghostty.sh

# 2. Build and bundle into target/debug/Noctis.app (--release also works)
#    Requires Xcode (its swiftc builds the screens, and its actool compiles the app icon,
#    crates/shell-macos/AppIcon.icon, when the icon changed)
nix develop -c scripts/bundle.sh

# 3. Launch
open target/debug/Noctis.app
```

Features such as notifications only work when launched from the .app, so use `scripts/bundle.sh` rather than `cargo run`. To see logs, run `target/debug/Noctis.app/Contents/MacOS/noctis` directly.

## Layout

| Path | Role |
|---|---|
| `crates/shell-macos` | The app itself (windows, WebKit, terminal, AI chat) |
| `crates/shell-macos/swift` | The screens in SwiftUI (`UI`) and the design system they are built from (`DesignSystem`) |
| `crates/shell-macos/js` | TypeScript for the scripts injected into web views (bundled into `js/dist`) |
| `crates/core` | OS-independent logic (address bar input parsing, search engines, error pages, the registry of spaces and profiles, the order of the sidebar's rows, swipe decisions, etc.) |
| `crates/storage` | Data folder layout (`profiles/<id>/`, `spaces/<id>/`), atomic and versioned files, history and bookmarks (SQLite) |
| `crates/agent` | UI-independent parts of the AI agent integration (agent communication, MCP) |
| `crates/agent-bridge` | Relay that agents launch as an MCP server (`noctis-agent`) |
| `crates/ghostty-sys` | FFI to libghostty |

## Development environment variables

| Variable | Description |
|---|---|
| `NOCTIS_TEMPORARY_PROFILE=1` | Launch with a temporary profile that is deleted on quit (settings, tabs and history are not saved) |
| `NOCTIS_SESSION_FILE=<path>` | Change where tabs are saved (tabs are saved here even with a temporary profile) |
| `NOCTIS_DEBUG_SETTINGS` | Opens settings at launch at a category of `noctis://settings/<category>`: `general`, `appearance`, `tabs`, `browsing`, `terminal`, `agent`, `privacy`, `extensions` or `site-permissions` (a section can follow, as in `agent#prompts`) |
| `NOCTIS_CONNECT_SPACE=<profile key>/<space key>` | For `noctis-agent` started by an external agent: the space to connect to (default: the one chosen in Settings > Agent) |
| `NOCTIS_DEBUG_TOUR` | Shows the first-launch tour even if it was seen or the profile is temporary; a number opens that step (`0` is the welcome page) |
| `NOCTIS_DEBUG_DESIGN=1` | Opens the gallery of the design system's parts at launch |
| `NOCTIS_DEBUG_ACCESSIBILITY` | Draws screens as with accessibility settings on, without changing the system's: a comma-separated list of `contrast`, `opaque` and `still`. Most screens follow it |
| `NOCTIS_AGENT_DEBUG_*` | For testing AI agents (see `crates/shell-macos/src/agent/mod.rs`) |

## License

[MPL-2.0](LICENSE). The licenses of the third-party software included in the app are in [licenses/ThirdPartyLicenses.html](licenses/ThirdPartyLicenses.html) (Help > Third-Party Licenses in the app); regenerate it with `nix develop -c scripts/licenses.sh` when dependencies change (`scripts/bundle.sh` stops while it is out of date).
