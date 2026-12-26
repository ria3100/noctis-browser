---
name: noctis-ui
description: Guidelines for designing, changing, or reviewing the Noctis macOS UI (the SwiftUI screens in crates/shell-macos/swift and the windows and menus Rust makes around them). Use for work on windows, the toolbar, sidebar, tabs, menus, sheets, settings, auxiliary windows, buttons and input controls, colors, SF Symbols, Liquid Glass, and keyboard / VoiceOver support. Not for Rust implementation or logic changes that leave the look and behavior unchanged, nor for web page content.
---

# The Noctis UI

The screens are SwiftUI (`crates/shell-macos/swift/UI`), built from the parts and values of a design system
(`crates/shell-macos/swift/DesignSystem`). Rust owns the windows, the web views, the menus and every decision, and
sends each screen a snapshot to draw; the screen sends typed actions back.
This skill summarizes the ideas of Apple's HIG for Noctis in our own words, and says where things are and which
behaviors to keep. It does not copy the HIG text; links point to the sources.

## Prerequisites

- **Supported OS: macOS 26 and later.** 26.0 APIs can be used without OS checks. **Do not mix in information about
  pre-26 looks or APIs (older HIG versions, old articles).**
- Swift is compiled by Xcode's `swiftc` from `build.rs` (Swift 6, main-actor isolation by default).
- Rust uses objc2-app-kit / objc2-web-kit 0.3.2. Before using an API, check its name and types in
  `~/.cargo/registry/src/*/objc2-app-kit-0.3.2/src/generated/`.

## How to use

| Task | Read |
|---|---|
| Values (spacing, text, color, motion), parts, glass | [DESIGN.md](../../../crates/shell-macos/swift/DesignSystem/DESIGN.md) |
| How a screen talks to Rust, and what every confirmation keeps | [docs/ARCHITECTURE.md](../../../docs/ARCHITECTURE.md) |
| Where each screen is, and how the window, toolbar, sidebar, agent column, terminal, sheets and settings behave | [references/windows-and-navigation.md](references/windows-and-navigation.md) |
| Menus, fields, materials around the screens, Noctis's own colors, SF Symbols | [references/controls-and-materials.md](references/controls-and-materials.md) |
| Keyboard, VoiceOver, accessibility settings, motion | [references/accessibility.md](references/accessibility.md) |
| UI review | The "Review checklist" below and the relevant references |

Structure proposals and implementations as: **what to show and how → which parts → what Rust sends and which actions come back → constraints**.

## Principles

1. **Content comes first.** Keep controls (toolbar, sidebar, find bar) understated so they don't get in the way of the web page.
   Glass only behind the window's frame (one piece) and for controls floating over content.
