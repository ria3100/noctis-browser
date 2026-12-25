---
name: noctis-ui
description: Guidelines for designing, changing, or reviewing the Noctis macOS UI (the AppKit code in crates/shell-macos). Use for work on windows, the toolbar, sidebar, tabs, menus, auxiliary panels, buttons and input controls, colors, SF Symbols, Liquid Glass, and keyboard / VoiceOver support. Not for Rust implementation or logic changes that leave the look and behavior unchanged, nor for web page content.
---

# The Noctis UI

The Noctis UI is built by calling AppKit directly from Rust through objc2 (no SwiftUI, no Swift).
This skill summarizes the ideas of Apple's HIG for Noctis in our own words, together with how to build
things in AppKit and the conventions Noctis follows. It does not copy the HIG text; links point to the sources.

## Prerequisites

- **Supported OS: macOS 26 and later** (`darwinMinVersionHook` in `flake.nix`, `LSMinimumSystemVersion` in
  `scripts/bundle.sh`). We build with the macOS 26 SDK, so standard controls get the Liquid Glass look automatically.
  26.0 APIs can be used without OS checks. **Do not mix in information about pre-26 looks or APIs (older HIG versions, old articles).**
- Bindings are objc2-app-kit / objc2-web-kit 0.3.2. Before using an API, check its name and types in
  `~/.cargo/registry/src/*/objc2-app-kit-0.3.2/src/generated/` and the SDK headers
  (`$(xcrun --show-sdk-path)/System/Library/Frameworks/AppKit.framework/Headers`).

## How to use

| Task | Read |
|---|---|
| Windows, toolbar, sidebar, agent column, splits, auxiliary windows, sheets | [references/windows-and-navigation.md](references/windows-and-navigation.md) |
| Buttons, menus, input fields, color, text, SF Symbols, materials, Liquid Glass | [references/controls-and-materials.md](references/controls-and-materials.md) |
| Keyboard navigation, VoiceOver, accessibility settings, animation | [references/accessibility.md](references/accessibility.md) |
| UI review | The "Review checklist" below and the relevant references |

Structure proposals and implementations as: **what to show and how → how to build it in AppKit (API names, objc2 names) → constraints → where it lives in Noctis**.

## Principles

1. **Content comes first.** Keep controls (toolbar, sidebar, find bar) understated so they don't get in the way of the web page.
   Use Liquid Glass only for the control layer floating above content.
2. **Reach for standard controls first.** Before drawing something custom, check whether an AppKit control will do. Standard controls
   automatically follow OS updates and user settings (Dark Mode, accent color, transparency, text size).
