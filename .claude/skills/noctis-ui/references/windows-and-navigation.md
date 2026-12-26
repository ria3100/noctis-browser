# Windows, toolbar, and sidebar

## 1. The browser window

**Principle**: give as much of the window as possible to the web page. Merge the title bar and toolbar into one row,
make the page a rounded panel slightly smaller than the window, and surround it with the same blur as the toolbar and sidebar.

**Noctis implementation** (`make_browser_window` in `window/mod.rs`)
- Style: `Titled | Closable | Miniaturizable | Resizable | FullSizeContentView`
- `setTitleVisibility(Hidden)`, `setTitlebarAppearsTransparent(true)`, `setToolbarStyle(UnifiedCompact)`
- The page panel (`container`) sits below the toolbar, with `layout::PAGE_MARGIN` (8pt) to the right, bottom, chat, and terminal,
  and corners rounded by `radius::PANEL` (10pt, `ui::round_corners`). The gap to the sidebar exists only when the sidebar is hidden.
  The surroundings are filled with `frame_backdrop` (`ui::chrome_backdrop`). The chat and terminal are panels with the same corner radius,
  with the same margin to the window edge and the page (terminal text is inset 8pt inside its panel).
  The new tab page, the link URL, and the find-in-page bar sit inside the panel.
- Initial size is `INITIAL_WIDTH` × `INITIAL_HEIGHT` (1200 × 800).

**Constraints**
- Content extends under the toolbar, so any custom view placed at the top must avoid the toolbar height
  (the difference from `contentLayoutRect`, observed via KVO in `window/mod.rs`).
- On macOS 26, bordered standard toolbar items get a Liquid Glass platter. Noctis uses no platter
  and places its own buttons instead (§2).

## 2. Toolbar

**Principle**: only frequently used actions, each of which is also in the menu bar.

**Noctis implementation** (`window/toolbar.rs`)
- Items: `ITEM_NAVIGATION` (left; a single item with the sidebar, back, forward, and reload buttons in an `NSStackView`),
  `ITEM_ADDRESS` (center, `setCenteredItemIdentifiers`), `ITEM_EXTENSIONS` (web extensions: the puzzle button plus buttons for extensions set to show in the toolbar (「ツールバーに表示」); the whole item is hidden when no extensions are installed; the puzzle symbol switches to `puzzlepiece.extension.fill` while an extension limited to allowed sites asks for the current site (`refresh_extension_site_mark`); `window/extension_toolbar.rs`), `ITEM_DOWNLOADS` (hidden unless a download is running or paused, or one ended within the last hour; a `DownloadRing` drawn over the icon shows overall progress; clicking shows an `NSPopover` with recent downloads (row buttons: pause and stop while running, resume and stop while paused, retry when failed, Show in Finder when finished) and Show All Downloads (「すべてのダウンロードを表示」); `window/downloads_button.rs`), `ITEM_CHAT` (toggles the agent column; the selected fill while open (`IconButton::set_on`); not present in private windows), `ITEM_MORE` (far right; shows a menu below the button).
