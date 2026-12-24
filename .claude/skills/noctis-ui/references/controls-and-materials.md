# Controls, color, text, and materials

API names were checked against the macOS 26.5 SDK headers and the objc2-app-kit 0.3.2 generated code.
Re-check them after upgrading the SDK or objc2.

## 1. Buttons

**Idea**: match the look to the weight of the action. Inside the toolbar or sidebar, use borderless symbol buttons;
for confirming a sheet or panel, use text buttons. Emphasize at most one button per screen.

| Purpose | AppKit / objc2 | Noctis function |
|---|---|---|
| Symbol only, borderless | `NSButton::buttonWithImage_target_action` + `setBordered(false)` | `ui::symbol_button`, `ui::secondary_symbol_button` (subdued color) |
| Help ("?") beside a field | `questionmark.circle`, secondary tint, tooltip, `NSPopover` (transient) on press | `ui::help_button::help_button` |
| Text button in a custom screen (primary, normal, destructive; docs/DESIGN.md) | `NSButton` subclass drawing its own background | `ui::button::button` |
| Text button in a standard sheet or alert | `NSButton::buttonWithTitle_target_action` | `cocoa::button` |
| Radio buttons | `NSButton::radioButtonWithTitle_target_action` (same parent and same action form one group) | (not used at the moment; use a pop-up for choices) |
| Glass button (macOS 26) | `NSButton::setBezelStyle(NSBezelStyle::Glass)` | none |
| Button shape (macOS 26) | `NSButton::setBorderShape(NSControlBorderShape::Capsule, etc.)` | none |
| Default button (pressed by Enter) | `setKeyEquivalent("\r")` | none |

- Use `setEnabled(false)` for the disabled state. If the reason it's disabled isn't obvious, explain it in a tooltip.
- Symbol buttons tend to have small hit areas. When placing them in a row, leave spacing and keep them large enough to hit easily.

## 2. Menus

**Idea**: the menu bar is the catalog of every action. Context menus list only a short set of actions that apply to the item at hand.

- Menu bar: `menu.rs` (`build_main_menu`). Check that new shortcuts don't collide with existing ones
  (⌘T, ⌘N, ⌘W, ⌘L, ⌘R, ⌘[, ⌘], ⌘F, ⌘G, ⇧⌘G, ⌘+, ⌘−, ⌘0, and others are taken).
- Context menus: for web pages, WebKit's menu is rebuilt in `window/context_menu.rs`. For lists, see `library.rs`.
- Items for features that don't exist yet get a `None` action so they show as disabled (the "…" menu in `toolbar.rs`).
- To add a symbol to an item, use `NSMenuItem::setImage(symbol_image(...))`. If you add one, add one to every item in that group.

## 3. Input fields

| Purpose | AppKit | Noctis example |
|---|---|---|
| Single-line input in a custom screen | `NSTextField` with `ui::field::FieldCell` | `ui::field::text_field`; `set_error` and `error_label` for a reason below (space sheet key) |
| Search in a custom screen | `NSSearchField` with `ui::field::SearchFieldCell` | `ui::field::search_field` (find bar, settings search) |
| Address bar, large search, lists | `NSTextField` / `NSSearchField` | `window/address_bar.rs`, the new tab page's search (`ui::field::large_search_field`), `library.rs` |