3. **Put every action in the menu bar.** Don't create actions that exist only in the toolbar, a context menu, or a button.
   Exception: ⌘1–⌘9 tab switching uses hidden menu items whose shortcuts still work (`setAllowsKeyEquivalentWhenHidden`, at the owner's request).
   Don't change the meaning of standard shortcuts.
4. **Usable with the keyboard alone.** Enter / Esc in input fields, Tab to move focus, actions from menus and shortcuts.
5. **Respect user settings.** Honor "Reduce transparency", "Reduce motion", and "Increase contrast".
6. **Be consistent.** Match existing values for dimensions, corner radii, spacing, and animation durations.

## Noctis conventions

### Control-building functions
Use the existing functions before writing new ones.

| Purpose | Function |
|---|---|
| Target / action for buttons and menu items | `cocoa::TargetAction::set_target_action` |
| Menu items | `cocoa::menu_item` (menu bar items use `item` in `menu.rs`) |
| Text buttons in custom screens: primary (one per screen), normal, destructive | `ui::button::button` with `Kind` |
| Text buttons in standard sheets and alerts | `cocoa::button` |
| SF Symbols images, image-only buttons | `ui::symbol_image`, `ui::symbol_button`, `ui::secondary_symbol_button` |
| Toolbar icons (13pt) and buttons | `toolbar::toolbar_symbol`, `toolbar_button::toolbar_button` (an `IconButton`; items use `ButtonToolbarItem`) |
| Glass floating over the page (stays dark over a white page in the dark theme) | `ui::FloatingGlass` (call `refresh_theme` every time it is shown) |
| Toolbar / sidebar backdrop (shows the desktop through) | `ui::chrome_backdrop`, `ui::set_chrome_backdrop_active` |
| Auxiliary windows (history, site permissions) | `ui::make_panel_window` |
| Top-aligned scroll content | `ui::FlippedView` |
| Confirmations, notices and small forms | `sheet::Confirmation` with `WindowController::confirm` (`sheet::present`, `sheet::ask_now`) |
| Settings-style forms (a heading above a bordered card of rows) | `ui::form::group`, `ui::form::text_inset` (text outside a card lined up with the row titles), `ui::form::row_with_help` (a "?" beside the name), `ui::form::description_label`, `ui::form::switch`, `ui::form::popup` |
| Cards of rows (the tour, sidebar widget settings) | `ui::form::section`, `ui::form::section_with_header`, `ui::form::row` |
| "?" with a longer explanation | `ui::help_button::help_button` |
| Large search field (the new tab page) | `ui::field::large_search_field` (placed by frame, `LARGE_HEIGHT` tall) |
| Clickable list row with an icon, a title and a trailing detail | `ui::list_row::list_row` |
| List rows whose buttons show under the pointer or with the focus | `ui::reveal::reveal_row` |
| Multi-line input field | `ui::field::multiline_text_field` (`ui::multiline_field` adds the editing behavior) |
| Keep a sheet's confirm button disabled until fields are filled | `ui::enable_when_filled` |
| Icon buttons with a background under the pointer (and "on" for toggles) | `ui::icon_button::IconButton` |
| Row backgrounds and pointer tracking for clickable rows | `ui::row::fill`, `ui::row::selected_fill`, `ui::hover::track_hover`, `refresh_sidebar_hover` |
| Single-line input and search fields in custom screens (error border and reason) | `ui::field::text_field`, `set_error`, `error_label`, `ui::field::search_field` |
| Multi-line field in a sheet (Return = new line, ⌘Return = default button, Tab = next field) | `ui::multiline_field::multiline_field` |
| Cancel / Close button that Esc presses (needed for localized titles) | `ui::add_cancel_button` |
| Esc presses a button that keeps Return (informational alerts, a default Deny) | `ui::close_on_escape` |
| A question that grants access (no default button: Return does nothing, Esc denies, focus not on allow) | `ui::no_default_button` |
| "?" beside a field: help text as tooltip and, when pressed, in a popover (Esc closes only the popover) | `ui::help_button::help_button` |

Swift-only APIs (Translation, etc.) are exposed as C functions through the Swift bridge in `crates/shell-macos/swift/`
(built by `build.rs`; the Rust entry point is `translate.rs`). Everything else is written with objc2, without Swift.

For calls that objc2 marks unsafe but whose preconditions are guaranteed by the types alone, add a safe wrapper to `cocoa.rs`.
Calls whose preconditions the caller must uphold (KVO, delegates, private APIs) are written in place with a `// SAFETY:` comment.

### Dimensions and constants
- Dimensions, durations, opacity, and SF Symbol names live as `const` at the top of the module that uses them, with a short English doc comment only when the name isn't self-explanatory.
  If several modules use one, make it `pub(crate)` and share it.
- Corner radii, spacing, text sizes, fills and durations come from the scale in `ui/tokens.rs` (below); don't write those numbers in place.
- Current sizes (outside the scale): sidebar 160–480pt (default 240pt, resizable by dragging; compact 52pt), tab row 32pt, address bar height 24pt (8pt of padding above and below in the toolbar; the toolbar caps items at about 23pt, so it sits in a `ui::OverflowView` and overflows),
  toolbar buttons 29pt square (13pt icon, centers 31pt apart), favicons 16pt. Match these for new controls.

### The design system
docs/DESIGN.md holds the scale, colors by role, text and spacing rules, and each part's use, shape and states. Read it before changing the look.
In code the scale is `ui/tokens.rs` (`radius`, `spacing`, `text`, `color`, `fill`, `motion`); use the step's name, not its number.
`NOCTIS_DEBUG_DESIGN=1` opens a window (`ui/gallery.rs`, development only, not localized) with every part in every state, in both themes. Add a new part or state there.

Noctis-only rules:
- Noctis-only colors (private purple, bookmark yellow) and the kept exceptions are in [references/controls-and-materials.md](references/controls-and-materials.md) §5.
- Shared parts outside the table above: `ui::field_box` (the faint bordered box behind the agent input), `ui::caption_label` (a single-line note), `form::description_label` (a wrapping note).
- Values off the scale stay a `const` in the module that uses it, named and commented for why: alignment (the sidebar's favicon inset `TAB_ICON_LEADING`, which centers favicons in the compact sidebar; the settings title lining up with it), a specific look (the tour's welcome title), or a layout position (palette and peek offsets).
- Sizes of windows, columns, rows and icons, timeouts, the tour's preview drawing, backdrop opacity and terminal colors are not part of the scale.

### UI text
- Every user-visible string goes through `tr!` and the Fluent catalogs (`crates/shell-macos/locales/<language>/<area>.ftl`; see "UI strings" in CLAUDE.md). English is the source; edit `en`, then every other language.
- English: Title Case for menu items, buttons and window titles; sentence case for descriptions, tooltips and messages. Short verb phrases or nouns ("New Tab", "Clear History…").
- Japanese keeps the established wording: no です・ます form, short verb phrases or nouns (「新しいタブ」「履歴を消去…」).
- Other languages follow Apple's macOS terminology and capitalization for that language (e.g. sentence case for French, Spanish, Italian and Portuguese menus; German uses a space before "…"). Terms: space, profile (de/fr Profil, es/pt-BR Perfil, it Profilo, ja プロファイル, ko 프로필, zh-Hans 配置文件, zh-Hant 設定檔), agent, work folder, Split View (Apple's name in each language).
- Items that ask for further input or confirmation when clicked end with "…" (a single ellipsis character) in every language.
- Use Fluent variables for inserted values and selectors for plurals, so translations can reorder and inflect; never join translated fragments in code.
- Image-only buttons get an `accessibilityDescription` (the second argument of `symbol_image`) and a tooltip, both localized.
- Confirmation sheets state in the title what will happen, and the button for an irreversible action is a verb ("Clear").
  For an irreversible action, Cancel is the default button (Return and Esc) and the action button is destructive (`sheet::Kind::Destructive`).
