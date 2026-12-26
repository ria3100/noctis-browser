# Windows and navigation

What each part of the app is, where it lives and which behaviors to keep. What a user sees each feature do is in
[docs/FEATURES.md](../../../../docs/FEATURES.md); names below are Swift files in `crates/shell-macos/swift/UI/Sources/` and
Rust files in `crates/shell-macos/src/`.

## Screens

| Screen | Swift | Rust |
|---|---|---|
| Toolbar buttons, address bar | `Toolbar.swift` | `window/toolbar_swift.rs`, `window/toolbar.rs`, `window/address_bar.rs`, `window/split_address.rs` |
| Address suggestions | `Suggestions.swift` | `suggestions.rs`, `window/address_suggestions.rs` |
| Sidebar list | `Sidebar.swift` | `window/sidebar_swift.rs`, `window/sidebar.rs`, `window/sidebar_order.rs` |
| Space dots, profile name | `SpaceStrip.swift` | `window/space_strip_swift.rs`, `window/space_strip.rs` |
| New Tab row of private windows | `PrivateNewTab.swift` | `window/sidebar_swift.rs` |
| New tab page | `NewTab.swift` | `window/new_tab_page/` |
| Find bar | `FindBar.swift` | `find_bar.rs`, `window/find.rs` |
| Link URL, short notices | `Overlays.swift` | `link_status.rs`, `window/copy_notice.rs` |
| Agent confirmation bar | `ApprovalBar.swift` | `window/approval_bar.rs` |
| Command palette | `Palette.swift` | `window/palette.rs` |
| Tab switcher | `TabSwitcher.swift` | `window/tab_switcher.rs` |
| Agent column's header and input box | `AgentColumn.swift` | `chat/swift.rs`, `chat/mod.rs`, `window/chat_column.rs` |
| Terminal strip | `TerminalStrip.swift` | `window/terminal_strip.rs`, `window/terminals.rs` |
| Downloads button's ring and popover | `Downloads.swift` | `window/downloads_button.rs` |
| Link preview's buttons | `PeekControls.swift` | `window/peek.rs` |
| Inline explanation | `Explain.swift` | `window/inline_explain.rs` |
| Responsive design bar | `Responsive.swift` | `window/responsive.rs` |
| Settings | `Settings.swift`, `SettingsPanes.swift` | `swift_ui/settings.rs`, `window/settings_window.rs` |
| Confirmations and small forms | `Sheet.swift` | `sheet.rs` |
| History, Bookmarks | `Library.swift` | `library/` |
| Tour | `Tour.swift` | `tour/` |

The conversation (`chat/chat.html`), the reader (`reader/`) and the downloads page (`window/downloads_page.html`) are web content.

## 1. The browser window

**Principle**: give as much of the window as possible to the web page. The title bar and toolbar are one row, the page is
a rounded panel slightly smaller than the window, and one translucent material surrounds it.

- `make_browser_window` in `window/mod.rs`: full-size content view, hidden title, transparent title bar, `UnifiedCompact` toolbar, 1200 × 800 at first.
- The page panel sits below the toolbar with `layout::PAGE_MARGIN` (8pt) to the window's edges, the agent column and the
  terminal, and `radius::PANEL` (10pt) corners. The column and the terminal are panels of the same kind.
- Positions are computed in `layout_content` (`window/layout.rs`); there is no split view. Anything placed at the top must
  leave out the toolbar height (from `contentLayoutRect`).
- Rust places what floats over the page (find bar, link URL, notices, confirmation bar) inside the page panel, so it moves with the panel.

## 2. Toolbar

**Principle**: only frequently used actions, each of which is also in the menu bar.

- Items (`window/toolbar.rs`), each a row of Swift buttons except downloads: navigation (sidebar, back, forward, reload),
  the address bar in the center, extensions (hidden when none is installed), downloads (hidden unless one runs, is paused
  or ended within the last hour), the agent button (selected while the column is open; not in private windows) and "…".
  Items are unbordered: a bordered one gets a glass platter.
