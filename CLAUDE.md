# CLAUDE.md

Noctis is a web browser for macOS (WebKit, Rust + objc2, screens in SwiftUI). See README.md for the overview and layout, and docs/FEATURES.md for features.

## Build and verify

```sh
scripts/check.sh              # every check, then the .app
scripts/check.sh --no-bundle  # only the checks
scripts/check.sh --fix        # also formats the code
```

- Keep clippy warnings at zero (pedantic is enabled; configuration is in `[workspace.lints]` in Cargo.toml and in clippy.toml).
- In a git worktree the script makes a test build (`scripts/bundle.sh --test`; the default bundle stops there). A test build has the bundle ID `<ID>.test`, is never chosen to open links or files, and always runs with a temporary profile, so its settings and data stay apart from the installed app's.
- After changing the UI, launch the `.app` and check it on screen. Tests that run the app use only a test build. Close only what you launched, with a normal quit, then check that no crash report (`~/Library/Logs/DiagnosticReports/noctis*.ips`) was added and no process is left.
- If libghostty is missing, run `scripts/build-libghostty.sh` first (a worktree uses the main checkout's).
- The order in the script matters: `cargo test` exports the types that the TypeScript check reads, and the Rust build embeds the output of the JS build.

## Public repository

- Do not write about unfixed security problems in code, documents or commit messages, nor in a way that lets a reader tell there is one.
- Do not name other browsers or products, except where a feature works with them (importing, extensions, agents).

## Scripts injected into web views

- Written in TypeScript in `crates/shell-macos/js/` and bundled by Rolldown into IIFEs in `js/dist/`, which `src/scripts.rs` embeds with `include_str!`. `js/dist/` and `js/src/generated/` are committed, so `cargo build` alone works; regenerate them after changing scripts or contract types.
- Types passed between Rust and the scripts are defined once in `src/scripts.rs` and exported to `js/src/generated/` by ts-rs. Rust calls the agent and devtools scripts with a serialized `PageCall` / `DevtoolsCall`; do not build JS expressions by hand.
- Entries in `js/src/entries/` are either side-effect scripts or evaluate to their default export (listed in `js/rolldown.config.ts`).
- Tools: oxlint (type-aware) and oxfmt, `tsc` (TypeScript 7) with `noEmit`, Vitest with happy-dom. Node and pnpm come from the devShell; packages from pnpm.

## Assumptions

- Only macOS 26 or later on Apple Silicon is supported. Do not write branches or APIs for older OS versions.
- Bindings are objc2 0.6 and objc2-app-kit / objc2-web-kit 0.3. Check API names and types in `~/.cargo/registry/src/*/objc2-*-0.3.2/src/generated/`.
- The UI is localized (10 languages, English is the source). See "UI strings" below.
- All code comments, including doc comments, `// SAFETY:` comments and `#[expect]` `reason` strings, are written in English.
- Repository documents (Markdown, etc.) are written in English.

## Swift screens

- Rust owns state and decisions; Swift (`crates/shell-macos/swift/`) owns what is drawn and how it is handled, and sends typed actions back. The rules at the boundary are in docs/ARCHITECTURE.md.
- The types between them are declared in `src/swift_ui/contract.rs`. Never edit `swift/UI/Generated/Contract.swift` by hand; `cargo test` writes it, and it is committed.
- Screens are built from the parts and values in `swift/DesignSystem/` (its `DESIGN.md`); `NOCTIS_DEBUG_DESIGN=1` shows them all.
- `build.rs` compiles the Swift modules with Xcode's `swiftc` (Swift 6, main-actor isolation by default), so Xcode is required.

## UI strings

- Every user-visible string is looked up with `tr!("key")` or `tr!("key", name = value)` (`src/i18n.rs`, Fluent). Never put UI text in code; that includes accessibility descriptions, tooltips, notifications, alerts and strings shown in web views (chat, reader, error pages, which receive them from Rust).
- Catalogs are `crates/shell-macos/locales/<language>/<area>.ftl`; `en` is the source. Keys are semantic and prefixed with the area (`settings-search-engine`), not the English text. Use Fluent variables for interpolated values so translations can reorder them, and selectors for plurals.
- Adding or changing a string: edit `en`, then every other language (the tests require the same keys and variables everywhere). `ja` keeps the established Japanese wording.
- Strings that are not UI stay in code in English: agent-facing tool text and errors, logs, panics. Text sent to an AI is written in English and states the output language explicitly.
- Permission descriptions shown by macOS are in `locales/<language>/InfoPlist.strings`.
- To check a language on screen, launch with `-AppleLanguages "(de)"` (with `NOCTIS_TEMPORARY_PROFILE=1`; `NOCTIS_DEBUG_SETTINGS=<pane>` opens settings).

## Code conventions

- Keep comments few and short. Do not restate what names and code already say. Comment only on what the current code does or why, when that is not obvious from the code.
- Never record history in comments (what it used to be, what it was changed from, what it was modeled on). That belongs in commit messages.
- Give every unsafe block a `// SAFETY:` comment stating its preconditions. For Apple APIs whose preconditions are guaranteed by the types alone, add a safe wrapper function to `shell-macos/src/cocoa.rs`.
- To suppress a lint, put `#[expect(clippy::name, reason = "…")]` on the smallest possible scope (do not use `allow`).
- Inside `define_class!` methods, do not return a bool or an object early.
- Put values such as sizes, durations and opacities at the top of the module as `const`. Add a doc comment only when the name is not self-explanatory.
- The term is "space" (`space` in code). The old name `workspace` remains only in code that reads old data.
- The app name is written "Noctis" (`APP_NAME` in `app.rs`). Lowercase `noctis` is only for identifiers: crate and binary names, the `noctis:` scheme, data paths, the bundle ID, the MCP server name.
- Add the MPL-2.0 header to the top of every new file.

## Skills

`.claude/skills/` contains skills for this repository.

- `noctis-ui`: for designing, changing or reviewing the UI (where each screen is, how screens are built, dimensions, wording rules, how each part behaves). When you change the UI, update its references as well.
- `rust-best-practices` / `rust-review`: for writing or reviewing Rust.