- Check that text fits its field in the longest language (German is usually the longest; check with `-AppleLanguages "(de)"`). If it doesn't fit, let it wrap, widen the field, or shorten the wording in that language.

### Window kinds
- The theme (System / Light / Dark) is chosen in settings and applied app-wide by `settings::Theme::apply`.
  After switching themes, call `refresh_chrome_backdrop` to update anything built per theme.
- Normal and private (`WindowKind`). Private windows are distinguished by a dark appearance and a purple address bar.
  New controls should also check `is_private()` and make sure the distinction holds.

## Review checklist

After changing the UI, build, launch the `.app`, and check it on screen (screenshots capture the window only).

- [ ] In all four combinations of light/dark × normal/private, text is readable and separators are visible
- [ ] The window looks right when inactive
- [ ] Nothing breaks with the sidebar shown/hidden/compact, the terminal and agent shown/hidden, or the window shrunk
- [ ] Text fits its fields in English, Japanese and German (no truncation)
- [ ] The same action is available from the menu bar and its shortcut works; everything works with the keyboard alone
- [ ] Image-only buttons have a description and are read by VoiceOver
- [ ] Still usable with "Reduce transparency", "Reduce motion", and "Increase contrast" turned on
- [ ] No Liquid Glass on content, no stacked Glass
- [ ] Zero `cargo clippy` warnings

## HIG (sources)

- [Designing for macOS](https://developer.apple.com/design/human-interface-guidelines/designing-for-macos)
- [Layout](https://developer.apple.com/design/human-interface-guidelines/layout),
  [Writing](https://developer.apple.com/design/human-interface-guidelines/writing)
- Topic pages are listed at the end of each reference
