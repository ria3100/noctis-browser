# Menus, fields, materials, colors, and symbols

The parts (buttons, fields, rows, cards, badges), the values and the rules for glass are in
[DESIGN.md](../../../../crates/shell-macos/swift/DesignSystem/DESIGN.md). This page has what is particular to Noctis.

## 1. Menus

**Idea**: the menu bar is the catalog of every action. Context menus list only a short set of actions that apply to the item at hand.

- Menu bar: `menu.rs` (`build_main_menu`). Items carry a typed `Command` (`window/command.rs`) or an action the responder
  chain finds. Check that new shortcuts don't collide with existing ones (⌘T, ⌘N, ⌘W, ⌘L, ⌘R, ⌘[, ⌘], ⌘F, ⌘G, ⇧⌘G, ⌘+, ⌘−, ⌘0, and others are taken).
- Context menus and pull-downs of the screens are `NSMenu`s made in Rust when they open; the screen sends what was
  clicked and where. For web pages, WebKit's menu is rebuilt in `window/context_menu.rs`.
- List frequent items first, then editing and organizing, then closing and deleting (an irreversible delete last),
  separated by lines when there are three or more items. The same action uses the same `menu-*`
  string in the menu bar, the "…" menu and context menus.
- If one item of a group has a symbol, give every item in that group one.

## 2. Input fields

- Return commits, Esc cancels or closes. In the address bar, Esc closes the suggestions and puts back the page's address, selected.
- When a field is brought to the front, select all its text so it is easy to overwrite.
- Keys never act on text an input method is still composing. `TextInput` and the fields built on it handle this.
- The address field is an `NSTextField` Rust makes (`window/address_bar.rs`) and the Swift address bar places among its icons
  (`EmbeddedField` in `Toolbar.swift`); the message input of the agent column is an `NSTextView` over the Swift box.

## 3. Materials

Floating glass is for screens over the page: the find bar, the tab switcher, the command palette, the confirmation
bar, the link URL and short notices. The rest of the window uses these, which Rust makes:

| Where | Material |
|---|---|
| Behind the whole window: toolbar, sidebar, margins, the settings' categories | `ui::window_glass::WindowGlass`, one `NSGlassEffectView` per window over a layer of color (clear, except with Increase Contrast); style and color are in `ui::tokens::glass`, which the design gallery's sample shows too. The look is settled, and the design system's DESIGN.md says what is not used and how to check a change |
| Agent column, new tab page, terminal, a page that has yet to draw | `ui::window_glass::make_panel`, a dense layer of the window color on the glass (`PAGE_PANEL`, `TERMINAL_PANEL`) |
| Address bar suggestions | `Menu`, in a child window that never becomes key |
| Downloads popover, inline explanation | `Popover`, in an `NSPopover` |
| Link preview's header | `HeaderView` |

- The window stays translucent when it is inactive, which is the opposite of the macOS default and the owner's choice.
  The colors change with `refresh_window_glass` when the window becomes or stops being main or key.
- Views on the frame draw no background and must not count on one: whatever covers them has to hide them. Settings stop
  drawing what they cover (`show_behind_settings`), and a link preview has an opaque ground.
- Text and symbols on these materials use `.materialInk()`, which blends them with the material as the system's own labels do. So does text on the window's glass, except its secondary text: `secondaryTextOnGlass` with `.windowGlassInk()`. Floating glass does not: its secondary text is `.readableSecondary`.
- Colors derived in Rust with a new alpha are fixed to the theme current when they are made. Make them at draw time or in
  a dynamic provider (`ui::label_fill_color`, `ui::appearance_color`), or again when the theme changes.
- "Reduce transparency" makes floating glass and `NSVisualEffectView` opaque by themselves; `window_glass` replaces the window's glass and the panels with opaque colors, also when the setting changes while running.
- A short notice (after copying a URL or taking a screenshot) is a glass capsule at the top center of the page with a
  symbol, hidden after 1.5 seconds (`window/copy_notice.rs`). Do not use a sheet or a notification for it.
- Select Area for screenshots covers the web view with a darkened layer, a crosshair cursor and the dragged rectangle left clear (`window/screenshot.rs`).

## 4. Color

Use the roles of the design system. Colors with a meaning only in Noctis stay where they are used:

| Color | Use |
|---|---|
| Purple | private windows (the address bar) |
| Warning (`ColorRole.warning`) | the address bar's triangle for a connection that is not secure; grey for unencrypted pages served by this Mac itself |
| Yellow | the star of a bookmarked page, the dot of something working |
| Accent | besides switches, focus and notification dots: the translate button while the page shows a translation, since what is on screen is not what the site sent; the downloads page (HTML, `AccentColor`) |
| White / black | the address text in a dark window, screenshot overlays, the dim behind a link preview, fading masks |

## 5. Text

- Truncated text has a tooltip with the whole text. Tab titles are the exception in how they end: they fade out instead of ending in "…".
- A long URL drawn by Noctis keeps the end of its host visible; the start of the host is cut first.
- Text a site, an extension or a program wrote goes through `ui::untrusted_line` (one line, no control or bidirectional
  characters, cut short) before it is shown inside Noctis's own message, and URLs and titles through `ui::display_text`.

## 6. SF Symbols

- Verify names in the SF Symbols app. In Rust, `ui::symbol_image` returns None for a name that does not exist.
- Use the same symbol for the same meaning (new tab, bookmark, close, etc.), and the filled variant (`.fill`) for selected / on.
- Give every symbol a label, or hide it from accessibility when it only decorates.

## HIG

[Buttons](https://developer.apple.com/design/human-interface-guidelines/buttons),
[The menu bar](https://developer.apple.com/design/human-interface-guidelines/the-menu-bar),
[Menus](https://developer.apple.com/design/human-interface-guidelines/menus),
[Context menus](https://developer.apple.com/design/human-interface-guidelines/context-menus),
[Text fields](https://developer.apple.com/design/human-interface-guidelines/text-fields),
[Search fields](https://developer.apple.com/design/human-interface-guidelines/search-fields),
[Materials](https://developer.apple.com/design/human-interface-guidelines/materials) (including Liquid Glass),
[Color](https://developer.apple.com/design/human-interface-guidelines/color),
[Dark Mode](https://developer.apple.com/design/human-interface-guidelines/dark-mode),
[Typography](https://developer.apple.com/design/human-interface-guidelines/typography),
[SF Symbols](https://developer.apple.com/design/human-interface-guidelines/sf-symbols)