- Enter commits, Esc cancels (or closes). In the address bar, Esc closes the suggestions and puts back the page's address, selected (`address_bar_command`). Receive suggestions while typing via `controlTextDidChange:`.
- When a field is brought to the front, select all its text (`cocoa::select_all_text`) so it is easy to overwrite.
- Auxiliary text such as match counts uses `secondaryLabelColor`. Make the field wide enough for the longest string. Short status text in narrow fields may be in English (`find_bar::NOT_FOUND_LABEL`). A toggle beside a field (the find bar's Match Case) is a `PushOnPushOff` `IconButton` that keeps the selected fill while on (`find_bar::set_case_sensitive`).

## 4. Materials and Liquid Glass

**Idea**
- **Use Liquid Glass only for the control layer**: the toolbar, the sidebar, floating find bars, clusters of floating buttons, and so on.
- A brief confirmation (e.g. after Copy Page URL) is a small `FloatingGlass` capsule at the top center of the page with a green checkmark, hidden after 1.5 seconds (`window/copy_notice.rs`). Do not use a sheet or a notification for it. Screenshots use it too, and Select Area covers the web view with `AreaSelector` (`window/screenshot.rs`): a darkened layer with a crosshair cursor and the dragged rectangle left clear.
  Don't use it on content (the web view, list rows, the body of settings).
- **Don't stack it.** Never put Glass on top of Glass. Glass contents should be text, symbols, and ordinary controls.
- **Keep color restrained.** Use `tintColor` only to make one primary action stand out. For colors that indicate state, like the purple
  of private windows, keep the current approach (painting the address bar plate purple).
- **Reach for standard controls first.** The toolbar, menus, popovers, and sheets get the new look automatically.
  Use custom Glass only when standard controls can't do the job.
- With "Reduce transparency" on, standard Glass becomes opaque automatically. Custom translucent fills must handle it themselves
  ([accessibility.md](accessibility.md)).

**API**

| Purpose | objc2 (`objc2_app_kit`) | OS |
|---|---|---|
| View that puts its content in Glass | `NSGlassEffectView` (`setContentView`, `setCornerRadius`, `setTintColor`, `setStyle`) | 26.0 |
| Glass style | `NSGlassEffectViewStyle::Regular` / `Clear` | 26.0 |
| Group nearby Glass | `NSGlassEffectContainerView` (`setContentView`, `setSpacing`) | 26.0 |
| Extend content under the title bar or sidebar | `NSBackgroundExtensionView` (`setContentView`, `setAutomaticallyPlacesContentView`) | 26.0 |
| Compact control metrics | `NSView::setPrefersCompactControlSizeMetrics` | 26.0 |
| Extra-large controls | `NSControlSize::ExtraLarge` | 26.0 |
| Scroll edge blur | `NSScrollEdgeEffectStyle`, `preferredScrollEdgeEffectStyle`. **Not** in objc2-app-kit 0.3.2 | 26.1 |
| Classic translucent material | `NSVisualEffectView` (`setMaterial`, `setBlendingMode`, `setState`) | — |

- Colors made with `NSColor::colorWithAlphaComponent` and the like are resolved to a fixed color from the drawing appearance at that moment
  (they don't change when the theme switches). Create theme-dependent colors inside `performAsCurrentDrawingAppearance`
  on the view's `effectiveAppearance()`, and recreate them when the theme changes (`ui::set_chrome_backdrop_active`).
- Glass lightens or darkens to match the brightness of the page behind it. Over a white page it becomes white Glass even in the dark theme.
  To keep it dark in the dark theme, use `ui::FloatingGlass` (it lays a dark base underneath and overlays 40% black;
  `tintColor` alone leaves the text inside dark-colored and only produces gray).
- `NSGlassEffectView` only guarantees that its `contentView` is inside the Glass. The z-order of other views added with `addSubview`
  is not guaranteed. Put all contents in a single view and set it as `contentView`.
- `NSGlassEffectContainerView`'s `spacing` defaults to 0. Even at 0, rendering is grouped but shapes don't merge.
  Raise it only if you want shapes to merge as they get close.
- Gate 26.1+ APIs with `objc2::available!(macos = 26.1)`. For methods missing from objc2-app-kit, check with
  `webkit::responds_to` before calling them with `msg_send!`.

**Where Noctis currently uses custom backgrounds** (candidates to revisit when aligning with the macOS 26 look)

| Location | Current implementation | Direction |
|---|---|---|
| `window/mod.rs` toolbar background | `ui::chrome_backdrop` (background color over `FullScreenUI`) | — |
| `window/sidebar.rs` sidebar | Same as above | — |
| `window/toolbar_button.rs` toolbar buttons | `IconButton` (no Glass base) | — |
| `window/address_bar.rs` address bar | No Glass. An `NSBox` (`style_address_plate`: rounded corners, same fill as the active tab row in the sidebar; purple in private windows). The other pane's capsule in Split View (`PeerAddress`) is the same | — |
| `find_bar.rs` find-in-page bar | `ui::FloatingGlass` (`Regular`, capsule) | — |
| `link_status.rs` link URL (bottom left of the page) | `ui::FloatingGlass` (`Regular`, capsule, 26pt tall). Receives updates via the private delegate method `_webView:mouseDidMoveOverElement:withFlags:userInfo:`; the text is `noctis_core::link_display` in a `HostElidingLabel` (tail truncation, host elided from its start) | — |
| `suggestions.rs` address bar suggestions | `NSVisualEffectView` (`Menu`) in a child window, `radius::PANEL` corners (rows `radius::ROW`, 4pt inset) | Same as above |

## 5. Color

Colors by role are in docs/DESIGN.md and `ui::tokens::color` / `fill`; use the role, not the `NSColor` call.
Noctis-only colors stay where they are used:

| Color | Use |
|---|---|
| `systemPurpleColor` | private windows (address bar plate) |
| `systemYellowColor` | bookmarked star, the busy (working) dot |
| `whiteColor` / `blackColor` | dark text over the address bar in a dark private window, capture and screenshot overlays, glass tint, peek dim, fading masks |

Kept exceptions: the downloads panel and inline explain keep the `Popover` material; the downloads panel's `NSProgressIndicator` and the downloads page (HTML, `AccentColor`) keep the accent the system or page draws.
Make colors derived from a semantic color (a new alpha) at draw time or in a dynamic provider (`ui::label_fill_color`, `ui::appearance_color`): made outside, they keep the theme current when they were made.

## 6. Text

- Use the system font with the `text` steps; the rules (color, then weight, then size; at most three sizes) are in docs/DESIGN.md.
- Only the terminal needs a monospaced font (drawn by libghostty).
- For text that may be truncated, use `setLineBreakMode(TruncatingTail)` and a tooltip showing the full text.

## 7. SF Symbols

- Put names in constants (e.g. `NEW_TAB_SYMBOL`). Verify names in the SF Symbols app.
- `symbol_image` returns None if the symbol isn't found; `symbol_button` panics.
- Use the same symbol for the same meaning (new tab, bookmark, close, etc.). Use the filled variant (`.fill`) for selected / on states.
- Always provide a description (`accessibilityDescription`).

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