2. **Reach for standard controls first**, then for a part of the design system, and only then draw something new.
3. **Put every action in the menu bar.** Don't create actions that exist only in the toolbar, a context menu, or a button.
   Exception: ⌘1–⌘9 tab switching uses hidden menu items whose shortcuts still work (at the owner's request).
   Don't change the meaning of standard shortcuts.
4. **Usable with the keyboard alone.** Return / Esc in input fields, Tab to move focus, actions from menus and shortcuts.
5. **Respect user settings.** Honor "Reduce transparency", "Reduce motion", and "Increase contrast".
6. **Be consistent.** Use the named steps; match how the same thing works elsewhere.

## Making or changing a screen

1. Declare what the screen shows and what it can ask for in `src/swift_ui/contract.rs`. `cargo test` writes
   `swift/UI/Generated/Contract.swift`; commit it, never edit it.
2. Write the screen in `swift/UI/Sources/<Screen>.swift`: a model that keeps the snapshot and what only the screen
   knows (typed text, hover, highlight), the view, and an `@_cdecl` function that returns the hosting view.
   `SwiftScreenHost` hosts it: `rebuildsOnAppearance` for a screen with glass, `measures` only for a small screen whose
   height follows its content. A screen that needs its own mouse handling or first-click behavior subclasses
   `NSHostingView` (sidebar, space dots, toolbar, suggestions).
3. Declare that function and a `make_…_view` in `src/swift_ui/mod.rs`, and build the snapshot and run the actions next
   to the feature (`swift.rs` or `…_swift.rs`). Check in Rust that an action still applies: what it names may be gone.
4. An action that is also a menu item goes as `Action::Run { command }`. Menus are made by Rust when they open, at a
   place the screen sends.
5. Dimensions, durations and symbol names used once are constants at the top of the Swift file; anything shared comes
   from the design system. Rust has the same steps in `ui::tokens` for what it draws or places itself. When Rust sizes
   a panel from a screen's row heights, both files name the same value and say so.

For calls that objc2 marks unsafe but whose preconditions are guaranteed by the types alone, add a safe wrapper to
`cocoa.rs`. Calls whose preconditions the caller must uphold (KVO, delegates, private APIs) are written in place with a
`// SAFETY:` comment.

## UI text

- Every user-visible string is in the Fluent catalogs (`crates/shell-macos/locales/<language>/<area>.ftl`; see "UI strings" in CLAUDE.md): `L10n.<name>` in Swift, `tr!` in Rust. English is the source; edit `en`, then every other language.
- English: Title Case for menu items, buttons and window titles; sentence case for descriptions, tooltips and messages. Short verb phrases or nouns ("New Tab", "Clear History…").
- Japanese keeps the established wording: no です・ます form, short verb phrases or nouns (「新しいタブ」「履歴を消去…」). Settings descriptions and help texts are the exception (see the settings section of the windows reference).
- Other languages follow Apple's macOS terminology and capitalization for that language (e.g. sentence case for French, Spanish, Italian and Portuguese menus; German uses a space before "…"). Terms: space, agent, work folder, Split View (Apple's name in each language).
- Items that ask for further input or confirmation when clicked end with "…" (a single ellipsis character) in every language.
- Use Fluent variables for inserted values and selectors for plurals, so translations can reorder and inflect; never join translated fragments in code.
- Symbol-only buttons get a label, which is also the tooltip unless the tooltip says more.
- Confirmation sheets state in the title what will happen, and the button for an irreversible action is a verb ("Clear").
- Check that text fits in the longest language (German is usually the longest; check with `-AppleLanguages "(de)"`). If it doesn't fit, let it wrap, widen the field, or shorten the wording in that language.

## Window kinds

- The theme (System / Light / Dark) is chosen in settings and applied app-wide by `settings::Theme::apply`.
- Normal and private (`WindowKind`). Private windows are distinguished by a dark appearance and a purple address bar.
  New controls should also check `is_private()` and make sure the distinction holds.

## Review checklist

After changing the UI, build, launch a test build, and check it on screen (screenshots capture the window only).

- [ ] In all four combinations of light/dark × normal/private, text is readable and separators are visible
- [ ] The window looks right when inactive
- [ ] Nothing breaks when the theme changes while it is open
- [ ] Nothing breaks with the sidebar shown/hidden/compact, the terminal and agent shown/hidden, or the window shrunk
- [ ] Text fits its fields in English, Japanese and German (no truncation)
- [ ] The same action is available from the menu bar and its shortcut works; everything works with the keyboard alone
- [ ] Every control has a name and a role for VoiceOver, and pressing it through accessibility does what a click does
- [ ] Still usable with "Reduce transparency", "Reduce motion", and "Increase contrast" (`NOCTIS_DEBUG_ACCESSIBILITY=opaque,still,contrast`)
- [ ] No glass on content, no stacked glass
- [ ] `scripts/check.sh` passes

## HIG (sources)

- [Designing for macOS](https://developer.apple.com/design/human-interface-guidelines/designing-for-macos)
- [Layout](https://developer.apple.com/design/human-interface-guidelines/layout),
  [Writing](https://developer.apple.com/design/human-interface-guidelines/writing)
- Topic pages are listed at the end of each reference