- What names the page (address field, lock, site info, Split View capsules, link preview header, Reader's source, the URL saved for a sleeping tab, extensions' tab URL, agents' site checks and cookies) reads `page_url::committed` / `page_url::shown`, not `WKWebView.URL`, which turns to a load's target before its page commits. Loads started from Noctis's UI go through `webkit::load_for_user` (or `page_url::load_for_user`), which shows the URL until that navigation commits or ends; loads by pages and agents use `webkit::load`. Saving a tab (`snapshot_tab`) follows `page_url::save_from`: a restored or woken tab saves its saved page (`Tab::restoring`) until a page of its own commits, otherwise the committed page, otherwise the URL being loaded; that choice is never shown. URLs and titles handed to views go through `ui::display_text` (2048 characters); the address field puts the whole URL back when editing starts.
- The address field (`AddressField`) and the other Split View capsule's label (`HostElidingLabel`) draw a long URL with the start of its host elided (`elide_host`, `draw_eliding_host` in `window/address_bar.rs`) while not being edited; their string value stays the full text.
- Return in the address field runs `addressEntered:`; ⌘Return, which the field editor does not turn into `insertNewline:`, is caught in `address_bar_command` with `ui::current_return_key` (shared with the palette) and opens a new tab after the active one (`open_address_in_new_tab`): in the background with ⌘ alone and in front with ⌘⇧ (`new_tab_activation`), as `link_new_tab_disposition` does for links; in the background it puts the active page's address back and returns the focus to that page (on the new tab page, it leaves the address bar focused and empty). Both move the focus to the page only after the key is handled (`focus_page_after_key`).
- Tab web views are made with `_setShouldSuppressFirstResponderChanges:` on (`webkit::suppress_page_focus`, never lifted), so a page's `focus()` can't make its web view the first responder. Move the focus to a page with `makeFirstResponder:` from Noctis code; `focus_page_if_nothing_focused` does it after a load when the window's first responder is the window itself. `PageWebView`'s `becomeFirstResponder` switches the active Split View pane only for the user's click in it or a key press (`is_focused_by_user`).
- Address field text is white in the dark theme (`ui::appearance_color`; the standard color leans gray). In Split View, the capsule for the side that is not the target of actions stays `secondaryLabelColor`.
- "Show anyway" on a certificate warning page opens a Warning sheet (`confirm_certificate_exception`, `security.rs`) naming the host of the failed load (`sheet::Kind::Destructive`); the exception is stored only if the same warning is still shown when the user confirms.
- The lock button opens the security info sheet (`present_security_info`, `security.rs`); its accessory view (`window/site_info.rs`) lists the site's permissions, each label with a 140pt popup (Ask / Allow / Don't Allow) that applies on change.
- At the right end of the address bar (`window/address_bar.rs`), an `NSStackView` holds the Add to Noctis button (`window/extension_store.rs`; in the text color, shown on Chrome Web Store extension pages), the blocked pop-ups button (`window/popups.rs`; shown when the page's pop-ups were blocked, opens a menu to open one or always allow the site), the key (opens the Passwords app), translate, the ad-block shield, and the star (bookmark)
  (`secondary_symbol_button`; hidden on pages where they don't apply, and the stack closes the gap). Translate shows only for a page in another language than `translate::preferred_language()` and while translating or translated (`window/page_language.rs`: `PAGE_TEXT_SAMPLE` reads up to 600 characters of text nodes in the client world after loading and same-document changes, `classify` needs `MIN_SAMPLE_LETTERS`, `RETRY_DELAYS` for later text, only the active tab, results per tab dropped on commit). Translate is tinted
  in the text color while translating and in the accent (`color::accent`, the one exception to the accent rule in docs/DESIGN.md) after translation, and stays tinted while the tab keeps translating
  the pages it moves to (even on a page skipped because it is already in the target language). The shield toggles per domain of the current page and shows `shield.slash` when blocking is off; otherwise it shows only after an ad was blocked on the page (`window/ad_blocks.rs`: the private `_webView:contentRuleListWithIdentifier:performedAction:forURL:` with `blockedLoad`, ad lists by identifier and the built-in list by `content_blocker::is_ad_host`; cleared on commit, kept per back/forward item).
  The key (`key`, `window/passwords.rs`) appears only when the page has an `input[type=password]`. A script running in the client world
  (`MutationObserver`) watches for such fields and reports changes via `noctisPasswordField`. It also checks on load completion (for pages restored from cache).
  `setDisplayMode(IconOnly)`.
- Buttons are `toolbar_button::toolbar_button`, an `IconButton` 29pt square whose background is centered on the icon.
  Separate items would get wide spacing from the toolbar, so the left buttons are grouped into one item to control spacing.
- AppKit does not validate items containing buttons. `ButtonToolbarItem`'s `validate` queries
  `WindowController::toolbar_button_state` with the button's `identifier` (`ITEM_BACK`, etc.).
  When adding a button, add its state there.
- Items get `setBordered(false)` (otherwise the whole group gets a Glass platter).

**AppKit components**

| Purpose | AppKit / objc2 |
|---|---|
| Grouped actions (back/forward, etc.) | `NSToolbarItemGroup` (`groupWithItemIdentifier_titles_selectionMode_labels_target_action`) |
| Emphasize the primary action (macOS 26) | `NSToolbarItem::setStyle(NSToolbarItemStyle::Prominent)`, `setBackgroundTintColor` |
| Order of hiding when narrow | `NSToolbarItem::setVisibilityPriority` |
| Treat as a navigation item like back/forward | `NSToolbarItem::setNavigational` |
| Search field | `NSSearchToolbarItem` (`setSearchField`) |
| Separator aligned with the sidebar edge | `NSTrackingSeparatorToolbarItem` (requires `NSSplitView`) |

**Constraint**: Noctis's address bar is a custom centered item. When adding items,
check that the address bar does not drop below `ADDRESS_BAR_MIN_WIDTH` (240pt) in a narrow window.

## 3. Sidebar (vertical tabs)

**Principle**: the sidebar is for navigation. Separate it from content by material, and make the selected row clearly visible.

**Noctis implementation** (`window/sidebar.rs`, `window/layout.rs`)
- No `NSSplitView`; a custom layout computes positions in `layout_content`.
- The background is `ui::chrome_backdrop`, same as the toolbar (`NSVisualEffectView` with `FullScreenUI`, `BehindWindow`,
  `Active`, overlaid with the window background color). It stays translucent when inactive; the overlay opacity is
  40% active and 25% inactive (switched by calling `set_chrome_backdrop_active` from `windowDidBecomeMain:` etc.;
  the same applies around the toolbar and page). This is the opposite of the macOS default (opaque when inactive) and is the owner's choice.
  The agent column (85% active, 75% inactive) and terminal (95%, 90%) likewise stay translucent when inactive, via
  `set_translucent_backdrop_active`. The new tab page uses the same opacity as the agent column.
  A tab loading its saved page (restored, woken from sleep) in the dark appearance shows the same backdrop instead of
  WebKit's white until the page first draws (`tabs::hide_background_until_drawn`, the private
  `_webView:renderingProgressDidChange:`; also undone when loading finishes or fails).
  The terminal panel takes its appearance from the terminal theme setting (`terminal::set_panel_appearance`: dark, light, or inherited),
  so its backdrop, strip and Ghostty color scheme can differ from the window's.
- Width changes by dragging the right edge (`SidebarDivider`) within `SIDEBAR_MIN_WIDTH`–`SIDEBAR_MAX_WIDTH` (160–480pt, default 240pt).
  Narrower than `SIDEBAR_COMPACT_THRESHOLD` (110pt), it becomes compact (`SIDEBAR_COMPACT_WIDTH` 52pt, icons only).
  Width is saved in NSUserDefaults `SidebarWidth` (not exposed in Settings).
- Sidebar widgets are turned off for now (`WIDGETS_ENABLED`): the sidebar gets an empty container and Appearance has no `widgets` section. When on, the widgets at the bottom (`window/sidebar_widgets.rs`) are untitled rounded cards stacked below the tab list (fill at 6% of the label color, 10pt corners,
  8pt spacing). Except for the clock, each appears only when it has content; all are hidden in compact mode or when the sidebar is hidden.
  Content is checked by a 1-second timer (shared by all windows), and rows are rebuilt only when the summary changes. Each row is a fully clickable transparent button,
  with media play/mute buttons placed on top. Order and visibility are saved in `SidebarWidgets` ("agents,-media,…"),
  the clock style in `SidebarClock` (JSON); both are changed in the "Appearance" settings pane (「外観」) and the context menu.
  Show, hide, and compact transitions animate over `SIDEBAR_ANIMATION_DURATION` (0.25 s).
- Rows are `TAB_ROW_HEIGHT` (32pt). The selected row is filled with `fill::SELECTED` (`fill::color` follows the theme; the Split View group background uses `fill::HOVER`).
  The close button (× at `TAB_CLOSE_SYMBOL_SIZE` 14pt in an `IconButton`; terminal strip items use 10pt) appears only on the hovered row (`NSTrackingArea` with `InVisibleRect`, `hovered_tab`) (`refresh_row_close`). The audio button left of it is an `IconButton` too.
  `IconButton` (`ui/icon_button.rs`, the icon button of docs/DESIGN.md) is the shared button with a background under the pointer: `icon_button::SIZE` (22pt) square with `radius::BUTTON` corners, centered and narrowed to the button when that is smaller (`set_background` for another size or centering on the image); `new` tints its symbol `secondary_text`, `text` under the pointer; `set_on` keeps the selected fill for a toggle; `sync_hover` fixes the state after the button moves under the pointer; `set_press_handler` runs before the click (the space dots' drag). The toolbar, the find bar, the tab rows' × and audio buttons, the compact close badge, the space dots and the dots' "+" use it.
  When the agent is operating a tab or the tab's chat is replying, a yellow dot (`window/tab_activity.rs`, 7pt diameter, `systemYellowColor`)
  replaces the close button unless the row is hovered, blinking between opacity 1 and 0.25 every 0.8 s
  (no blinking with Reduce Motion). Pinned rows show the dot instead of the pin while active.
  Space headers show the same dot at their trailing end (centered `DOT_CENTER_TRAILING` 16pt from the edge, like the tab rows' close button; the chevron stops `DOT_GAP` before it whether or not it shows) while a program in one of that space's terminals reports that it is running
  (OSC 9;4, sent by Claude Code; considered stopped after 15 s without updates) (`make_header_busy_dot`, `refresh_space_busy_dots`). Tab rows show no terminal marks.
  The same slot shows a steady accent-color dot when a terminal needs attention (`tab_activity::Dot::Attention`, `window/terminal_attention.rs`); the blinking yellow dot takes priority. Terminal strip items use the same dots.
  Rows of tabs not loaded yet (restored, asleep) take the favicon saved for the site (`favicon_cache.rs`; per profile and host, saved when a favicon downloads); the bookmarks menu uses it too.
  Titles (`window/fading_title.rs`, `FadingTitle`) run under the trailing controls to the row's edge and fade out over 20pt instead of ending in "…";
  the fade ends 24pt before the edge while the close button, pin or dot shows, 48pt when the audio button shows too (`refresh_row_close`).
  Row titles are 14pt (`ROW_TITLE_FONT_SIZE`, `row_title_font`), as are a private window's "New Tab" row and folder and site stack header titles. Rows are 8pt apart (`TAB_LIST_SPACING`); titles start `ROW_TITLE_GAP` (12pt) after the icon, as in "New Tab", folder and site stack headers, so they line up.
  Clickable rows under the pointer get a faint fill (`ui::row::fill` / `ui::row::selected_fill`: `fill::HOVER`, added to the selected fill on the active row): tab rows, space headers whose click does something, folder and site stack headers, and New Tab rows. `refresh_sidebar_hover` (`window/sidebar_hover.rs`) checks every row and `IconButton` against the pointer (`ui::hover::pointer_over`: inside the view's bounds and its visible rect, with no other window on top) on enter and exit, after `refresh_tab_list`, while the list scrolls (`observe_tab_list_scroll`), after their menus close (`didCloseMenu:withEvent:`) and when the window's key state changes. Use `ui::hover::track_hover` and call it from new clickable sidebar rows. Views with an `InVisibleRect` tracking area clip to their bounds (`setClipsToBounds(true)`): otherwise their visible rect, and with it the tracked area, reaches out to the clipping ancestor's.
  In compact mode, the hovered row shows an × on a round base (`COMPACT_CLOSE_SIZE` 14pt, `windowBackgroundColor`) at the top-left corner of the favicon.
- Tabs are grouped by space (`window/spaces.rs`). Each window has a current space (`noctis_core::tab_layout::Layout::current`,
  switched by `switch_space` in `window/space_switch.rs`), and the sidebar lists the spaces `space::shown_spaces` returns
  for it (`noctis_core::space_nav`, by the profile's `SidebarMode`): in the one-space view only the current space, whose header
  (`SPACE_HEADER_HEIGHT` 28pt; the name in `text::body()` (13pt, regular) `secondaryLabelColor`, `HEADER_LEADING` from the edge, truncated at the end with the whole in the tooltip; right-click and VoiceOver's Show Menu (`accessibilityPerformShowMenu`) open `space_context_menu`; in compact mode only the name's first character, `first_character`, with the space's mark from `make_corner_dot`) has no chevron and does nothing when clicked; in the all-spaces
  view (`space_nav::shows_all_spaces`: the profile's mode is all spaces and it has more than one space) every space of the current profile, each header with a chevron image that only shows the state, `CHEVRON_GAP` after the name (`CHEVRON_SYMBOL_SIZE` 9pt, tinted like the name, never compressed, so the name truncates first), and the current one brighter
  (`labelColor` name, chevron and compact initial; no fill). Clicking a header (or VoiceOver press; `accessibilityHelp` is `spaces-collapse` / `spaces-expand`) collapses or expands it (`HeaderPress::Collapse`, `space_header_pressed`), at any sidebar width, without changing the current space; the tooltip is the same text, which names the space for the compact sidebar; a press that moves more than `CLICK_SLOP` is not a click. Headers of the all-spaces view (`SpaceHeader::drags`) are dragged up and down to reorder spaces (see the reordering item below).
  Spaces are separated by spacing only (`space_header_gaps`, `gaps_after`): `SPACE_GAP` (24pt) after the last shown view above each shown header but the first,
  `COLLAPSED_SPACE_GAP` (4pt) when that view is a collapsed space's header, and `FIRST_HEADER_TOP_GAP` before the first; the gaps belong to the list, so clicks and right-clicks there go to it.
  Views of spaces not listed stay in the stack, hidden. Private windows show no headers.
- The view is switched by View > Show All Spaces and the space dots' context menus (`toggleSidebarMode:` for the current profile, and
  `toggleProfileSidebarMode:` for the profile of the space whose index is the item's tag; both checked and enabled by
  `validate_space_item`); the sidebar has no button for it. In normal windows each space's rows end with a New Tab row (`window/new_tab_row.rs`, `Row::NewTab` from `sidebar_rows`; `SPACE_ROW_HEIGHT` 24pt, "+" (`SPACE_PLUS_SYMBOL_SIZE` 11pt) centered in the favicon column and `spaces-new-tab-row` (`text::body()`, like the headers) starting at the tab titles' column, both `secondaryLabelColor` and `labelColor` under the pointer (`NewTabRow::refresh_hover`), the text truncated at the end when narrow; tooltip and
  VoiceOver name `spaces-new-tab-in-named-space`; menu `new_tab_row_menu`; hidden in compact mode). Drags use its center as the list end of that space. Private windows have one tab-row-sized New Tab row at the top of the sidebar (`add_new_tab_row`).
- Above the space dots, `ProfileLine` (`add_profile_line`, `refresh_profile_line` in `window/space_strip.rs`) names the current space's profile
  in `smallSystemFontSize` `secondaryLabelColor`, leading at `SIDEBAR_PADDING + HEADER_LEADING` like the header names, truncated at the end with the
  whole in the tooltip; `PROFILE_NAME_HEIGHT` 16pt, or 0 and hidden with one profile, in the compact sidebar and in private windows. It sits outside
  the tab list (the list ends above it), so it neither scrolls nor slides with swipes, and is updated with the dots by `refresh_space_strip`.
  Right-click gives `profile_context_menu`; VoiceOver reads it as static text, `spaces-profile-name-accessibility` ("Main, profile").
- Space dots (`window/space_strip.rs`, `SPACE_STRIP_HEIGHT` 30pt) sit between the tab list and the widgets: a horizontal NSScrollView of
  `SpaceDot`s (`window/space_dot.rs`: a dot `NSBox` centered in an `IconButton` as tall as the row) with `PROFILE_GAP` (8pt) more between
  profiles. What it lists is `space_nav::strip_entries` (core), and nothing when that is one dot (`shown_entries`): a profile in the
  all-spaces view with more than one space is one dot. Pressing it goes to the current space if it is in the profile, else
  `space_in_profile` with the recent spaces (as `step` does); the button tag is the item's position. `dot_layout` gives each button the
  row's width divided among the dots (floored): at `LARGE_MIN_CELL` (32pt) or more all dots are 8pt, below it only the current and marked
  ones (others 4pt), and below `SMALL_MIN_CELL` (17pt) the buttons stay that wide and the row scrolls. Dots are `labelColor` at 0.3, the
  current one 0.42; a mark colors the dot (`Dot::Attention` accent, `Dot::Busy` blinking `systemYellowColor`, `Dot::Unread` a 1.5pt ring)
  at 0.6, or 1.0 on the current space's. "+" (`newSpace:`, a 28pt `IconButton`) sits outside the scroll view, centered `NEW_SPACE_CENTER_INSET` (24pt) from the sidebar's trailing
  edge to line up with the headers' dots; the row ends `NEW_SPACE_GAP` before it (`beside_add`). In the compact sidebar the row and "+"
  hide, and the headers' initials show the marks. The current dot has `accessibilitySelected`. Each dot shows one mark
  (`space_mark`; a profile's the strongest of its spaces', `stronger`): `Dot::Attention` (an agent awaiting confirmation, `agent::awaits_approval`, or a terminal needing attention), else `Dot::Busy`,
  else `Dot::Unread` (spaces whose tab posted a site notification while no key window of the active app
  showed them, cleared by `note_space_seen`). The tooltip and VoiceOver label are `spaces-strip-item` with the mark (for a profile, `spaces-strip-profile` as the name). The row scrolls the current dot into view when the current space or its width changes; scrolling and rearranging call `sync_space_strip_hover`.
  A dot's menu is the space header's (`space_context_menu(index, true)`, which adds New Space…, Show All Spaces for its profile and the Profile submenu before Delete Space…); a profile's dot has
  New Space… (`newSpaceInProfile:`) and Show All Spaces | Edit Profile… | Delete Profile…, all tagged with its first space's
  index; the scroll view, its document and "+" share `space_strip_menu` (New Space…, Show All Spaces for the current profile).
- Reordering spaces (`window/space_order.rs`, `Registry::move_space` in core): only within a profile. Presses on a space's dot
  (`IconButton::set_press_handler` with `space_order::press_space_dot`) and on an all-spaces header (`press_space_header`) are followed to their release by
  `press_drag::follow` (`window/press_drag.rs`), which starts a drag after `TAB_DRAG_THRESHOLD` along the row (sideways for dots, vertical for
  headers), runs periodic updates for scrolling at the ends, and cancels on Esc; a press released earlier is a click. A dot drag hides the dot,
  moves its image along the row and rearranges the profile's dots in the stack (animated like tab rows, `TAB_MOVE_ANIMATION_DURATION`), scrolling
  the row `STRIP_SCROLL_STEP` per update within `STRIP_EDGE` of its ends. A header drag dims the header (`DRAGGED_HEADER_ALPHA`), moves its
  image with the pointer and shows a `MARKER_HEIGHT` `labelColor` line (gray like the headers, stronger than their names; `label_fill_color` would be blended lighter by the backdrop in the light theme) at the border between spaces (the middle of the gap above a header, the first header's top or
  the last row's bottom); the list autoscrolls as a tab drag does. Releasing beyond `CANCEL_DISTANCE` from the row or list (the image fades to
  `CANCELLING_ALPHA` there), Esc, or a change to the profile's spaces or the row meanwhile cancels and restores; otherwise `move_space` saves
  once and calls `spaces_changed`. `move_space` keeps the default space of external agents when the first space changes. Menus: Move Up /
  Move Down (`moveSpaceUp:` / `moveSpaceDown:`, `menu-move-space-up` / `-down`; the space index as tag, `-1` in the menu bar for the current
  space; enabled by `validate_space_item` through `space_order::can_move`).
- A space without tabs gets a new tab page when it becomes current (`open_space_page`, remembered in `auto_tab`), closed by `left_space` if
  unused when the window moves to another space.
- Swiping between spaces (`window/space_swipe.rs`): the tab list's scroll view is a `SwipeScrollView`, whose `scrollWheel:` asks
  `space_swipe_event`; `noctis_core::space_swipe::SwipeTracker` decides (held events until the direction is known, then a vertical scroll
  or a swipe; distance 30% of the width or 400 pt/s commits; on a side with no space the offset stays at 0 (`SwipeTracker::limited`, so turning back follows at once); momentum after a swipe is dropped; no phase scrolls).
  The list itself moves (its leading and trailing constraints, `shift_list`), so it looks as at rest; only the neighbors are images
  (laid out with `listed_space` overridden at their remembered scroll position, with the tab they will select highlighted, drawn in
  the plain appearance: `preview_image`), in a `PassThroughView` above the list. `settle_space_slide` switches first, so the space's
  own list slides into place while an image of the old one leaves; 0.15 s (`SETTLE_DURATION`). `switch_space_with_slide` (dots,
  Space menu, ⌃⌘[ ]) slides 24 pt with a fade (0.15 s). Scroll positions are kept per listed space, or per profile in the all-spaces
  view, for the window (`list_position_to_restore`, not saved). `end_space_slide` removes the images
  (new gesture, other switches during a swipe via `left_space`, `spaces_changed`, closing, sidebar resize or toggle). No movement with Reduce Motion.
- The order of the list's rows (space headers, pinned tabs, folders, site groups, Split View pairs, New Tab rows) comes from
  `noctis_core::sidebar_rows::rows`, fed by `sidebar_rows` (`window/sidebar_order.rs`). `arrange_tab_list` lays the views out in
  that order, and ⌘1–⌘9 and next/previous tab count its tabs that are not hidden (`visible_tabs`), so they follow the rows on screen.
- The window's tabs are a `TabList` (`window/tab_list.rs`) whose order, per-space selection and current space are kept by
  `noctis_core::tab_layout::Layout`: spaces in order, and within a space pinned → folders (in folder order) → others, by
  construction (no re-sorting). `tabs.iter()` and `tab_rows` share this order. Change a tab's place only through
  `TabList` (`add`, `set_section`, `move_tab`, `swap`, `show`); after the registry or folder lists change, call `sync_spaces`.
  List reordering goes through `arrange_tab_list`; never call `insertArrangedSubview` on rows directly.
- Pinned tabs and folders (`window/tab_groups.rs`): pinned rows show `pin.fill` instead of the close button.
  Folder headers are `FOLDER_HEADER_HEIGHT` (28pt; folder icon, name, arrow), and their tabs are
  indented by `FOLDER_INDENT` (16pt) (no indent in compact mode). The folder list is in the space's folder (`spaces/<id>/tab-folders.json`).
  Dragging (`window/tab_drag.rs`) moves to the target closest to the drag image's center (`DropTarget`: a tab row, a folder header, or the list end):
  onto a row puts it in that row's folder, onto a header at the top of that folder, at the end outside any folder (pinned tabs reorder only among pinned tabs).
  The Swift sidebar (`swift/UI/Sources/Sidebar.swift`) adds a folder drop: resting on a row for `folderDwell` (0.3 s, within `dwellSlop`) shows `DropCue` (outline and caption) and the drop
  makes a folder or moves into the row's one (`SidebarAction::DropTab`, `folder_dropped_tab` in `tab_groups.rs`). Folder names are edited in the header (`FolderNameField`, started by
  `SidebarUpdate::EditFolderName`, a double click or Rename…); in compact mode Rename… uses the sheet.
- Sleep (`window/tab_sleep.rs`): unloaded tabs (`pending`) show their titles at the same intensity as other tabs.
- Same-site stacks (`window/site_stacks.rs`): tabs outside pinned and folders are grouped by host name when there are 3 or more (once grouped, kept down to 2).
  Collapsing or expanding from a header (space, folder or site stack; `toggle_with_motion` in `window/list_motion.rs`) lays the list out in its new state at once and moves only layers for `motion::SHORT` (`ui::animation_duration`): the rows below slide by the part's height, at most to the bottom of the visible list; images of the part's top (and, when opening, of what showed below the header, which AppKit does not draw where it is now laid out off screen) slide in an overlay clipped below the header; the part's image fades with how much of it shows (`fade_opacity`, `FADE_START`..`FADE_END`, in step with the slide), while the rows below and the header stay opaque; the chevron turns a quarter. A press on the same header mid-way turns the slide back from where it is; any other change to the list (`stop_list_motion_if_rearranged` after `arrange_tab_list`), a drag, a swipe or a resize ends it at once. Only header presses use it.
  Headers use the same `FolderHeaderView` and height as folder headers: favicon, name, count, arrow. Tabs inside are indented by `FOLDER_INDENT`,
  with the header name stripped from their titles. Collapsed state is per window and not saved. Settings are NSUserDefaults `TabStacks` (default on) and `TabStacksNever`.
- Space header context menu (`space_context_menu`, `window/spaces.rs`; right-click and VoiceOver's Show Menu on the header): only items acting on that space: New Tab, Run Recipe | Edit Space…, Show Working Folder in Finder | Move Up, Move Down |
  Delete Space…. On a space dot (`on_dot`) it also has New Space…, Show All Spaces | a Profile submenu with Edit Profile… and Delete Profile… only when there are several profiles (`space::has_several_profiles`) before Delete Space….
  The Space menu bar menu (New Space… | Previous/Next | the spaces | Edit Space…, Show Working Folder, Run Recipe | Move Up, Move Down | Edit Profile… | Delete Space…, Delete Profile…)
  always has Edit Profile…; Delete Profile… is disabled with one profile (`validateMenuItem:`). It also has
  Previous Space (⌃⌘[) and Next Space (⌃⌘]; `space::step`, disabled at either end) and the list of spaces (`menu::refresh_space_menu`,
  rebuilt in `spaces_changed`; section headers per profile when there are several; `switchToSpace:` with the space index as tag, checked in
  `validate_space_item`).
  Key changes go through `user_profile::change_key` (folder rename, then registry save, folder moved back on failure); failures are shown in an alert after the editor sheet closes.
- Editor sheets (`present_editor`, `window/spaces.rs`; `Edited::NewSpace` / `Space` / `Profile`): an NSAlert with a `Form` accessory of labeled rows
  (labels right-aligned, at least 70pt and as wide as the longest label; fields 220pt; `Form::arrange` places them top to bottom and sizes the form).
  New Space: Profile pop-up (profiles, separator, New Profile with tag -1; `spaceEditorProfileChanged:`), Profile Name and Profile Key (shown only for New Profile;
  the form is rearranged and `NSAlert::layout` called again), Name, Key, then "Agent in new tabs" (`new_tab_choice_popup`: `NewTabChoice::ALL`, the first item naming the app-wide setting's value). Edit Space: a Profile row as text when there are several profiles, then Name, Key and the same popup.
  Edit Profile: Name and Key. Right of each key field a "?" (`ui::help_button::help_button`, named "Space Key Help" or "Profile Key Help") shows the key rules as its tooltip and, when pressed, in a popover.
  Under a key field a small red wrapping note shows a problem with a non-empty key (`space::key_problem_message` from core's `key_problem`: other characters, a leading `-`, too long; then "already used", "folder exists"; the same strings for space and profile keys); without one it takes no room
  (`note_height`), and `Editor::refresh` rearranges the form and lays the sheet out again when its height changes. The window recalculates its key view loop, so Tab
  reaches the "?" after the key field when Full Keyboard Access is on. The confirm button is enabled only with non-blank names and accepted keys (`Editor::accepted`).
  Each open sheet has its own `Editor` (`EDITORS`), matched by its controls, so sheets in several windows don't interfere.
- Delete Space / Delete Profile confirmations (`confirm_deletion`): warning alerts with Delete and Cancel, Cancel the default (`cancel_by_default`).
- Where spaces of every profile are listed, `space::space_label` adds the profile's name while there are several profiles; places that choose a profile
  (Clear Browsing Data, import, extension settings) hide the choice while there is one.
  Empty space in the tab list (`tab_list_context_menu`, set on the list's document and scroll views): New Tab | New Folder…, New Space… (only New Tab in private windows).
- Context menus list frequent items first, then editing and organizing, then closing and deleting (an irreversible delete last), separated by lines when they have three or more items
  (`spaces::add_groups` builds grouped menus). The same action uses the same `menu-*` string as the menu bar and the "…" menu.
- Tab row context menu (`tab_context_menu`, `window/split.rs`): page items first (`add_tab_page_items`, `window/tab_menu.rs`: reload, duplicate, copy page URL, add/remove bookmark, mute/unmute) and Split View | pin, folder, sleep | close.
  A site group header: Move to New Folder, Never Group This Site | Close All. History and bookmark lists (`library.rs`): open, copy URL | delete (history) or rename | delete (bookmarks).
- Split View (`window/split.rs`; a window has any number of pairs, kept in `noctis_core::split_pairs`, and shows the active tab's): starting it (View > Split View, ⌃⌘V, which also ends it; View > Exit Split View) opens a new tab to the right of the current tab and pairs them (the new tab page overlays only the right side). Dragging a sidebar tab onto the outer `PAGE_EDGE_FRACTION` of the page (`window/tab_drag.rs`) highlights the half it will take with an `NSBox` at the selected fill and pairs it with the tab shown before the drag.
  Each tab's web view lives in a per-tab container (`tab_host` in `tabs.rs`) placed on the panel; in Split View the containers occupy the left and right halves of the panel
  (because the Web Inspector is positioned to match the web view's parent size; show/hide and corner rounding are also applied to the container).
  The docked Web Inspector resizes an empty `InspectorSlot` in the container instead of the web view (private `_setInspectorAttachmentView:`),
  and `place_page` (`layout.rs`) puts the page in the slot's area, at the device size in Responsive Design Mode.
  Reader mode (`window/reader.rs`, content in `reader/mod.rs`) displays its view (`ReaderWebView`) over the page inside this container as well
  (a WKWebView with JavaScript disabled; links and "Save"/"Close" (「保存」「閉じる」) are received in `decidePolicyForNavigationAction`).
  In the sidebar, the right tab is listed directly below the left tab (`split_ordered` in `spaces.rs`; left on top, right below), and one
  background-and-border is laid behind the two rows so they read as a single group (`refresh_split_groups` in `split_sidebar.rs`; an `NSBox` outside the list's
  arranged views sits behind the rows and is constrained to the two rows). No header or indent, and it does not collapse.
  Dragging one row onto the other swaps left and right (`swap_split_by_drag` in `tab_drag.rs`).
  Dragging outside the pair (another row, a folder header, the list end) ends that pair and moves the tab there (`move_dragged_tab`).
  Dropping onto the middle of another tab row (within `TAB_MERGE_ZONE` of its center) pairs that tab (left) with the dragged tab (right); in the Swift sidebar the Split View button of `DropCue` at the row's trailing edge does this instead.
  While hovering, the row gets an outline in the text color (`mark_merge_target`); other rows only shift once the drag image's center passes their middle. Switching to a paired tab
  inside a collapsed folder expands the folder (`reveal_tab_group`). Split View is ended from the row context menu. The toolbar address bar is split
  left/right inside a container (`AddressHolder` in `split_address.rs`) (treating the pages as 50:50, each placed directly above its page; if they overlap the toolbar's left or right buttons, they shrink while staying centered),
  with the real address bar on the side that is the target of actions and a URL-only capsule (`PeerAddress`; clicking switches to that side) on the other.
  Clicks don't reach outside a toolbar item's frame, so during Split View both capsules move into the title bar view (the close button's parent),
  vertically aligned with the close button. Immediately left of each capsule are that page's back, forward, and reload buttons (`PaneButtons`, action `splitPaneNavigation:`,
  with the tag encoding side and action), and the combined width of buttons and capsule is centered over the page. The toolbar's left back/forward/reload are hidden (the sidebar button stays). The panel is split by `SPLIT_GAP` (8pt), and each web view gets rounded corners.
  There is no outline marking the active side (the target of actions is indicated by which side has the address field).
  The divider is a `SplitDivider` placed on the panel (grab width `DIVIDER_GRAB_WIDTH`, left-right arrow cursor); dragging changes the left ratio.
  Each side is at least `MIN_PANE_WIDTH` (200pt), and it snaps to 50:50 within `SNAP_DISTANCE` (20pt) of center.
  Double-click resets to 50:50. Each pair has its own ratio, saved in the session.
- Tab switcher (`window/tab_switcher.rs`, ⌃⇥ / ⌃⇧⇥): a `FloatingGlass` list (420pt wide, 28pt rows, up to 12) centered on the page while ⌃ is held; the selected row has the same fill as the sidebar's active tab. An app-wide local key monitor handles Tab, Esc and the ⌃ release. It does nothing while a terminal is the first responder; `TerminalView` takes ⌃⇥ / ⌃⇧⇥ in `performKeyEquivalent:` because AppKit never sends them to `keyDown:`.
- Agent confirmation bar (`window/approval_bar.rs`): a `FloatingGlass` capsule (40pt high for one line of text, taller for up to three wrapped lines; up to 640pt wide) centered 12pt below the page's top edge, with an orange `hand.raised.fill`, a label wrapping to up to three lines (full text in the tooltip), and Don't Allow / Allow buttons. When the whole text does not fit in three lines (line breaks included), Allow becomes Read in Agent Column, which reveals the confirmation in the column instead of allowing. In the column's card (`chat/chat.html`), a text taller than 16em is set apart with a faint background and border and keeps its scroll bar visible; shorter texts look as before. Shown while the active tab has a pending agent confirmation; it disappears when answered here, in the agent column, or on timeout.
- Command palette (`window/palette.rs`, ⌘K): a borderless panel floating near the top of the window (`Menu` material, `radius::PANEL` corners). A leading `:` `>` `@` `#` `/` limits the results to commands, a terminal command, tabs, bookmarks or history; the field icon changes to show the scope. While results open pages, a centered 11pt secondary label at the bottom lists the modifiers (↩ new tab, ⇧↩ this tab, ⌥↩ Split View, ⌘↩ preview; `open_page`).

**Differences from the standard AppKit approach**
- The standard is `NSSplitViewController` with `NSSplitViewItem::sidebarWithViewController`. On macOS 26
  the sidebar becomes Glass floating above the content, and `setAutomaticallyAdjustsSafeAreaInsets` extends the content underneath it.
- Noctis's custom layout does not get this look automatically. To align with the standard, choose between
  replacing it with `NSSplitViewController` (a large change) or using `NSGlassEffectView` as the background
  ([controls-and-materials.md](controls-and-materials.md) §4).

## 4. Bottom terminal

- The agent column is per tab. The tab holds the open/closed state and the conversation (`Tab::chat_session`,
  an ID for session saving); switching tabs or changing the Split View pair makes `sync_tab_panels`
  apply that tab's state. In Split View, the left tab's (`panel_tab`) is shown.
  Open state and conversation are saved with the tab (session `chat`, `chatSession`) and restored to the same tab on next launch.
- The terminals belong to the space (see below); the frame (`terminal_panel`) is one per window and holds every `TerminalView`, hiding all but the shown one.
- Notifications when a terminal command finishes are in `window/terminal_notify.rs` (receives libghostty's COMMAND_FINISHED; clicking calls `open_notified_terminal`).
- The sheet for File > Import from Other Browsers… (「ファイル」>「ほかのブラウザから取り込む…」) is `window/browser_import.rs` (import logic in `noctis_storage::import`).
- Terminals (`window/terminals.rs`): each space can have any number per window, added with "+", started in `~/.noctis/<profile key>/<space key>` (`space::working_folder`, built by `noctis_core::working_folder::path`; `Space::key`, set in the space editor sheet; under a temporary folder with a temporary profile).
  Each space's `Terminals` holds its views and a `noctis_core::terminal_panel::Panel` (selected index and open state); the pure decisions
  (what opening shows, what closing one selects, what a restored session selects) are in `Panel`. `sync_tab_panels` shows the current space's
  selected terminal when it is open (`shown_terminal`) and closes the frame otherwise, so tab switches and Split View don't change it.
  Develop > Show or Hide Terminal (`toggleTerminal:`, ⌃`) shows the selected one or starts one (`show_terminal`); closing the frame resets only `open`.
  The selection and open state are saved per window (session `spaceTerminals` with `selected`, and `openTerminals`) and restored without starting shells.
  A strip at the top of the frame (`window/terminal_strip.rs`, an `NSStackView` of `STRIP_HEIGHT` 24pt) lists the current space's terminals
  (the `terminal` symbol, "Home 1", etc.) and "+" (`secondary_symbol_button`)
  (`refresh_terminal_strip`). Items (`StripItem`, an `NSBox` subclass) look like sidebar tab rows, with 8pt corners;
  only the selected one is filled with `fill::SELECTED`, and items show a 10pt × only on hover.
  Running items show a yellow dot in the × position (`refresh_strip_busy`). They can also be closed from the context menu;
  closing the last one closes the frame (`terminal_closed`). Private windows get no strip, and the terminal menu items are disabled there (`validateMenuItem:`).
  The working folder receives templates for `AGENTS.md`, `CLAUDE.md`, `.mcp.json`, `.claude/settings.json` (`enabledMcpjsonServers`), and `.agents/plugins/noctis/` (a folder plugin for agy; it inherits environment variables as-is, so the relay is launched via `/bin/sh -c`) (`write_templates`, only missing files; run by `terminal_presented` each time a terminal is shown, and by `fill_space_folders` at launch for existing working folders), and the shell gets
  the environment variables from `agent::terminal_environment` (socket, key, relay path) (`TerminalView::set_environment`).
  New tabs (not restored ones) are created with the agent column open if Settings "Tabs > New Tab" (「タブ > 新しいタブ」; NSUserDefaults `NewTabOpensAgent`, default off)
  is on (`insert_tab`; the column never opens in private windows). A space's `Space::new_tab_agent` (`NewTabChoice`, saved in registry.json only when not Default) overrides the setting (`settings::new_tab_opens_agent_in`).
- Settings "General > Development > Use terminal" (「ターミナルを使う」; NSUserDefaults `UseTerminal`, unset = on): turning it off asks first while programs run
  (`terminal_close::terminal_may_turn_off`, the same alert as quitting), then `settings::set_terminal_enabled` ends every terminal into Recently Closed Terminals
  (`end_terminals`; while off, `restore_terminals` lists saved ones there and `shown_terminal` shows none), and `menu::hide_terminal_items` hides the terminal items in the main menu and the More menu (`menuWillOpen:`).
- `window/layout.rs`. Height is `TERMINAL_DEFAULT_HEIGHT` (280pt), minimum `TERMINAL_MIN_HEIGHT` (80pt),
  and at least `TERMINAL_MIN_PAGE_HEIGHT` (120pt) of page is kept. The divider is grabbable over `DIVIDER_HIT_HEIGHT` (5pt).
- Open/close animates over `TERMINAL_ANIMATION_DURATION` (0.25 s). Height is saved in settings.
- The backdrop uses the same blur as the agent column, with tint at 5% when active and 10% when inactive
  (`BACKDROP_ACTIVE_TINT_ALPHA` and `BACKDROP_INACTIVE_TINT_ALPHA` in `terminal.rs`).
  The backdrop follows the terminal panel's appearance (the terminal theme setting; Light uses Noctis's light colors in `terminal-themes/`).
  Inside Noctis only, Ghostty's `background-opacity` is overridden to 0 so this backdrop shows through (the user's config file is not modified).

## 5. Agent column (right side)

- `window/chat_column.rs` (column open/close, width, divider) and `chat/mod.rs` (the content, `ChatPanel`).
  Toggled by View > Agent (「表示 > エージェント」, ⌃⌘A, `toggleChat:`); unavailable in private windows.
- Width changes by dragging the left edge (`ChatDivider`) within `CHAT_MIN_WIDTH`–`CHAT_MAX_WIDTH` (280–640pt, default 360pt),
  saved in NSUserDefaults `ChatWidth`. Opens and closes by sliding in from the right over 0.25 s.
  The bottom terminal spans the full width beneath the column, and the column sits above the terminal. The find-in-page bar is placed within the area excluding the column width
  (`chat_width` in `layout.rs`).
- Top to bottom: header (`HEADER_HEIGHT` 36pt), separator, conversation view, input field (`INPUT_HEIGHT` 72pt).
  Background is `ui::chrome_backdrop`, same as the sidebar.
- The header has the session `NSPopUpButton` on the left (long titles are truncated) and "New Agent" (「新しいエージェント」) and "…" at the right end.
  While the window has hidden tabs (agent tabs opened with `open_tab` `hidden`, `Tab::hidden`), an `eye.slash` button appears left of "New Agent";
  its menu lists them under a disabled "N hidden tabs" header (「非表示のタブ（N 件）」), and choosing one moves it into the sidebar and selects it.
  Hidden tabs are listed after the shown tabs (`Layout::order`), so code that zips `tabs` with the sidebar rows skips them; they are not saved in the session.
  A pending confirmation for a hidden tab has a "Show Tab" (「タブを表示」) link on its card.
  The right-end buttons use the same `toolbar_button` and `toolbar_symbol` as the toolbar (background appears on hover).
- The session picker lists sessions from all spaces, grouped under space headings.
- The conversation view is a WKWebView (`chat/chat.html`; non-persistent data store, CSP forbids external loads, transparent background).
  Markdown is HTML-escaped before formatting, and only http(s) links are allowed.
  Links open in a new tab in the session's space. Answers to confirmation cards arrive as `noctis-approval:` links; the answer links have `role="button"` and `tabindex="0"` so Tab reaches them without Option, Return or Space presses them, and `:focus-visible` draws the focus ring (cards never take the focus by themselves).
  When the conversation is empty, quick prompt buttons (rounded `a.prompt`) and a gear (`a.settings`) are stacked below the intro text,
  received as `noctis-prompt:<index|settings>` links (`agent_prompts.rs` saves them in NSUserDefaults `AgentQuickPrompts`;
  the list and edit sheet in the "Agent" settings pane (「エージェント」) are in `window/agent_prompt_settings.rs`). Not shown for external agents.
- Agent recipes (`agent_recipes.rs` saves them in each space's folder, `spaces/<id>/recipes.json`; running and scheduled runs are in `window/recipes.rs`;
  the "Recipes" (「レシピ」) list, edit sheet, and variable-prompt sheet in the "Agent" settings pane are in `window/recipe_settings.rs`).
  Entry points are Space > Run Recipe (「表示」>「レシピを実行」; `RECIPES_MENU` in `menu.rs`, rebuilt by `recipes_changed` when recipes change;
  the command palette collects items from the menu bar, so recipes appear there too) and "Run Recipe" in the context menu of a space header in the sidebar
  (only that space's recipes). The agent column's "…" menu has "Make This Conversation a Recipe…" (「この会話をレシピにする…」).
- "External Agents" (「外部のエージェント」) in the "Agent" settings pane (`window/agent_client_settings.rs`). After the Allow agent connections switch, "Space for External Agents" (「外部のエージェントの接続先」) is a popup of spaces
  (NSUserDefaults `AgentDefaultSpace`; used when `NOCTIS_CONNECT_SPACE` is unset). Until it is chosen, a first connection naming nothing
  is asked with `agent/space_offer.rs`: the usual NSAlert with an accessory view (Profile pop-up only with several profiles, two radio buttons
  "Use “Space”" / "Create a Space for Agents (Agents)" with a small note below; deciding is `noctis_core::agent_space`).
  `NOCTIS_CONNECT_SPACE=<profile>/agents` for a space not made yet gets a plain NSAlert (`space_offer::ask_create`, "Create and Allow").
  The next row, "Space per Project", stacks a spaces popup (wider than other settings popups, up to
  `CONNECT_POPUP_MAX_WIDTH`, to fit its choices; the selection is also its tooltip) over a selectable monospaced `NOCTIS_CONNECT_SPACE=…` label and a Copy button
  (targets from `agent_space::connect_targets`; choosing saves nothing; rebuilt by `spaces_changed`). Rows for Claude Code, Claude Desktop, Codex, Cursor, Gemini CLI and OpenCode
  have "Register" (「登録」, confirmed in a sheet showing the file and the snippet in a monospaced accessory) or "Re-register" (「登録し直す」; when a Noctis in another location is registered, which stays described on screen);
  once registered, a check mark and "Registered" (「登録済み」, `registered_client_control`) followed by a pull-down "…" button (tooltip 「その他」) with "Show Added Content", "Show in Finder" and "Unregister". The config file's location is in the row's "?". A failed change shows the snippet with "Copy" / "Close". Then rows for approved programs, one per program and space
  (name (space), path, "Revoke" (「取り消す」)). Config writing is in `agent/client_config.rs`.
  A program connecting to a space for the first time brings the app to the front and asks for approval in a modal NSAlert that names the space
  (`agent/clients.rs`; saved in NSUserDefaults `AgentClients`).
  Scheduled runs are checked by a 5-second timer and, when finished, notify via `notifications::notify_agent` (clicking opens the conversation).
  Text and background colors use CSS variables with `prefers-color-scheme` for separate light and dark styles.
- The input field is an AppKit `NSTextView` (Enter sends, Shift+Enter inserts a newline; Tab and Shift+Tab move the focus with `selectKeyViewFollowingView` / `selectKeyViewPrecedingView`, Option+Tab inserts a tab, and an input method composing text keeps them). Its background is `ui::field_box` (an `NSBox`, `radius::PANEL`, filled with `fill::HOVER` and bordered at `fill::BORDER`).
  The outer margin is `INPUT_MARGIN` (12pt), matching the conversation's side margins. The placeholder sits at the same position as typed text.
  The send button is at the bottom right and uses the text color only when there is input or when it acts as stop. Writing Tools is available only from the context menu.
- Tabs the agent is operating are not hidden but stacked beneath the current tab (`set_agent_operating`),
  because hiding a tab with `setHidden` makes WebKit throttle it.
- The row below the input (`INPUT_BOTTOM_ROW_HEIGHT` 34pt) has, from the left, the attach-tab button (`paperclip`),
  the attached tabs (small buttons in an `NSStackView`; clicking removes one), and the send button at the right end.
  Only tabs in the session's space can be attached. Sent messages show the attached tab titles in small text.
- "Summarize This Page with AI" and "Ask AI About This Page" (「このページを AI で要約」「このページについて AI に質問」) are in the Page menu and, with Translate Page, at the end of the page context
  menu over an empty part of the page only (`add_page_menu_items` from `willOpenMenu:withEvent:` in `PageWebView`; detected by WebKit's Reload item). With text selected, the two explain items
  go at the top (after Preview Link), followed by a separator.
  Not shown and unavailable in private windows.
- "Delegate Browser Actions to Haiku" (「ブラウザの操作を Haiku に任せる」) in the "…" menu (Claude Code only, a checkmark toggle) keeps the conversation on the selected model
  and delegates page actions to a Haiku subagent. Delegated calls appear in the chat as "Delegating actions to Haiku" (「Haiku に操作を任せる」).
- For external agents (New Agent > Connect from External Agent… (「外部のエージェントから接続…」)), the placeholder indicates that
  messages cannot be sent from the input field, and the send and attach buttons are hidden. Connection settings are copied from the "…" menu.
- When a confirmation card has a reason (buttons with words like purchase or delete, or password/card information),
  "Allow This Time" (「今回だけ許可」) allows only that one action (not recorded as a site permission).

### Responsive design mode (`window/responsive.rs`)

- Entered and exited for the current tab from the Develop menu (「開発」, ⌥⌘R). State is per tab.
- A device bar appears at the top of the page panel (device, width × height, orientation, screen scale, iPhone User Agent, exit),
  and the web view is resized to the device and centered. Devices larger than the panel are scaled down with `_setViewScale:`,
  and devicePixelRatio is restored with `_setOverrideDeviceScaleFactor:` (both private APIs).

### Link preview (`window/peek.rs`)
- A dark scrim (`PeekOverlay`, `DIM_ALPHA`) covers the page area, with a rounded panel inset by `CARD_INSET` (36pt).
  Above the panel is a `HEADER_HEIGHT` (40pt, `HeaderView` material) strip (URL, "Open in Tab" (「タブで開く」), close). Esc closes it: `BrowserWindow`'s `sendEvent:` asks `close_peek_on_escape` first, which leaves Esc to the address bar and the find field when they have the focus and to text being composed (`hasMarkedText`); the close button has no key equivalent.

### Inline explanation (`window/inline_explain.rs`)
- An `NSPopover` (Transient) appears below the selection, containing text, a spinner, and "Continue with Agent" (「エージェントで続ける」) on a `Popover` material background.
  Width `POPOVER_WIDTH` (360pt). Answers come from Apple Intelligence (`assistant.rs`, `swift/Assistant.swift`).

### Downloads page (`window/downloads_page.rs`)

- A tab page at `noctis://downloads`, served by the `noctis:` `WKURLSchemeHandler` registered in `webkit::make_configuration`
  (HTML in `downloads_page.html` with the bundled `scripts::DOWNLOADS_PAGE` inlined; file icons at `noctis://downloads/icon/<id>`).
  Rust sends the whole list as `scripts::DownloadsPage` on every change; the page posts `DownloadsMessage` to `noctisDownloads`,
  which only accepts the main frame of a `noctis://downloads` page. `noctis:` URLs never load in subframes and are not recorded in history.
- View > Show Downloads, the sidebar widget and the toolbar panel switch to an existing downloads tab in the current space or open one.
- Row links: Pause / Stop while running, Resume / Stop while paused, Retry when failed, Show in Finder when finished.

### New tab page (`window/new_tab_page/`)

- Overlays tabs with nothing loaded (no URL or about:blank, not loading, not awaiting restore).
  Built from AppKit components rather than a web page (so page scripts cannot touch it).
- The background is `ui::chrome_backdrop`, same as the chat column, and its active/inactive opacity is matched via `set_work_area_backdrop_active`.
- From the top, centered in a column up to 640pt wide (`CONTENT_MAX_WIDTH`): the search field (`ui::field::large_search_field`, searching on Return;
  `noctis_core::resolve_location` decides URL vs. search) at 18% of the page height (`CONTENT_TOP_RATIO`, less when the page is short),
  the space's shortcuts (`shortcuts.rs`; up to 10, in up to 5 columns of 120 × 108pt tiles with a 56pt rounded icon; fewer columns when narrow),
  then "Recently Closed Tabs" (「最近閉じたタブ」): up to 3 of the window's closed tabs of the same space, newest first (`ui::list_row`: favicon, title, the time closed, with the day when not today).
  Pressing one reopens it as History > Recently Closed does and closes the empty tab that showed the page (kept when it is in Split View); the heading is hidden when the list is empty.
  The list follows `closed_tabs`, so tabs removed by clearing history are not shown, and it is rebuilt when a tab closes (`close_tab_by_id`) or history is cleared (`recently_closed::forget`).
  The content sits in a transparent `NSScrollView`, so it scrolls when the page is too short (a short window, one side of Split View, beside the agent column).
  Shortcuts are edited or deleted via the context menu and added with the final "Add Shortcut" (「ショートカットを追加」). Icons are the site's
  apple-touch-icon or favicon.ico, fetched in a session that keeps no cookies, falling back to a globe symbol.
- Private windows show only the search field.
- With `NOCTIS_SWIFT_UI=1` the content is the Swift screen (`new_tab_page/swift.rs`, `swift/UI/Sources/NewTab.swift`) on the page surface; the backdrop, placement, opening, the shortcut sheet and the checks that a shortcut or closed tab is still there stay in Rust. It never takes the focus, so ⌘T leaves it in the address bar.
- Opening a new tab focuses the address bar, not this field, so typing at once goes there.

## 6. Auxiliary windows, sheets, and popovers

| Kind | When to use | Noctis examples |
|---|---|---|
| Auxiliary window | Lists that stay open while in use | History and bookmarks (`library.rs`) |
| Sheet | Confirmation or input that blocks that window | Confirmations, file selection, clearing site data, connection info |
| Popover / child window | Temporary UI right next to a control | Address bar suggestions (`suggestions.rs`, child window) |

Settings, the link preview and the agent column (when opened from a menu or button) return the focus on closing to
where it was when they opened (`window/focus_return.rs`: `remember_focus` on opening, `focus_is_in` before the view
leaves, `return_focus` after). A text field being edited, such as the address bar, gets back its text and selection
without opening the suggestions. The focus goes to the page when that place is gone, hidden or in another tab, and
stays where it is when the user moved it out of the closing view.

Confirmations, notices and small forms go through one sheet (`sheet.rs`): build a `sheet::Confirmation` with a `Kind`
and show it with `WindowController::confirm` (or `sheet::present` on another window, `sheet::ask_now` for an app-modal
question such as quitting). Rust decides the keys per kind (tested in `sheet.rs`): `Destructive` makes Cancel the
button for Return and Esc and the action red; `Granting` gives Return nothing, Esc denies and focus starts on the
denying button; `Plain` confirms with Return; a `Notice` closes with Return and Esc. With the Swift UI the sheet is
drawn by `Sheet.swift` (`SheetWindow` follows the keys, drops keys pressed before it appeared and lets Return through
while an input method composes); otherwise the same confirmation becomes an `NSAlert`. Either way focus returns to
where it was when the sheet closes, and `Shown::withdraw` closes a sheet whose question went away (a page dialog the
agent answered). The form takes text fields (one may hide its text; `focus_field` picks where focus starts), pop-up
menus, checkboxes and headings; a third button (`alternate`) has no key; `lines` and `code` list text that scrolls.
Page dialogs are titled with the calling frame's host (`privacy-page-alert-title-host`) and wait in `held_dialogs` while their tab is not shown (`present_held_dialogs`, `cancel_held_dialogs`); HTTP logins wait there too (`HeldDialog::Login`).
From a page's second dialog on, the sheet offers a checkbox titled `privacy-page-dialog-stop`. The login sheet starts in the password field when a user name is filled in.
Text a site, extension or program wrote that goes inside Noctis's own message (hosts, the login realm, manifest names, versions, sites and permissions) passes through `ui::untrusted_line` (one line, no control or bidi characters, cut short) and comes after Noctis's own sentences.
Extension installs, updates and permission requests, page permission requests and programs connecting are `Granting`; deleting, closing with work in progress, clearing data, risky pastes and certificate exceptions are `Destructive`.
The recipe and prompt editors, choosing a space for a connecting program, the security information sheet and the spaces sheets still build their own `NSAlert` (`present_alert_sheet`).

While a browser window shows a sheet, `NoctisApplication` (`app.rs`) hides every responder outside the sheet from
`targetForAction:to:from:` and `sendAction:to:from:` (`sheet_gate.rs`): menu items other than editing and Quit are disabled and
their shortcuts do nothing, so nothing acts on the window behind. ⌘W (`closeTab:`) closes the key window when it is not a
browser window (the tour ends as with Esc); in a browser window it closes settings, else the previewed page, else the
active tab (`close_front_item`), and nothing while one of its panels (the command palette) is key.

- Auxiliary windows are created with `ui::make_panel_window` and not released on close (`keep_when_closed`).
  Use `setFrameAutosaveName` for those that remember their size and `setMinSize` for those that must not shrink too far.
- Settings (`window/settings_window.rs`) is not an auxiliary window; it shows a `SettingsOverlay` over the main window's content below the toolbar
  (the toolbar stays). The left is a category column with the same width and backdrop as the sidebar (× at the top right,
  title "Settings" (「設定」), a search field below the title, selected row filled like the sidebar's current tab); the right is a rounded panel like the page panel. It also closes on Esc and on switching to another tab (`activate_tab`).
  While open, the address bar shows `noctis://settings/<category>`, and the blocked pop-ups button, key, translate, ad block, and star are hidden.
  Entering a settings URL in the address bar opens it (`parse_settings_url`); entering any other URL closes it and opens that page. An unknown category opens General.
  Settings sheets and panels (clear confirmation, extension file selection) are shown on the main window (`settings_window()`).
- Categories (`Pane` in `settings_window.rs`, slug in the URL and in `NOCTIS_DEBUG_SETTINGS`) and the sections in each (`#<id>` anchors):

  | Category | Slug | Sections |
  |---|---|---|
  | General | `general` | `system` (default browser, language), `shortcuts` (⇧⌘W, tour) |
  | Appearance | `appearance` | `colors` (theme), `widgets` (sidebar widgets; the clock's rows nested under the Clock row) |
  | Tabs | `tabs` | `behavior` (tab sleep, site stacks), `new-tab` |
  | Browsing | `browsing` | `search`, `downloads`, `translation`, `zoom`, `video` |
  | Terminal | `terminal` | `terminal` (Use terminal), `appearance`, `behavior`, `new-tab` |
  | Agent | `agent` | `safety`, `clients`, `prompts`, `recipes` (lists that grow come last) |
  | Privacy | `privacy` | `protection`, `unblocked`, `filter-lists`, `browsing-data` |
  | Extensions | `extensions` | `add`, then one section per extension (its id) |
  | Site Permissions | `site-permissions` | `defaults` (card above the table) |

  The content of each category is in `window/settings_panes.rs` (`settings_sections` returns `Section`s of `Row`s; nested rows go in `Section::children`).
  Links into Settings open a section, not just the category: `open_settings_at(Pane::Agent, Some("prompts"))` or `noctis://settings/agent#prompts`.
  `reveal_settings_item` scrolls there, and when a row is named, flashes it with the selected fill (no fade with Reduce Motion).
- The search field (`window/settings_search.rs`) matches every word against row titles, descriptions, section headings, category names and pop-up choices, hides categories without results, and lists the results by category with a Show button. Return opens the first result: the window controller, as the field's delegate, acts on `insertNewline:` (so Return that confirms composed text, Esc, leaving the field and the clear button never open one).
- Each section is a `form::group`: the heading (and the extension's icon), the description if any, then a bordered card of the rows with separators from edge to edge; the cards are 320–720pt wide and centered in the panel (`fit_settings_content`; description wrap widths follow), the same at every width.
  The title, headings and descriptions are inset by `form::TEXT_INSET` (`form::text_inset`), so they start where the row titles do and the cards reach that far out. Site Permissions keeps its card and the table at the table's full width, with the title and heading inset the same way. Rows have no hover fill.
  Every section has a heading, except a lone master switch at the top of a category (Use terminal) and the add row of Extensions.
  A section can have a description shown above its rows; a section with only a description is an empty list explained in words.
  Category icons sit centered in a fixed-width frame (`ui::symbol_in_column`, `NAV_ICON_WIDTH`), so the names start at the same place.
  `Row::help` puts the text behind a "?" beside the title (`form::row_with_help`, VoiceOver name `settings-help-label`); search matches it too.
  `Row::reveal` makes the row a `ui::reveal::reveal_row`: the control (edit, delete, reorder, Revoke, Reset, Block Again) is transparent until the pointer is over the row or it has the focus, and stays in the key loop and for VoiceOver.
  On/off uses `form::switch`, choices use `form::popup` (200pt wide; `settings_popup` widens it to its longest choice up to 300pt, and it narrows back before the row title is cut off), and actions use `ui::button::button` (`Kind::Normal`, `Kind::Destructive` for Clear… and Delete…).
  `form::row` gives a row's switch or pop-up button (also a switch inside a stack) the row title as its accessibility label; controls without a row title of their own (the clock's line fields, the filter list disclosure) get `setAccessibilityLabel`.
  Descriptions: none when the name says it all; one short line when useful; longer explanations in `help`. What deletes data, sends data outside, costs or risks keeps a short note on screen (`*-note` keys) with the full text in `help`.
  Rows that only apply in some state are hidden (clock rows when the clock widget is off) or disabled (a recipe's weekday and time when the schedule does not use them).
  Long or rarely needed status goes behind a disclosure (`NSBezelStyle::Disclosure`, filter list details).
  Deleting an item from a list asks first (`confirm_delete`, Cancel is the default); an editing sheet keeps Add / Save disabled until the required fields are filled (`ui::enable_when_filled`).
  Reordering a list uses a grip (`widget_drag.rs`) for dragging, and keeps the ↑↓ buttons for keyboard and VoiceOver; the grip itself is hidden from accessibility.
- Wording in Settings:
  - Switch titles say what turning it on does, as an action phrase (ja 「広告とトラッカーをブロックする」, en "Block ads and trackers"). Pop-up rows are named by the setting (「翻訳エンジン」).
  - Descriptions and help texts are full sentences ending with 「。」 / "." in every language; Japanese descriptions use です・ます.
  - Do not repeat in a row's description what the section description already says.
  - Permission choices are 「尋ねる / 許可 / 許可しない」 ("Ask / Allow / Don't Allow").
  - Theme choices are ordered System, Light, Dark everywhere.
  - Use 「拡張機能」 (not 「拡張」) and 「選択…」 for choosing a file or folder.
  - Buttons that open a confirmation or ask for more input end with "…" (Register…, Revoke…, Delete…, Run… for a recipe with variables, Choose…); buttons that act at once do not (Update Now), nor does the button inside the confirmation sheet (Delete).
- Form values (`ui/form.rs`, measured against the system's settings on macOS 26) are shared by Settings, the tour and the sidebar widget settings:

  | Item | Value |
  |---|---|
  | Settings group | heading 13pt semibold, text color, inset `TEXT_INSET` (16pt), 8pt above the card; 24pt between groups |
  | Settings card | `radius::PANEL`, 1pt border `fill::border()`, fill `fill::CARD`, separators from edge to edge |
  | Card (tour, widgets) | `radius::PANEL`, fill `fill::HOVER` |
  | Card heading | 13pt bold, secondary label color, 8pt above the card |
  | Row | min height 44pt, insets 12pt (top/bottom and left/right; left/right 16pt in Settings), 16pt between labels and control |
  | Row text | title 13pt regular, description 11pt secondary, 2pt apart |
  | Between rows | `NSBoxType::Separator`, inset 12pt on each side |
  | Switch | `NSControlSize::Small` (44 × 20pt) |
  | Popup, button | regular size (24pt high) |

  Do not set these values elsewhere; change them in `ui/form.rs`.
  "Site Permissions" (「サイトの許可」) is a table, so the list from `site_permissions_window::make_page` is placed directly on the panel below the section of default permissions.
  To add a setting, add a row to `settings_sections` (value reading/writing is in `window/settings.rs`).
  The "Extensions" pane (「拡張機能」) is `window/extension_settings.rs`. Per-extension switches and buttons encode which extension and which action in their identifier.
- The tour (`tour/`) is its own window (`make_panel_window`, `WINDOW_WIDTH` × `WINDOW_HEIGHT` = 880 × 600pt,
  transparent full-size title bar, only the close button, always `NSAppearanceNameDarkAqua`). Step dots at the top (VoiceOver "step n of m"),
  pages in the middle, and a bottom bar (Back on the left; Skip/Close and Continue with Return on the right) on the middle steps only;
  the welcome and done pages have a large centered Return button instead. Pages cross-fade over `STEP_FADE_DURATION` (0.25 s, none with Reduce Motion).
  Rows use `ui::form` like Settings (fixed card widths), and every control saves the real setting immediately.
  The appearance step shows a mini window drawn with `NSBox`es (`tour/preview.rs`) (in the text color) that follows the theme, search engine,
  blocking and cookie choices. On first launch (`Launch::First`) it is shown instead of the browser window, which opens when it closes;
  from Help > Show Tour… or Settings (`Launch::Later`) Esc and the Skip button close it. `NOCTIS_DEBUG_TOUR=<step>` forces it.
- Avoid app-modal dialogs (`runModal`); use sheets instead (except where a sheet is impossible, such as inside libghostty callbacks).

## HIG

[Windows](https://developer.apple.com/design/human-interface-guidelines/windows),
[Toolbars](https://developer.apple.com/design/human-interface-guidelines/toolbars),
[Sidebars](https://developer.apple.com/design/human-interface-guidelines/sidebars),
[Split views](https://developer.apple.com/design/human-interface-guidelines/split-views),
[Sheets](https://developer.apple.com/design/human-interface-guidelines/sheets),
[Panels](https://developer.apple.com/design/human-interface-guidelines/panels),
[Popovers](https://developer.apple.com/design/human-interface-guidelines/popovers),
[Alerts](https://developer.apple.com/design/human-interface-guidelines/alerts)