- Rust decides what the buttons show and sizes each row, since the toolbar does not follow a view's own size. Hidden buttons keep their room.
- **Narrow windows** (`window/toolbar_fit.rs`): below about 970pt the address bar narrows first, to 240pt. Then buttons go, in
  this order: extensions, downloads, agent, reload, forward. "…" becomes ">>" and its menu starts with them. The sidebar
  button, back and the address bar with its lock always show. The toolbar's own overflow is never used, since its menu
  cannot run these items: an item added to the toolbar has to be counted in `Items`.
- Menus and popovers open from an anchor view that Rust puts over the pressed button.
- The puzzle button uses the filled symbol while an extension limited to allowed sites asks for the current site.

### Address bar

- 24pt tall, 240–640pt wide (`toolbar_fit` sets the width). The field is Rust's `NSTextField`; the screen draws the icons and places it between them.
- What names the page (address field, lock, site info, Split View capsules, preview header, reader source, a sleeping
  tab's saved URL, extensions' tab URL, agents' site checks) reads `page_url::committed` / `page_url::shown`, never
  `WKWebView.URL`, which turns to a load's target before its page commits. Loads from Noctis's UI go through
  `webkit::load_for_user`, which shows the URL until that navigation commits or ends; loads by pages and agents use `webkit::load`.
- While not edited, a long URL is drawn with the start of its host cut (`elide_host`); the field's value stays the whole text.
- Return loads in the tab; ⌘Return opens a new tab in the background and gives the focus back to the page, ⇧⌘Return one in
  front, as links do. The focus moves to the page only after the key is handled (`focus_page_after_key`).
- A page cannot take the focus by itself (`webkit::suppress_page_focus`). Move it from Noctis code, and to a loaded page only when nothing else has it (`focus_page_if_nothing_focused`).
- Icons at the trailing end, each hidden where it does not apply: Add to Noctis (extension store pages), blocked pop-ups,
  the key (pages with a password field; opens the Passwords app), translate (pages in another language, or while translated),
  the ad-block shield (after an ad was blocked on the page, or crossed out when blocking is off for the site), the star. Where the bar is too narrow for them and enough of the host, the last ones go first.
- The lock, at the leading end, is a triangle where the connection is not secure, in the warning color except for
  unencrypted `localhost` and loopback pages (`security::indicator`).
- The lock opens the security sheet, which lists the site's permissions (`window/site_info.rs`). "Show anyway" on a certificate warning asks in a `Destructive` sheet that names the host.
- **Split View** splits the address bar: the focused side has the real one, the other a capsule with its URL that focuses
  that side. Each is centered over its page as if the split were 50:50, with that page's back, forward and reload beside it, and
  the toolbar's own three hide. The capsules move into the title bar view, because clicks outside a toolbar item's frame are not delivered.
  Without room over the centers, each moves into the free part of its half; where a capsule would be under 120pt, the one
  address bar and the toolbar's buttons stay and serve the focused side.

### Suggestions

A child window that never becomes key, so the focus stays in the field. ↑↓ select, Return or a click opens. 30pt rows, at most 8.

**Smallest size**: browser windows are at least 500 × 360pt (`window/min_size.rs`): the standard sidebar, if expanded, beside a 252pt page, and a page above the smallest terminal. The limit does not depend on the toolbar's items. Auxiliary windows set their own.

## 3. Sidebar

**Principle**: the sidebar is for navigation. Separate it from content by material, and make the selected row clearly visible.

- 160–480pt wide (240 by default) by dragging its edge; below 110pt it becomes compact (52pt, icons only). The width is kept in the defaults (`SidebarWidth`). Showing, hiding and the compact switch take 0.25 s.
- **Narrow windows** (`window/panel_fit.rs`): what the user has open and what there is room for are separate. The ivars
  `sidebar_hidden`, `sidebar_compact`, `chat_visible` and the widths are the user's, and saved; ask `sidebar_shows_compact()`,
  `chat_visible()` and `panel_fit()` for what shows. Never lay out or draw from `sidebar_compact`. Where the sidebar at its own
  width would leave a page without the agent column less than 608pt (240 and the standard column) it shows compact; it is never
  hidden by itself. The column is opened per tab, so nothing about it may decide the sidebar's form. It narrows to 280pt to
  leave the page 240pt (in the smallest window the page gets 152pt).
  After the user expands the sidebar there, the agent column narrows, then folds, and last the sidebar narrows; that ends once
  the page would have 620pt, or when they open the column where both do not fit. What the window's width changed returns with 12pt to spare, in 0.25 s; a tab switch changes it at once.
  The form does not change under a press, a drag or an edited name, and a column with a pending confirmation does not fold:
  expanding the sidebar without room beside it only beeps.
- Swift draws the whole list in a scroll view Rust owns. Rust sends the rows in order and favicons once each, and later only
  the tab rows that changed. The list knows every row's height without measuring, so a title change lays out one row.
- The order of rows comes from `noctis_core::sidebar_rows::rows`; ⌘1–⌘9 and next/previous tab follow it. Change a tab's
  place only through `TabList` (`window/tab_list.rs`), which keeps pinned, folders, others in that order within a space.

### Rows

- Tab rows are 32pt, 8pt apart, 14pt text. The selected row has the selected fill; rows that can be clicked get the hover
  fill, added to it. The row under the pointer is worked out again after rows move, the list scrolls, a menu closes or another window comes over it.
- Titles run under the trailing controls and fade out over 20pt instead of ending in "…". The close button shows on the hovered
  row, a pin on pinned rows, and the audio button to its left. In the compact sidebar the hovered row shows a small × on the favicon's corner.
- One dot replaces the close button when the row is not hovered: yellow and blinking while an agent works in the tab. With
  Reduce Motion it does not blink. Space headers and terminal strip items use the same dots, and the accent dot for something waiting for attention.
- Rows of tabs that are not loaded look like any other, with the favicon saved for the site (`favicon_cache.rs`).
- A press on a tab shows it when the button goes down; ⌃-click and right-click open the menu Rust makes.

### Spaces and profiles

- A window has a current space (`window/space_switch.rs`). The one-space view lists only that space, whose header does
  nothing when clicked; the all-spaces view lists every space of the current profile, and a header's click collapses it
  without changing the current space. The view is a setting of the profile (`noctis_core::space_nav`), changed in View > Show All Spaces and the dots' menus; there is no button for it.
- Headers are 28pt, body text in the secondary color, brighter for the current one. Keep them plain: no lines, fills or permanent buttons. In the compact sidebar they show the name's first character.
- Spaces are set apart by spacing only: 24pt, or 4pt after a collapsed one.
- Each space's rows end with a quiet New Tab row (24pt; hidden in the compact sidebar). Private windows have one tab-row-sized New Tab row at the top and no headers.
- Above the dots, the profile's name when there are several profiles. It neither scrolls nor slides.
- **Space dots** (30pt row): one per space, or one per profile in the all-spaces view; hidden when there would be one. Dots
  shrink and then scroll as the sidebar narrows (`StripDots`). The current one is larger and brighter; a mark colors a dot
  by the strongest of: waiting for attention (accent), working (blinking yellow), unread site notification (ring). "+" adds a space.
- A space without tabs gets a new tab page when it becomes current, closed again if unused when the window moves on.
- **Swiping** with two fingers over the list switches spaces: `noctis_core::space_swipe` decides what a gesture does, Swift
  slides the list between copies of the neighbors' lists, and the window switches when the fingers lift. Switching from a dot, a menu
  or the keyboard slides 24pt with a fade. Scroll positions are kept per space. With Reduce Motion nothing slides.
- **Reordering** (`window/space_order.rs`): drag a dot along the row, or a header in the all-spaces view, within its profile.
  Esc, releasing far outside, or a change to the spaces meanwhile puts it back. Move Up and Move Down do the same from menus.

### Folders, site groups and pairs

- Folder and site group headers are 28pt: icon, name, count or arrow; the tabs under them are indented 16pt (not in the compact sidebar).
- Clicking a header slides its rows for 0.15 s, turning back from where it is when clicked again. Only a header's click animates; other changes to the list appear at once.
- The header and the rows above it stay where they are while the rows under it move. Only where a shorter list cannot keep the scroll position does the list scroll up, along with the rows.
- Dragging a tab (`window/tab_drag.rs` does the move) goes to the nearest target: a row, the top of a folder, the end of
  the list. Resting over a row for 0.3 s offers a folder, and the button at the row's trailing edge Split View; an outline
  and a word say what a drop will do. Dropping on the outer fifth of the page pairs the tab with the one shown before. Pinned tabs only reorder. Esc puts everything back.
- The drop cue sits on the row itself, without a backdrop: the dragged tab's favicon, the word (caption, secondary) and the
  Split View button, drawn like the row's close button and "on" while a drop would split. The row's title fades out before them.
  Where the title would have less than 40pt, the favicon is left out; where the word still does not fit, the title is not
  drawn, and where the word does not fit even then, `folder.badge.plus` or `folder` stands for it (the Split View button
  speaks for itself). While a drop
  has a target, the dragged copy is hidden (dimmed to its favicon in the compact sidebar), so two titles never overlap.
  Until then the copy is a row of its own (hover fill and border) and the list is not drawn under it, so a title
  passing under the copy is never read through it. The list is clipped, not masked: a mask would stop the rows' ink
  blending with the sidebar's material.
  The outline is 1pt, secondary.
- A new folder's name is edited in its header; in the compact sidebar in a sheet.
- The two tabs of a Split View pair are listed together on one backdrop with a border, left tab on top.

### Context menus

- Space header: only what acts on that space (New Tab, Run Recipe | Edit, Show Working Folder | Move | Delete). A dot adds
  New Space, Show All Spaces and, with several profiles, a Profile submenu. A profile's dot has New Space, Show All Spaces | Edit and Delete Profile.
- Tab row: page items and Split View | pin, folder, sleep | close. Site group: Move to New Folder, Never Group This Site | Close All. Empty part of the list: New Tab | New Folder, New Space.
- Where spaces of every profile are listed, `space::space_label` adds the profile's name while there are several; choices of a profile are hidden while there is one.

### Split View (`window/split.rs`)

- A window has any number of pairs (`noctis_core::split_pairs`) and shows the active tab's. Each tab's web view lives in its
  own container on the page panel; in Split View the containers take the left and right parts, `SPLIT_GAP` (8pt) apart.
- No outline marks the active side; the address field does. A side becomes active only by the user's click or key.
- The divider keeps 200pt per side, snaps to 50:50 within 20pt of the center and resets on a double-click. Each pair keeps its own ratio.
- The docked Web Inspector resizes an empty slot in the container, and `place_page` puts the page in the slot's area. The reader is shown over the page in the same container.

## 4. Over the page

- **Find bar**: 392pt at the top right, narrower with the page. A narrow bar leaves out Match Case and then the count, never Previous, Next and Close.
- **Link URL**: a capsule at the bottom left while the pointer is over a link, at most 60% of the page wide.
- **Agent confirmation bar**: at the top center while the active tab has a confirmation waiting, up to 640pt wide and inside the page; buttons go
  below the text where it is narrow, and then one below the other. When the whole text does not fit, Allow becomes Read in Agent Column. No button is
  the default, and the buttons take no input for 0.6 s after the question changes. It goes away when answered in either place or timed out.
- **Command palette** (⌘K): a panel near the top of the window. `:` `>` `@` `#` `/` limit the results to commands, a terminal
  command, tabs, bookmarks or history. A hint at the bottom lists the modifiers while results open pages.
- **Tab switcher** (⌃⇥): a list centered on the page while ⌃ is held, up to 12 rows. Rust takes the keys; it does nothing while a terminal has the focus.
- **Link preview**: a card inset 36pt over a dimmed page, with the URL, Open in Tab and close in its header. Esc closes it unless a field or text being composed takes the key first.
- **Inline explanation**: a transient popover under the selection, 360pt wide, as tall as its content, with a button that goes on in the agent column.
- **Responsive design bar**: at the top of the page while the mode is on for the tab. When it is narrow, controls move into a "…" menu one by one. The page is sized to the device and scaled down to fit.

## 5. Bottom terminal

- Terminals belong to the space, any number per window (`window/terminals.rs`; decisions in `noctis_core::terminal_panel`). One panel per window shows the current space's selected one. Private windows have none.
- The panel keeps at least 80pt of itself and leaves 120pt above it, or 240pt beside the agent column; opening and closing take 0.25 s. Its appearance follows the
  terminal theme, so it can differ from the window's. Ghostty's own background is transparent inside Noctis so the panel's material shows.
- The strip (24pt) lists the space's terminals like tab rows, with × on hover or a dot, and "+". Closing the last one closes the panel.
- Turning terminals off in Settings asks first while programs run, ends them into Recently Closed Terminals, and hides the terminal menu items.

## 6. Agent column

- 280–640pt wide (360 by default) by dragging its edge, sliding in over 0.25 s. It is per tab: the tab keeps whether it is open and its conversation; in Split View the left tab's shows. Not in private windows.
- Top to bottom: header (conversation picker, hidden tabs when there are any, New Agent, "…"), the conversation, the input box. The header's buttons open Rust's menus.
- The conversation is a web view with no network access; Markdown is escaped before it is formatted, and only http(s) links are
  allowed. Confirmation cards never take the focus by themselves; Tab reaches their answers. A long confirmation is set apart with a visible scroll bar.
- The input is an `NSTextView` placed over the Swift box: Return sends, ⇧Return starts a line, Tab moves on, ⌥Tab inserts a tab, and an input method keeps its keys. Below it are the attach button, the attached tabs and the send button, which stops while the agent replies. A press counts only for what the button was drawn as.
- Tabs an agent operates are kept beneath the current tab, not hidden, because WebKit throttles hidden views.
- Conversations with an external agent say in the placeholder that messages are sent from there, and hide send and attach.

## 7. Sheets

Confirmations, notices and small forms go through one sheet (`sheet.rs`): build a `sheet::Confirmation` with a `Kind` and
show it with `WindowController::confirm` (or `sheet::present` on another window, `sheet::ask_now` for an app-modal question such as quitting).

| Kind | Return | Esc | Use |
|---|---|---|---|
| `Destructive` | cancels | cancels | deleting, closing with work in progress, clearing data, risky pastes, certificate exceptions |
| `Granting` | nothing | denies | page permissions, installing or updating extensions, programs connecting |
| `Plain` | confirms | cancels | what can be undone or changes nothing yet; forms |
| `Notice` | closes | closes | telling something |

- Forms take text fields, longer text, pop-up menus, checkboxes, radio buttons, headings and a "?" beside a field. Rust checks
  the form as it is filled in and says which fields have a problem and whether it can be confirmed (`window/spaces/editor_sheet.rs`).
- A third button (`alternate`) has no key. `lines` and `code` list text that scrolls, with a visible scroll bar.
- Keys pressed before the sheet appeared do not answer it, and Return is left to an input method that is composing.
- The focus returns to where it was when the sheet closes. `Shown::withdraw` closes a sheet whose question went away.
- Page dialogs are titled with the calling frame's host and wait while their tab is not shown (`present_held_dialogs`); so do logins. From the second dialog on, a checkbox stops the page from showing more.
- What a site, extension or program wrote comes after Noctis's own sentences.
- While a window shows a sheet, `sheet_gate.rs` hides everything behind it from menu actions other than editing and Quit.
- Avoid app-modal questions; use a sheet unless there is no window or a callback needs the answer at once (libghostty).

## 8. Settings

- Settings cover the main window below the toolbar, not a window of their own: the categories where the sidebar is and the
  chosen one as a rounded panel. They close with Esc, the close button, ⌘W or by going to another tab. The address bar shows `noctis://settings/<category>`; entering such an address opens them.
- The agent column stays usable beside settings and takes its width from them (`settings_frames`): from a category column wider than 240pt
  first, and once the pane would be narrower than 360pt the categories move into a menu in an 80pt bar above it, with the search field
  and the close button (`SettingsNav::Bar`). The pane keeps at least 312pt: beyond that the agent column is shown narrower, down to its
  280pt minimum, without changing its saved width. Check a new row at 312pt in German; groups of buttons wrap with `WrappingControls`.
- A confirmation
  goes over the top of the category, which then starts below it.
- Links into Settings open a section, not just the category: `open_settings_at(Pane::Agent, Some("prompts"))` or `noctis://settings/agent#prompts`.

| Category | Slug | Sections |
|---|---|---|
| General | `general` | `system` (default browser, language), `shortcuts` (⇧⌘W, tour) |
| Appearance | `appearance` | `colors` (theme) |
| Tabs | `tabs` | `behavior` (tab sleep, site groups), `new-tab` |
| Browsing | `browsing` | `search`, `downloads`, `translation`, `zoom`, `video` |
| Terminal | `terminal` | `terminal` (Use terminal), `appearance`, `behavior`, `new-tab` |
| Agent | `agent` | `safety`, `clients`, `prompts`, `recipes` (lists that grow come last) |
| Privacy | `privacy` | `protection`, `unblocked`, `filter-lists`, `browsing-data` |
| Extensions | `extensions` | `add`, then one section per extension (its id) |
| Site Permissions | `site-permissions` | `defaults` (card above the table) |

- To add a setting: a `SettingsItem` in `SettingsPanes.swift`, its value and action in `swift_ui/contract.rs` and
  `swift_ui/settings.rs`; reading and writing the value is in `window/settings.rs`.
- Search matches every word against titles, descriptions, help texts and choices (`SettingsItem::matches`), so describe a row once in its item.
- Descriptions: none when the name says it all, else one short line; longer explanations in `help`. What deletes data, sends data
  outside, costs or risks keeps a short note on screen (`*-note` keys). A row's edit, delete and reorder controls show under the pointer or with the focus. Deleting an item asks first.
- Changes apply at once. A control shows the change right away and Rust's next snapshot confirms or corrects it.
- Wording:
  - Switch titles say what turning it on does, as an action phrase (ja 「広告とトラッカーをブロックする」, en "Block ads and trackers"). Pop-up rows are named by the setting (「翻訳エンジン」).
  - Descriptions and help texts are full sentences ending with 「。」 / "." in every language; Japanese descriptions use です・ます.
  - Do not repeat in a row's description what the section description already says.
  - Permission choices are 「尋ねる / 許可 / 許可しない」 ("Ask / Allow / Don't Allow").
  - Theme choices are ordered System, Light, Dark everywhere.
  - Use 「拡張機能」 (not 「拡張」) and 「選択…」 for choosing a file or folder.
  - Buttons that open a confirmation or ask for more input end with "…"; buttons that act at once do not (Update Now), nor does the button inside the confirmation sheet (Delete).

## 9. Other pages and windows

- **New tab page**: over tabs with nothing loaded; drawn natively, so page scripts cannot touch it. A search field, the
  space's shortcuts (up to 10) and up to 3 recently closed tabs of the space; private windows show only the field. ⌘T puts the focus in the address bar, so the page never takes it by itself.
- **Downloads page** (`noctis://downloads`): a web page served by the `noctis:` scheme handler. `noctis:` URLs never load in subframes and are not recorded in history.
- **History and Bookmarks**: auxiliary windows (`ui::make_panel_window`, kept when closed) that remember their size (`setFrameAutosaveName`) and have a minimum one.
- **Tour**: its own 880 × 600pt window, always dark, with only the close button. Every control saves the real setting at once.
  On first launch it comes before the browser window; from Help or Settings, Esc and Skip close it. `NOCTIS_DEBUG_TOUR=<step>` opens it at a step.
- ⌘W closes the key window when it is not a browser window; in a browser window it closes settings, else the link preview, else the active tab.
- Settings, the link preview and the agent column give the focus back on closing (`window/focus_return.rs`): to the page when the old place is gone, and nowhere when the user moved it out already.

## HIG

[Windows](https://developer.apple.com/design/human-interface-guidelines/windows),
[Toolbars](https://developer.apple.com/design/human-interface-guidelines/toolbars),
[Sidebars](https://developer.apple.com/design/human-interface-guidelines/sidebars),
[Split views](https://developer.apple.com/design/human-interface-guidelines/split-views),
[Sheets](https://developer.apple.com/design/human-interface-guidelines/sheets),
[Panels](https://developer.apple.com/design/human-interface-guidelines/panels),
[Popovers](https://developer.apple.com/design/human-interface-guidelines/popovers),
[Alerts](https://developer.apple.com/design/human-interface-guidelines/alerts)
